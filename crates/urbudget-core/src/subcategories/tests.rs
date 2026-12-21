//! Subcategories (Request 35) against the shared fixture and the acceptance checks of plan 11.1.
use super::*;
use crate::commands::{self, Step};
use crate::domain::{validate, CategorySummary, Summary};
use crate::store::Store;
use crate::{engine, fresh_start, ledger, reports, schedules, workflows};
use serde_json::json;
use std::collections::BTreeMap;

const FIXTURE: &str = include_str!("../../../../shared/fixtures/subcategories.json");
const EXPECTED: &str = include_str!("../../../../shared/fixtures/subcategories-expected.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}
fn expected() -> Value {
    serde_json::from_str(EXPECTED).unwrap()
}
fn base() -> Budget {
    let b: Budget = serde_json::from_value(fixture()["budget"].clone()).unwrap();
    validate(&b).unwrap();
    b
}
fn case(name: &str) -> Budget {
    let mut b = base();
    b.transactions = serde_json::from_value(fixture()["cases"][name]["transactions"].clone()).unwrap();
    validate(&b).unwrap();
    b
}
fn lines_budget() -> Budget {
    let b: Budget = serde_json::from_value(fixture()["lines"]["budget"].clone()).unwrap();
    validate(&b).expect("stale, orphaned and duplicate data still loads");
    b
}
fn summary(b: &Budget, month: &str) -> Summary {
    engine::calculate_at(b, month, month).unwrap()
}
fn row<'a>(s: &'a Summary, id: &str) -> &'a CategorySummary {
    s.categories.iter().find(|c| c.id == id).unwrap()
}
fn report(b: &Budget) -> Value {
    let filter = reports::Filter { from: "2026-10".into(), to: "2026-11".into(), account_ids: vec![], category_ids: vec![] };
    serde_json::to_value(reports::calculate(b, &filter).unwrap()).unwrap()
}
fn act(b: Budget, action: Value) -> Result<Budget, String> {
    workflows::apply(b, &action)
}
fn save(b: Budget, t: Value) -> Result<Budget, String> {
    commands::apply(b, "saveTransaction", &json!({"transaction": t})).map(|o| o.budget)
}
fn step(v: Value) -> Step {
    serde_json::from_value(v).unwrap()
}
fn tx<'a>(b: &'a Budget, id: &str) -> &'a Transaction {
    b.transactions.iter().find(|t| t.id == id).unwrap()
}
fn tx_json(b: &Budget, id: &str) -> Value {
    serde_json::to_value(tx(b, id)).unwrap()
}
fn line(category: &str, child: Option<&str>, amount: i64) -> Value {
    let mut s = json!({"categoryId": category, "amount": amount});
    if let Some(child) = child {
        s[REFERENCE] = json!(child);
    }
    s
}
fn entry(id: &str, account: &str, splits: Vec<Value>) -> Value {
    let amount: i64 = splits.iter().map(|s| s["amount"].as_i64().unwrap()).sum();
    json!({"id": id, "date": "2026-10-20", "accountId": account, "payee": "Shop", "memo": "", "amount": amount,
        "status": "uncleared", "splits": splits, "transferAccountId": null, "transferStatus": null})
}
/// The budget with no definitions and no choices anywhere: what an older app keeps.
fn strip(mut b: Budget) -> Budget {
    b.extra.remove(KEY);
    for t in &mut b.transactions {
        for s in &mut t.splits {
            s.extra.remove(REFERENCE);
        }
    }
    for key in ["payees", "payeeRules"] {
        for r in b.extra.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
            r.as_object_mut().unwrap().remove(REFERENCE);
        }
    }
    for s in b.extra.get_mut("schedules").and_then(Value::as_array_mut).into_iter().flatten() {
        for split in s["transaction"]["splits"].as_array_mut().into_iter().flatten() {
            split.as_object_mut().unwrap().remove(REFERENCE);
        }
    }
    b
}
/// Spending under `category` in `month` by child, and `plain` for the parent's own.
fn spending(b: &Budget, month: &str, category: &str) -> BTreeMap<String, i64> {
    let index = Index::new(b);
    let lines = Lines::new(b);
    let mut out = BTreeMap::new();
    for t in b.transactions.iter().filter(|t| t.date.starts_with(month)) {
        for s in t.splits.iter().filter(|s| s.category_id.as_deref() == Some(category)) {
            let key = index.line_child(&lines, t, s).map_or("plain".to_owned(), |d| d.id.clone());
            *out.entry(key).or_default() -= s.amount;
        }
    }
    out
}
fn spending_json(b: &Budget, category: &str) -> Value {
    json!(spending(b, "2026-10", category).into_iter().filter(|(_, n)| *n != 0).collect::<BTreeMap<_, _>>())
}
fn store_with(b: &Budget) -> (tempfile::TempDir, Store, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let token = store.load().unwrap().token;
    store.save(b, &token).unwrap();
    let token = store.load().unwrap().token;
    (dir, store, token)
}

#[test]
fn names_compare_as_the_shared_examples_say_on_every_client() {
    let names = fixture()["names"].as_array().unwrap().clone();
    let keys = expected()["nameKeys"].as_array().unwrap().clone();
    assert_eq!(names.len(), keys.len());
    for (name, key) in names.iter().zip(&keys) {
        assert_eq!(name_key(name.as_str().unwrap()), key.as_str().unwrap(), "{name:?}");
    }
}

