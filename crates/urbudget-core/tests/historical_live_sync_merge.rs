use serde_json::json;
use urbudget_core::{
    commands,
    domain::{self, Budget},
    engine,
    sync_merge::{merge_reviewed, ReviewedChoice},
};
const M: &str = "2027-01";
fn cash() -> Budget {
    serde_json::from_value(json!({"schemaVersion":3,"name":"Audit","currency":"USD","calculationAsOfMonth":M,
"accounts":[{"id":"cash","kind":"cash","name":"Checking","openingBalance":100000,"archived":false}],
"categories":[{"id":"food","name":"Food","group":"Everyday","target":0}],"transactions":[],"assignments":[]})).unwrap()
}
fn row(b: &mut Budget, id: &str, date: &str, n: i64) {
    let split = if n < 0 {
        json!({"categoryId":"food","amount":n})
    } else {
        json!({"categoryId":null,"unassigned":true,"amount":n})
    };
    b.transactions.push(serde_json::from_value(json!({"id":id,"accountId":"cash","payee":"Test","memo":"","date":date,"amount":n,"splits":[split],"status":"cleared"})).unwrap());
}
use urbudget_core::{bank_statement, sync_merge::merge};
fn amount(b: &Budget) -> i64 {
    domain::validate(b).unwrap();
    engine::calculate_at(b, M, M).unwrap().accounts[0].balance
}
fn adj(b: &Budget, id: &str) -> Budget {
    domain::reconcile(b.clone(), "cash", 90_000, "2027-01-12", id).unwrap()
}
fn check_pair(b: &Budget, l: &Budget, r: &Budget, expected: i64) {
    assert_eq!(amount(l), expected);
    assert_eq!(amount(r), expected);
    for (a, z) in [(l, r), (r, l)] {
        for m in [
            merge(Some(b), a, z, &Default::default()).unwrap(),
            merge_reviewed(Some(b), a, z, &Default::default()).unwrap(),
        ] {
            assert_eq!(m.conflicts.len(), 1);
            let k = &m.conflicts[0];
            assert_eq!(k.about["adjustment"], true);
            let opts = [(
                k.key.clone(),
                ReviewedChoice {
                    fingerprint: k.fingerprint.clone(),
                    side: k.about["answers"][1].as_str().unwrap().into(),
                },
            )]
            .into_iter()
            .collect();
            let m = merge_reviewed(Some(b), a, z, &opts).unwrap();
            assert!(m.conflicts.is_empty());
            assert_eq!(amount(&roundtrip(a, z, &m.budget)), expected);
            if a.transactions
                .iter()
                .chain(&z.transactions)
                .any(|t| t.id == "debit")
            {
                assert!(m.budget.transactions.iter().any(|t| t.id == "debit"));
            }
        }
    }
}
#[test]
fn independent_equal_purchases() {
    let b = cash();
    let (mut a, mut z) = (b.clone(), b.clone());
    row(&mut a, "first", "2027-01-10", -10000);
    row(&mut z, "second", "2027-01-10", -10000);
    let m = merge_reviewed(Some(&b), &a, &z, &Default::default()).unwrap();
    assert!(m.conflicts.is_empty());
    assert_eq!(amount(&m.budget), 80000);
}
#[test]
fn same_statement_twice() {
    let b = cash();
    check_pair(&b, &adj(&b, "mobile"), &adj(&b, "desktop"), 90_000);
}
#[test]
fn adjustment_and_cleared_purchase() {
    let b = cash();
    let mut r = b.clone();
    row(&mut r, "debit", "2027-01-10", -10_000);
    check_pair(&b, &adj(&b, "mobile"), &r, 90_000);
}
#[test]
fn after_cutoff_control() {
    let b = cash();
    let mut r = b.clone();
    row(&mut r, "new", "2027-01-13", -10_000);
    let m = merge_reviewed(Some(&b), &adj(&b, "adj"), &r, &Default::default()).unwrap();
    assert!(m.conflicts.is_empty() && m.notes.is_empty());
    assert_eq!(amount(&m.budget), 80_000);
}
fn import(b: &Budget, account: &str, peer: &str, entries: &[(&str, &str)]) -> Budget {
    let mut doc = "Date,Payee,Memo,Amount,TransferAccountId\n".to_owned();
    for &(date, amount) in entries {
        doc.push_str(&format!(
            "2027-01-{date},Transfer,Internal,{amount},{peer}\n"
        ));
    }
    let session = bank_statement::start_prepared(&doc, account, "test", "demo");
    let res = bank_statement::preview_statement(b, account, &doc, &session).unwrap();
    let choices = res
        .review
        .items
        .iter()
        .map(|i| json!({"row":i.row,"action":"new"}))
        .collect::<Vec<_>>();
    commands::apply(
        b.clone(),
        "bankApply",
        &json!({"accountId":account,"choices":choices}),
    )
    .unwrap()
    .budget
}
#[test]
fn repeated_transfers() {
    let mut b = cash();
    b.accounts.push(
        serde_json::from_value(
            json!({"id":"save","kind":"cash","name":"Savings","openingBalance":0,"archived":false}),
        )
        .unwrap(),
    );
    let a = import(&b, "cash", "save", &[("10", "-100.00"), ("11", "-100.00")]);
    let z = import(&b, "save", "cash", &[("11", "100.00")]);
    assert_eq!(a.transactions.len(), 2);
    for (l, r) in [(&a, &z), (&z, &a)] {
        let first = merge_reviewed(Some(&b), l, r, &Default::default()).unwrap();
        assert_eq!(first.conflicts.len(), 2);
        for pick in [0, 1, 2, 3] {
            let opts = first
                .conflicts
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    assert_eq!(k.about["transferPair"], true);
                    let answer = if pick == i || pick == 3 { 0 } else { 1 };
                    (
                        k.key.clone(),
                        ReviewedChoice {
                            fingerprint: k.fingerprint.clone(),
                            side: k.about["answers"][answer].as_str().unwrap().into(),
                        },
                    )
                })
                .collect();
            let m = merge_reviewed(Some(&b), l, r, &opts);
            if pick == 3 {
                assert!(m.is_err() || !m.unwrap().conflicts.is_empty());
            } else {
                let m = m.unwrap();
                assert!(m.conflicts.is_empty());
                assert_eq!(m.budget.transactions.len(), if pick == 2 { 3 } else { 2 });
            }
        }
    }
}
use urbudget_core::{quick_assign, store::Store, workflows};
fn roundtrip(l: &Budget, r: &Budget, merged: &Budget) -> Budget {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("probe.db");
    let mut s = Store::open(&path).unwrap();
    let token = s.status().unwrap().token;
    let saved = s.save(l, &token).unwrap();
    s.save_synced(merged, &saved.token, 2, r).unwrap();
    drop(s);
    Store::open(&path).unwrap().load().unwrap().budget
}
fn approve_from_preview(b: &Budget, month: &str, c: &str) -> Budget {
    let ids = vec![c.to_string()];
    let q = quick_assign::underfunded_preview(b, month, &ids, true, None).unwrap();
    assert!(q.future_shortfalls.is_empty());
    assert!(q.unassigned_after >= 0);
    let mut action = json!({"type":"autoAssign","mode":"underfunded","month":month,"categories":ids,"limitToAvailable":true,
 "expectedChanges":q.changes,"expectedUnassignedAfter":q.unassigned_after,"expectedAsOfMonth":q.as_of_month,
 "expectedFunding":{"capacity":q.capacity,"futureReadyToAssign":q.future_ready_to_assign,"futureShortfalls":q.future_shortfalls}});
    if let Some(day) = q.as_of_date {
        action["expectedAsOfDate"] = json!(day);
    }
    let mut v = workflows::apply(b.clone(), &action).unwrap();
    v.extra
        .insert("calculationAsOfMonth".into(), json!(q.as_of_month));
    v
}
fn cat(b: &mut Budget, id: &str, target: i64) {
    b.categories.push(
        serde_json::from_value(
            json!({"id":id,"name":id,"group":"Everyday","target":target,"goal":{"goal_type":"MF"}}),
        )
        .unwrap(),
    );
}
#[test]
fn limited_plans() {
    let mut b = cash();
    cat(&mut b, "housing", 70_000);
    cat(&mut b, "travel", 70_000);
    let a = approve_from_preview(&b, M, "housing");
    let z = approve_from_preview(&b, "2027-02", "travel");
    let assigned = |v: &Budget| v.assignments.iter().map(|a| a.amount).sum::<i64>();
    let sequential = approve_from_preview(&z, M, "housing");
    assert_eq!(assigned(&sequential), 100_000);
    for (l, r) in [(&a, &z), (&z, &a)] {
        let m = merge_reviewed(Some(&b), l, r, &Default::default()).unwrap();
        assert!(m.conflicts.is_empty());
        assert!(m.notes.iter().any(|n| n.contains("February")));
        let receiver = merge_reviewed(Some(l), l, &m.budget, &Default::default()).unwrap();
        assert!(receiver.notes.iter().any(|text| text.contains("February")));
        let saved = roundtrip(l, r, &m.budget);
        assert_eq!(assigned(&saved), 140000);
        assert_eq!(
            engine::calculate_at(&saved, M, M)
                .unwrap()
                .future_ready_to_assign,
            -40000
        );
    }
}

