//! Historical merger behavior only. Current writer coverage lives in atomic_operations.
use serde_json::{json, Value};
use urbudget_core::{
    domain::{self, Budget, Cleared},
    sync_changes::describe,
    sync_merge::{merge_automatic, merge_publication},
};

fn base() -> Budget {
    let b = serde_json::from_value(json!({
        "name":"Home","currency":"USD","schemaVersion":3,
        "accounts":(["cash","savings","other"].map(|id| json!({
            "id":id, "name":id, "kind":"cash", "openingBalance":0,"archived":false
        }))),
        "categories":(["food","fuel"].map(|id| json!({"id":id,"name":id,"group":"Everyday","target":0}))),
        "transactions":[{"id":"t","date":"2026-10-12","accountId":"cash","amount":-100,
            "payee":"Shop","memo":"","status":"uncleared","splits":[{"amount":-100,"categoryId":"food"}]}],
        "assignments":[{"categoryId":"food","month":"2026-10","amount":100}],
        "settings":{"left":false,"right":false,"retired":"old"}
    })).unwrap();
    domain::validate(&b).unwrap();
    b
}

fn both(b: &Budget, l: &Budget, r: &Budget, check: impl Fn(&Budget)) {
    for (pending, accepted) in [(l, r), (r, l)] {
        domain::validate(pending).unwrap();
        domain::validate(accepted).unwrap();
        let declared = describe(Some(b), accepted);
        for mask in [
            None,
            Some(&declared),
            Some(&json!({"version":1,"op":"update","fields":{}})),
            Some(&json!({"version":1,"op":"update","fields":{
                "transactions":{"rows":{"edit":{"t":{"memo":{"set":"not the right change"}}}}}
            }})),
        ] {
            let m = merge_publication(Some(b), pending, accepted, mask).unwrap();
            assert!(m.conflicts.is_empty());
            domain::validate(&m.budget).unwrap();
            check(&m.budget);
        }
    }
}

#[test]
fn publication_is_a_sparse_net_edit_for_all_record_kinds() {
    let b = base();
    let mut l = b.clone();
    l.transactions[0].status = Cleared::Cleared;
    assert_eq!(
        describe(Some(&b), &l),
        json!({"version":1,"op":"update","fields":{
            "transactions":{"rows":{"edit":{"t":{"status":{"set":"cleared"}}}}}
        }})
    );
    l.transactions[0].status = Cleared::Uncleared;
    assert_eq!(describe(Some(&b), &l)["fields"], json!({}));
    l.name = "New".into();
    l.accounts[1].name = "Rain".into();
    l.accounts.swap(0, 1);
    l.categories[0].target = 215;
    l.assignments[0].amount = 322;
    l.transactions.clear();
    l.extra["settings"]
        .as_object_mut()
        .unwrap()
        .remove("retired");
    l.extra["settings"]["left"] = Value::Null;
    l.extra
        .insert("payees".into(), json!([{"id":"p","name":"Shop"}]));
    let mask = describe(Some(&b), &l);
    let m = &mask["fields"];
    assert_eq!(m["name"], json!({"set":"New"}));
    assert_eq!(
        m["accounts"]["rows"],
        json!({"edit":{"savings":{"name":{"set":"Rain"}}},"reordered":true})
    );
    assert_eq!(
        m["categories"]["rows"]["edit"]["food"],
        json!({"target":{"set":215}})
    );
    assert_eq!(
        m["assignments"]["fields"]["2026-10"]["fields"]["food"]["fields"]["amount"],
        json!({"set":322})
    );
    assert_eq!(m["transactions"]["rows"], json!({"remove":["t"]}));
    assert_eq!(
        m["settings"]["fields"],
        json!({"left":{"set":null},"retired":"remove"})
    );
    assert_eq!(m["payees"]["rows"], json!({"add":["p"]}));
    let mut x = l.clone();
    x.extra["payees"][0]["name"] = json!("Shop two");
    assert_eq!(
        describe(Some(&l), &x)["fields"]["payees"]["rows"]["edit"]["p"],
        json!({"name":{"set":"Shop two"}})
    );
    assert_eq!(describe(None, &x)["op"], "checkpoint");
}

#[test]
fn clearing_and_corrections_merge_both_ways_even_after_missing_a_version() {
    let b = base();
    let mut l = b.clone();
    l.transactions[0].status = Cleared::Cleared;
    let mut r = b.clone();
    r.transactions[0].amount = -210;
    r.transactions[0].splits[0].amount = -210;
    r.transactions[0].memo = "Corrected".into();
    both(&b, &l, &r, |out| {
        let t = &out.transactions[0];
        assert_eq!(
            (t.status, t.amount, t.splits[0].amount),
            (Cleared::Cleared, -210, -210)
        );
        assert_eq!(t.memo, "Corrected");
    });
    let mut other = b.clone();
    other.transactions[0].splits[0].category_id = Some("fuel".into());
    both(&b, &other, &r, |out| {
        let t = &out.transactions[0];
        assert_eq!(t.splits[0].category_id.as_deref(), Some("fuel"));
        assert_eq!((t.amount, t.splits[0].amount), (-210, -210));
    });
    let mut moved = b.clone();
    moved.transactions[0].account_id = "other".into();
    both(&b, &l, &moved, |out| {
        assert_eq!(out.transactions[0].account_id, "other");
        assert_eq!(out.transactions[0].status, Cleared::Uncleared);
    });
}

#[test]
fn nested_removals_nulls_and_competing_values_are_distinct() {
    let b = base();
    let (mut l, mut r) = (b.clone(), b.clone());
    l.extra["settings"]["left"] = Value::Null;
    l.extra["settings"]
        .as_object_mut()
        .unwrap()
        .remove("retired");
    r.extra["settings"]["right"] = json!(true);
    both(&b, &l, &r, |out| {
        assert_eq!(out.extra["settings"], json!({"left":null,"right":true}))
    });
    r.extra["settings"]["left"] = json!("same key");
    for (pending, accepted) in [(&l, &r), (&r, &l)] {
        let out = merge_automatic(Some(&b), pending, accepted).unwrap();
        assert_eq!(
            out.budget.extra["settings"]["left"],
            pending.extra["settings"]["left"]
        );
        assert_eq!(out.budget.extra["settings"]["right"], true);
        assert!(out.superseded_remote);
    }
}