#[test]
fn stored_choices_read_as_the_shared_fixture_expects() {
    let b = lines_budget();
    let index = Index::new(&b);
    let lines = Lines::new(&b);
    let expected = expected();
    let parent_name = |id: &str| b.categories.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap();
    for want in expected["lines"]["resolutions"].as_array().unwrap() {
        let t = tx(&b, want["transaction"].as_str().unwrap());
        let s = &t.splits[want["line"].as_u64().unwrap() as usize];
        assert_eq!(lines.eligible(t, s), want["eligible"] == true, "{want}");
        let got = match index.line(&lines, t, s) {
            Resolution::Plain => json!({"resolution": "plain"}),
            Resolution::Valid(d) => json!({"resolution": "valid", "subcategoryId": d.id, "archived": d.archived,
                "path": [parent_name(&d.category_id), d.name]}),
            Resolution::Unavailable(why) => json!({"resolution": "unavailable", "reason": match why {
                Unavailable::Unknown => "unknown", Unavailable::Ambiguous => "ambiguous",
                Unavailable::OtherParent => "otherParent", Unavailable::Ineligible => "ineligible",
            }}),
        };
        let mut want = want.clone();
        for key in ["transaction", "line", "eligible"] {
            want.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(got, want);
    }
    for want in expected["lines"]["categories"].as_array().unwrap() {
        let category = want["categoryId"].as_str().unwrap();
        assert_eq!(lines.ordinary(category), want["canHaveChildren"] == true, "{category}");
        // Ambiguous IDs can't be picked, so they aren't offered.
        let children: Vec<Value> = index.children(category).filter(|d| index.get(&d.id).is_some())
            .map(|d| json!({"id": d.id, "name": d.name, "archived": d.archived, "ordinal": index.ordinal(d),
                "path": [parent_name(category), d.name]}))
            .collect();
        assert_eq!(json!(children), want["children"], "{category}");
    }
    for want in expected["lines"]["defaults"].as_array().unwrap() {
        let list = b.extra[want["list"].as_str().unwrap()].as_array().unwrap();
        let record = list.iter().find(|r| r["id"] == want["id"]).unwrap();
        match index.default(&lines, record) {
            Resolution::Valid(d) => assert_eq!((json!("valid"), json!(d.id)), (want["resolution"].clone(), want["subcategoryId"].clone())),
            Resolution::Unavailable(Unavailable::OtherParent) => assert_eq!(want["reason"], "otherParent"),
            other => panic!("{other:?} for {want}"),
        }
    }
    // Reading kept every unknown field and changed nothing.
    assert_eq!(index.get("sc-coffee").unwrap().extra["futureDefinitionField"], json!({"keep": true}));
    assert_eq!(serde_json::to_value(&b).unwrap()["subcategories"], fixture()["lines"]["budget"]["subcategories"]);
    assert_eq!(index.named("dining", " SNACKS").map(|d| d.id.as_str()), Some("sc-snacks-a"));
}

#[test]
fn structure_is_checked_on_load_and_referential_validity_is_not() {
    lines_budget();
    let broken: [(&str, Value); 7] = [
        ("list", json!({"not": "a list"})),
        ("entry", json!([{"id": "sc-x", "categoryId": "food"}])),
        ("archived", json!([{"id": "sc-x", "categoryId": "food", "name": "X", "archived": "yes"}])),
        ("long id", json!([{"id": format!("sc-{}", "x".repeat(98)), "categoryId": "food", "name": "X"}])),
        ("blank name", json!([{"id": "sc-x", "categoryId": "food", "name": "  "}])),
        ("payee", json!([])),
        ("template", json!([])),
    ];
    for (what, list) in broken {
        let mut b = base();
        b.extra.insert(KEY.into(), list);
        match what {
            "payee" => { b.extra.insert("payees".into(), json!([{"id": "p", "name": "P", "categoryId": "food", "subcategoryId": 5}])); }
            "template" => { b.extra.insert("schedules".into(), json!([{"id": "s", "nextDate": "2026-10-20", "anchorDate": "2026-10-20", "frequency": "monthly",
                "transaction": entry("t", "cash", vec![json!({"categoryId": "food", "amount": -100, "subcategoryId": {"id": "sc-x"}})])}])); }
            _ => {}
        }
        assert_eq!(validate(&b), Err(t!("Invalid subcategory data.")), "{what}");
    }
    let mut b = case("A2");
    b.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!(7));
    assert!(validate(&b).is_err());
    b.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!(null));
    validate(&b).unwrap();
    let mut b = base();
    b.extra.insert(KEY.into(), json!((0..5001).map(|n| json!({"id": format!("sc-{n}"), "categoryId": "food", "name": format!("N{n}")})).collect::<Vec<_>>()));
    assert_eq!(validate(&b), Err(t!("A budget can have up to 5,000 subcategories.")));
}

#[test]
fn a1_a_legacy_budget_loads_saves_and_calculates_as_before() {
    let legacy = strip(case("A4"));
    assert!(!legacy.extra.contains_key(KEY));
    // Loading and checking produce no patch.
    let mut settled = legacy.clone();
    settle(&Before::capture(&legacy, &Touched::all()), &mut settled, &Touched::all()).unwrap();
    assert!(Patch::diff(&legacy, &settled).is_empty());
    check_patch(&legacy, &legacy, &Patch::diff(&legacy, &legacy), Mode::Check).unwrap();
    let (_dir, mut store, token) = store_with(&legacy);
    assert_eq!(store.load().unwrap().budget, legacy);
    assert!(!store.has_unsaved_draft());
    // Ordinary edits work as they did and leave no subcategory fields behind.
    let edited = act(legacy.clone(), json!({"type": "bulk", "ids": ["a4-cash"], "operation": "category", "value": "dining"})).unwrap();
    assert_eq!(Patch::diff(&legacy, &edited).transactions.unwrap().upsert.len(), 1);
    assert!(!serde_json::to_string(&edited).unwrap().contains(REFERENCE));
    let (edit, _) = store.edit_steps(&token, vec![step(json!({"method": "workflow", "params": {"action":
        {"type": "bulk", "ids": ["a4-cash"], "operation": "memo", "value": "Kept"}}}))], "2026-10", Some("2026-10")).unwrap();
    assert!(edit.patch.extras.is_none());
    // The same figures as the labeled budget: detail never moves money.
    assert_eq!(serde_json::to_value(summary(&legacy, "2026-10")).unwrap(), serde_json::to_value(summary(&case("A4"), "2026-10")).unwrap());
    assert_eq!(report(&legacy), report(&case("A4")));
}

#[test]
fn a2_a3_a4_match_the_hand_computed_figures() {
    let expected = expected();
    for name in ["A2", "A3", "A3cash", "A4"] {
        let want = &expected["cases"][name];
        let b = case(name);
        let s = summary(&b, "2026-10");
        let food = row(&s, "food");
        assert_eq!(json!({"activity": food.activity, "available": food.available, "creditOverspending": food.credit_overspending,
            "indicator": food.available_indicator}), want["food"], "{name}");
        assert_eq!(row(&s, "card-payment").available, want["cardPayment"]["available"].as_i64().unwrap(), "{name}");
        assert_eq!(s.ready_to_assign, want["readyToAssign"].as_i64().unwrap(), "{name}");
        if let Some(next) = want.get("nextMonthReadyToAssign") {
            assert_eq!(summary(&b, "2026-11").ready_to_assign, next.as_i64().unwrap(), "{name}");
        }
        assert_eq!(spending_json(&b, "food"), want["spending"], "{name}");
        // No child has figures of its own: the summary has only categories.
        assert!(s.categories.iter().all(|c| !c.id.starts_with(ID_PREFIX)));
    }
    let a4 = case("A4");
    let want = &expected["cases"]["A4"];
    let index = Index::new(&a4);
    let lines = Lines::new(&a4);
    assert_eq!(a4.transactions.len() as u64, want["transactions"].as_u64().unwrap());
    let contributing: Vec<_> = a4.transactions.iter().flat_map(|t| t.splits.iter().map(move |s| (t, s)))
        .filter(|(_, s)| s.category_id.as_deref() == Some("food")).collect();
    assert_eq!(contributing.len() as u64, want["lines"].as_u64().unwrap());
    for (account, total) in want["byAccount"].as_object().unwrap() {
        let sum: i64 = contributing.iter().filter(|(t, _)| &t.account_id == account).map(|(_, s)| -s.amount).sum();
        assert_eq!(sum, total.as_i64().unwrap(), "{account}");
    }
    for case in want["selectors"].as_array().unwrap() {
        let selector: Selector = serde_json::from_value(case["selector"].clone()).unwrap();
        let picked: Vec<(String, i64)> = a4.transactions.iter()
            .flat_map(|t| t.splits.iter().enumerate().map(move |(i, s)| (t, i, s)))
            .filter(|(t, _, s)| selector.matches(&index, &lines, t, s))
            .map(|(t, i, s)| (format!("{}:{i}", t.id), -s.amount)).collect();
        assert_eq!(json!(picked.iter().map(|(id, _)| id).collect::<Vec<_>>()), case["lines"], "{selector:?}");
        assert_eq!(picked.iter().map(|(_, n)| n).sum::<i64>(), case["spending"].as_i64().unwrap(), "{selector:?}");
        assert_eq!(serde_json::to_value(&selector).unwrap()["categoryId"], "food");
    }
    // Only the child changes: every figure stays.
    let a2 = case("A2");
    let changed = act(a2.clone(), json!({"type": "bulk", "ids": ["a2-coffee"], "operation": "category", "value": "food", "subcategoryId": "sc-groceries"})).unwrap();
    assert_eq!(child_of(&changed.transactions[0].splits[0]), Some("sc-groceries"));
    for month in ["2026-10", "2026-11"] {
        assert_eq!(serde_json::to_value(summary(&changed, month)).unwrap(), serde_json::to_value(summary(&a2, month)).unwrap());
    }
    assert_eq!(report(&changed), report(&a2));
}

