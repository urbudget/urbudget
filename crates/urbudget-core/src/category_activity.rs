//! The lines behind a category's Activity in a month (`categoryActivity`), counted the way the
//! budget counts them (engine.rs): each line with the category in a budget account, and each line
//! of a transfer between a budget account and a tracking one, signed from the budget side. A move
//! between two budget accounts, or two tracking ones, has no Activity, so its lines are left out,
//! and a split transfer counts leg by leg. For an ordinary category the lines add up to the month's
//! Activity. A card payment category's Activity is its card's spending and payments, not lines of
//! its own, so it has none here.
use std::collections::HashMap;

use serde::Serialize;

use crate::domain::{added_order, valid_month, Budget, Transaction};
use crate::{ledger, t};

/// One line of a category's Activity.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// The saved transaction, and the line's place among its splits.
    pub transaction_id: String,
    pub split_index: usize,
    pub date: String,
    /// The line's own payee, else the transaction's; empty when neither has one.
    pub payee: String,
    /// The budget account the money is in.
    pub account_id: String,
    /// A transfer's other side: the tracking account the money came from or went to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_account_id: Option<String>,
    /// The line's own memo, even an empty one, else the transaction's (`ledger::split_memo`, as
    /// Spending shows it).
    pub memo: String,
    /// As the budget sees it: spending below zero.
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Activity {
    /// Newest first, as the register lists them; a transaction's lines last to first.
    pub lines: Vec<Line>,
}

