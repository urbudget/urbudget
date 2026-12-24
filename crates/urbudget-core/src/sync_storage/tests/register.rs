use super::*;
use crate::{store::RegisterParent, test_support::purchase};
use serde_json::Value;

fn upsert(id: &str, memo: &str) -> Value {
    let mut row = purchase();
    row.id = id.to_owned();
    row.memo = memo.to_owned();
    json!([{"id":format!("add-{id}"),"groups":[{"writes":[format!("transactions/{id}")],
        "structural":{"transactions":{"upsert":[row]}},"accounts":{},"categories":{},"transactions":{},"extras":{}}]}])
}

fn memo(id: &str, text: &str) -> Value {
    json!([{"id":id,"groups":[{"writes":["transactions/tx/memo"],"structural":{},"accounts":{},
        "categories":{},"transactions":{"tx":{"memo":{"set":text}}},"extras":{}}]}])
}

fn ready(s: &mut Store, to: &str) -> RegisterParent {
    s.saved_light().unwrap();
    s.register_parent(&identity(), to, None).unwrap().unwrap()
}

#[test]
fn one_commit_matches_full_replay_even_with_equal_decisions_and_replacements() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file");
    let mut s = Store::open(&path).unwrap();
    let original = bound(&mut s);
    let mut expected = original.base;
    let mut writers = Writers::new();
    for (version, pages) in [
        (
            "4",
            vec![upsert("tx", ""), upsert("z", "a"), memo("first", "b")],
        ),
        ("5", vec![memo("same", "b")]),
        ("7", vec![upsert("a", "x"), upsert("tx", "replacement")]),
        ("8", vec![memo("last", "final")]),
    ] {
        let parent = ready(&mut s, version);
        let revision = s.status().unwrap().revision;
        for page in &pages {
            (expected, writers) = Store::install_page(expected, page.clone(), writers).unwrap();
        }
        assert!(s.receive_register(&parent, version, pages).unwrap());
        assert!(!s.receive_register(&parent, version, vec![]).unwrap());
        assert_eq!(s.status().unwrap().revision, revision + 1);
        assert_eq!(s.saved_light().unwrap().0, &expected);
        assert!(!s.sync_dirty().unwrap());
        assert_eq!(
            Store::sync_probe(&path).unwrap(),
            SyncProbe::Clean(identity(), version.into())
        );
        let binding = s.sync_binding().unwrap().unwrap();
        assert_eq!(binding.base, expected);
        assert_eq!(binding.writers.confirmed, writers);
    }
    drop(s);
    let mut s = Store::open(&path).unwrap();
    assert_eq!(s.saved_light().unwrap().0, &expected);
    assert_eq!(checkpoint_header(&s.connection).unwrap().unwrap().1, "1");
    let legacy = s
        .connection
        .execute(
            "INSERT INTO sync_authored VALUES(300,?1)",
            [b"{}".as_slice()],
        )
        .unwrap_err();
    assert!(legacy.to_string().contains("Sync this budget"));
    expected.name = "Offline".into();
    save(&mut s, &expected);
    assert!(suffix::tip(&s.connection).unwrap().is_none());
    assert_eq!(
        s.sync_binding().unwrap().unwrap().writers.confirmed,
        writers
    );
    assert_eq!(checkpoint_header(&s.connection).unwrap().unwrap().1, "8");
    assert!(s.has_pending_edits().unwrap());
}

#[test]
fn no_partial_page_on_bad_evidence_or_failure_after_row_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(&dir.path().join("file")).unwrap();
    let original = bound(&mut s);
    s.connection.execute_batch("CREATE TRIGGER fail_commit BEFORE INSERT ON sync_received BEGIN SELECT RAISE(ABORT,'injected failure'); END;").unwrap();
    let parent = ready(&mut s, "3");
    let mut bad = memo("second", "not-owned");
    bad[0]["groups"][0]["writes"] = json!([]);
    assert!(s
        .receive_register(&parent, "3", vec![upsert("tx", ""), bad])
        .is_err());
    assert!(s
        .receive_register(&parent, "3", vec![upsert("tx", "")])
        .is_err());
    let mut reorder = upsert("tx", "");
    reorder[0]["groups"][0]["structural"]["transactions"]["order"] = json!(["tx"]);
    assert!(!s.receive_register(&parent, "2", vec![reorder]).unwrap());
    let error = s
        .receive_register(&parent, "3", vec![upsert("tx", ""), memo("second", "test")])
        .unwrap_err();
    assert!(error.contains("injected failure"));
    assert_eq!(s.sync_binding().unwrap().unwrap(), original);
    assert_eq!(s.saved_light().unwrap().0, &original.base);
    assert_eq!(s.load().unwrap().budget, original.base);
    assert!(!s.sync_dirty().unwrap());
}

