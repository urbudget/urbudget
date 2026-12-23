use super::*;
use crate::test_support::sync_metrics;

fn compare(s: &mut Store) -> Result<bool> {
    let parent = s.sync_binding()?.unwrap();
    let hint = s
        .publication_hint(&identity(), &parent.remote_version, None)?
        .unwrap();
    let status = s.status()?;
    let (cut, actions) = s.publication_prefix(&status, &parent.base)?;
    let publication = Store::resolve_upload(&parent, actions, true)?;
    Ok(s.compare_private_memo(&hint, cut, &publication, true)?
        .is_some())
}

#[test]
fn a_b_a_and_equal_writes_keep_exact_writers_across_crash_and_retry() {
    let (dir, mut s) = clean(9, |writers| {
        for path in [
            "transactions",
            "transactions/tx",
            "transactions/tx/memo/nested",
        ] {
            writers.insert(path.into(), "ancestor".into());
        }
    });
    sync_metrics::start(|| 0);
    let mut previous = String::new();
    for (n, text) in ["A", "B", "A", "A"].into_iter().enumerate() {
        edit(&mut s, text);
        assert!(compare(&mut s).unwrap());
        let intent = freeze(&mut s, true).unwrap();
        let id = intent.manifest["editIds"][0].as_str().unwrap();
        assert_ne!(id, previous);
        previous = id.into();
        assert!(s
            .publication_hint(&identity(), &intent.expected_version, None)
            .unwrap()
            .is_none());
        drop(s);
        s = Store::open(&dir.path().join("budget.db")).unwrap();
        assert_eq!(s.pending_upload().unwrap().unwrap(), intent);
        let version = (n + 2).to_string();
        for _ in 0..2 {
            s.acknowledge_upload("op", "digest", Some(&version), &accepted(&intent))
                .unwrap();
        }
        s.forget_completed_upload("op").unwrap();
        let binding = s.sync_binding().unwrap().unwrap();
        assert_eq!(binding.base.transactions[0].memo, text);
        let owners = &binding.writers.confirmed;
        assert_eq!(owners["transactions/tx/memo"], id);
        assert_eq!(owners["transactions/tx"], "ancestor");
        assert!(!owners.contains_key("transactions/tx/memo/nested"));
        assert_eq!(owners["transactions/untouched-8/memo"], "prior");
    }
    let report = sync_metrics::finish();
    assert_eq!(report["compared"].calls, 4);
    assert_eq!(report["writer_dependencies"].units, 4 + 3 + 3 + 3);
}

#[test]
fn a_later_equal_write_protects_the_memo_from_undo() {
    let (_dir, mut s) = clean(1, |_| {});
    let steps = json!([{"method":"saveTransaction","params":{"transaction":{"id":"tx","memo":"mine"},"removeFields":[]}}]);
    let (original, _) = s
        .edit_steps(
            &s.status().unwrap().token,
            serde_json::from_value(steps).unwrap(),
            "2026-10",
            None,
            None,
        )
        .unwrap();
    assert!(compare(&mut s).unwrap());
    let intent = freeze(&mut s, true).unwrap();
    accept(&mut s, &accepted(&intent)).unwrap();
    s.forget_completed_upload("op").unwrap();
    s.saved_light().unwrap();
    let parent = s.register_parent(&identity(), "3", None).unwrap().unwrap();
    let page = json!([{"id":"later","groups":[{"writes":["transactions/tx/memo"],"structural":{},"accounts":{},
        "categories":{},"transactions":{"tx":{"memo":{"set":"mine"}}},"extras":{}}]}]);
    assert!(s.receive_register(&parent, "3", vec![page]).unwrap());
    let token = s.status().unwrap().token;
    let undo = s.history_step(&token, original.inverse, original.status.revision, false);
    assert_eq!(s.saved_light().unwrap().0.transactions[0].memo, "mine");
    assert_eq!(
        s.sync_binding().unwrap().unwrap().writers.confirmed["transactions/tx/memo"],
        "later"
    );
    undo.unwrap();
    assert!(!compare(&mut s).unwrap());
}

#[test]
fn changed_input_is_an_error_even_when_values_have_returned() {
    for external in [false, true] {
        let (dir, mut s) = fixture(2);
        let hint = s.publication_hint(&identity(), "1", None).unwrap().unwrap();
        let mut parent = s.sync_binding().unwrap().unwrap();
        let status = s.status().unwrap();
        let (cut, actions) = s.publication_prefix(&status, &parent.base).unwrap();
        parent
            .writers
            .confirmed
            .insert("transactions/tx/memo".into(), "stale".into());
        let stale = Store::resolve_upload(&parent, actions.clone(), true).unwrap();
        assert!(s.compare_private_memo(&hint, cut, &stale, true).is_err());
        let parent = s.sync_binding().unwrap().unwrap();
        let reference = Store::resolve_upload(&parent, actions, true).unwrap();
        let peer = external.then(|| Store::open(&dir.path().join("budget.db")).unwrap());
        let writer = peer.as_ref().unwrap_or(&s);
        writer.set_sync_blocked(true).unwrap();
        writer.set_sync_blocked(false).unwrap();
        assert!(s
            .compare_private_memo(&hint, cut, &reference, true)
            .is_err());
        assert!(compare(&mut s).unwrap());
        assert!(s.pending_request().unwrap().is_none());
    }
}