#[test]
fn definitions_and_child_metadata_never_change_any_figure() {
    let mut budgets: Vec<Budget> = ["A2", "A3", "A3cash", "A4"].into_iter().map(case).collect();
    budgets.push(lines_budget());
    for b in budgets {
        let plain = strip(b.clone());
        for month in ["2026-10", "2026-11"] {
            assert_eq!(serde_json::to_value(summary(&b, month)).unwrap(), serde_json::to_value(summary(&plain, month)).unwrap(), "{}", b.name);
        }
        assert_eq!(report(&b), report(&plain), "{}", b.name);
        let all = reports::Filter { from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![], category_ids: vec!["food".into()] };
        // Detail rows name the line's child (`subcategoryId`, brief 08); every figure stays.
        let figures = |budget: &Budget| {
            let mut rows = serde_json::to_value(reports::details(budget, &all, "category", "food").unwrap()).unwrap();
            for row in rows.as_array_mut().into_iter().flatten() {
                row.as_object_mut().map(|r| r.remove("subcategoryId"));
            }
            rows
        };
        assert_eq!(figures(&b), figures(&plain), "{}", b.name);
    }
}

#[test]
fn a8_rename_archive_and_restore_a_child_used_by_a_schedule_then_post_it() {
    let mut b = case("A2");
    b.extra.insert("schedules".into(), json!([{"id": "coffee", "nextDate": "2026-10-20", "anchorDate": "2026-10-20", "frequency": "monthly", "paused": false,
        "transaction": entry("template-coffee", "card", vec![line("food", Some("sc-coffee"), -500)])}]));
    validate(&b).unwrap();
    let b = act(b, json!({"type": "renameSubcategory", "id": "sc-coffee", "name": "Coffee & Tea"})).unwrap();
    let archived = act(b, json!({"type": "setSubcategoryArchived", "id": "sc-coffee", "archived": true})).unwrap();
    assert_eq!(Index::new(&archived).get("sc-coffee").map(|d| (d.name.as_str(), d.archived)), Some(("Coffee & Tea", true)));
    // Through the phone's edit path: the occurrence carries the archived choice, once.
    let (_dir, mut store, token) = store_with(&archived);
    let (edit, _) = store.edit_steps(&token, vec![step(json!({"method": "applySchedules", "params": {"through": "2026-10-20"}}))], "2026-10", Some("2026-10")).unwrap();
    let posted = store.load().unwrap().budget;
    let occurrences: Vec<_> = posted.transactions.iter().filter(|t| t.id.starts_with("scheduled:")).collect();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(child_of(&occurrences[0].splits[0]), Some("sc-coffee"));
    assert_eq!(edit.patch.transactions.unwrap().upsert.len(), 1);
    // A new entry can't pick it, on any path.
    let new = entry("new-coffee", "cash", vec![line("food", Some("sc-coffee"), -300)]);
    assert_eq!(save(posted.clone(), new.clone()).unwrap_err(), t!("This subcategory is archived. Restore it or choose another."));
    let mut whole = posted.clone();
    whole.transactions.push(serde_json::from_value(new.clone()).unwrap());
    assert!(store.edit_whole(&store.status().unwrap().token, whole).is_err());
    assert!(act(posted.clone(), json!({"type": "bulk", "ids": ["a2-coffee"], "operation": "category", "value": "food", "subcategoryId": "sc-old"})).is_err());
    // Restored: still one definition with the same ID, and new entries may pick it.
    let restored = act(posted, json!({"type": "setSubcategoryArchived", "id": "sc-coffee", "archived": false})).unwrap();
    assert_eq!(definitions(&restored).iter().filter(|d| d.id == "sc-coffee").count(), 1);
    assert_eq!(definitions(&restored).len(), 4);
    assert!(!restored.extra[KEY][1].as_object().unwrap().contains_key("archived"));
    let saved = save(restored, new).unwrap();
    // Past, posted, new and scheduled lines all name the same ID.
    let index = Index::new(&saved);
    let lines = Lines::new(&saved);
    for t in &saved.transactions {
        assert_eq!(index.line_child(&lines, t, &t.splits[0]).map(|d| d.id.as_str()), Some("sc-coffee"), "{}", t.id);
    }
    assert_eq!(saved.extra["schedules"][0]["transaction"]["splits"][0][REFERENCE], "sc-coffee");
    // Through the desktop's posting (`run_schedules`, a draft commit) the archived choice recurs too.
    let (_dir, mut store, token) = store_with(&archived);
    let posted = store.run_schedules(&token, "2026-10-20").unwrap().budget;
    let occurrences: Vec<_> = posted.transactions.iter().filter(|t| t.id.starts_with("scheduled:")).collect();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(child_of(&occurrences[0].splits[0]), Some("sc-coffee"));
}

#[test]
fn a26_status_taps_keep_the_fast_path_and_a_stale_choice_never_rides_a_new_category() {
    let b = case("A2");
    let (_dir, mut store, token) = store_with(&b);
    let status = step(json!({"method": "workflow", "params": {"action": {"type": "bulk", "ids": ["a2-coffee"], "operation": "status", "value": "uncleared", "accountId": "all"}}}));
    assert!(store.status_change(&token, std::slice::from_ref(&status), "2026-10", Some("2026-10")).unwrap().is_some(),
        "a labeled line still takes the status-only path");
    // A category or child change can't.
    let mut moved = tx_json(&b, "a2-coffee");
    moved["splits"][0]["categoryId"] = json!("dining");
    for other in [
        json!({"method": "workflow", "params": {"action": {"type": "bulk", "ids": ["a2-coffee"], "operation": "category", "value": "dining"}}}),
        json!({"method": "workflow", "params": {"action": {"type": "bulk", "ids": ["a2-coffee"], "operation": "category", "value": "food", "subcategoryId": "sc-groceries"}}}),
        json!({"method": "saveTransaction", "params": {"transaction": moved}}),
    ] {
        assert!(store.status_change(&token, &[step(other)], "2026-10", Some("2026-10")).unwrap().is_none());
    }
    let (edit, _) = store.edit_steps(&token, vec![status], "2026-10", Some("2026-10")).unwrap();
    let rows = edit.patch.transactions.unwrap().upsert;
    assert_eq!(rows.len(), 1);
    assert_eq!(child_of(&rows[0].splits[0]), Some("sc-coffee"));
    // An editor that kept the old child while the category changed saves the category alone.
    let token = edit.status.token;
    let (edit, _) = store.edit_steps(&token, vec![step(json!({"method": "saveTransaction", "params": {"transaction": moved}}))], "2026-10", Some("2026-10")).unwrap();
    let row = &edit.patch.transactions.unwrap().upsert[0];
    assert_eq!((row.splits[0].category_id.as_deref(), child_of(&row.splits[0])), (Some("dining"), None));
    assert_eq!(store.load().unwrap().budget.transactions[0].splits[0].extra.get(REFERENCE), None);
    // A whole budget saved as sent (an older phone screen) keeps a carried child as stale data...
    let mut whole = case("A2");
    whole.transactions[0].splits[0].category_id = Some("dining".into());
    let (_dir, mut store, token) = store_with(&case("A2"));
    store.edit_whole(&token, whole).unwrap();
    assert_eq!(child_of(&store.load().unwrap().budget.transactions[0].splits[0]), Some("sc-coffee"));
    // ...but never takes a new pair that doesn't hold.
    let mut crossed = store.load().unwrap();
    crossed.budget.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!("sc-groceries"));
    assert_eq!(store.edit_whole(&crossed.token, crossed.budget).unwrap_err(), t!("This subcategory isn't available here. Choose another or clear it."));
}

