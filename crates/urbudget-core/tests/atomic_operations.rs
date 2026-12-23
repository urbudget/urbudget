//! Two independent native writers, actual local commits and simulated ordered server receipts.
use serde_json::json;
use urbudget_core::{
    domain::Budget,
    store::Store,
    sync_storage::{Binding, RemoteIdentity, UploadIntent},
};

fn fixture() -> (tempfile::TempDir, Store, Binding) {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    let b:Budget=serde_json::from_value(json!({
        "name":"Home","currency":"USD","schemaVersion":3,
        "accounts":(["cash","card"].map(|id| json!({
            "id":id, "name":id, "kind":"cash", "openingBalance":0,"archived":false
        }))),
        "assignments":[], "categories":[{"id":"travel","name":"Travel","group":"Life","target":0},{"id":"food","name":"Food","group":"Living","target":0}],
        "transactions":[{"id":"t","date":"2026-10-12","accountId":"cash","amount":-100,
            "payee":"Shop","memo":"","status":"uncleared",
            "splits":[{"amount":-60,"categoryId":"food","legId":"lg-first"},{"amount":-40,"categoryId":"food","legId":"lg-second"}]}]
    })).unwrap();
    let base = save(&mut s, &b);
    let binding = Binding {
        base,
        identity: RemoteIdentity {
            account_id: "me".into(),
            key_generation: "1".into(),
            catalog_epoch: "epoch".into(),
            budget_id: "house".into(),
            incarnation: "one".into(),
        },
        remote_version: "1".into(),
        writers: Default::default(),
        acknowledged_local_revision: s.status().unwrap().revision,
    };
    s.bind_sync(&binding).unwrap();
    (dir, s, binding)
}
fn save(s: &mut Store, b: &Budget) -> Budget {
    let token = s.status().unwrap().token;
    s.save(b, &token).unwrap();
    s.saved().unwrap().0
}
fn prepare_page(
    s: &mut Store,
    b: &Binding,
    checkpoint: bool,
) -> (serde_json::Value, serde_json::Value) {
    let (saved, status) = s.saved().unwrap();
    let (cut, actions) = s
        .publication_prefix(&status, &b.base)
        .unwrap();
    let ids: Vec<_> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["actionId"].clone())
        .collect();
    let edits: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(ordinal, id)| json!({"id":id, "ordinal":ordinal}))
        .collect();
    let candidate = Store::apply_tracked(
        b.base.clone(),
        actions.clone(),
        &mut b.writers.confirmed.clone(),
    )
    .unwrap();
    if cut == status.revision {
        assert_eq!(candidate, saved);
    }
    let writer = if checkpoint { "effects-base-1" } else { "effects-1" };
    // receive_verified may have advanced the local acknowledgement or rebased
    // history. Freeze against exactly the durable binding, like the sender.
    let current=s.sync_binding().unwrap().unwrap();
    assert_eq!(current.identity,b.identity);
    assert_eq!(current.remote_version,b.remote_version);
    assert_eq!(current.base,b.base);
    let execution=Store::resolve_upload(&current,actions.clone(),!checkpoint).unwrap();
    assert_eq!(execution.budget(),&candidate);
    if let Some(page)=execution.page() {
        let (installed,actual)=Store::install_page(b.base.clone(),page.clone(),current.writers.confirmed.clone()).unwrap();
        assert_eq!(installed,candidate);
        assert_eq!(&actual,execution.writers());
    } else { assert!(checkpoint); }
    s.prepare_publication(UploadIntent {
        operation_id:format!("page-{}",b.remote_version), identity:b.identity.clone(),expected_version:b.remote_version.clone(),
        local_revision:cut, candidate: execution, manifest:json!({"kind":"update","editIds":ids,"payload":{"context":{"writer":writer}}}),
        payload:vec![42],metadata:"sealed".into(),digest:"immutable".into(),
    },&status.token).unwrap();
    (actions, json!({"edits":edits}))
}

fn receive_and_ack(
    s: &mut Store,
    parent: &Budget,
    writers: &urbudget_core::sync_storage::Writers,
    version: u32,
) -> Budget {
    let (local, ss) = s.saved().unwrap();
    let mut binding = s.sync_binding().unwrap().unwrap();
    let projected = s
        .project_pending(
            &ss.token,
            Some(&binding.base),
            &local,
            parent,
            Some(writers.clone()),
            &[],
        )
        .unwrap();
    binding.base = parent.clone();
    binding.remote_version = version.to_string();
    binding.writers.confirmed = writers.clone();
    s.receive_verified(&projected.budget, &ss.token, &binding, &[], true, &[])
        .unwrap();
    let (_, receipt) = prepare_page(s, &binding, false);
    s.acknowledge_upload(
        &format!("page-{version}"),
        "immutable",
        Some(&(version + 1).to_string()),
        &receipt,
    )
    .unwrap();
    assert!(!s.sync_dirty().unwrap());
    assert!(!s.has_pending_edits().unwrap());
    let result = s.sync_binding().unwrap().unwrap().base;
    assert_eq!(result, s.saved().unwrap().0);
    result
}
#[test]
fn a_successful_explicit_write_owns_the_field_even_if_the_value_already_matches() {
    for clear in [false, true] {
        for payee in [false, true] {
            let (_da, mut a, ba) = fixture();
            let (_db, mut b, _) = fixture();

            let do_edit = |s: &mut Store, extra: bool| {
                let mut row = json!({"id":"t"});
                if clear {
                    row["status"] = json!("cleared")
                } else {
                    row["memo"] = json!("shared")
                }
                if extra {
                    row["payee"] = json!("different")
                }
                let step = if clear && !extra {
                    json!({"method":"workflow","params":{"action":{"type":"bulk","operation":"status","value":"cleared","ids":["t"]}}})
                } else {
                    json!({"method":"saveTransaction","params":{"transaction":row,"removeFields":[]}})
                };
                let token = s.status().unwrap().token;
                s.edit_steps(
                    &token,
                    vec![serde_json::from_value(step).unwrap()],
                    "2026-10",
                    Some("2026-10"),
                    None,
                )
                .unwrap()
                .0
            };
            let inverse = do_edit(&mut a, false).inverse;
            do_edit(&mut b, payee);
            let rev = a.status().unwrap().revision;
            let (ap, ok) = prepare_page(&mut a, &ba, false);
            a.acknowledge_upload("page-1", "immutable", Some("2"), &ok)
                .unwrap();

            a.history_patch(&a.status().unwrap().token, inverse, Some(rev))
                .unwrap();
            let mut writers = Default::default();
            let after_a = Store::apply_tracked(ba.base.clone(), ap, &mut writers).unwrap();
            let bp = b.ordered_publication().unwrap();
            let (local, ss) = b.saved().unwrap();
            let reprojection = b
                .project_pending(
                    &ss.token,
                    Some(&ba.base),
                    &local,
                    &after_a,
                    Some(writers.clone()),
                    &[],
                )
                .unwrap();
            let mut head = ba.clone();
            head.base = after_a.clone();
            head.remote_version = "2".into();
            head.writers.confirmed = writers.clone();
            b.receive_verified(&reprojection.budget, &ss.token, &head, &[], true, &[])
                .unwrap();
            let (bpre, br) = prepare_page(&mut b, &head, false);
            assert_eq!(bpre, bp);
            b.acknowledge_upload("page-2", "immutable", Some("3"), &br)
                .unwrap();
            let after_b = Store::apply_tracked(after_a, bp.clone(), &mut writers).unwrap();
            assert_eq!(
                writers,
                b.sync_binding().unwrap().unwrap().writers.confirmed
            );
            let a_undo = a.ordered_publication().unwrap();
            let w = writers.clone();
            let end = Store::apply_tracked(after_b.clone(), a_undo, &mut writers).unwrap();
            assert_eq!(receive_and_ack(&mut a, &after_b, &w, 3), end);
            let field = if clear {
                "transactions/t/status"
            } else {
                "transactions/t/memo"
            };
            assert_eq!(
                w.get(field).unwrap(),
                bp[0]["actionId"].as_str().unwrap(),
                "{field} payee={payee}"
            );
            assert_eq!(
                end, after_b,
                "a late Undo cannot reverse a later explicit write"
            );
        }
    }
}

