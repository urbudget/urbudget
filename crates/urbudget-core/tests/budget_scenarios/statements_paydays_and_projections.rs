//! Statements, fresh starts, paydays, Quick assign and projections, end to end through the same
//! persisted commands as the apps.
use super::*;
use urbudget_core::{domain::Cleared, plan, reimburse};

fn statement_at(b: &Budget, date: &str, amount: i64) -> Budget {
    saved(
        b,
        "reconcile",
        json!({"accountId":"cash","balance":amount,"date":date,"adjustmentId":"adj"}),
    )
    .unwrap()
}

#[test]
fn later_cleared_rows_stay_outside_the_statement_including_split_transfers() {
    let mut b = base(0, Value::Null);
    b.accounts.push(serde_json::from_value(json!({"id":"other","name":"Bank","kind":"cash","openingBalance":50000,"archived":false})).unwrap());
    txn(&mut b, "2027-01-12", "cash", -10000, "food");
    txn(&mut b, "2027-01-13", "cash", -5000, "food");
    txn(&mut b, "2027-02-03", "other", -4000, "food");
    b.transactions[2].splits=serde_json::from_value(json!([{"amount":-2500,"transferAccountId":"cash","transferStatus":"cleared"},{"amount":-1500,"categoryId":"food"}])).unwrap();
    let context = CalculationContext::new(M, "2027-01-12").unwrap();
    let summary = engine::calculate_in(&b, M, &context).unwrap();
    assert_eq!(summary.accounts[0].cleared_through_today, Some(90000));
    let exact = statement_at(&b, "2027-01-12", 90000);
    assert_eq!(exact.transactions.len(), 3);
    assert_eq!(balance(&exact), (87500, 87500));
    assert_eq!(exact.transactions[0].status, Cleared::Reconciled);
    assert_eq!(exact.transactions[1].status, Cleared::Cleared);
    assert_eq!(
        exact.transactions[2].splits[0].extra["transferStatus"],
        "cleared"
    );
    let adjusted = statement_at(&b, "2027-01-12", 88000);
    assert_eq!(adjusted.transactions.last().unwrap().amount, -2000);
    assert_eq!(balance(&adjusted), (85500, 85500));
}

#[test]
fn fresh_start_keeps_the_reconciled_balance_on_both_creation_paths() {
    let mut b = base(0, Value::Null);
    txn(&mut b, "2027-01-10", "cash", -10000, "food");
    let source = statement_at(&b, "2027-01-12", 90000);
    let mut window = source.clone();
    window.transactions.clear();
    window.accounts[0].opening_balance = 90000;
    for next in [
        fresh_start::create(&source, "New", "2027-01-12").unwrap(),
        fresh_start::prepare(window, &source).unwrap(),
    ] {
        let reopened = re(&next);
        assert_eq!(balance(&reopened), (90000, 90000));
    }
}

#[test]
fn independently_matched_statements_are_noted_and_later_activity_is_kept_quietly() {
    let b = base(0, Value::Null);
    let checked = |id: &str| {
        let mut v = b.clone();
        txn(&mut v, "2027-01-10", "cash", -10000, "food");
        v.transactions[0].id = id.into();
        statement_at(&v, "2027-01-12", 90000)
    };
    let a = checked("a");
    consensus(&b, &a, &checked("other"));
    let mut later = b.clone();
    txn(&mut later, "2027-01-13", "cash", -5000, "food");
    assert_eq!(merged(&b, &a, &later), vec![(0, 85000); 4]);
}