#[test]
fn automatic_conflicts_keep_all_postings_and_choose_the_pending_assignment() {
    use urbudget_core::sync_merge::merge_automatic;
    let mut base = cash();
    base.assignments.push(
        serde_json::from_value(json!({"month":M,"categoryId":"food","amount":1000})).unwrap(),
    );
    for refund in [false, true] {
        let mut left = adj(&base, "adjustment");
        if refund {
            row(&mut left, "refund", "2027-01-10", 2000);
        }
        let mut right = base.clone();
        row(&mut right, "purchase", "2027-01-12", -10_000);
        left.assignments[0].amount = 2000;
        right.assignments[0].amount = 3000;
        left.name = "One".into();
        right.name = "Two".into();
        for (pending, accepted) in [(&left, &right), (&right, &left)] {
            let result = merge_automatic(Some(&base), pending, accepted).unwrap();
            assert!(result.conflicts.is_empty() && result.superseded_remote);
            let saved = roundtrip(pending, accepted, &result.budget);
            assert_eq!(saved.name, pending.name);
            assert_eq!(saved.assignments, pending.assignments);
            assert_eq!(amount(&saved), if refund { 82_000 } else { 80_000 });
            let third = merge_automatic(Some(&base), &base, &saved).unwrap();
            assert_eq!(third.budget, saved);
            assert!(!third.superseded_remote);
        }
    }
}

