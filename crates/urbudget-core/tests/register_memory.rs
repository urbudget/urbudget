//! Measure the incremental Rust allocation cost *after* a verified parent
//! has been established. Run in a dedicated integration test executable.
//! This excludes SQLite's native heap and the already-open window cache.
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use urbudget_core::{
    gate,
    store::Store,
    sync_storage::{Binding, OwnRecord, RemoteIdentity},
    test_support::{purchase, sample},
};

struct Counter;
static BYTES: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static COUNTER: Counter = Counter;

// SAFETY: every allocation and deallocation is forwarded unchanged to
// System. The counter never allocates or touches the supplied memory.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        BYTES.fetch_add(new_size, Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn measure(rows: usize, edits: usize, shared: bool) -> usize {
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
    let start = BYTES.load(Relaxed);
    let cursor = store
        .register_parent(&identity, "3", personal)
        .unwrap()
        .unwrap();
    assert!(store
        .receive_register(&cursor, "3", vec![page("later")])
        .unwrap());
    let cost = BYTES.load(Relaxed) - start;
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
    cost
}

#[test]
fn warm_receive_allocates_for_changed_records() {
    for shared in [false, true] {
        let small = measure(500, 1, shared);
        let large = measure(50_000, 1, shared);
        let bulk = measure(50_000, 64, shared);
        assert!(
            large <= small + 64 * 1024,
            "one edit grew with the ledger: {small} -> {large}"
        );
        assert!(bulk > large);
    }
}
