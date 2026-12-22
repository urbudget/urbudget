use super::*;
use crate::test_support::sample;

const CURRENT: &str = "2026-12";

fn budget(target: i64, goal: Value, changes: Value) -> Budget {
    let mut b = sample();
    b.extra.insert("calculationAsOfMonth".into(), json!(CURRENT));
    b.extra.insert("calculationAsOfDate".into(), json!("2026-12-10"));
    let mut c = b.categories.iter().find(|c| c.id == "food").unwrap().clone();
    c.target = target;
    c.extra.clear();
    if !goal.is_null() { c.extra.insert("goal".into(), goal); }
    if changes.as_array().is_some_and(|list| !list.is_empty()) { c.extra.insert(target_changes::KEY.into(), changes); }
    b.categories.retain(|x| x.id != "food");
    b.categories.push(c);
    b
}

fn food(b: &Budget) -> &Category { b.categories.iter().find(|c| c.id == "food").unwrap() }

/// What the edits leave, as the fixture has it: each change's month, amount and purchase, and the
/// changes ahead as they were made.
fn answer(saved: &Budget, edits: &[Edit]) -> Value {
    let (_, b) = steps(saved, edits, CURRENT).unwrap();
    let c = food(&b);
    let stored = c.extra.get(target_changes::KEY).and_then(Value::as_array).cloned().unwrap_or_default();
    let changes: Vec<Value> = stored.iter().map(|x| {
        let mut out = json!({"from": x["from"], "target": x["target"]});
        if let Some(p) = x.get("purchase") { out["purchase"] = p.clone(); }
        out
    }).collect();
    let entries: Vec<Value> = target_entries(c, Some(food(saved)), CURRENT).into_iter().filter(|e| !e.removed)
        .map(|e| json!({"from": e.from, "through": e.through, "froms": e.froms, "amount": e.amount})).collect();
    let mut out = json!({"changes": changes, "entries": entries});
    let snoozes = snoozed(c, Some(food(saved)), CURRENT).unwrap();
    if !snoozes.is_empty() { out["snoozes"] = json!(snoozes); }
    out
}

/// `shared/fixtures/plan-edits.json`: the desktop's planner (`plan/model.ts`) gives the same
/// answers (`desktop/src/plan/edits.test.ts`). `UPDATE_FIXTURES=1` writes this engine's.
#[test]
fn the_shared_cases_come_out_as_recorded() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/plan-edits.json");
    let mut fixture: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let write = std::env::var_os("UPDATE_FIXTURES").is_some();
    for case in fixture["cases"].as_array_mut().unwrap() {
        let edits: Vec<Edit> = serde_json::from_value(case["edits"].clone()).unwrap();
        let mut saved = budget(case["target"].as_i64().unwrap(), case["goal"].clone(), case["changes"].clone());
        if let Some(months) = case.get("snoozes") {
            saved.categories.iter_mut().find(|c| c.id == "food").unwrap().extra.insert(crate::snooze::KEY.into(), months.clone());
        }
        let got = answer(&saved, &edits);
        if write { case["result"] = got; } else { assert_eq!(got, case["result"], "{}", case["name"]); }
    }
    if write { std::fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&fixture).unwrap())).unwrap(); }
}

fn edit(v: Value) -> Edit { serde_json::from_value(v).unwrap() }

/// The steps that come back are the ones to save: applied to the saved budget they make the
/// budget the plan was read from, and nothing else changes.
#[test]
fn the_steps_make_the_budget_the_plan_shows() {
    let saved = budget(50_000, json!(null), json!([]));
    let edits = [edit(json!({"type": "target", "categoryId": "food", "from": "2027-02", "through": "2027-03", "amount": 60_000})),
        edit(json!({"type": "treatment", "categoryId": "food", "treatment": "setAside"}))];
    let read = edited(&saved, &edits, "2026-12-10", "2026-12", "2027-06", Spending::Targets).unwrap();
    let mut b = saved.clone();
    for step in &read.steps {
        assert_eq!(step["method"], "workflow");
        b = crate::workflows::apply(b, &step["params"]["action"]).unwrap();
    }
    let again = plan_with(&b, "2026-12-10", "2026-12", "2027-06", Spending::Targets).unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), serde_json::to_value(&read.plan).unwrap());
    let target = |m: &str| read.plan.months.iter().find(|x| x.month == m).unwrap().categories.iter().find(|r| r.id == "food").unwrap().month_target;
    assert_eq!([target("2027-01"), target("2027-02"), target("2027-03"), target("2027-04")], [50_000, 60_000, 60_000, 50_000]);
    assert_eq!(food(&b).extra["forecastTreatment"], "setAside");
}

