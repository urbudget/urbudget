//! Month boundaries, future bills and payment reserves.
use super::*;
fn example(cash: i64, purchase: i64, paid: i64, reverse: bool) -> Budget {
    let mut b = base(0, Value::Null);
    b.accounts[0].opening_balance = cash;
    card(&mut b, 0);
    txn(&mut b, "2027-01-02", "cc", -purchase, "food");
    txn(&mut b, "2027-01-03", "cash", -paid, "payment");
    if reverse {
        b.categories.reverse();
    }
    b
}
fn metrics(b: &Budget, m: &str) -> (i64, i64, i64, i64, i64, i64) {
    let s = summary(b, m);
    let r = &s.categories[0];
    let ids = all(b);
    let q = quick_assign::underfunded_preview(b, m, &ids, true, None).unwrap();
    let u = quick_assign::underfunded_preview(b, m, &ids, false, None).unwrap();
    (
        r.available,
        r.earlier_scheduled,
        r.needed,
        q.assigned,
        u.assigned,
        r.target_progress.map(i64::from).unwrap_or(-1),
    )
}
fn sparse() -> Budget {
    let mut g = need();
    g["goal_cadence"] = json!(2);
    g["goal_day"] = json!(5);
    g["goal_cadence_frequency"] = json!(8);
    let mut b = base(10000, g);
    ass(&mut b, M, "food", 20000);
    ass(&mut b, F, "food", 10000);
    b.extra
        .insert("calculationAsOfMonth".into(), json!("2027-03"));
    workflows::apply(
        b,
        &json!({"type":"moveMoney","month":"2027-03","from":"food","to":"__rta","amount":5000}),
    )
    .unwrap()
}
fn dated() -> Budget {
    let mut b = base(
        10000,
        json!({"goal_type":"TBD","goal_creation_month":"2027-01-01","goal_target_date":"2027-02-20"}),
    );
    ass(&mut b, M, "food", 10000);
    txn(&mut b, "2027-01-31", "cash", -10000, "food");
    sched(&mut b, "jan", "never");
    b
}
fn high() -> Budget {
    let mut b = base(0, Value::Null);
    b.accounts[0].opening_balance = 20000;
    ass(&mut b, M, "food", 10000);
    extra(&mut b, "rent", 0, Value::Null);
    txn(&mut b, "2027-01-31", "cash", -10000, "food");
    sched(&mut b, "jan", "never");
    txn(&mut b, "2027-02-28", "cash", -10000, "food");
    sched(&mut b, "feb", "never");
    txn(&mut b, "2027-02-02", "cash", -10000, "rent");
    sched(&mut b, "rent", "never");
    b
}
fn post(mut b: Budget) -> Budget {
    schedules::apply(&mut b, "2027-01-31", None, None, false).unwrap();
    b
}
fn dated_bill(amt: i64, scheduled: bool, date: &str) -> Budget {
    let mut g = need();
    g["goal_day"] = json!(20);
    let mut b = base(30000, g);
    txn(&mut b, date, "cash", -amt, "food");
    if scheduled {
        sched(&mut b, "one", "never");
    }
    b
}
fn show(b: &Budget, today: &str, through: &str) -> (i64, i64, i64) {
    let f = reports::forecast(b, today, through).unwrap();
    (
        f.closing_balances["cash"],
        f.ahead.planned.iter().map(|p| p.amount).sum(),
        f.closing_balances["cash"] + f.ahead.change.last().unwrap(),
    )
}
#[test]
fn limited_plan_for_already_paid_card_does_not_exceed_unlimited() {
    let b = example(20000, 10000, 10000, false);
    let p = quick_assign::underfunded_preview(&b, M, &all(&b), true, None).unwrap();
    let after = re(&auto(&b, M, "underfunded", &all(&b), true));
    let s = summary(&after, M);
    assert_eq!(
        (
            p.needed_before,
            p.assigned,
            s.ready_to_assign,
            s.categories[1].available
        ),
        (10000, 10000, 10000, 0)
    );
}

#[test]
fn already_held_january_cash_does_not_promote_feb_28_over_feb_2() {
    let b = high();
    let plan = |b: &Budget| {
        summary(&auto(b, "2027-02", "underfunded", &all(b), true), "2027-02").categories[1].assigned
    };
    let reference = plan(&post(b.clone()));
    assert_eq!(reference, 10000);
    assert_eq!(plan(&b), reference);
}

#[test]
fn dated_balance_cannot_use_cash_already_promised_to_an_earlier_bill() {
    let b = dated();
    let r = metrics(&b, "2027-02");
    let posted = metrics(&post(b), "2027-02");
    assert_eq!(posted.2, 10000);
    assert_eq!((r.2, r.3, r.5), (posted.2, posted.3, posted.5));
}

#[test]
fn moving_a_surplus_in_a_weekly_gap_does_not_create_a_due_amount() {
    let r = metrics(&re(&sparse()), "2027-03");
    assert_eq!((r.0, r.2, r.3, r.4), (25000, 0, 0, 0));
}

#[test]
fn an_entered_future_payment_is_deducted_from_the_estimate_once() {
    let run = |schedule| {
        show(
            &dated_bill(7000, schedule, "2027-01-10"),
            "2027-01-01",
            "2027-01-31",
        )
    };
    assert_eq!(run(true), (93000, -23000, 70000));
    assert_eq!(run(false), run(true));
}

