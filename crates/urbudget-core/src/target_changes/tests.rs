//! Request 59: the shared fixture, `for_month`, the month rows and the two workflow actions.
//! All data is synthetic.
use super::*;
use crate::domain::{AvailableIndicator, CategorySummary};
use serde_json::json;

const FIXTURE: &str = include_str!("../../../../shared/fixtures/target-changes.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

/// A fixture case's budget, as of 18 December 2026.
fn case_budget(fx: &Value, case: &Value) -> Budget {
    let mut b: Budget = serde_json::from_value(case["budget"].clone()).unwrap();
    b.extra.insert("calculationAsOfMonth".into(), fx["asOfMonth"].clone());
    b.extra.insert("calculationAsOfDate".into(), fx["today"].clone());
    crate::domain::validate(&b).unwrap();
    b
}

fn row(b: &Budget, month: &str, id: &str) -> CategorySummary {
    crate::engine::calculate(b, month).unwrap().categories.into_iter().find(|c| c.id == id).unwrap()
}

fn indicator(i: AvailableIndicator) -> Value {
    serde_json::to_value(i).unwrap()
}

#[test]
fn the_shared_fixture_holds_month_by_month() {
    let fx = fixture();
    let cases = fx["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let b = case_budget(&fx, case);
        let id = case["categoryId"].as_str().unwrap();
        let category = b.categories.iter().find(|c| c.id == id).unwrap();
        let months: Vec<&String> = case["expected"].as_object().unwrap().keys().collect();
        let last = months.iter().max().unwrap();
        let history = crate::engine::calculate_history(&b, last).unwrap();
        for month in months {
            let e = &case["expected"][month];
            let r = row(&b, month, id);
            let at = format!("{name} {month}");
            // What the apps show: the row's change when there is one, and otherwise the category's own.
            let shown = r.target_change.as_ref().map_or(category.target, |c| c.target);
            assert_eq!(shown, e["target"].as_i64().unwrap(), "{at}: target");
            assert_eq!(for_month(category, month).target, shown, "{at}: for_month");
            assert_eq!(r.target_change.as_ref().map(|c| c.from.as_str()), e["from"].as_str(), "{at}: from");
            assert_eq!(r.needed, e["needed"].as_i64().unwrap(), "{at}: needed");
            assert_eq!(r.target_funding_funded, e["funded"].as_i64().unwrap(), "{at}: funded");
            assert_eq!(indicator(r.available_indicator), e["indicator"], "{at}: indicator");
            if let Some(change) = &r.target_change {
                if let Some(goal) = &change.goal {
                    assert_eq!(goal["goal_creation_month"], json!(format!("{}-01", change.from)), "{at}");
                }
            }
            // The whole history (from the budget's first month with money) reads each month as the
            // single month does.
            if let Some(h) = history.get(month.as_str()) {
                let h = h.categories.iter().find(|c| c.id == id).unwrap();
                assert_eq!((h.needed, h.target_funding_funded, &h.target_change), (r.needed, r.target_funding_funded, &r.target_change), "{at}: history");
            }
        }
    }
}

#[test]
fn a_month_row_carries_the_change_only_in_its_months() {
    let fx = fixture();
    let case = &fx["cases"][0];
    let b = case_budget(&fx, case);
    let december = serde_json::to_value(row(&b, "2026-12", "rent")).unwrap();
    assert!(december.get("targetChange").is_none(), "{december}");
    let january = serde_json::to_value(row(&b, "2027-01", "rent")).unwrap();
    assert_eq!(january["targetChange"], json!({
        "from": "2027-01",
        "target": 165000,
        "goal": {"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1,
                 "goal_needs_whole_amount": true, "goal_creation_month": "2027-01-01"},
    }));
    assert_eq!((january["monthTarget"].as_i64(), january["needed"].as_i64()), (Some(165000), Some(15000)));
}

fn rent() -> Budget {
    let fx = fixture();
    case_budget(&fx, &fx["cases"][0])
}

fn act(b: &Budget, action: Value) -> Result<Budget, String> {
    crate::workflows::apply(b.clone(), &action)
}

fn list(b: &Budget, id: &str) -> Option<Value> {
    b.categories.iter().find(|c| c.id == id).unwrap().extra.get(KEY).cloned()
}

fn monthly() -> Value {
    json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_needs_whole_amount": true})
}

#[test]
fn for_month_reads_the_version_in_effect_and_borrows_the_base() {
    let b = rent();
    let c = &b.categories[0];
    assert!(matches!(for_month(c, "2026-12"), Cow::Borrowed(_)));
    let january = for_month(c, "2027-01");
    assert!(matches!(january, Cow::Owned(_)));
    assert_eq!(january.target, 165000);
    assert_eq!(january.extra["goal"]["goal_creation_month"], "2027-01-01");
    // The view has no list, so reading it again for any month gives itself.
    assert!(!january.extra.contains_key(KEY));
    assert!(matches!(for_month(&january, "2026-11"), Cow::Borrowed(_)));
    // A date reads its month; a plain change has no goal.
    let mut plain = c.clone();
    plain.extra.insert(KEY.into(), json!([{"from": "2027-02", "target": 170000}]));
    let february = for_month(&plain, "2027-02-14");
    assert_eq!((february.target, february.extra.get("goal")), (170000, None));
    // A list on a card payment category or a linked loan goal is ignored as a whole.
    let mut payment = c.clone();
    payment.extra.insert("paymentAccountId".into(), json!("card"));
    assert!(matches!(for_month(&payment, "2027-02"), Cow::Borrowed(_)));
    let mut linked = c.clone();
    linked.target = 0;
    linked.extra.insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["car"]}));
    assert!(matches!(for_month(&linked, "2027-02"), Cow::Borrowed(_)));
    assert!(changes(&linked).is_empty() && changes(&payment).is_empty());
    // A change can't itself be a linked loan goal.
    let mut loan_change = c.clone();
    loan_change.extra.insert(KEY.into(), json!([{"from": "2027-02", "target": 0, "goal": {"goal_type": "LOAN", "loanAccountIds": ["car"]}}]));
    assert!(changes(&loan_change).is_empty());
}

