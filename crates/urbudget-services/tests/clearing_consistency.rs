// Synthetic comparisons of optimized, ordinary and reopened SQLite edits.
use serde_json::{json, Value};
use urbudget_core::{
    commands::{self, Step},
    domain::{self, Budget},
    store::{edit_totals, Store},
};
const M: &str = "2027-01";
const DAY: &str = "2027-01-15";
fn fixture(items: &[(&str, &str, i64)]) -> Budget {
    let rows:Vec<Value>=items.iter().enumerate().map(|(i,(day,status,n))|json!({
        "id":format!("t{i}"),"accountId":"cash","amount":n,"status":status,"date":day,"memo":"","payee":"Test","splits":[{"categoryId":"food","amount":n}]
    })).collect();
    serde_json::from_value(json!({"schemaVersion":3,"name":"Synthetic","currency":"USD",
        "accounts":[{"id":"cash","name":"Checking","kind":"cash","archived":false,"openingBalance":100000}],
        "categories":[{"id":"food","group":"Everyday","name":"Food","target":0}],
        "transactions":rows,"assignments":[]})).unwrap()
}
fn status(value: &str) -> Step {
    Step::Command {
        method: "workflow".to_string(),
        params: json!({"action":{"type":"bulk","ids":["t0"],"operation":"status","value":value,"accountId":"all"}}),
    }
}
fn edit(b: &Budget, value: &str, optimized: bool) -> (Budget, Value, Value) {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("check.db");
    let mut db = Store::open(&path).unwrap();
    let token = db.status().unwrap().token;
    db.save(b, &token).unwrap();
    let token = db.load_light().unwrap().token;
    let calc = |v: &Budget| edit_totals(v, M, Some(M), Some(DAY));
    let (_, out) = if optimized {
        db.edit_steps(&token, vec![status(value)], M, Some(M), Some(DAY))
    } else {
        db.edit(
            &token,
            |budget| commands::apply_steps(budget, vec![status(value)]),
            calc,
        )
    }
    .unwrap();
    drop(db);
    let saved = Store::open(&path).unwrap().load().unwrap().budget;
    let full = calc(&saved).unwrap();
    (saved, json!(out.accounts[0]), json!(full.accounts[0]))
}
fn check(b: &Budget, value: &str) {
    let (quick, a, ar) = edit(b, value, true);
    let (normal, c, cr) = edit(b, value, false);
    println!("status reply {a}, after reopening {ar}, ordinary reply {c}");
    let marker = |b: &Budget| b.accounts[0].extra.contains_key("lastReconciliation");
    println!(
        "retained statement after reopening, optimized {} ordinary {}",
        marker(&quick),
        marker(&normal)
    );
    assert_eq!(c, cr);
    assert_eq!(ar, cr);
    assert_eq!(marker(&quick), marker(&normal));
    assert_eq!(a, ar);
}
#[test]
fn before_cutoff() {
    let b = fixture(&[("2027-01-09", "uncleared", -10000)]);
    let v = domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap();
    check(&v, "cleared")
}
#[test]
fn after_cutoff_control() {
    let b = fixture(&[("2027-01-14", "uncleared", -10000)]);
    let v = domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap();
    check(&v, "cleared")
}
#[test]
fn clear_future() {
    check(&fixture(&[("2027-01-20", "uncleared", -10000)]), "cleared")
}
#[test]
fn clear_today_with_future_cleared() {
    check(
        &fixture(&[(DAY, "uncleared", -10000), ("2027-01-20", "cleared", -2500)]),
        "cleared",
    )
}
#[test]
fn clear_today_control() {
    check(&fixture(&[(DAY, "uncleared", -10000)]), "cleared")
}

#[test]
fn same_day_as_cutoff() {
    let b = fixture(&[("2027-01-12", "uncleared", -10000)]);
    let v = domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap();
    check(&v, "cleared")
}
#[test]
fn unclearing_future() {
    check(&fixture(&[("2027-01-20", "cleared", -10000)]), "uncleared")
}
#[test]
fn unclearing_today_control() {
    check(&fixture(&[(DAY, "cleared", -10000)]), "uncleared")
}