#[test]
fn automatic_transfers_never_guess_between_equal_amounts() {
    use urbudget_core::sync_merge::merge_automatic;
    let mut base = cash();
    base.accounts.push(
        serde_json::from_value(
            json!({"id":"save","kind":"cash","name":"Savings","openingBalance":0,"archived":false}),
        )
        .unwrap(),
    );
    for (debits, credits) in [(2, 1), (33, 32)] {
        let a = import(&base, "cash", "save", &vec![("10", "-100.00"); debits]);
        let b = import(&base, "save", "cash", &vec![("10", "100.00"); credits]);
        assert_eq!(
            (a.transactions.len(), b.transactions.len()),
            (debits, credits)
        );
        for (pending, accepted) in [(&a, &b), (&b, &a)] {
            let result = merge_automatic(Some(&base), pending, accepted).unwrap();
            assert!(result.conflicts.is_empty() && !result.superseded_remote);
            let saved = roundtrip(pending, accepted, &result.budget);
            assert_eq!(saved.transactions.len(), debits + credits);
            for t in a.transactions.iter().chain(&b.transactions) {
                assert!(saved.transactions.contains(t));
            }
        }
    }
}

#[test]
fn passive_shortfall_follows_the_current_balance_on_every_device() {
    use urbudget_core::sync_merge::{funding_notes, merge_automatic};
    let mut base = cash();
    cat(&mut base, "housing", 70_000);
    cat(&mut base, "travel", 70_000);
    let a = approve_from_preview(&base, M, "housing");
    let b = approve_from_preview(&base, "2027-02", "travel");
    for (pending, accepted) in [(&a, &b), (&b, &a)] {
        let result = merge_automatic(Some(&base), pending, accepted).unwrap();
        assert!(result.conflicts.is_empty() && result.notes.is_empty());
        let synced = roundtrip(pending, accepted, &result.budget);
        let notes = funding_notes(&synced);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("February"));
        for prior in [&base, pending, accepted, &synced] {
            let next = merge_automatic(Some(prior), prior, &synced).unwrap();
            assert_eq!(funding_notes(&next.budget), notes);
        }
        let mut corrected = synced;
        row(&mut corrected, "extra-income", "2027-01-01", 40_000);
        assert!(funding_notes(&corrected).is_empty());
    }
}