fn matched(t: &mut domain::Transaction, account: &str, id: &str) {
    t.extra
        .insert("bankImportMatches".into(), json!({account:id}));
    t.extra.insert("bankImportIds".into(), json!([id]));
    t.extra
        .insert("bankImportRows".into(), json!({id:format!("fit-{id}")}));
    t.extra.insert("approved".into(), json!(false));
    if t.account_id == account {
        t.status = Cleared::Cleared
    } else {
        t.transfer_status = Some(Cleared::Cleared)
    }
}

#[test]
fn opposite_transfer_matches_keep_both_legs_and_row_keys() {
    let mut b = base();
    let t = &mut b.transactions[0];
    t.splits.clear();
    t.transfer_account_id = Some("savings".into());
    t.transfer_status = Some(Cleared::Uncleared);
    let (mut l, mut r) = (b.clone(), b.clone());
    matched(&mut l.transactions[0], "cash", "debit");
    matched(&mut r.transactions[0], "savings", "credit");
    both(&b, &l, &r, |out| {
        assert_eq!(out.transactions.len(), 1);
        let t = &out.transactions[0];
        assert_eq!(
            (t.status, t.transfer_status),
            (Cleared::Cleared, Some(Cleared::Cleared))
        );
        assert_eq!(
            t.extra["bankImportMatches"],
            json!({"cash":"debit","savings":"credit"})
        );
        assert_eq!(
            t.extra["bankImportRows"],
            json!({"debit":"fit-debit","credit":"fit-credit"})
        );
        assert_eq!(t.extra["bankImportIds"].as_array().unwrap().len(), 2);
    });
}

#[test]
fn competing_bank_claims_leave_the_original_purchases_and_unrelated_edits_intact() {
    let mut b = base();
    let mut second = b.transactions[0].clone();
    second.id = "second".into();
    b.transactions.push(second);
    let (mut l, mut r) = (b.clone(), b.clone());
    matched(&mut l.transactions[0], "cash", "bank:purchase");
    matched(&mut r.transactions[1], "cash", "bank:purchase");
    r.transactions[1].memo = "Saved with bank match".into();
    for (pending, accepted, winner) in [(&l, &r, 0), (&r, &l, 1)] {
        let out = merge_automatic(Some(&b), pending, accepted).unwrap();
        let rows = out.budget.transactions;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].memo, "Saved with bank match");
        assert_eq!(rows[winner].status, Cleared::Cleared);
        assert_eq!(rows[1 - winner].status, Cleared::Uncleared);
        assert_eq!(rows[1 - winner].extra, b.transactions[1 - winner].extra);
        assert!(out.superseded_remote);
    }
}

#[test]
fn delete_versus_edit_uses_publication_order_but_a_bank_match_cannot_move_to_a_corrected_amount() {
    let b = base();
    let mut update = b.clone();
    update.transactions[0].status = Cleared::Cleared;
    update.transactions[0].memo = "note".into();
    let mut removed = b.clone();
    removed.transactions.clear();
    for (pending, accepted) in [(&update, &removed), (&removed, &update)] {
        let changes = describe(Some(&b), accepted);
        let m = merge_publication(Some(&b), pending, accepted, Some(&changes)).unwrap();
        assert!(m.superseded_remote);
        assert_eq!(m.budget.transactions, pending.transactions);
    }

    matched(&mut update.transactions[0], "cash", "debit");
    let mut corrected = b.clone();
    corrected.transactions[0].amount = -210;
    corrected.transactions[0].splits[0].amount = -210;
    both(&b, &update, &corrected, |m| {
        let row = &m.transactions[0];
        assert_eq!(row.amount, -210);
        assert_eq!(row.status, Cleared::Uncleared);
        assert_eq!(row.memo, "note");
        assert!(!row.extra.contains_key("bankImportIds"));
        assert!(!row.extra.contains_key("bankImportMatches"));
    });
}

#[test]
fn split_clearing_tracks_the_leg_through_a_reorder() {
    let mut b = base();
    b.transactions[0].splits = serde_json::from_value(json!([
        {"legId":"lg-one", "categoryId":null,"amount":-60,"transferAccountId":"savings","transferStatus":"uncleared"},
        {"legId":"lg-two", "categoryId":"food","amount":-40}
    ])).unwrap();
    let (mut l, mut r) = (b.clone(), b.clone());
    l.transactions[0].splits[0]
        .extra
        .insert("transferStatus".into(), json!("cleared"));
    r.transactions[0].splits.swap(0, 1);
    let mask = describe(Some(&b), &l);
    assert_eq!(
        mask["fields"]["transactions"]["rows"]["edit"]["t"]["splits"]["rows"]["edit"]["lg-one"],
        json!({"transferStatus":{"set":"cleared"}})
    );
    both(&b, &l, &r, |m| {
        let lines = &m.transactions[0].splits;
        assert_eq!(lines[1].extra["transferStatus"], "cleared");
        assert_eq!(lines[1].extra["legId"], "lg-one");
        assert!(!lines[0].extra.contains_key("transferStatus"));
    });
}

#[test]
fn conflicts_only_replace_the_competing_value_and_keep_the_other_edits() {
    let base = base();
    let (mut l, mut r) = (base.clone(), base.clone());
    for (b, n) in [(&mut l, -75), (&mut r, -210)] {
        b.transactions[0].amount = n;
        b.transactions[0].splits[0].amount = n;
    }
    l.transactions[0].memo = "saved".into();
    r.transactions[0].status = Cleared::Cleared;
    for (pending, accepted) in [(&l, &r), (&r, &l)] {
        let result = merge_automatic(Some(&base), pending, accepted).unwrap();
        let t = &result.budget.transactions[0];
        assert!(result.superseded_remote);
        assert_eq!(t.amount, pending.transactions[0].amount);
        assert_eq!(t.splits[0].amount, t.amount);
        assert_eq!(t.status, Cleared::Cleared);
        assert_eq!(t.memo, "saved");
    }
}

