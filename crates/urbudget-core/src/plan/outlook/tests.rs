use serde_json::{json, Value};

use super::*;
use crate::domain::{AccountKind, Budget};
use crate::plan::edits::{edited, Edit, EditedPlan};
use crate::plan::Spending;
use crate::test_support::sample;

const TODAY: &str = "2026-12-19";

/// 5,000 expected a month against rent of 3,000, food and insurance, whose 600 a month doesn't
/// cover a yearly 4,300 bill in June; 200 a month saved.
fn budget() -> Budget {
    let mut b = sample();
    for key in ["loans", "schedules", "expectedIncome", "expectedIncomeChanges"] { b.extra.remove(key); }
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    b.extra.insert("calculationAsOfDate".into(), json!(TODAY));
    b.extra.insert("expectedIncome".into(), json!(500_000));
    // Without its card, whose payment category would ask for what's owed on it in January.
    b.categories.retain(|c| c.payment_account().is_none());
    b.accounts.retain(|a| a.kind == AccountKind::Cash);
    let kept: Vec<String> = b.accounts.iter().map(|a| a.id.clone()).collect();
    b.transactions.retain(|t| kept.contains(&t.account_id) && t.transfer_account_id.as_ref().is_none_or(|a| kept.contains(a)));
    for c in &mut b.categories { c.target = 0; c.extra.remove("goal"); }
    let mine = b.categories.iter_mut().find(|c| c.id == "food").unwrap();
    mine.extra.clear();
    mine.target = 50_000;
    for (id, target) in [("rent", 300_000), ("insurance", 60_000), ("trip", 20_000)] {
        b.categories.push(Category { extra: json!({"goal": {"goal_type": "MF"}}).as_object().unwrap().clone(), id: id.into(), name: id.into(), group: "Living".into(), target });
    }
    let schedule = |id: &str, date: &str, frequency: &str, category: &str, amount: i64| json!({"id": id, "nextDate": date, "anchorDate": date, "frequency": frequency, "paused": false,
        "transaction": {"id": format!("{id}-t"), "date": date, "accountId": "cash", "payee": format!("{id} payee"), "memo": "", "amount": -amount, "status": "uncleared",
            "splits": [{"categoryId": category, "amount": -amount}]}});
    b.extra.insert("schedules".into(), json!([schedule("landlord", "2027-01-01", "monthly", "rent", 300_000), schedule("insurer", "2027-06-14", "never", "insurance", 430_000)]));
    b
}

fn see(b: &Budget, edits: Value) -> EditedPlan {
    let edits: Vec<Edit> = serde_json::from_value(edits).unwrap();
    edited(b, &edits, TODAY, "2027-01", "2027-12", Spending::Targets).unwrap()
}

/// A month's notes: kind, category, amount, and the month they run through.
fn notes(p: &EditedPlan, month: &str) -> Vec<(NoteKind, String, i64, Option<String>)> {
    p.outlook.months.iter().find(|m| m.month == month).unwrap().notes.iter()
        .map(|n| (n.kind, n.category_id.clone().unwrap_or_default(), n.amount, n.through.clone())).collect()
}

#[test]
fn a_bill_its_target_doesnt_cover_is_the_first_thing_said_with_what_covers_it() {
    let b = budget();
    let p = see(&b, json!([]));
    let o = &p.outlook;
    assert_eq!((o.verdict, o.month.as_deref()), (Verdict::Short, Some("2027-06")));
    let short = &o.shorts[0];
    assert_eq!((short.category_id.as_str(), short.amount, short.per_month), ("insurance", 70_000, 11_700));
    assert_eq!(short.bill, Some(Bill { date: "2027-06-14".into(), amount: 430_000 }));
    assert_eq!(notes(&p, "2027-06"), [(NoteKind::Short, "insurance".into(), 70_000, None)]);
    // Rent falls due every month, so it's never news; nothing else differs.
    assert!(o.months.iter().filter(|m| m.month != "2027-06").all(|m| m.notes.is_empty()));
    assert_eq!(o.usual, UsualMonth { planned: 430_000, income: Some(500_000), left: Some(70_000) });
    assert_eq!(o.months.iter().map(|m| m.verdict).filter(|v| *v == Verdict::Covered).count(), 11);

    // Covered: the raise is told once, where it starts, and the bill is only a bill.
    let p = see(&b, json!([{"type": "raise", "categoryId": "insurance", "from": "2027-01", "through": "2027-06", "extra": 11_700}]));
    assert_eq!((p.outlook.verdict, p.outlook.shorts.len()), (Verdict::Covered, 0));
    assert_eq!(notes(&p, "2027-01"), [(NoteKind::Once, "insurance".into(), 11_700, Some("2027-06".into()))]);
    assert!(!p.outlook.months[0].notes[0].told && p.outlook.months[2].notes[0].told);
    assert_eq!(notes(&p, "2027-06"), [(NoteKind::Due, "insurance".into(), 430_000, None)]);
    let bill = &p.outlook.months[5].notes[0];
    assert_eq!((bill.date.as_deref(), bill.payee.as_str()), (Some("2027-06-14"), "insurer payee"));
}

