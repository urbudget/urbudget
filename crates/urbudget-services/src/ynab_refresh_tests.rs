use super::*;
use urbudget_core::{domain, engine, sync_merge::merge_reviewed};
fn fixture() -> Value {
    let transaction = |id: &str, amount: i64, category: Value| json!({"id":id,"account_id":"cash","date":"2026-10-01","amount":amount,"payee_id":"shop","memo":"Parent memo","cleared":"reconciled","approved":true,"flag_color":"purple","category_id":category,"transfer_account_id":null,"transfer_transaction_id":null,"deleted":false});
    json!({"data":{"plan":{"id":"plan","name":"Example","currency_format":{"iso_code":"SAR"},"date_format":{"format":"YYYY-MM-DD"},"accounts":[{"id":"cash","name":"Cash","type":"checking","on_budget":true,"closed":false,"deleted":false,"balance":80000,"cleared_balance":80000,"uncleared_balance":0}],"category_groups":[{"id":"living","name":"Living","hidden":false,"deleted":false}],"categories":[{"id":"income","name":"Inflow: Ready to Assign","internal":true,"deleted":false},{"id":"food","name":"Food","category_group_id":"living","hidden":false,"deleted":false,"goal_target":20000,"goal_type":"MF","note":"Original category note"}],"payees":[{"id":"shop","name":"Shop","deleted":false}],"transactions":[transaction("start",100000,json!("income")),transaction("split",-20000,json!("split-system-id")),transaction("zero",0,json!("income"))],"subtransactions":[{"id":"split-1","transaction_id":"split","category_id":"food","amount":-15000,"memo":"First part","payee_id":"shop","deleted":false,"transfer_account_id":null},{"id":"split-2","transaction_id":"split","category_id":"food","amount":-5000,"memo":"Second part","payee_id":null,"deleted":false,"transfer_account_id":null}],"scheduled_transactions":[],"scheduled_subtransactions":[],"months":[{"month":"2026-10-01","note":"Month note","to_be_budgeted":80000,"deleted":false,"categories":[{"id":"food","name":"Food","budgeted":20000,"activity":-20000,"balance":0,"deleted":false}]}]}}})
}
#[test]
fn ynab_refresh() {
    use urbudget_core::{import_sync, store::Store, ynab};
    let mut source = fixture();
    let here = ynab::import_export(&source).unwrap();
    let here = domain::reconcile(here, "cash", 8000, "2026-10-12", "first").unwrap();
    let p = &mut source["data"]["plan"];
    p["transactions"].as_array_mut().unwrap().push(json!({"id":"late","account_id":"cash","date":"2026-10-03","amount":-10000,"payee_id":"shop","memo":"Later","cleared":"cleared","approved":true,"category_id":"food","transfer_account_id":null,"transfer_transaction_id":null,"deleted":false}));
    p["accounts"][0]["balance"] = json!(70000);
    p["accounts"][0]["cleared_balance"] = json!(70000);
    p["months"][0]["categories"][0]["activity"] = json!(-30000);
    p["months"][0]["categories"][0]["balance"] = json!(-10000);
    let incoming = ynab::import_export(&source).unwrap();
    let (merged, conflicts) =
        import_sync::merge_review(&here, incoming.clone(), Default::default()).unwrap();
    println!(
        "YNAB conflicts {} confirmation {:?}",
        conflicts.len(),
        merged.accounts[0].extra.get("lastReconciliation")
    );
    assert!(conflicts.is_empty());
    urbudget_core::loan_records::validate_write(Some(&here), &merged).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scratch.db");
    let mut db = Store::open(&path).unwrap();
    let t = db.status().unwrap().token;
    let token = db.save(&here, &t).unwrap().token;
    let db = Database::new(Some(db));
    let pending = PendingImport(Mutex::new(None));
    let local = db.store().unwrap().load().unwrap().budget;
    let result = finish(
        &db,
        &pending,
        local,
        incoming,
        &source,
        false,
        false,
        &token,
        Instant::now(),
        &[],
    )
    .unwrap();
    assert!(result.backup.is_some());
    assert!(result.conflicts.is_empty());
    drop(db);
    let saved = Store::open(&path).unwrap().load().unwrap().budget;
    let cleared = engine::calculate_at(&saved, "2026-10", "2026-10")
        .unwrap()
        .accounts[0]
        .cleared;
    println!(
        "reopened cleared {cleared} confirmation {:?}",
        saved.accounts[0].extra.get("lastReconciliation")
    );
    assert_eq!(cleared, 7000);
    let mut other = here.clone();
    other.name = "Renamed elsewhere".into();
    let r = merge_reviewed(Some(&here), &saved, &other, &Default::default()).unwrap();
    println!(
        "YNAB + rename {:?}",
        r.conflicts.iter().map(|c| &c.key).collect::<Vec<_>>()
    );
    assert!(!saved.accounts[0].extra.contains_key("lastReconciliation"));
    assert!(r.conflicts.is_empty());
    assert_eq!(r.budget.name, other.name);
    let control = dir.path().join("control.db");
    let mut db = Store::open(&control).unwrap();
    let t = db.status().unwrap().token;
    let t = db.save(&here, &t).unwrap().token;
    db.save_checked(&merged, &t).unwrap();
    drop(db);
    let checked = Store::open(&control).unwrap().load().unwrap().budget;
    assert_eq!(
        engine::calculate_at(&checked, "2026-10", "2026-10")
            .unwrap()
            .accounts[0]
            .cleared,
        7000
    );
    let r = merge_reviewed(Some(&here), &checked, &other, &Default::default()).unwrap();
    println!(
        "checked + rename {:?} marker {:?}",
        r.conflicts.iter().map(|c| &c.key).collect::<Vec<_>>(),
        checked.accounts[0].extra.get("lastReconciliation")
    );
    assert!(r.conflicts.is_empty());
    assert!(!checked.accounts[0].extra.contains_key("lastReconciliation"));
}
