use super::*;
use crate::calendar::CalculationContext;
use crate::domain::{Assignment, Split, Transaction};
use crate::i18n::with_language;
use crate::loan_records::tests::{plan, planned};
use serde_json::json;

/// The sample budget's Food in October with `target`, `goal` (none when null) and `assigned`.
fn food(target: i64, goal: Value, assigned: i64) -> Budget {
    let mut b = crate::test_support::sample();
    let c = b.categories.iter_mut().find(|c| c.id == "food").unwrap();
    c.target = target;
    if !goal.is_null() {
        c.extra.insert("goal".into(), goal);
    }
    b.assignments = vec![Assignment { extra: Default::default(), month: "2026-10".into(), category_id: "food".into(), amount: assigned }];
    b
}

/// Spending from cash on Food in October.
fn spend(b: &mut Budget, id: &str, amount: i64) {
    b.transactions.push(Transaction {
        extra: Default::default(), id: id.into(), date: "2026-10-05".into(), account_id: "cash".into(),
        payee: "Shop".into(), memo: String::new(), amount: -amount, status: crate::domain::Cleared::Cleared,
        splits: vec![Split { extra: Default::default(), category_id: Some("food".into()), amount: -amount }],
        transfer_account_id: None, transfer_status: None,
    });
}

fn row(b: &Budget, month: &str, id: &str) -> CategorySummary {
    crate::engine::calculate_at(b, month, month).unwrap().categories.into_iter().find(|c| c.id == id).unwrap()
}

fn said(r: &CategorySummary) -> Option<(TargetLineKind, String, Option<i64>, Option<String>)> {
    r.target_line.clone().map(|l| (l.kind, l.text, l.amount, l.date))
}

fn needed(text: &str, amount: i64, date: Option<&str>) -> Option<(TargetLineKind, String, Option<i64>, Option<String>)> {
    Some((TargetLineKind::Needed, text.into(), Some(amount), date.map(str::to_owned)))
}

#[test]
fn row_words_needed_this_month_by_day_by_date_and_past_due() {
    // A monthly funding target has no deadline: this month.
    let mf = json!({"goal_type": "MF", "goal_creation_month": "2026-10-01"});
    assert_eq!(said(&row(&food(20000, mf.clone(), 0), "2026-10", "food")), needed("{amount} needed this month", 20000, None));
    // "More" once some of it is there.
    assert_eq!(said(&row(&food(20000, mf, 5000), "2026-10", "food")), needed("{amount} more needed this month", 15000, None));
    // A plain monthly amount is due on the month's last day, worded as a day of every month.
    assert_eq!(said(&row(&food(20000, Value::Null, 0), "2026-10", "food")), needed("{amount} needed by the 31st", 20000, None));
    // Money assigned and spent already counts as funded, though nothing is left.
    let mut spent = food(20000, Value::Null, 5000);
    spend(&mut spent, "s", 5000);
    let r = row(&spent, "2026-10", "food");
    assert_eq!((r.available, r.target_funding_funded > 0), (0, true));
    assert_eq!(said(&r), needed("{amount} more needed by the 31st", 15000, None));
    // A dated target: by its date, which the app formats.
    let dated = json!({"goal_type": "TBD", "goal_target_date": "2026-10-20", "goal_creation_month": "2026-10-01"});
    assert_eq!(said(&row(&food(20000, dated, 0), "2026-10", "food")), needed("{amount} needed by {date}", 20000, Some("2026-10-20")));
    // A missed loan installment: past due since its date.
    let mut loan = planned(plan());
    loan.categories.retain(|c| c.id != "food");
    loan.assignments = vec![Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "auto".into(), amount: 20000 }];
    let feb = calculated(&loan, "2027-02", Some("2027-02-05"));
    assert_eq!(said(&feb), needed("{amount} more needed, past due since {date}", 60000, Some("2027-01-20")));
}

/// Auto's row in `month`, seen on `day` or with month rules.
fn calculated(b: &Budget, month: &str, day: Option<&str>) -> CategorySummary {
    let context = match day {
        Some(day) => CalculationContext::new(month, day).unwrap(),
        None => CalculationContext::month_only(month, month).unwrap(),
    };
    crate::engine::calculate_in(b, month, &context).unwrap().categories.into_iter().find(|c| c.id == "auto").unwrap()
}

