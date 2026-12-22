//! 300 random edits, Undos and Redos through `edit_budget`, `undo_budget` and `redo_budget`, as the
//! apps make them (ported from Android's `EngineEditUndoTest.randomEdits`). Each edit is checked
//! against the engine's own command on the budget before it; each Undo or Redo against the stored
//! budget it goes back to. An edit that changes nothing adds no Undo. Synthetic data only.
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use urbudget_core::{commands, domain::Budget, test_support::search_workload::fixture};
use urbudget_services::runtime::Runtime;

const MONTH: &str = "2026-12";
const TODAY: &str = "2026-12-20";
/// How many steps the store's Undo keeps.
const KEPT: usize = 50;

/// A small xorshift, so the run is the same every time without a dependency.
struct Random(u64);
impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

fn saved(runtime: &Runtime) -> Value {
    serde_json::to_value(runtime.db.store().unwrap().saved().unwrap().0).unwrap()
}
fn token(runtime: &Runtime) -> String {
    runtime.call("native_budget_status", json!({})).unwrap()["token"].as_str().unwrap().to_owned()
}
fn ids(budget: &Value) -> HashSet<String> {
    budget["transactions"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_owned()).collect()
}
/// Assignments in one order, and what differs only because the engine and the store made the new
/// rows at different times (as `edit_budget.rs`'s `comparable`).
fn comparable(budget: &Value, known: &HashSet<String>) -> Value {
    let mut b = budget.clone();
    b["assignments"].as_array_mut().unwrap()
        .sort_by_key(|a| (a["month"].as_str().unwrap().to_owned(), a["categoryId"].as_str().unwrap().to_owned()));
    if let Some(moves) = b.get_mut("moneyMoves").and_then(Value::as_array_mut) {
        for m in moves {
            m.as_object_mut().unwrap().remove("at");
            if m.get("kind").is_some_and(|k| k == "move") { m.as_object_mut().unwrap().remove("operationId"); }
        }
    }
    for t in b["transactions"].as_array_mut().unwrap() {
        let id = t["id"].as_str().unwrap().to_owned();
        if known.contains(&id) { continue; }
        t.as_object_mut().unwrap().remove("createdAt");
        if id.starts_with("copy-") { t["id"] = json!(format!("copy-{}", id.rsplit('-').next().unwrap())); }
    }
    b
}
/// A row the editors can change on their own: one category, no transfer.
fn plain(row: &Value) -> bool {
    row["transferAccountId"].is_null() && row["splits"].as_array().is_some_and(|s| s.len() == 1 && s[0]["transferAccountId"].is_null())
}

