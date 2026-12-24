//! Exercise the production write boundary, durable journal and reducer together.
use serde_json::json;
use urbudget_core::{
    domain::{Budget, Cleared},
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
        "assignments":[], "categories":[{"id":"food","name":"Food","group":"Living","target":0}],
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
fn replay(s: &mut Store, head: &Budget) -> Budget {
    let (b, status) = s.saved().unwrap();
    let binding = s.sync_binding().unwrap().unwrap();
    let result = s
        .apply_pending_actions(&status.token, Some(&binding.base), &b, head)
        .unwrap();
    assert!(result.conflicts.is_empty());
    urbudget_core::domain::validate(&result.budget).unwrap();
    result.budget
}
#[test]
fn failed_append_rolls_back_budget_and_dirty_bit() {
    let (dir, mut s, b) = fixture();
    let other = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
    other.execute_batch("CREATE TRIGGER fail BEFORE INSERT ON sync_authored BEGIN SELECT RAISE(ABORT,'simulated disk full'); END;").unwrap();
    let status = s.status().unwrap();
    let mut edit = b.base.clone();
    edit.name = "Pending".into();
    assert!(s
        .save(&edit, &status.token)
        .unwrap_err()
        .contains("simulated disk full"));
    drop(other);
    drop(s);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    assert_eq!(s.saved().unwrap().0, b.base);
    assert!(!s.has_pending_edits().unwrap());
    assert!(!s.sync_dirty().unwrap());
}
#[test]
fn unsent_undo_cancels_but_a_frozen_inverse_survives_acceptance() {
    let (dir, mut s, b) = fixture();
    let mut edit = b.base.clone();
    edit.name = "First".into();
    save(&mut s, &edit);
    let token = s.status().unwrap().token;
    s.edit_patch(&token, urbudget_core::patch::Patch::diff(&edit, &b.base))
        .unwrap();
    assert!(!s.has_pending_edits().unwrap());
    assert!(!s.sync_dirty().unwrap());
    let mut head = b.base.clone();
    head.name = "Other".into();
    assert_eq!(replay(&mut s, &head), head);
    save(&mut s, &edit);
    let (_, receipt) = prepare_page(&mut s, &b, false);
    let token = s.status().unwrap().token;
    s.edit_patch(&token, urbudget_core::patch::Patch::diff(&edit, &b.base))
        .unwrap();
    drop(s);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        2
    );
    s.acknowledge_upload("page", "immutable", Some("2"), &receipt)
        .unwrap();
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        1
    );
    assert_eq!(replay(&mut s, &head).name, "Other");
}
#[test]
fn conversion_keeps_a_dirty_older_file_when_a_new_edit_is_saved_first() {
    let (dir, mut s, b) = fixture();
    let mut old = b.base.clone();
    old.name = "Offline edit".into();
    save(&mut s, &old);
    // Remove the new journal to reproduce the state of a pre-upgrade writer.
    let connection = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
    urbudget_core::test_support::register_current_writer(&connection).unwrap();
    connection.execute("DELETE FROM sync_authored", []).unwrap();
    // A modern binding must fail closed before either a push or another save.
    let status = s.status().unwrap();
    assert!(s
        .publication_prefix(&status, &b.base)
        .unwrap_err()
        .contains("JOURNAL_MISSING"));
    let mut next = old.clone();
    next.name = "Must not overwrite".into();
    assert!(s
        .save(&next, &status.token)
        .unwrap_err()
        .contains("JOURNAL_MISSING"));
    assert_eq!(s.saved().unwrap().0, old);
    assert!(!s.has_pending_edits().unwrap());
    let mut legacy = b.clone();
    legacy.acknowledged_local_revision = -1;
    s.bind_sync(&legacy).unwrap();
    old.transactions[0].memo = "New edit".into();
    save(&mut s, &old);
    let mut head = b.base.clone();
    head.accounts[0].name = "Other".into();
    old.accounts = head.accounts.clone();
    assert_eq!(replay(&mut s, &head), old);
}
#[test]
fn restart_and_rejection_do_not_turn_a_projection_into_an_edit() {
    let (dir, mut s, mut b) = fixture();
    let mut edit = b.base.clone();
    edit.transactions[0].memo = "Local".into();
    save(&mut s, &edit);
    let journal = s.ordered_publication().unwrap();
    let mut head = b.base.clone();
    head.transactions[0].status = Cleared::Cleared;
    let provisional = replay(&mut s, &head);
    b.base = head.clone();
    b.remote_version = "2".into();
    let token = s.status().unwrap().token;
    s.save_merge_with_notices(&provisional, &token, &b, None, &[])
        .unwrap();
    prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page", "immutable", None, &json!({"accepted":false}))
        .unwrap();
    drop(s);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    assert_eq!(s.ordered_publication().unwrap(), journal);
    head.transactions[0].status = Cleared::Uncleared;
    assert_eq!(replay(&mut s, &head), edit);
}
#[test]
fn a_clear_cannot_follow_a_move_away_and_back() {
    let (_dir, mut s, b) = fixture();
    let (_peer, mut peer, _) = fixture();
    let mut edit = b.base.clone();
    edit.transactions[0].memo = "Survives".into();
    edit.transactions[0].status = Cleared::Cleared;
    save(&mut s, &edit);
    let mut moved = b.base;
    moved.transactions[0].account_id = "card".into();
    let token = peer.status().unwrap().token;
    peer.save_checked(&moved, &token).unwrap();
    moved = peer.saved().unwrap().0;
    moved.transactions[0].account_id = "cash".into();
    let token = peer.status().unwrap().token;
    peer.save_checked(&moved, &token).unwrap();
    moved = peer.saved().unwrap().0;
    let result = replay(&mut s, &moved);
    assert_eq!(result.transactions[0].memo, "Survives");
    assert_eq!(result.transactions[0].status, Cleared::Uncleared);
}
#[test]
fn independent_line_amounts_recompute_the_signed_total_in_either_order() {
    for i in 0..2 {
        let (_dir, mut s, b) = fixture();
        let mut edit = b.base.clone();
        edit.transactions[0].splits[i].amount -= 20;
        edit.transactions[0].amount -= 20;
        save(&mut s, &edit);
        let mut head = b.base;
        head.transactions[0].splits[1 - i].amount -= 30;
        head.transactions[0].amount -= 30;
        let result = replay(&mut s, &head);
        assert_eq!(result.transactions[0].amount, -150);
    }
}

