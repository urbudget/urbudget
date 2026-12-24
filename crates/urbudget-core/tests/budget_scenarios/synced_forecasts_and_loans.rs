//! Both sync entry points, reopening the SQLite files the apps write: bills in the Forecast,
//! opposite transfer imports, statements after reconciling, paydays, Quick assign across plans,
//! and car loan payments caught up.
use super::*;
use urbudget_core::{domain::Cleared, plan, reimburse};

fn recon(b: &Budget, id: &str, date: &str, n: i64) -> Budget {
    saved(
        b,
        "reconcile",
        json!({"accountId":"cash","date":date,"adjustmentId":id,"balance":n}),
    )
    .unwrap()
}
fn safe(b: &Budget, l: &Budget, r: &Budget, expected: i64) {
    assert_eq!(balance(l).0, expected);
    assert_eq!(balance(r).0, expected);
    for (n, actual) in merged(b, l, r) {
        assert!(n > 0 || actual == expected);
    }
}
fn purchase(b: &Budget, id: &str, date: &str) -> Budget {
    let mut b = b.clone();
    txn(&mut b, date, "cash", -10000, "food");
    b.transactions.last_mut().unwrap().id = id.into();
    re(&b)
}

fn with_bill(day: i64) -> Budget {
    let mut goal = need();
    goal["goal_day"] = json!(day);
    let mut b = base(50000, goal);
    b.extra.insert("forecastEveryday".into(), json!(0));
    b
}
fn forecast_total(b: &Budget, day: &str, end: &str) -> i64 {
    let f = reports::forecast(b, day, end).unwrap();
    let flow = f.closing_balances["cash"] + f.ahead.change.last().unwrap();
    flow
}
fn covered_bill(scheduled: bool) {
    let mut b = with_bill(10);
    txn(&mut b, "2027-02-15", "cash", -50000, "food");
    if scheduled {
        sched(&mut b, "rent", "never");
    }
    let b = re(&b);
    let day = "2027-01-30";
    assert_eq!(forecast_total(&b, day, "2027-02-12"), 100000);
    let long = forecast_total(&b, day, "2027-02-28");
    let point = |end: &str| reports::forecast(&b, day, end).unwrap().ahead.change[13];
    assert_eq!(long, 50000);
    assert_eq!(point("2027-02-12"), point("2027-02-28"));
}
#[test]
fn later_entered_bill() {
    covered_bill(false)
}
#[test]
fn later_scheduled_bill() {
    covered_bill(true)
}
#[test]
fn later_current_bill_control() {
    let mut b = with_bill(10);
    txn(&mut b, "2027-02-15", "cash", -50000, "food");
    assert_eq!(forecast_total(&b, "2027-02-01", "2027-02-12"), 100000);
}
fn compare_one_off(g: Value, target: i64, amt: i64) {
    let mut b = base(target, g);
    txn(&mut b, "2027-02-10", "cash", -amt, "food");
    let mut s = b.clone();
    sched(&mut s, "bill", "never");
    let calc =
        |end: &str| plan::plan(&s, "2027-01-01", M, end).unwrap().months[1].categories[0].available;
    assert_eq!(calc("2027-02"), calc("2027-12"));
    assert_eq!(calc("2027-02"), -10000);
}
#[test]
fn window_sensitivity_food() {
    compare_one_off(need(), 10000, 20000)
}
#[test]
fn horizon_savings_control() {
    compare_one_off(json!({"goal_type":"MF"}), 10000, 20000)
}
fn transfer(b: &Budget, account: &str, peer: &str, fit: &str, amount: i64) -> Budget {
    let item = BankTransaction {
        fit: fit.into(),
        date: "2027-01-10".into(),
        amount,
        transfer_account_id: Some(peer.into()),
        payee: "Transfer".into(),
        memo: "".into(),
    };
    let r = bank_import::review(b, account, vec![item])
        .unwrap()
        .remove(0);
    let matched = r.suggested_match_id.clone();
    let action = if matched.is_some() { "match" } else { "new" };
    saved(
        b,
        "bankApply",
        json!({"accountId":account,"choices":[{"row":r,"action":action,"matchId":matched}]}),
    )
    .unwrap()
}
#[test]
fn opposite_transfer_imports() {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    let a = transfer(&b, "cash", "cc", "BANK-A", -10000);
    let z = transfer(&b, "cc", "cash", "CARD-Z", 10000);
    let sequential = transfer(&a, "cc", "cash", "CARD-Z", 10000);
    assert_eq!(balance(&sequential).0, 90000);
    safe(&b, &a, &z, 90000)
}
fn refund(b: &Budget, id: &str, date: &str, amount: i64, status: &str) -> Budget {
    let req=serde_json::from_value(json!({"expenseId":b.transactions[0].id,"amount":amount,"deposit":{"accountId":"cash","date":date,"id":id,"status":status}})).unwrap();
    re(&reimburse::reimburse(b.clone(), req).unwrap())
}
#[test]
fn deleting_a_purchase_on_another_device_requires_review_of_the_new_deposit() {
    let a = base(0, Value::Null);
    let b = purchase(&a, "shop", "2026-01-09");
    let z = refund(&b, "back", "2026-01-10", 10000, "cleared");
    assert!(merged(&b, &a, &z).iter().all(|(n, _)| *n > 0));
}
#[test]
fn matched_statement_and_conflicting_refund_choice() {
    let b = purchase(&base(0, Value::Null), "shop", "2026-01-09");
    let a = recon(
        &refund(&b, "back-a", "2026-01-10", 10000, "cleared"),
        "adj",
        "2026-01-12",
        100000,
    );
    let z = refund(&b, "back-b", "2026-01-15", 10000, "cleared");
    let m = merge_reviewed(Some(&b), &a, &z, &Default::default()).unwrap();
    assert!(m.conflicts[0].key.starts_with("reimbursement/"));
    let first = &m.conflicts[0];
    let choose_later = ReviewedChoice {
        fingerprint: first.fingerprint.clone(),
        side: "cloud".into(),
    };
    let m = merge_reviewed(
        Some(&b),
        &a,
        &z,
        &[(first.key.clone(), choose_later)].into(),
    )
    .unwrap();
    // Keeping the later refund drops the reconciled one: a note, not a second question.
    assert!(m.conflicts.is_empty());
    assert_eq!(m.notes.len(), 1, "{:?}", m.notes);
    let v = re(&m.budget);
    assert_eq!(v.transactions.len(), 2);
    assert!(v.transactions.iter().any(|t| t.id == "back-b"));
    assert_eq!(balance(&v), (100000, 100000));
}