#[test]
fn same_month_independent_approvals_combine_without_splitting_a_move() {
    use urbudget_core::sync_merge::{funding_notes, merge_automatic};
    let mut base = cash();
    cat(&mut base, "housing", 70_000);
    cat(&mut base, "travel", 70_000);
    let a = approve_from_preview(&base, M, "housing");
    let b = approve_from_preview(&base, M, "travel");
    for (pending, accepted) in [(&a, &b), (&b, &a)] {
        let merged = merge_automatic(Some(&base), pending, accepted).unwrap();
        assert!(!merged.superseded_remote);
        let out = roundtrip(pending, accepted, &merged.budget);
        assert_eq!(
            out.assignments.iter().map(|a| a.amount).sum::<i64>(),
            140_000
        );
        assert_eq!(out.extra["moneyMoves"].as_array().unwrap().len(), 2);
        assert_eq!(funding_notes(&out).len(), 1);
    }
    let assign = |b: &mut Budget, id: &str, n: i64| {
        b.assignments
            .push(serde_json::from_value(json!({"month":M,"categoryId":id,"amount":n})).unwrap());
    };
    assign(&mut base, "housing", 50_000);
    let mut local = base.clone();
    local.assignments[0].amount = 45_000;
    let mut remote = base.clone();
    remote.assignments[0].amount = 35_000;
    assign(&mut remote, "travel", 15_000);
    assign(&mut remote, "food", 5_000);
    remote.extra.insert("moneyMoves".into(),json!([
      {"month":M,"changes":[{"categoryId":"housing","amount":-15000},{"categoryId":"travel","amount":15000}]},
      {"month":M,"changes":[{"categoryId":"food","amount":5000}]}
    ]));
    let merged = merge_automatic(Some(&base), &local, &remote).unwrap();
    assert!(merged.superseded_remote);
    assert_eq!(merged.budget.assignments.len(), 2);
    assert!(merged.budget.assignments.contains(&local.assignments[0]));
    assert!(merged.budget.assignments.contains(&remote.assignments[2]));
    assert_eq!(
        merged.budget.extra["moneyMoves"],
        json!([remote.extra["moneyMoves"][1]])
    );
}

#[test]
fn concurrent_repayment_keeps_its_parent_and_all_independent_postings() {
    use urbudget_core::{reimburse, sync_merge::merge_automatic};
    let mut base = cash();
    row(&mut base, "dinner", "2026-10-01", -100);
    let mut paid = reimburse::reimburse(
        base.clone(),
        serde_json::from_value(json!({"expenseId":"dinner","amount":50,
            "deposit":{"id":"return","accountId":"cash","date":"2026-10-02","payee":"Sam"}}))
        .unwrap(),
    )
    .unwrap();
    let mut removed = cash();
    row(&mut paid, "purchase-a", "2026-10-03", -200);
    row(&mut removed, "purchase-b", "2026-10-04", -300);
    for (local, remote) in [(&paid, &removed), (&removed, &paid)] {
        let merged = merge_automatic(Some(&base), local, remote).unwrap();
        assert!(merged.conflicts.is_empty());
        assert_eq!(merged.budget.transactions.len(), 4);
        assert_eq!(amount(&merged.budget), 99_450);
        for original in paid.transactions.iter().chain(&removed.transactions) {
            assert!(merged.budget.transactions.contains(original));
        }
        let synced = merge_automatic(Some(remote), remote, &merged.budget).unwrap();
        assert_eq!(synced.budget, merged.budget);
        // A subsequent explicit deletion with an existing link stays deleted.
        let mut deleted = merged.budget.clone();
        deleted.transactions.retain(|t| t.id != "dinner");
        let mut unrelated = merged.budget.clone();
        row(&mut unrelated, "new", "2026-10-05", -5);
        let later = merge_automatic(Some(&merged.budget), &deleted, &unrelated).unwrap();
        assert!(!later.budget.transactions.iter().any(|t| t.id == "dinner"));
    }
}