#[test]
fn assignment_and_membership_removals_address_the_exact_key() {
    let mut b = base();
    b.extra
        .insert("categoryOrder".into(), json!(["fuel", "food"]));
    let mut changed = b.clone();
    changed.assignments.clear();
    changed
        .extra
        .insert("categoryOrder".into(), json!(["food"]));
    let m = describe(Some(&b), &changed);
    assert_eq!(
        m["fields"]["assignments"]["fields"]["2026-10"]["fields"]["food"],
        "remove"
    );
    assert_eq!(
        m["fields"]["categoryOrder"]["rows"],
        json!({"remove":["fuel"]})
    );
}

#[test]
fn independent_line_edits_follow_identity_and_preserve_one_balanced_distribution() {
    let mut b = base();
    b.transactions[0].splits = serde_json::from_value(json!([
        {"legId":"lg-first", "categoryId":"food","amount":-60},
        {"legId":"lg-second", "categoryId":"food","amount":-40}
    ]))
    .unwrap();
    let (mut l, mut r) = (b.clone(), b.clone());
    l.transactions[0].splits[0].category_id = Some("fuel".into());
    r.transactions[0].splits[1].category_id = Some("fuel".into());
    r.transactions[0].splits[1].amount = -150;
    r.transactions[0].amount = -210;
    both(&b, &l, &r, |out| {
        let t = &out.transactions[0];
        assert_eq!(t.amount, -210);
        assert!(t
            .splits
            .iter()
            .all(|s| s.category_id.as_deref() == Some("fuel")));
        assert_eq!(t.splits.iter().map(|s| s.amount).sum::<i64>(), t.amount);
    });
}

#[test]
fn changing_what_a_deposit_is_for_does_not_restore_the_old_posting() {
    use urbudget_core::reimburse;
    let b = base();
    let paid = reimburse::reimburse(
        b.clone(),
        serde_json::from_value(json!({
            "expenseId":"t","amount":50,
            "deposit":{"id":"return","accountId":"cash","date":"2026-10-13","payee":"Sam"}
        }))
        .unwrap(),
    )
    .unwrap();
    let mut correction = b.clone();
    correction.transactions[0].amount = 100;
    correction.transactions[0].splits[0].amount = 100;
    both(&b, &paid, &correction, |out| {
        assert_eq!(out.transactions.len(), 2);
        let refund = out.transactions.iter().find(|t| t.id == "return").unwrap();
        assert_eq!(refund.amount, 50);
        assert_eq!(refund.splits[0].category_id.as_deref(), Some("food"));
        // The link stays, and counts for nothing until the expense can be paid back again.
        assert_eq!(reimburse::link(&refund.splits[0]), Some("t"));
        assert_eq!(
            out.transactions
                .iter()
                .find(|t| t.id == "t")
                .unwrap()
                .amount,
            100
        );
    });

    let mut b = b;
    b.transactions.push(
        serde_json::from_value(json!({"id":"dep","date":"2026-10-13",
        "accountId":"cash","payee":"Return","memo":"","status":"cleared","amount":50,
        "splits":[{"amount":50,"categoryId":null,"unassigned":true}]}))
        .unwrap(),
    );
    let linked = reimburse::reimburse(
        b.clone(),
        serde_json::from_value(json!({
            "expenseId":"t","amount":50,"existingId":"dep"
        }))
        .unwrap(),
    )
    .unwrap();
    let mut classified = b.clone();
    domain::validate(&classified).unwrap();
    classified.transactions[1].splits[0] =
        serde_json::from_value(json!({"amount":50,"categoryId":"fuel"})).unwrap();
    for (pending, accepted) in [(&classified, &linked), (&linked, &classified)] {
        let merged = merge_automatic(Some(&b), pending, accepted).unwrap();
        assert_eq!(
            merged.budget.transactions[1].splits,
            pending.transactions[1].splits
        );
        assert!(merged.superseded_remote);
    }
}

#[test]
fn independent_account_amount_and_reconciliation_edits_are_not_posting_replacements() {
    let mut b = base();
    let (mut l, mut r) = (b.clone(), b.clone());
    l.transactions[0].account_id = "savings".into();
    r.transactions[0].amount = -210;
    r.transactions[0].splits[0].amount = -210;
    assert_eq!(
        describe(Some(&b), &l)["fields"]["transactions"]["rows"]["edit"]["t"],
        json!({"accountId":{"set":"savings"}})
    );
    both(&b, &l, &r, |out| {
        let t = &out.transactions[0];
        assert_eq!(
            (t.account_id.as_str(), t.amount, t.splits[0].amount),
            ("savings", -210, -210)
        );
    });
    b.transactions[0].status = Cleared::Cleared;
    l = b.clone();
    r = b.clone();
    l.transactions[0].status = Cleared::Reconciled;
    r.transactions[0].splits[0].category_id = Some("fuel".into());
    both(&b, &l, &r, |out| {
        assert_eq!(out.transactions[0].status, Cleared::Reconciled);
        assert_eq!(
            out.transactions[0].splits[0].category_id.as_deref(),
            Some("fuel")
        );
    });
    r.transactions[0].amount = -210;
    r.transactions[0].splits[0].amount = -210;
    both(&b, &l, &r, |out| {
        assert_eq!(out.transactions[0].amount, -210);
        assert_eq!(out.transactions[0].status, Cleared::Cleared);
    });
}