fn statement_side(b: &Budget, account: &str, peer: &str, amount: &str) -> Budget {
    let doc = format!(
        "Date,Payee,Memo,Amount,TransferAccountId\n2027-01-10,Transfer,Internal,{amount},{peer}\n"
    );
    let session = bank_statement::start_prepared(&doc, account, "test", "demo");
    let result = bank_statement::preview_statement(b, account, &doc, &session).unwrap();
    let row = result.review.items[0].row.clone();
    assert_eq!(row.transfer_account_id.as_deref(), Some(peer));
    let action = row.suggested_action.clone();
    let matched = row.suggested_match_id.clone();
    saved(
        b,
        "bankApply",
        json!({"accountId":account,"choices":[{"row":row,"action":action,"matchId":matched}]}),
    )
    .unwrap()
}
fn opposite_csv(credit_account: bool) {
    let mut b = base(0, Value::Null);
    if credit_account {
        card(&mut b, 10000)
    } else {
        b.accounts.push(serde_json::from_value(json!({"id":"cc","kind":"cash","name":"Savings","openingBalance":0,"archived":false})).unwrap());
    }
    let debit = |v: &Budget| statement_side(v, "cash", "cc", "-100.00");
    let credit = |v: &Budget| statement_side(v, "cc", "cash", "100.00");
    let a = debit(&b);
    let z = credit(&b);
    for v in [credit(&a), debit(&z)] {
        assert_eq!(balance(&v), (90000, 90000));
        assert_eq!(v.transactions.len(), 1);
    }
    safe(&b, &a, &z, 90000);
    for (local, cloud) in [(&a, &z), (&z, &a)] {
        let pair = merge_reviewed(Some(&b), local, cloud, &Default::default()).unwrap();
        assert_eq!(pair.conflicts[0].about["transferPair"], true);
        let once = re(&device_histories::choose(&b, local, cloud, "local"));
        assert_eq!(once.transactions.len(), 1);
        assert_eq!(balance(&once), (90000, 90000));
        assert_eq!(
            summary(&once, M).accounts[1].cleared,
            if credit_account { 0 } else { 10000 }
        );
        assert_eq!(
            once.transactions[0].extra["bankImportMatches"]
                .as_object()
                .unwrap()
                .len(),
            2
        );
        for roundtrip in [debit(&credit(&once)), credit(&debit(&once))] {
            assert_eq!(roundtrip.transactions.len(), 1);
            assert_eq!(balance(&roundtrip), (90000, 90000));
        }
        let twice = device_histories::choose(&b, local, cloud, "cloud");
        assert_eq!(twice.transactions.len(), 2);
        assert_eq!(balance(&twice).0, 80000);
    }
}
#[test]
fn opposite_card_csv() {
    opposite_csv(true)
}
#[test]
fn opposite_savings_csv() {
    opposite_csv(false)
}
#[test]
fn same_side_import_control() {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    let a = statement_side(&b, "cash", "cc", "-100.00");
    let z = statement_side(&b, "cash", "cc", "-100.00");
    safe(&b, &a, &z, 90000);
}
#[test]
fn matched_bank_after_reconcile_control() {
    let b = purchase(&base(0, Value::Null), "t", "2027-01-10");
    let a = recon(&b, "adj", "2027-01-10", 90000);
    let row = review(&a, "2027-01-11,Shop,-100.00,hello\n").remove(0);
    let n = bank(
        &a,
        vec![Choice {
            row,
            action: "match".into(),
            match_id: Some("t".into()),
        }],
    );
    assert_eq!(n.transactions[0].status, Cleared::Reconciled);
    assert_eq!(n.transactions[0].date, "2027-01-10");
    assert_eq!(balance(&n), (90000, 90000));
}
#[test]
fn limited_same_month_conflict_control() {
    let mut b = base(100000, json!({"goal_type":"MF"}));
    extra(&mut b, "rent", 100000, json!({"goal_type":"MF"}));
    let make = |category: &str| re(&auto(&b, M, "underfunded", &[category.into()], true));
    let l = make("food");
    let r = make("rent");
    let mut failed = false;
    for (a, z) in [(&l, &r), (&r, &l)] {
        let m = merge_reviewed(Some(&b), a, z, &Default::default()).unwrap();
        let c = summary(&re(&m.budget), M);
        failed |= m.conflicts.is_empty() && c.ready_to_assign < 0;
    }
    assert!(!failed)
}