#[test]
fn an_inapplicable_assignment_cannot_suppress_a_memo_in_the_same_save() {
    for together in [true, false] {
        let (_da, mut a, ba) = fixture();
        let (_db, mut b, _) = fixture();
        let mut head = ba.base.clone();
        head.categories.retain(|c| c.id != "travel");
        save(&mut a, &head);
        let steps:Vec<urbudget_core::commands::Step>=serde_json::from_value(json!([
      {"method":"workflow","params":{"action":{"type":"assignAmount","categoryId":"travel","month":"2026-10","amount":150}}},
      {"method":"saveTransaction","params":{"removeFields":[],"transaction":{"id":"t","memo":"keep me"}}}
    ])).unwrap();
        for part in steps.chunks(if together { 2 } else { 1 }) {
            b.edit_steps(
                &b.status().unwrap().token,
                part.to_vec(),
                "2026-10",
                Some("2026-10"),
                None,
            )
            .unwrap();
        }
        let bp = b.ordered_publication().unwrap();
        let mut w = Default::default();
        let h = Store::apply_tracked(ba.base, a.ordered_publication().unwrap(), &mut w).unwrap();
        let parent_writers = w.clone();
        let end = Store::apply_tracked(h.clone(), bp.clone(), &mut w).unwrap();
        assert_eq!(bp.as_array().unwrap().len(), if together { 1 } else { 2 });
        assert!(end.assignments.is_empty());
        assert_eq!(end.transactions[0].memo, "keep me", "together={together}");
        assert_eq!(end.extra.get("moneyMoves"), h.extra.get("moneyMoves"));
        assert_eq!(receive_and_ack(&mut b, &h, &parent_writers, 2), end);
    }
}

fn commit(s: &mut Store, steps: serde_json::Value) {
    s.edit_steps(
        &s.status().unwrap().token,
        serde_json::from_value(steps).unwrap(),
        "2026-10",
        Some("2026-10"),
        None,
    )
    .unwrap();
}

#[test]
fn one_patch_with_a_retired_cell_and_an_independent_posting() {
    let (_d, mut s, b) = fixture();
    let mut row = b.base.transactions[0].clone();
    row.memo = "keep me".into();
    commit(
        &mut s,
        json!([{"patch":{
            "transactions":{"upsert":[row]},
            "assignments":{"upsert":[{"categoryId":"travel","month":"2026-10","amount":42}]}
        }}]),
    );
    let mut remote = b.base;
    remote.categories.retain(|c| c.id != "travel");
    let end = receive_and_ack(&mut s, &remote, &Default::default(), 2);
    assert_eq!(end.transactions[0].memo, "keep me");
    assert!(end.assignments.is_empty());
}

#[test]
fn structural_guard_cannot_erase_a_label_or_own_a_rejected_amount() {
    let (_d, mut s, b) = fixture();
    let mut local = b.base.transactions[0].clone();
    local.memo = "keep me".into();
    local.splits.remove(0);
    local.amount = -40;
    commit(
        &mut s,
        json!([{"method":"saveTransaction","params":{"transaction":local}}]),
    );
    let mut remote = b.base;
    remote.transactions[0].splits.pop();
    remote.transactions[0].amount = -60;
    let end = receive_and_ack(&mut s, &remote, &Default::default(), 2);
    assert_eq!(end.transactions[0].memo, "keep me");
    assert_eq!(end.transactions[0].amount, -60);
    let state = s.sync_binding().unwrap().unwrap().writers.confirmed;
    assert!(state.contains_key("transactions/t/memo"));
    assert!(!state.contains_key("transactions/t/amount"));
}

// 32 deterministic two-writer histories. The independent oracle is the
// last submitted value and ID for each key, irrespective of page boundaries.
#[test]
fn generated_histories_survive_retries_checkpoints_and_restarts() {
    for seed in 0..32 {
        let mut pages = vec![];
        let mut original = None;
        let mut expected = std::collections::BTreeMap::new();
        for n in 0..2 {
            let device = if seed & 1 == 0 { n } else { 1 - n };
            let (dir, mut s, b) = fixture();
            original = Some(b.base.clone());
            let memo = if seed & 2 == 0 {
                "same".to_owned()
            } else {
                format!("memo-{device}")
            };
            let other = if device == 0 && seed & 4 != 0 {
                ("status", "cleared".into())
            } else {
                ("payee", format!("shop-{device}"))
            };
            let mut changes = vec![("memo", memo), other];
            if seed & 8 != 0 {
                changes.reverse();
            }
            for part in changes.chunks(if seed & 16 == 0 { 1 } else { 2 }) {
                let steps:Vec<_>=part.iter().map(|(k,v)|json!({"method":"saveTransaction","params":{"transaction":{"id":"t",(*k):v},"removeFields":[]}})).collect();
                commit(&mut s, json!(steps));
                let journal = s.ordered_publication().unwrap();
                let save = journal.as_array().unwrap().last().unwrap();
                for (key, value) in part {
                    expected.insert(
                        *key,
                        (value.clone(), save["actionId"].as_str().unwrap().to_owned()),
                    );
                }
                pages.push(save.clone());
            }
            let (frozen, receipt) = prepare_page(&mut s, &b, seed % 3 == 0);
            let mut bad = receipt.clone();
            bad["edits"][0]["ordinal"] = json!(42);
            assert!(s
                .acknowledge_upload("page-1", "immutable", Some("2"), &bad)
                .is_err());
            drop(s);
            let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
            assert_eq!(s.ordered_publication().unwrap(), frozen);
            s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
                .unwrap();
            assert!(!s.has_pending_edits().unwrap());
        }
        let original = original.unwrap();
        for cut in 0..=pages.len() {
            let mut writers = Default::default();
            let mut prefix = pages[..cut].to_vec();
            prefix.extend_from_slice(&pages[..cut]);
            let at = Store::apply_tracked(original.clone(), json!(prefix), &mut writers).unwrap();
            let (at, mut writers) = serde_json::from_value(json!([at, writers])).unwrap();
            let end = Store::apply_tracked(at, json!(pages[cut..]), &mut writers).unwrap();
            let row = json!(end.transactions[0]);
            for (key, (value, id)) in &expected {
                assert_eq!(&row[*key], value, "seed {seed} cut {cut} field {key}");
                assert_eq!(
                    &writers[&format!("transactions/t/{key}")],
                    id,
                    "seed {seed} cut {cut}"
                );
            }
        }
    }
}

#[test]
fn preview_edits_are_refused_without_advancing_ownership() {
    let (_d, mut s, b) = fixture();
    commit(
        &mut s,
        json!([{"method":"workflow","params":{"action":{"type":"bulk","ids":["t"],"operation":"status","value":"cleared"}}}]),
    );
    let mut old = s.ordered_publication().unwrap();
    old[0].as_object_mut().unwrap().remove("lifetimes");
    for version in 1..=5 {
        old[0]["version"] = json!(version);
        assert!(Store::resolve_upload(&b, old.clone(), true).is_err());
        let mut writers = urbudget_core::sync_storage::Writers::new();
        let error = Store::apply_tracked(b.base.clone(), old.clone(), &mut writers).unwrap_err();
        assert!(error.starts_with("UPDATE_REQUIRED"), "{error}");
        assert!(writers.is_empty());
    }
}

#[test]
fn an_edit_to_a_retired_split_cannot_claim_its_fields() {
    let (_d, mut s, b) = fixture();
    let mut local = b.base.transactions[0].clone();
    local.splits[0].amount = -65;
    local.amount = -105;
    commit(
        &mut s,
        json!([{"method":"saveTransaction","params":{"transaction":local}}]),
    );
    let mut remote = b.base;
    remote.transactions[0].splits.remove(0);
    remote.transactions[0].amount = -40;
    let mut writers = Default::default();
    let end = Store::apply_tracked(
        remote.clone(),
        s.ordered_publication().unwrap(),
        &mut writers,
    )
    .unwrap();
    assert_eq!(end, remote);
    assert!(writers.is_empty(), "{writers:?}");
}

#[test]
fn create_is_idempotent_across_a_checkpoint_and_rejects_preview_upserts() {
    let (_dir, mut s, b) = fixture();
    let mut added = b.base.transactions[0].clone();
    added.id = "bank:stable".into();
    commit(
        &mut s,
        json!([{"patch":{"transactions":{"upsert":[added]}}}]),
    );
    let page = s.ordered_publication().unwrap();
    assert_eq!(page[0]["version"], 6);
    assert_eq!(page[0]["create"][0]["id"], added.id);
    let mut owners = Default::default();
    let mut first = Store::apply_tracked(b.base.clone(), page.clone(), &mut owners).unwrap();
    first.transactions[1].memo = "corrected".into();
    owners.insert("transactions/bank:stable/memo".into(), "later".into());
    let checkpoint = serde_json::to_vec(&owners).unwrap();
    let mut after = serde_json::from_slice(&checkpoint).unwrap();
    let mut duplicate = page.clone();
    duplicate[0]["actionId"] = json!("second");
    assert_eq!(
        Store::apply_tracked(first.clone(), duplicate.clone(), &mut after).unwrap(),
        first
    );
    assert_eq!(owners, after, "no stolen field or row ownership");

    duplicate[0]["version"] = json!(3);
    assert!(Store::apply_actions(&first, duplicate.clone()).is_err());
    // A preview upsert must never overwrite the corrected memo.
    let old = duplicate[0]
        .as_object_mut()
        .unwrap()
        .remove("create")
        .unwrap();
    duplicate[0]["patch"]["transactions"] = json!({"upsert":old});
    assert!(Store::apply_tracked(first, duplicate, &mut after).is_err());
    assert_eq!(owners, after);
}

