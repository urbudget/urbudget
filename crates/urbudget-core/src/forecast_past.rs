//! The days up to today in the Forecast's calendar (`forecast` with `from`): what came into and
//! went out of the chosen budget accounts each day, from what's entered. Each leg of a transfer
//! counts on its own account's side, a split transfer's legs too, and a move between two of the
//! chosen accounts is neither money in nor out, so it's left out. Each day also says what made it up
//! (`entries`), for the calendar to explain a day that's picked.
use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use crate::domain::{valid_date, Budget};
use crate::{ledger, t};

/// One day's money in and out, each at least zero, and the entries they add up from.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PastDay {
    pub date: String,
    pub money_in: i64,
    pub money_out: i64,
    pub entries: Vec<PastEntry>,
}

/// What an entry brought into (+) or took out of (-) one of the chosen accounts.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PastEntry {
    /// The saved transaction it's of; a split transfer's legs share it.
    pub transaction_id: String,
    pub payee: String,
    pub amount: i64,
    pub account_id: String,
    /// The account at the other end of a transfer, which isn't one of the chosen ones.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_id: Option<String>,
    /// The category, when all of it is in one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
}

/// Each day from `from` through `today` (or `through`, when that's earlier) on which money moved in
/// or out of `account_ids` (every budget account when empty), in date order.
pub fn past_days(b: &Budget, from: &str, today: &str, through: &str, account_ids: &[String]) -> Result<Vec<PastDay>, String> {
    if ![from, today, through].iter().all(|d| valid_date(d)) {
        return Err(t!("Choose valid dates."));
    }
    let last = today.min(through);
    let chosen: HashSet<&str> = b.accounts.iter()
        .filter(|a| a.in_cash_forecast() && (account_ids.is_empty() || account_ids.contains(&a.id)))
        .map(|a| a.id.as_str()).collect();
    let mut days: BTreeMap<String, (i128, i128, Vec<PastEntry>)> = BTreeMap::new();
    for t in ledger::transactions(b) {
        if t.date.as_str() < from || t.date.as_str() > last {
            continue;
        }
        let peer = t.transfer_account_id.as_deref();
        let sides = std::iter::once((t.account_id.as_str(), t.amount, peer))
            .chain(peer.map(|other| (other, -t.amount, Some(t.account_id.as_str()))));
        for (account, amount, other) in sides {
            if amount == 0 || !chosen.contains(account) || other.is_some_and(|o| chosen.contains(o)) {
                continue;
            }
            let day = days.entry(t.date.clone()).or_default();
            if amount > 0 { day.0 += i128::from(amount) } else { day.1 -= i128::from(amount) }
            let category = t.splits.first().and_then(|s| s.category_id.as_ref());
            day.2.push(PastEntry {
                transaction_id: ledger::saved_id(&t).to_owned(),
                payee: t.payee.clone(),
                amount,
                account_id: account.to_owned(),
                peer_id: other.map(str::to_owned),
                category_id: category.filter(|c| t.splits.iter().all(|s| s.category_id.as_ref() == Some(*c))).cloned(),
            });
        }
    }
    let safe = |n: i128| i64::try_from(n).ok().filter(|n| crate::domain::valid_money(*n))
        .ok_or_else(|| t!("Forecast totals exceed the safe numeric range."));
    days.into_iter().map(|(date, (money_in, money_out, entries))| Ok(PastDay { date, money_in: safe(money_in)?, money_out: safe(money_out)?, entries })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Account, AccountKind, Cleared, Split, Transaction};
    use crate::test_support::{purchase, sample};
    use serde_json::json;

    /// The sample budget (Cash and Card in the budget) with Savings in the budget and a tracked
    /// Brokerage.
    fn budget() -> Budget {
        let mut b = sample();
        for (id, kind) in [("savings", AccountKind::Cash), ("brokerage", AccountKind::Tracking)] {
            b.accounts.push(Account { extra: Default::default(), id: id.into(), name: id.into(), kind, opening_balance: 0, archived: false });
        }
        b
    }
    fn entry(id: &str, account: &str, date: &str, amount: i64, to: Option<&str>) -> Transaction {
        Transaction { id: id.into(), account_id: account.into(), date: date.into(), amount,
            transfer_account_id: to.map(str::to_owned), transfer_status: to.map(|_| Cleared::Uncleared),
            splits: vec![Split { extra: Default::default(), category_id: Some("food".into()), amount }], ..purchase() }
    }
    fn day(date: &str, money_in: i64, money_out: i64) -> (String, i64, i64) {
        (date.into(), money_in, money_out)
    }
    /// Each day's money in and out, once its entries are known to add up to them.
    fn past_days(b: &Budget, from: &str, today: &str, through: &str, account_ids: &[String]) -> Result<Vec<(String, i64, i64)>, String> {
        Ok(super::past_days(b, from, today, through, account_ids)?.into_iter().map(|d| {
            assert_eq!(d.entries.iter().map(|e| e.amount.max(0)).sum::<i64>(), d.money_in, "{}", d.date);
            assert_eq!(d.entries.iter().map(|e| (-e.amount).max(0)).sum::<i64>(), d.money_out, "{}", d.date);
            (d.date, d.money_in, d.money_out)
        }).collect())
    }

    #[test]
    fn past_days_count_in_and_out_and_leave_out_moves_between_budget_accounts() {
        let mut b = budget();
        b.transactions = vec![
            entry("pay", "cash", "2026-10-01", 300_000, None),
            entry("rent", "cash", "2026-10-01", -120_000, None),
            entry("groceries", "card", "2026-10-03", -5_000, None),
            entry("to-savings", "cash", "2026-10-04", -50_000, Some("savings")),
            entry("card-payment", "cash", "2026-10-05", -5_000, Some("card")),
            // From the tracked brokerage into Savings: money in, recorded on the brokerage's side.
            entry("sold", "brokerage", "2026-10-06", -20_000, Some("savings")),
            entry("tracked", "brokerage", "2026-10-07", -700, None),
            entry("today", "cash", "2026-10-10", -1_000, None),
            entry("later", "cash", "2026-10-12", -1_000, None),
        ];
        crate::domain::validate(&b).unwrap();
        assert_eq!(past_days(&b, "2026-10-01", "2026-10-10", "2026-10-31", &[]).unwrap(), [
            day("2026-10-01", 300_000, 120_000),
            day("2026-10-03", 0, 5_000),
            day("2026-10-06", 20_000, 0),
            day("2026-10-10", 0, 1_000),
        ]);
        // With only Cash chosen, a move to Savings or the card leaves it.
        assert_eq!(past_days(&b, "2026-10-04", "2026-10-10", "2026-10-31", &["cash".into()]).unwrap(), [
            day("2026-10-04", 0, 50_000),
            day("2026-10-05", 0, 5_000),
            day("2026-10-10", 0, 1_000),
        ]);
        // Through the forecast read, only when `from` is asked for.
        let params = json!({"today": "2026-10-10", "through": "2026-10-31"});
        assert!(crate::commands::read(&b, "forecast", &params).unwrap().get("pastDays").is_none());
        let mut with_from = params.clone();
        with_from["from"] = json!("2026-10-06");
        let read = crate::commands::read(&b, "forecast", &with_from).unwrap();
        // What made each up: the sale from the account outside the budget, and today's spending.
        let payee = purchase().payee;
        assert_eq!(read["pastDays"], json!([
            {"date": "2026-10-06", "moneyIn": 20_000, "moneyOut": 0, "entries": [
                {"transactionId": "sold", "payee": payee, "amount": 20_000, "accountId": "savings", "peerId": "brokerage", "categoryId": "food"}]},
            {"date": "2026-10-10", "moneyIn": 0, "moneyOut": 1_000, "entries": [
                {"transactionId": "today", "payee": payee, "amount": -1_000, "accountId": "cash", "categoryId": "food"}]},
        ]));
        assert_eq!(read["events"], crate::commands::read(&b, "forecast", &params).unwrap()["events"]);
        assert!(past_days(&b, "2026-10-32", "2026-10-10", "2026-10-31", &[]).is_err());
    }

    #[test]
    fn past_days_for_a_month_before_today() {
        let mut b = budget();
        b.transactions = vec![
            entry("september", "cash", "2026-09-30", -2_000, None),
            entry("august", "cash", "2026-08-31", -3_000, None),
            entry("october", "cash", "2026-10-02", -4_000, None),
        ];
        assert_eq!(past_days(&b, "2026-09-01", "2026-10-10", "2026-09-30", &[]).unwrap(), [day("2026-09-30", 0, 2_000)]);
        // A month wholly before today has no events, only its days.
        let read = crate::commands::read(&b, "forecast", &json!({"today": "2026-10-10", "through": "2026-09-30", "from": "2026-09-01"})).unwrap();
        assert_eq!(read["pastDays"][0]["moneyOut"], json!(2_000));
        assert_eq!(read["pastDays"].as_array().unwrap().len(), 1);
        assert_eq!(read["events"], json!([]));
        // Without `from`, a range ending before today is still refused.
        assert!(crate::commands::read(&b, "forecast", &json!({"today": "2026-10-10", "through": "2026-09-30"})).is_err());
        // A start after the last day has nothing.
        assert!(past_days(&b, "2026-10-11", "2026-10-10", "2026-10-31", &[]).unwrap().is_empty());
    }

    #[test]
    fn split_transfer_legs() {
        let mut b = budget();
        let mut t = entry("mixed", "cash", "2026-10-08", -10_000, None);
        t.splits = serde_json::from_value(json!([
            {"categoryId": "food", "amount": -6_000},
            {"categoryId": null, "amount": -3_000, "transferAccountId": "savings", "transferStatus": "uncleared"},
            {"categoryId": "food", "amount": -1_000, "transferAccountId": "brokerage", "transferStatus": "uncleared"}
        ])).unwrap();
        let mut back = entry("back", "savings", "2026-10-09", 2_500, None);
        back.splits = serde_json::from_value(json!([
            {"categoryId": null, "amount": 1_500, "transferAccountId": "cash", "transferStatus": "uncleared"},
            {"categoryId": "food", "amount": 1_000}
        ])).unwrap();
        b.transactions = vec![t, back];
        crate::domain::validate(&b).unwrap();
        // The leg to Savings stays within the budget; the spending and the leg to the brokerage go out.
        assert_eq!(past_days(&b, "2026-10-01", "2026-10-10", "2026-10-31", &[]).unwrap(), [
            day("2026-10-08", 0, 7_000),
            day("2026-10-09", 1_000, 0),
        ]);
        // Its legs are the saved transaction's; a leg to an account outside the budget says which.
        let read = super::past_days(&b, "2026-10-08", "2026-10-08", "2026-10-08", &[]).unwrap();
        assert_eq!(read[0].entries.iter().map(|e| (e.transaction_id.as_str(), e.amount, e.peer_id.as_deref(), e.category_id.as_deref())).collect::<Vec<_>>(),
            [("mixed", -6_000, None, Some("food")), ("mixed", -1_000, Some("brokerage"), Some("food"))]);
        // A purchase split between categories is in none of them.
        let mut shop = entry("shop", "cash", "2026-10-07", -900, None);
        shop.splits = vec![Split { extra: Default::default(), category_id: Some("food".into()), amount: -500 }, Split { extra: Default::default(), category_id: None, amount: -400 }];
        let mut split = b.clone();
        split.transactions.push(shop);
        assert_eq!(super::past_days(&split, "2026-10-07", "2026-10-07", "2026-10-07", &[]).unwrap()[0].entries[0].category_id, None);
        // With Cash alone, what each day moved to Savings goes out of Cash too.
        assert_eq!(past_days(&b, "2026-10-01", "2026-10-10", "2026-10-31", &["cash".into()]).unwrap(), [
            day("2026-10-08", 0, 10_000),
            day("2026-10-09", 0, 1_500),
        ]);
    }
}