#[test]
fn same_connection_aba_and_foreign_commits_invalidate_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file");
    let mut s = Store::open(&path).unwrap();
    bound(&mut s);
    let parent = ready(&mut s, "2");
    s.set_sync_blocked(true).unwrap();
    s.set_sync_blocked(false).unwrap();
    assert!(!s
        .receive_register(&parent, "2", vec![upsert("tx", "")])
        .unwrap());
    let parent = ready(&mut s, "2");
    let peer = Store::open(&path).unwrap();
    // SQLite may omit an update that leaves every page unchanged.
    peer.set_sync_blocked(true).unwrap();
    peer.set_sync_blocked(false).unwrap();
    assert!(!s
        .receive_register(&parent, "2", vec![upsert("tx", "")])
        .unwrap());
    assert!(s.saved_light().unwrap().0.transactions.is_empty());
}

#[test]
fn viewer_keeps_personal_fields_and_writer_even_when_shared_row_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let _key = signed_in(dir.path(), "account-a");
    let path = dir.path().join("file");
    let mut s = Store::open(&path).unwrap();
    let mut budget = sample();
    let mut tx = purchase();
    tx.extra.insert("source".into(), json!("private"));
    budget.transactions.push(tx);
    let status = save(&mut s, &budget);
    let mut own = OwnRecord::default();
    own.stamp = 4;
    own.known = own.view.personal(&budget);
    let mut binding = Binding {
        base: budget,
        identity: identity(),
        remote_version: "1".into(),
        acknowledged_local_revision: status.revision,
        writers: Default::default(),
    };
    binding
        .writers
        .confirmed
        .insert("transactions/tx/source".into(), "mine".into());
    s.bind_sync(&binding).unwrap();
    s.set_resource_access("account-a", "g", 1, "viewer")
        .unwrap();
    s.set_own_record(&own).unwrap();
    s.saved_light().unwrap();
    assert!(s
        .register_parent(&identity(), "2", Some(5))
        .unwrap()
        .is_none());
    let parent = s
        .register_parent(&identity(), "2", Some(4))
        .unwrap()
        .unwrap();
    assert!(s
        .receive_register(&parent, "2", vec![upsert("tx", "shared")])
        .unwrap());
    let result = s.sync_binding().unwrap().unwrap();
    assert_eq!(result.base.transactions[0].extra["source"], "private");
    assert_eq!(result.base.transactions[0].memo, "shared");
    assert_eq!(result.writers.confirmed["transactions/tx/source"], "mine");
    assert_eq!(result.writers.confirmed["transactions/tx"], "add-tx");
    assert_eq!(s.saved_light().unwrap().0, &result.base);
}

#[test]
fn bounded_suffix_falls_back_and_broken_ancestry_never_reports_clean() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file");
    let mut s = Store::open(&path).unwrap();
    bound(&mut s);
    for n in 2..=33 {
        let target = n.to_string();
        let parent = ready(&mut s, &target);
        assert_eq!(
            s.receive_register(&parent, &target, vec![upsert("tx", &target)])
                .unwrap(),
            n <= 32
        );
    }
    assert_eq!(s.sync_binding().unwrap().unwrap().remote_version, "32");
    s.connection
        .execute("DELETE FROM sync_received WHERE version='20'", [])
        .unwrap();
    assert!(s.sync_binding().is_err());
    assert!(Store::sync_probe(&path).is_err());
}