#[test]
fn set_adds_a_later_month_sorted_with_its_creation_month() {
    let b = rent();
    // July first, then March: the list stays sorted; the engine sets the creation month.
    let mut goal = monthly();
    goal["goal_creation_month"] = json!("2020-01-01");
    let b = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-07", "target": 180000, "goal": goal})).unwrap();
    let b = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-03", "target": 170000, "goal": null})).unwrap();
    let stored = list(&b, "rent").unwrap();
    let months: Vec<&str> = stored.as_array().unwrap().iter().map(|e| e["from"].as_str().unwrap()).collect();
    assert_eq!(months, ["2027-01", "2027-03", "2027-07"]);
    assert_eq!(stored[2]["goal"]["goal_creation_month"], "2027-07-01");
    assert_eq!(stored[1], json!({"from": "2027-03", "target": 170000}));
    assert_eq!(row(&b, "2027-04", "rent").target_change.unwrap().target, 170000);
    assert_eq!(row(&b, "2027-08", "rent").target_change.unwrap().from, "2027-07");
    // Advisory: the budget stays at schema 2.
    assert_eq!(crate::format::required_schema(&b), 2);
    assert_eq!(b.schema_version, 2);
}

#[test]
fn set_refuses_a_new_month_not_after_today_or_the_base_start() {
    let b = rent();
    for month in ["2026-11", "2026-12"] {
        let refused = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": month, "target": 160000, "goal": monthly()}));
        assert_eq!(refused.unwrap_err(), "A change can only start after this month.", "{month}");
    }
    // A base that starts in February (Request 58's start month) takes changes from March.
    let mut later = b.clone();
    later.categories[0].extra["goal"]["goal_creation_month"] = json!("2027-02-01");
    later.categories[0].extra.remove(KEY);
    for month in ["2027-01", "2027-02"] {
        let refused = act(&later, json!({"type": "setTargetChange", "categoryId": "rent", "from": month, "target": 160000, "goal": monthly()}));
        assert_eq!(refused.unwrap_err(), "A change can only start after the month its target starts.", "{month}");
    }
    act(&later, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-03", "target": 160000, "goal": monthly()})).unwrap();
}

#[test]
fn the_change_in_effect_can_be_edited_once_its_month_has_come() {
    let mut b = rent();
    b.extra.insert("calculationAsOfMonth".into(), json!("2027-02"));
    b.extra.remove("calculationAsOfDate");
    // A field a newer app keeps on the entry survives the edit.
    b.categories[0].extra[KEY][0]["note"] = json!("kept");
    let edited = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-01", "target": 160000, "goal": monthly()})).unwrap();
    let stored = list(&edited, "rent").unwrap();
    assert_eq!((stored[0]["target"].as_i64(), &stored[0]["note"]), (Some(160000), &json!("kept")));
    assert_eq!(stored.as_array().unwrap().len(), 1);
    // December keeps the base; January on reads the edited change.
    assert_eq!(row(&edited, "2026-12", "rent").month_target, 150000);
    assert_eq!(row(&edited, "2027-02", "rent").month_target, 160000);
    // A month not listed can't be added in the past.
    let refused = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-02", "target": 160000, "goal": monthly()}));
    assert_eq!(refused.unwrap_err(), "A change can only start after this month.");
}

#[test]
fn set_refuses_categories_without_an_ordinary_target_and_bad_values() {
    let b = rent();
    let set = |b: &Budget, patch: Value| {
        let mut action = json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-03", "target": 170000, "goal": monthly()});
        for (k, v) in patch.as_object().unwrap() { action[k] = v.clone(); }
        act(b, action).unwrap_err()
    };
    let mut none = b.clone();
    none.categories[0].target = 0;
    none.categories[0].extra.insert("goal".into(), Value::Null);
    assert_eq!(set(&none, json!({})), "This category has no target to change from a later month.");
    let mut linked = b.clone();
    linked.categories[0].target = 0;
    linked.categories[0].extra.insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": []}));
    assert_eq!(set(&linked, json!({})), "A loan's plan sets this target, so it can't change from a later month.");
    assert_eq!(set(&b, json!({"categoryId": "nope"})), "Category not found.");
    assert_eq!(set(&b, json!({"from": "2027-3"})), "Choose a valid month.");
    assert_eq!(set(&b, json!({"from": "2027-13"})), "Choose a valid month.");
    assert_eq!(set(&b, json!({"target": 0})), "Enter a positive amount.");
    assert_eq!(set(&b, json!({"target": -5})), "Enter a positive amount.");
    assert!(set(&b, json!({"goal": {"goal_type": "LOAN"}})).contains("goal_type"));
    assert!(set(&b, json!({"goal": {"goal_type": "WEIRD"}})).contains("goal_type"));
    assert!(set(&b, json!({"goal": {"goal_type": "NEED", "goal_cadence": 99}})).contains("goal"));
    assert!(set(&b, json!({"goal": "NEED"})).contains("goal"));
    // A goal without a kind is a Monthly savings builder, as a category's own goal without one.
    let untyped = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-03", "target": 170000, "goal": {"goal_cadence": 1}})).unwrap();
    let march = for_month(&untyped.categories[0], "2027-03");
    assert_eq!((march.target, march.extra["goal"].get("goal_type"), &march.extra["goal"]["goal_creation_month"]), (170000, None, &json!("2027-03-01")));
}

#[test]
fn remove_takes_one_change_and_the_key_with_the_last() {
    let b = rent();
    let b = act(&b, json!({"type": "setTargetChange", "categoryId": "rent", "from": "2027-07", "target": 180000, "goal": monthly()})).unwrap();
    let b = act(&b, json!({"type": "removeTargetChange", "categoryId": "rent", "from": "2027-01"})).unwrap();
    assert_eq!(list(&b, "rent").unwrap().as_array().unwrap().len(), 1);
    // January is the base again; the base and the July change stay.
    assert_eq!((row(&b, "2027-01", "rent").month_target, row(&b, "2027-07", "rent").month_target), (150000, 180000));
    // A month that isn't listed changes nothing.
    let same = act(&b, json!({"type": "removeTargetChange", "categoryId": "rent", "from": "2027-02"})).unwrap();
    assert_eq!(list(&same, "rent"), list(&b, "rent"));
    let b = act(&b, json!({"type": "removeTargetChange", "categoryId": "rent", "from": "2027-07"})).unwrap();
    assert_eq!(list(&b, "rent"), None);
    assert_eq!(act(&b, json!({"type": "removeTargetChange", "categoryId": "rent", "from": "x"})).unwrap_err(), "Choose a valid month.");
    assert_eq!(act(&b, json!({"type": "removeTargetChange", "categoryId": "nope", "from": "2027-01"})).unwrap_err(), "Category not found.");
}

#[test]
fn an_older_app_keeps_the_list_and_removing_the_target_ignores_it() {
    let b = rent();
    // An older app's save: the category round-trips with the key it doesn't know.
    let json = serde_json::to_value(&b).unwrap();
    let back: Budget = serde_json::from_value(json).unwrap();
    assert_eq!(back.categories[0].extra[KEY], b.categories[0].extra[KEY]);
    // Editing the base keeps the changes: December reads the new base, January the change.
    let mut edited = back.clone();
    edited.categories[0].target = 155000;
    assert_eq!((row(&edited, "2026-12", "rent").month_target, row(&edited, "2027-01", "rent").month_target), (155000, 165000));
    // Removing the target there (amount 0, no goal) ignores the list everywhere.
    edited.categories[0].target = 0;
    edited.categories[0].extra.insert("goal".into(), Value::Null);
    let january = row(&edited, "2027-01", "rent");
    assert_eq!((january.month_target, january.needed, january.target_change), (0, 0, None));
}

// ---------- Milestone 2: the other reads of a target ----------

fn assigned(b: &Budget, month: &str, id: &str) -> i64 {
    b.assignments.iter().filter(|a| a.month == month && a.category_id == id).map(|a| a.amount).sum()
}

#[test]
fn underfunded_and_reduce_overfunding_use_the_months_target() {
    let b = rent();
    // January has 1,500.00 of the 1,650.00 the change asks: Underfunded adds 150.00.
    for limit in [false, true] {
        let after = act(&b, json!({"type": "autoAssign", "month": "2027-01", "mode": "underfunded", "categories": ["rent"], "limitToAvailable": limit})).unwrap();
        assert_eq!(assigned(&after, "2027-01", "rent"), 165000, "limit {limit}");
        // December, on the base, needs nothing more.
        let december = act(&b, json!({"type": "autoAssign", "month": "2026-12", "mode": "underfunded", "categories": ["rent"], "limitToAvailable": limit})).unwrap();
        assert_eq!(assigned(&december, "2026-12", "rent"), 150000, "limit {limit}");
    }
    let preview = crate::quick_assign::underfunded_preview(&b, "2027-01", &["rent".into()], true, None).unwrap();
    assert_eq!((preview.assigned, preview.needed_before, preview.remaining_need), (15000, 15000, 0));
    // February with 2,000.00 assigned: Reduce Overfunding keeps the change's 1,650.00, not 1,500.00.
    let mut over = b.clone();
    over.assignments.push(crate::domain::Assignment { extra: Default::default(), month: "2027-02".into(), category_id: "rent".into(), amount: 200000 });
    let reduced = act(&over, json!({"type": "autoAssign", "month": "2027-02", "mode": "reduceOverfunding", "categories": ["rent"]})).unwrap();
    assert_eq!(assigned(&reduced, "2027-02", "rent"), 165000);
}

#[test]
fn a_snoozed_change_is_unsnoozed_only_for_reduce_overfunding() {
    let fx = fixture();
    let case = fx["cases"].as_array().unwrap().iter().find(|c| c["name"] == "snoozedChange").unwrap();
    let mut b = case_budget(&fx, case);
    b.assignments.push(crate::domain::Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "internet".into(), amount: 60000 });
    // January's change is snoozed: Underfunded asks nothing; Reduce Overfunding keeps its 450.00.
    let under = act(&b, json!({"type": "autoAssign", "month": "2027-01", "mode": "underfunded", "categories": ["internet"], "limitToAvailable": false})).unwrap();
    assert_eq!(assigned(&under, "2027-01", "internet"), 60000);
    let reduced = act(&b, json!({"type": "autoAssign", "month": "2027-01", "mode": "reduceOverfunding", "categories": ["internet"]})).unwrap();
    assert_eq!(assigned(&reduced, "2027-01", "internet"), 45000);
}

