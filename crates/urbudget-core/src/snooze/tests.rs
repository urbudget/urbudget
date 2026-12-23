use super::*;
use crate::domain::CategorySummary;
use crate::test_support::sample;

const NOW: &str = "2026-12";

fn budget(goal: Value) -> Budget {
    let mut b = sample();
    b.extra.insert("calculationAsOfMonth".into(), json!(NOW));
    b.extra.insert("calculationAsOfDate".into(), json!("2026-12-10"));
    let c = b.categories.iter_mut().find(|c| c.id == "food").unwrap();
    c.target = 50_000;
    c.extra.clear();
    if !goal.is_null() { c.extra.insert("goal".into(), goal); }
    b
}
fn monthly() -> Value {
    json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true,
        "goal_target": 500_000, "goal_creation_month": "2026-01-01"})
}
fn act(b: &Budget, month: &str, on: bool) -> Result<Budget, String> {
    crate::workflows::apply(b.clone(), &json!({"type": "snoozeTarget", "categoryId": "food", "month": month, "snoozed": on}))
}
fn food(b: &Budget) -> &Category { b.categories.iter().find(|c| c.id == "food").unwrap() }
fn row(b: &Budget, month: &str) -> CategorySummary {
    crate::engine::calculate(b, month).unwrap().categories.into_iter().find(|r| r.id == "food").unwrap()
}
fn says(b: &Budget, month: &str) -> (bool, Option<Snooze>, i64) {
    let row = row(b, month);
    (row.snoozed, row.snooze, row.month_target)
}

/// This month's is kept where released apps read it; ending it leaves the goal as it writes one.
#[test]
fn this_months_snooze_is_the_goals_own() {
    let b = budget(monthly());
    assert_eq!(says(&b, NOW), (false, Some(Snooze::Can), 50_000));
    let on = act(&b, NOW, true).unwrap();
    assert_eq!(food(&on).extra["goal"]["goal_snoozed_at"], "2026-12-01");
    assert!(!food(&on).extra.contains_key(KEY));
    assert_eq!(says(&on, NOW), (true, Some(Snooze::On), 0));
    assert_eq!(row(&on, NOW).needed, 0);
    // It ends by itself: the next month asks as it did.
    assert_eq!(says(&on, "2027-01"), (false, Some(Snooze::Can), 50_000));
    assert_eq!(act(&on, NOW, true).unwrap(), on);
    let off = act(&on, NOW, false).unwrap();
    assert_eq!(says(&off, NOW), says(&b, NOW));
    assert_eq!(food(&off).extra["goal"]["goal_snoozed_at"], Value::Null);
}

/// Any later month, several at once, whatever this month's is; the target itself isn't touched.
#[test]
fn later_months_are_snoozed_one_by_one() {
    for goal in [Value::Null, monthly()] {
        let b = budget(goal);
        let mut on = act(&b, "2027-02", true).unwrap();
        on = act(&on, "2027-04", true).unwrap();
        on = act(&on, NOW, true).unwrap();
        assert_eq!(months(food(&on), NOW), ["2026-12", "2027-02", "2027-04"]);
        for (month, snoozed) in [(NOW, true), ("2027-01", false), ("2027-02", true), ("2027-03", false), ("2027-04", true)] {
            assert_eq!(row(&on, month).snoozed, snoozed, "{month}");
            assert_eq!(row(&on, month).month_target, if snoozed { 0 } else { 50_000 }, "{month}");
        }
        // What the snooze runs until: the next month that asks.
        assert_eq!([NOW, "2027-01", "2027-02"].map(|m| row(&on, m).snoozed_until), [Some("2027-01".into()), None, Some("2027-03".into())]);
        assert_eq!(row(&act(&on, "2027-01", true).unwrap(), NOW).snoozed_until.as_deref(), Some("2027-03"));
        assert_eq!((food(&on).target, crate::target_changes::changes(food(&on)).len()), (50_000, 0));
        let off = act(&on, "2027-02", false).unwrap();
        assert_eq!(months(food(&off), NOW), ["2026-12", "2027-04"]);
        assert_eq!(act(&off, "2027-02", false).unwrap(), off);
    }
}

/// The goal has room for one month: snoozing the next one when it comes keeps the last as it was.
#[test]
fn an_earlier_months_snooze_stays_in_its_month() {
    let mut b = act(&budget(monthly()), NOW, true).unwrap();
    b.extra.insert("calculationAsOfMonth".into(), json!("2027-01"));
    b.extra.insert("calculationAsOfDate".into(), json!("2027-01-10"));
    let on = act(&b, "2027-01", true).unwrap();
    assert_eq!(food(&on).extra["goal"]["goal_snoozed_at"], "2027-01-01");
    assert!(row(&on, NOW).snoozed && row(&on, "2027-01").snoozed);
    // History offers no button, and takes no change.
    assert_eq!(row(&on, NOW).snooze, None);
    assert_eq!(act(&on, NOW, false).unwrap_err(), "Choose a valid month.");
    // One planned from before, once its month has come, is ended from there too.
    let mut planned = act(&budget(monthly()), "2027-01", true).unwrap();
    planned.extra.insert("calculationAsOfMonth".into(), json!("2027-01"));
    assert_eq!(says(&planned, "2027-01"), (true, Some(Snooze::On), 0));
    assert!(!row(&act(&planned, "2027-01", false).unwrap(), "2027-01").snoozed);
}

