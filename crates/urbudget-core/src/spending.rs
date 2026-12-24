//! Spending, line by line: which ledger entries a report's filter takes, from which side of the
//! budget, and with which sign. One implementation for the full report, its drill-down details and
//! the scoped reads built on them (a parent's subcategory breakdown and its CSV).
//!
//! The full report (`reports::calculate`) classifies each entry here inside its own single pass
//! over the ledger, beside its balances. A scoped read (`visit`) walks only the entries in the
//! filter's months and skips the balance sheet, margin and cash age.
use crate::{domain::*, ledger, reports::Filter};
use chrono::Datelike;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// What a filter takes, ready to classify ledger entries: its months, accounts and categories,
/// with the budget's card payment categories and investment accounts.
pub(crate) struct Scope<'a> {
    accounts: HashMap<&'a str, &'a Account>,
    selected: HashSet<&'a str>,
    categories: HashSet<&'a str>,
    payment_categories: HashSet<&'a str>,
    investment_accounts: HashSet<&'a str>,
    /// The first and last months, "YYYY-MM".
    pub first: String,
    pub last: String,
}

/// An entry's side of the budget, as Spending sees it.
pub(crate) struct Side<'e> {
    /// The budget account the activity is in: the filter's account choice applies to it.
    pub account_id: &'e str,
    /// -1 when the entry is recorded in an account off the budget, so its amounts are seen from
    /// the budget's side; 1 otherwise.
    pub direction: i64,
    /// Money moved between the budget and an investment account: neither spending nor income.
    pub investing: bool,
}

/// What one split of an entry is to a report.
pub(crate) enum Part<'e> {
    /// Left out: by the category filter, as an opening balance or as a card payment.
    Skipped,
    /// Money in for Unassigned, signed from the budget's side.
    Income(i64),
    /// Money into investment accounts (positive) or back out of them (negative).
    Invested(i64),
    /// Spending in a category (or `ledger::UNCATEGORIZED_CATEGORY`): positive, refunds negative.
    Spending { category: &'e str, amount: i64 },
}

impl<'a> Scope<'a> {
    /// Refuses what a report of the filter refuses: an invalid budget, months out of order or a
    /// history too large to work out.
    pub(crate) fn new(b: &'a Budget, f: &'a Filter) -> Result<Self, String> {
        validate(b)?;
        let (start, end) = crate::reports::span(f)?;
        let selected: HashSet<_> = f.account_ids.iter().map(String::as_str).collect();
        let categories: HashSet<_> = f.category_ids.iter().map(String::as_str).collect();
        let month_count = ((end.year() - start.year()) * 12 + end.month() as i32 - start.month() as i32 + 1) as usize;
        let category_count = b.categories.iter().filter(|c| categories.is_empty() || categories.contains(c.id.as_str())).count()
            + usize::from(categories.is_empty() || categories.contains(ledger::UNCATEGORIZED_CATEGORY));
        let account_count = b.accounts.iter().filter(|a| selected.is_empty() || selected.contains(a.id.as_str())).count();
        validate_history_workload(month_count, category_count, account_count, 0)?;
        Ok(Scope {
            accounts: b.accounts.iter().map(|a| (a.id.as_str(), a)).collect(),
            selected,
            categories,
            payment_categories: b.categories.iter().filter(|c| c.payment_account().is_some()).map(|c| c.id.as_str()).collect(),
            investment_accounts: crate::investments::invested_accounts(b),
            first: start.format("%Y-%m").to_string(),
            last: end.format("%Y-%m").to_string(),
        })
    }
    /// Whether the filter takes this account (none chosen takes every one).
    pub(crate) fn includes(&self, account_id: &str) -> bool {
        self.selected.is_empty() || self.selected.contains(account_id)
    }
    /// Whether a part counts under the filter's categories (none chosen counts every one). The
    /// filter chooses spending: a part in a category, or one that needs a category. Income, money
    /// to or from Unassigned, has no category to leave out, so it always counts, in cash flow as in
    /// income; leaving out one category of spending never takes the income out of Money in.
    fn counts(&self, flow: ledger::Flow) -> bool {
        match flow {
            ledger::Flow::Income => true,
            ledger::Flow::Opening => false,
            _ if self.categories.is_empty() => true,
            ledger::Flow::Expense(c) => self.categories.contains(c),
            ledger::Flow::Uncategorized => self.categories.contains(ledger::UNCATEGORIZED_CATEGORY),
        }
    }
    /// The budget side of an entry the filter takes, or None: a move within one side of the
    /// budget, an off-budget account's own activity, or an account left out.
    pub(crate) fn side<'e>(&self, t: &'e Transaction) -> Option<Side<'e>> {
        let here = self.accounts[t.account_id.as_str()];
        let side = match t.transfer_account_id.as_deref() {
            Some(peer) => {
                let other = self.accounts[peer];
                if here.on_budget() == other.on_budget() {
                    return None;
                }
                if here.on_budget() {
                    Side { account_id: &t.account_id, direction: 1, investing: self.investment_accounts.contains(peer) }
                } else {
                    Side { account_id: peer, direction: -1, investing: self.investment_accounts.contains(t.account_id.as_str()) }
                }
            }
            None if here.on_budget() => Side { account_id: &t.account_id, direction: 1, investing: false },
            None => return None,
        };
        self.includes(side.account_id).then_some(side)
    }
    /// The money an entry moves into (positive) or out of (negative) the budget's chosen
    /// categories, for Money in and Money out. Starting balances move none.
    pub(crate) fn liquid_flow(&self, t: &Transaction, side: Option<&Side>) -> i64 {
        let here = self.accounts[t.account_id.as_str()];
        if let Some(peer) = t.transfer_account_id.as_deref() {
            let other = self.accounts[peer];
            if here.on_budget() && other.on_budget() && here.in_cash_forecast() != other.in_cash_forecast() {
                let (id, amount) = if here.in_cash_forecast() { (t.account_id.as_str(), t.amount) } else { (peer, -t.amount) };
                return if self.includes(id) && self.categories.is_empty() { amount } else { 0 };
            }
        }
        let Some(side) = side else { return 0 };
        if !self.accounts[side.account_id].in_cash_forecast() || ledger::starting_balance(t) {
            0
        } else if self.categories.is_empty() {
            t.amount * side.direction
        } else {
            t.splits.iter().filter(|p| self.counts(ledger::classify(t, p, p.amount * side.direction)))
                .map(|p| p.amount * side.direction).sum()
        }
    }
    /// What one split of an entry is to the report.
    pub(crate) fn part<'e>(&self, t: &Transaction, side: &Side, part: &'e Split) -> Part<'e> {
        let amount = part.amount * side.direction;
        let flow = ledger::classify(t, part, amount);
        if !self.counts(flow) {
            return Part::Skipped;
        }
        let category = match flow {
            // Taken out of investments to be assigned: whatever the category filter, as income would be.
            ledger::Flow::Income if side.investing => return Part::Invested(-amount),
            ledger::Flow::Income => return Part::Income(amount),
            ledger::Flow::Opening => return Part::Skipped,
            ledger::Flow::Uncategorized => ledger::UNCATEGORIZED_CATEGORY,
            ledger::Flow::Expense(category) => category,
        };
        if self.payment_categories.contains(category) {
            return Part::Skipped;
        }
        // Filtered by category as spending is, and kept out of it, its drill-downs and its counts.
        if side.investing {
            return Part::Invested(-amount);
        }
        Part::Spending { category, amount: -amount }
    }
}