#[test]
fn split_edits_follow_the_line_after_reordering_including_legacy_purchases() {
    for key in [None, Some("legId"), Some("id")] {
        let mut b = base();
        b.transactions[0].splits = serde_json::from_value(json!([
            {"amount":-60,"categoryId":"food"},{"amount":-40,"categoryId":"fuel"}
        ]))
        .unwrap();
        if let Some(k) = key {
            for (i, line) in b.transactions[0].splits.iter_mut().enumerate() {
                line.extra.insert(k.into(), json!(format!("lg-line-{i}")));
            }
        }
        let (mut l, mut r) = (b.clone(), b.clone());
        l.transactions[0].splits[0].category_id = Some("fuel".into());
        r.transactions[0].amount = -210;
        r.transactions[0].splits[1].amount = -150;
        r.transactions[0].splits.reverse();
        both(&b, &l, &r, |out| {
            let t = &out.transactions[0];
            assert_eq!(
                (t.amount, t.splits[0].amount, t.splits[1].amount),
                (-210, -150, -60)
            );
            assert_eq!(t.splits[1].category_id.as_deref(), Some("fuel"));
        });
    }
}

#[test]
fn editing_a_surviving_line_preserves_the_new_distribution_after_insert_or_delete() {
    let mut b = base();
    b.transactions[0].splits = serde_json::from_value(json!([
        {"legId":"lg-first","amount":-60,"categoryId":"food"},
        {"id":"provider-key","amount":-40,"categoryId":"fuel"}
    ]))
    .unwrap();
    let mut classified = b.clone();
    classified.transactions[0].splits[0].category_id = Some("fuel".into());
    for add in [true, false] {
        let mut changed = b.clone();
        let row = &mut changed.transactions[0];
        row.amount = -150;
        row.splits[0].amount = if add { -80 } else { -150 };
        if add {
            row.splits.insert(
                0,
                serde_json::from_value(json!({
                    "legId":"lg-new","amount":-30,"categoryId":"food"
                }))
                .unwrap(),
            );
        } else {
            row.splits.pop();
        }
        let mut expected = row.clone();
        expected.splits[usize::from(add)].category_id = Some("fuel".into());
        both(&b, &classified, &changed, |out| {
            assert_eq!(out.transactions[0], expected);
        });
    }
}

#[test]
fn future_targets_and_income_preserve_distinct_months_and_removals() {
    let mut b = base();
    b.categories[0].target = 1000;
    let (mut l, mut r) = (b.clone(), b.clone());
    for (side, month, amount) in [(&mut l, "2031-01", 1200), (&mut r, "2031-06", 2500)] {
        side.categories[0].extra.insert(
            "targetChanges".into(),
            json!([{"from":month,"target":amount}]),
        );
        side.extra.insert(
            "expectedIncomeChanges".into(),
            json!([{"from":month,"amount":amount}]),
        );
        let mask = describe(Some(&b), side);
        assert_eq!(
            mask["fields"]["categories"]["rows"]["edit"]["food"]["targetChanges"]["rows"]["add"],
            json!([month])
        );
        assert_eq!(
            mask["fields"]["expectedIncomeChanges"]["rows"]["add"],
            json!([month])
        );
    }
    both(&b, &l, &r, |out| {
        assert_eq!(
            out.categories[0].extra["targetChanges"],
            json!([{"from":"2031-01","target":1200},{"from":"2031-06","target":2500}])
        );
        assert_eq!(
            urbudget_core::ahead::expected_income_in(out, "2031-04"),
            Some(1200)
        );
        assert_eq!(
            urbudget_core::ahead::expected_income_in(out, "2031-06"),
            Some(2500)
        );
    });
    let original = l.clone();
    l.categories[0].extra.remove("targetChanges");
    l.extra.remove("expectedIncomeChanges");
    r.categories[0]
        .extra
        .get_mut("targetChanges")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(json!({"from":"2031-01","target":1200}));
    r.extra
        .get_mut("expectedIncomeChanges")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(json!({"from":"2031-01","amount":1200}));
    both(&original, &l, &r, |out| {
        assert_eq!(
            out.categories[0].extra["targetChanges"],
            json!([{"from":"2031-06","target":2500}])
        );
        assert_eq!(
            out.extra["expectedIncomeChanges"],
            json!([{"from":"2031-06","amount":2500}])
        );
    });
    r = original.clone();
    r.categories[0].extra.insert(
        "targetChanges".into(),
        json!([{"from":"2031-01","target":3000}]),
    );
    for (pending, accepted) in [(&l, &r), (&r, &l)] {
        let out = merge_automatic(Some(&original), pending, accepted).unwrap();
        assert!(out.superseded_remote);
        assert_eq!(
            out.budget.categories[0].extra.get("targetChanges"),
            pending.categories[0].extra.get("targetChanges")
        );
    }
}

#[test]
fn source_ids_merge_per_message_including_explicit_removals() {
    let mut b = base();
    let key = "smsImportedMessageIds";
    b.extra.insert(key.into(), json!(["kept", "removed"]));
    let (mut l, mut r) = (b.clone(), b.clone());
    l.extra.insert(key.into(), json!(["a", "b", "kept"]));
    r.extra
        .insert(key.into(), json!(["c", "d", "kept", "removed"]));
    assert_eq!(
        describe(Some(&b), &l)["fields"][key]["rows"]["remove"],
        json!(["removed"])
    );
    both(&b, &l, &r, |out| {
        assert_eq!(out.extra[key], json!(["a", "b", "c", "d", "kept"]))
    });
}

fn split_transfer() -> Budget {
    let mut b = base();
    b.transactions[0].splits=serde_json::from_value(json!([
        {"categoryId":null,"legId":"lg-x","amount":-60,"transferAccountId":"savings","transferStatus":"uncleared"},
        {"categoryId":"food","amount":-40,"legId":"lg-y"}
    ])).unwrap();
    b
}
fn match_leg(t: &mut domain::Transaction, id: &str) {
    let line = &mut t.splits[0];
    line.extra.insert("transferStatus".into(), json!("cleared"));
    line.extra.insert("bankImportIds".into(), json!([id]));
    t.extra
        .entry("bankImportIds")
        .or_insert(json!([]))
        .as_array_mut()
        .unwrap()
        .push(json!(id));
    t.extra.entry("bankImportRows").or_insert(json!({}))[id] = json!("fit-credit");
    t.extra.insert("approved".into(), json!(false));
}

