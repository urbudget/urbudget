//! Practice: a budget to try things in, and the tasks Learn sets in it
//! (docs/plans/learn-the-method-2.md, part 4). The practice budget is the sample budget every
//! app can make; a task is done when the budget shows it happened. What the person added is
//! told apart from the sample's own entries by id: the sample's all start with "sample-".
use serde::Serialize;
use serde_json::json;

use crate::domain::{AccountKind, Budget};
use crate::engine;
use crate::ledger::{self, Flow};
use crate::t;

/// The sample budget for `month`: three accounts with a card, ten categories in three groups,
/// and a few purchases, one of them more than its category had. Nothing is dated after `today`.
pub fn sample_budget(month: &str, today: Option<&str>, name: Option<String>, currency: Option<String>) -> Result<Budget, String> {
    if !crate::domain::valid_month(month) {
        return Err(t!("Invalid sample budget month"));
    }
    let name = name.unwrap_or_else(|| t!("Sample budget"));
    let currency = currency.unwrap_or_else(|| "SAR".into());
    // Nothing is dated after today: a sample made on the 3rd has no purchases waiting for the 13th.
    
    let last = today
        .and_then(|date| date.strip_prefix(&format!("{month}-")))
        .and_then(|day| day.parse::<u32>().ok())
        .filter(|day| (1..=31).contains(day));
    let purchase = |id: &str, day: u32, account: &str, payee: String, amount: i64, category: &str, memo: String| {
        json!({"id":id,"date":format!("{month}-{:02}", last.map_or(day, |last| day.min(last))),"accountId":account,"payee":payee,"memo":memo,
            "amount":amount,"status":"cleared","splits":[{"categoryId":category,"amount":amount}],"transferAccountId":null,"transferStatus":null})
    };
    let (essentials, joys, ahead) = (t!("Essentials"), t!("Everyday joys"), t!("Saving for later"));
    let market = t!("Neighborhood market");
    let assigned: [(&str, i64); 10] = [
        ("sample-card-payment", 150000), ("sample-rent", 500000), ("sample-groceries", 180000), ("sample-bills", 65000),
        ("sample-transport", 50000), ("sample-dining", 120000), ("sample-coffee", 30000), ("sample-gifts", 50000),
        ("sample-travel", 200000), ("sample-emergency", 4500000),
    ];
    serde_json::from_value(json!({
        "schemaVersion": 2, "name": name, "currency": currency,
        "accounts": [
            {"id":"sample-checking","name":t!("Everyday account"),"kind":"cash","accountType":"checking","openingBalance":1850000,"archived":false},
            {"id":"sample-savings","name":t!("Savings"),"kind":"cash","accountType":"savings","openingBalance":4250000,"archived":false},
            {"id":"sample-card","name":t!("Credit card"),"kind":"credit","accountType":"creditCard","openingBalance":-150000,"archived":false}
        ],
        "categories": [
            // The group every app keeps card payment categories in, under the name they all use.
            {"id":"sample-card-payment","name":t!("Credit card"),"group":"Credit Card Payments","target":0,"paymentAccountId":"sample-card"},
            {"id":"sample-rent","name":t!("Rent"),"group":essentials,"target":500000},
            {"id":"sample-groceries","name":t!("Groceries"),"group":essentials,"target":180000},
            {"id":"sample-bills","name":t!("Bills & utilities"),"group":essentials,"target":65000},
            {"id":"sample-transport","name":t!("Getting around"),"group":essentials,"target":50000},
            {"id":"sample-dining","name":t!("Dining out"),"group":joys,"target":120000},
            {"id":"sample-coffee","name":t!("Coffee & snacks"),"group":joys,"target":30000},
            {"id":"sample-gifts","name":t!("Gifts"),"group":joys,"target":50000},
            {"id":"sample-travel","name":t!("Next adventure"),"group":ahead,"target":200000},
            {"id":"sample-emergency","name":t!("Peace of mind"),"group":ahead,"target":1000000}
        ],
        "assignments": assigned.iter().map(|(category, amount)| json!({"month":month,"categoryId":category,"amount":amount})).collect::<Vec<_>>(),
        "transactions": [
            purchase("sample-rent-paid", 2, "sample-checking", t!("Home"), -500000, "sample-rent", t!("Monthly rent")),
            purchase("sample-market", 4, "sample-card", market.clone(), -28750, "sample-groceries", t!("The weekly shop")),
            purchase("sample-cafe", 6, "sample-card", t!("Little café"), -2600, "sample-coffee", String::new()),
            purchase("sample-electricity", 8, "sample-checking", t!("Electricity"), -31840, "sample-bills", String::new()),
            purchase("sample-dinner", 10, "sample-card", t!("Dinner with friends"), -18500, "sample-dining", String::new()),
            // More than Gifts was given: the one overspent category.
            purchase("sample-gift", 12, "sample-checking", t!("A thoughtful something"), -57500, "sample-gifts", t!("Birthday gift")),
            purchase("sample-market-again", 13, "sample-card", market, -19225, "sample-groceries", String::new())
        ]
    })).map_err(|error| error.to_string())
}

