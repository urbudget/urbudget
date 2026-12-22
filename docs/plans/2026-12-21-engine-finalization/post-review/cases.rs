// Included after the maintained SQLite fixture by check.sh.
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
        let (next, _, page, _) = Store::resolve_upload(&b, actions, true).unwrap();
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
