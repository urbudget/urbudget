//! Phase counters after establishing a verified parent. The cold retry
//! opens a fresh connection. Disk snapshots include the database, WAL and
//! rollback journal. Rust allocation counts exclude SQLite and the already
//! open window. See the services publish_memory test for the real encoder.
use serde_json::json;
#[path = "common/sync_alloc.rs"]
mod sync_alloc;
use urbudget_core::{
    gate,
    store::Store,
    sync_storage::{Binding, OwnRecord, RemoteIdentity, UploadIntent},
    test_support::{
        purchase, sample,
        sync_metrics::{self, span},
    },
};

fn disk(dir: &std::path::Path) -> u64 {
    ["budget.db", "budget.db-wal", "budget.db-journal"]
        .iter()
        .filter_map(|name| dir.join(name).metadata().ok())
        .map(|m| m.len())
        .sum()
}

fn measure(rows: usize, edits: usize, shared: bool) -> (usize, usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let mut base = sample();
    base.transactions = (0..rows)
        .map(|i| {
            let mut row = purchase();
            row.id = format!("t{i}");
            if shared && i % 10 == 0 {
                row.extra.insert("source".into(), json!("personal"));
            }
            row
        })
        .collect();
    let initial = store.status().unwrap();
    let status = store.save(&base, &initial.token).unwrap();
    let identity = RemoteIdentity {
        account_id: "a".into(),
        key_generation: "1".into(),
        catalog_epoch: "e".into(),
        budget_id: "id".into(),
        incarnation: "i".into(),
    };
    let binding = Binding {
        identity: identity.clone(),
        base,
        writers: Default::default(),
        acknowledged_local_revision: status.revision,
        remote_version: "1".into(),
    };
    store.bind_sync(&binding).unwrap();
    let personal = shared.then_some(1);
    if shared {
        gate::install(dir.path(), std::sync::Arc::new(|_| gate::Answer::Open));
        store.set_resource_access("a", "grant", 1, "owner").unwrap();
        let mut own = OwnRecord {
            stamp: 1,
            ..Default::default()
        };
        own.known = own.view.personal(&binding.base);
        assert_eq!(own.known.len(), rows / 10);
        store.set_own_record(&own).unwrap();
    }
    drop(binding);
    store.saved_light().unwrap();
    let page = |label: &str| {
        let fields: serde_json::Map<_, _> = (0..edits)
            .map(|i| (format!("t{i}"), json!({"memo":{"set":label}})))
            .collect();
        let paths: Vec<_> = (0..edits)
            .map(|i| format!("transactions/t{i}/memo"))
            .collect();
        json!([{"id":label,"groups":[{"writes":paths,"structural":{},"accounts":{},"categories":{},"transactions":fields,"extras":{}}]}])
    };
    let cursor = store
        .register_parent(&identity, "2", personal)
        .unwrap()
        .unwrap();
    assert!(store
        .receive_register(&cursor, "2", vec![page("first")])
        .unwrap());
    let start = sync_alloc::bytes();
    let cursor = store
        .register_parent(&identity, "3", personal)
        .unwrap()
        .unwrap();
    assert!(store
        .receive_register(&cursor, "3", vec![page("later")])
        .unwrap());
    let cost = sync_alloc::bytes() - start;
    let expected = store.saved_light().unwrap().0;
    assert_eq!(expected.transactions[0].memo, "later");
    assert_eq!(expected.transactions[edits].memo, "");
    if shared {
        assert_eq!(expected.transactions[0].extra["source"], "personal");
    }
    let reopened = Store::open(&dir.path().join("budget.db"))
        .unwrap()
        .sync_binding()
        .unwrap()
        .unwrap();
    assert_eq!(&reopened.base, expected);
    assert_eq!(reopened.remote_version, "3");
    assert_eq!(reopened.writers.confirmed["transactions/t0/memo"], "later");
    eprintln!("shared={shared}, {rows} transactions, {edits} edits: {cost} cumulative Rust allocation bytes");
    if edits != 1 {
        return (cost, 0);
    }
    drop(reopened);
    let mut retry = 0;
    // On the same open connection, compare first authoring after receive,
    // another save without an intervening download, then switching direction
    // with warm totals. Only the last receipt crosses a process restart.
    for (step, version, accepted_version, memo) in [
        ("cold", "3", "4", "next"),
        ("repeat", "4", "5", "again"),
        ("switch", "6", "7", "final"),
    ] {
        let restart = step == "switch";
        let compacted = step != "repeat";
        if restart {
            let cursor = store
                .register_parent(&identity, version, personal)
                .unwrap()
                .unwrap();
            assert!(store
                .receive_register(&cursor, version, vec![page("inbound")])
                .unwrap());
        }
        let before = disk(dir.path());
        sync_metrics::start(sync_alloc::bytes);
        let author = span("author");
        let status = store.status().unwrap();
        let steps = json!([{"method":"saveTransaction","params":{
        "transaction":{"id":"t0","memo":memo},"removeFields":[]}}]);
        store
            .edit_steps(
                &status.token,
                serde_json::from_value(steps).unwrap(),
                "2026-10",
                Some("2026-10"),
                None,
            )
            .unwrap();
        drop(author);
        let after_author = disk(dir.path());
        let access = shared.then_some(("grant", 1, "owner", 1));
        let hint = store
            .publication_hint(&identity, version, access)
            .unwrap()
            .unwrap();
        let status = store.status().unwrap();
        let binding = store.sync_binding().unwrap().unwrap();
        let own = store.own_record().unwrap();
        assert_eq!(
            store
                .publication_hint(&identity, version, access)
                .unwrap()
                .as_ref(),
            Some(&hint)
        );
        let prefix = span("prefix");
        let (cut, actions) = store.publication_prefix(&status, &binding.base).unwrap();
        drop(prefix);
        let id = actions[0]["actionId"].clone();
        let candidate = if shared {
            Store::resolve_shared(&binding, actions, true, &own.view)
        } else {
            Store::resolve_upload(&binding, actions, true)
        }
        .unwrap();
        assert!(candidate.page().is_some());
        if shared {
            let (public, _) = candidate.wire();
            assert!(public.transactions.iter().all(|t| !t.extra.contains_key("source")));
            assert_eq!(candidate.budget().transactions[0].extra["source"], "personal");
            assert_eq!(
                urbudget_core::audience::settle(
                    &own.view,
                    &own.known,
                    &binding.base,
                    candidate.budget()
                ),
                own.known
            );
        } else {
            let comparison = store
                .compare_private_memo(&hint, cut, &candidate, true)
                .unwrap();
            assert!(
                comparison.is_some(),
                "one ordinary memo must exercise the comparison"
            );
        }
        let intent = store
            .prepare_publication(
                UploadIntent {
                    operation_id: "op".into(),
                    identity: identity.clone(),
                    expected_version: version.into(),
                    local_revision: cut,
                    candidate,
                    manifest: json!({
                        "editIds":[id], "editProofs":["p"],
                        "payload":{"context":{"writer":"effects-1"}}
                    }),
                    payload: vec![42],
                    metadata: "sealed".into(),
                    digest: "digest".into(),
                },
                &status.token,
            )
            .unwrap()
            .into_request();
        let frozen = disk(dir.path());
        drop(binding);
        if restart {
            drop(store);
            store = Store::open(&dir.path().join("budget.db")).unwrap();
            let start = sync_alloc::bytes();
            let request = store.pending_request().unwrap().unwrap();
            retry = sync_alloc::bytes() - start;
            assert_eq!(request, intent);
        }
        let receipt = json!({
            "outcome":"accepted","editProofs":["p"],
            "edits":[{"id":intent.manifest["editIds"][0],"ordinal":0}]
        });
        store
            .acknowledge_upload("op", "digest", Some(accepted_version), &receipt)
            .unwrap();
        let accepted = disk(dir.path());
        let report = sync_metrics::finish();
        if shared {
            // Exactly one redacted parent and one redacted result. Encoding
            // must use the already verified projection.
            assert_eq!(report["filtered_clone_rows"].units, 2 * rows);
        }
        assert_eq!(report["route"].calls, if shared { 2 } else { 4 });
        assert_eq!(
            report.get("suffix_compaction").map_or(0, |v| v.calls),
            usize::from(compacted)
        );
        assert_eq!(
            report.get("totals").map_or(0, |v| v.calls),
            usize::from(version == "3")
        );
        assert_eq!(
            report["parent_load"].calls,
            2 + usize::from(compacted),
            "compaction, sender and acknowledgement"
        );
        store.forget_completed_upload("op").unwrap();
        assert!(!store.sync_dirty().unwrap());
        let confirmed = store.sync_binding().unwrap().unwrap();
        assert_eq!(confirmed.remote_version, accepted_version);
        assert_eq!(confirmed.base.transactions[0].memo, memo);
        eprintln!(
            "profile rows={rows} shared={shared} step={step} db_bytes={before}/{after_author}/{frozen}/{accepted}"
        );
        for (phase, value) in &report {
            eprintln!(
                "  {phase} calls={} alloc_bytes={} us={} units={}",
                value.calls, value.allocations, value.micros, value.units
            );
        }
    }
    (cost, retry)
}

#[test]
fn warm_receive_and_prepared_retry_allocate_for_changed_records() {
    for shared in [false, true] {
        let (small, small_retry) = measure(500, 1, shared);
        let (large, large_retry) = measure(50_000, 1, shared);
        let (bulk, _) = measure(50_000, 64, shared);
        assert!(
            large_retry <= small_retry + 64 * 1024,
            "one retry grew with the ledger: {small_retry} -> {large_retry}"
        );
        assert!(
            large <= small + 64 * 1024,
            "one edit grew with the ledger: {small} -> {large}"
        );
        assert!(bulk > large);
    }
}
