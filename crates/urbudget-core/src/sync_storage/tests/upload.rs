mod comparison;
use super::*;
use crate::test_support::purchase;
use serde_json::Value;

fn edit(s: &mut Store, text: &str) {
    let steps = json!([{"method":"saveTransaction","params":{
        "transaction":{"id":"tx","memo":text},"removeFields":[]}}]);
    s.edit_steps(
        &s.status().unwrap().token,
        serde_json::from_value(steps).unwrap(),
        "2026-10",
        Some("2026-10"),
        None,
    )
    .unwrap();
}

fn fixture(rows: usize) -> (tempfile::TempDir, Store) {
    let (dir, mut s) = clean(rows, |_| {});
    edit(&mut s, "frozen");
    (dir, s)
}

fn clean(rows: usize, customize: impl FnOnce(&mut Writers)) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    let mut base = sample();
    let mut writers = Writers::new();
    for n in 0..rows {
        let mut row = purchase();
        if n != 0 {
            row.id = format!("untouched-{n}");
        }
        writers.insert(format!("transactions/{}/memo", row.id), "prior".into());
        base.transactions.push(row);
    }
    customize(&mut writers);
    let status = save(&mut s, &base);
    let binding = Binding {
        identity: identity(),
        remote_version: "1".into(),
        acknowledged_local_revision: status.revision,
        base,
        writers: WriterState {
            confirmed: writers,
            gap: None,
        },
    };
    s.bind_sync(&binding).unwrap();
    (dir, s)
}

fn freeze(s: &mut Store, delta: bool) -> Result<UploadIntent> {
    let binding = s.sync_binding()?.unwrap();
    let status = s.status()?;
    let (cut, actions) = s.publication_prefix(&status, &binding.base)?;
    let id = actions[0]["actionId"].clone();
    let publication = Store::resolve_upload(&binding, actions, delta)?;
    let writer = if delta { "effects-1" } else { "effects-base-1" };
    assert_eq!(publication.page().is_some(), delta);
    s.prepare_publication(
        UploadIntent {
            operation_id: "op".into(),
            identity: identity(),
            expected_version: binding.remote_version.clone(),
            local_revision: cut,
            candidate: publication,
            manifest: json!({"editIds":[id],"editProofs":["proof"],
            "payload":{"context":{"writer":writer}}}),
            payload: vec![23, 19, 44],
            metadata: "sealed".into(),
            digest: "digest".into(),
        },
        &status.token,
    )
}

fn accepted(intent: &UploadIntent) -> Value {
    json!({"outcome":"accepted","editProofs":["proof"],
        "edits":[{"id":intent.manifest["editIds"][0],"ordinal":0}]})
}
fn accept(s: &mut Store, receipt: &Value) -> Result<()> {
    s.acknowledge_upload("op", "digest", Some("2"), receipt)
}
fn bytes(s: &Store) -> (i64, i64) {
    s.connection.query_row("SELECT length(data),length(body) FROM sync_upload_v2 JOIN sync_execution USING(operation_id)",[], |r|Ok((r.get(0)?,r.get(1)?))).unwrap()
}

#[test]
fn legacy_assignment_order_changes_require_the_full_candidate() {
    let (_dir, mut s) = fixture(2);
    let mut parent = s.sync_binding().unwrap().unwrap();
    let mut intent = freeze(&mut s, true).unwrap();
    let assignment = |month: &str| crate::domain::Assignment {
        month: month.into(),
        category_id: "food".into(),
        amount: 25,
        extra: Default::default(),
    };
    parent.base.assignments = vec![assignment("2026-11"), assignment("2026-10")];
    intent.candidate.assignments = parent.base.assignments.clone();
    assert!(journal::eligible(&intent, &parent));
    intent.candidate.assignments.reverse();
    assert!(!journal::eligible(&intent, &parent));
    parent.base.assignments.reverse();
    intent.candidate.assignments[0].amount += 1;
    assert!(journal::eligible(&intent, &parent));
    intent.candidate.assignments.reverse();
    assert!(!journal::eligible(&intent, &parent));
}