#[test]
fn a36_ids_are_allocated_checked_and_retried_without_duplicates() {
    let create = |b: Budget, id: &str, category: &str, name: &str| act(b, json!({"type": "createSubcategory", "id": id, "categoryId": category, "name": name}));
    let invalid = t!("Invalid or duplicate subcategory ID.");
    let longest = format!("sc-{}", "x".repeat(97));
    for id in ["sc-", "__rta", "rta", "tea", "food", "dining", "sc-coffee", "sc-old", &format!("{longest}y")] {
        assert_eq!(create(base(), id, "food", "Tea").unwrap_err(), invalid, "{id}");
    }
    let created = create(base(), &longest, "food", "Tea").unwrap();
    assert_eq!(definitions(&created).last().unwrap().id.len(), MAX_ID_BYTES);
    let created = create(base(), "sc-tea", "food", "  Tea   time ").unwrap();
    assert_eq!(created.extra[KEY][4], json!({"id": "sc-tea", "categoryId": "food", "name": "Tea   time"}));
    // A retry of the same create changes nothing; another payload under the ID is refused.
    let retried = create(created.clone(), "sc-tea", "food", "Tea   time").unwrap();
    assert_eq!(retried, created);
    assert_eq!(create(created.clone(), "sc-tea", "food", "Herbal").unwrap_err(), invalid);
    assert_eq!(create(created.clone(), "sc-tea", "dining", "Tea   time").unwrap_err(), invalid);
    // A new category can't take a definition's ID, whichever way it arrives.
    let mut category = serde_json::to_value(&created.categories[0]).unwrap();
    category["id"] = json!("sc-tea");
    let patch: Patch = serde_json::from_value(json!({"categories": {"upsert": [category], "delete": []}})).unwrap();
    let refused = t!("Category data is invalid or duplicated.");
    assert_eq!(commands::apply(created.clone(), "applyPatch", &json!({"patch": patch})).map(|o| o.budget).unwrap_err(), refused);
    assert_eq!(commands::apply_steps(created.clone(), vec![Step::Patch { patch: patch.clone() }]).unwrap_err(), refused);
    let (_dir, mut store, token) = store_with(&created);
    let mut draft = created.clone();
    patch.clone().apply(&mut draft);
    store.replace_draft(draft).unwrap();
    assert_eq!(store.commit(&token).unwrap_err(), refused);
    // A definition can't take a category's ID either, even through a raw patch.
    let mut list = created.extra[KEY].clone();
    list.as_array_mut().unwrap().push(json!({"id": "dining", "categoryId": "food", "name": "Clash"}));
    let clash: Patch = serde_json::from_value(json!({"extras": {"set": {"subcategories": list}, "delete": []}})).unwrap();
    assert_eq!(commands::apply_steps(created.clone(), vec![Step::Patch { patch: clash }]).unwrap_err(), invalid);
    // Older readable IDs (no prefix) stay as they are and keep resolving through other writes.
    let mut older = case("A2");
    older.extra[KEY].as_array_mut().unwrap().push(json!({"id": "legacy groceries", "categoryId": "food", "name": "Legacy"}));
    older.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!("legacy groceries"));
    let older = create(older, "sc-new", "food", "New").unwrap();
    let older = act(older, json!({"type": "renameSubcategory", "id": "legacy groceries", "name": "Legacy shop"})).unwrap();
    let index = Index::new(&older);
    assert_eq!(index.line_child(&Lines::new(&older), &older.transactions[0], &older.transactions[0].splits[0]).map(|d| d.name.as_str()), Some("Legacy shop"));
}

