//! The report and its details exactly as they were worked out before the shared spending visitor
//! (`spending.rs`), kept only as a test oracle: the visitor must give the same answers.
#![allow(clippy::all)]
use super::{cash_age_history, span, Filter, Month, PayeeTotal, Report};
use crate::{domain::*, ledger, t};
use chrono::{Datelike, Months};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The detail row before it had a line key and a subcategory.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Contribution {
    pub transaction_id: String,
    pub date: String,
    pub account_id: String,
    pub category_id: String,
    pub payee: String,
    pub memo: String,
    pub amount: i64,
}
/// Drilldowns visit the same accounting-filtered parts as totals, including split
/// transfers, refunds, payment exclusions and the original saved record identity.
/// Ordinary reports avoid allocating these rows.
pub(crate) fn details(b: &Budget, f: &Filter, dimension: &str, key: &str) -> Result<Vec<Contribution>, String> {
    if !matches!(dimension, "category" | "payee" | "day") {
        return Err(t!("Choose a category, payee or day for the report detail."));
    }
    let mut rows = vec![];
    calculate_with(b, f, |t, saved_id, account_id, part, category_id, amount| {
        let payee = ledger::split_payee(t, part);
        let matches = match dimension { "category" => category_id == key, "payee" => payee == key, _ => t.date == key };
        if matches && amount != 0 {
            rows.push(Contribution {
                transaction_id: saved_id.into(), date: t.date.clone(), account_id: account_id.into(),
                category_id: category_id.into(), payee: payee.into(),
                memo: part.extra.get("memo").and_then(serde_json::Value::as_str).unwrap_or(&t.memo).into(), amount,
            });
        }
    })?;
    Ok(rows)
}
pub(crate) fn calculate(b: &Budget, f: &Filter) -> Result<Report, String> {
    calculate_with(b, f, |_, _, _, _, _, _| {})
}
/// Whether a part counts under a report's categories (`Filter::category_ids`, empty for all).
/// The filter chooses spending: a part in a category, or one that needs a category. Income, money
/// to or from Unassigned, has no category to leave out, so it always counts, in cash flow as in
/// `income`; leaving out one category of spending never takes the income out of Money in.
fn counts_under(cats: &HashSet<&str>, flow: ledger::Flow) -> bool {
    match flow {
        ledger::Flow::Income => true,
        ledger::Flow::Opening => false,
        _ if cats.is_empty() => true,
        ledger::Flow::Expense(c) => cats.contains(c),
        ledger::Flow::Uncategorized => cats.contains(ledger::UNCATEGORIZED_CATEGORY),
    }
}
pub(crate) fn calculate_with(b: &Budget, f: &Filter, mut contribution: impl FnMut(&Transaction, &str, &str, &Split, &str, i64)) -> Result<Report, String> {
    validate(b)?;
    let (mut current, end) = span(f)?;
    let selected: HashSet<_> = f.account_ids.iter().map(String::as_str).collect();
    let cats: HashSet<_> = f.category_ids.iter().map(String::as_str).collect();
    let include = |id: &str| selected.is_empty() || selected.contains(id);
    let month_count = ((end.year() - current.year()) * 12 + end.month() as i32 - current.month() as i32 + 1) as usize;
    let category_count = b.categories.iter().filter(|c| cats.is_empty() || cats.contains(c.id.as_str())).count()
        + usize::from(cats.is_empty() || cats.contains(ledger::UNCATEGORIZED_CATEGORY));
    validate_history_workload(month_count, category_count, b.accounts.iter().filter(|a| include(&a.id)).count(), 0)?;
    let accounts: HashMap<_, _> = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    let payment_categories: HashSet<_> = b.categories.iter().filter(|c| c.payment_account().is_some())
        .map(|c| c.id.as_str()).collect();
    let investment_accounts = crate::investments::invested_accounts(b);
    let mut entries = ledger::transactions(b);
    // Share the chronological ledger with cash aging, and visit each entry only once
    // for period totals and running balances instead of rescanning history each month.
    entries.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
    let mut pending = entries.iter().peekable();
    let mut months = vec![];
    let mut total = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut payees: BTreeMap<String, PayeeTotal> = BTreeMap::new();
    let mut payee_transactions: HashMap<String, HashSet<String>> = HashMap::new();
    let mut spending_transactions = HashSet::new();
    let mut days = BTreeMap::new();
    let mut income = 0;
    let mut spending = 0;
    let mut invested = 0;
    let mut opening_accounts: BTreeMap<_, _> = b
        .accounts
        .iter()
        .filter(|a| include(&a.id))
        .map(|a| (a.id.clone(), a.opening_balance))
        .collect();
    let first = current.format("%Y-%m").to_string();
    while let Some(t) = pending.next_if(|t| t.date[..7] < first[..]) {
        if let Some(n) = opening_accounts.get_mut(&t.account_id) {
            *n += t.amount;
        }
        if let Some(other) = t.transfer_account_id.as_ref() {
            if let Some(n) = opening_accounts.get_mut(other) {
                *n -= t.amount;
            }
        }
    }
    let mut balances = opening_accounts.clone();
    // An investment account's balance is net of what it has borrowed from its broker: that loan
    // is a debt, and the holdings it bought are assets in full.
    let held: Vec<_> = crate::investments::read(b)
        .into_iter()
        .filter(|h| include(&h.account_id) && accounts.get(h.account_id.as_str()).is_some_and(|a| a.in_net_worth()))
        .collect();
    let margin_at = |month: &str| -> BTreeMap<String, i64> {
        held.iter().map(|h| (h.account_id.clone(), crate::investment_stats::margin(h, month))).filter(|(_, owed)| *owed > 0).collect()
    };
    let opening_margin = current.checked_sub_months(Months::new(1)).map(|before| margin_at(&before.format("%Y-%m").to_string())).unwrap_or_default();
    while current <= end {
        let month = current.format("%Y-%m").to_string();
        let mut row = Month {
            month: month.clone(),
            income: 0,
            spending: 0,
            invested: 0,
            net_income: 0,
            assets: 0,
            debt: 0,
            net_worth: 0,
            market: 0,
            inflow: 0,
            outflow: 0,
            categories: BTreeMap::new(),
            income_sources: BTreeMap::new(),
            accounts: BTreeMap::new(),
            margin: margin_at(&month),
        };
        while let Some(t) = pending.next_if(|t| t.date[..7] <= month[..]) {
            if let Some(n) = balances.get_mut(&t.account_id) {
                *n += t.amount;
                if crate::investments::market_change(t) && accounts[t.account_id.as_str()].in_net_worth() {
                    row.market += t.amount;
                }
            }
            if let Some(other) = t.transfer_account_id.as_ref() {
                if let Some(n) = balances.get_mut(other) {
                    *n -= t.amount;
                }
            }
            let a = accounts[t.account_id.as_str()];
            let mut direction = 1;
            // Money moved between the budget and an investment account: in neither spending
            // nor income, but in `invested`.
            let mut investing = false;
            let budget_id = if let Some(peer) = t.transfer_account_id.as_ref() {
                let other = accounts[peer.as_str()];
                if a.on_budget() == other.on_budget() {
                    continue;
                }
                if a.on_budget() {
                    investing = investment_accounts.contains(peer.as_str());
                    &t.account_id
                } else {
                    direction = -1;
                    investing = investment_accounts.contains(t.account_id.as_str());
                    peer
                }
            } else {
                if !a.on_budget() {
                    continue;
                }
                &t.account_id
            };
            if !include(budget_id) {
                continue;
            }
            // Starting balances initialize the ledger rather than period cash flow.
            let flow: i64 = if ledger::starting_balance(t) { 0 } else if cats.is_empty() {
                t.amount * direction
            } else {
                t.splits.iter().filter(|p| counts_under(&cats, ledger::classify(t, p, p.amount * direction)))
                    .map(|p| p.amount * direction).sum()
            };
            if flow > 0 {
                row.inflow += flow;
            } else {
                row.outflow -= flow;
            }
            for part in &t.splits {
                let amount = part.amount * direction;
                let payee_name = ledger::split_payee(t, part);
                let flow = ledger::classify(t, part, amount);
                if !counts_under(&cats, flow) { continue; }
                let category = match flow {
                    // Taken out of investments to be assigned: whatever the category filter, as income would be.
                    ledger::Flow::Income if investing => {
                        row.invested -= amount;
                        continue;
                    }
                    ledger::Flow::Income => {
                        row.income += amount;
                        *row.income_sources.entry(payee_name.to_owned()).or_default() += amount;
                        continue;
                    }
                    ledger::Flow::Opening => continue,
                    ledger::Flow::Uncategorized => ledger::UNCATEGORIZED_CATEGORY,
                    ledger::Flow::Expense(category) => category,
                };
                if payment_categories.contains(category) { continue; }
                // Filtered by category as spending is, and kept out of it, its drill-downs and its counts.
                if investing {
                    row.invested -= amount;
                    continue;
                }
                contribution(t, ledger::saved_id(t), budget_id, part, category, -amount);
                *row.categories.entry(category.to_owned()).or_default() -= amount;
                row.spending -= amount;
                if amount != 0 {
                    let payee = payees.entry(payee_name.to_owned()).or_default();
                    payee.amount -= amount;
                    *payee.by_category.entry(category.to_owned()).or_default() -= amount;
                    let parent = ledger::saved_id(t).to_owned();
                    payee_transactions.entry(payee_name.to_owned()).or_default().insert(parent.clone());
                    spending_transactions.insert(parent);
                    *days.entry(t.date.clone()).or_default() -= amount;
                }
            }
        }
        // Accounts opted out of net worth still report their balances, but not as assets or debt.
        // What an account owes on margin is debt, and its balance without that is what it holds.
        let counted = || {
            balances
                .iter()
                .filter(|(id, _)| accounts.get(id.as_str()).is_some_and(|a| a.in_net_worth()))
                .map(|(id, n)| *n + row.margin.get(id).copied().unwrap_or(0))
        };
        let borrowed: i64 = row.margin.values().sum();
        row.assets = counted().filter(|n| *n > 0).sum();
        row.debt = borrowed - counted().filter(|n| *n < 0).sum::<i64>();
        row.net_worth = row.assets - row.debt;
        row.accounts = balances.clone();
        row.net_income = row.income - row.spending;
        for (k, v) in &row.categories {
            *total.entry(k.clone()).or_default() += v;
        }
        for (k, v) in &row.income_sources {
            *sources.entry(k.clone()).or_default() += v;
        }
        income += row.income;
        spending += row.spending;
        invested += row.invested;
        months.push(row);
        current = current
            .checked_add_months(Months::new(1))
            .ok_or_else(|| t!("Invalid date"))?;
    }
    let range: Vec<String> = months.iter().map(|m| m.month.clone()).collect();
    let (age_of_money, age_of_money_by_month) = cash_age_history(b, &entries, &accounts, &range, &f.to);
    for (payee, total) in &mut payees {
        total.count = payee_transactions.get(payee).map_or(0, |ids| ids.len() as i64);
        // The most spent, the first by id when two tie.
        total.category = total.by_category.iter().filter(|(_, n)| **n > 0).fold(None::<(&String, i64)>, |best, (id, n)| match best {
            Some((_, most)) if most >= *n => best,
            _ => Some((id, *n)),
        }).map(|(id, _)| id.clone());
    }
    Ok(Report {
        months,
        categories: total,
        income_sources: sources,
        payees,
        days,
        income,
        spending,
        invested,
        transaction_count: spending_transactions.len(),
        age_of_money,
        opening_accounts,
        opening_margin,
        age_of_money_by_month,
    })
}