#[test]
fn instructions_name_only_touched_fields_and_stable_line_ids() {
    let (_dir, mut s, b) = fixture();
    let mut edit = b.base;
    edit.transactions[0].status = Cleared::Cleared;
    save(&mut s, &edit);
    edit.accounts[0].name = "Everyday".into();
    edit.categories[0].target = 75;
    edit.transactions[0].splits[0].amount = -55;
    edit.transactions[0].amount = -95;
    save(&mut s, &edit);
    let edits = s.ordered_publication().unwrap();
    assert_eq!(
        edits[0]["transactions"]["t"],
        json!({"status":{"set":"cleared"}})
    );
    assert_eq!(
        edits[1]["accounts"]["cash"],
        json!({"name":{"set":"Everyday"}})
    );
    assert_eq!(edits[1]["categories"]["food"], json!({"target":{"set":75}}));
    let lines = &edits[1]["transactions"]["t"]["splits"]["rows"]["edits"];
    assert_eq!(
        lines,
        &json!({"lg-first":{"object":{"amount":{"set":-55}}}})
    );
    assert!(!edits.to_string().contains("Shop"));
}

#[test]
fn upgrade_fences_a_writer_even_if_it_had_the_file_open() {
    for version in [12i64, 13] {
        let (dir, mut s, b) = fixture();
        let old = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
        old.create_scalar_function(
            "urbudget_storage_protocol",
            0,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8,
            move |_| Ok(version),
        )
        .unwrap();
        let mut cached = old
            .prepare("UPDATE metadata SET name='Stale' WHERE id=1")
            .unwrap();
        let mut edit = b.base;
        edit.name = "Ordered".into();
        save(&mut s, &edit);
        assert!(cached
            .execute([])
            .unwrap_err()
            .to_string()
            .contains("newer UrBudget storage writer"));
        assert_eq!(s.saved().unwrap().0, edit);
        assert_eq!(
            s.ordered_publication().unwrap().as_array().unwrap().len(),
            1
        );
    }
}