#[test]
fn identical_statement_rechecked_after_corrections() {
    let opening = base(0, Value::Null);
    let b = recon(
        &purchase(&opening, "old", "2026-01-08"),
        "init",
        "2026-01-12",
        90000,
    );
    let corrected = |id: &str| {
        let mut copy = b.clone();
        copy.transactions.clear();
        let corrected = purchase(&copy, id, "2026-01-09");
        let saved = recon(&corrected, id, "2026-01-12", 90000);
        saved
    };
    safe(&b, &corrected("phone"), &corrected("laptop"), 90000)
}
#[test]
fn identical_statement_rechecked_after_offsetting_import() {
    let b = recon(&base(0, Value::Null), "init", "2026-01-12", 100000);
    let again = |id: &str| {
        let mut copy = import(b.clone(), review(&b, "2026-01-09,Refund,100.00,bank-1\n"));
        copy.transactions[0]
            .extra
            .insert("approved".into(), json!(true));
        let copy = purchase(&copy, id, "2026-01-08");
        let saved = recon(&copy, id, "2026-01-12", 100000);
        assert!(saved
            .transactions
            .iter()
            .all(|t| t.status == Cleared::Reconciled));
        saved
    };
    safe(&b, &again("phone"), &again("desktop"), 100000)
}
#[test]
fn new_cutoff_after_corrections_control() {
    let b = recon(
        &purchase(&base(0, Value::Null), "old", "2026-01-08"),
        "init",
        "2026-01-12",
        90000,
    );
    let corrected = |id: &str| {
        let mut copy = b.clone();
        copy.transactions.clear();
        recon(&purchase(&copy, id, "2026-01-09"), id, "2026-01-13", 90000)
    };
    safe(&b, &corrected("phone"), &corrected("laptop"), 90000)
}
#[test]
fn new_backdated_activity_stays_outside_the_reconciliation() {
    let b = base(0, Value::Null);
    let x = recon(
        &purchase(&b, "meal", "2026-01-08"),
        "adj",
        "2026-01-12",
        90000,
    );
    let mut z = purchase(&b, "grocery", "2026-01-07");
    z.transactions[0].payee = "Market".into();
    // The grocery is kept as an ordinary cleared entry: the next reconciliation includes it.
    // Nothing reconciled changed, so there is nothing to tell.
    assert_eq!(merged(&b, &x, &z), vec![(0, 80000); 4]);
}
#[test]
fn edited_charge_against_reconciliation_control() {
    let mut b = base(0, Value::Null);
    txn(&mut b, "2026-01-10", "cash", -10000, "food");
    let b = re(&b);
    let a = recon(&b, "adj", "2026-01-12", 90000);
    let mut z = b.clone();
    z.transactions[0].amount = -20000;
    z.transactions[0].splits[0].amount = -20000;
    let m = merged(&b, &a, &z);
    assert!(m.iter().all(|o| o.0 > 0))
}