#[test]
fn a_known_delete_allows_deliberate_reentry_and_an_unseen_delete_blocks_a_stale_create() {
    let (_dir, mut s, b) = fixture();
    let mut added = b.base.transactions[0].clone();
    added.id = "bank:stable".into();
    let add = json!({"patch":{"transactions":{"upsert":[added]}}});
    commit(&mut s, json!([add]));
    let stale = s.ordered_publication().unwrap();
    commit(
        &mut s,
        json!([{"patch":{"transactions":{"delete":[added.id]}}}]),
    );
    let mut owners = Default::default();
    let deleted = Store::apply_tracked(
        b.base.clone(),
        s.ordered_publication().unwrap(),
        &mut owners,
    )
    .unwrap();
    assert_eq!(deleted, b.base);
    assert_eq!(
        Store::apply_tracked(deleted.clone(), stale, &mut owners).unwrap(),
        deleted
    );
    commit(&mut s, json!([add]));
    let restored = Store::apply_actions(&b.base, s.ordered_publication().unwrap()).unwrap();
    assert_eq!(restored, s.saved().unwrap().0);
    assert_eq!(restored.transactions.len(), 2);
}

#[test]
fn independent_raw_cells_and_a_new_posting_do_not_share_a_retirement_guard() {
    let (_dir, mut s, mut b) = fixture();
    let mut row = b.base.transactions[0].clone();
    row.id = "new".into();
    commit(
        &mut s,
        json!([{"patch":{
            "transactions":{"upsert":[row]},
            "assignments":{"upsert":[
                {"categoryId":"travel","month":"2026-10","amount":200},
                {"categoryId":"food","month":"2026-10","amount":300}
            ]}
        }}]),
    );
    b.base.categories.retain(|c| c.id != "travel");
    let out = receive_and_ack(&mut s, &b.base, &Default::default(), 2);
    assert_eq!(out.transactions.len(), 2);
    assert_eq!(out.assignments.len(), 1);
    assert_eq!(out.assignments[0].amount, 300);
}

#[test]
fn replacement_is_one_relative_operation_on_every_page_cut() {
    let (_dir, mut s, mut b) = fixture();
    commit(
        &mut s,
        json!([{"method":"workflow","params":{"action":{
            "type":"deleteCategory","id":"travel","replacement":"food"
        }}}]),
    );
    let page = s.ordered_publication().unwrap();
    assert_eq!(page[0]["replaceCategory"]["id"], "travel");
    assert!(page[0]["patch"].get("assignments").is_none());
    for (source, destination) in [(0, 500), (12000, 0), (-300, 600), (12000, 2500)] {
        b.base.assignments = serde_json::from_value(json!([
            {"month":"2026-10","categoryId":"travel","amount":source},
            {"month":"2026-10","categoryId":"food","amount":destination}
        ]))
        .unwrap();
        let mut owners = Default::default();
        let once = Store::apply_tracked(b.base.clone(), page.clone(), &mut owners).unwrap();
        assert_eq!(once.assignments.len(), 1);
        assert_eq!(once.assignments[0].amount, source + destination);
        assert_eq!(once.extra["moneyMoves"].as_array().unwrap().len(), 1);
        let original = owners.clone();
        let mut other = page.clone();
        other[0]["actionId"] = json!("another-save");
        let twice = Store::apply_tracked(once.clone(), other.clone(), &mut owners).unwrap();
        assert_eq!(once, twice);
        assert_eq!(owners, original);
        assert_eq!(
            Store::apply_actions(&b.base, json!([page[0], other[0]])).unwrap(),
            once
        );
    }
}

#[test]
fn intentional_reentry_within_one_save_verifies_locally_and_after_restart() {
    let (dir, mut s, b) = fixture();
    let mut t = b.base.transactions[0].clone();
    t.memo = "reentered".into();
    commit(
        &mut s,
        json!([
            {"patch":{"transactions":{"delete":["t"]}}},
            {"patch":{"transactions":{"upsert":[t]}}}
        ]),
    );
    let saved = s.saved().unwrap().0;
    drop(s);
    let reopened = Store::open(&dir.path().join("budget.db")).unwrap();
    let page = reopened.ordered_publication().unwrap();
    assert_eq!(page.as_array().unwrap().len(), 1);
    assert_eq!(Store::apply_actions(&b.base, page).unwrap(), saved);
    assert_eq!(saved.transactions[0].memo, "reentered");
}

fn form(fields: serde_json::Value) -> serde_json::Value {
    json!({"method":"saveTransaction","params":{"transaction":fields,"removeFields":[]}})
}

#[test]
fn independent_undo_and_redo_follow_accepted_fields_across_receipt_and_restart() {
    for ack_first in [false, true] {
        let (dir, mut s, b) = fixture();
        let (saved, _) = s
            .edit_steps(
                &s.status().unwrap().token,
                serde_json::from_value(json!([form(
                    json!({"id":"t","memo":"A","payee":"Local","status":"cleared"})
                )]))
                .unwrap(),
                "2026-10",
                Some("2026-10"),
                None,
            )
            .unwrap();
        let (page, proof) = prepare_page(&mut s, &b, false);
        let mut writers = Default::default();
        let mut head = Store::apply_tracked(b.base.clone(), page.clone(), &mut writers).unwrap();
        if ack_first {
            s.acknowledge_upload("page-1", "immutable", Some("2"), &proof)
                .unwrap();
        }
        drop(s);
        let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
        let undone = s
            .history_step(
                &s.status().unwrap().token,
                saved.inverse,
                saved.status.revision,
                false,
            )
            .unwrap();
        if !ack_first {
            s.acknowledge_upload("page-1", "immutable", Some("2"), &proof)
                .unwrap();
        }
        let undo = s.ordered_publication().unwrap();
        assert_eq!(undo[0]["version"], 6, "{undo}");
        let (_d, mut peer, _) = fixture();
        commit(&mut peer, json!([form(json!({"id":"t","memo":"Peer"}))]));
        head =
            Store::apply_tracked(head, peer.ordered_publication().unwrap(), &mut writers).unwrap();
        let memo_owner = writers["transactions/t/memo"].clone();
        head = Store::apply_tracked(head, undo, &mut writers).unwrap();
        let mut expected = b.base.clone();
        expected.transactions[0].memo = "Peer".into();
        assert_eq!(head, expected);
        assert_eq!(writers["transactions/t/memo"], memo_owner);
        s.history_step(
            &s.status().unwrap().token,
            undone.inverse,
            undone.status.revision,
            true,
        )
        .unwrap();
        let redo = s.ordered_publication().unwrap();
        let head = Store::apply_tracked(head, json!([redo[1]]), &mut writers).unwrap();
        assert_eq!(head.transactions[0].payee, "Local");
        assert_eq!(head.transactions[0].memo, "Peer");
        assert_eq!(writers["transactions/t/memo"], memo_owner);
        assert_eq!(json!(head.transactions[0].status), "cleared");
    }
}

#[test]
fn a_declared_equal_field_and_an_omitted_field_are_distinct() {
    let (_d, mut s, b) = fixture();
    commit(
        &mut s,
        json!([form(json!({"id":"t","payee":"Shop","memo":"Local"}))]),
    );
    let mut head = b.base;
    head.transactions[0].payee = "Peer".into();
    let mut writers = Default::default();
    let result =
        Store::apply_tracked(head, s.ordered_publication().unwrap(), &mut writers).unwrap();
    assert_eq!(result.transactions[0].payee, "Shop");
    assert!(!writers.contains_key("transactions/t/status"));
}