#[test]
fn sparse_commands_run_in_order_inside_one_save_and_never_recreate_an_absent_id() {
    use urbudget_core::commands::Step;
    let (_dir, mut s, b) = fixture();
    let step = |fields| Step::Command {
        method: "saveTransaction".into(),
        params: json!({"transaction":fields,"removeFields":[]}),
    };
    let token = s.status().unwrap().token;
    let valid = step(json!({"id":"t","memo":"Edited"}));
    let bad = step(json!({"id":"missing","status":"cleared"}));
    assert!(s
        .edit_steps(&token, vec![valid.clone(), bad], "2026-10", None, None)
        .is_err());
    assert_eq!(s.saved().unwrap().0, b.base);
    assert!(!s.has_pending_edits().unwrap());
    s.edit_steps(
        &token,
        vec![valid, step(json!({"id":"t","status":"cleared"}))],
        "2026-10",
        None,
        None,
    )
    .unwrap();
    let queue = s.ordered_publication().unwrap();
    assert_eq!(queue.as_array().unwrap().len(), 1);
    assert_eq!(
        queue[0]["transactions"]["t"],
        json!({"memo":{"set":"Edited"}})
    );
    assert_eq!(
        queue[0]["then"][0]["transactions"]["t"],
        json!({"status":{"set":"cleared"}})
    );
    assert!(!queue.to_string().contains("Shop"));
    let mut expected = b.base.clone();
    expected.transactions[0].memo = "Edited".into();
    expected.transactions[0].status = Cleared::Cleared;
    assert_eq!(s.saved().unwrap().0, expected);
    assert_eq!(
        Store::apply_actions(&b.base, queue.clone()).unwrap(),
        expected
    );
    let mut deleted = b.base;
    deleted.transactions.clear();
    assert_eq!(Store::apply_actions(&deleted, queue).unwrap(), deleted);
}

#[test]
fn a_receipt_across_a_gap_does_not_advance_the_cursor_or_reauthor_the_optimistic_view() {
    let (dir, mut s, mut b) = fixture();
    let mut optimistic = b.base.clone();
    optimistic.transactions[0].status = Cleared::Cleared;
    save(&mut s, &optimistic);
    let (_, receipt) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page", "immutable", Some("3"), &receipt)
        .unwrap();
    drop(s);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    assert!(s.sync_dirty().unwrap());
    let mut gap = s.sync_binding().unwrap().unwrap();
    assert!(gap.writers.gap.take().is_some());
    assert_eq!(gap, b);
    assert!(!s.has_pending_edits().unwrap());
    let token = s.status().unwrap().token;
    b.remote_version = "2".into();
    b.base.transactions[0].memo = "Other device".into();
    assert_eq!(replay(&mut s, &b.base), b.base);
    assert!(s
        .save_merge_with_notices(&b.base, &token, &b, None, &[])
        .unwrap_err()
        .contains("SYNC_GAP"));
    assert_eq!(s.saved().unwrap().0, optimistic);
    optimistic.name = "Later edit".into();
    save(&mut s, &optimistic);
    b.remote_version = "3".into();
    b.base.transactions[0].status = Cleared::Cleared;
    let projected = replay(&mut s, &b.base);
    let token = s.status().unwrap().token;
    s.save_merge_with_notices(&projected, &token, &b, None, &[])
        .unwrap();
    assert_eq!(projected.name, "Later edit");
    assert_eq!(projected.transactions, b.base.transactions);
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        1
    );
    assert!(s.sync_dirty().unwrap());
}

#[test]
fn page_validation_rejects_unknown_edits_and_never_echoes_a_received_action() {
    let (_dir, mut s, b) = fixture();
    let mut memo = b.base.clone();
    memo.transactions[0].memo = "Receipt".into();
    save(&mut s, &memo);
    let action = &s.ordered_publication().unwrap()[0];
    let mut future = action.clone();
    future["version"] = json!(99);
    assert!(Store::apply_actions(&b.base, json!([action, future])).is_err());
    assert_eq!(
        Store::apply_actions(&b.base, json!([action, action])).unwrap(),
        memo
    );
    let (_other, mut reader, mut head) = fixture();
    head.base = memo.clone();
    head.remote_version = "2".into();
    let token = reader.status().unwrap().token;
    reader
        .receive_actions(&memo, &token, &head, &[], false)
        .unwrap();
    assert!(!reader.has_pending_edits().unwrap());
    assert!(!reader.sync_dirty().unwrap());
    assert_eq!(reader.saved().unwrap().0, memo);
}