#[test]
fn schedule_due_on_last_day_counts_against_the_original_bill() {
    let mut b = dated_bill(7000, true, "2027-01-31");
    b.categories[0].extra.get_mut("goal").unwrap()["goal_day"] = json!(31);
    let result = |d| show(&b, d, "2027-02-01");
    assert_eq!(result("2027-01-30"), (93000, -23000, 70000));
    assert_eq!(result("2027-01-31"), result("2027-01-30"));
}

#[test]
fn paid_purchases_never_consume_more_than_the_full_plan() {
    for reversed in [false, true] {
        for buy in [1, 2500, 5000, 7500, 10000] {
            for paid in [1, 2500, 5000, 7500, 10000]
                .into_iter()
                .filter(|n| *n <= buy)
            {
                for cash in [10000, 15000, 20000, 30000] {
                    let b = example(cash, buy, paid, reversed);
                    let plan = |limited| {
                        quick_assign::underfunded_preview(&b, M, &all(&b), limited, None).unwrap()
                    };
                    let (limited, full) = (plan(true), plan(false));
                    assert!(limited.unassigned_after >= 0);
                    assert!(limited.assigned <= full.assigned);
                    if full.assigned <= limited.capacity {
                        assert_eq!(limited.remaining_need, 0);
                    }
                }
            }
        }
    }
}

#[test]
fn genuine_payment_deficit_precedes_bills_and_payment_only_still_works() {
    let mut b = example(15000, 5000, 10000, true);
    b.accounts[1].opening_balance = -5000;
    extra(&mut b, "rent", 10000, need());
    let plan = |ids: Vec<String>| summary(&auto(&b, M, "underfunded", &ids, true), M);
    let payment = plan(vec!["pay".to_owned()]);
    assert_eq!(payment.categories[0].assigned, 10000);
    let both = plan(all(&b));
    assert_eq!(
        both.categories
            .iter()
            .map(|r| r.assigned)
            .collect::<Vec<_>>(),
        [5000, 5000, 5000]
    );
}

#[test]
fn confirmation_includes_the_approved_cash_result_and_starting_amount() {
    let mut b = base(10000, need());
    b.accounts[0].opening_balance = 10000;
    extra(&mut b, "other", 0, Value::Null);
    ass(&mut b, M, "food", 9000);
    let p = quick_assign::underfunded_preview(&b, M, &["food".into()], false, None).unwrap();
    let action = json!({"type":"autoAssign","month":M,"mode":"underfunded","categories":["food"],
        "limitToAvailable":false,"expectedChanges":p.changes,"expectedUnassignedAfter":p.unassigned_after});
    assert_eq!(p.unassigned_after, 0);
    assert!(workflows::apply(b.clone(), &action).is_ok());
    let mut incomplete = action.clone();
    incomplete["expectedChanges"][0]
        .as_object_mut()
        .unwrap()
        .remove("before");
    assert!(workflows::apply(b.clone(), &incomplete).is_err());
    let mut incomplete = action.clone();
    incomplete
        .as_object_mut()
        .unwrap()
        .remove("expectedUnassignedAfter");
    assert!(workflows::apply(b.clone(), &incomplete).is_err());
    let mut moved = b.clone();
    moved.assignments.clear();
    assert!(workflows::apply(moved, &action).is_err());
    ass(&mut b, M, "other", 9000);
    assert!(workflows::apply(b, &action).is_err());
}

#[test]
fn dated_balance_reduction_protects_prior_bills_and_keeps_raw_available() {
    let mut b = dated();
    ass(&mut b, F, "food", 15000);
    let reduced = auto(&b, F, "reduceOverfunding", &all(&b), true);
    assert_eq!(metrics(&reduced, F), (20000, 10000, 0, 0, 0, 100));
    assert_eq!(metrics(&post(reduced), F), (10000, 0, 0, 0, 0, 100));
}

#[test]
fn a_weekly_gap_does_not_hide_scheduled_or_overspent_amounts() {
    let mut b = sparse();
    ass(&mut b, "2027-03", "food", 5000);
    b.assignments
        .retain(|a| !(a.month == "2027-03" && a.amount < 0));
    assert_eq!(metrics(&b, "2027-03").2, 0);
    txn(&mut b, "2027-03-15", "cash", -40000, "food");
    sched(&mut b, "gap", "never");
    assert_eq!(metrics(&b, "2027-03").2, 5000);
    schedules::apply(&mut b, "2027-03-15", None, None, false).unwrap();
    assert_eq!(metrics(&b, "2027-03").2, 5000);
}

#[test]
fn split_forecasts_are_stable_before_and_after_the_payment_in_either_order() {
    let mut b = dated_bill(10000, false, "2027-01-10");
    extra(&mut b, "other", 0, Value::Null);
    b.transactions[0].splits = serde_json::from_value(json!([
        {"categoryId":"food","amount":-7000},{"categoryId":"other","amount":-3000}]))
    .unwrap();
    for _ in 0..2 {
        for day in ["2027-01-09", "2027-01-10"] {
            assert_eq!(show(&b, day, "2027-01-31"), (90000, -23000, 67000));
        }
        b.transactions[0].splits.reverse();
    }
}

#[test]
fn grouped_arrears_only_offset_their_own_months_bill() {
    let mut b = dated_bill(7000, true, "2026-12-31");
    b.categories[0].extra.get_mut("goal").unwrap()["goal_day"] = json!(31);
    b.extra["schedules"][0]["frequency"] = json!("monthly");
    assert_eq!(show(&b, "2027-01-31", "2027-02-01"), (86000, -23000, 63000));
}