#[test]
fn definition_writes_keep_names_parents_and_history() {
    let create = |b: Budget, id: &str, category: &str, name: &str| act(b, json!({"type": "createSubcategory", "id": id, "categoryId": category, "name": name}));
    // Parents: ordinary spending categories only.
    let mut b = base();
    b.categories.push(serde_json::from_value(json!({"id": "imported", "name": "Uncategorized", "group": "Imported", "target": 0})).unwrap());
    let parent = t!("Choose an ordinary spending category for this subcategory.");
    for category in ["card-payment", "imported", "missing", "__rta"] {
        assert_eq!(create(b.clone(), "sc-x", category, "X").unwrap_err(), parent, "{category}");
    }
    // Names: trimmed, 1–200 bytes, unique within the parent, archived ones included.
    let name = t!("Enter a subcategory name (up to 200 characters).");
    assert_eq!(create(base(), "sc-x", "food", " \t ").unwrap_err(), name);
    assert_eq!(create(base(), "sc-x", "food", &"é".repeat(101)).unwrap_err(), name);
    create(base(), "sc-x", "food", &"x".repeat(200)).unwrap();
    assert_eq!(create(base(), "sc-x", "food", " COFFEE ").unwrap_err(), t!("This category already has a subcategory named {name}.", name = "COFFEE"));
    assert_eq!(create(base(), "sc-x", "food", "old  label").unwrap_err(),
        t!("An archived subcategory named {name} is already in this category. Restore it instead.", name = "old  label"));
    let both = create(base(), "sc-dining-coffee", "dining", "Coffee").unwrap();
    assert_eq!(act(both.clone(), json!({"type": "renameSubcategory", "id": "sc-groceries", "name": "coffee"})).unwrap_err(),
        t!("This category already has a subcategory named {name}.", name = "coffee"));
    let renamed = act(both, json!({"type": "renameSubcategory", "id": "sc-coffee", "name": "COFFEE"})).unwrap();
    assert_eq!(Index::new(&renamed).get("sc-coffee").unwrap().name, "COFFEE");
    assert_eq!(act(base(), json!({"type": "renameSubcategory", "id": "sc-missing", "name": "X"})).unwrap_err(), t!("Subcategory not found."));
    // At most 5,000.
    let mut full = base();
    full.extra.insert(KEY.into(), json!((0..5000).map(|n| json!({"id": format!("sc-{n}"), "categoryId": "food", "name": format!("N{n}")})).collect::<Vec<_>>()));
    assert_eq!(create(full, "sc-x", "food", "X").unwrap_err(), t!("A budget can have up to 5,000 subcategories."));
    // Archive and restore are idempotent and change no line.
    let a2 = case("A2");
    let archived = act(a2.clone(), json!({"type": "setSubcategoryArchived", "id": "sc-coffee", "archived": true})).unwrap();
    assert_eq!(act(archived.clone(), json!({"type": "setSubcategoryArchived", "id": "sc-coffee", "archived": true})).unwrap(), archived);
    assert_eq!(archived.transactions, a2.transactions);
    // A raw write can't move a child to another parent, or delete one in use; an unused one may
    // go (the undo of a create).
    let with_list = |b: &Budget, f: &dyn Fn(&mut Vec<Value>)| {
        let mut list = b.extra[KEY].as_array().unwrap().clone();
        f(&mut list);
        Step::Patch { patch: serde_json::from_value(json!({"extras": {"set": {"subcategories": list}, "delete": []}})).unwrap() }
    };
    assert_eq!(commands::apply_steps(a2.clone(), vec![with_list(&a2, &|l| l[1]["categoryId"] = json!("dining"))]).unwrap_err(),
        t!("A subcategory stays in the category it was created in."));
    assert_eq!(commands::apply_steps(a2.clone(), vec![with_list(&a2, &|l| { l.remove(1); })]).unwrap_err(),
        t!("A subcategory in use can't be deleted. Archive it instead."));
    let unused = commands::apply_steps(a2.clone(), vec![with_list(&a2, &|l| { l.remove(3); })]).unwrap();
    assert_eq!(definitions(&unused).len(), 3);
    // Renaming, moving and hiding the parent keep its children.
    let moved = act(a2.clone(), json!({"type": "organizeCategory", "id": "food", "group": "Weekly"})).unwrap();
    let moved = act(moved, json!({"type": "renameGroup", "from": "Weekly", "to": "Groceries & more"})).unwrap();
    let mut patch = Patch::default();
    let mut food = moved.categories[0].clone();
    food.name = "Food".into();
    food.extra.insert("hidden".into(), json!(true));
    patch.categories = Some(serde_json::from_value(json!({"upsert": [food], "delete": []})).unwrap());
    let kept = commands::apply_steps(moved, vec![Step::Patch { patch }]).unwrap();
    assert_eq!(definitions(&kept), definitions(&a2));
    assert_eq!(Index::new(&kept).line_child(&Lines::new(&kept), &kept.transactions[0], &kept.transactions[0].splits[0]).map(|d| d.id.as_str()), Some("sc-coffee"));
}

#[test]
fn crossed_and_ineligible_new_pairs_are_refused_everywhere() {
    let unavailable = t!("This subcategory isn't available here. Choose another or clear it.");
    let ineligible = t!("Only spending from a budget account can have a subcategory.");
    let b = case("A2");
    // A child of another category, on a new entry, an edit, a bulk change, a default or a template.
    assert_eq!(save(b.clone(), entry("n", "cash", vec![line("dining", Some("sc-coffee"), -100)])).unwrap_err(), unavailable);
    assert_eq!(save(b.clone(), entry("n", "cash", vec![line("food", Some("sc-unknown"), -100)])).unwrap_err(), unavailable);
    let mut edited = tx_json(&b, "a2-coffee");
    edited["splits"][0][REFERENCE] = json!("sc-lunch");
    assert_eq!(save(b.clone(), edited).unwrap_err(), unavailable);
    assert_eq!(act(b.clone(), json!({"type": "bulk", "ids": ["a2-coffee"], "operation": "category", "value": "dining", "subcategoryId": "sc-coffee"})).unwrap_err(), unavailable);
    assert_eq!(act(b.clone(), json!({"type": "bulk", "ids": ["a2-coffee"], "operation": "category", "value": "__rta", "subcategoryId": "sc-coffee"})).unwrap_err(), unavailable);
    let payee: Patch = serde_json::from_value(json!({"extras": {"set": {"payees": [{"id": "p", "name": "Cafe", "categoryId": "dining", "subcategoryId": "sc-coffee"}]}, "delete": []}})).unwrap();
    assert_eq!(commands::apply_steps(b.clone(), vec![Step::Patch { patch: payee }]).unwrap_err(), unavailable);
    let template: Patch = serde_json::from_value(json!({"extras": {"set": {"schedules": [{"id": "s", "nextDate": "2026-10-25", "anchorDate": "2026-10-25", "frequency": "monthly",
        "transaction": entry("t", "cash", vec![line("dining", Some("sc-coffee"), -100)])}]}, "delete": []}})).unwrap();
    assert_eq!(commands::apply_steps(b.clone(), vec![Step::Patch { patch: template }]).unwrap_err(), unavailable);
    // A line that can't carry detail: a payment, a tracking-only entry.
    let mut b = b;
    b.accounts.push(serde_json::from_value(json!({"id": "loan", "name": "Loan", "kind": "tracking", "openingBalance": 0, "archived": false})).unwrap());
    let mut same_side = entry("pay", "cash", vec![line("food", Some("sc-coffee"), -100)]);
    same_side["transferAccountId"] = json!("card");
    same_side["transferStatus"] = json!("uncleared");
    assert_eq!(save(b.clone(), same_side).unwrap_err(), ineligible);
    assert_eq!(save(b.clone(), entry("t", "loan", vec![line("food", Some("sc-coffee"), -100)])).unwrap_err(), ineligible);
    let mut boundary = entry("lent", "cash", vec![line("food", Some("sc-coffee"), -100)]);
    boundary["transferAccountId"] = json!("loan");
    boundary["transferStatus"] = json!("uncleared");
    save(b.clone(), boundary).expect("a transfer out of the budget counts on its budget side");
    // Nothing changed on a refused write: the budget was taken by value and the error returned.
    validate(&b).unwrap();
}