#[test]
fn a_bank_credit_cannot_follow_a_corrected_transfer_or_erase_an_explicit_clear() {
    let b = split_transfer();
    let (mut l, mut r) = (b.clone(), b.clone());
    match_leg(&mut l.transactions[0], "credit");
    let t = &mut r.transactions[0];
    t.amount = -210;
    t.splits[0].amount = -170;
    t.splits.reverse();
    for status in ["uncleared", "cleared"] {
        r.transactions[0].splits[1]
            .extra
            .insert("transferStatus".into(), json!(status));
        both(&b, &l, &r, |out| {
            let t = &out.transactions[0];
            assert_eq!(t.splits[1].amount, -170);
            assert_eq!(t.splits[1].extra["transferStatus"], status);
            assert!(
                !t.extra.contains_key("bankImportIds") && !t.extra.contains_key("bankImportRows")
            );
            assert!(!t.splits[1].extra.contains_key("bankImportIds"));
        });
    }
}

#[test]
fn duplicate_bank_claims_never_remove_a_transfer_or_its_other_bank_leg() {
    for split in [false, true] {
        let mut b = if split { split_transfer() } else { base() };
        if !split {
            let t = &mut b.transactions[0];
            t.transfer_account_id = Some("savings".into());
            t.transfer_status = Some(Cleared::Uncleared);
            t.splits.clear();
        }
        let mut second = b.transactions[0].clone();
        second.id = "second".into();
        b.transactions.push(second);
        let (mut l, mut r) = (b.clone(), b.clone());
        for (side, i) in [(&mut l, 0), (&mut r, 1)] {
            let t = &mut side.transactions[i];
            if split {
                matched(t, "cash", &format!("debit-{i}"));
                match_leg(t, "credit");
            } else {
                matched(t, "cash", "debit");
                t.transfer_status = Some(Cleared::Cleared);
            }
        }
        for (pending, accepted, winner) in [(&l, &r, 0), (&r, &l, 1)] {
            let m = merge_automatic(Some(&b), pending, accepted).unwrap();
            assert!(m.conflicts.is_empty() && m.superseded_remote);
            let rows = &m.budget.transactions;
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[winner], pending.transactions[winner]);
            let lost = &rows[1 - winner];
            if split {
                assert_eq!(lost.status, Cleared::Cleared);
                assert_eq!(lost.splits[0].extra["transferStatus"], "uncleared");
                assert_eq!(
                    lost.extra["bankImportIds"],
                    json!([format!("debit-{}", 1 - winner)])
                );
            } else {
                assert_eq!(lost.status, Cleared::Uncleared);
                assert_eq!(lost.transfer_status, Some(Cleared::Cleared));
                assert!(!lost.extra.contains_key("bankImportIds"));
            }
        }
    }
}

#[test]
fn new_split_identities_round_trip_through_the_patch_history_and_restart() {
    use urbudget_core::store::Store;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget.sqlite");
    let mut store = Store::open(&path).unwrap();
    let token = store.status().unwrap().token;
    let status = store.save(&base(), &token).unwrap();
    let mut changed = base();
    changed.transactions[0].splits = serde_json::from_value(json!([
        {"categoryId":"food","amount":-50},{"categoryId":"food","amount":-50}
    ]))
    .unwrap();
    let edit = store.edit_whole(&status.token, changed).unwrap();
    let lines = &edit.patch.transactions.as_ref().unwrap().upsert[0].splits;
    assert_ne!(lines[0].extra["legId"], lines[1].extra["legId"]);
    let undo = store.edit_patch(&edit.status.token, edit.inverse).unwrap();
    store
        .edit_patch(&undo.status.token, edit.patch.clone())
        .unwrap();
    drop(store);
    let (saved, _) = Store::open(&path).unwrap().saved().unwrap();
    assert_eq!(saved.transactions[0].splits, *lines);
}

// The compatibility client never adopts evidence through a local import.
// Exercise its support for evidence received from a newer app.
fn evidence_budget() -> Budget {
    let mut b = base();
    b.schema_version = 4;
    b
}

fn bank_match(mut b: Budget, id: &str, fit: &str, amount: &str) -> Budget {
    use urbudget_core::{bank_statement, commands};
    let content = format!("<OFX><CURDEF>USD<STMTTRN><TRNAMT>{amount}<DTPOSTED>20261012000000<FITID>{fit}<NAME>Shop</STMTTRN></OFX>");
    let session = bank_statement::start_prepared(&content, "cash", "test", "demo");
    let preview = bank_statement::preview_statement(&b, "cash", &content, &session).unwrap();
    let row = &preview.review.items[0].row;
    b = commands::apply(
        b,
        "bankApply",
        &json!({"accountId":"cash","choices":[
            {"action":"match","matchId":id,"row":row}
        ]}),
    )
    .unwrap()
    .budget;
    b
}

#[test]
fn bank_ownership_is_independent_of_a_manual_clear_even_across_missed_versions() {
    for schema in [2, 3, 4, 5] {
        check_ownership(schema);
    }
}