#[test]
fn independent_writers_have_the_same_result_for_all_orders_and_page_boundaries() {
    let mut edits = Vec::new();
    let mut original = None;
    for index in 0..3 {
        let (_dir, mut s, b) = fixture();
        original = Some(b.base.clone());
        let mut row = b.base;
        match index {
            0 => row.transactions[0].status = Cleared::Cleared,
            1 => row.transactions[0].memo = "A".into(),
            _ => row.transactions[0].memo = "B".into(),
        }
        save(&mut s, &row);
        edits.push(s.ordered_publication().unwrap()[0].clone());
    }
    let base = original.unwrap();
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let pages = order.map(|index| edits[index].clone());
        let result = Store::apply_actions(&base, json!(pages)).unwrap();
        for split in 1..3 {
            let start = Store::apply_actions(&base, json!(pages[..split])).unwrap();
            assert_eq!(
                Store::apply_page(start, json!(pages[split..])).unwrap(),
                result
            );
        }
        let last = order.into_iter().rfind(|&n| n != 0).unwrap();
        assert_eq!(
            result.transactions[0].memo,
            if last == 1 { "A" } else { "B" }
        );
        assert_eq!(result.transactions[0].status, Cleared::Cleared);
        assert_eq!(result.transactions[0].splits, base.transactions[0].splits);
    }
}

#[test]
fn explicit_empty_and_absent_lists_survive_delivery() {
    let (_dir, mut s, b) = fixture();
    let mut with_list = b.base.clone();
    with_list.extra.insert("payees".into(), json!([]));
    save(&mut s, &with_list);
    let edits = s.ordered_publication().unwrap();
    assert_eq!(Store::apply_actions(&b.base, edits.clone()).unwrap(), with_list);
    let (created, owners, _) = Store::resolve_page(&b.base, edits.clone(), &Default::default()).unwrap();
    assert_eq!(created, with_list);
    assert!(owners.contains_key("extras/payees/~order"));
    let mut peer = b.base.clone();
    peer.extra.insert("payees".into(), json!([{"id":"p","name":"Cafe"}]));
    assert_eq!(Store::apply_actions(&peer, edits).unwrap(), peer);
    save(&mut s, &b.base);
    let queue = s.ordered_publication().unwrap();
    let (removed, _, _) = Store::resolve_page(&b.base, queue.clone(), &Default::default()).unwrap();
    assert_eq!(removed, b.base);
    assert_eq!(Store::apply_actions(&peer, queue).unwrap(), peer);
}

// A test transport that freezes exactly what the real uploader freezes.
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
    let writer = if checkpoint {
        "effects-base-1"
    } else {
        "effects-1"
    };
    s.prepare_upload(&UploadIntent {
        operation_id:"page".into(), identity:b.identity.clone(),expected_version:b.remote_version.clone(),
        local_revision:cut, candidate, manifest:json!({"kind":"update","editIds":ids,"payload":{"context":{"writer":writer}}}),
        payload:vec![42],metadata:"sealed".into(),digest:"immutable".into(),
    },&status.token).unwrap();
    (actions, json!({"edits":edits}))
}

#[test]
fn a_deliberate_reversal_keeps_both_ids_and_missing_or_swapped_receipts_retire_nothing() {
    let (dir, mut s, b) = fixture();
    let mut first = b.base.clone();
    first.name = "changed".into();
    save(&mut s, &first);
    save(&mut s, &b.base);
    let (page, valid) = prepare_page(&mut s, &b, true);
    let ids = &valid["edits"];
    assert_eq!(ids.as_array().unwrap().len(), 2);
    assert_ne!(ids[0]["id"], ids[1]["id"]);
    for bad in [
        json!({}),
        json!({"edits":[ids[0]]}),
        json!({"edits":[ids[1],ids[0]]}),
        json!({"edits":[ids[0],ids[0]]}),
        json!({"edits":[ids[0],{"id":ids[1]["id"],"ordinal":9}]}),
    ] {
        assert!(s
            .acknowledge_upload("page", "immutable", Some("2"), &bad)
            .is_err());
        assert_eq!(s.ordered_publication().unwrap(), page);
        assert_eq!(s.sync_binding().unwrap().unwrap(), b);
    }
    drop(s);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    save(&mut s, &first);
    for _ in 0..2 {
        s.acknowledge_upload("page", "immutable", Some("2"), &valid)
            .unwrap();
    }
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        1
    );
    let confirmed = s.sync_binding().unwrap().unwrap();
    assert_eq!(confirmed.writers.confirmed["name"], ids[1]["id"]);
    assert_eq!(confirmed.base, b.base);
    assert!(s.sync_dirty().unwrap());
}