#[test]
fn past_due_uses_the_calculation_day_and_month_rules_without_one() {
    let mut b = planned(plan());
    b.categories.retain(|c| c.id != "food");
    b.assignments.clear();
    // January's minimum is due on the 20th: on the 25th it's past due, on the 10th still ahead.
    assert_eq!(said(&calculated(&b, "2027-01", Some("2027-01-25"))).map(|s| (s.1, s.3)),
        Some(("{amount} needed, past due since {date}".into(), Some("2027-01-20".into()))));
    assert_eq!(said(&calculated(&b, "2027-01", Some("2027-01-10"))).map(|s| (s.1, s.3)),
        Some(("{amount} needed by {date}".into(), Some("2027-01-20".into()))));
    // Without a day, nothing is past due within the month.
    assert_eq!(said(&calculated(&b, "2027-01", None)).map(|s| s.1), Some("{amount} needed by {date}".into()));
    // An earlier month's missed minimum is, from the start of the as-of month.
    assert_eq!(said(&calculated(&b, "2027-02", None)).map(|s| (s.1, s.3)),
        Some(("{amount} needed, past due since {date}".into(), Some("2027-01-20".into()))));
}

#[test]
fn row_words_eventually_for_an_undated_balance() {
    let balance = json!({"goal_type": "TB", "goal_creation_month": "2026-10-01"});
    let none = row(&food(200000, balance.clone(), 0), "2026-10", "food");
    assert_eq!(said(&none), Some((TargetLineKind::Eventually, "{amount} needed eventually".into(), Some(200000), None)));
    let some = row(&food(200000, balance, 50000), "2026-10", "food");
    assert_eq!(said(&some), Some((TargetLineKind::Eventually, "{amount} more needed eventually".into(), Some(150000), None)));
}

#[test]
fn row_words_more_than_needed_even_when_snoozed() {
    let mf = json!({"goal_type": "MF", "goal_creation_month": "2026-10-01"});
    let over = row(&food(20000, mf.clone(), 30000), "2026-10", "food");
    assert_eq!(said(&over), Some((TargetLineKind::MoreThanNeeded, "{amount} more than needed".into(), Some(10000), None)));
    // Snoozed, it says so all the same: the Overfunded view counts it.
    let mut snoozed = mf;
    snoozed["goal_snoozed_at"] = json!("2026-10-03");
    let r = row(&food(20000, snoozed, 30000), "2026-10", "food");
    assert!(r.snoozed);
    assert_eq!(said(&r).map(|s| (s.0, s.2)), Some((TargetLineKind::MoreThanNeeded, Some(r.removable_surplus))));
    assert!(r.removable_surplus > 0);
}

#[test]
fn row_words_on_track_funded_fully_spent() {
    // A dated target a year away, partly funded: on track.
    let later = json!({"goal_type": "TBD", "goal_target_date": "2027-09-30", "goal_creation_month": "2026-10-01"});
    let r = row(&food(120000, later, 10000), "2026-10", "food");
    assert_eq!(r.status, CategoryStatus::Positive);
    assert_eq!(said(&r), Some((TargetLineKind::OnTrack, "On track".into(), None, None)));
    // This month's whole target, held: funded.
    let mf = json!({"goal_type": "MF", "goal_creation_month": "2026-10-01"});
    assert_eq!(said(&row(&food(20000, mf.clone(), 20000), "2026-10", "food")).map(|s| s.0), Some(TargetLineKind::Funded));
    // And all of it spent.
    let mut spent = food(20000, mf, 20000);
    spend(&mut spent, "s", 20000);
    assert_eq!(said(&row(&spent, "2026-10", "food")), Some((TargetLineKind::FullySpent, "Fully spent".into(), None, None)));
}

#[test]
fn row_words_none_for_overspent_rows_and_rows_without_a_target() {
    let mut over = food(20000, Value::Null, 0);
    spend(&mut over, "s", 30000);
    let r = row(&over, "2026-10", "food");
    assert_eq!((r.status, r.target_line.clone()), (CategoryStatus::Negative, None));
    let mut plain = food(0, Value::Null, 30000);
    spend(&mut plain, "s", 1000);
    let r = row(&plain, "2026-10", "food");
    assert_eq!((r.has_target, r.target_line.clone()), (false, None));
}

#[test]
fn snoozed_and_has_target_follow_the_months_target_change() {
    // 200.00 a month, snoozed in November only by a change from November with its own goal.
    let mut b = food(20000, json!({"goal_type": "MF", "goal_creation_month": "2026-10-01"}), 0);
    let c = b.categories.iter_mut().find(|c| c.id == "food").unwrap();
    c.extra.insert("targetChanges".into(), json!([
        {"from": "2026-11", "target": 30000, "goal": {"goal_type": "MF", "goal_snoozed_at": "2026-11-02"}},
        {"from": "2026-12", "target": 0}
    ]));
    let oct = row(&b, "2026-10", "food");
    assert_eq!((oct.has_target, oct.snoozed), (true, false));
    let nov = row(&b, "2026-11", "food");
    assert_eq!((nov.has_target, nov.snoozed), (true, true));
    let dec = row(&b, "2026-12", "food");
    assert_eq!((dec.has_target, dec.snoozed), (false, false));
    // Serialized, a row that isn't snoozed leaves the field out.
    let json = serde_json::to_value(&oct).unwrap();
    assert!(json.get("snoozed").is_none() && json["hasTarget"] == true);
    assert_eq!(serde_json::to_value(&nov).unwrap()["snoozed"], true);
}