fn check_ownership(schema: u32) {
    let mut b = base();
    b.schema_version = schema;
    let mut second = b.transactions[0].clone();
    second.id = "second".into();
    b.transactions.push(second);
    let mut cleared = b.clone();
    cleared.transactions[0].status = Cleared::Cleared;
    let automatic = bank_match(b.clone(), "t", "shared", "-1.00");
    let manual = bank_match(cleared.clone(), "t", "shared", "-1.00");
    assert_ne!(automatic, manual);
    for (common, accepted, status) in [
        (&b, &automatic, Cleared::Uncleared),
        (&b, &manual, Cleared::Cleared),
        (&cleared, &manual, Cleared::Cleared),
    ] {
        let other = bank_match(common.clone(), "second", "shared", "-1.00");
        let checkpoint: Budget = serde_json::from_value(json!(accepted)).unwrap();
        let m = merge_automatic(Some(common), &other, &checkpoint).unwrap();
        let t = &m.budget.transactions[0];
        assert_eq!(m.budget.schema_version, schema);
        if schema < 4 {
            assert!(m.notes.iter().any(|note| note.contains("cleared status")));
        }
        assert!(!t.extra.contains_key("bankManualClears"));
        assert_eq!(t.status, status);
        assert!(!t.extra.contains_key("bankImportIds"));
        assert!(!t.extra.contains_key("importedPayee"));
        assert!(!t.extra.contains_key("approved"));
        assert_eq!(m.budget.transactions[1].status, Cleared::Cleared);
        assert!(m.superseded_remote);
    }
}

#[test]
fn a_shared_bank_row_does_not_own_the_postings() {
    for transfer in [false, true] {
        let mut b = evidence_budget();
        let template = b.transactions.pop().unwrap();
        let make = |id: &str| {
            let mut x = b.clone();
            let mut t = template.clone();
            t.id = id.into();
            if transfer {
                t.transfer_account_id = Some("savings".into());
                t.transfer_status = Some(Cleared::Uncleared);
                t.payee.clear();
                t.splits.clear();
            }
            x.transactions.push(t);
            bank_match(x, id, "row", "-1.00")
        };
        both(&b, &make("a"), &make("b"), |m| {
            assert_eq!(m.transactions.len(), 2);
            assert_eq!(
                m.transactions
                    .iter()
                    .filter(|t| t.status == Cleared::Cleared)
                    .count(),
                1
            );
            assert_eq!(
                m.transactions
                    .iter()
                    .filter(|t| t.extra.contains_key("bankImportMatches"))
                    .count(),
                1
            );
        });
    }
}

#[test]
fn valid_evidence_follows_the_final_amount_and_date() {
    let b = evidence_budget();
    let old = bank_match(b.clone(), "t", "row", "-1.00");
    let mut next = b.clone();
    next.transactions[0].date = "2024-02-01".into();
    both(&b, &old, &next, |m| {
        assert_eq!(m.transactions[0].status, Cleared::Uncleared);
        assert!(!m.transactions[0].extra.contains_key("bankImportIds"));
    });
    next = b.clone();
    next.transactions[0].amount = -210;
    next.transactions[0].splits[0].amount = -210;
    let corrected = bank_match(next, "t", "row", "-2.10");
    both(&b, &old, &corrected, |m| {
        assert_eq!(m.transactions[0].amount, -210);
        assert!(m.transactions[0].extra.contains_key("bankImportMatches"));
    });
}

#[test]
fn status_decisions_preserve_valid_proofs_and_request_recovery() {
    let mut b = evidence_budget();
    b.transactions[0].status = Cleared::Cleared;
    let mut corrected = b.clone();
    corrected.transactions[0].amount = -210;
    corrected.transactions[0].splits[0].amount = -210;
    let lock = |x: Budget, n| domain::reconcile(x, "cash", n, "2026-10-13", "adjust").unwrap();
    let old = lock(b.clone(), -100);
    both(&b, &old, &lock(corrected, -210), |m| {
        assert_eq!(m.transactions[0].status, Cleared::Reconciled);
        assert_eq!(m.transactions[0].amount, -210);
    });
    let other = evidence_budget();
    for (l, r) in [(&old, &other), (&other, &old)] {
        let m = merge_automatic(Some(&b), l, r).unwrap();
        assert_eq!(m.budget.transactions[0].status, l.transactions[0].status);
        assert!(m.superseded_remote);
    }
}

#[test]
fn transfer_endpoints_and_replaced_siblings_do_not_replace_amounts() {
    let mut b = evidence_budget();
    let t = &mut b.transactions[0];
    t.payee.clear();
    t.transfer_account_id = Some("savings".into());
    t.transfer_status = Some(Cleared::Uncleared);
    t.splits.clear();
    for source in [false, true] {
        let (mut l, mut r) = (b.clone(), b.clone());
        if source {
            l.transactions[0].account_id = "other".into();
        } else {
            l.transactions[0].transfer_account_id = Some("other".into());
        }
        r.transactions[0].amount = -210;
        both(&b, &l, &r, |m| {
            assert_eq!(m.transactions[0].amount, -210);
            assert_eq!(m.transactions[0].account_id, l.transactions[0].account_id);
            assert_eq!(
                m.transactions[0].transfer_account_id,
                l.transactions[0].transfer_account_id
            );
        });
    }
    let mut b = evidence_budget();
    b.transactions[0].splits = serde_json::from_value(json!([
        {"legId":"lg-a","amount":-60,"categoryId":"food"},
        {"legId":"lg-b","amount":-40,"categoryId":"food"}
    ]))
    .unwrap();
    for replace in [true, false] {
        let (mut l, mut r) = (b.clone(), b.clone());
        l.transactions[0].splits[0].category_id = Some("fuel".into());
        l.transactions[0].splits.reverse();
        let t = &mut r.transactions[0];
        t.amount = -210;
        if replace {
            t.splits.pop();
        }
        t.splits.push(
            serde_json::from_value(
                json!({"legId":"lg-c","categoryId":"food","amount":if replace {-150}else{-110}}),
            )
            .unwrap(),
        );
        both(&b, &l, &r, |m| {
            let t = &m.transactions[0];
            assert_eq!(t.amount, -210);
            assert_eq!(t.splits.len(), if replace { 2 } else { 3 });
            assert!(t
                .splits
                .iter()
                .any(|s| s.extra["legId"] == "lg-a" && s.category_id.as_deref() == Some("fuel")));
        });
    }
}