/// `category`'s Activity in `month` ("2026-10"), line by line.
pub fn read(b: &Budget, category: &str, month: &str) -> Result<Activity, String> {
    if !valid_month(month) {
        return Err(t!("Choose a valid month."));
    }
    let found = b.categories.iter().find(|c| c.id == category).ok_or_else(|| t!("Category not found."))?;
    if found.payment_account().is_some() {
        return Err(t!("A card payment category's activity is its card's spending and payments, so it has no lines of its own."));
    }
    let on_budget: HashMap<&str, bool> = b.accounts.iter().map(|a| (a.id.as_str(), a.on_budget())).collect();
    let in_budget = |id: &str| on_budget.get(id).copied().unwrap_or(false);
    // Lines are ordered by the saved transaction they belong to, as the register orders those.
    let saved: HashMap<&str, &Transaction> = b.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut lines: Vec<(&Transaction, Line)> = vec![];
    for entry in ledger::entries(b) {
        let t = &entry.transaction;
        if !t.date.starts_with(month) || t.date.get(7..8) != Some("-") {
            continue;
        }
        let here = in_budget(&t.account_id);
        let (account, other, direction) = match t.transfer_account_id.as_deref() {
            Some(peer) if in_budget(peer) == here => continue,
            Some(peer) if here => (t.account_id.as_str(), Some(peer), 1),
            Some(peer) => (peer, Some(t.account_id.as_str()), -1),
            None if here => (t.account_id.as_str(), None, 1),
            None => continue,
        };
        let id = ledger::saved_id(t);
        let Some(record) = saved.get(id).copied() else { continue };
        for (i, s) in t.splits.iter().enumerate() {
            if s.category_id.as_deref() != Some(category) {
                continue;
            }
            lines.push((record, Line {
                transaction_id: id.to_owned(),
                split_index: entry.ordinal(i),
                date: t.date.clone(),
                payee: ledger::split_payee(t, s).to_owned(),
                account_id: account.to_owned(),
                transfer_account_id: other.map(str::to_owned),
                memo: ledger::split_memo(t, s).to_owned(),
                amount: s.amount * direction,
            }));
        }
    }
    // A stable sort keeps a transaction's lines, and ones added together, in their saved order.
    lines.sort_by(|(x, _), (y, _)| added_order(x, y));
    lines.reverse();
    Ok(Activity { lines: lines.into_iter().map(|(_, line)| line).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Account, AccountKind, Cleared, Split};
    use crate::test_support::{purchase, sample};
    use serde_json::json;

    /// The sample budget (Cash and Card in the budget) with Savings in the budget and a tracked
    /// Brokerage and House.
    fn budget() -> Budget {
        let mut b = sample();
        for (id, kind) in [("brokerage", AccountKind::Tracking), ("house", AccountKind::Tracking), ("savings", AccountKind::Cash)] {
            b.accounts.push(Account { extra: Default::default(), id: id.into(), name: id.into(), kind, opening_balance: 0, archived: false });
        }
        b
    }
    fn spend(id: &str, account: &str, date: &str, amount: i64) -> Transaction {
        Transaction { id: id.into(), account_id: account.into(), date: date.into(), amount,
            splits: vec![Split { extra: Default::default(), category_id: Some("food".into()), amount }], ..purchase() }
    }
    fn transfer(id: &str, from: &str, to: &str, amount: i64) -> Transaction {
        Transaction { transfer_account_id: Some(to.into()), transfer_status: Some(Cleared::Uncleared), ..spend(id, from, "2026-10-12", amount) }
    }
    fn lines(b: &Budget) -> Vec<Line> {
        read(b, "food", "2026-10").unwrap().lines
    }
    fn activity(b: &Budget) -> i64 {
        crate::engine::calculate_at(b, "2026-10", "2026-10").unwrap().categories.iter().find(|c| c.id == "food").unwrap().activity
    }

    #[test]
    fn activity_lines_sum_to_the_rows_activity() {
        let mut b = budget();
        let mut split = spend("split", "cash", "2026-10-03", -9_000);
        split.splits = serde_json::from_value(json!([
            {"categoryId": "food", "amount": -6_000, "memo": "Groceries", "payee": "Market"},
            {"categoryId": null, "amount": -3_000}
        ])).unwrap();
        let mut refund = spend("refund", "card", "2026-10-20", 1_500);
        refund.extra.insert("createdAt".into(), json!("2026-10-20T09:00:00.000Z"));
        b.transactions = vec![
            purchase(),
            spend("cash", "cash", "2026-10-02", -2_000),
            split,
            refund,
            transfer("to-brokerage", "cash", "brokerage", -4_000),
            spend("tracked", "brokerage", "2026-10-05", -700),
            spend("september", "cash", "2026-09-30", -1_000),
        ];
        crate::domain::validate(&b).unwrap();
        let seen = lines(&b);
        assert_eq!(seen.iter().map(|l| l.amount).sum::<i64>(), activity(&b));
        assert_eq!(activity(&b), -5_000 - 2_000 - 6_000 + 1_500 - 4_000);
        // Newest first: by date, then by when each was added.
        let order: Vec<(&str, usize)> = seen.iter().map(|l| (l.transaction_id.as_str(), l.split_index)).collect();
        assert_eq!(order, [("refund", 0), ("tx", 0), ("to-brokerage", 0), ("split", 0), ("cash", 0)]);
        let line = seen.iter().find(|l| l.transaction_id == "split").unwrap();
        assert_eq!((line.payee.as_str(), line.memo.as_str(), line.account_id.as_str()), ("Market", "Groceries", "cash"));
        // A line's empty memo is its own, as Spending shows it, not the transaction's.
        let mut emptied = b.clone();
        let t = emptied.transactions.iter_mut().find(|t| t.id == "split").unwrap();
        t.memo = "Weekly shop".into();
        t.splits[0].extra.insert("memo".into(), json!(""));
        let line = lines(&emptied).into_iter().find(|l| l.transaction_id == "split").unwrap();
        assert_eq!(line.memo, "");
        let filter = crate::reports::Filter { from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![], category_ids: vec![] };
        let mut spent = vec![];
        crate::spending::visit(&emptied, &filter, |l| if l.saved_id == "split" { spent.push(l.memo().to_owned()) }).unwrap();
        assert_eq!(spent, ["", "Weekly shop"], "Spending shows the line's own empty memo, and the other line the transaction's");
        assert_eq!(serde_json::to_value(&seen[1]).unwrap(), json!({"transactionId": "tx", "splitIndex": 0, "date": "2026-10-15",
            "payee": "Shop", "accountId": "card", "memo": "", "amount": -5_000}));
    }

    #[test]
    fn transfer_lines_signed_from_budget_side() {
        let mut b = budget();
        b.transactions = vec![transfer("out", "cash", "brokerage", -4_000), transfer("in", "brokerage", "cash", -2_500)];
        let seen = lines(&b);
        let line = |id: &str| seen.iter().find(|l| l.transaction_id == id).unwrap();
        // Money out of Cash to the brokerage: spending, in Cash.
        assert_eq!((line("out").account_id.as_str(), line("out").transfer_account_id.as_deref(), line("out").amount), ("cash", Some("brokerage"), -4_000));
        // Recorded on the brokerage's side, leaving it: money into Cash.
        assert_eq!((line("in").account_id.as_str(), line("in").transfer_account_id.as_deref(), line("in").amount), ("cash", Some("brokerage"), 2_500));
        assert_eq!(seen.iter().map(|l| l.amount).sum::<i64>(), activity(&b));
    }

    #[test]
    fn between_budget_accounts_left_out() {
        let mut b = budget();
        b.transactions = vec![transfer("to-savings", "cash", "savings", -4_000), transfer("card-payment", "cash", "card", -1_000),
            transfer("tracked", "brokerage", "house", -100)];
        crate::domain::validate(&b).unwrap();
        assert!(lines(&b).is_empty());
        assert_eq!(activity(&b), 0);
    }

    #[test]
    fn split_transfer_legs_counted_per_leg() {
        let mut b = budget();
        let mut t = spend("mixed", "cash", "2026-10-08", -10_000);
        t.splits = serde_json::from_value(json!([
            {"categoryId": "food", "amount": -6_000},
            {"categoryId": "food", "amount": -3_000, "transferAccountId": "brokerage", "transferStatus": "uncleared", "memo": "Invested"},
            {"categoryId": "food", "amount": -1_000, "transferAccountId": "savings", "transferStatus": "uncleared"}
        ])).unwrap();
        b.transactions = vec![t];
        crate::domain::validate(&b).unwrap();
        let seen = lines(&b);
        // The leg to savings moves money within the budget: no Activity. The others count on their own.
        let legs: Vec<(usize, Option<&str>, i64, &str)> = seen.iter().map(|l| (l.split_index, l.transfer_account_id.as_deref(), l.amount, l.memo.as_str())).collect();
        assert_eq!(legs, [(1, Some("brokerage"), -3_000, "Invested"), (0, None, -6_000, "")]);
        assert_eq!(seen.iter().map(|l| l.amount).sum::<i64>(), activity(&b));
    }

    #[test]
    fn payment_category_refused() {
        let mut b = budget();
        b.transactions = vec![purchase()];
        assert!(read(&b, "payment", "2026-10").is_err());
        assert_eq!(read(&b, "missing", "2026-10").unwrap_err(), t!("Category not found."));
        assert!(read(&b, "food", "2026-13").is_err());
        let via_read = crate::commands::read(&b, "categoryActivity", &json!({"categoryId": "food", "month": "2026-10"})).unwrap();
        assert_eq!(via_read["lines"][0]["transactionId"], "tx");
    }
}