fn transfer_scheduled(incoming: bool, date: &str, split: bool) -> Budget {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    ass(&mut b, M, "pay", 10000);
    if split {
        txn(&mut b, date, "cash", -15000, "food");
        b.transactions[0].splits=serde_json::from_value(json!([{"amount":-10000,"transferAccountId":"cc","transferStatus":"cleared"},{"amount":-5000,"categoryId":"food"}])).unwrap();
    } else {
        txn(&mut b, date, "cash", -10000, "payment");
        if incoming {
            let t = &mut b.transactions[0];
            t.account_id = "cc".into();
            t.transfer_account_id = Some("cash".into());
            t.amount = 10000;
        }
    }
    sched(&mut b, "card", "never");
    re(&b)
}
fn due_cash(b: &Budget) -> (i64, i64) {
    let f =
        reports::forecast_for_accounts(b, "2027-01-31", "2027-02-28", &["cash".into()]).unwrap();
    let p = plan::plan(b, "2027-01-31", M, "2027-02").unwrap();
    let x = (
        f.closing_balances["cash"],
        p.months[1].categories[1].available,
    );
    x
}
#[test]
fn overdue_payment_reversed() {
    let a = transfer_scheduled(false, "2027-01-28", false);
    let b = transfer_scheduled(true, "2027-01-28", false);
    for side in [&a, &b] {
        let mut posted = side.clone();
        schedules::apply(&mut posted, "2027-01-31", None, None, false).unwrap();
        assert_eq!(balance(&posted).0, 90000);
    }
    assert_eq!(due_cash(&a), due_cash(&b))
}
#[test]
fn future_payment_reversed_control() {
    assert_eq!(
        due_cash(&transfer_scheduled(false, "2027-02-05", false)),
        due_cash(&transfer_scheduled(true, "2027-02-05", false))
    )
}
#[test]
fn overdue_split_peer_missing() {
    let b = transfer_scheduled(false, "2027-01-30", true);
    let f = reports::forecast_for_accounts(&b, "2027-01-31", "2027-02-28", &["cc".into()]).unwrap();
    assert_eq!(json!(f)["dueNow"][0]["amount"], 10000);
}
#[test]
fn same_budget_partial_forward_incomes() {
    for payday in [0, 10] {
        let mut b = base(0, Value::Null);
        b.extra.insert("expectedIncome".into(), json!(100000));
        b.extra.insert("payday".into(), json!(payday));
        b = import(
            b.clone(),
            review(
                &b,
                "2027-01-02,Salary,400.00,1\n2027-01-20,Salary,300.00,2\n",
            ),
        );
        let total = forecast_total(&b, "2027-01-03", "2027-01-31");
        assert_eq!(total, 200000)
    }
}
#[test]
fn known_schedule_payday_is_not_counted_as_actual_income_twice() {
    let mut b = base(0, Value::Null);
    b.extra.insert("expectedIncome".into(), json!(100000));
    b.extra.insert("payday".into(), json!(10));
    b = import(b.clone(), review(&b, "2027-01-20,Salary,300.00,2\n"));
    sched(&mut b, "salary", "monthly");
    b = import(b.clone(), review(&b, "2027-01-03,Salary,400.00,1\n"));
    assert_eq!(forecast_total(&b, "2027-01-05", "2027-01-31"), 200000)
}