fn rename_merge(b: &Budget) {
    use urbudget_core::sync_merge::{merge, merge_reviewed};
    let (fast, _, _) = edit(b, "cleared", true);
    let (normal, _, _) = edit(b, "cleared", false);
    let mut other = b.clone();
    other.name = "Renamed on another device".into();
    let mut failures = vec![];
    for (path, changed) in [("ordinary", &normal), ("optimized", &fast)] {
        for (order, l, r) in [
            ("rename first", &other, changed),
            ("status first", changed, &other),
        ] {
            for (api, out) in [
                ("plain", merge(Some(b), l, r, &Default::default()).unwrap()),
                (
                    "reviewed",
                    merge_reviewed(Some(b), l, r, &Default::default()).unwrap(),
                ),
            ] {
                let keys = out
                    .conflicts
                    .iter()
                    .map(|c| c.key.as_str())
                    .collect::<Vec<_>>();
                println!("{path}, {order}, {api}, conflicts {keys:?}");
                if !keys.is_empty() {
                    failures.push(format!("{path}, {order}, {api}"));
                } else {
                    assert_eq!(out.budget.name, other.name);
                    assert_eq!(out.budget.transactions[0].status, domain::Cleared::Cleared);
                    assert_eq!(
                        out.budget.accounts[0].extra.get("lastReconciliation"),
                        normal.accounts[0].extra.get("lastReconciliation")
                    );
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
#[test]
fn unrelated_rename_before_cutoff() {
    let b = fixture(&[("2027-01-09", "uncleared", -10000)]);
    let v = domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap();
    rename_merge(&v)
}
#[test]
fn unrelated_rename_after_cutoff_control() {
    let b = fixture(&[("2027-01-14", "uncleared", -10000)]);
    let v = domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap();
    rename_merge(&v)
}
#[test]
fn unrelated_rename_future_control() {
    let b = fixture(&[("2027-01-20", "uncleared", -10000)]);
    rename_merge(&b)
}

use urbudget_services::runtime::Runtime;
fn device(b: &Budget) {
    let dir = tempfile::tempdir().unwrap();
    let rt = Runtime::new(dir.path()).unwrap();
    rt.call("save_budget", json!({"budget":b,"expectedToken":""})).unwrap();
    let loaded = rt.call("load_budget", json!({"light":true})).unwrap();
    let req = json!({"steps":[{"method":"workflow","params":{"action":{"type":"bulk","ids":["t0"],"operation":"status","value":"cleared","accountId":"cash"}}}],
        "expectedToken":loaded["token"],"month":M,"asOfMonth":M,"asOfDate":DAY,"light":true});
    let reply = rt.call("edit_budget", req).unwrap();
    drop(rt);
    let reopened = Runtime::new(dir.path()).unwrap();
    let loaded = reopened.call("load_budget", json!({})).unwrap();
    let stored: Budget = serde_json::from_value(loaded["budget"].clone()).unwrap();
    let result = edit_totals(&stored, M, Some(M), Some(DAY)).unwrap();
    let (normal, _, _) = edit(b, "cleared", false);
    let marker = |v: &Budget| v.accounts[0].extra.contains_key("lastReconciliation");
    println!(
        "native reply {} reopened {} marker {} ordinary marker {}",
        reply["summary"]["accounts"][0],
        json!(result.accounts[0]),
        marker(&stored),
        marker(&normal)
    );
    assert_eq!(stored.transactions[0].status, domain::Cleared::Cleared);
    assert_eq!(reply["summary"]["accounts"][0], json!(result.accounts[0]));
    assert_eq!(marker(&stored), marker(&normal));
}
#[test]
fn native_before_cutoff() {
    let b = fixture(&[("2027-01-09", "uncleared", -10000)]);
    device(&domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap());
}
#[test]
fn native_after_cutoff_control() {
    let b = fixture(&[("2027-01-14", "uncleared", -10000)]);
    device(&domain::reconcile(b, "cash", 100000, "2027-01-12", "adj").unwrap());
}
#[test]
fn native_future() {
    device(&fixture(&[("2027-01-20", "uncleared", -10000)]));
}
#[test]
fn native_today_with_future() {
    device(&fixture(&[
        (DAY, "uncleared", -10000),
        ("2027-01-20", "cleared", -2500),
    ]));
}

#[test]
fn an_old_statement_marker_is_inert() {
    // Development builds wrote `lastReconciliation` on accounts. It is kept as unknown data and
    // never blocks an edit, even when the entries no longer match it.
    let mut b = fixture(&[("2027-01-09", "uncleared", -10000)]);
    b = domain::reconcile(b, "cash", 100000, "2027-01-12", "adjustment").unwrap();
    b.accounts[0].extra.insert("lastReconciliation".into(), serde_json::json!({"date":"2027-01-12","balance":100000}));
    b.transactions[0].status = domain::Cleared::Cleared;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("old.db");
    let mut store = Store::open(&path).unwrap();
    let first = store.status().unwrap().token;
    store.save(&b, &first).unwrap();
    let token = store.load_light().unwrap().token;
    let mut edit = b.clone();
    edit.name = "New name".into();
    assert!(store.preview_budget(&token, edit.clone()).unwrap().reconciled.is_none());
    store.save_checked(&edit, &token).unwrap();
    drop(store);
    let (saved, _) = Store::open(&path).unwrap().saved().unwrap();
    assert_eq!(saved.name, "New name");
    assert_eq!(saved.transactions, b.transactions);
}