#[test]
fn journal_storage_scales_with_edits_instead_of_rows_and_writers() {
    fn cost(rows: usize) -> i64 {
        let (_dir, mut s) = fixture(rows);
        let frozen = freeze(&mut s, true).unwrap();
        let (request, proof) = bytes(&s);
        let raw: String = s
            .connection
            .query_row("SELECT data FROM sync_upload_v2", [], |r| r.get(0))
            .unwrap();
        assert!(serde_json::from_str::<UploadIntent>(&raw).is_err());
        assert!(!raw.contains("untouched-"));
        assert_eq!(s.pending_upload().unwrap(), Some(frozen.clone()));
        assert_eq!(s.pending_request().unwrap(), Some(frozen.into_request()));
        eprintln!("{rows} rows: {request} request + {proof} journal bytes");
        request + proof
    }
    let small = cost(5);
    assert!(cost(5000) <= small + 128);
}

#[test]
fn receipt_after_reopen_advances_only_the_frozen_prefix() {
    let (dir, mut s) = fixture(8);
    let frozen = freeze(&mut s, true).unwrap();
    let receipt = accepted(&frozen);
    let saved = bytes(&s);
    assert_eq!(freeze(&mut s, true).unwrap(), frozen);
    let token = s.status().unwrap().token;
    s.prepare_upload(&frozen, &token).unwrap();
    let mut changed = frozen.clone();
    changed.payload.push(7);
    assert!(s.prepare_upload(&changed, &token).is_err());
    assert_eq!(s.pending_upload().unwrap(), Some(frozen.clone()));
    edit(&mut s, "later");
    assert_eq!(bytes(&s), saved);
    drop(s);
    let path = dir.path().join("budget.db");
    let mut s = Store::open(&path).unwrap();
    assert_eq!(s.pending_upload().unwrap(), Some(frozen.clone()));
    assert_ne!(s.saved_light().unwrap().0, &frozen.candidate);
    let mut wrong = receipt.clone();
    wrong["editProofs"] = json!(["wrong"]);
    assert!(accept(&mut s, &wrong).is_err());
    s.connection.execute_batch("CREATE TRIGGER crash BEFORE UPDATE OF state ON sync_upload_v2 BEGIN SELECT RAISE(ABORT,'receipt crash'); END;").unwrap();
    assert!(accept(&mut s, &receipt)
        .unwrap_err()
        .contains("receipt crash"));
    drop(s);
    let mut s = Store::open(&path).unwrap();
    assert_eq!(s.pending_upload().unwrap(), Some(frozen.clone()));
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        2
    );
    assert_eq!(s.sync_binding().unwrap().unwrap().remote_version, "1");
    s.connection.execute_batch("DROP TRIGGER crash").unwrap();
    accept(&mut s, &receipt).unwrap();
    drop(s);
    let mut s = Store::open(&path).unwrap();
    accept(&mut s, &receipt).unwrap();
    assert!(accept(&mut s, &wrong).is_err());
    let binding = s.sync_binding().unwrap().unwrap();
    assert_eq!(binding.base, frozen.candidate);
    assert_eq!(
        binding.writers.confirmed["transactions/untouched-1/memo"],
        "prior"
    );
    assert_eq!(
        binding.writers.confirmed["transactions/tx/memo"],
        frozen.manifest["editIds"][0]
    );
    assert_eq!(binding.acknowledged_local_revision, frozen.local_revision);
    assert_eq!(s.saved_light().unwrap().0.transactions[0].memo, "later");
    assert!(s.sync_dirty().unwrap());
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        1
    );
    s.forget_completed_upload("op").unwrap();
}