#[test]
fn a_long_offline_queue_freezes_only_the_first_page_of_whole_edits() {
    let (_dir, mut s, b) = fixture();
    let mut next = b.base.clone();
    for n in 1..=513 {
        next.name = format!("save {n}");
        next.transactions[0].memo = n.to_string();
        save(&mut s, &next);
    }
    let all = s.ordered_publication().unwrap();
    let list = all.as_array().unwrap();
    assert_eq!(list.len(), 513);
    let mut expected_writers = Default::default();
    let expected =
        Store::apply_tracked(b.base.clone(), all.clone(), &mut expected_writers).unwrap();
    assert_eq!(expected, next);
    for width in [1, 31, 32, 33, 511, 512, 513] {
        let mut state = b.base.clone();
        let mut owners = Default::default();
        for group in list.chunks(width) {
            state = Store::apply_tracked(state, json!(group), &mut owners).unwrap();
            // Round-trip the complete checkpoint at every cut.
            (state, owners) =
                serde_json::from_slice(&serde_json::to_vec(&(state, owners)).unwrap()).unwrap();
        }
        assert_eq!(state, next, "page size {width}");
        assert_eq!(owners, expected_writers, "page size {width}");
        assert_eq!(
            s.ordered_publication().unwrap(),
            all,
            "remote replay must not write back"
        );
    }
    let (page, valid) = prepare_page(&mut s, &b, false);
    assert_eq!(page.as_array().unwrap().len(), 512);
    s.acknowledge_upload("page", "immutable", Some("2"), &valid)
        .unwrap();
    let binding = s.sync_binding().unwrap().unwrap();
    assert_eq!(binding.base.name, "save 512");
    assert_eq!(binding.base.transactions[0].memo, "512");
    assert_eq!(
        s.ordered_publication().unwrap().as_array().unwrap().len(),
        1
    );
    assert_eq!(s.saved().unwrap().0, next);
    assert_eq!(replay(&mut s, &binding.base), next);
    assert!(s.sync_dirty().unwrap());
}

#[test]
fn guarded_history_is_atomic_across_gaps_restart_and_writer_checkpoint() {
    for gap in [false, true] {
        let (dir, mut s, b) = fixture();
        let mut local = b.base.clone();
        local.name = "mine".into();
        local.transactions[0].memo = "mine".into();
        save(&mut s, &local);
        let (page, valid) = prepare_page(&mut s, &b, !gap);
        let mut owners = Default::default();
        let head = Store::apply_tracked(b.base.clone(), page.clone(), &mut owners).unwrap();
        let undo = urbudget_core::patch::Patch::diff(&local, &b.base);
        if !gap {
            s.edit_patch(&s.status().unwrap().token, undo.clone())
                .unwrap();
        }
        s.acknowledge_upload(
            "page",
            "immutable",
            Some(if gap { "3" } else { "2" }),
            &valid,
        )
        .unwrap();
        drop(s);
        let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
        if gap {
            s.edit_patch(&s.status().unwrap().token, undo).unwrap();
        }
        let reversal = s.ordered_publication().unwrap();
        assert_eq!(reversal[0]["requires"]["name"], page[0]["actionId"]);
        let wire = serde_json::to_vec(&owners).unwrap();
        let mut restored = serde_json::from_slice(&wire).unwrap();
        let applied = Store::apply_tracked(head.clone(), reversal.clone(), &mut restored).unwrap();
        assert_eq!(applied, b.base);
        let (_other, mut peer, _) = fixture();
        let mut later = b.base.clone();
        later.transactions[0].memo = "later".into();
        save(&mut peer, &later);
        later.transactions[0].memo = "mine".into();
        save(&mut peer, &later);
        let aba = Store::apply_tracked(
            head.clone(),
            peer.ordered_publication().unwrap(),
            &mut owners,
        )
        .unwrap();
        assert_eq!(aba, head);
        let prior = owners.clone();
        assert_eq!(
            Store::apply_tracked(aba, reversal, &mut owners).unwrap(),
            head
        );
        assert_eq!(owners, prior, "no partial inverse or writer change");
    }
}