#[test]
#[ignore = "offline journal scaling benchmark"]
fn offline_queue_creation_cost() {
    for n in [1, 1_000, 10_000] {
        let (dir, mut s, _) = fixture();
        commit(&mut s, json!([form(json!({"id":"t","memo":"pending"}))]));
        // Seed distinct pending IDs without timing SQLite setup or fsync.
        let db = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
        urbudget_core::test_support::register_current_writer(&db).unwrap();
        db.execute("WITH RECURSIVE seq(n) AS (SELECT 2 WHERE ?1>=2 UNION ALL SELECT n+1 FROM seq WHERE n<?1)
          INSERT INTO sync_authored(revision,body) SELECT revision+n-1,CAST(json_set(CAST(body AS TEXT),'$.action.actionId',printf('seed-%d',n)) AS BLOB) FROM sync_authored,seq", [n]).unwrap();
        db.execute("UPDATE metadata SET revision=revision+?1-1", [n])
            .unwrap();
        drop(db);
        drop(s);
        let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
        let mut next = s.saved().unwrap().0;
        let mut row = next.transactions[0].clone();
        row.id = "new".into();
        next.transactions.push(row);
        let start = std::time::Instant::now();
        save(&mut s, &next);
        eprintln!("{n} pending, insert took {:?}", start.elapsed());
    }
}

#[test]
fn a_failed_page_cannot_advance_ownership_or_hide_a_replacement_error() {
    let (_dir, mut s, mut b) = fixture();
    commit(&mut s, json!([form(json!({"id":"t","memo":"prefix"}))]));
    commit(
        &mut s,
        json!([{"method":"workflow","params":{"action":{
            "type":"deleteCategory","id":"travel","replacement":"food"
        }}}]),
    );
    let mut page = s.ordered_publication().unwrap();
    assert_eq!(page[1]["version"], 6);
    let mut invalid = page.clone();
    invalid[1]["patch"]["name"] = json!("unrelated");
    assert!(Store::apply_actions(&b.base, invalid).is_err());
    b.base.assignments = serde_json::from_value(json!([
        {"month":"2026-10","categoryId":"travel","amount":i64::MAX},
        {"month":"2026-10","categoryId":"food","amount":1}
    ]))
    .unwrap();
    let mut writers = urbudget_core::sync_storage::Writers::new();
    let error = Store::apply_tracked(b.base.clone(), page.clone(), &mut writers).unwrap_err();
    // The parent itself is unsound, so its edits are kept rather than set aside.
    assert!(error.contains("monthly assignment"), "{error}");
    assert!(writers.is_empty());
    b.base.assignments.clear();
    page[1]["version"] = json!(99);
    let error = Store::apply_tracked(b.base.clone(), page.clone(), &mut writers).unwrap_err();
    assert!(error.starts_with("UPDATE_REQUIRED"));
    assert!(writers.is_empty());
    page[1]["version"] = json!(4);
    assert!(Store::apply_tracked(b.base.clone(), page.clone(), &mut writers).is_err());
    assert!(writers.is_empty());
    page[1]["version"] = json!(6);
    let applied = Store::apply_tracked(b.base, page, &mut writers).unwrap();
    assert_eq!(applied.transactions[0].memo, "prefix");
    assert_eq!(applied.categories.len(), 1);
}

#[test]
fn diagnostic_limit_also_covers_rejected_actions() {
    let (dir, mut s, b) = fixture();
    commit(&mut s, json!([form(json!({"id":"t","memo":"one"}))]));
    let (_, mut receipt) = prepare_page(&mut s, &b, false);
    receipt["outcome"] = json!("accepted");
    receipt["budget"] = json!({"version":"2"});
    let db = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
    urbudget_core::test_support::register_current_writer(&db).unwrap();
    db.execute_batch("WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq WHERE i<300)
        INSERT INTO sync_edit_log(edit_id,revision,version,ordinal,outcome,path_count,recovery)
        SELECT 'old-'||i,0,'1',i,'rejected',0,x'00' FROM seq").unwrap();
    s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt).unwrap();
    let counts: (i64,i64) = db.query_row("SELECT count(*), count(recovery) FROM sync_edit_log",
        [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(counts, (256, 255));
}

#[test]
fn delivery_restarts_and_rejects_contradictory_receipts() {
    let (dir, mut s, b) = fixture();
    commit(&mut s, json!([form(json!({"id":"t","memo":"one"}))]));
    let (page, mut receipt) = prepare_page(&mut s, &b, false);
    receipt["outcome"] = json!("accepted");
    receipt["budget"] = json!({"version":"2"});
    for version in [None, Some("3")] {
        assert!(s
            .acknowledge_upload("page-1", "immutable", version, &receipt)
            .is_err());
        assert_eq!(s.ordered_publication().unwrap(), page);
        assert!(s.pending_upload().unwrap().is_some());
    }
    for _ in 0..3 {
        drop(s);
        s = Store::open(&dir.path().join("budget.db")).unwrap();
        s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
            .unwrap();
        assert!(!s.has_pending_edits().unwrap());
        assert_eq!(s.sync_binding().unwrap().unwrap().remote_version, "2");
    }
    let db = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM sync_edit_log", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

// This model consumes the commands the user issued. It does not inspect
// the compiled instructions to decide which values or IDs should win.
#[derive(Debug, Clone)]
enum Decision {
    Memo(String),
    Payee(String),
    Set(i64),
    Move(i64),
}

#[derive(Clone, Debug)]
struct Event {
    decision: Decision,
    save: serde_json::Value,
}

fn check_model(base: &Budget, history: &[Event], width: usize) -> Result<(), String> {
    let mut expected = std::collections::BTreeMap::new();
    let mut memo = String::new();
    let mut payee = "Shop".to_string();
    let (mut travel, mut food) = (0, 0);
    let (mut current, mut owners) = (base.clone(), Default::default());
    for page in history.chunks(width) {
        for event in page {
            let id = event.save["actionId"].as_str().unwrap().to_string();
            let path = match &event.decision {
                Decision::Memo(s) => {
                    memo.clone_from(s);
                    "transactions/t/memo"
                }
                Decision::Payee(s) => {
                    payee.clone_from(s);
                    "transactions/t/payee"
                }
                Decision::Set(amount) => {
                    travel = *amount;
                    "assignments/2026-10/travel"
                }
                Decision::Move(amount) => {
                    travel -= amount;
                    food += amount;
                    expected.insert("assignments/2026-10/food", id.clone());
                    "assignments/2026-10/travel"
                }
            };
            expected.insert(path, id);
        }
        let mut wire: Vec<_> = page.iter().map(|e| &e.save).collect();
        let (resolved, resolved_owners, effects) =
            Store::resolve_page(&current, json!(wire), &owners)?;
        let installed = Store::install_page(current.clone(), effects, owners.clone())?;
        if installed.0 != resolved || installed.1 != resolved_owners {
            return Err("resolved page differs from receiver".into());
        }
        // Duplicate delivery of an ID in a page must not repeat a movement.
        wire.push(&page[0].save);
        current = Store::apply_tracked(current, json!(wire), &mut owners)?;
        if current != resolved || owners != resolved_owners {
            return Err("legacy and resolved pages disagree".into());
        }
        let amount = |id: &str| {
            current
                .assignments
                .iter()
                .find(|a| a.category_id == id)
                .map_or(0, |a| a.amount)
        };
        if amount("food") != food
            || amount("travel") != travel
            || current.transactions[0].memo != memo
            || current.transactions[0].payee != payee
        {
            return Err("value mismatch".into());
        }
        for (path, id) in &expected {
            if owners.get(*path) != Some(id) {
                return Err(format!("writer mismatch on {path}"));
            }
        }
        (current, owners) = serde_json::from_value(json!([current, owners])).unwrap();
    }
    Ok(())
}

#[test]
fn three_offline_writers_match_a_reference_model_through_interleaved_checkpoints() {
    let mut queues = vec![];
    let mut base = None;
    for device in 0..3 {
        let (_d, mut s, b) = fixture();
        base = Some(b.base);
        let mut choices = vec![];
        for n in 0..6 {
            let amount = 10000 + device * 100 + n;
            let delta = 1 + n + device;
            let memo = format!("shared {n}");
            let payee = format!("vendor {device}-{n}");
            for (decision, step) in [
                (
                    Decision::Set(amount),
                    json!({"method":"workflow","params":{"action":{"type":"assignAmount","categoryId":"travel","month":"2026-10","amount":amount}}}),
                ),
                (
                    Decision::Memo(memo.clone()),
                    form(json!({"id":"t","memo":memo})),
                ),
                (
                    Decision::Move(delta),
                    json!({"method":"workflow","params":{"action":{"type":"moveMoney","from":"travel","to":"food","month":"2026-10","amount":delta}}}),
                ),
                (
                    Decision::Payee(payee.clone()),
                    form(json!({"id":"t","payee":payee})),
                ),
            ] {
                commit(&mut s, json!([step]));
                choices.push(decision);
            }
        }
        let page = s.ordered_publication().unwrap();
        assert_eq!(page.as_array().unwrap().len(), choices.len());
        queues.push(
            choices
                .into_iter()
                .enumerate()
                .map(|(i, decision)| Event {
                    decision,
                    save: page[i].clone(),
                })
                .collect::<Vec<_>>(),
        );
    }
    let base = base.unwrap();
    for seed in 1..=32u64 {
        let mut r = seed;
        let mut cursors = [0; 3];
        let mut ordered = vec![];
        while ordered.len() < 72 {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1);
            let device = ((r >> 32) % 3) as usize;
            if let Some(event) = queues[device].get(cursors[device]) {
                ordered.push(event.clone());
                cursors[device] += 1;
            }
        }
        let width = 1 + (seed as usize * 7) % 18;
        if let Err(error) = check_model(&base, &ordered, width) {
            // Shrink a failure to a reproducible subsequence of commands.
            let mut i = 0;
            while i < ordered.len() {
                let mut shorter = ordered.clone();
                shorter.remove(i);
                if check_model(&base, &shorter, width) == Err(error.clone()) {
                    ordered = shorter;
                } else {
                    i += 1;
                }
            }
            panic!("{error}, seed={seed}, page width={width}, minimal history={ordered:?}");
        }
    }
}

#[test]
fn an_equal_only_sparse_decision_is_delivered_once_and_an_empty_form_is_not() {
    let (_dir, mut s, b) = fixture();
    let initial = s.status().unwrap();
    commit(&mut s, json!([form(json!({"id":"t"}))]));
    assert_eq!(s.status().unwrap().revision, initial.revision);
    commit(&mut s, json!([form(json!({"id":"t","memo":""}))]));
    assert_eq!(s.status().unwrap().revision, initial.revision + 1);
    assert!(s.sync_dirty().unwrap());
    let (page, receipt) = prepare_page(&mut s, &b, false);
    assert_eq!(page.as_array().unwrap().len(), 1);
    let mut other = b.base;
    other.transactions[0].memo = "intervening change".into();
    assert_eq!(
        Store::apply_actions(&other, page).unwrap().transactions[0].memo,
        ""
    );
    s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
        .unwrap();
    assert!(!s.sync_dirty().unwrap());
    assert!(!s.has_pending_edits().unwrap());
}

#[test]
fn undo_keeps_overlapping_movements_indivisible_and_an_independent_memo_separate() {
    let (_dir, mut s, b) = fixture();
    let mut base = b.base.clone();
    base.assignments =
        serde_json::from_value(json!([{"month":"2026-10","categoryId":"travel","amount":1000}]))
            .unwrap();
    save(&mut s, &base);
    let (_, proof) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page-1", "immutable", Some("2"), &proof)
        .unwrap();
    let b = s.sync_binding().unwrap().unwrap();
    let (save,_) =s.edit_steps(&s.status().unwrap().token,serde_json::from_value(json!([
        {"method":"workflow","params":{"action":{"type":"moveMoney","month":"2026-10","from":"travel","to":"food","amount":125}}},
        {"method":"workflow","params":{"action":{"type":"moveMoney","month":"2026-10","from":"travel","to":"__rta","amount":20}}},
        form(json!({"id":"t","memo":"local"}))
    ])).unwrap(),"2026-10",None,None).unwrap();
    let (page, proof) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page-2", "immutable", Some("3"), &proof)
        .unwrap();
    s.history_step(
        &s.status().unwrap().token,
        save.inverse,
        save.status.revision,
        false,
    )
    .unwrap();
    let inverse = s.ordered_publication().unwrap();
    for field in ["memo", "travel", "food"] {
        let mut owners = b.writers.confirmed.clone();
        let mut head = Store::apply_tracked(b.base.clone(), page.clone(), &mut owners).unwrap();
        if field == "memo" {
            head.transactions[0].memo = "peer".into();
            owners.insert("transactions/t/memo".into(), "peer".into());
        } else {
            owners.insert(format!("assignments/2026-10/{field}"), "peer".into());
        }
        let expected = if field == "memo" {
            &b.base.assignments
        } else {
            &head.assignments
        };
        let end = Store::apply_tracked(head.clone(), inverse.clone(), &mut owners).unwrap();
        assert_eq!(&end.assignments, expected, "{field}: {inverse}");
        assert_eq!(
            end.transactions[0].memo,
            if field == "memo" { "peer" } else { "" }
        );
    }
}

#[test]
fn a_boolean_extension_is_a_field_edit_and_removal_preserves_peer_properties() {
    let (_dir, mut s, b) = fixture();
    commit(
        &mut s,
        json!([form(json!({"id":"t","taxDeductible":true}))]),
    );
    commit(
        &mut s,
        json!([{"method":"saveTransaction","params":{"transaction":{"id":"t"},"removeFields":["taxDeductible"]}}]),
    );
    let page = s.ordered_publication().unwrap();
    let mut head = b.base;
    head.transactions[0].memo = "peer".into();
    let mut owners = Default::default();
    for i in 0..2 {
        head = Store::apply_tracked(head, json!([page[i]]), &mut owners).unwrap();
        assert_eq!(head.transactions[0].memo, "peer");
        assert_eq!(
            head.transactions[0].extra.contains_key("taxDeductible"),
            i == 0
        );
        assert_eq!(owners["transactions/t/taxDeductible"], page[i]["actionId"]);
    }
}

fn recheck_frozen_history(intervening_move: bool) {
    let (dir, mut s, binding) = fixture();
    let mut initial = binding.base.clone();
    initial.assignments = serde_json::from_value(json!([
        {"month":"2026-10","categoryId":"travel","amount":10000}
    ]))
    .unwrap();
    save(&mut s, &initial);
    let (_, receipt) = prepare_page(&mut s, &binding, false);
    s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
        .unwrap();
    let base = s.sync_binding().unwrap().unwrap();
    let movement = |amount| {
        json!({"method":"workflow","params":{"action":{
            "type":"moveMoney","month":"2026-10","from":"travel","to":"food","amount":amount
        }}})
    };
    let (edit, _) = s
        .edit_steps(
            &s.status().unwrap().token,
            serde_json::from_value(json!([movement(1000)])).unwrap(),
            "2026-10",
            None,
            None,
        )
        .unwrap();
    let _frozen = prepare_page(&mut s, &base, false);
    s.history_step(
        &s.status().unwrap().token,
        edit.inverse,
        edit.status.revision,
        false,
    )
    .unwrap();
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        2
    );
    drop(s);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    s.acknowledge_upload("page-2", "immutable", None, &json!({"outcome":"rejected"}))
        .unwrap();
    let (_peer_dir, mut peer, other) = fixture();
    save(&mut peer, &initial);
    let (_, receipt) = prepare_page(&mut peer, &other, false);
    peer.acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
        .unwrap();
    if intervening_move {
        commit(&mut peer, json!([movement(2000)]));
    } else {
        commit(
            &mut peer,
            json!([form(json!({"id":"t","memo":"unrelated"}))]),
        );
    }
    let (parent, owners) = Store::execute_page(
        base.base,
        peer.ordered_publication().unwrap(),
        base.writers.confirmed,
    )
    .unwrap();
    let actual = receive_and_ack(&mut s, &parent, &owners, 3);
    let amounts = |b: &Budget| {
        ["travel", "food"].map(|id| {
            b.assignments
                .iter()
                .find(|a| a.category_id == id)
                .map_or(0, |a| a.amount)
        })
    };
    assert_eq!(
        amounts(&actual),
        amounts(&parent),
        "a rejected frozen edit followed by Undo must leave peer allocations intact"
    );
}

#[test]
fn recheck_frozen_with_unrelated_peer_edit() {
    recheck_frozen_history(false);
}

#[test]
fn recheck_frozen_with_competing_peer_move() {
    recheck_frozen_history(true);
}

#[test]
fn accepted_undos_follow_only_our_own_proven_reversals() {
    let (_d, mut store, mut b) = fixture();
    let mut edits = vec![];
    for value in ["A", "B"] {
        let (edit, _) = store
            .edit_steps(
                &store.status().unwrap().token,
                serde_json::from_value(json!([form(json!({"id":"t","memo":value}))])).unwrap(),
                "2026-10",
                None,
                None,
            )
            .unwrap();
        edits.push(edit);
        let (_, receipt) = prepare_page(&mut store, &b, false);
        let v = b.remote_version.parse::<usize>().unwrap();
        store
            .acknowledge_upload(
                &format!("page-{v}"),
                "immutable",
                Some(&(v + 1).to_string()),
                &receipt,
            )
            .unwrap();
        b = store.sync_binding().unwrap().unwrap();
    }
    let mut redos = vec![];
    for (expected, edit) in ["A", ""].into_iter().zip(edits.into_iter().rev()) {
        redos.push(
            store
                .history_step(
                    &store.status().unwrap().token,
                    edit.inverse,
                    edit.status.revision,
                    false,
                )
                .unwrap(),
        );
        assert_eq!(store.saved().unwrap().0.transactions[0].memo, expected);
        let (_, receipt) = prepare_page(&mut store, &b, false);
        let v = b.remote_version.parse::<usize>().unwrap();
        store
            .acknowledge_upload(
                &format!("page-{v}"),
                "immutable",
                Some(&(v + 1).to_string()),
                &receipt,
            )
            .unwrap();
        b = store.sync_binding().unwrap().unwrap();
    }
    for (expected, edit) in ["A", "B"].into_iter().zip(redos.into_iter().rev()) {
        store
            .history_step(
                &store.status().unwrap().token,
                edit.inverse,
                edit.status.revision,
                true,
            )
            .unwrap();
        assert_eq!(store.saved().unwrap().0.transactions[0].memo, expected);
    }
}

#[test]
fn mechanical_pages_only_contain_written_values_and_refuse_invalid_operations() {
    let (_d, mut store, b) = fixture();
    commit(&mut store, json!([form(json!({"id":"t","memo":"new"}))]));
    let (expected, owners, mut page) = Store::resolve_page(
        &b.base,
        store.ordered_publication().unwrap(),
        &Default::default(),
    )
    .unwrap();
    let encoded = page.to_string();
    for private in [
        "Shop",
        "lg-first",
        "-100",
        "requiredAccounts",
        "requires",
        "reverseOf",
    ] {
        assert!(!encoded.contains(private), "{encoded}");
    }
    let got = Store::install_page(b.base.clone(), page.clone(), Default::default()).unwrap();
    assert_eq!(got, (expected, owners));
    assert!(Store::install_page(
        b.base.clone(),
        json!([page[0], page[0]]),
        Default::default()
    )
    .is_err());
    let mut future = page.clone();
    future[0]["groups"][0]["structural"]["schemaVersion"] = json!(9999);
    assert!(Store::install_page(b.base.clone(), future, Default::default()).is_err());
    page[0]["groups"][0]["reason"] = json!("later writer");
    assert!(Store::install_page(b.base, page, Default::default()).is_err());
}

#[test]
fn explicitly_reentered_controls_survive_intervening_writes() {
    let (_d, mut s, mut b) = fixture();
    commit(
        &mut s,
        json!([
            {"method":"accountUpdate","params":{"id":"cash","name":"cash"}},
            {"method":"workflow","params":{"action":{"type":"saveCategory","id":"food","name":"Food"}}},
            {"method":"workflow","params":{"action":{"type":"bulk","ids":["t"],"operation":"memo","value":""}}},
            {"method":"workflow","params":{"action":{"type":"setForecast","payday":null}}}
        ]),
    );
    b.base.accounts[0].name = "Other".into();
    b.base.categories[1].name = "Different".into();
    b.base.transactions[0].memo = "Later".into();
    b.base.extra.insert("payday".into(), json!(10));
    let (applied, _, _) = Store::resolve_page(
        &b.base,
        s.ordered_publication().unwrap(),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(applied.accounts[0].name, "cash");
    assert_eq!(applied.categories[1].name, "Food");
    assert_eq!(applied.transactions[0].memo, "");
    assert!(!applied.extra.contains_key("payday"));
}

#[test]
fn a_receipt_from_another_installation_cannot_verify_local_before_values() {
    let (dir, mut store, mut binding) = fixture();
    let (edit, _) = store
        .edit_steps(
            &store.status().unwrap().token,
            serde_json::from_value(json!([form(json!({"id":"t","memo":"mine"}))])).unwrap(),
            "2026-10",
            None,
            None,
        )
        .unwrap();
    let (head, owners) = Store::execute_page(
        binding.base.clone(),
        store.ordered_publication().unwrap(),
        Default::default(),
    )
    .unwrap();
    let covered = vec![store.ordered_publication().unwrap()[0]["actionId"]
        .as_str()
        .unwrap()
        .to_owned()];
    prepare_page(&mut store, &binding, false);
    store
        .history_step(
            &store.status().unwrap().token,
            edit.inverse,
            edit.status.revision,
            false,
        )
        .unwrap();
    store
        .acknowledge_upload("page-1", "immutable", None, &json!({"outcome":"rejected"}))
        .unwrap();
    let (local, ss) = store.saved().unwrap();
    let candidate = store
        .project_pending(
            &ss.token,
            Some(&binding.base),
            &local,
            &head,
            Some(owners.clone()),
            &covered,
        )
        .unwrap();
    assert_eq!(candidate.budget, head);
    binding.base = head.clone();
    binding.writers.confirmed = owners.clone();
    binding.remote_version = "2".into();
    store
        .receive_verified(&head, &ss.token, &binding, &[], true, &covered)
        .unwrap();
    drop(store);
    let store = Store::open(&dir.path().join("budget.db")).unwrap();
    let (after, latest, page) =
        Store::resolve_page(&head, store.ordered_publication().unwrap(), &owners).unwrap();
    assert_eq!((after, latest), (head, owners));
    assert_eq!(page[0]["groups"][0]["reason"], "unproven predecessor");
}

#[test]
fn repeated_writes_do_not_block_an_independent_field_in_the_same_save() {
    let (_dir, mut store, b) = fixture();
    let edit_memo = |v: &str| form(json!({"id":"t","memo":v}));
    let edit_both = form(json!({"id":"t","memo":"B","payee":"other"}));
    let (edit, _) = store
        .edit_steps(
            &store.status().unwrap().token,
            serde_json::from_value(json!([edit_memo("A"), edit_both])).unwrap(),
            "2026-10",
            None,
            None,
        )
        .unwrap();
    let (_, receipt) = prepare_page(&mut store, &b, false);
    store
        .acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
        .unwrap();
    commit(&mut store, json!([edit_memo("external")]));
    store
        .history_step(
            &store.status().unwrap().token,
            edit.inverse,
            edit.status.revision,
            false,
        )
        .unwrap();
    let row = &store.saved().unwrap().0.transactions[0];
    assert_eq!((&row.memo[..], &row.payee[..]), ("external", "Shop"));
}

#[test]
fn a_changed_parent_cannot_freeze_private_evidence_from_a_different_execution() {
    let (_dir, mut store, binding) = fixture();
    commit(&mut store, json!([form(json!({"id":"t","memo":"next"}))]));
    let actions = store.ordered_publication().unwrap();
    let mut stale = binding.clone();
    stale.base.transactions[0].memo = "stale".into();
    let execution =
        Store::resolve_upload(&stale, actions.clone(), true).unwrap();
    let (actual, status) = store.saved().unwrap();
    assert_eq!(&actual, execution.budget());
    let intent = |candidate| UploadIntent {
        operation_id: "bound".into(),
        identity: binding.identity.clone(),
        expected_version: "1".into(),
        local_revision: status.revision,
        candidate,
        manifest: json!({"kind":"update","editIds":[actions[0]["actionId"]],"payload":{"context":{"writer":"effects-base-1"}}}),
        payload: vec![42],
        metadata: "sealed".into(),
        digest: "immutable".into(),
    };
    let err = store
        .prepare_publication(intent(execution), &status.token)
        .unwrap_err();
    assert!(err.contains("publication inputs"), "{err}");
    assert!(store.pending_upload().unwrap().is_none());
    let execution = Store::resolve_upload(&binding, actions.clone(), true).unwrap();
    store
        .prepare_publication(intent(execution), &status.token)
        .unwrap();
    assert_eq!(store.pending_upload().unwrap().unwrap().digest, "immutable");
}

/// Two devices snooze different months of one target, and a third its amount: every one stays.
#[test]
fn snoozes_of_different_months_merge() {
    let (_dir, mut store, binding) = fixture();
    let flow = |month: &str, snoozed: bool| {
        json!([{"method":"workflow","params":{"action":
            {"type":"snoozeTarget","categoryId":"food","month":month,"snoozed":snoozed}}}])
    };
    commit(&mut store, json!([{"method":"workflow","params":{"action":
        {"type":"setTarget","categoryId":"food","target":500}}}]));
    commit(&mut store, flow("2098-09", true));
    commit(&mut store, flow("2098-10", true));
    commit(&mut store, flow("2098-10", false));
    let mine = store.ordered_publication().unwrap();
    let mut parent = binding.base;
    let food = parent.categories.iter_mut().find(|c| c.id == "food").unwrap();
    food.target = 900;
    food.extra.insert("targetSnoozes".into(), json!({"2098-11": true}));
    let (merged, _, _) = Store::resolve_page(&parent, mine, &Default::default()).unwrap();
    let food = merged.categories.iter().find(|c| c.id == "food").unwrap();
    assert_eq!(food.extra["targetSnoozes"], json!({"2098-09": true, "2098-11": true}));
}

#[test]
fn equal_controls_and_absent_dated_removals_own_only_their_named_targets() {
    let (_dir, mut store, binding) = fixture();
    let flow = |action: serde_json::Value| json!({"method":"workflow","params":{"action":action}});
    let controls = [
        json!({"type":"setBudgetSettings","name":"Home"}),
        json!({"type":"setReconciledProtection","accountId":"cash","enabled":false}),
        json!({"type":"setForecastTreatment","categoryId":"food","treatment":"automatic"}),
        json!({"type":"removeTargetChange","categoryId":"food","from":"2098-09"}),
        json!({"type":"setExpectedIncome","amount":null,"from":"2098-09"}),
    ];
    for action in controls {
        commit(&mut store, json!([flow(action)]));
    }
    let original = store.ordered_publication().unwrap();
    assert_eq!(original.as_array().unwrap().len(), 5);
    let mut parent = binding.base;
    parent.name = "changed".into();
    parent.accounts[0]
        .extra
        .insert("confirmReconciledChanges".into(), json!(true));
    parent.accounts[0].name = "unrelated".into();
    parent.categories[1].target = 500;
    parent.categories[1].extra.insert(
        "targetChanges".into(),
        json!([
        {"from":"2098-09","target":600},{"from":"2098-10","target":800}]),
    );
    parent.extra.insert(
        "expectedIncomeChanges".into(),
        json!([
        {"from":"2098-09","amount":700},{"from":"2098-10","amount":900}]),
    );
    let (final_state, owners, _) =
        Store::resolve_page(&parent, original.clone(), &Default::default()).unwrap();
    assert_eq!(final_state.name, "Home");
    assert_eq!(final_state.accounts[0].name, "unrelated");
    assert!(!final_state.accounts[0]
        .extra
        .contains_key("confirmReconciledChanges"));
    assert_eq!(
        final_state.categories[1].extra["targetChanges"],
        json!([{"from":"2098-10","target":800}])
    );
    assert_eq!(
        final_state.extra["expectedIncomeChanges"],
        json!([{"from":"2098-10","amount":900}])
    );
    for (index, path) in [
        "name",
        "accounts/cash/confirmReconciledChanges",
        "categories/food/forecastTreatment",
        "categories/food/targetChanges/2098-09",
        "extras/expectedIncomeChanges/2098-09",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            owners.get(*path).map(String::as_str),
            original[index]["actionId"].as_str(),
            "{path}"
        );
    }
}

#[test]
fn independent_month_notes_survive_first_creation_and_an_equal_resave() {
    let (_dir, mut store, binding) = fixture();
    let note = json!({"method":"workflow","params":{"action":{"type":"setBudgetPlanning","month":"2026-10","note":"mine"}}});
    commit(&mut store, json!([note]));
    commit(&mut store, json!([note]));
    let original = store.ordered_publication().unwrap();
    assert_eq!(original.as_array().unwrap().len(), 2);
    let mut peer = binding.base;
    peer.extra.insert(
        "ynabMonths".into(),
        json!([{"month":"2026-11-01","note":"other"}]),
    );
    let (final_state, owners, _) =
        Store::resolve_page(&peer, original.clone(), &Default::default()).unwrap();
    let notes = final_state.extra["ynabMonths"].as_array().unwrap();
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().any(|r| r["note"] == "other"));
    assert!(notes.iter().any(|r| r["note"] == "mine"));
    assert_eq!(
        owners["extras/ynabMonths/2026-10-01/note"],
        original[1]["actionId"]
    );
}

#[test]
fn a_rebased_target_at_512_pins_its_actual_predecessor_into_save_513() {
    let (dir, mut store, mut b) = fixture();
    for index in 0..511 {
        commit(
            &mut store,
            json!([form(json!({"id":"t","payee":format!("Payee {index}")}))]),
        );
    }
    let status = store.status().unwrap();
    let (cut, page) = store
        .publication_prefix(&status, &b.base)
        .unwrap();
    assert_eq!(cut, status.revision);
    assert_eq!(page.as_array().unwrap().len(), 511);

    let (target, _) = store
        .edit_steps(
            &status.token,
            serde_json::from_value(json!([form(json!({"id":"t","memo":"B"}))])).unwrap(),
            "2026-10",
            None,
            None,
        )
        .unwrap();
    let (initial, _) = prepare_page(&mut store, &b, true);
    assert_eq!(initial.as_array().unwrap().len(), 512);
    store
        .history_step(
            &store.status().unwrap().token,
            target.inverse,
            target.status.revision,
            false,
        )
        .unwrap();
    store
        .acknowledge_upload("page-1", "immutable", None, &json!({"outcome":"rejected"}))
        .unwrap();

    // Exercise the non-withdrawn path. The parent now contains a memo that
    // was absent from the original preview and its pending inverse.
    let (visible, status) = store.saved().unwrap();
    let mut remote = b.base.clone();
    remote.transactions[0].memo = "A".into();
    b.writers
        .confirmed
        .insert("transactions/t/memo".into(), "peer".into());
    let projected = store
        .project_pending(
            &status.token,
            Some(&b.base),
            &visible,
            &remote,
            Some(b.writers.confirmed.clone()),
            &[],
        )
        .unwrap();
    assert_eq!(projected.budget.transactions[0].memo, "A");
    b.remote_version = "2".into();
    b.base = remote;
    store
        .receive_verified(&projected.budget, &status.token, &b, &[], true, &[])
        .unwrap();
    let all = store.ordered_publication().unwrap();
    assert_eq!(all.as_array().unwrap().len(), 513);
    let (prefix, receipt) = prepare_page(&mut store, &b, true);
    assert_eq!(prefix, initial);
    assert_eq!(receipt["edits"][511]["id"], all[511]["actionId"]);
    store
        .acknowledge_upload("page-2", "immutable", Some("3"), &receipt)
        .unwrap();
    drop(store);
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let b = store.sync_binding().unwrap().unwrap();
    assert_eq!(b.base.transactions[0].memo, "B");
    let pending = store.ordered_publication().unwrap();
    assert_eq!(pending.as_array().unwrap().len(), 1);
    assert_eq!(pending[0]["actionId"], all[512]["actionId"]);
    let (after, _, _) = Store::resolve_page(&b.base, pending, &b.writers.confirmed).unwrap();
    assert_eq!(after.transactions[0].memo, "A");
    assert_eq!(after.transactions[0].payee, "Payee 510");
    let (_, receipt) = prepare_page(&mut store, &b, false);
    store
        .acknowledge_upload("page-3", "immutable", Some("4"), &receipt)
        .unwrap();
    assert!(!store.has_pending_edits().unwrap());
    assert_eq!(store.saved().unwrap().0, after);
}

#[test]
#[ignore = "synthetic high-fanout replacement and checkpoint size"]
fn replacement_cost_and_mechanical_replay_for_ten_thousand_postings() {
    let (_source, _original, mut b) = fixture();
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
    let template = b.base.transactions.pop().unwrap();
    b.base.transactions = (0..10_000)
        .map(|n| {
            let mut row = template.clone();
            row.id = format!("posting-{n}");
            row
        })
        .collect();
    b.base = save(&mut store, &b.base);
    b.acknowledged_local_revision = store.status().unwrap().revision;
    store.bind_sync(&b).unwrap();
    let started = std::time::Instant::now();
    commit(
        &mut store,
        json!([{"method":"workflow","params":{"action":{
            "type":"deleteCategory","id":"food","replacement":"travel"
        }}}]),
    );
    let local = started.elapsed();
    let queue = store.ordered_publication().unwrap();
    let started = std::time::Instant::now();
    let publication = Store::resolve_upload(&b, queue, true).unwrap();
    let (out,owners,page) = (publication.budget(),publication.writers(),publication.page());
    let replay = started.elapsed();
    assert_eq!(out.transactions.len(), 10_000);
    assert!(out.transactions.iter().all(|t| t
        .splits
        .iter()
        .all(|s| s.category_id.as_deref() == Some("travel"))));
    let encoded = serde_json::to_vec(&page.unwrap()).unwrap().len();
    let checkpoint = serde_json::to_vec(&(&out, &owners)).unwrap().len();
    eprintln!("10k replacement local {local:?}, execute and verify {replay:?}, raw page {encoded}, raw state plus owners {checkpoint}");
    assert_eq!(&store.saved().unwrap().0, out);
}

#[test]
fn receiver_requires_ownership_for_a_changed_field() {
    let (_dir, mut s, b) = fixture();
    let request = form(json!({"id":"t","memo":"first"}));
    let (first, _) = s
        .edit_steps(
            &s.status().unwrap().token,
            vec![serde_json::from_value(request).unwrap()],
            "2026-10",
            None,
            None,
        )
        .unwrap();
    let (_, receipt) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page-1", "immutable", Some("2"), &receipt)
        .unwrap();
    let base = s.sync_binding().unwrap().unwrap();
    s.history_step(
        &s.status().unwrap().token,
        first.inverse,
        first.status.revision,
        false,
    )
    .unwrap();
    let undo = s.ordered_publication().unwrap();
    let (_dir2, mut peer, _) = fixture();
    commit(&mut peer, json!([form(json!({"id":"t","memo":"newer"}))]));
    let (expected, writers, mut page) = Store::resolve_page(
        &base.base,
        peer.ordered_publication().unwrap(),
        &base.writers.confirmed,
    )
    .unwrap();
    let (clean, w) = Store::install_page(
        base.base.clone(),
        page.clone(),
        base.writers.confirmed.clone(),
    )
    .unwrap();
    assert_eq!(clean, expected);
    assert_eq!(w, writers);
    let (protected, _) = Store::execute_page(clean, undo.clone(), w).unwrap();
    assert_eq!(protected.transactions[0].memo, "newer");
    assert!(!page[0]["groups"][0]["writes"]
        .as_array()
        .unwrap()
        .is_empty());
    // Inject a defective producer at the decoded, authenticated boundary.
    page[0]["groups"][0]["writes"] = json!([]);
    if let Ok((installed, owners)) =
        Store::install_page(base.base, page, base.writers.confirmed.clone())
    {
        assert_eq!(installed, expected);
        assert_eq!(owners, base.writers.confirmed);
        let (result, _) = Store::execute_page(installed, undo, owners).unwrap();
        panic!(
            "memo installed without its owner. An older Undo now leaves {:?}",
            result.transactions[0].memo
        );
    }
}

#[test]
#[ignore = "release scaling benchmark"]
fn bulk_cost() {
    for (size, count) in [
        (250, 250),
        (500, 500),
        (1000, 1),
        (1000, 1000),
        (2000, 2000),
        (4000, 4000),
    ] {
        let (_dir, _fixture_store, mut b) = fixture();
        let template = b.base.transactions[0].clone();
        let ids: Vec<_> = (0..size).map(|i| format!("t{i}")).collect();
        b.base.transactions = ids
            .iter()
            .map(|id| {
                let mut t = template.clone();
                t.id = id.clone();
                t
            })
            .collect();
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("ledger.db")).unwrap();
        b.base = save(&mut s, &b.base);
        b.acknowledged_local_revision = s.status().unwrap().revision;
        s.bind_sync(&b).unwrap();
        let start = std::time::Instant::now();
        commit(
            &mut s,
            json!([{"method":"workflow","params":{"action":{"type":"bulk","operation":"memo","ids":&ids[..count],"value":"text"}}}]),
        );
        let local = start.elapsed();
        let actions = s.ordered_publication().unwrap();
        let start = std::time::Instant::now();
        let publication = Store::resolve_upload(&b, actions, true).unwrap();
        let (next, page) = (publication.budget(),publication.page());
        let elapsed = start.elapsed();
        let page = page.unwrap();
        assert_eq!(
            next.transactions
                .iter()
                .filter(|t| t.memo == "text")
                .count(),
            count
        );
        println!(
            "rows={size} selected={count} local={local:?} resolve={elapsed:?} groups={}",
            page[0]["groups"].as_array().unwrap().len()
        );
    }
}