fn app_forecast(schedule: bool) {
    let mut b = with_bill(10);
    b.categories[0].extra.get_mut("goal").unwrap()["goal_creation_month"] = json!("2027-04-01");
    txn(&mut b, "2027-04-15", "cash", -50000, "food");
    if schedule {
        sched(&mut b, "rent", "never");
    }
    let b = re(&b);
    let start = "2027-01-12";
    let mut points = vec![];
    for end in ["2027-04-12", "2027-07-12", "2028-01-12"] {
        let f = reports::forecast(&b, start, end).unwrap();
        let at = f.balances["cash"]
            + f.events
                .iter()
                .filter(|e| e.date.as_str() <= "2027-04-12")
                .map(|e| e.amount)
                .sum::<i64>()
            + f.ahead.change[90];
        points.push(at);
    }
    assert_eq!(points, vec![100000; 3]);
}
#[test]
fn desktop_bill_ranges_entered() {
    app_forecast(false)
}
#[test]
fn desktop_bill_ranges_scheduled() {
    app_forecast(true)
}
fn imported_payment(inflow: bool) -> Budget {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    ass(&mut b, M, "pay", 10000);
    let (a, z, amt) = if inflow {
        ("cc", "cash", 100000)
    } else {
        ("cash", "cc", -100000)
    };
    let raw = json!({"data":{"plan":{"scheduled_transactions":[{"id":"repay","account_id":a,"transfer_account_id":z,"amount":amt,"date_first":"2027-01-28","date_next":"2027-01-28","frequency":"never"}]}}});
    let rows = schedules::from_ynab(&raw, &b).unwrap();
    b.extra.insert("schedules".into(), json!(rows));
    re(&b)
}
#[test]
fn import_card_direction() {
    let mut points = vec![];
    for reverse in [false, true] {
        let b = imported_payment(reverse);
        let f = reports::forecast_for_accounts(&b, "2027-01-31", "2027-07-31", &["cash".into()])
            .unwrap();
        assert_eq!(f.due_now[0].amount, -10000);
        let mut actual = b.clone();
        schedules::apply(&mut actual, "2027-01-31", None, None, false).unwrap();
        let actual = re(&actual);
        assert_eq!(balance(&actual).0, 90000);
        let p = due_cash(&b);
        points.push(p);
    }
    assert_eq!(points, vec![(90000, 0); 2])
}

fn approve_from_preview(b: &Budget, month: &str, c: &str) -> Budget {
    let ids = vec![c.to_string()];
    let q = quick_assign::underfunded_preview(b, month, &ids, true, None).unwrap();
    assert!(q.future_shortfalls.is_empty());
    assert!(q.unassigned_after >= 0);
    let mut action = json!({"type":"autoAssign","mode":"underfunded","month":month,"categories":ids,"limitToAvailable":true,
 "expectedChanges":q.changes,"expectedUnassignedAfter":q.unassigned_after,"expectedAsOfMonth":q.as_of_month,
 "expectedFunding":{"capacity":q.capacity,"futureReadyToAssign":q.future_ready_to_assign,"futureShortfalls":q.future_shortfalls}});
    if let Some(day) = &q.as_of_date {
        action["expectedAsOfDate"] = json!(day);
    }
    let mut v = saved(
        b,
        "workflow",
        json!({"action":action,"asOfMonth":q.as_of_month}),
    )
    .unwrap();
    crate::historical_approval::attach(&mut v, &q);
    v.extra
        .insert("calculationAsOfMonth".into(), json!(q.as_of_month));
    v
}
fn cross_plans(amount: i64) {
    let m = engine::current_month();
    let n = m[5..].parse::<u32>().unwrap();
    let next = format!(
        "{}-{:02}",
        m[..4].parse::<u32>().unwrap() + n / 12,
        n % 12 + 1
    );
    let mut b = base(amount, json!({"goal_type":"MF"}));
    extra(&mut b, "rent", amount, json!({"goal_type":"MF"}));
    b.extra.insert("calculationAsOfMonth".into(), json!(m));
    let a = approve_from_preview(&b, &m, "food");
    let z = approve_from_preview(&b, &next, "rent");
    for version in [&a, &z] {
        let op = &version.extra["moneyMoves"][0];
        assert_eq!(op["operationId"].as_str().unwrap().len(), 64);
        assert_eq!(op["approval"]["limitToAvailable"], true);
        assert_eq!(op["approval"]["capacity"], 100000);
        assert_eq!(op["approval"]["asOfMonth"], m);
        assert_eq!(op["approval"]["futureShortfalls"], json!([]));
    }
    let sequential = approve_from_preview(&z, &m, "food");
    let present = |v: &Budget| engine::calculate_at(v, &m, &m).unwrap();
    assert!(present(&sequential).future_shortfalls.is_empty());
    assert_eq!(
        sequential.assignments.iter().map(|a| a.amount).sum::<i64>(),
        100000
    );
    for (x, y) in [(&a, &z), (&z, &a)] {
        for merged in [
            merge_reviewed(Some(&b), x, y, &Default::default()).unwrap(),
            merge(Some(&b), x, y, &Default::default()).unwrap(),
        ] {
            let v = re(&merged.budget);
            let c = present(&v);
            assert!(merged.conflicts.is_empty());
            if amount == 70000 {
                // Both approvals are kept and the shortfall they make together is a note.
                assert_eq!(merged.notes.len(), 1, "{:?}", merged.notes);
                assert!(!c.future_shortfalls.is_empty() || c.ready_to_assign < 0);
            } else {
                assert!(merged.notes.is_empty());
                assert!(c.future_shortfalls.is_empty());
                assert!(c.ready_to_assign >= 0);
            }
        }
    }
}
#[test]
fn independently_limited_quick_assign_two_months() {
    cross_plans(70000)
}
#[test]
fn independently_limited_quick_assign_no_shortage_control() {
    cross_plans(50000)
}