#[test]
fn committing_evidence_fences_older_writers_and_history_restores_the_cause() {
    use urbudget_core::{commands, store::Store};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget.sqlite3");
    let mut db = Store::open(&path).unwrap();
    let token = db.status().unwrap().token;
    let initial = db.save(&evidence_budget(), &token).unwrap();
    let older = rusqlite::Connection::open(&path).unwrap();
    older
        .create_scalar_function(
            "urbudget_storage_protocol",
            0,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8,
            |_| Ok(4i64),
        )
        .unwrap();
    let imported = bank_match(evidence_budget(), "t", "shared", "-1.00");
    let attached = db.edit_whole(&initial.token, imported.clone()).unwrap();
    assert_eq!(
        older
            .pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
            .unwrap(),
        5
    );
    let e = older
        .execute("UPDATE metadata SET revision=revision+1 WHERE id=1", [])
        .unwrap_err();
    assert!(
        e.to_string().contains("newer UrBudget storage writer"),
        "{e}"
    );
    let marked=commands::apply(imported.clone(),"workflow",&json!({"action":{"type":"bulk","ids":["t"],"operation":"status","accountId":"cash","value":"cleared"}})).unwrap().budget;
    assert_ne!(
        marked, imported,
        "a same-status command has independent intent"
    );
    let edit = db
        .edit_whole(&attached.status.token, marked.clone())
        .unwrap();
    let undo = db.edit_patch(&edit.status.token, edit.inverse).unwrap();
    assert_eq!(db.saved().unwrap().0, imported);
    db.edit_patch(&undo.status.token, edit.patch).unwrap();
    drop(db);
    let mut db = Store::open(&path).unwrap();
    assert_eq!(db.saved().unwrap().0, marked);
    let id = db.backup_before_merge().unwrap();
    assert_eq!(id, db.backup_before_merge().unwrap());
    let mut b = marked.clone();
    let t = &mut b.transactions[0];
    t.date = "2026-11-12".into();
    t.extra.remove("postingFacts");
    let saved = db.edit_whole(&db.status().unwrap().token, b).unwrap();
    let current = db.saved().unwrap().0;
    assert_eq!(current.schema_version, 4);
    assert!(!current.transactions[0].extra.contains_key("bankImportIds"));
    assert_eq!(current.transactions[0].status, Cleared::Cleared);
    db.edit_patch(&saved.status.token, saved.inverse).unwrap();
    assert_eq!(db.saved().unwrap().0, marked);
}

#[test]
fn a_third_writer_and_a_repeated_merge_do_not_reauthor_accepted_changes() {
    let mut b = evidence_budget();
    let mut second = b.transactions[0].clone();
    second.id = "second".into();
    b.transactions.push(second);
    let pending = bank_match(b.clone(), "second", "shared", "-1.00");
    let mut accepted = b.clone();
    accepted.transactions[0].status = Cleared::Cleared;
    let accepted = bank_match(accepted, "t", "shared", "-1.00");
    let first = merge_automatic(Some(&b), &pending, &accepted).unwrap();
    assert!(first.displaced.iter().any(|(id, _)| id == "t"));
    let mut third = accepted.clone();
    third.transactions[0].memo = "other device".into();
    third.transactions[1].payee = "different name".into();
    let retry = merge_automatic(Some(&accepted), &first.budget, &third)
        .unwrap()
        .budget;
    let direct = merge_automatic(Some(&b), &pending, &third).unwrap().budget;
    assert_eq!(retry, direct);
    assert_eq!(
        merge_automatic(Some(&third), &retry, &third)
            .unwrap()
            .budget,
        retry
    );
    assert_eq!(retry.transactions[0].status, Cleared::Cleared);
    assert_eq!(retry.transactions[0].memo, "other device");
    assert_eq!(retry.transactions[1].payee, "different name");
}

#[test]
fn a_generated_bank_copy_is_redundant_only_while_untouched() {
    use urbudget_core::{bank_statement, commands};
    let b = evidence_budget();
    let content="<OFX><CURDEF>USD<STMTTRN><TRNAMT>-1.00<DTPOSTED>20261012000000<FITID>origin<NAME>Shop</STMTTRN></OFX>";
    let session = bank_statement::start_prepared(content, "cash", "test", "demo");
    let preview = bank_statement::preview_statement(&b, "cash", content, &session).unwrap();
    let row = &preview.review.items[0].row;
    let mut created = commands::apply(
        b.clone(),
        "bankApply",
        &json!({"accountId":"cash","choices":[{"action":"new","row":row}]}),
    )
    .unwrap()
    .budget;
    let linked = bank_match(b.clone(), "t", "origin", "-1.00");
    both(&b, &created, &linked, |m| {
        assert_eq!(m.transactions.len(), 1);
        assert_eq!(m.transactions[0].id, "t");
        assert_eq!(m.transactions[0].status, Cleared::Cleared);
    });
    created
        .transactions
        .iter_mut()
        .find(|t| t.id != "t")
        .unwrap()
        .memo = "kept separately".into();
    both(&b, &created, &linked, |m| {
        assert_eq!(m.transactions.len(), 2);
        assert!(m.transactions.iter().any(|t| t.memo == "kept separately"));
        assert_eq!(
            m.transactions
                .iter()
                .filter(|t| t.extra.contains_key("bankImportMatches"))
                .count(),
            1
        );
    });
}

#[test]
fn an_editor_cannot_move_or_recreate_the_previous_accounts_inferred_clear() {
    use urbudget_core::commands;
    let b = bank_match(evidence_budget(), "t", "move", "-1.00");
    let mut row = b.transactions[0].clone();
    row.account_id = "other".into();
    row.extra.remove("postingFacts");
    let out = commands::apply(b, "saveTransaction", &json!({"transaction":row}))
        .unwrap()
        .budget;
    assert_eq!(out.transactions[0].status, Cleared::Uncleared);
    assert!(!out.transactions[0].extra.contains_key("bankImportIds"));
}