#[test]
fn competing_payment_ids_align_funding_history_before_comparing_months() {
    use urbudget_core::sync_merge::merge_automatic;
    let mut base = cash();
    base.accounts.push(
        serde_json::from_value(
            json!({"id":"visa","name":"Visa","kind":"credit","openingBalance":0,"archived":false}),
        )
        .unwrap(),
    );
    base.categories.push(serde_json::from_value(json!({"id":"payment","name":"Payment","group":"Cards","paymentAccountId":"visa","target":0})).unwrap());
    for (fund_a, fund_b) in [(500, 0), (0, 300), (500, 300)] {
        let edit = |id: &str, funds: i64| {
            let mut b = base.clone();
            b.categories[1].id = id.to_owned();
            row(&mut b, id, "2027-01-03", -100);
            if funds != 0 {
                b.assignments.push(
                    serde_json::from_value(json!({"categoryId":id,"amount":funds,"month":M}))
                        .unwrap(),
                );
                b.extra.insert("moneyMoves".into(), json!([{"operationId":id,"month":M,"changes":[{"categoryId":id,"amount":funds}]}]));
            }
            b
        };
        let a = edit("a", fund_a);
        let b = edit("b", fund_b);
        for (pending, accepted, value, other) in
            [(&a, &b, fund_a, fund_b), (&b, &a, fund_b, fund_a)]
        {
            let joined = merge_automatic(Some(&base), pending, accepted).unwrap();
            assert!(joined.conflicts.is_empty() && joined.superseded_remote);
            let out = joined.budget;
            let winner = &pending.categories[1].id;
            assert_eq!(amount(&out), 99_800);
            assert_eq!(out.categories.len(), 2);
            assert_eq!(out.assignments.len(), 1);
            assert_eq!(&out.assignments[0].category_id, winner);
            assert_eq!(
                out.assignments[0].amount,
                if value != 0 { value } else { other }
            );
            let moves = &out.extra["moneyMoves"];
            assert_eq!(moves.as_array().unwrap().len(), 1);
            assert_eq!(moves[0]["changes"][0]["categoryId"], *winner);
            assert_eq!(moves[0]["changes"][0]["amount"], out.assignments[0].amount);
            assert!(
                out.transactions.contains(&a.transactions[0])
                    && out.transactions.contains(&b.transactions[0])
            );
        }
    }
}

#[test]
fn an_unknown_cross_record_error_cannot_replace_an_entire_budget() {
    use urbudget_core::sync_merge::merge_automatic;
    let base = cash();
    let (mut a, mut b) = (base.clone(), base.clone());
    row(&mut a, "a", "2027-01-01", -100);
    row(&mut b, "b", "2027-01-02", -200);
    // A converts Food to a payment category while B spends from Food.
    // Both versions validate, but spending directly from a payment category is invalid.
    a.accounts.push(
        serde_json::from_value(
            json!({"id":"visa","name":"Visa","kind":"credit","openingBalance":0,"archived":false}),
        )
        .unwrap(),
    );
    a.categories.push(
        serde_json::from_value(json!({"id":"other","name":"Other","group":"Everyday","target":0}))
            .unwrap(),
    );
    a.transactions[0].splits[0].category_id = Some("other".into());
    a.categories[0]
        .extra
        .insert("paymentAccountId".into(), json!("visa"));
    for side in [&a, &b] {
        domain::validate(side).unwrap();
    }
    for (left, right) in [(&a, &b), (&b, &a)] {
        // One side's save can't apply, so it is set aside. The other's is untouched.
        let out = merge_automatic(Some(&base), left, right).unwrap();
        domain::validate(&out.budget).unwrap();
        assert!([a.transactions.len(), b.transactions.len()].contains(&out.budget.transactions.len()));
    }
}