/// A rent bill due on the 1st, 1,500.00 and 1,650.00 from January, and a spread need for
/// groceries, 400.00 and 500.00 from January.
fn forecast_budget() -> Budget {
    let mut b = rent();
    let rent = &mut b.categories[0];
    rent.extra["goal"]["goal_day"] = json!(1);
    rent.extra[KEY][0]["goal"]["goal_day"] = json!(1);
    let mut groceries = rent.clone();
    groceries.id = "groceries".into();
    groceries.name = "Groceries".into();
    groceries.group = "Everyday".into();
    groceries.target = 40000;
    groceries.extra.insert("goal".into(), json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_creation_month": "2026-01-01"}));
    groceries.extra.insert(KEY.into(), json!([{"from": "2027-01", "target": 50000, "goal": {"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1}}]));
    b.categories.push(groceries);
    crate::domain::validate(&b).unwrap();
    b
}

#[test]
fn the_forecast_counts_each_months_target() {
    let b = forecast_budget();
    let f = crate::reports::forecast(&b, "2026-12-18", "2027-02-28").unwrap();
    let bills: Vec<(&str, i64)> = f.ahead.planned.iter().filter(|p| p.category_id.as_deref() == Some("rent"))
        .map(|p| (p.date.as_str(), p.amount)).collect();
    // January 2027 and February ask for the change's 1,650.00.
    assert_eq!(bills, [("2027-01-01", -165000), ("2027-02-01", -165000)]);
    // The everyday figure is this month's: December's 400.00, then January's 500.00.
    assert_eq!(f.ahead.target_spending, 40000);
    let january = crate::reports::forecast(&b, "2027-01-10", "2027-03-31").unwrap();
    assert_eq!(january.ahead.target_spending, 50000);
    // How the Forecast counts groceries, read on a January day, is the change's.
    let read = crate::forecast_treatment::read(&b, "groceries", "2027-01-10", None).unwrap();
    assert_eq!((read.eligible, read.monthly), (true, 50000));
    // A change that turns the bill into a spread need from January drops its January bill.
    let mut spread = b.clone();
    spread.categories[0].extra[KEY][0]["goal"].as_object_mut().unwrap().remove("goal_day");
    let f = crate::reports::forecast(&spread, "2026-12-18", "2027-02-28").unwrap();
    assert!(f.ahead.planned.iter().all(|p| p.category_id.as_deref() != Some("rent")));
}

#[test]
fn widgets_show_the_months_target() {
    let b = rent();
    let s = crate::widgets::snapshot(&b, "2027-01-10").unwrap();
    let rent = s.categories.iter().find(|c| c.id == "rent").unwrap();
    assert_eq!((rent.target_required, rent.target_funded, rent.needed, rent.status.as_str()), (165000, 150000, 15000, "underfunded"));
    let s = crate::widgets::snapshot(&b, "2026-12-18").unwrap();
    let rent = s.categories.iter().find(|c| c.id == "rent").unwrap();
    assert_eq!((rent.target_required, rent.needed), (150000, 0));
}

#[test]
fn fresh_start_keeps_the_changes() {
    let b = rent();
    let next = crate::fresh_start::create(&b, "Next", "2026-12-31").unwrap();
    let rent = next.categories.iter().find(|c| c.id == "rent").unwrap();
    assert_eq!(rent.extra[KEY], b.categories[0].extra[KEY]);
    assert_eq!(for_month(rent, "2027-01").target, 165000);
    // Target changes need nothing newer; the fresh start is at schema 3 only because every new
    // budget is (Request 35).
    assert_eq!(crate::format::required_schema(&next), 2);
    assert_eq!(next.schema_version, crate::domain::NEW_BUDGET_SCHEMA);
}