/// One line of spending: a split, from the budget's side, as the report counts it.
pub struct Line<'e> {
    /// The ledger entry: the saved transaction, or the expanded leg of a split transfer.
    pub entry: &'e Transaction,
    /// The original saved record to open, even for an expanded leg.
    pub saved_id: &'e str,
    /// The split's position in the saved record.
    pub ordinal: usize,
    /// The budget account the spending is in, matching the filter's account choice.
    pub account_id: &'e str,
    pub split: &'e Split,
    /// The category, or `ledger::UNCATEGORIZED_CATEGORY` for spending that needs one.
    pub category_id: &'e str,
    /// Spending is positive and refunds negative, exactly as in the report totals.
    pub amount: i64,
}
impl Line<'_> {
    /// Names this line within the current revision: its saved record and its split's position
    /// there. An edit can move lines, so it names nothing across revisions.
    pub fn line_key(&self) -> String {
        format!("{}:{}", self.saved_id, self.ordinal)
    }
    /// The line's subcategory as saved (`Split.extra["subcategoryId"]`), or None for plain spending.
    pub fn subcategory_id(&self) -> Option<&str> {
        self.split.extra.get("subcategoryId").and_then(Value::as_str).filter(|id| !id.is_empty())
    }
    /// The split's own payee, or the transaction's.
    pub fn payee(&self) -> &str {
        ledger::split_payee(self.entry, self.split)
    }
    /// The split's own memo, or the transaction's.
    pub fn memo(&self) -> &str {
        ledger::split_memo(self.entry, self.split)
    }
}

/// Visits every line of spending a report of `f` counts, in the report's order (by date, then by
/// entry), including lines that net to zero. It reads only the entries in the filter's months.
pub fn visit(b: &Budget, f: &Filter, each: impl FnMut(&Line)) -> Result<(), String> {
    visit_parts(b, f, false, each)
}

/// Visits every line of income a report of `f` counts (each month's `incomeSources`), as `visit`
/// does spending: its `category_id` is empty and its `amount` is money received, positive, the
/// opposite of a spending line's sign (money taken back out of income is negative).
pub fn visit_income(b: &Budget, f: &Filter, each: impl FnMut(&Line)) -> Result<(), String> {
    visit_parts(b, f, true, each)
}

fn visit_parts(b: &Budget, f: &Filter, income: bool, mut each: impl FnMut(&Line)) -> Result<(), String> {
    let scope = Scope::new(b, f)?;
    let mut entries: Vec<_> = ledger::entries(b).into_iter()
        .filter(|e| (scope.first.as_str()..=scope.last.as_str()).contains(&&e.transaction.date[..7]))
        .collect();
    entries.sort_by(|a, b| a.transaction.date.cmp(&b.transaction.date).then(a.transaction.id.cmp(&b.transaction.id)));
    for entry in &entries {
        let t: &Transaction = &entry.transaction;
        let Some(side) = scope.side(t) else { continue };
        let saved_id = ledger::saved_id(&entry.transaction);
        for (index, split) in t.splits.iter().enumerate() {
            let (category_id, amount) = match scope.part(t, &side, split) {
                Part::Spending { category, amount } if !income => (category, amount),
                Part::Income(amount) if income => ("", amount),
                _ => continue,
            };
            each(&Line { entry: t, saved_id, ordinal: entry.ordinal(index), account_id: side.account_id, split, category_id, amount });
        }
    }
    Ok(())
}

mod breakdown;
pub use breakdown::{activity, breakdown, csv, protect, Activity, Breakdown, Bucket, CategoryActivity, Children, LineSelector, Request, Row, Selected};
pub(crate) use breakdown::{check_detail, positions, rank};

#[cfg(test)]
mod tests;