#[test]
fn incompatible_or_damaged_records_cannot_publish_or_acknowledge() {
    for damage in [
        "UPDATE sync_execution SET body=x'00'",
        "DELETE FROM sync_execution",
        "UPDATE sync_upload_v2 SET data=json_set(data,'$.candidate','future version')",
        "UPDATE sync_upload_v2 SET data=json_set(data,'$.payload[0]',7)",
        "UPDATE sync_binding_v2 SET data=json_set(data,'$.base.name','other')",
        "UPDATE sync_authored SET body=CAST(CAST(body AS TEXT)||' ' AS BLOB)",
    ] {
        let (dir, mut s) = fixture(3);
        let frozen = freeze(&mut s, true).unwrap();
        s.connection.execute_batch(damage).unwrap();
        assert!(s.pending_request().is_err(), "{damage}");
        assert!(s.pending_upload().is_err(), "{damage}");
        assert!(accept(&mut s, &accepted(&frozen)).is_err(), "{damage}");
        assert!(expand_prepared_upload(&dir.path().join("budget.db")).is_err());
        assert!(s.has_pending_edits().unwrap());
        assert!(s.sync_dirty().unwrap());
    }
}

#[test]
fn failed_freeze_and_failed_downgrade_leave_the_existing_state_usable() {
    let (dir, mut s) = fixture(4);
    let path = dir.path().join("budget.db");
    s.connection.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON sync_execution BEGIN SELECT RAISE(ABORT,'freeze crash'); END;").unwrap();
    assert!(freeze(&mut s, true).unwrap_err().contains("freeze crash"));
    assert!(s.pending_request().unwrap().is_none());
    assert!(s.has_pending_edits().unwrap());
    s.connection.execute_batch("DROP TRIGGER fail").unwrap();
    let frozen = freeze(&mut s, true).unwrap();
    let size = bytes(&s);
    s.connection.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON sync_upload_v2 BEGIN SELECT RAISE(ABORT,'downgrade crash'); END;").unwrap();
    drop(s);
    let error = expand_prepared_upload(&path).unwrap_err();
    assert!(error.contains("downgrade crash"), "{error}");
    let s = Store::open(&path).unwrap();
    assert_eq!(bytes(&s), size);
    assert_eq!(s.pending_upload().unwrap(), Some(frozen.clone()));
    s.connection.execute_batch("DROP TRIGGER fail").unwrap();
    drop(s);
    assert!(expand_prepared_upload(&path).unwrap());
    assert!(!expand_prepared_upload(&path).unwrap());
    let mut s = Store::open(&path).unwrap();
    let raw: String = s
        .connection
        .query_row("SELECT data FROM sync_upload_v2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(serde_json::from_str::<UploadIntent>(&raw).unwrap(), frozen);
    accept(&mut s, &accepted(&frozen)).unwrap();
    assert_eq!(s.sync_binding().unwrap().unwrap().base, frozen.candidate);
}

#[test]
fn rejection_keeps_the_edits_and_checkpoint_candidates_stay_legacy_readable() {
    let (_dir, mut s) = fixture(8);
    let original = s.sync_binding().unwrap();
    let first = freeze(&mut s, true).unwrap();
    s.acknowledge_upload("op", "digest", None, &json!({"outcome":"rejected"}))
        .unwrap();
    assert_eq!(s.sync_binding().unwrap(), original);
    assert!(s.has_pending_edits().unwrap());
    assert!(s.pending_request().unwrap().is_none());
    s.forget_completed_upload("op").unwrap();
    let next = freeze(&mut s, false).unwrap();
    assert_eq!(first.candidate, next.candidate);
    let raw: String = s
        .connection
        .query_row("SELECT data FROM sync_upload_v2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(serde_json::from_str::<UploadIntent>(&raw).unwrap(), next);
}

#[test]
fn non_adjacent_receipt_preserves_original_parent_and_gap_evidence() {
    let (_dir, mut s) = fixture(4);
    let original = s.sync_binding().unwrap().unwrap();
    let frozen = freeze(&mut s, true).unwrap();
    s.acknowledge_upload("op", "digest", Some("3"), &accepted(&frozen))
        .unwrap();
    let binding = s.sync_binding().unwrap().unwrap();
    assert_eq!(binding.base, original.base);
    assert_eq!(binding.writers.confirmed, original.writers.confirmed);
    let gap = binding.writers.gap.unwrap();
    assert_eq!(gap["transactions/tx/memo"], frozen.manifest["editIds"][0]);
    assert_eq!(gap["transactions/untouched-1/memo"], "prior");
    assert!(s.sync_dirty().unwrap());
}
