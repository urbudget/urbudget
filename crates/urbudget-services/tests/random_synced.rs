//! Upgrade coverage adapted from the local review's next_version experiment.
//! Exercise the actual save, process reopen, incoming projection and outgoing page.
use serde_json::{json, Value};
use urbudget_core::{
    store::Store,
    sync_storage::{Binding, RemoteIdentity},
    test_support::{search_workload::fixture, sync_metrics},
};
use urbudget_services::runtime::Runtime;

const MONTH: &str = "2026-12";

fn edit(rt: &mut Runtime, method: &str, params: Value) {
    let token = rt.db.store().unwrap().status().unwrap().token;
    let answer = rt
        .call(
            "edit_budget",
            json!({
                "steps":[{"method":method,"params":params}],
                "expectedToken":token, "month":MONTH, "asOfMonth":MONTH
            }),
        )
        .unwrap();
    assert!(answer.get("review").is_none());
}

fn bound() -> (tempfile::TempDir, Runtime) {
    let folder = tempfile::tempdir().unwrap();
    let mut rt = Runtime::new(folder.path()).unwrap();
    let (budget, _, _) = fixture(120, 6, 8, 4);
    rt.call("save_budget", json!({"budget":budget,"expectedToken":""}))
        .unwrap();
    edit(
        &mut rt,
        "workflow",
        json!({"action":{"type":"saveCategory","id":"c1","note":"mine"}}),
    );
    {
        let mut store = rt.db.store().unwrap();
        let (base, status) = store.publication_view().unwrap();
        let binding = Binding {
            base: base.into_owned(),
            identity: RemoteIdentity {
                account_id: "me".into(),
                key_generation: "1".into(),
                catalog_epoch: "epoch".into(),
                budget_id: "house".into(),
                incarnation: "one".into(),
            },
            remote_version: "1".into(),
            writers: Default::default(),
            acknowledged_local_revision: status.revision,
        };
        store.bind_sync(&binding).unwrap();
    }
    (folder, rt)
}

// Do not regenerate these actions with the current author. When a concurrent
// save changes the input, rebasing a v6 instruction has to retain v6 semantics.
#[test]
fn v6_rebase_keeps_the_destination_note_and_accepts_existing_long_memos() {
    let (mut base, _, _) = fixture(120, 6, 8, 4);
    for (id, note) in [("c1", "source"), ("c2", "peer's note")] {
        base.categories
            .iter_mut()
            .find(|c| c.id == id)
            .unwrap()
            .extra
            .insert("note".into(), json!(note));
    }
    let old = json!([
        {"version":6, "actionId":"v6-replace",
         "replaceCategory":{"at":"2026-12-23T14:37:24.731Z","id":"c1","replacement":"c2",
            "explicit":true,"keep":null,"loans":null,"relinkTarget":false,"confirmShared":false},
         "patch":{},"accounts":{},"categories":{},"transactions":{},"legs":{},"extras":{}},
        {"version":6,"actionId":"v6-long","lifetimes":{},"patch":{},"accounts":{},"categories":{},
         "transactions":{"tx-000001":{"memo":{"set":"a note that is longer than forty characters in all"}}},
         "legs":{},"extras":{}}
    ]);
    let next = Store::apply_page(base, old).unwrap();
    assert!(next.categories.iter().all(|c| c.id != "c1"));
    let target = next.categories.iter().find(|c| c.id == "c2").unwrap();
    assert_eq!(target.extra["note"], "peer's note");
    let row = next
        .transactions
        .iter()
        .find(|t| t.id == "tx-000001")
        .unwrap();
    assert_eq!(
        row.memo,
        "a note that is longer than forty characters in all"
    );
}