#[test]
fn undo_insert_cannot_erase_a_later_edit_to_a_child() {
    let (_dir, mut s, b) = fixture();
    let mut local = b.base.clone();
    let mut t = local.transactions[0].clone();
    t.id = "new/row~1".into();
    local.transactions.push(t);
    save(&mut s, &local);
    let (page, valid) = prepare_page(&mut s, &b, false);
    s.acknowledge_upload("page", "immutable", Some("2"), &valid)
        .unwrap();
    let confirmed = s.sync_binding().unwrap().unwrap();
    s.edit_patch(
        &s.status().unwrap().token,
        urbudget_core::patch::Patch::diff(&local, &b.base),
    )
    .unwrap();
    let undo = s.ordered_publication().unwrap();
    let (_peer, mut peer, _) = fixture();
    save(&mut peer, &local);
    let mut peer_binding = b.clone();
    peer_binding.base = local.clone();
    peer_binding.acknowledged_local_revision = peer.status().unwrap().revision;
    peer.bind_sync(&peer_binding).unwrap();
    local.transactions[1].memo = "keep".into();
    save(&mut peer, &local);
    let mut owners = confirmed.writers.confirmed;
    assert_eq!(owners["transactions/new~1row~01"], page[0]["actionId"]);
    let head = Store::apply_tracked(
        confirmed.base,
        peer.ordered_publication().unwrap(),
        &mut owners,
    )
    .unwrap();
    assert_eq!(
        Store::apply_tracked(head, undo, &mut owners).unwrap(),
        local
    );
}

#[test]
fn a_queued_edit_has_one_stable_id_even_if_reopened_before_delivery() {
    let (dir, mut s, b) = fixture();
    let mut next = b.base.clone();
    next.transactions[0].memo = "legacy".into();
    next.accounts.reverse();
    save(&mut s, &next);
    let first = s.ordered_publication().unwrap();
    drop(s);
    let path = dir.path().join("budget.db");
    let mut reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.ordered_publication().unwrap(), first);
    assert_eq!(Store::apply_actions(&b.base, first.clone()).unwrap(), next);
    assert_eq!(
        first[0]["transactions"]["t"],
        json!({"memo":{"set":"legacy"}})
    );
    let (_, receipt) = prepare_page(&mut reopened, &b, false);
    reopened
        .acknowledge_upload("page", "immutable", Some("2"), &receipt)
        .unwrap();
    assert!(!reopened.sync_dirty().unwrap());
}

#[test]
fn all_local_replacement_writers_author_the_same_indivisible_fields() {
    let mut expected = None;
    for writer in 0..6 {
        let (_dir, mut s, b) = fixture();
        let mut next = b.base.clone();
        next.name = "renamed".into();
        next.transactions[0].memo = "a".into();
        next.accounts[0].name = "wallet".into();
        next.categories[0].target = 29;
        next.extra
            .insert("payees".into(), json!([{"id":"p","name":"Cafe"}]));
        let token = s.status().unwrap().token;
        match writer {
            0 => {
                s.save(&next, &token).unwrap();
            }
            1 => {
                s.save_checked(&next, &token).unwrap();
            }
            2 => {
                s.save_reviewed(&next, &token).unwrap();
            }
            3 => {
                s.edit_whole(&token, next.clone()).unwrap();
            }
            4 => {
                s.edit(&token, |_| Ok(next.clone()), |_| Ok(())).unwrap();
            }
            _ => {
                s.restore_backup(&next, &token).unwrap();
            }
        }
        let mut actions = s.ordered_publication().unwrap();
        assert_eq!(actions.as_array().unwrap().len(), 1);
        assert_eq!(
            Store::apply_actions(&b.base, actions.clone()).unwrap(),
            s.saved().unwrap().0
        );
        assert!(actions[0]
            .as_object_mut()
            .unwrap()
            .remove("actionId")
            .is_some());
        assert_eq!(actions[0]["transactions"]["t"], json!({"memo":{"set":"a"}}));
        assert_eq!(
            actions[0]["accounts"]["cash"],
            json!({"name":{"set":"wallet"}})
        );
        assert_eq!(
            actions[0]["categories"]["food"],
            json!({"target":{"set":29}})
        );
        if let Some(prev) = &expected {
            assert_eq!(prev, &actions);
        } else {
            expected = Some(actions);
        }
    }
}