#[test]
fn publication_rejects_a_stale_revision_and_borrows_the_current_saved_row() {
    let (_dir, mut store, binding) = fixture();
    let stale = store.status().unwrap();
    commit(&mut store, json!([form(json!({"id":"t","memo":"current"}))]));
    assert!(store.publication_prefix(&stale, &binding.base).is_err());
    let (saved, status) = store.publication_view().unwrap();
    assert!(matches!(saved, std::borrow::Cow::Borrowed(_)));
    assert_eq!(saved.transactions[0].memo, "current");
    let (cut, page) = store.publication_prefix(&status, &binding.base).unwrap();
    assert_eq!(cut, status.revision);
    assert_eq!(page.as_array().unwrap().len(), 1);
}

#[test]
fn scalar_edits_reuse_only_the_matching_day_and_preserve_the_receivers_balance() {
    use urbudget_core::{engine,calendar::CalculationContext};
    let (_dir,mut store,b)=fixture();
    for (value,day) in [("one","2026-10-05"),("two","2026-10-05"),("two","2026-10-25")] {
        let token=store.status().unwrap().token;
        let (edit,summary)=store.edit_steps(&token,serde_json::from_value(json!([form(json!({"id":"t","memo":value}))])).unwrap(),
            "2026-10",Some("2026-10"),Some(day)).unwrap();
        assert_eq!(edit.patch.transactions.as_ref().unwrap().upsert.len(),1);
        let saved=store.saved().unwrap().0;
        let context=CalculationContext::new("2026-10",day).unwrap();
        assert_eq!(json!(summary),json!(engine::calculate_in(&saved,"2026-10",&context).unwrap()));
        assert_eq!(summary.accounts[0].balance,-100);
    }
    let (installed,owners,page)=Store::resolve_page(&b.base,store.ordered_publication().unwrap(),&Default::default()).unwrap();
    assert_eq!(page.as_array().unwrap().len(),3);
    assert!(page.as_array().unwrap().iter().all(|s| s["groups"].as_array().unwrap().len()==1));
    let (receiver,received)=Store::install_page(b.base,page,Default::default()).unwrap();
    assert_eq!(receiver,installed);
    assert_eq!(owners,received);
    assert_eq!(receiver.transactions[0].memo,"two");
    assert_eq!(receiver.transactions[0].amount,-100);
}