#[test]
fn bulk_category_sets_the_pair_counts_real_changes_and_refuses_before_writing() {
    let mut b = case("A4");
    b.transactions.push(serde_json::from_value(entry("plain-2", "cash", vec![line("food", None, -200)])).unwrap());
    let ids = |list: &[&'static str]| list.iter().copied().collect::<HashSet<&str>>();
    let action = |child: Value| { let mut a = json!({"value": "food"}); if !child.is_null() { a[REFERENCE] = child; } a };
    // Parent only: detail cleared; the line already plain isn't counted.
    let mut cleared = b.clone();
    assert_eq!(workflows::bulk_category(&mut cleared, &ids(&["a4-refund", "a4-cash"]), &action(Value::Null)).unwrap(), 1);
    assert_eq!(child_of(&tx(&cleared, "a4-refund").splits[0]), None);
    assert_eq!(Patch::diff(&b, &cleared).transactions.unwrap().upsert.len(), 1);
    // A child: set where it differs.
    let mut set = b.clone();
    assert_eq!(workflows::bulk_category(&mut set, &ids(&["a4-refund", "a4-cash", "plain-2"]), &action(json!("sc-groceries"))).unwrap(), 2);
    assert!(["a4-refund", "a4-cash", "plain-2"].iter().all(|id| child_of(&tx(&set, id).splits[0]) == Some("sc-groceries")));
    // Explicit null is a clear, like no field.
    let mut nulled = set.clone();
    workflows::bulk_category(&mut nulled, &ids(&["a4-cash"]), &json!({"value": "food", "subcategoryId": null})).unwrap();
    assert_eq!(child_of(&tx(&nulled, "a4-cash").splits[0]), None);
    // A split or a transfer in the selection refuses the whole of it, before any change.
    let mut refused = b.clone();
    assert!(workflows::bulk_category(&mut refused, &ids(&["a4-cash", "a4-receipt"]), &action(json!("sc-coffee"))).is_err());
    assert_eq!(refused, b);
    assert!(act(b.clone(), json!({"type": "bulk", "ids": ["a4-cash", "a4-receipt"], "operation": "category", "value": "food"})).is_err());
    // An archived child can't be picked, unless every line already has it.
    assert!(workflows::bulk_category(&mut b.clone(), &ids(&["a4-cash"]), &action(json!("sc-old"))).is_err());
    assert_eq!(Choice::read(&json!({"subcategoryId": 3}), REFERENCE), Err(t!("Invalid subcategory data.")));
    assert_eq!(Choice::read(&json!({}), REFERENCE).unwrap().apply(Some("sc-a")), Some("sc-a".into()));
    assert_eq!(Choice::read(&json!({"subcategoryId": null}), REFERENCE).unwrap().apply(Some("sc-a")), None);
}

#[test]
fn duplicates_drop_inactive_children_and_never_copy_line_identity() {
    let mut b = case("A4");
    b.transactions[0].splits[0].extra.insert("id".into(), json!("provider-line"));
    b.transactions[0].splits[0].extra.insert("bankImportIds".into(), json!(["bank:1"]));
    b.transactions[0].splits[0].extra.insert(crate::split_identity::LEG.into(), json!("lg-1"));
    b.transactions[0].splits[1].extra.insert(REFERENCE.into(), json!("sc-old"));
    b.transactions[2].splits[0].extra.insert(crate::reimburse::LINK.into(), json!("a4-receipt"));
    b.transactions[2].splits[0].extra.insert(crate::reimburse::NEW_DEPOSIT.into(), json!(true));
    let mut stale = b.clone();
    stale.transactions[1].splits[0].extra.insert(REFERENCE.into(), json!("sc-lunch"));
    let copied = act(stale, json!({"type": "bulk", "ids": ["a4-receipt", "a4-cash", "a4-refund"], "operation": "duplicate"})).unwrap();
    let copies: Vec<_> = copied.transactions.iter().filter(|t| t.id.starts_with("copy-")).collect();
    assert_eq!(copies.len(), 3);
    assert_eq!(child_of(&copies[0].splits[0]), Some("sc-groceries"), "an active child comes along");
    assert_eq!(child_of(&copies[0].splits[1]), None, "an archived one doesn't");
    assert_eq!(child_of(&copies[1].splits[0]), None, "nor one that doesn't hold");
    for key in ["id", "bankImportIds", crate::split_identity::LEG] {
        assert!(copies[0].splits[0].extra.get(key).is_none(), "{key}");
    }
    assert!(copies[2].splits[0].extra.get(crate::reimburse::LINK).is_none());
    assert!(copies[2].splits[0].extra.get(crate::reimburse::NEW_DEPOSIT).is_none());
    // The originals keep everything.
    assert_eq!(copied.transactions[0], b.transactions[0]);
}

#[test]
fn saving_lines_keeps_identity_on_the_first_line_and_children_where_they_hold() {
    let b = case("A2");
    let mut t = tx_json(&b, "a2-coffee");
    let first = json!({"categoryId": "food", "subcategoryId": "sc-coffee", "amount": -1000, "id": "provider-1", "bankImportIds": ["bank:1"], "legId": "lg-1", "memo": "cup"});
    let mut second = first.clone();
    second["amount"] = json!(-3000);
    second["subcategoryId"] = json!("sc-groceries");
    t["splits"] = json!([first, second]);
    let saved = save(b.clone(), t).unwrap();
    let lines = &tx(&saved, "a2-coffee").splits;
    assert_eq!(lines[0].extra["id"], "provider-1");
    assert_eq!(lines[0].extra["bankImportIds"], json!(["bank:1"]));
    assert!(["id", "bankImportIds", "legId"].iter().all(|k| lines[1].extra.get(*k).is_none()));
    assert_eq!(lines[1].extra["memo"], "cup");
    assert_eq!(child_of(&lines[1]), Some("sc-groceries"));
    // The same parent without a child is the parent's own spending.
    let mut plain = tx_json(&saved, "a2-coffee");
    plain["splits"][1].as_object_mut().unwrap().remove(REFERENCE);
    let saved = save(saved, plain).unwrap();
    assert_eq!(child_of(&tx(&saved, "a2-coffee").splits[1]), None);
    // An archived choice already on the line survives an edit of something else.
    let archived = act(saved, json!({"type": "setSubcategoryArchived", "id": "sc-coffee", "archived": true})).unwrap();
    let mut memo = tx_json(&archived, "a2-coffee");
    memo["memo"] = json!("Edited");
    let edited = save(archived, memo).unwrap();
    assert_eq!(child_of(&tx(&edited, "a2-coffee").splits[0]), Some("sc-coffee"));
    // And moving the line out of the budget's spending clears it.
    let mut out = tx_json(&edited, "a2-coffee");
    out["accountId"] = json!("cash");
    out["transferAccountId"] = json!("card");
    out["transferStatus"] = json!("uncleared");
    let moved = save(edited, out).unwrap();
    assert!(tx(&moved, "a2-coffee").splits.iter().all(|s| child_of(s).is_none()));
}

#[test]
fn category_deletion_payee_rules_and_templates_never_keep_another_parents_child() {
    let mut b = case("A2");
    b.transactions.push(serde_json::from_value(entry("lunch", "cash", vec![line("dining", Some("sc-lunch"), -900)])).unwrap());
    b.extra.insert("schedules".into(), json!([{"id": "s", "nextDate": "2026-10-25", "anchorDate": "2026-10-25", "frequency": "monthly",
        "transaction": entry("t", "cash", vec![line("dining", Some("sc-lunch"), -900)])}]));
    b.extra.insert("payees".into(), json!([{"id": "p", "name": "Bistro", "categoryId": "dining", "subcategoryId": "sc-lunch"}]));
    b.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "BISTRO", "payee": "Bistro", "categoryId": "dining", "subcategoryId": "sc-lunch"}]));
    validate(&b).unwrap();
    let merged = act(b.clone(), json!({"type": "deleteCategory", "id": "dining", "replacement": "food"})).unwrap();
    assert_eq!(tx(&merged, "lunch").splits[0].category_id.as_deref(), Some("food"));
    assert!(child_of(&tx(&merged, "lunch").splits[0]).is_none());
    assert!(merged.extra["schedules"][0]["transaction"]["splits"][0].get(REFERENCE).is_none());
    assert!(merged.extra["payees"][0].get(REFERENCE).is_none());
    assert!(merged.extra["payeeRules"][0].get(REFERENCE).is_none());
    assert_eq!(child_of(&tx(&merged, "a2-coffee").splits[0]), Some("sc-coffee"), "other lines keep theirs");
    // A template's parent edited through a patch step loses the old child, and so does what it posts (A20).
    let mut schedules = b.extra["schedules"].clone();
    schedules[0]["transaction"]["splits"][0]["categoryId"] = json!("food");
    let patch: Patch = serde_json::from_value(json!({"extras": {"set": {"schedules": schedules}, "delete": []}})).unwrap();
    let edited = commands::apply_steps(b.clone(), vec![
        Step::Patch { patch },
        step(json!({"method": "applySchedules", "params": {"through": "2026-10-25", "only": "s"}})),
    ]).unwrap();
    assert!(edited.extra["schedules"][0]["transaction"]["splits"][0].get(REFERENCE).is_none());
    let posted = edited.transactions.iter().find(|t| t.id.starts_with("scheduled:")).unwrap();
    assert_eq!((posted.splits[0].category_id.as_deref(), child_of(&posted.splits[0])), (Some("food"), None));
    // A template left stale on disk posts the parent's own spending; an archived child recurs.
    let mut stale = b.clone();
    stale.extra["schedules"][0]["transaction"]["splits"][0]["categoryId"] = json!("food");
    stale.extra["schedules"][0]["transaction"]["splits"][0]["legId"] = json!("lg-template");
    let mut stale = act(stale, json!({"type": "setSubcategoryArchived", "id": "sc-lunch", "archived": true})).unwrap();
    assert_eq!(schedules::apply(&mut stale, "2026-10-25", None, None, false).unwrap(), 1);
    let posted = stale.transactions.iter().find(|t| t.id.starts_with("scheduled:")).unwrap();
    assert!(child_of(&posted.splits[0]).is_none());
    assert!(posted.splits[0].extra.get("legId").is_none(), "an occurrence's line is a new line");
    let mut archived = act(b, json!({"type": "setSubcategoryArchived", "id": "sc-lunch", "archived": true})).unwrap();
    schedules::apply(&mut archived, "2026-10-25", None, None, false).unwrap();
    let posted = archived.transactions.iter().find(|t| t.id.starts_with("scheduled:")).unwrap();
    assert_eq!(child_of(&posted.splits[0]), Some("sc-lunch"));
    // A rule filling a category never brings another parent's child along.
    let mut ruled = case("A2");
    ruled.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "KIOSK", "payee": "Kiosk", "categoryId": "dining"}]));
    let mut t = entry("ruled", "cash", vec![json!({"categoryId": "local-uncategorized", "amount": -100})]);
    t["payee"] = json!("KIOSK 12");
    ruled.categories.push(serde_json::from_value(json!({"id": "local-uncategorized", "name": "Uncategorized", "group": "Imported", "target": 0})).unwrap());
    let saved = save(ruled, t).unwrap();
    assert_eq!(tx(&saved, "ruled").splits[0].category_id.as_deref(), Some("dining"));
}

