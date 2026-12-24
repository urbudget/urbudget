//! One test per process. Run with --nocapture for phase counters.
#[path = "../../urbudget-core/tests/common/sync_alloc.rs"]
mod sync_alloc;
use serde_json::json;
use urbudget_core::{
    store::Store,
    sync_storage::{Binding, RemoteIdentity},
    test_support::{purchase, sample, sync_metrics},
};
use urbudget_services::cloud::v2::memo_comparison;

#[test]
fn compare_wire_choice_proof_and_plaintext_at_the_checkpoint_boundary() {
    let mut baseline = None;
    for (rows, version, delta) in [
        (500, "31", true),
        (5_000, "31", true),
        (50_000, "31", true),
        (500, "32", false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let mut base = sample();
        let mut writers = urbudget_core::sync_storage::Writers::new();
        for i in 0..rows {
            let mut row = purchase();
            row.id = format!("t{i}");
            writers.insert(format!("transactions/t{i}/memo"), "prior".into());
            base.transactions.push(row);
        }
        let saved = store.save(&base, &store.status().unwrap().token).unwrap();
        let mut parent = Binding {
            identity: RemoteIdentity {
                account_id: "a".into(),
                key_generation: "1".into(),
                catalog_epoch: "e".into(),
                budget_id: "b".into(),
                incarnation: "i".into(),
            },
            remote_version: version.into(),
            acknowledged_local_revision: saved.revision,
            base,
            writers: Default::default(),
        };
        parent.writers.confirmed = writers;
        store.bind_sync(&parent).unwrap();
        let steps = json!([{"method":"saveTransaction","params":{"transaction":{"id":"t0","memo":"\"escaped\"\n\\✅"},"removeFields":[]}}]);
        store
            .edit_steps(
                &saved.token,
                serde_json::from_value(steps).unwrap(),
                "2026-10",
                None,
                None,
            )
            .unwrap();
        sync_metrics::start(sync_alloc::bytes);
        let hint = store
            .publication_hint(&parent.identity, version, None)
            .unwrap()
            .unwrap();
        drop(parent);
        let binding = store.sync_binding().unwrap().unwrap();
        let status = store.status().unwrap();
        let (cut, actions) = store.publication_prefix(&status, &binding.base).unwrap();
        let reference = Store::resolve_upload(&binding, actions.clone(), delta).unwrap();
        let check = store
            .compare_private_memo(&hint, cut, &reference, delta)
            .unwrap()
            .expect("required comparison");
        let writer = memo_comparison::profile(version, &actions[0], &reference, check).unwrap();
        let report = sync_metrics::finish();
        assert_eq!(writer, if delta { "effects-1" } else { "effects-base-1" });
        assert_eq!(report["compared"].calls, 1);
        assert_eq!(report["writer_dependencies"].units, 1);
        assert_eq!(report["parent_load"].calls, 1);
        assert_eq!(report["parent_writer_entries"].units, rows);
        assert_eq!(report["encode"].calls, 1);
        let limited = report["limited_calculation"].allocations;
        assert!(limited <= *baseline.get_or_insert(limited) + 64 * 1024);
        eprintln!("encoding rows={rows} delta={delta} {report:?}");
    }
}