#[test]
fn what_differs_is_told_where_it_happens() {
    let p = see(&budget(), json!([
        {"type": "target", "categoryId": "food", "from": "2027-02", "through": "2027-02", "amount": 80_000},
        {"type": "target", "categoryId": "rent", "from": "2027-07", "through": null, "amount": 330_000},
        {"type": "snooze", "categoryId": "trip", "from": "2027-08", "through": "2027-09", "on": true},
        {"type": "income", "month": "2027-03", "amount": 600_000, "only": true},
        {"type": "income", "month": "2027-11", "amount": 550_000, "only": false},
    ]));
    assert_eq!(notes(&p, "2027-02"), [(NoteKind::Once, "food".into(), 30_000, None)]);
    assert_eq!(notes(&p, "2027-03"), [(NoteKind::Once, String::new(), 100_000, None)]);
    assert_eq!(notes(&p, "2027-07"), [(NoteKind::Onward, "rent".into(), 330_000, None)]);
    assert_eq!(p.outlook.months[6].notes[0].was, Some(300_000));
    assert_eq!(notes(&p, "2027-08"), [(NoteKind::Snoozed, "trip".into(), 20_000, Some("2027-09".into()))]);
    assert!(p.outlook.months[8].notes[0].told);
    assert_eq!(notes(&p, "2027-11"), [(NoteKind::Onward, String::new(), 550_000, None)]);
    assert!(notes(&p, "2027-10").is_empty() && notes(&p, "2027-12").is_empty());
    // The figures of a month like most: not the one with more coming in.
    assert_eq!(p.outlook.usual.income, Some(500_000));
    // What's left is the income less what's planned, whatever the months before left.
    let left: Vec<_> = p.outlook.months.iter().map(|m| m.left.unwrap()).collect();
    assert_eq!(left[..4], [70_000, 40_000, 170_000, 70_000]);
}

#[test]
fn money_running_out_comes_before_a_later_shortfall_and_no_income_is_asked_for() {
    let mut b = budget();
    b.extra.insert("expectedIncome".into(), json!(100_000));
    let o = see(&b, json!([])).outlook;
    assert_eq!(o.verdict, Verdict::RunsOut);
    assert!(o.month.as_deref().unwrap() < "2027-06", "{:?}", o.month);

    b.extra.remove("expectedIncome");
    let covered = see(&b, json!([{"type": "raise", "categoryId": "insurance", "from": "2027-01", "through": "2027-06", "extra": 11_700}])).outlook;
    assert_eq!((covered.verdict, covered.months[0].verdict, covered.months[0].left), (Verdict::NoIncome, Verdict::NoIncome, None));
    // A shortfall is still said first without it.
    assert_eq!(see(&b, json!([])).outlook.verdict, Verdict::Short);

    b.extra.remove("schedules");
    for c in &mut b.categories { c.target = 0; c.extra.remove("goal"); }
    let none = see(&b, json!([])).outlook;
    assert_eq!((none.verdict, none.months[3].verdict, none.usual.planned), (Verdict::Nothing, Verdict::Nothing, 0));
}

#[test]
fn a_target_that_has_what_it_saves_for_says_so_once() {
    let mut b = budget();
    b.extra.remove("schedules");
    let trip = b.categories.iter_mut().find(|c| c.id == "trip").unwrap();
    trip.target = 60_000;
    trip.extra.insert("goal".into(), json!({"goal_type": "TBD", "goal_target_month": "2027-04", "goal_creation_month": "2026-12-01"}));
    let p = see(&b, json!([]));
    let said: Vec<_> = p.outlook.months.iter().flat_map(|m| m.notes.iter().map(|n| (m.month.as_str(), n.kind, n.amount < 0))).collect();
    assert_eq!(said, [("2027-05", NoteKind::Done, true)]);

    // A card's payment category follows the card: paying it off is no goal reached.
    let mut b = sample();
    for key in ["loans", "schedules"] { b.extra.remove(key); }
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    assert!(see(&b, json!([])).outlook.months.iter().all(|m| m.notes.iter().all(|n| n.kind != NoteKind::Done)));
}

/// What the phones read: the names their models parse.
#[test]
fn its_json_is_what_the_phones_read() {
    let p = serde_json::to_value(see(&budget(), json!([{"type": "target", "categoryId": "rent", "from": "2027-07", "through": null, "amount": 330_000}]))).unwrap();
    let o = &p["outlook"];
    assert_eq!((&o["verdict"], &o["month"], &o["usual"]["left"]), (&json!("short"), &json!("2027-06"), &json!(70_000)));
    assert_eq!(o["shorts"][0], json!({"categoryId": "insurance", "month": "2027-06", "amount": 70_000, "from": "2027-01", "perMonth": 11_700, "bill": {"date": "2027-06-14", "amount": 430_000}}));
    assert_eq!(o["months"][6]["notes"], json!([{"kind": "onward", "categoryId": "rent", "amount": 330_000, "was": 300_000}]));
}