#[test]
fn the_desktop_draft_is_checked_at_commit_and_undo_may_bring_history_back() {
    let a4 = case("A4");
    // History: the refund was once labeled with the archived child. Undo brings that back.
    let mut saved = a4.clone();
    saved.transactions[2].splits[0].extra.insert(REFERENCE.into(), json!("sc-groceries"));
    let mut undone = a4.clone();
    undone.transactions[2].splits[0].extra.insert(REFERENCE.into(), json!("sc-old"));
    let (_dir, mut store, token) = store_with(&saved);
    store.replace_draft(undone.clone()).unwrap();
    let token = store.commit(&token).unwrap().token;
    assert_eq!(child_of(&store.load().unwrap().budget.transactions[2].splits[0]), Some("sc-old"));
    // A crossed pair is refused, and the draft is left as the window sent it.
    let mut crossed = undone.clone();
    crossed.transactions[1].splits[0].extra.insert(REFERENCE.into(), json!("sc-lunch"));
    store.replace_draft(crossed.clone()).unwrap();
    assert_eq!(store.commit(&token).unwrap_err(), t!("This subcategory isn't available here. Choose another or clear it."));
    assert_eq!(store.full_draft(None).unwrap(), crossed);
    // A category change that kept the old child is stored as sent: it reads as plain.
    let mut carried = undone;
    carried.transactions[2].splits[0].category_id = Some("dining".into());
    store.replace_draft(carried).unwrap();
    store.commit(&token).unwrap();
    // A phone's whole budget may not bring back an archived child (its undo is a patch).
    let (_dir, mut store, token) = store_with(&saved);
    let mut whole = saved.clone();
    whole.transactions[2].splits[0].extra.insert(REFERENCE.into(), json!("sc-old"));
    assert_eq!(store.edit_whole(&token, whole).unwrap_err(), t!("This subcategory is archived. Restore it or choose another."));
}

#[test]
fn the_desktop_undo_of_a_deleted_line_brings_back_its_unknown_or_crossed_child() {
    // The line was saved with a child that no longer holds (another parent's), then deleted.
    let a4 = case("A4");
    let mut kept = a4.clone();
    kept.transactions[1].splits[0].extra.insert(REFERENCE.into(), json!("sc-lunch"));
    kept.transactions[2].splits[0].extra.insert(REFERENCE.into(), json!("sc-missing"));
    let (_dir, mut store, token) = store_with(&kept);
    let mut deleted = kept.clone();
    deleted.transactions.remove(2);
    deleted.transactions.remove(1);
    store.replace_draft(deleted).unwrap();
    let token = store.commit(&token).unwrap().token;
    // The window's Undo is its history as it was: refused as a new choice, put back as history.
    store.replace_draft(kept.clone()).unwrap();
    assert_eq!(store.commit(&token).unwrap_err(), t!("This subcategory isn't available here. Choose another or clear it."));
    let token = store.commit_history(&token).unwrap().token;
    let restored = store.load().unwrap();
    assert_eq!(restored.token, token);
    assert_eq!(child_of(&restored.budget.transactions[1].splits[0]), Some("sc-lunch"));
    assert_eq!(child_of(&restored.budget.transactions[2].splits[0]), Some("sc-missing"));
    // The next ordinary commit is checked again.
    let mut crossed = restored.budget.clone();
    crossed.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!("sc-lunch"));
    store.replace_draft(crossed).unwrap();
    assert!(store.commit(&token).is_err());
}

#[test]
fn undo_and_redo_replay_history_without_checks() {
    let (_dir, mut store, token) = store_with(&case("A2"));
    let (edit, _) = store.edit_steps(&token, vec![step(json!({"method": "workflow", "params": {"action":
        {"type": "createSubcategory", "id": "sc-tea", "categoryId": "food", "name": "Tea"}}}))], "2026-10", Some("2026-10")).unwrap();
    let created = store.load().unwrap();
    assert_eq!(definitions(&created.budget).len(), 5);
    let undone = store.edit_patch(&created.token, edit.inverse.clone()).unwrap();
    assert_eq!(definitions(&store.load().unwrap().budget).len(), 4);
    store.edit_patch(&undone.status.token, undone.inverse).unwrap();
    assert_eq!(definitions(&store.load().unwrap().budget).len(), 5);
}