/// A change in effect keeps its month's snooze in its own goal, and saving either leaves it.
#[test]
fn a_changed_target_is_snoozed_as_any_other() {
    let mut b = budget(monthly());
    b.categories.iter_mut().find(|c| c.id == "food").unwrap().extra
        .insert(target_changes::KEY.into(), json!([{"from": "2026-11", "target": 60_000, "goal": monthly()}]));
    let on = act(&act(&b, NOW, true).unwrap(), "2027-03", true).unwrap();
    assert_eq!(food(&on).extra[target_changes::KEY][0]["goal"]["goal_snoozed_at"], "2026-12-01");
    assert_eq!(food(&on).extra["goal"].get("goal_snoozed_at"), None);
    assert_eq!([says(&on, NOW).0, says(&on, "2027-01").0, says(&on, "2027-03").0], [true, false, true]);
    // A new amount from March keeps March snoozed; the amount counts from April.
    let raised = crate::workflows::apply(on, &json!({"type": "setTargetChange", "categoryId": "food", "from": "2027-03", "target": 70_000, "goal": null})).unwrap();
    assert_eq!([row(&raised, NOW).month_target, row(&raised, "2027-03").month_target, row(&raised, "2027-04").month_target], [0, 0, 70_000]);
    // Removing the target takes its snoozes: a new one starts awake.
    let gone = crate::workflows::apply(raised, &json!({"type": "removeTarget", "categoryId": "food"})).unwrap();
    assert!(!food(&gone).extra.contains_key(KEY));
}

/// A bill it saves up for: the months left ask for what the snoozed one didn't.
#[test]
fn a_target_with_a_date_is_made_up_in_the_months_left() {
    let mut b = budget(json!({"goal_type": "TBD", "goal_target": 1_200_000, "goal_target_date": "2027-04-30", "goal_creation_month": "2027-01-01"}));
    b.categories.iter_mut().find(|c| c.id == "food").unwrap().target = 120_000;
    b.assignments.retain(|a| a.category_id != "food");
    b.transactions.clear();
    let asked = |b: &Budget| {
        let plan = crate::plan::plan(b, "2026-12-10", "2027-01", "2027-04").unwrap();
        plan.months.iter().map(|m| m.categories.iter().find(|r| r.id == "food").unwrap().assigned).collect::<Vec<_>>()
    };
    assert_eq!(asked(&b), [30_000, 30_000, 30_000, 30_000]);
    assert_eq!(asked(&act(&b, "2027-02", true).unwrap()), [30_000, 0, 45_000, 45_000]);
}

/// The plan of a snoozed month: nothing put aside, no everyday spending expected.
#[test]
fn a_planned_month_that_is_snoozed_asks_and_spends_nothing() {
    let b = act(&budget(Value::Null), "2027-02", true).unwrap();
    let plan = crate::plan::plan(&b, "2026-12-10", NOW, "2027-03").unwrap();
    let month = |m: &str| plan.months.iter().find(|x| x.month == m).unwrap();
    let at = |m: &str| month(m).categories.iter().find(|r| r.id == "food").unwrap();
    assert_eq!((at("2027-02").assigned, at("2027-02").snoozed, at("2027-02").snooze), (0, true, Some(Snooze::On)));
    assert_eq!((at("2027-03").assigned, at("2027-03").snooze), (50_000, Some(Snooze::Can)));
    assert!(month("2027-02").expected.iter().all(|e| e.category_id != "food"));
}

#[test]
fn what_cannot_be_snoozed_says_why() {
    let mut b = budget(monthly());
    let refused = |b: &Budget, action: Value| crate::workflows::apply(b.clone(), &action).unwrap_err();
    let of = |id: &str, month: &str| json!({"type": "snoozeTarget", "categoryId": id, "month": month, "snoozed": true});
    assert_eq!(refused(&b, of("gone", NOW)), "Category not found.");
    assert_eq!(refused(&b, of("food", "2026-11")), "Choose a valid month.");
    assert_eq!(refused(&b, of("payment", NOW)), format!("{} pays a credit card: its target is set from the card.",
        b.categories.iter().find(|c| c.id == "payment").unwrap().name));
    let c = b.categories.iter_mut().find(|c| c.id == "food").unwrap();
    c.target = 0;
    c.extra.clear();
    assert_eq!(refused(&b, of("food", NOW)), "This category has no target to snooze.");
    assert_eq!(says(&b, NOW), (false, None, 0));
    // A target that starts later has nothing to snooze until then.
    let mut later = monthly();
    later["goal_creation_month"] = json!("2027-02-01");
    assert_eq!([says(&budget(later.clone()), NOW).1, says(&budget(later), "2027-02").1], [None, Some(Snooze::Can)]);
    // What isn't a snooze is read as none, and doesn't stop one being added.
    let mut odd = budget(Value::Null);
    odd.categories.iter_mut().find(|c| c.id == "food").unwrap().extra.insert(KEY.into(), json!(["2027-01"]));
    assert!(months(food(&odd), NOW).is_empty());
    assert_eq!(months(food(&act(&odd, "2027-01", true).unwrap()), NOW), ["2027-01"]);
}