#[test]
fn linked_snooze_needs_no_unmet_minimum() {
    let mut b = planned(plan());
    b.categories.retain(|c| c.id != "food");
    b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.get_mut("goal").unwrap()["goal_snoozed_at"] = json!("2027-01-05");
    b.assignments = vec![Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "auto".into(), amount: 50000 }];
    let covered = calculated(&b, "2027-01", None);
    assert_eq!((covered.has_target, covered.snoozed), (true, true));
    // A minimum left uncovered keeps it from showing snoozed.
    b.assignments[0].amount = 10000;
    let short = calculated(&b, "2027-01", None);
    assert_eq!((short.has_target, short.snoozed), (true, false));
    assert_eq!(said(&short).map(|s| s.0), Some(TargetLineKind::Needed));
}

#[test]
fn moved_and_move_count_from_money_moves() {
    let mut b = crate::test_support::sample();
    b.categories.push(crate::domain::Category { extra: Default::default(), id: "fun".into(), name: "Fun".into(), group: "Living".into(), target: 0 });
    b.extra.insert("moneyMoves".into(), json!([
        {"month": "2026-10", "kind": "assign", "changes": [{"categoryId": "food", "amount": 500}]},
        {"month": "2026-10", "kind": "move", "changes": [{"categoryId": "food", "amount": -300}, {"categoryId": "fun", "amount": 300}]},
        {"month": "2026-10", "kind": "quickAssign", "changes": [{"categoryId": "fun", "amount": 0}, {"categoryId": "payment", "amount": 100}]},
        {"month": "2026-09", "kind": "merge", "changes": [{"categoryId": "payment", "amount": 100}]}
    ]));
    let s = crate::engine::calculate_at(&b, "2026-10", "2026-10").unwrap();
    let stats = |id: &str| s.categories.iter().find(|c| c.id == id).map(|c| (c.move_count, c.moved)).unwrap();
    assert_eq!(stats("food"), (2, true));
    assert_eq!(stats("fun"), (1, true), "a zero change isn't a move");
    assert_eq!(stats("payment"), (1, false), "September's merge is another month's");
    let sept = crate::engine::calculate_at(&b, "2026-09", "2026-10").unwrap();
    assert_eq!(sept.categories.iter().find(|c| c.id == "payment").map(|c| (c.move_count, c.moved)), Some((1, true)));
}

#[test]
fn row_words_are_in_the_engine_language() {
    let b = food(20000, Value::Null, 5000);
    let arabic = with_language(Language::Arabic, || row(&b, "2026-10", "food"));
    let line = arabic.target_line.unwrap();
    assert_eq!(line.text, "مطلوب \u{2068}{amount}\u{2069} إضافي بحلول يوم \u{2068}31\u{2069}");
    assert_eq!(line.amount, Some(15000));
    let german = with_language(Language::German, || row(&food(20000, Value::Null, 0), "2026-10", "food"));
    assert_eq!(german.target_line.unwrap().text, "{amount} bis zum 31. benötigt");
}

#[test]
fn every_month_of_a_history_carries_its_words_and_moves() {
    let mut b = food(20000, Value::Null, 0);
    b.assignments.push(Assignment { extra: Default::default(), month: "2026-09".into(), category_id: "food".into(), amount: 100 });
    b.extra.insert("moneyMoves".into(), json!([{"month": "2026-09", "kind": "assign", "changes": [{"categoryId": "food", "amount": 100}]}]));
    let history = crate::engine::calculate_history(&b, "2026-10").unwrap();
    let sept = history["2026-09"].categories.iter().find(|c| c.id == "food").unwrap();
    assert_eq!((sept.move_count, sept.moved, sept.has_target), (1, false, true));
    assert!(sept.target_line.is_some());
    let oct = history["2026-10"].categories.iter().find(|c| c.id == "food").unwrap();
    assert_eq!(oct.move_count, 0);
    assert!(oct.target_line.is_some());
    // A month read alone is the same as in the history.
    let alone = crate::engine::calculate(&b, "2026-09").unwrap();
    assert_eq!(serde_json::to_value(&alone).unwrap(), serde_json::to_value(&history["2026-09"]).unwrap());
}