#[test]
fn next_version() {
    for legacy in [false, true] {
        for category in [true, false] {
            for incoming in [true, false] {
                let (folder, mut rt) = bound();
                // A later app could copy the category note to its replacement
                // or limit new memos to 40 characters. Neither is a replay rule.
                if category {
                    edit(
                        &mut rt,
                        "workflow",
                        json!({"action":{"type":"deleteCategory","id":"c1","replacement":"c2"}}),
                    );
                } else {
                    edit(
                        &mut rt,
                        "saveTransaction",
                        json!({"transaction":{"id":"tx-000001",
                    "memo":"a note that is longer than forty characters in all"},"removeFields":[]}),
                    );
                }
                let mut expected = rt
                    .db
                    .store()
                    .unwrap()
                    .publication_view()
                    .unwrap()
                    .0
                    .into_owned();
                let path = rt.db.store().unwrap().status().unwrap().database_path;
                drop(rt);
                if legacy {
                    // Model an existing queue written before outcomes were
                    // recorded. Preserve the original action and its ID.
                    alter_outcome(&path, |row| {
                        row.as_object_mut().unwrap().remove("outcome");
                    });
                }
                let rt = Runtime::new(folder.path()).unwrap();
                rt.call("load_budget", json!({})).unwrap();
                let mut s = rt.db.store().unwrap();
                let mut binding = s.sync_binding().unwrap().unwrap();
                let token = s.status().unwrap().token;
                sync_metrics::start(|| 0);
                assert!(s
                    .pending_matches_saved(&binding, &expected, &token)
                    .unwrap());
                let report = sync_metrics::finish();
                assert_eq!(
                    report.contains_key("stored_operation"),
                    !legacy,
                    "wrong replay path after restart, category={category}, legacy={legacy}"
                );
                if incoming {
                    let local = expected.clone();
                    let mut parent = binding.base.clone();
                    let peer = parent
                        .transactions
                        .iter_mut()
                        .find(|t| t.id == "tx-000002")
                        .unwrap();
                    peer.memo = "other device".into();
                    expected
                        .transactions
                        .iter_mut()
                        .find(|t| t.id == peer.id)
                        .unwrap()
                        .memo = peer.memo.clone();
                    let out = s
                        .project_pending(
                            &token,
                            Some(&binding.base),
                            &local,
                            &parent,
                            Some(binding.writers.confirmed.clone()),
                            &[],
                        )
                        .unwrap();
                    binding.base = parent;
                    binding.remote_version = "2".into();
                    s.receive_verified(&out.budget, &token, &binding, &[], true, &[])
                        .unwrap();
                }
                let status = s.status().unwrap();
                let binding = s.sync_binding().unwrap().unwrap();
                let (_, proof_input, sent) =
                    s.resolve_pending(&status, &binding, true, None).unwrap();
                assert_eq!(proof_input, s.ordered_publication().unwrap());
                assert!(!proof_input.to_string().contains("\"outcome\""));
                assert_eq!(*sent.budget(), expected);
                let page = sent.page().unwrap().clone();
                let (got, writers) = Store::install_page(
                    binding.base.clone(),
                    page,
                    binding.writers.confirmed.clone(),
                )
                .unwrap();
                assert_eq!(got, expected);
                assert_eq!(&writers, sent.writers());
            }
        }
    }
}

fn alter_outcome(path: impl AsRef<std::path::Path>, change: impl FnOnce(&mut Value)) {
    let db = rusqlite::Connection::open(path).unwrap();
    db.create_scalar_function(
        "urbudget_storage_protocol",
        0,
        rusqlite::functions::FunctionFlags::SQLITE_UTF8,
        |_| Ok(14),
    )
    .unwrap();
    let bytes: Vec<u8> = db
        .query_row("SELECT body FROM sync_authored", [], |r| r.get(0))
        .unwrap();
    let mut row: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(row["outcome"].is_object());
    change(&mut row);
    let data = serde_json::to_vec(&row).unwrap();
    assert_eq!(
        db.execute("UPDATE sync_authored SET body=?1", [&data])
            .unwrap(),
        1
    );
}

#[test]
fn damaged_or_newer_results_never_get_silently_replayed_or_discarded() {
    for (key, replacement, prefix) in [
        ("version", json!(2), "UPDATE_REQUIRED:"),
        ("parent", json!("wrong"), "RECOVERY_REQUIRED:"),
    ] {
        let (folder, mut rt) = bound();
        edit(
            &mut rt,
            "saveTransaction",
            json!({"transaction":{"id":"tx-000001","memo":"pending"},"removeFields":[]}),
        );
        let path = rt.db.store().unwrap().status().unwrap().database_path;
        drop(rt);
        alter_outcome(&path, |row| row["outcome"][key] = replacement);
        let rt = Runtime::new(folder.path()).unwrap();
        rt.call("load_budget", json!({})).unwrap();
        let s = rt.db.store().unwrap();
        let error = s.ordered_publication().unwrap_err();
        assert!(error.starts_with(prefix), "{error}");
        assert!(s.has_pending_edits().unwrap());
    }
}