#[test]
fn a_fresh_start_keeps_definitions_retained_lines_templates_and_defaults() {
    let mut b = case("A4");
    let mut future = serde_json::from_value::<Transaction>(entry("future", "cash", vec![line("food", Some("sc-old"), -700)])).unwrap();
    future.date = "2026-12-05".into();
    b.transactions.push(future);
    b.extra.insert("schedules".into(), json!([{"id": "s", "nextDate": "2026-12-25", "anchorDate": "2026-12-25", "frequency": "monthly",
        "transaction": entry("t", "cash", vec![line("food", Some("sc-coffee"), -900)])}]));
    b.extra.insert("payees".into(), json!([{"id": "p", "name": "Cafe", "categoryId": "food", "subcategoryId": "sc-coffee"}]));
    validate(&b).unwrap();
    let fresh = fresh_start::create(&b, "Fresh", "2026-11-30").unwrap();
    assert_eq!(fresh.extra[KEY], b.extra[KEY]);
    assert_eq!(child_of(&tx(&fresh, "future").splits[0]), Some("sc-old"));
    assert_eq!(fresh.extra["schedules"][0]["transaction"]["splits"][0][REFERENCE], "sc-coffee");
    assert_eq!(fresh.extra["payees"][0][REFERENCE], "sc-coffee");
    assert!(!fresh.transactions.iter().any(|t| t.id == "a4-receipt"));
}

#[test]
fn eligibility_follows_the_side_spending_counts() {
    let b = lines_budget();
    let lines = Lines::new(&b);
    assert!(lines.eligible_at("cash", None, Some("food")));
    assert!(lines.eligible_at("loan", Some("cash"), Some("food")), "recorded on the tracking side, counted on the budget's");
    assert!(!lines.eligible_at("brokerage", Some("cash"), Some("food")));
    assert!(!lines.eligible_at("cash", Some("card"), Some("food")));
    assert!(!lines.eligible_at("cash", None, Some("card-payment")));
    assert!(!lines.eligible_at("cash", None, None));
    assert!(!lines.eligible_at("missing", None, Some("food")));
    // A starting balance has no category, so never a child.
    let opening = serde_json::from_value::<Transaction>(json!({"id": "o", "date": "2026-10-01", "accountId": "cash", "payee": "Starting Balance", "memo": "",
        "amount": 100, "status": "cleared", "splits": [{"categoryId": null, "amount": 100, "subcategoryId": "sc-coffee"}], "transferAccountId": null,
        "transferStatus": null, "startingBalance": true})).unwrap();
    assert!(ledger::starting_balance(&opening));
    assert!(!lines.eligible(&opening, &opening.splits[0]));
}

#[test]
fn a20_a_label_only_schedule_edit_persists_after_restart_and_posts_once() {
    let mut b = case("A2");
    b.extra.insert("schedules".into(), json!([{"id": "coffee", "nextDate": "2026-10-25", "anchorDate": "2026-10-25", "frequency": "monthly", "paused": false,
        "transaction": entry("template-coffee", "card", vec![line("food", None, -500)])}]));
    validate(&b).unwrap();
    let (dir, mut store, token) = store_with(&b);
    // The editors save a schedule as its record: only the line's subcategory changes.
    let mut schedules = b.extra["schedules"].clone();
    schedules[0]["transaction"]["splits"][0][REFERENCE] = json!("sc-coffee");
    let patch: Patch = serde_json::from_value(json!({"extras": {"set": {"schedules": schedules}, "delete": []}})).unwrap();
    let (edit, _) = store.edit_steps(&token, vec![Step::Patch { patch }], "2026-10", Some("2026-10")).unwrap();
    assert!(edit.patch.transactions.is_none(), "a label alone touches no transaction");
    let before = summary(&b, "2026-10");
    drop(store);
    // After a restart the label is still there, and the figures are the parent's as before.
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let reopened = store.load().unwrap();
    assert_eq!(reopened.budget.extra["schedules"][0]["transaction"]["splits"][0][REFERENCE], "sc-coffee");
    assert_eq!(serde_json::to_value(summary(&reopened.budget, "2026-10")).unwrap(), serde_json::to_value(&before).unwrap());
    // Posting it enters one occurrence with the label, and posting again adds nothing.
    let (posted, _) = store.edit_steps(&reopened.token, vec![step(json!({"method": "applySchedules", "params": {"through": "2026-10-25"}}))], "2026-10", Some("2026-10")).unwrap();
    assert_eq!(posted.patch.transactions.as_ref().unwrap().upsert.len(), 1);
    let saved = store.load().unwrap();
    let occurrences: Vec<_> = saved.budget.transactions.iter().filter(|t| t.id.starts_with("scheduled:")).collect();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(child_of(&occurrences[0].splits[0]), Some("sc-coffee"));
    store.edit_steps(&saved.token, vec![step(json!({"method": "applySchedules", "params": {"through": "2026-10-25"}}))], "2026-10", Some("2026-10")).ok();
    assert_eq!(store.load().unwrap().budget.transactions.iter().filter(|t| t.id.starts_with("scheduled:")).count(), 1, "no duplicate payment");
}

#[test]
fn an_editor_cant_reshape_a_loan_payments_lines_and_other_edits_still_save() {
    let mut b = case("A2");
    b.accounts.push(serde_json::from_value(json!({"id": "loan", "name": "Car loan", "kind": "tracking", "openingBalance": -900000, "archived": false})).unwrap());
    // Its loan terms, so the payment's match is valid evidence: every write checks it (A3-3).
    b.extra.insert("loans".into(), json!([{"accountId": "loan", "categoryId": "food", "annualRateBasisPoints": 600,
        "monthlyPayment": 45000, "monthlyFees": 0, "rateHistory": []}]));
    let mut payment = entry("payment", "cash", vec![line("food", None, -45000)]);
    payment["transferAccountId"] = json!("loan");
    payment["transferStatus"] = json!("uncleared");
    payment["loanAllocations"] = json!([{"version": 1, "loanAccountId": "loan", "kind": "installment", "amount": 45000, "dueDate": "2026-10-01"}]);
    b.transactions.push(serde_json::from_value(payment.clone()).unwrap());
    validate(&b).unwrap();
    // A memo or a subcategory on its one category line saves as usual.
    let mut labeled = payment.clone();
    labeled["memo"] = json!("October");
    labeled["splits"][0][REFERENCE] = json!("sc-coffee");
    let saved = save(b.clone(), labeled).unwrap();
    assert_eq!(tx(&saved, "payment").memo, "October");
    // Splitting the whole transfer into a payment leg and a cost would move the header's
    // allocation: refused with a message, and nothing changes.
    let mut legs = payment.clone();
    legs["transferAccountId"] = json!(null);
    legs["transferStatus"] = json!(null);
    legs["splits"] = json!([
        {"categoryId": "food", "amount": -39000, "transferAccountId": "loan", "transferStatus": "uncleared"},
        {"categoryId": "food", "amount": -6000},
    ]);
    let refused = save(b.clone(), legs).unwrap_err();
    assert_eq!(refused, t!("This entry records a loan payment, so its lines can't be split or combined here. Use Review payment lines on the payment in the loan's register."));
}