fn car_loan(owed: i64, linked: bool) -> Budget {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../../shared/fixtures/loan-writes.json")).unwrap();
    let mut raw = fixture["budget"].clone();
    raw["accounts"][1]["openingBalance"] = json!(-owed);
    raw["loans"][0]["annualRateBasisPoints"] = json!(0);
    if linked {
        raw["schedules"] = json!([fixture["schedules"]["car-full"]]);
        raw["loans"][0]["payoffPlan"]["linkedScheduleId"] = json!("car-full");
        raw["loans"][0]["payoffPlan"]["firstScheduleDate"] = json!("2027-01-18");
    }
    let b: Budget = serde_json::from_value(raw).unwrap();
    domain::validate(&b).unwrap();
    assert_eq!(urbudget_core::loan_records::inspect(&b), vec![]);
    re(&b)
}
fn car_payment_projection(owed: i64, linked: bool) {
    let b = car_loan(owed, linked);
    let amt = forecast_total(&b, "2027-01-01", "2027-03-31");
    let exp = 5000000 - owed.min(135000);
    let mut posted = b.clone();
    if linked {
        schedules::apply(&mut posted, "2027-03-31", None, None, false).unwrap();
        assert_eq!(balance(&re(&posted)).0, exp);
    }

    assert_eq!(amt, exp)
}
#[test]
fn final_car_installment_control() {
    car_payment_projection(50000, false)
}
#[test]
fn final_car_installment_linked() {
    car_payment_projection(50000, true)
}
#[test]
fn car_paid_off_linked() {
    car_payment_projection(0, true)
}
#[test]
fn car_still_owed_linked_control() {
    car_payment_projection(500000, true)
}
#[test]
fn upfront_car_repayment_followed_by_schedule() {
    let b = car_loan(45000, true);
    let paid=saved(&b,"loanRecordPayment",json!({"loanAccountId":"car","fromAccountId":"cash","id":"first","amount":45000,"date":"2027-01-08","asOfDate":"2027-01-08"})).unwrap();
    let forecast = forecast_total(&paid, "2027-01-09", "2027-03-31");
    let mut posted = paid.clone();
    schedules::apply(&mut posted, "2027-03-31", None, None, false).unwrap();
    assert_eq!(balance(&posted).0, forecast);
    assert_eq!(forecast, 4955000)
}