#[test]
fn resolving_one_withdrawal_cannot_orphan_either_return() {
    let b = base(0, Value::Null);
    let mut manual = b.clone();
    txn(&mut manual, "2027-01-10", "cash", -10000, "food");
    let paid = |mut v: Budget, id: &str| {
        v.transactions[0].date = "2026-01-10".into();
        let request=serde_json::from_value(json!({"expenseId":v.transactions[0].id,"amount":10000,"deposit":{"accountId":"cash","date":"2026-01-11","id":id,"status":"cleared"}})).unwrap();
        re(&reimburse::reimburse(v, request).unwrap())
    };
    let a = paid(import_one(&manual), "back1");
    let z = paid(import_one(&b), "back2");
    for (l, r) in [(&a, &z), (&z, &a)] {
        let pending = merge_reviewed(Some(&b), l, r, &Default::default()).unwrap();
        let conflict = &pending.conflicts[0];
        assert_eq!(conflict.key, "budget/validation");
        for side in ["local", "cloud"] {
            let answer = ReviewedChoice {
                side: side.into(),
                fingerprint: conflict.fingerprint.clone(),
            };
            let decided =
                merge_reviewed(Some(&b), l, r, &[(conflict.key.clone(), answer)].into()).unwrap();
            assert!(decided.conflicts.is_empty());
            let v = re(&decided.budget);
            assert_eq!(balance(&v), (100000, 100000));
            assert_eq!(v.transactions.len(), 2);
            assert_eq!(
                v.transactions[1].splits.iter().find_map(reimburse::link),
                Some(v.transactions[0].id.as_str())
            );
        }
    }
}

#[test]
fn repeated_fresh_starts_preserve_exact_rows_across_overlapping_files() {
    let b = base(0, Value::Null);
    let mut a = import(b.clone(), review(&b, X));
    a.transactions[0]
        .extra
        .insert("approved".into(), json!(true));
    for _ in 0..2 {
        a = re(&fresh_start::create(&a, "After", "2027-01-12").unwrap());
        assert_eq!(balance(&a).0, 99000);
        assert!(review(&a, X)[0].duplicate);
        assert_eq!(review(&a, Y)[0].suggested_action, "review");
        for lines in [format!("{X}{Y}"), format!("{Y}{X}"), Y.to_string()] {
            let rows = review(&a, &lines);
            let chosen = rows
                .into_iter()
                .map(|mut row| {
                    let action = if row.duplicate { "skip" } else { "new" };
                    assert_eq!(row.duplicate, row.payee == "Cafe");
                    if row.suggested_action == "review" {
                        row.suggested_action.clear();
                    }
                    Choice {
                        row,
                        action: action.into(),
                        match_id: None,
                    }
                })
                .collect();
            let result = bank(&a, chosen);
            assert_eq!(balance(&result), (90000, 90000));
            assert!(review(&result, &format!("{Y}{X}"))
                .iter()
                .all(|r| r.duplicate));
        }
    }
}

#[test]
fn bank_linked_card_retries_recognize_both_sides_of_the_id_boundary() {
    for size in [64, 65, 97] {
        let mut b = base(0, Value::Null);
        card(&mut b, 10000);
        let revision = accounts::card_payment_preview(&b, "cc", Some("cash"), None).unwrap().revision;
        let request = |day: &str| json!({"id":"p".repeat(size),"cardId":"cc","fromId":"cash","amount":10000,"date":"2027-01-10","through":day,"revision":revision});
        let pending = saved(&b, "cardPayment", request("2027-01-01")).unwrap();
        let mut debit = entry("visa", "2027-01-10", -10000);
        debit.transfer_account_id = Some("cc".into());
        let row = bank_import::review(&pending, "cash", vec![debit])
            .unwrap()
            .remove(0);
        let linked = bank(
            &pending,
            vec![Choice {
                row,
                action: "schedule".into(),
                match_id: None,
            }],
        );
        assert_eq!(balance(&linked), (90000, 90000));
        for day in ["2027-01-09", "2027-01-10", "2027-01-11"] {
            let retried = saved(&linked, "cardPayment", request(day)).unwrap();
            assert_eq!(retried.transactions, linked.transactions);
            assert_eq!(
                retried.extra.get("schedules"),
                linked.extra.get("schedules")
            );
            assert_eq!(balance(&retried), (90000, 90000));
            let mut different = request(day);
            different["amount"] = json!(9999);
            assert!(saved(&linked, "cardPayment", different).is_err());
        }
    }
}