#[test]
fn assignment_and_signed_movements_remain_distinct_across_every_cut() {
    use urbudget_core::commands::Step;
    let (_dir, mut store, binding) = fixture();
    for command in [
        json!({"type":"assignAmount","month":"2026-10","categoryId":"food","amount":1000}),
        json!({"type":"moveMoney","month":"2026-10","from":"food","to":"__rta","amount":150}),
        json!({"type":"moveMoney","month":"2026-10","from":"food","to":"__rta","amount":50}),
    ] {
        let step = Step::Command {
            method: "workflow".into(),
            params: json!({"action":command}),
        };
        let token = store.status().unwrap().token;
        store
            .edit_steps(&token, vec![step], "2026-10", Some("2026-10"), None)
            .unwrap();
    }
    let page = store.ordered_publication().unwrap();
    assert_eq!(page[0]["funding"][0]["kind"], "set");
    assert_eq!(page[1]["funding"][0]["kind"], "move");
    assert_eq!(page[1]["funding"][0]["amount"], 150);
    assert!(page[1]["patch"].get("assignments").is_none());
    let mut writers = Default::default();
    let expected = Store::apply_tracked(binding.base.clone(), page.clone(), &mut writers).unwrap();
    assert_eq!(expected.assignments[0].amount, 800);
    let list = page.as_array().unwrap();
    for cut in 0..=list.len() {
        let mut w = Default::default();
        let mid = Store::apply_tracked(binding.base.clone(), json!(&list[..cut]), &mut w).unwrap();
        let checkpoint = serde_json::from_value(json!(mid)).unwrap();
        let actual = Store::apply_tracked(checkpoint, json!(&list[cut..]), &mut w).unwrap();
        assert_eq!((actual, w), (expected.clone(), writers.clone()));
    }
    let mut different = page[1].clone();
    different["funding"][0]["amount"] = json!(200);
    assert!(Store::apply_actions(&binding.base, json!([page[1], different])).is_err());
}

#[test]
fn receipt_proofs_must_match_the_original_order() {
    let manifest = json!({"editIds":["a","b"],"editProofs":["p","q"]});
    let mut receipt = json!({"edits":[{"id":"a","ordinal":0},{"id":"b","ordinal":1}]});
    assert!(Store::verify_edit_receipts(&manifest, &receipt).is_err());
    receipt["editProofs"] = json!(["q", "p"]);
    assert!(Store::verify_edit_receipts(&manifest, &receipt).is_err());
    receipt["editProofs"] = json!(["p", "q"]);
    Store::verify_edit_receipts(&manifest, &receipt).unwrap();
}

#[test]
fn a_purchase_and_removal_of_its_previously_empty_account_remain_readable_in_either_order() {
    let (_dir, mut buyer, binding) = fixture();
    let (_other, mut closer, _) = fixture();
    let mut budget = binding.base.clone();
    let mut purchase = budget.transactions[0].clone();
    purchase.id = "after".into();
    purchase.account_id = "card".into();
    budget.transactions.push(purchase);
    save(&mut buyer, &budget);
    let mut closed = binding.base.clone();
    closed.accounts.retain(|a| a.id != "card");
    save(&mut closer, &closed);
    let purchase = buyer.ordered_publication().unwrap()[0].clone();
    let close = closer.ordered_publication().unwrap()[0].clone();
    for pair in [[&purchase, &close], [&close, &purchase]] {
        let expected = Store::apply_actions(&binding.base, json!(pair)).unwrap();
        assert_eq!(expected.transactions.len(), 2);
        assert!(expected.accounts.iter().any(|a| a.id == "card"));
        let mid = Store::apply_actions(&binding.base, json!([pair[0]])).unwrap();
        assert_eq!(
            Store::apply_actions(&mid, json!([pair[1]])).unwrap(),
            expected
        );
    }
}

