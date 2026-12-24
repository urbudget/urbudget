//! Whole-budget scenarios through the engine and the commands the apps save with. Here: what bills,
//! card payments, loans and resets may take of a category's cash, and a control beside each case
//! that must still work. In `budget_scenarios/`: month boundaries and payment reserves; saved bank
//! rows and reconciliations, with statements, paydays and projections, synced forecasts and loans,
//! and device histories inside it. Synthetic budgets in cents, as January 2027; the loan budget is
//! shared/fixtures/loan-writes.json.
#![allow(dead_code)]

#[path = "common/historical_approval.rs"]
mod historical_approval;

use serde_json::{json, Value};
use urbudget_core::{
    domain::{self, Budget, Summary},
    engine, quick_assign, reports, workflows,
};
fn base(amt: i64, goal: Value) -> Budget {
    serde_json::from_value(
        json!({"schemaVersion":3,"name":"Audit","currency":"USD","calculationAsOfMonth":"2027-01",
"accounts":[{"id":"cash","kind":"cash","name":"Cash","openingBalance":100000,"archived":false}],
"categories":[{"id":"food","name":"Food","group":"Everyday","target":amt,"goal":goal}],
"transactions":[],"assignments":[]}),
    )
    .unwrap()
}
fn card(b: &mut Budget, debt: i64) {
    b.accounts.push(serde_json::from_value(json!({"id":"cc","kind":"credit","name":"Visa","openingBalance":-debt,"archived":false})).unwrap());
    b.categories.push(
        serde_json::from_value(
            json!({"id":"pay","name":"Visa","group":"Payments","target":0,"paymentAccountId":"cc"}),
        )
        .unwrap(),
    );
}
fn ass(b: &mut Budget, month: &str, id: &str, amt: i64) {
    b.assignments
        .push(serde_json::from_value(json!({"categoryId":id,"month":month,"amount":amt})).unwrap())
}
fn txn(b: &mut Budget, date: &str, acc: &str, amt: i64, cat: &str) {
    let splits = if cat == "payment" {
        json!([])
    } else {
        json!([{"categoryId":cat,"amount":amt}])
    };
    let mut x = json!({"id":format!("t{}",b.transactions.len()),"date":date,"payee":"Shop","memo":"","amount":amt,"accountId":acc,"status":"cleared","splits":splits});
    if cat == "payment" {
        x["transferAccountId"] = json!("cc");
        x["transferStatus"] = json!("cleared");
    }
    b.transactions.push(serde_json::from_value(x).unwrap())
}
fn budget(b: &Budget, m: &str) -> Summary {
    engine::calculate(b, m).unwrap()
}
fn need() -> Value {
    json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_creation_month":"2027-01-01","goal_needs_whole_amount":true})
}

const M: &str = "2027-01";
fn extra(b: &mut Budget, id: &str, target: i64, g: Value) {
    b.categories.push(
        serde_json::from_value(
            json!({"id":id,"name":id,"group":"Essentials","target":target,"goal":g}),
        )
        .unwrap(),
    );
}
fn summary(b: &Budget, m: &str) -> Summary {
    domain::validate(b).unwrap();
    budget(b, m)
}
fn all(b: &Budget) -> Vec<String> {
    b.categories.iter().map(|c| c.id.clone()).collect()
}
fn auto(b: &Budget, m: &str, mode: &str, ids: &[String], limit: bool) -> Budget {
    let mut a = json!({"type":"autoAssign","mode":mode,"categories":ids,"month":m,"limitToAvailable":limit});
    if mode == "underfunded" {
        let q = quick_assign::underfunded_preview(b, m, ids, limit, None).unwrap();
        a["expectedAsOfMonth"] = json!(q.as_of_month);
        a["expectedChanges"] = json!(q.changes);
        a["expectedUnassignedAfter"] = json!(q.unassigned_after);
    }
    workflows::apply(b.clone(), &a).unwrap()
}
fn re(b: &Budget) -> Budget {
    use urbudget_core::store::Store;
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("scratch.db");
    {
        let mut s = Store::open(&path).unwrap();
        let token = s.status().unwrap().token;
        s.save(b, &token).unwrap();
    }
    let mut opened = Store::open(&path).unwrap().load().unwrap().budget;
    if let Some(month) = b.extra.get("calculationAsOfMonth") {
        opened.extra.insert("calculationAsOfMonth".into(), month.clone());
    }
    opened
}
fn sched(b: &mut Budget, id: &str, f: &str) {
    let t = b.transactions.pop().unwrap();
    b.extra
        .entry("schedules")
        .or_insert(json!([]))
        .as_array_mut()
        .unwrap()
        .push(json!({"id":id,"frequency":f,"anchorDate":t.date,"nextDate":t.date,"transaction":t}));
    domain::validate(b).unwrap();
}

