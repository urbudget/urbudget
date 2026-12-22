//! Isolated workload for the production SQLite store and reducer.
//! Run with the temporary manifest described in the review.
use std::time::Instant;
use urbudget_core::{
    store::Store,
    sync_storage::{Binding, RemoteIdentity},
    test_support::{purchase, sample},
};

fn main() {
    for size in [1_000, 10_000] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthetic.sqlite3");
        let mut store = Store::open(&path).unwrap();
        let mut initial = sample();
        initial.schema_version = 4;
        initial.transactions = (0..size)
            .map(|i| {
                let mut t = purchase();
                t.id = format!("p{i}");
                t
            })
            .collect();
        let token = store.status().unwrap().token;
        store.save(&initial, &token).unwrap();
        let (base, status) = store.saved().unwrap();
        let binding = Binding {
            base: base.clone(),
            identity: RemoteIdentity {
                account_id: "account".into(),
                key_generation: "1".into(),
                catalog_epoch: "epoch".into(),
                budget_id: "budget".into(),
                incarnation: "first".into(),
            },
            remote_version: "1".into(),
            writers: Default::default(),
            acknowledged_local_revision: status.revision,
        };
        store.bind_sync(&binding).unwrap();
        let mut head = base.clone();
        head.name = "Remote rename".into();
        let mut local = base.clone();
        for i in 0..50 {
            let token = store.status().unwrap().token;
            local.transactions[i].memo = "local edit".into();
            store.edit_whole(&token, local.clone()).unwrap();
            if ![0, 9, 49].contains(&i) {
                continue;
            }
            let (saved, status) = store.saved().unwrap();
            let publication = store.ordered_publication().unwrap();
            let bytes = publication.to_string().len();
            println!("{size} rows, {} edits, {bytes} bytes of action JSON", i + 1);
            if i == 0 { assert!(bytes < 1024); }
            let mut elapsed = vec![];
            for _ in 0..3 {
                let begin = Instant::now();
                let m = store
                    .apply_pending_actions(&status.token, Some(&base), &saved, &head)
                    .unwrap();
                elapsed.push(begin.elapsed().as_secs_f64() * 1000.);
                assert_eq!(m.budget.transactions, saved.transactions);
                assert_eq!(m.budget.name, head.name);
            }
            elapsed.sort_by(f64::total_cmp);
            println!(
                "{size} transactions, {} pending memo saves: {:.2} ms median ({elapsed:?})",
                i + 1,
                elapsed[1]
            );
        }
    }
}