/// The practice budget: the sample under the name Practice.
pub fn practice_budget(month: &str, today: &str, currency: Option<String>) -> Result<Budget, String> {
    sample_budget(month, Some(today), Some(t!("Practice")), currency)
}

/// Whether each practice task is done, in Learn's order (`content::task_words`). `month` is
/// today's.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskState {
    pub id: &'static str,
    pub done: bool,
}

pub const TASKS: [&str; 10] = ["assignAll", "cover", "cardBuy", "cardPay", "cardOver", "cashOver", "savings", "target", "refund", "ahead"];

pub fn tasks(budget: &Budget, month: &str) -> Result<Vec<TaskState>, String> {
    let summary = engine::calculate(budget, month)?;
    let account = |id: &str| budget.accounts.iter().find(|a| a.id == id);
    let is = |id: &str, kind: AccountKind| account(id).is_some_and(|a| a.kind == kind && a.on_budget());
    let savings = |id: &str| account(id).is_some_and(|a| a.on_budget() && a.extra.get("accountType").and_then(|v| v.as_str()) == Some("savings"));
    let spending = |id: &str| budget.categories.iter().any(|c| c.id == id && c.payment_account().is_none());
    // What the person added, this month.
    let added: Vec<_> = budget.transactions.iter().filter(|t| !t.id.starts_with("sample-") && t.date.starts_with(month)).collect();
    let spent_from = |kind: AccountKind| {
        added.iter().filter(|t| t.transfer_account_id.is_none() && is(&t.account_id, kind)).flat_map(|t| t.splits.iter()).filter_map(|s| {
            (s.amount < 0).then_some(s.category_id.as_deref()?).filter(|id| spending(id))
        }).collect::<Vec<_>>()
    };
    let row = |id: &str| summary.categories.iter().find(|c| c.id == id);
    let cash_over = |id: &str| row(id).is_some_and(|c| -c.available - c.credit_overspending > 0);
    let transfer = |pair: &dyn Fn(&str, &str) -> bool| {
        added.iter().any(|t| t.transfer_account_id.as_deref().is_some_and(|other| pair(&t.account_id, other) || pair(other, &t.account_id)))
    };
    // Any version of a target counts: the base or a change from a later month (target_changes.rs).
    let versions: Vec<_> = budget.categories.iter().map(|c| (c, crate::target_changes::Versions::of(c))).collect();
    let yearly = versions.iter().filter(|(c, _)| c.payment_account().is_none()).flat_map(|(c, v)| v.all(c)).any(|c| {
        c.extra.get("goal").is_some_and(|g| {
            let cadence = g["goal_cadence"].as_i64().unwrap_or(1);
            let every = g["goal_cadence_frequency"].as_i64().unwrap_or(1);
            // By a date (a balance by then, or once by its date), every year or two, or every few months.
            let dated = cadence == 0 && g["goal_target_date"].as_str().is_some_and(|d| !d.is_empty());
            g["goal_type"] == "TBD" || dated || cadence >= 3 || (cadence == 1 && every > 1)
        })
    });
    let done = |id: &str| match id {
        "assignAll" => summary.ready_to_assign == 0,
        "cover" => summary.categories.iter().all(|c| c.available >= 0),
        "cardBuy" => !spent_from(AccountKind::Credit).is_empty(),
        "cardPay" => transfer(&|a, b| is(a, AccountKind::Cash) && is(b, AccountKind::Credit)),
        "cardOver" => summary.categories.iter().any(|c| c.credit_overspending > 0),
        "cashOver" => spent_from(AccountKind::Cash).iter().any(|id| cash_over(id)),
        "savings" => transfer(&|a, b| is(a, AccountKind::Cash) && !savings(a) && savings(b)),
        "target" => yearly,
        "refund" => added.iter().any(|t| {
            t.transfer_account_id.is_none()
                && account(&t.account_id).is_some_and(|a| a.on_budget())
                && t.splits.iter().any(|s| s.amount > 0 && s.category_id.as_deref().is_some_and(|id| spending(id)) && ledger::classify(t, s, s.amount) != Flow::Income)
        }),
        // Held from this month's Unassigned, so next month isn't left short.
        "ahead" => budget.assignments.iter().any(|a| a.month.as_str() > month && a.amount != 0) && summary.future_ready_to_assign >= 0,
        _ => false,
    };
    Ok(TASKS.iter().map(|id| TaskState { id, done: done(id) }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Assignment, Cleared, Split, Transaction};

    const MONTH: &str = "2026-10";
    const TODAY: &str = "2026-10-20";

    fn practice() -> Budget {
        practice_budget(MONTH, TODAY, Some("USD".into())).unwrap()
    }
    fn done(b: &Budget) -> Vec<&'static str> {
        tasks(b, MONTH).unwrap().into_iter().filter(|t| t.done).map(|t| t.id).collect()
    }
    fn entry(id: &str, account: &str, amount: i64, category: Option<&str>, to: Option<&str>) -> Transaction {
        Transaction {
            extra: Default::default(),
            id: id.into(),
            date: "2026-10-18".into(),
            account_id: account.into(),
            payee: "Somewhere".into(),
            memo: String::new(),
            amount,
            status: Cleared::Cleared,
            splits: vec![Split { extra: Default::default(), category_id: category.map(Into::into), amount }],
            transfer_account_id: to.map(Into::into),
            transfer_status: to.map(|_| Cleared::Cleared),
        }
    }

    #[test]
    fn a_fresh_practice_budget_has_every_task_still_to_do() {
        let b = practice();
        assert_eq!(b.name, "Practice");
        assert_eq!(done(&b), Vec::<&str>::new(), "the sample starts with something to assign and one overspent category");
    }

    #[test]
    fn each_task_is_done_by_doing_it() {
        let mut b = practice();
        b.transactions.push(entry("dinner", "sample-card", -4_000, Some("sample-dining"), None));
        assert!(done(&b).contains(&"cardBuy"));
        b.transactions.push(entry("pay", "sample-checking", -10_000, None, Some("sample-card")));
        assert!(done(&b).contains(&"cardPay"));
        b.transactions.push(entry("save", "sample-checking", -10_000, None, Some("sample-savings")));
        assert!(done(&b).contains(&"savings"));
        b.transactions.push(entry("back", "sample-checking", 2_000, Some("sample-gifts"), None));
        assert!(done(&b).contains(&"refund"));
        b.transactions.push(entry("coffee", "sample-card", -60_000, Some("sample-coffee"), None));
        assert!(done(&b).contains(&"cardOver"));
        b.transactions.push(entry("bus", "sample-checking", -60_000, Some("sample-transport"), None));
        assert!(done(&b).contains(&"cashOver"));
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "sample-rent".into(), amount: 1_000 });
        assert!(done(&b).contains(&"ahead"));
        // More than Unassigned has leaves November short: not funded ahead.
        let ready = engine::calculate(&b, MONTH).unwrap().future_ready_to_assign;
        b.assignments.last_mut().unwrap().amount += ready + 1;
        assert!(!done(&b).contains(&"ahead"));
        let insurance = b.categories.iter_mut().find(|c| c.id == "sample-travel").unwrap();
        insurance.extra.insert("goal".into(), json!({"goal_type": "NEED", "goal_cadence": 13, "goal_cadence_frequency": 1}));
        assert!(done(&b).contains(&"target"));
    }

    #[test]
    fn a_target_once_by_a_date_is_planning_ahead_but_a_plain_monthly_one_isnt() {
        let mut b = practice();
        let set = |b: &mut Budget, goal: serde_json::Value| b.categories.iter_mut().find(|c| c.id == "sample-gifts").unwrap().extra.insert("goal".into(), goal);
        set(&mut b, json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1}));
        assert!(!done(&b).contains(&"target"));
        set(&mut b, json!({"goal_type": "NEED", "goal_cadence": 0, "goal_target_date": "2027-03-01"}));
        assert!(done(&b).contains(&"target"));
    }

    #[test]
    fn covering_and_assigning_everything() {
        let mut b = practice();
        // Gifts is the one overspent category: give it what it's missing.
        let gifts = engine::calculate(&b, MONTH).unwrap().categories.into_iter().find(|c| c.id == "sample-gifts").unwrap();
        b.assignments.iter_mut().find(|a| a.category_id == "sample-gifts").unwrap().amount -= gifts.available;
        assert!(done(&b).contains(&"cover"));
        let ready = engine::calculate(&b, MONTH).unwrap().ready_to_assign;
        assert!(ready > 0);
        b.assignments.iter_mut().find(|a| a.category_id == "sample-emergency").unwrap().amount += ready;
        assert!(done(&b).contains(&"assignAll"));
    }

    #[test]
    fn the_samples_own_entries_never_count() {
        // Its overspent Gifts is from the checking account, but that's the sample's doing.
        assert!(!done(&practice()).contains(&"cashOver"));
    }
}
