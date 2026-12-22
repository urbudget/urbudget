//! The target editors' form: the shared fixture (`shared/fixtures/target-form.json`) through the
//! goal a form saves (`goal_for`) and the two save actions, the fields an editor opens with, the apps' own unit
//! tests of their builders (Android `TargetGoalTest`, iPhone `TargetTimingTests`, the desktop's
//! `updateTarget` and `goalForChange`) checked against what the engine then asks for, and the
//! actions and reads that take a form. All data is synthetic.
use super::*;
use crate::domain::Budget;
use serde_json::json;

const FIXTURE: &str = include_str!("../../../../../shared/fixtures/target-form.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

/// The fixture's budget with `category` its only one.
fn fixture_budget(fx: &Value, category: &Value) -> Budget {
    let mut b: Budget = serde_json::from_value(fx["budget"].clone()).unwrap();
    b.categories = vec![serde_json::from_value(category.clone()).unwrap()];
    b
}

/// The goal `form` saves for the budget's category "c", null for a plain amount each month.
fn target_goal(b: &Budget, form: &Value) -> Result<Value, String> {
    let c = b.categories.iter().find(|c| c.id == "c").unwrap();
    Ok(goal_for(c, &parse(form)?)?.unwrap_or(Value::Null))
}

#[test]
fn the_shared_fixture_holds_case_by_case() {
    let fx = fixture();
    let cases = fx["cases"].as_array().unwrap();
    assert!(cases.len() > 50, "{} cases", cases.len());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let b = fixture_budget(&fx, &case["category"]);
        let read = target_goal(&b, &case["form"]);
        let form: Form = serde_json::from_value(case["form"].clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let built = goal(&stored(&b.categories[0], &form), &form);
        match case.get("error") {
            Some(code) => {
                assert_eq!(read.as_ref().err(), case["message"].as_str().map(str::to_owned).as_ref(), "{name}");
                assert_eq!(built.err().map(FormError::code).as_deref(), code.as_str(), "{name}");
            }
            None => {
                assert_eq!(read.as_ref().ok(), Some(&case["goal"]), "{name}: {read:?}");
                assert_eq!(built.unwrap().unwrap_or(Value::Null), case["goal"], "{name}");
            }
        }
    }
}

/// What the two save actions store from each case's form: the goal the read returns.
#[test]
fn the_save_actions_store_the_fixtures_goals() {
    let fx = fixture();
    for case in fx["cases"].as_array().unwrap().iter().filter(|c| c.get("goal").is_some()) {
        let name = case["name"].as_str().unwrap();
        let mut b = fixture_budget(&fx, &case["category"]);
        b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
        let form = &case["form"];
        let saved = if form["from"].is_null() {
            let after = crate::workflows::apply(b, &json!({"type": "setTarget", "categoryId": "c", "form": form}))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(after.categories[0].target, form["amount"].as_i64().unwrap(), "{name}");
            after.categories[0].extra.get("goal").cloned().unwrap_or(Value::Null)
        } else {
            let after = crate::workflows::apply(b, &json!({"type": "setTargetChange", "categoryId": "c", "form": form}))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let list = after.categories[0].extra[crate::target_changes::KEY].as_array().unwrap().clone();
            let entry = list.iter().find(|e| e["from"] == form["from"]).unwrap_or_else(|| panic!("{name}: {list:?}"));
            assert_eq!(entry["target"], form["amount"], "{name}");
            entry.get("goal").cloned().unwrap_or(Value::Null)
        };
        assert_eq!(saved, case["goal"], "{name}");
    }
}

/// The fixture's refused forms are refused by the actions too, in the same words.
#[test]
fn the_save_actions_refuse_the_fixtures_refusals() {
    let fx = fixture();
    for case in fx["cases"].as_array().unwrap().iter().filter(|c| c.get("error").is_some()) {
        let name = case["name"].as_str().unwrap();
        let mut b = fixture_budget(&fx, &case["category"]);
        b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
        let form = &case["form"];
        let kind = if form["from"].is_null() { "setTarget" } else { "setTargetChange" };
        let refused = crate::workflows::apply(b, &json!({"type": kind, "categoryId": "c", "form": form})).map(|_| ());
        assert_eq!(refused.err().as_deref(), case["message"].as_str(), "{name}");
    }
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

/// 100.00 every Saturday, made on Tuesday 20 October 2026, as YNAB exports it.
fn saturdays() -> Map<String, Value> {
    object(json!({"goal_type": "NEED", "goal_cadence": 2, "goal_cadence_frequency": 1, "goal_day": 6,
        "goal_needs_whole_amount": true, "goal_target": 100000, "goal_creation_month": "2026-10-20"}))
}

/// 100.00 every second Saturday, counted from 10 October.
fn fortnightly() -> Map<String, Value> {
    object(json!({"goal_type": "NEED", "goal_cadence": 2, "goal_cadence_frequency": 2, "goal_day": 6,
        "goal_needs_whole_amount": true, "goal_target": 100000, "goal_creation_month": "2026-10-01", "goal_target_date": "2026-10-10"}))
}

fn opened(goal: &Map<String, Value>, month: &str, from: Option<&str>) -> Fields {
    Fields::opening(Some(goal), month, from)
}

/// The form saving `fields` for `amount` over the stored version, in `month`.
fn form(fields: Fields, amount: i64, month: &str, from: Option<&str>, new_change: bool) -> Form {
    Form { fields, opened: None, amount, month: month.into(), from: from.map(str::to_owned), new_change, snoozed: None }
}

fn save(goal_: &Map<String, Value>, fields: Fields, amount: i64, month: &str, from: Option<&str>, new_change: bool) -> Result<Value, FormError> {
    let stored = Stored { goal: Some(goal_.clone()), target: goal_.get("goal_target").and_then(Value::as_i64).unwrap_or(0) / 10 };
    goal(&stored, &form(fields, amount, month, from, new_change)).map(Option::unwrap)
}

#[test]
fn the_fields_open_as_the_engine_reads_the_goal() {
    // As the iPhone's TargetTiming(goal:month:from:) opens on it.
    assert_eq!(opened(&saturdays(), "2026-12", None), Fields {
        behaviour: "set".into(), cadence: 2, interval: Some(1), weekday: 6, month_day: 0,
        due: Some("2026-12-28".into()), start: Some("2026-10".into()),
    });
    // None: a new target's, starting in the month shown; a change's date in its own month.
    let none = Fields::opening(None, "2026-12", Some("2027-03"));
    assert_eq!((none.behaviour.as_str(), none.cadence, none.due.as_deref(), none.start.as_deref()), ("set", 1, Some("2027-03-28"), Some("2026-12")));
    // An imported month is its first day; a refill is a NEED without the whole amount.
    let refill = object(json!({"goal_type": "NEED", "goal_needs_whole_amount": false, "goal_target_month": "2025-06"}));
    let fields = opened(&refill, "2026-12", None);
    assert_eq!((fields.behaviour.as_str(), fields.due.as_deref()), ("refill", Some("2025-06-01")));
    // No kind is a Monthly savings builder; null cadence is monthly; a monthly day isn't a weekday.
    let typeless = opened(&object(json!({"goal_cadence": null, "goal_day": 20})), "2026-12", None);
    assert_eq!((typeless.behaviour.as_str(), typeless.cadence, typeless.weekday, typeless.month_day), ("MF", 1, 0, 20));
    // Out of range as the engine clamps it.
    let odd = opened(&object(json!({"goal_type": "NEED", "goal_cadence": 2, "goal_cadence_frequency": 500, "goal_day": 9})), "2026-12", None);
    assert_eq!((odd.interval, odd.weekday), (Some(100), 6));
}

/// What the engine says the category needs in `month` with nothing assigned (iPhone's `needed`).
fn needed(goal: &Value, target: i64, changes: Option<Value>, month: &str) -> i64 {
    let mut category = json!({"id": "food", "name": "Groceries", "group": "Everyday", "target": target, "goal": goal});
    if let Some(changes) = changes {
        category["targetChanges"] = changes;
    }
    let b: Budget = serde_json::from_value(json!({"schemaVersion": 2, "name": "Timing", "currency": "USD",
        "accounts": [{"id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 1000000, "archived": false}],
        "categories": [category], "transactions": [], "assignments": [],
        "calculationAsOfMonth": month, "calculationAsOfDate": format!("{month}-01")})).unwrap();
    crate::engine::calculate(&b, month).unwrap().categories.into_iter().find(|c| c.id == "food").unwrap().needed
}

/// iPhone: a save with no changes, or a new amount, keeps a weekly target's creation day, and the
/// engine still asks for October's two Saturdays from the 20th, not five.
#[test]
fn a_new_amount_keeps_a_weekly_targets_creation_day() {
    let goal_ = Value::Object(saturdays());
    assert_eq!(needed(&goal_, 10000, None, "2026-10"), 20000, "the 24th and the 31st");
    let fields = opened(&saturdays(), "2026-12", None);
    assert_eq!(save(&saturdays(), fields.clone(), 10000, "2026-12", None, false).unwrap(), goal_, "nothing changed");
    let more = save(&saturdays(), fields.clone(), 12000, "2026-12", None, false).unwrap();
    let mut expected = saturdays();
    expected.insert("goal_target".into(), json!(120000));
    assert_eq!(more, Value::Object(expected), "only the amount");
    assert_eq!(needed(&more, 12000, None, "2026-10"), 24000, "still two Saturdays");
    // Another weekday is new timing, written afresh; it was still made on the 20th.
    let sundays = save(&saturdays(), Fields { weekday: 0, ..fields.clone() }, 10000, "2026-12", None, false).unwrap();
    assert_eq!((sundays["goal_day"].as_i64(), sundays["goal_creation_month"].as_str()), (Some(0), Some("2026-10-20")));
}

/// iPhone: every second week keeps the week it counts from through a new amount.
#[test]
fn a_new_amount_keeps_the_week_every_second_week_counts_from() {
    assert_eq!(needed(&Value::Object(fortnightly()), 10000, None, "2026-10"), 20000, "the 10th and the 24th");
    let fields = opened(&fortnightly(), "2026-12", None);
    let more = save(&fortnightly(), fields.clone(), 15000, "2026-12", None, false).unwrap();
    assert_eq!(more["goal_target_date"], "2026-10-10");
    assert_eq!(needed(&more, 15000, None, "2026-10"), 30000, "not the 3rd, 17th and 31st");
    let third = save(&fortnightly(), Fields { interval: Some(3), ..fields }, 10000, "2026-12", None, false).unwrap();
    assert_eq!(third["goal_cadence_frequency"], 3);
    assert!(third.get("goal_target_date").is_none());
}

/// iPhone and Android: a change keeps its timing, and a new one goes on in the same weeks.
#[test]
fn a_new_change_goes_on_in_the_same_weeks() {
    let mut change = fortnightly();
    change.insert("goal_creation_month".into(), json!("2027-01-01"));
    change.insert("goal_target_date".into(), json!("2027-01-09"));
    let edited = save(&change, opened(&change, "2026-12", Some("2027-01")), 10000, "2026-12", Some("2027-01"), false).unwrap();
    assert_eq!(edited, Value::Object(change));
    // Every second Saturday from October's first: the 3rd, 17th, 31st, … 9 and 23 January.
    let mut base = fortnightly();
    base.remove("goal_target_date");
    assert_eq!(needed(&Value::Object(base.clone()), 10000, None, "2027-01"), 20000);
    let new = save(&base, opened(&base, "2026-12", Some("2027-01")), 12000, "2026-12", Some("2027-01"), true).unwrap();
    assert_eq!((new["goal_creation_month"].as_str(), new["goal_target_date"].as_str()), (Some("2027-01-01"), Some("2026-10-01")));
    let changes = json!([{"from": "2027-01", "target": 12000, "goal": new}]);
    assert_eq!(needed(&Value::Object(base), 10000, Some(changes), "2027-01"), 24000, "the 9th and the 23rd, not the 2nd, 16th and 30th");
}

/// Android: a fortnightly change copied from a goal created on the 20th counts its weeks from the
/// 1st of that month, as the base did, and the change's own creation month is its month.
#[test]
fn a_new_changes_anchor_follows_the_version_it_copies() {
    let old = object(json!({"goal_type": "NEED", "goal_creation_month": "2026-10-20", "goal_cadence": 2, "goal_day": 6, "goal_cadence_frequency": 2}));
    let open = opened(&old, "2026-12", Some("2027-01"));
    let copied = save(&old, open.clone(), 12000, "2026-12", Some("2027-01"), true).unwrap();
    assert_eq!((copied["goal_target_date"].as_str(), copied["goal_creation_month"].as_str()), (Some("2026-10-01"), Some("2027-01-01")));
    assert!(save(&old, Fields { weekday: 1, ..open.clone() }, 12000, "2026-12", Some("2027-01"), true).unwrap().get("goal_target_date").is_none());
    let mut anchored = old.clone();
    anchored.insert("goal_target_date".into(), json!("2026-10-24"));
    assert_eq!(save(&anchored, open.clone(), 12000, "2026-12", Some("2027-01"), true).unwrap()["goal_target_date"], "2026-10-24");
    // Editing a change already there (not new) never adds one.
    assert!(save(&old, open, 12000, "2026-12", Some("2027-01"), false).unwrap().get("goal_target_date").is_none());
}

/// The desktop's goalForChange: the anchor is the start of the version copied.
#[test]
fn the_desktops_change_goal_is_the_same() {
    let original = object(json!({"goal_type": "NEED", "goal_cadence": 2, "goal_cadence_frequency": 2, "goal_day": 6, "goal_creation_month": "2026-10-20"}));
    let open = opened(&original, "2026-12", Some("2027-01"));
    let goal_ = save(&original, open.clone(), 100, "2026-12", Some("2027-01"), true).unwrap();
    assert_eq!((goal_["goal_target_date"].as_str(), goal_["goal_creation_month"].as_str()), (Some("2026-10-01"), Some("2027-01-01")));
}

/// The desktop's updateTarget: hidden timing doesn't come along into another behaviour.
#[test]
fn hidden_timing_never_carries_into_another_behaviour() {
    // A yearly target's date and day go when it becomes weekly.
    let yearly = object(json!({"goal_type": "NEED", "goal_cadence": 13, "goal_target_date": "2026-12-31", "goal_day": 31}));
    let weekly = save(&yearly, Fields { cadence: 2, ..opened(&yearly, "2026-12", None) }, 100, "2026-12", None, false).unwrap();
    assert_eq!(weekly["goal_cadence"], 2);
    assert!(weekly.get("goal_target_date").is_none());
    assert_eq!(weekly["goal_day"], 0, "Sunday, not the 31st");
}

#[test]
fn the_save_actions_take_a_form_in_place_of_a_goal() {
    let fx = fixture();
    let mut b = fixture_budget(&fx, &json!({"id": "c", "name": "Groceries", "group": "Everyday", "target": 10000, "goal": saturdays()}));
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    let fields = json!({"behaviour": "set", "cadence": 2, "weekday": 6, "start": "2026-10"});
    let base = json!({"fields": fields, "amount": 12000, "month": "2026-12", "snoozed": true});
    // setTarget: the target and goal the form saves, with its Forecast treatment as before.
    let after = crate::workflows::apply(b.clone(), &json!({"type": "setTarget", "categoryId": "c", "form": base})).unwrap();
    let mut expected = saturdays();
    expected.insert("goal_target".into(), json!(120000));
    expected.insert("goal_snoozed_at".into(), json!("2026-12-01"));
    assert_eq!((after.categories[0].target, &after.categories[0].extra["goal"]), (12000, &Value::Object(expected)));
    // A target it also names must be the form's; a change's form goes with setTargetChange.
    let mismatch = crate::workflows::apply(b.clone(), &json!({"type": "setTarget", "categoryId": "c", "target": 100, "form": base}));
    assert!(mismatch.unwrap_err().contains("isn't the action's target"));
    let mut change = base.clone();
    change["from"] = json!("2027-02");
    let wrong = crate::workflows::apply(b.clone(), &json!({"type": "setTarget", "categoryId": "c", "form": change}));
    assert!(wrong.unwrap_err().contains("setTargetChange"));
    // setTargetChange: the form's from, or the action's when the form leaves it out; never two.
    change["newChange"] = json!(true);
    change.as_object_mut().unwrap().remove("snoozed");
    let added = crate::workflows::apply(b.clone(), &json!({"type": "setTargetChange", "categoryId": "c", "form": change})).unwrap();
    let list = added.categories[0].extra[crate::target_changes::KEY].clone();
    assert_eq!(list[0]["from"], "2027-02");
    assert_eq!(list[0]["goal"]["goal_creation_month"], "2027-02-01");
    assert_eq!(list[0]["target"], 12000);
    let mut unnamed = change.clone();
    unnamed.as_object_mut().unwrap().remove("from");
    let named = crate::workflows::apply(b.clone(), &json!({"type": "setTargetChange", "categoryId": "c", "from": "2027-02", "form": unnamed})).unwrap();
    assert_eq!(named.categories[0].extra[crate::target_changes::KEY], list);
    let two = crate::workflows::apply(b.clone(), &json!({"type": "setTargetChange", "categoryId": "c", "from": "2027-03", "form": change}));
    assert!(two.unwrap_err().contains("not 2027-03"));
    let neither = crate::workflows::apply(b.clone(), &json!({"type": "setTargetChange", "categoryId": "c", "form": unnamed}));
    assert_eq!(neither.unwrap_err(), "Choose a valid month.");
    // The engine's own rules still apply to what the form saves: a new change only after this month.
    let mut past = change.clone();
    past["from"] = json!("2026-12");
    let refused = crate::workflows::apply(b.clone(), &json!({"type": "setTargetChange", "categoryId": "c", "form": past}));
    assert_eq!(refused.unwrap_err(), "A change can only start after this month.");
    // A form that isn't one is said as such.
    let typo = crate::workflows::apply(b, &json!({"type": "setTarget", "categoryId": "c", "form": {"fields": {"behavior": "set"}, "amount": 1, "month": "2026-12"}}));
    assert!(typo.unwrap_err().starts_with("Invalid form:"));
}

#[test]
fn the_forecast_treatment_read_takes_a_form() {
    let b = crate::test_support::sample();
    let c = b.categories.iter().find(|c| c.target > 0 || c.extra.get("goal").is_some()).unwrap_or(&b.categories[0]).clone();
    let today = crate::calendar::local_today();
    let month = &today[..7];
    let fields = json!({"behaviour": "set", "cadence": 1, "monthDay": 15, "start": month});
    let form = json!({"fields": fields, "amount": 50000, "month": month});
    let draft = goal_for(&c, &parse(&form).unwrap()).unwrap().unwrap_or(Value::Null);
    let with_form = crate::commands::read(&b, "forecastTreatment", &json!({"categoryId": c.id, "today": today, "form": form})).unwrap();
    let with_draft = crate::commands::read(&b, "forecastTreatment", &json!({"categoryId": c.id, "today": today, "draft": {"target": 50000, "goal": draft}})).unwrap();
    assert_eq!(with_form, with_draft);
    // A form it can't save yet, or with no amount, reads the saved target, as no draft does.
    let saved = crate::commands::read(&b, "forecastTreatment", &json!({"categoryId": c.id, "today": today})).unwrap();
    let undated = json!({"fields": {"behaviour": "TBD", "due": ""}, "amount": 50000, "month": month});
    assert_eq!(crate::commands::read(&b, "forecastTreatment", &json!({"categoryId": c.id, "today": today, "form": undated})).unwrap(), saved);
    let empty = json!({"fields": fields, "amount": 0, "month": month});
    assert_eq!(crate::commands::read(&b, "forecastTreatment", &json!({"categoryId": c.id, "today": today, "form": empty})).unwrap(), saved);
    // The category must be there.
    assert_eq!(crate::commands::read(&b, "forecastTreatment", &json!({"categoryId": "nope", "today": today, "form": form})).unwrap_err(), "Category not found.");
}

#[test]
fn the_target_fields_read_opens_each_version_as_the_engine_reads_it() {
    let fx = fixture();
    let category = json!({"id":"c","name":"Rent","group":"Bills","target":50_000,
        "goal":{"goal_type":"NEED","goal_cadence":2,"goal_cadence_frequency":1,"goal_day":6,"goal_target":500_000,
                "goal_needs_whole_amount":false,"goal_creation_month":"2026-10-01"}});
    let b = fixture_budget(&fx, &category);
    let read = |p: Value| crate::commands::read(&b, "targetFields", &p).unwrap();
    let own = read(json!({"categoryId":"c","month":"2026-12"}));
    assert_eq!(own["amount"], 50_000);
    assert_eq!(own["fields"], serde_json::to_value(Fields::opening(Some(&saturdays_like(&category)), "2026-12", None)).unwrap());
    assert_eq!((own["fields"]["behaviour"].as_str(), own["fields"]["cadence"].as_i64(), own["fields"]["weekday"].as_i64()),
        (Some("refill"), Some(2), Some(6)));
    // A new change copies the version in effect in the month shown.
    let new = read(json!({"categoryId":"c","month":"2026-12","from":"2027-02","newChange":true}));
    assert_eq!(new["amount"], 50_000);
    assert_eq!(new["fields"]["behaviour"], "refill");
    // A change that isn't there opens as nothing: a plain amount of 0.
    let gone = read(json!({"categoryId":"c","month":"2026-12","from":"2027-02"}));
    assert_eq!((gone["amount"].as_i64(), gone["fields"]["behaviour"].as_str()), (Some(0), Some("set")));
    assert!(crate::commands::read(&b, "targetFields", &json!({"categoryId":"c","month":"12/2026"})).is_err());
    assert_eq!(crate::commands::read(&b, "targetFields", &json!({"categoryId":"gone","month":"2026-12"})).unwrap_err(), "Category not found.");
    assert_eq!(crate::commands::read(&b, "targetFields", &json!({"categoryId":7,"month":"2026-12"})).unwrap_err(), "Category not found.");
    // Not snoozed in December; the snooze switch opens on.
    assert_eq!(own["snoozed"], false);
    let mut snoozed = category.clone();
    snoozed["goal"]["goal_snoozed_at"] = json!("2026-12-01");
    let b = fixture_budget(&fx, &snoozed);
    let read = |p: Value| crate::commands::read(&b, "targetFields", &p).unwrap();
    assert_eq!(read(json!({"categoryId":"c","month":"2026-12"}))["snoozed"], true);
    assert_eq!(read(json!({"categoryId":"c","month":"2027-01"}))["snoozed"], false);
    // A new change copies the version, not that month's snooze.
    assert_eq!(read(json!({"categoryId":"c","month":"2026-12","from":"2027-02","newChange":true}))["snoozed"], false);
    // A new category's dialog: no category yet, or one said to be new, opens on a new target.
    let fresh = json!({"fields": Fields::opening(None, "2026-12", None), "amount": 0, "snoozed": false});
    let opening = |v: Value| json!({"fields": v["fields"], "amount": v["amount"], "snoozed": v["snoozed"]});
    assert_eq!(opening(read(json!({"month":"2026-12"}))), fresh);
    assert_eq!(opening(read(json!({"categoryId":null,"month":"2026-12"}))), fresh);
    assert_eq!(opening(read(json!({"categoryId":"c","newCategory":true,"month":"2026-12"}))), fresh);
    assert_eq!(read(json!({"month":"2026-12","from":"2027-02"}))["fields"], json!(Fields::opening(None, "2026-12", Some("2027-02"))));
    assert!(crate::commands::read(&b, "targetFields", &json!({"month":"12/2026"})).is_err());
}

fn saturdays_like(category: &Value) -> Map<String, Value> {
    category["goal"].as_object().unwrap().clone()
}

/// Rent: 1,500 set aside each month from October 2026, changing to 1,650 from February 2027 and to
/// a weekly 400 from June 2027; the budget's current month is `current`.
fn changing(current: &str) -> Budget {
    let fx = fixture();
    let category = json!({"id":"c","name":"Rent","group":"Bills","target":150_000,
        "goal":{"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_needs_whole_amount":true,"goal_creation_month":"2026-10-01"},
        "targetChanges":[
            {"from":"2027-02","target":165_000,"goal":{"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_creation_month":"2027-02-01"}},
            {"from":"2027-06","target":40_000,"goal":{"goal_type":"NEED","goal_cadence":2,"goal_cadence_frequency":2,"goal_needs_whole_amount":false,"goal_creation_month":"2027-06-01"}}]});
    let mut b = fixture_budget(&fx, &category);
    b.extra.insert("calculationAsOfMonth".into(), json!(current));
    b
}

fn fields_read(b: &Budget, params: Value) -> Value {
    crate::commands::read(b, "targetFields", &params).unwrap()
}

#[test]
fn limits_follow_shown_current_and_base_start() {
    // The month shown is the latest: a change starts after it.
    let b = changing("2026-11");
    assert_eq!(fields_read(&b, json!({"categoryId":"c","month":"2026-12"}))["fromLimits"]["earliest"], "2027-01");
    // The current month is later than the month shown.
    let b = changing("2027-03");
    assert_eq!(fields_read(&b, json!({"categoryId":"c","month":"2026-12"}))["fromLimits"]["earliest"], "2027-04");
    // The target's own start is later than both.
    let mut later = changing("2026-08");
    later.categories[0].extra["goal"]["goal_creation_month"] = json!("2026-11-01");
    assert_eq!(fields_read(&later, json!({"categoryId":"c","month":"2026-09"}))["fromLimits"]["earliest"], "2026-12");
    // A new category's: the month shown and the current month.
    assert_eq!(fields_read(&b, json!({"month":"2027-05"}))["fromLimits"], json!({"earliest":"2027-06","taken":[]}));
    assert_eq!(fields_read(&b, json!({"month":"2027-05"}))["startLimits"], json!({}));
}

#[test]
fn taken_months_and_default_from_skip_existing_changes() {
    let b = changing("2026-12");
    let read = fields_read(&b, json!({"categoryId":"c","month":"2027-01"}));
    assert_eq!(read["fromLimits"], json!({"earliest":"2027-02","taken":["2027-02","2027-06"]}));
    // February has its change: a new one opens on March.
    assert_eq!(read["defaultFrom"], "2027-03");
    let mut busy = b.clone();
    busy.categories[0].extra["targetChanges"].as_array_mut().unwrap()
        .insert(1, json!({"from":"2027-03","target":170_000}));
    assert_eq!(fields_read(&busy, json!({"categoryId":"c","month":"2027-01"}))["defaultFrom"], "2027-04");
    assert_eq!(fields_read(&b, json!({"categoryId":"c","month":"2026-12"}))["defaultFrom"], "2027-01");
}

#[test]
fn start_limit_is_the_month_before_the_first_change() {
    let b = changing("2026-12");
    assert_eq!(fields_read(&b, json!({"categoryId":"c","month":"2026-12"}))["startLimits"], json!({"latest":"2027-01"}));
    let mut plain = b.clone();
    plain.categories[0].extra.remove("targetChanges");
    assert_eq!(fields_read(&plain, json!({"categoryId":"c","month":"2026-12"}))["startLimits"], json!({}));
}

#[test]
fn from_refusal_words_for_not_after_shown_and_taken() {
    let b = changing("2026-12");
    let refusal = |from: &str| fields_read(&b, json!({"categoryId":"c","month":"2027-01","from":from,"newChange":true})).get("fromRefusal").cloned();
    assert_eq!(refusal("2027-01"), Some(json!({"text":"Choose a month after {month}.","amounts":[],"months":["2027-01"]})));
    assert_eq!(refusal("2026-11"), Some(json!({"text":"Choose a month after {month}.","amounts":[],"months":["2027-01"]})));
    assert_eq!(refusal("2027-06"), Some(json!({"text":"There's already a change from {month}.","amounts":[],"months":["2027-06"]})));
    assert_eq!(refusal("2027-03"), None);
    // Only a new change's From is refused: opening the change at June is editing it.
    assert!(fields_read(&b, json!({"categoryId":"c","month":"2027-01","from":"2027-06"})).get("fromRefusal").is_none());
    let arabic = crate::i18n::with_language(crate::i18n::Language::Arabic, || refusal("2027-06").unwrap());
    assert_eq!(arabic["text"], "يوجد تغيير بالفعل ابتداءً من \u{2068}{month}\u{2069}.");
}

fn words_of(goal: Value) -> (String, Value) {
    let goal = goal.as_object().cloned();
    (kind_words(goal.as_ref()), json!(words(goal.as_ref())))
}

fn said(text: &str) -> Value {
    json!({"text": text, "amounts": [], "months": []})
}

#[test]
fn kind_and_cadence_words_for_each_behaviour_and_cadence() {
    let need = |cadence: Value, every: Value, whole: Value| json!({"goal_type":"NEED","goal_cadence":cadence,"goal_cadence_frequency":every,
        "goal_needs_whole_amount":whole,"goal_target_date":"2027-03-15"});
    let set = |cadence: i64, every: i64| words_of(need(json!(cadence), json!(every), json!(true)));
    let refill = |cadence: i64, every: i64| words_of(need(json!(cadence), json!(every), json!(false)));
    assert_eq!(set(1, 1), ("Set aside".into(), said("Set aside each month")));
    assert_eq!(set(1, 3).1, said("Set aside every 3 months"));
    assert_eq!(set(2, 1).1, said("Set aside each week"));
    assert_eq!(set(2, 2).1, said("Set aside every 2 weeks"));
    assert_eq!(set(13, 1).1, said("Set aside each year"));
    assert_eq!(set(13, 3).1, said("Set aside every 3 years"));
    assert_eq!(set(14, 1).1, said("Set aside every two years"));
    assert_eq!(set(4, 1).1, said("Set aside every 3 months"));
    assert_eq!(set(0, 1).1, json!({"text":"Set aside once, by {date}","amounts":[],"months":[],"dates":["2027-03-15"]}));
    assert_eq!(refill(1, 1), ("Refill up to".into(), said("Refill up to each month")));
    assert_eq!(refill(2, 3).1, said("Refill up to every 3 weeks"));
    assert_eq!(refill(13, 2).1, said("Refill up to every 2 years"));
    assert_eq!(refill(14, 1).1, said("Refill up to every two years"));
    assert_eq!(refill(0, 1).1["text"], "Refill up to once, by {date}");
    // A blank or 0 every counts 1, a missing cadence is monthly, and set aside is the default.
    assert_eq!(words_of(need(json!(2), Value::Null, Value::Null)).1, said("Set aside each week"));
    assert_eq!(words_of(need(json!(1), json!(0), json!(true))).1, said("Set aside each month"));
    assert_eq!(words_of(json!({"goal_type":"NEED"})).1, said("Set aside each month"));
    // Once without a date reads as each month.
    assert_eq!(words_of(json!({"goal_type":"NEED","goal_cadence":0})).1, said("Set aside each month"));
    // The other kinds.
    assert_eq!(words_of(json!({"goal_type":"TB"})), ("Balance target".into(), said("Balance target")));
    assert_eq!(words_of(json!({"goal_type":"TBD","goal_target_month":"2027-05"})).1,
        json!({"text":"Balance target by {date}","amounts":[],"months":[],"dates":["2027-05-01"]}));
    assert_eq!(words_of(json!({"goal_type":"DEBT"})), ("Loan payment target".into(), said("Loan payment target")));
    assert_eq!(words_of(json!({"goal_type":"MF"})), ("Monthly funding".into(), said("Monthly funding")));
    assert_eq!(words_of(json!({"goal_cadence":1})), ("Monthly funding".into(), said("Monthly funding")), "no kind is a Monthly savings builder");
    assert_eq!(words_of(Value::Null), ("Set aside".into(), said("Set aside")), "a plain amount each month");
    // In the language in use, with its plural forms.
    let russian = crate::i18n::with_language(crate::i18n::Language::Russian, || set(2, 5).1);
    assert_eq!(russian["text"], "Откладывать каждые 5 недель");
    let arabic = crate::i18n::with_language(crate::i18n::Language::Arabic, || set(1, 2).1);
    assert_eq!(arabic["text"], "تجنيب كل شهرين");
    // The read says the words of the version it opens.
    let b = changing("2026-12");
    let read = fields_read(&b, json!({"categoryId":"c","month":"2026-12"}));
    assert_eq!((read["kindWords"].as_str(), &read["words"]), (Some("Set aside"), &said("Set aside each month")));
    let june = fields_read(&b, json!({"categoryId":"c","month":"2026-12","from":"2027-06"}));
    assert_eq!((june["kindWords"].as_str(), &june["words"]), (Some("Refill up to"), &said("Refill up to every 2 weeks")));
}

#[test]
fn ahead_lists_changes_after_the_month_with_words() {
    let b = changing("2026-12");
    let ahead = |month: &str| fields_read(&b, json!({"categoryId":"c","month":month}))["ahead"].clone();
    assert_eq!(ahead("2026-12"), json!([
        {"from":"2027-02","amount":165_000,"words":said("Set aside each month")},
        {"from":"2027-06","amount":40_000,"words":said("Refill up to every 2 weeks")}]));
    assert_eq!(ahead("2027-02").as_array().unwrap().len(), 1, "the change in effect isn't ahead");
    assert_eq!(ahead("2027-06"), json!([]));
    assert_eq!(fields_read(&b, json!({"month":"2026-12"}))["ahead"], json!([]));
}