/// A change not saved yet is pending, a saved one isn't, and one taken away says so.
#[test]
fn changes_ahead_say_which_are_not_saved_yet() {
    let saved = budget(50_000, json!(null), json!([{"from": "2027-03", "target": 55_000}, {"from": "2027-04", "target": 50_000}, {"from": "2027-08", "target": 70_000}]));
    let read = |edits: &[Edit]| edited(&saved, edits, "2026-12-10", "2026-12", "2027-12", Spending::Targets).unwrap().changes["food"].iter()
        .map(|e| (e.from.clone(), e.through.clone(), e.pending, e.removed, e.saved)).collect::<Vec<_>>();
    let march = |pending, removed| ("2027-03".to_owned(), Some("2027-03".to_owned()), pending, removed, true);
    let august = ("2027-08".to_owned(), None, false, false, true);
    assert_eq!(read(&[]), [march(false, false), august.clone()]);
    // Taking March away takes April's change back too.
    let remove = edit(json!({"type": "remove", "categoryId": "food", "from": "2027-04"}));
    assert_eq!(read(std::slice::from_ref(&remove)), [august.clone(), march(true, true)]);
    let june = edit(json!({"type": "raise", "categoryId": "food", "from": "2027-06", "through": "2027-06", "extra": 1_000}));
    assert_eq!(read(&[june]), [march(false, false), ("2027-06".into(), Some("2027-06".into()), true, false, false), august]);
}

#[test]
fn income_for_one_month_goes_back_the_month_after_and_comes_away_whole() {
    let mut b = budget(50_000, json!(null), json!([]));
    b.extra.insert("expectedIncome".into(), json!(300_000));
    let income = |b: &Budget, v: Value| steps(b, &[edit(v)], CURRENT).unwrap().1;
    let now = income(&b, json!({"type": "income", "month": "2026-12", "amount": 310_000}));
    assert_eq!(now.extra["expectedIncome"], 310_000);
    let march = income(&b, json!({"type": "income", "month": "2027-03", "amount": 0, "only": true}));
    assert_eq!(march.extra["expectedIncomeChanges"], json!([{"from": "2027-03", "amount": 0}, {"from": "2027-04", "amount": 300_000}]));
    let list = income_entries(&march);
    assert_eq!((list.len(), list[0].through.as_deref(), list[0].froms.len()), (1, Some("2027-03"), 2));
    let gone = income(&march, json!({"type": "income", "month": "2027-03", "amount": null}));
    assert!(!gone.extra.contains_key("expectedIncomeChanges"));
    // With no figure of its own, a change is one from its month on.
    b.extra.remove("expectedIncome");
    let first = income(&b, json!({"type": "income", "month": "2027-03", "amount": 100_000, "only": true}));
    assert_eq!(first.extra["expectedIncomeChanges"], json!([{"from": "2027-03", "amount": 100_000}, {"from": "2027-04", "amount": 0}]));
}

#[test]
fn an_edit_that_cannot_be_made_says_why() {
    let b = budget(50_000, json!(null), json!([]));
    let refused = |v: Value| steps(&b, &[edit(v)], CURRENT).unwrap_err();
    assert_eq!(refused(json!({"type": "target", "categoryId": "gone", "from": "2027-02", "amount": 1})), "Category not found.");
    assert_eq!(refused(json!({"type": "target", "categoryId": "food", "from": "2026-12", "amount": 1})), "A change can only start after this month.");
    assert_eq!(refused(json!({"type": "target", "categoryId": "food", "from": "2027-04", "through": "2027-02", "amount": 1})), "Choose a valid month.");
    assert!(serde_json::from_value::<Edit>(json!({"type": "target", "categoryId": "food", "from": "2027-04", "amount": 1, "until": "2027-05"})).is_err());
}