#[test]
fn batch_of_set_move_and_patch_keeps_explicit_order() {
    let (_dir, mut store, binding) = fixture();
    let steps=serde_json::from_value(json!([
        {"method":"workflow","params":{"action":{"type":"assignAmount","month":"2026-10","categoryId":"food","amount":1000}}},
        {"method":"workflow","params":{"action":{"type":"moveMoney","month":"2026-10","from":"food","to":"__rta","amount":150}}},
        {"patch":{"assignments":{"upsert":[{"categoryId":"food","month":"2026-10","amount":575}]}}}
    ])).unwrap();
    let token = store.status().unwrap().token;
    store
        .edit_steps(&token, steps, "2026-10", Some("2026-10"), None)
        .unwrap();
    let page = store.ordered_publication().unwrap();
    assert_eq!(page.as_array().unwrap().len(), 1);
    let kinds: Vec<_> = std::iter::once(&page[0])
        .chain(page[0]["then"].as_array().unwrap())
        .flat_map(|op|op["funding"].as_array().unwrap())
        .map(|f| &f["kind"])
        .collect();
    assert_eq!(json!(kinds), json!(["set", "move", "set"]));
    assert_eq!(
        Store::apply_actions(&binding.base, page)
            .unwrap()
            .assignments[0]
            .amount,
        575
    );
}

/// The released app closed during an upload, was used again, and then updated: nothing in its
/// file is journaled. The first save there, still offline, keeps every edit.
#[test]
fn an_unfinished_upload_from_the_released_app_does_not_refuse_the_next_save() {
    let (dir, mut s, b) = fixture();
    let mut edit = b.base.clone();
    edit.name = "Being sent".into();
    save(&mut s, &edit);
    let status = s.status().unwrap();
    s.prepare_upload(&UploadIntent {
        operation_id: "released".into(), identity: b.identity.clone(), expected_version: b.remote_version.clone(),
        local_revision: status.revision, candidate: edit.clone(), manifest: json!({"kind":"update","payload":{"context":{}}}),
        payload: vec![42], metadata: "sealed".into(), digest: "immutable".into(),
    }, &status.token).unwrap();
    edit.accounts[0].name = "Used again".into();
    save(&mut s, &edit);
    drop(s);
    // What the released app leaves: no journal, and none of the writer that keeps one.
    let file = rusqlite::Connection::open(dir.path().join("budget.db")).unwrap();
    urbudget_core::test_support::register_current_writer(&file).unwrap();
    let guards: Vec<String> = file.prepare("SELECT name FROM sqlite_master WHERE type='trigger' AND name GLOB 'storage_v*'").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    for name in guards { file.execute_batch(&format!("DROP TRIGGER \"{name}\"")).unwrap(); }
    file.execute("DELETE FROM sync_authored", []).unwrap();
    drop(file);
    let mut s = Store::open(&dir.path().join("budget.db")).unwrap();
    edit.categories[0].target = 75;
    save(&mut s, &edit);
    assert_eq!(s.ordered_publication().unwrap().as_array().unwrap().len(), 3);
    // Another device's edit won, so the old upload is refused and all three go out after it.
    s.acknowledge_upload("released", "immutable", None, &json!({"accepted":false})).unwrap();
    let mut head = b.base.clone();
    head.transactions[0].memo = "Elsewhere".into();
    edit.transactions[0].memo = "Elsewhere".into();
    assert_eq!(replay(&mut s, &head), edit);
}

#[test]
fn unsupported_pending_journal_is_left_intact() {
    let (dir, store, _) = fixture();
    drop(store);
    let path = dir.path().join("budget.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    urbudget_core::test_support::register_current_writer(&db).unwrap();
    db.execute_batch("DROP TRIGGER IF EXISTS storage_v14_metadata_INSERT;").unwrap();
    let raw = br#"{"seen":{},"changes":{}}"#;
    db.execute("INSERT INTO sync_authored(revision,body) VALUES (123,?1)", [raw.as_slice()]).unwrap();
    let err = Store::open(&path).err().expect("preview journal must be fenced");
    assert!(err.contains("UPDATE_REQUIRED"), "{err}");
    let body: Vec<u8> = db.query_row("SELECT body FROM sync_authored WHERE revision=123", [], |r| r.get(0)).unwrap();
    assert_eq!(body, raw);
}