#[test]
fn quick_assign_checks_the_dated_gap_even_when_both_display_zero() {
    let mut b = base(10000, json!({"goal_type":"MF"}));
    extra(&mut b, "other", 0, Value::Null);
    b.accounts[0].opening_balance = 20000;
    ass(&mut b, F, "other", 10000);
    let preview = |b: &Budget| {
        let q = quick_assign::underfunded_preview(b, M, &["food".into()], false, None).unwrap();
        json!({"type":"autoAssign","mode":"underfunded","categories":["food"],"month":M,"limitToAvailable":false,
            "expectedChanges":q.changes,"expectedUnassignedAfter":q.unassigned_after,"expectedAsOfMonth":q.as_of_month,
            "expectedFunding":{"futureReadyToAssign":q.future_ready_to_assign,"futureShortfalls":q.future_shortfalls,"capacity":q.capacity}})
    };
    let approved = preview(&b);
    ass(&mut b, M, "other", 9000);
    let refreshed = preview(&b);
    assert_eq!(
        approved["expectedUnassignedAfter"],
        refreshed["expectedUnassignedAfter"]
    );
    assert!(workflows::apply(b.clone(), &approved).is_err());
    let mut legacy = approved.clone();
    legacy.as_object_mut().unwrap().remove("expectedFunding");
    assert!(workflows::apply(b.clone(), &legacy).is_err());
    // Isolate each guard. The capacity, signed balance and dated deficits
    // must all still match, even if the allocations themselves do.
    for (field, wrong) in [
        ("capacity", json!(10000)),
        ("futureReadyToAssign", json!(0)),
        (
            "futureShortfalls",
            json!([{"month":"2027-03","amount":9000}]),
        ),
    ] {
        let mut changed = refreshed.clone();
        changed["expectedFunding"][field] = wrong;
        assert!(workflows::apply(b.clone(), &changed).is_err(), "{field}");
    }
    let confirmed = workflows::apply(b, &refreshed).unwrap();
    assert_eq!(summary(&confirmed, M).future_shortfalls[0].amount, 9000);
}

#[test]
fn imported_and_scheduled_paydays_reduce_only_their_own_month() {
    for schedule in [false, true] {
        let mut b = base(0, Value::Null);
        b.extra.insert("expectedIncome".into(), json!(100000));
        b.extra.insert("payday".into(), json!(15));
        let rows = review(&b, "2027-02-22,Salary,1000.00,pay22\n");
        b = import(b, rows);
        if schedule {
            sched(&mut b, "salary", "never");
        }
        for payday in [0, 15] {
            b.extra.insert("payday".into(), json!(payday));
            let graph = |end: &str| reports::forecast(&b, "2027-01-01", end).unwrap();
            let full = graph("2027-03-31");
            let january = graph("2027-01-31");
            let partial = graph("2027-02-17");
            for short in [january, partial] {
                assert_eq!(
                    short.ahead.change,
                    &full.ahead.change[..short.ahead.change.len()]
                );
                assert_eq!(*short.ahead.change.last().unwrap(), 100000);
            }
            assert_eq!(
                full.closing_balances["cash"] + full.ahead.change.last().unwrap(),
                400000
            );
        }
    }
}

#[test]
fn scheduled_card_payment_releases_a_reserve_and_a_purchase_builds_one() {
    for payment in [false, true] {
        let mut b = base(0, Value::Null);
        card(&mut b, if payment { 10000 } else { 0 });
        ass(&mut b, M, if payment { "pay" } else { "food" }, 10000);
        if payment {
            txn(&mut b, "2027-02-10", "cash", -10000, "payment");
        } else {
            txn(&mut b, "2027-02-10", "cc", -10000, "food");
        }
        sched(&mut b, "cc-event", "never");
        let planned = plan::plan(&b, "2027-01-01", M, F).unwrap();
        let entered = post(&b, "2027-02-10");
        let actual = summary(&entered, F);
        assert_eq!(
            planned.months[1].categories[1].available,
            actual.categories[1].available
        );
        assert_eq!(
            actual.categories[1].available,
            if payment { 0 } else { 10000 }
        );
    }
}

// Deterministic generator so a failing iteration can be reproduced in CI.
fn draw(state: &mut u64, range: i64) -> i64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 32) as i64) % range
}