#[test]
fn a_concurrent_manual_unclear_overrides_the_inference_and_keeps_the_claim() {
    let mut b = evidence_budget();
    b.transactions[0].status = Cleared::Cleared;
    let matched = bank_match(b.clone(), "t", "keep", "-1.00");
    both(&b, &matched, &evidence_budget(), |m| {
        assert_eq!(m.transactions[0].status, Cleared::Uncleared);
        assert!(m.transactions[0].extra.contains_key("bankImportMatches"));
    });
}

#[test]
fn one_credit_cannot_be_applied_to_two_legs_even_when_the_parent_is_the_same() {
    use urbudget_core::bank_import::{self, BankTransaction, Choice};
    let mut b = evidence_budget();
    b.transactions[0].splits=serde_json::from_value(json!([
        {"categoryId":null,"legId":"lg-x","amount":-50,"transferAccountId":"savings","transferStatus":"uncleared"},
        {"categoryId":null,"legId":"lg-y","amount":-50,"transferAccountId":"savings","transferStatus":"uncleared"}
    ])).unwrap();
    let incoming = BankTransaction {
        fit: "credit".into(),
        date: "2026-10-12".into(),
        payee: "Shop".into(),
        memo: String::new(),
        amount: 50,
        transfer_account_id: None,
    };
    let row = bank_import::review(&b, "savings", vec![incoming])
        .unwrap()
        .remove(0);
    let attach = |n| {
        let candidate = row
            .candidate_details
            .iter()
            .find(|d| d.split_index == n)
            .unwrap();
        bank_import::apply(
            b.clone(),
            "savings",
            vec![Choice {
                row: row.clone(),
                action: "match".into(),
                match_id: Some(candidate.id.clone()),
            }],
        )
        .unwrap()
    };
    let (left, right) = (attach(0), attach(1));
    for (index, local, remote) in [(0, &left, &right), (1, &right, &left)] {
        let result = merge_automatic(Some(&b), local, remote).unwrap();
        let lines = &result.budget.transactions[0].splits;
        assert_eq!(lines[index].extra["transferStatus"], "cleared");
        assert_eq!(lines[1 - index].extra["transferStatus"], "uncleared");
        assert!(!lines[1 - index].extra.contains_key("bankImportIds"));
        assert!(result.superseded_remote);
    }
}

#[test]
fn a_deliberate_unclear_on_the_default_value_is_distinct_from_no_decision() {
    let b = evidence_budget();
    let manual = urbudget_core::commands::apply(
        b.clone(),
        "workflow",
        &json!({"action":{
            "type":"bulk","ids":["t"],"operation":"status","accountId":"cash","value":"uncleared"
        }}),
    )
    .unwrap()
    .budget;
    assert_ne!(manual, b);
    let matched = bank_match(b.clone(), "t", "row", "-1.00");
    both(&b, &manual, &matched, |out| {
        assert_eq!(out.transactions[0].status, Cleared::Uncleared);
        assert!(out.transactions[0].extra.contains_key("bankImportMatches"));
        urbudget_core::format::check_checkpoint(out, 4).unwrap();
    });
    // A rematch after this instruction is an intentional later action.
    assert_eq!(
        bank_match(manual, "t", "row", "-1.00").transactions[0].status,
        Cleared::Cleared
    );
}

#[test]
fn releasing_a_match_preserves_prior_approval_and_independent_payee() {
    for approved in [true, false] {
        let mut b = evidence_budget();
        b.transactions[0]
            .extra
            .insert("approved".into(), json!(approved));
        b.transactions[0]
            .extra
            .insert("importedPayee".into(), json!("Earlier import"));
        let mut second = evidence_budget().transactions.remove(0);
        second.id = "second".into();
        b.transactions.push(second);
        let first = bank_match(b.clone(), "t", "shared", "-1.00");
        let last = bank_match(b.clone(), "second", "shared", "-1.00");
        let merged = merge_automatic(Some(&b), &last, &first).unwrap();
        let lost = &merged.budget.transactions[0].extra;
        assert_eq!(lost["approved"], approved);
        assert_eq!(lost["importedPayee"], "Earlier import");
        let owner = &merged.budget.transactions[1].extra;
        assert_eq!(owner["approved"], false);
        assert_eq!(owner["importedPayee"], "Shop");
    }
}

#[test]
fn opposing_explicit_defaults_and_clears_use_acceptance_order_and_protect_the_loser() {
    let b = evidence_budget();
    let change = |value: &str| {
        urbudget_core::commands::apply(b.clone(), "workflow",
        &json!({"action":{"type":"bulk","ids":["t"],"operation":"status","accountId":"cash","value":value}})
    ).unwrap().budget
    };
    let clear = change("cleared");
    let un_clear = change("uncleared");
    for (last, first) in [(&un_clear, &clear), (&clear, &un_clear)] {
        let merged = merge_automatic(Some(&b), last, first).unwrap();
        assert_eq!(
            merged.budget.transactions[0].status,
            last.transactions[0].status
        );
        assert!(merged.superseded_remote);
        urbudget_core::format::check_checkpoint(&merged.budget, 4).unwrap();
    }
}

#[test]
fn a_manual_clear_after_matching_survives_a_competing_bank_link_on_old_files() {
    for schema in [2, 3] {
        let mut b = base();
        b.schema_version = schema;
        let mut second = b.transactions[0].clone();
        second.id = "second".into();
        b.transactions.push(second);
        let imported = bank_match(b.clone(), "t", "claim", "-1.00");
        let explicit = urbudget_core::commands::apply(imported.clone(), "workflow", &json!({
            "action":{"type":"bulk","ids":["t"],"operation":"status","accountId":"cash","value":"cleared"}
        })).unwrap().budget;
        assert_ne!(imported, explicit);
        let other = bank_match(b.clone(), "second", "claim", "-1.00");
        let merged = merge_automatic(Some(&b), &other, &explicit).unwrap();
        assert_eq!(merged.budget.schema_version, schema);
        assert_eq!(merged.budget.transactions[0].status, Cleared::Cleared);
        assert!(!merged.budget.transactions[0].extra.contains_key("bankManualClears"));
    }
}