use urbudget_core::{attention, calendar::CalculationContext, schedules, widgets};
const F: &str = "2027-02";

fn loan() -> Budget {
    let source: Value =
        serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../shared/fixtures/loan-writes.json")).unwrap())
            .unwrap();
    let mut b: Budget = serde_json::from_value(source["budget"].clone()).unwrap();
    b.extra.insert("calculationAsOfMonth".into(), json!(M));
    b.extra
        .insert("calculationAsOfDate".into(), json!("2027-01-01"));
    b
}
#[test]
fn positive_card_refund_cannot_create_capacity() {
    let mut b = base(0, Value::Null);
    card(&mut b, -10000);
    extra(&mut b, "rent", 115000, Value::Null);
    txn(&mut b, "2027-01-02", "cc", -5000, "food");
    txn(&mut b, "2027-01-02", "cc", 5000, "food");
    let next = auto(&b, M, "underfunded", &["rent".into()], true);
    assert_eq!(
        summary(&re(&next), F).ready_to_assign,
        0,
        "limited plan must survive rollover"
    );
}
#[test]
fn positive_card_next_day_control() {
    let mut b = base(0, Value::Null);
    card(&mut b, -10000);
    txn(&mut b, "2027-01-02", "cc", -5000, "food");
    txn(&mut b, "2027-01-03", "cc", 5000, "food");
    assert_eq!(summary(&b, M).ready_to_assign, 110000);
}
#[test]
fn money_moved_out_is_unavailable_to_future_bill() {
    let mut b = base(0, Value::Null);
    ass(&mut b, M, "food", 10000);
    txn(&mut b, "2027-02-02", "cash", -10000, "food");
    sched(&mut b, "rent", "never");
    let x = workflows::apply(
        b,
        &json!({"type":"moveMoney","month":F,"from":"food","to":"__rta","amount":10000}),
    )
    .unwrap();
    let y = re(&x);
    let day = "2027-01-30";
    let c = CalculationContext::new(F, day).unwrap();
    let a = attention::attention(&y, &c, &Default::default(), None, None).unwrap();
    let w = widgets::snapshot(&y, day).unwrap();
    assert_eq!(
        (
            a.all_clear,
            w.upcoming[0].shortfall,
            summary(&y, F).categories[0].needed
        ),
        (false, Some(10000), 10000)
    );
}
#[test]
fn split_bill_cannot_empty_the_wrong_envelope() {
    let mut b = base(0, Value::Null);
    extra(&mut b, "other", 0, Value::Null);
    ass(&mut b, M, "food", 10000);
    ass(&mut b, M, "other", 9000);
    txn(&mut b, "2027-01-29", "cash", -10000, "food");
    b.transactions[0].splits = serde_json::from_value(
        json!([{"categoryId":"food","amount":-1000},{"categoryId":"other","amount":-9000}]),
    )
    .unwrap();
    sched(&mut b, "shared", "never");
    txn(&mut b, "2027-01-30", "cash", -9000, "food");
    sched(&mut b, "second", "never");
    let w = widgets::snapshot(&b, "2027-01-27").unwrap();
    assert!(
        !w.nudges.iter().any(|n| n.kind == "billShort"),
        "all parts of both bills have funding"
    );
}
#[test]
fn posted_occurrence_is_excluded_even_before_schedule_advance() {
    let mut b = base(0, Value::Null);
    ass(&mut b, M, "food", 10000);
    txn(&mut b, "2027-01-30", "cash", -10000, "food");
    sched(&mut b, "rent", "monthly");
    let s = schedules::read(&b).unwrap().pop().unwrap();
    b.transactions
        .push(schedules::occurrence(&s, "2027-01-30", "2027-01-27"));
    let f = reports::forecast(&b, "2027-01-28", "2027-01-31").unwrap();
    let p = quick_assign::underfunded_preview(&b, M, &all(&b), true, None).unwrap();
    assert_eq!((p.assigned, f.closing_balances["cash"]), (0, 90000));
}
#[test]
fn two_open_bills_cannot_both_claim_one_balance() {
    let mut b = base(0, Value::Null);
    ass(&mut b, M, "food", 10000);
    ass(&mut b, F, "food", 1);
    txn(&mut b, "2027-01-31", "cash", -10000, "food");
    sched(&mut b, "rent", "monthly");
    assert_eq!(
        quick_assign::underfunded_preview(&b, F, &all(&b), true, None)
            .unwrap()
            .assigned,
        9999
    );
}
#[test]
fn future_loan_assignment_funds_that_month_once() {
    let b = loan();
    let x = auto(&b, F, "underfunded", &all(&b), true);
    assert_eq!(
        (summary(&x, F).assigned, summary(&x, F).categories[0].needed),
        (45000, 0)
    );
}
#[test]
fn funded_prior_loan_control() {
    let mut b = loan();
    ass(&mut b, M, "auto", 50000);
    let x = auto(&b, F, "underfunded", &all(&b), true);
    assert_eq!(
        (summary(&x, F).assigned, summary(&x, F).categories[0].needed),
        (40000, 0)
    );
}
#[test]
fn earlier_schedule_in_loan_category_keeps_its_own_date() {
    let mut b = loan();
    b.accounts[0].opening_balance = 10000;
    let mut g = need();
    g["goal_day"] = json!(10);
    extra(&mut b, "second", 10000, g);
    txn(&mut b, "2027-01-02", "cash", -10000, "auto");
    sched(&mut b, "other", "never");
    let x = auto(&b, M, "underfunded", &all(&b), true);
    assert_eq!(summary(&x, M).categories[0].assigned, 10000);
}
#[test]
fn reset_available_finishes_in_one_pass() {
    let mut b = base(0, Value::Null);
    card(&mut b, 0);
    txn(&mut b, "2027-01-01", "cc", -10000, "food");
    let x = auto(&b, M, "resetAvailable", &all(&b), true);
    assert_eq!(
        summary(&x, M)
            .categories
            .iter()
            .map(|c| c.available)
            .collect::<Vec<_>>(),
        vec![0, 0]
    );
}
#[test]
fn ordinary_reset_control() {
    let mut b = base(0, Value::Null);
    txn(&mut b, "2027-01-01", "cash", -10000, "food");
    let x = auto(&b, M, "resetAvailable", &all(&b), true);
    assert_eq!(summary(&x, M).categories[0].available, 0);
}
#[test]
fn known_split_claim_must_be_reserved_before_another_bill() {
    let mut b = base(0, Value::Null);
    extra(&mut b, "other", 0, Value::Null);
    ass(&mut b, M, "food", 10000);
    ass(&mut b, M, "other", 1000);
    txn(&mut b, "2027-01-29", "cash", -10000, "food");
    b.transactions[0].splits = serde_json::from_value(
        json!([{"categoryId":"food","amount":-9000},{"categoryId":"other","amount":-1000}]),
    )
    .unwrap();
    sched(&mut b, "shared", "never");
    txn(&mut b, "2027-01-30", "cash", -9000, "food");
    sched(&mut b, "second", "never");
    let w = widgets::snapshot(&b, "2027-01-27").unwrap();
    let bill = w.upcoming.iter().find(|i| i.date == "2027-01-30").unwrap();
    assert_eq!(
        (
            bill.funding_status.as_str(),
            bill.shortfall,
            summary(&b, M).categories[0].needed
        ),
        ("short", Some(8000), 8000)
    );
}

#[test]
fn carry_does_not_skip_an_intermediate_withdrawal() {
    let mut b = base(0, Value::Null);
    ass(&mut b, M, "food", 10000);
    txn(&mut b, "2027-03-01", "cash", -10000, "food");
    sched(&mut b, "rent", "never");
    let y = workflows::apply(
        b,
        &json!({"type":"moveMoney","month":F,"from":"food","to":"__rta","amount":10000}),
    )
    .unwrap();
    let c = CalculationContext::new("2027-03", "2027-01-31").unwrap();
    let res = urbudget_core::funding::reservations(&y, &c, "2027-03-02").unwrap();
    let bill = res.schedule("rent", "2027-03-01").unwrap();
    assert_eq!(
        (
            bill.reserved,
            summary(&y, "2027-03").categories[0].available
        ),
        (0, 0),
        "February withdrew all of January's cash before the March bill"
    );
}

#[path = "budget_scenarios/saved_bank_rows_and_reconciliations.rs"]
mod saved_bank_rows_and_reconciliations;
#[path = "budget_scenarios/month_boundaries.rs"]
mod month_boundaries;