fn run_loan(b: &Budget, steps: &[&str]) -> Result<Budget, String> {
    use urbudget_core::store::Store;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.db");
    let mut s = Store::open(&path).unwrap();
    let token = s.status().unwrap().token;
    s.save(b, &token).unwrap();
    drop(s);
    for date in steps {
        let mut s = Store::open(&path).unwrap();
        let token = s.status().unwrap().token;
        s.run_schedules(&token, date).map_err(|e| e.to_string())?;
    }
    let saved = Store::open(&path).unwrap().load().unwrap().budget;
    Ok(saved)
}
fn loan_case(owed: i64, day: i64, interest: i64, late: bool, amount: i64) {
    let mut b = car_loan(owed, true);
    let first = format!("2027-01-{day:02}");
    let second = format!("2027-02-{day:02}");
    let third = format!("2027-03-{day:02}");
    let loan = &mut b.extra.get_mut("loans").unwrap()[0];
    loan["annualRateBasisPoints"] = json!(interest);
    loan["payoffPlan"]["firstScheduleDate"] = json!(first);
    loan["payoffPlan"]["acceptedMonthly"] = json!(amount);
    let s = &mut b.extra.get_mut("schedules").unwrap()[0];
    for k in ["nextDate", "anchorDate"] {
        s[k] = json!(first);
    }
    s["transaction"]["date"] = json!(first);
    s["transaction"]["amount"] = json!(-amount);
    s["transaction"]["splits"][0]["amount"] = json!(-amount);
    assert_eq!(urbudget_core::loan_records::inspect(&b), vec![]);
    let b = re(&b);
    let forecast = forecast_total(&b, "2027-01-01", "2027-03-31");
    let steps = if late {
        vec!["2027-03-31"]
    } else {
        vec![first.as_str(), second.as_str(), third.as_str()]
    };
    let end = run_loan(&b, &steps).unwrap();
    let stats = summary(&end, "2027-03");
    assert!(stats.accounts[1].balance <= 0, "loan was overpaid");
    assert_eq!(stats.accounts[0].balance, forecast);
}
#[test]
fn sqlite_early_loan_catchup() {
    loan_case(50000, 18, 0, true, 45000)
}
#[test]
fn sqlite_early_loan_separate_opens() {
    loan_case(50000, 18, 0, false, 45000)
}
#[test]
fn sqlite_early_loan_one_final() {
    loan_case(10000, 18, 0, false, 45000)
}
#[test]
fn sqlite_early_loan_with_interest() {
    loan_case(50000, 18, 600, true, 45000)
}
#[test]
fn sqlite_same_day_loan_catchup() {
    loan_case(50000, 20, 0, true, 45000)
}
#[test]
fn sqlite_same_day_loan_separate_opens() {
    loan_case(50000, 20, 0, false, 45000)
}
#[test]
fn sqlite_later_loan_catchup() {
    loan_case(50000, 24, 0, true, 45000)
}
#[test]
fn sqlite_no_extra_loan_catchup() {
    loan_case(50000, 18, 0, true, 35000)
}

#[test]
fn car_loan_catchup_boundary_matrix() {
    let mut gaps = vec![];
    let mut cases = 0;
    for amount in [35000, 45000] {
        for owed in [0, 10000, 35000, 45000, 50000, 70000, 90000, 135000, 200000] {
            let mut b = car_loan(owed, true);
            b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["acceptedMonthly"] = json!(amount);
            let t = &mut b.extra.get_mut("schedules").unwrap()[0]["transaction"];
            t["amount"] = json!(-amount);
            t["splits"][0]["amount"] = json!(-amount);
            assert_eq!(urbudget_core::loan_records::inspect(&b), vec![]);
            let dates = ["2027-01-18", "2027-02-18", "2027-03-18", "2027-04-18"];
            for n in 1..=dates.len() {
                let end = dates[n - 1];
                let mut outcomes = vec![];
                for steps in [&dates[..n], &dates[n - 1..n]] {
                    let v = run_loan(&b, steps).unwrap();
                    let s = summary(&v, &end[..7]);
                    outcomes.push((s.accounts[0].balance, s.accounts[1].balance));
                }
                cases += 1;
                if outcomes[0] != outcomes[1] {
                    gaps.push((amount, owed, n))
                }
            }
        }
    }
    assert_eq!(cases, 72);
    assert!(gaps.is_empty(), "{gaps:?}")
}
#[test]
fn car_loan_one_day_late_boundary() {
    let b = car_loan(50000, true);
    for date in [
        "2027-02-17",
        "2027-02-18",
        "2027-02-19",
        "2027-02-28",
        "2027-03-31",
    ] {
        let v = run_loan(&b, &[date]).unwrap();
        let s = summary(&v, &date[..7]);
        assert_eq!(
            s.accounts[1].balance,
            if date < "2027-02-18" { -5000 } else { 0 }
        );
    }
    let v = run_loan(&b, &["2027-02-19", "2027-02-19"]).unwrap();
    assert_eq!(balance(&v).0, 4950000)
}

#[path = "device_histories.rs"]
mod device_histories;