#[test]
fn three_hundred_random_edits_undos_and_redos_follow_the_engine() {
    let (budget, _, _) = fixture(800, 12, 6, 0);
    let folder = tempfile::tempdir().unwrap();
    let runtime = Runtime::new(folder.path()).unwrap();
    runtime.call("save_budget", json!({"budget": budget, "expectedToken": ""})).unwrap();
    let categories = ["c0", "c1", "c2", "c3", "c4", "c5"];
    let mut random = Random(41);
    let (mut past, mut undone) = (VecDeque::<Value>::new(), VecDeque::<Value>::new());
    let mut current = saved(&runtime);
    let (mut edits, mut unchanged, mut moves) = (0, 0, 0);

    for n in 0..300 {
        let rows: Vec<Value> = current["transactions"].as_array().unwrap().iter().filter(|t| plain(t)).cloned().collect();
        let row = rows[random.next(rows.len())].clone();
        let category = categories[random.next(categories.len())];
        let amount = 1_000 + random.next(50_000) as i64;
        let bulk = |operation: &str, value: Value| {
            ("workflow", json!({"action": {"type": "bulk", "ids": [row["id"]], "operation": operation, "value": value, "accountId": "all"}}))
        };
        let assign = |month: &str| ("workflow", json!({"action": {"type": "assignAmount", "month": month, "categoryId": category, "amount": amount}}));
        let new_row = |id: String, amount: i64| json!({"id": id, "date": TODAY, "accountId": "cash", "payee": "Added", "memo": "", "amount": amount,
            "status": "uncleared", "splits": [{"categoryId": category, "amount": amount}], "transferAccountId": null, "transferStatus": null});
        let save = |transaction: Value| ("saveTransaction", json!({"transaction": transaction, "through": TODAY}));
        let step = match random.next(14) {
            0 => bulk("memo", json!(format!("Memo {n} مذكرة"))),
            1 => bulk("status", json!("uncleared")),
            2 => bulk("flag", json!("green")),
            3 => bulk("category", json!(category)),
            4 => bulk("delete", Value::Null),
            5 => bulk("duplicate", Value::Null),
            6 => assign(MONTH),
            7 => assign("2027-01"),
            8 => save(new_row(format!("t-new-{n}"), -(100 + random.next(9_000) as i64))),
            9 => { let mut paid = row.clone(); paid["payee"] = json!(format!("Paid {n}")); save(paid) }
            10 => save(json!({"id": format!("t-transfer-{n}"), "date": TODAY, "accountId": "cash", "payee": "", "memo": "", "amount": -2_000,
                "status": "uncleared", "splits": [], "transferAccountId": "savings", "transferStatus": "cleared"})),
            11 | 12 => {
                let reply = runtime.call("undo_budget", json!({"expectedToken": token(&runtime), "month": MONTH})).unwrap();
                let now = saved(&runtime);
                assert_eq!(now, past.back().cloned().unwrap_or_else(|| current.clone()), "undo {n}");
                if let Some(back) = past.pop_back() { undone.push_back(std::mem::replace(&mut current, back)); moves += 1; }
                assert_eq!((reply["undoAvailable"].as_bool(), reply["redoAvailable"].as_bool()), (Some(!past.is_empty()), Some(!undone.is_empty())), "undo {n}");
                continue;
            }
            _ => {
                let reply = runtime.call("redo_budget", json!({"expectedToken": token(&runtime), "month": MONTH})).unwrap();
                let now = saved(&runtime);
                assert_eq!(now, undone.back().cloned().unwrap_or_else(|| current.clone()), "redo {n}");
                if let Some(forward) = undone.pop_back() { past.push_back(std::mem::replace(&mut current, forward)); moves += 1; }
                assert_eq!((reply["undoAvailable"].as_bool(), reply["redoAvailable"].as_bool()), (Some(!past.is_empty()), Some(!undone.is_empty())), "redo {n}");
                continue;
            }
        };
        let (method, params) = step;
        let known = ids(&current);
        let parsed: Budget = serde_json::from_value(current.clone()).unwrap();
        let expected = commands::encode(commands::apply(parsed, method, &params).unwrap_or_else(|e| panic!("{n} {method}: {e}")).budget).unwrap();
        let before = token(&runtime);
        let reply = runtime.call("edit_budget", json!({"steps": [{"method": method, "params": params}], "expectedToken": before, "month": MONTH}))
            .unwrap_or_else(|e| panic!("{n} {method}: {e}"));
        let now = saved(&runtime);
        assert_eq!(comparable(&now, &known), comparable(&expected, &known), "edit {n}: {method} {params}");
        // A flag a row already has, say: no change, so no Undo either.
        if comparable(&expected, &known) == comparable(&current, &known) {
            assert_eq!(reply["token"], json!(before), "edit {n} changed nothing, so saved nothing");
            unchanged += 1;
        } else {
            past.push_back(std::mem::replace(&mut current, now));
            if past.len() > KEPT { past.pop_front(); }
            undone.clear();
            edits += 1;
        }
        assert_eq!((reply["undoAvailable"].as_bool(), reply["redoAvailable"].as_bool()), (Some(!past.is_empty()), Some(!undone.is_empty())), "edit {n}");
    }
    // The run did each kind of thing.
    assert!(edits > 100 && unchanged > 0 && moves > 20, "{edits} edits, {unchanged} unchanged, {moves} undos and redos");
    assert_eq!(runtime.call("load_budget", json!({})).unwrap()["budget"], current);
}
