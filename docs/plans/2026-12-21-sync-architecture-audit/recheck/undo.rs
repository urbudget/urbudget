// Included after the core's atomic_operations.rs fixture by standalone.sh.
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