#[test]
fn unsupported_operations_are_counted_and_over_limit_text_is_never_frozen() {
    sync_metrics::start(|| 0);
    let (_d, mut s) = clean(1, |w| {
        w.insert("transactions/tx/~generation".into(), "recreated".into());
    });
    edit(&mut s, "memo");
    assert!(!compare(&mut s).unwrap());
    let (_d, mut s) = fixture(1);
    edit(&mut s, "next");
    assert!(!compare(&mut s).unwrap());
    let (_d, mut s) = clean(1, |_| {});
    let status = s.status().unwrap();
    let steps = json!([{"method":"saveTransaction","params":{"transaction":{"id":"tx","memo":"m".repeat(5001)},"removeFields":[]}}]);
    assert!(s
        .edit_steps(
            &status.token,
            serde_json::from_value(steps).unwrap(),
            "2026-10",
            None,
            None
        )
        .is_err());
    assert_eq!(status.token, s.status().unwrap().token);
    assert!(s.pending_request().unwrap().is_none());
    edit(&mut s, &"m".repeat(5000));
    assert!(compare(&mut s).unwrap());
    let mut parent = s.sync_binding().unwrap().unwrap();
    parent.base.transactions.clear();
    write_binding(&s.connection, &parent).unwrap();
    assert!(!compare(&mut s).unwrap());
    let report = sync_metrics::finish();
    for key in ["skip_operation", "skip_batch", "skip_missing", "compared"] {
        assert_eq!(report[key].calls, 1);
    }
}

#[test]
fn legacy_guards_drafts_and_unresolved_requests_cannot_enter_comparison() {
    for kind in ["legacy", "guard", "draft", "prepared"] {
        let (_dir, mut s) = fixture(2);
        if matches!(kind, "legacy" | "guard") {
            let bytes: Vec<u8> = s
                .connection
                .query_row("SELECT body FROM sync_authored", [], |r| r.get(0))
                .unwrap();
            let mut body: Value = serde_json::from_slice(&bytes).unwrap();
            // Neither an older writer nor a guarded edit records a result.
            // Leaving the original digest here simulates a damaged record.
            body.as_object_mut().unwrap().remove("outcome");
            if kind == "guard" {
                body["action"]["requires"] = json!({"transactions/tx/memo":"prior"});
            } else {
                body["action"]["version"] = json!(5);
                body["action"].as_object_mut().unwrap().remove("lifetimes");
            }
            s.connection
                .execute(
                    "UPDATE sync_authored SET body=?1",
                    [serde_json::to_vec(&body).unwrap()],
                )
                .unwrap();
        }
        let parent = s.sync_binding().unwrap().unwrap();
        let status = s.status().unwrap();
        if kind == "legacy" {
            assert!(s.publication_prefix(&status, &parent.base).unwrap_err().contains("UPDATE_REQUIRED"));
            continue;
        }
        let (cut, actions) = s.publication_prefix(&status, &parent.base).unwrap();
        let publication = Store::resolve_upload(&parent, actions, true).unwrap();
        let hint = s.publication_hint(&identity(), "1", None).unwrap().unwrap();
        if kind == "draft" {
            s.checkpoint_editor(&EditorCheckpoint {
                editor_id: "editor".into(),
                epoch: "a".into(),
                process_owner: String::new(),
                target: json!({}),
                baseline: json!({}),
                draft: json!({}),
            })
            .unwrap();
        }
        if kind == "prepared" {
            freeze(&mut s, true).unwrap();
        }
        let before = s.pending_request().unwrap();
        assert!(s
            .compare_private_memo(&hint, cut, &publication, true)
            .unwrap()
            .is_none());
        assert_eq!(s.pending_request().unwrap(), before);
    }
}

#[test]
fn switching_direction_after_acknowledgement_reuses_only_the_live_totals() {
    // Establish a real cache via the author and receipt path without
    // initializing any internal fields directly.
    let (_dir, mut s) = clean(500, |_| {});
    edit(&mut s, "outgoing");
    let intent = freeze(&mut s, true).unwrap();
    accept(&mut s, &accepted(&intent)).unwrap();
    s.forget_completed_upload("op").unwrap();
    let parent = s.register_parent(&identity(), "3", None).unwrap().unwrap();
    let page = json!([{"id":"reply","groups":[{"writes":["transactions/tx/memo"],"structural":{},"accounts":{},
        "categories":{},"transactions":{"tx":{"memo":{"set":"reply"}}},"extras":{}}]}]);
    assert!(s.receive_register(&parent, "3", vec![page]).unwrap());
    sync_metrics::start(|| 0);
    edit(&mut s, "outgoing again");
    let report = sync_metrics::finish();
    assert!(!report.contains_key("totals"));
    assert_eq!(report["suffix_compaction"].calls, 1);
    assert_eq!(
        s.sync_binding().unwrap().unwrap().base.transactions[0].memo,
        "reply"
    );
    assert!(compare(&mut s).unwrap());
}