#[test]
fn month_only_never_reads_the_host_clock_for_statement_balances() {
    use urbudget_core::{engine,calendar::CalculationContext,domain::Cleared};
    let (_dir,_store,mut binding)=fixture();
    let b=&mut binding.base;
    b.transactions[0].date="2099-01-10".into();
    b.transactions[0].status=Cleared::Cleared;
    let compute=|context:&CalculationContext|engine::calculate_in(b,"2099-01",context).unwrap().accounts[0].cleared_through_today;
    assert_eq!(compute(&CalculationContext::month_only("2099-01","2099-01").unwrap()),None);
    assert_eq!(compute(&CalculationContext::new("2099-01","2099-01-09").unwrap()),Some(0));
    assert_eq!(compute(&CalculationContext::new("2099-01","2099-01-10").unwrap()),None);
}

#[test]
#[ignore="release-mode one-row save and verified publication timings"]
fn one_memo_at_scale() {
    for size in [1000,10_000,50_000] {
        let (_dir,_store,mut b)=fixture();
        let row=b.base.transactions.pop().unwrap();
        b.base.transactions=(0..size).map(|i|{let mut t=row.clone();t.id=format!("t{i}");t}).collect();
        for linked in [false,true] {
            let folder=tempfile::tempdir().unwrap();
            let mut s=Store::open(&folder.path().join("bench.db")).unwrap();
            b.base=save(&mut s,&b.base);
            b.acknowledged_local_revision=s.status().unwrap().revision;
            if linked {s.bind_sync(&b).unwrap();}
            let start=std::time::Instant::now();
            commit(&mut s,json!([form(json!({"id":"t0","memo":"text"}))]));
            let elapsed=start.elapsed();
            assert_eq!(s.saved().unwrap().0.transactions.iter().filter(|t|t.memo=="text").count(),1);
            if linked {
                let edits=s.ordered_publication().unwrap();
                let start=std::time::Instant::now();
                let publication=Store::resolve_upload(&b,edits,true).unwrap();
                let page=publication.page();
                let resolve=start.elapsed();
                let page=page.unwrap();
                let bytes=serde_json::to_vec(&page).unwrap().len();
                assert!(bytes<512 && page[0]["groups"].as_array().unwrap().len()==1);
                println!("rows={size} linked={elapsed:?} resolve={resolve:?} bytes={bytes}");
            } else {println!("rows={size} unlinked={elapsed:?}");}
        }
    }
}