#[test]
fn projection_matches_posting_across_split_orders_and_accounts() {
    let mut state = 0x5eed2027;
    for i in 0..1024 {
        let mut b = base(0, Value::Null);
        extra(&mut b, "rent", 0, Value::Null);
        let (x, y) = (1 + draw(&mut state, 40000), 1 + draw(&mut state, 40000));
        let account = if i % 2 == 0 {
            "cash"
        } else {
            card(&mut b, 0);
            "cc"
        };
        ass(&mut b, M, "food", x);
        ass(&mut b, M, "rent", y);
        txn(&mut b, "2027-02-09", account, -x - y, "food");
        b.transactions[0].splits = serde_json::from_value(json!([
            {"amount":-x,"categoryId":"food"},{"amount":-y,"categoryId":"rent"}
        ]))
        .unwrap();
        let mut baseline = None;
        for _ in 0..2 {
            b.transactions[0].splits.reverse();
            let actual = summary(&b, F);
            let mut scheduled = b.clone();
            sched(&mut scheduled, "bill", "never");
            let p = plan::plan(&scheduled, "2027-01-01", F, F).unwrap();
            let figures = |rows: &[domain::CategorySummary]| {
                rows.iter()
                    .map(|r| (r.activity, r.available))
                    .collect::<Vec<_>>()
            };
            assert!(p.shortfalls.is_empty(), "case {i}");
            assert_eq!(
                figures(&p.months[0].categories),
                figures(&actual.categories),
                "case {i}"
            );
            if let Some(first) = baseline.replace(figures(&actual.categories)) {
                assert_eq!(first, figures(&actual.categories), "case {i}");
            }
        }
    }
}

#[test]
fn changing_the_window_preserves_carry_and_the_proposed_raise_covers_the_bill() {
    let mut state = 0xc0ffee;
    for i in 0..1024 {
        let target = 100 + draw(&mut state, 15000);
        let extra = draw(&mut state, 9000);
        let deficit = 1 + draw(&mut state, 18000);
        let mut b = base(target, json!({"goal_type":"MF"}));
        ass(&mut b, F, "food", target + extra);
        txn(
            &mut b,
            "2027-04-10",
            "cash",
            -(3 * target + extra + deficit),
            "food",
        );
        sched(&mut b, "bill", "never");
        let p = plan::plan(&b, "2027-01-01", M, "2027-04").unwrap();
        let april = plan::plan(&b, "2027-01-01", "2027-04", "2027-04").unwrap();
        assert_eq!(
            april.months[0].categories[0].available, -deficit,
            "case {i}"
        );
        assert_eq!(p.months[3].categories[0].available, -deficit, "case {i}");
        let raise = p.shortfalls[0].per_month;
        let contribution = |n: i64| 2 * n + (n - extra).max(0);
        assert!(
            contribution(raise) >= deficit && contribution(raise - 100) < deficit,
            "case {i}"
        );
        let raised = workflows::apply(
            b,
            &json!({"type":"setTargetChange","from":F,"categoryId":"food",
            "target":target+raise,"goal":{"goal_type":"MF","goal_creation_month":"2027-02-01"}}),
        )
        .unwrap();
        let changed = plan::plan(&raised, "2027-01-01", M, "2027-04").unwrap();
        assert!(changed.shortfalls.is_empty(), "case {i}");
    }
}

#[test]
fn client_confirmation_fixture_matches_the_engine() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../shared/fixtures/assignment-confirmation.json"
    ))
    .unwrap();
    let mut b = base(
        fixture["target"].as_i64().unwrap(),
        json!({"goal_type":"MF"}),
    );
    b.accounts[0].opening_balance = fixture["cash"].as_i64().unwrap();
    extra(&mut b, "other", 0, Value::Null);
    ass(
        &mut b,
        M,
        "other",
        fixture["assignedThisMonth"].as_i64().unwrap(),
    );
    ass(
        &mut b,
        F,
        "other",
        fixture["assignedNextMonth"].as_i64().unwrap(),
    );
    let q = quick_assign::underfunded_preview(&b, M, &["food".into()], false, None).unwrap();
    assert_eq!(
        fixture["expectedFunding"],
        json!({"futureReadyToAssign":q.future_ready_to_assign,"futureShortfalls":q.future_shortfalls})
    );
    let applied=workflows::apply(b,&json!({"type":"autoAssign","mode":"underfunded","month":M,
        "categories":["food"],"expectedFunding":fixture["expectedFunding"],"expectedChanges":q.changes,
        "expectedUnassignedAfter":fixture["summary"]["readyToAssign"],"expectedAsOfMonth":M})).unwrap();
    let after = json!(summary(&applied, M));
    for (key, value) in fixture["summary"].as_object().unwrap() {
        assert_eq!(&after[key], value);
    }
}
