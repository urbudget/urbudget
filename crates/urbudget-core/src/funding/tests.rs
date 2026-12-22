//! The plan's funding examples (sections 8.5 and 9.7) on the car loan of `loan_records::tests`:
//! 12,000.00 owed at 6%, a 350.00 minimum due on the 20th from January 2027, and a 450.00 plan.
use super::*;
use crate::domain::{Assignment, Category};
use crate::loan_records::tests::{plan, planned, transfer};
use serde_json::json;

fn budget(as_of: &str) -> Budget {
    let mut b = planned(plan());
    b.categories.retain(|c| c.id != "food");
    b.assignments.clear();
    b.extra.insert("calculationAsOfMonth".into(), json!(as_of));
    b
}

fn assign(b: &mut Budget, month: &str, category: &str, amount: i64) {
    b.assignments.retain(|a| !(a.month == month && a.category_id == category));
    b.assignments.push(Assignment { extra: Default::default(), month: month.into(), category_id: category.into(), amount });
}

fn row(b: &Budget, month: &str, as_of: &str, day: Option<&str>) -> CategorySummary {
    let context = match day {
        Some(day) => CalculationContext::new(month, day).unwrap(),
        None => CalculationContext::month_only(month, as_of).unwrap(),
    };
    let s = crate::engine::calculate_in(b, month, &context).unwrap();
    s.categories.into_iter().find(|c| c.id == "auto").unwrap()
}

fn effective(r: &CategorySummary) -> &EffectiveTarget {
    r.effective_target.as_ref().expect("a linked goal has an effective target")
}

fn snooze(b: &mut Budget, at: &str) {
    let c = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
    c.extra.get_mut("goal").unwrap()["goal_snoozed_at"] = json!(at);
}

/// A linked schedule of 450.00 from January 20, next due `next`.
fn scheduled(b: &mut Budget, next: &str) {
    let loans = b.extra.get_mut("loans").unwrap();
    loans[0]["payoffPlan"]["linkedScheduleId"] = json!("car-transfer");
    loans[0]["payoffPlan"]["firstScheduleDate"] = json!("2027-01-20");
    b.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": next, "anchorDate": "2027-01-20", "frequency": "monthly",
        "paused": false, "transaction": transfer("template", "2027-01-20", 45000)
    }]));
}

#[test]
fn a_linked_goal_asks_for_its_plan_although_it_stores_zero() {
    let mut b = budget("2027-01");
    assign(&mut b, "2027-01", "auto", 20000);
    let r = row(&b, "2027-01", "2027-01", None);
    let e = effective(&r);
    assert_eq!((e.kind, e.edit, e.loan_ids.clone(), e.active), (TargetKind::Loan, EditAction::Plan, vec!["car".to_string()], true));
    assert_eq!((r.month_target, r.target_funding_required, r.target_funding_funded, r.needed), (45000, 45000, 20000, 25000));
    assert_eq!((e.required, e.unscheduled_extra, e.arrears, e.scheduled_extra), (35000, 10000, 0, 0));
    assert_eq!(r.target_due.as_ref().map(|d| (d.date.as_str(), d.monthly)), Some(("2027-01-20", false)));
    assert_eq!(r.target_progress, Some(44));
    // Before the plan's first month it asks for nothing, and an ordinary zero target stays silent.
    let before = row(&b, "2026-12", "2026-12", None);
    assert_eq!((before.needed, before.month_target, effective(&before).active), (0, 0, false));
    let s = crate::engine::calculate_at(&b, "2027-01", "2027-01").unwrap();
    let payment = s.categories.iter().find(|c| c.id == "payment").unwrap();
    assert!(payment.effective_target.is_none());
}

#[test]
fn january_money_is_held_for_january_when_february_is_seen_from_january() {
    let mut b = budget("2027-01");
    assign(&mut b, "2027-01", "auto", 50000);
    let jan = row(&b, "2027-01", "2027-01", Some("2027-01-10"));
    assert_eq!((jan.needed, jan.target_funding_funded, effective(&jan).removable_surplus), (0, 45000, Some(5000)));
    let feb = row(&b, "2027-02", "2027-01", Some("2027-01-10"));
    let e = effective(&feb);
    assert_eq!((feb.available, e.held_for_earlier, e.held_until.as_deref(), e.free), (50000, 45000, Some("2027-01-20"), 5000));
    assert_eq!((feb.needed, feb.month_target, feb.target_funding_funded), (40000, 45000, 5000));
    // Nothing of February's carry can be removed: it was assigned in January.
    assert_eq!(e.removable_surplus, Some(0));
}

#[test]
fn a_450_plan_with_500_assigned_shows_exactly_50_removable_even_while_snoozed() {
    let mut b = budget("2027-01");
    assign(&mut b, "2027-01", "auto", 50000);
    assert_eq!(effective(&row(&b, "2027-01", "2027-01", None)).removable_surplus, Some(5000));
    snooze(&mut b, "2027-01-05");
    let r = row(&b, "2027-01", "2027-01", None);
    assert_eq!((effective(&r).snoozed, effective(&r).removable_surplus, r.needed), (true, Some(5000), 0));
    assert_eq!(r.available_indicator, AvailableIndicator::Snoozed);
    // Snooze drops only the unscheduled extra from the request.
    assign(&mut b, "2027-01", "auto", 10000);
    let r = row(&b, "2027-01", "2027-01", None);
    assert_eq!((r.needed, effective(&r).unmet_required, effective(&r).unmet_optional), (25000, 25000, 0));
    assert_ne!(r.available_indicator, AvailableIndicator::Snoozed, "a minimum left uncovered keeps its warning");
    // Pure carry is never removable: January paid, 50 carried, nothing assigned in February.
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 50000);
    b.transactions.push(transfer("jan", "2027-01-20", 45000));
    let feb = row(&b, "2027-02", "2027-02", None);
    assert_eq!((feb.available, effective(&feb).removable_surplus), (5000, Some(0)));
}

#[test]
fn a_missed_january_asks_february_for_600_with_200_carried() {
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 20000);
    let feb = row(&b, "2027-02", "2027-02", Some("2027-02-05"));
    let e = effective(&feb);
    assert_eq!((e.arrears, e.required, e.unscheduled_extra, feb.available), (35000, 35000, 10000, 20000));
    assert_eq!(feb.needed, 60000, "150 to cover January + 350 required + 100 extra");
    assert_eq!((e.arrears - e.queue[0].reserved, feb.month_target, feb.target_funding_funded), (15000, 45000, 0));
    assert!(e.overdue);
    assert_eq!(feb.target_due.as_ref().map(|d| d.date.as_str()), Some("2027-01-20"));
    // The same in a month-only context: month rules, no invented day.
    assert_eq!(row(&b, "2027-02", "2027-02", None).needed, 60000);
}

#[test]
fn an_open_450_schedule_makes_the_gap_700_or_600_once_its_optional_part_is_dropped() {
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 20000);
    scheduled(&mut b, "2027-01-20");
    let feb = row(&b, "2027-02", "2027-02", Some("2027-02-05"));
    let e = effective(&feb);
    // January's open 450 asks for its 100 beyond the minimum on top of February's plan, and
    // February's own 450 schedule holds February's 100 (A6-F74: not one 200 "scheduled extra").
    assert_eq!((e.arrears, e.earlier_scheduled_extra, e.required, e.scheduled_extra, e.other_scheduled), (35000, 10000, 35000, 10000, 0));
    assert_eq!(feb.needed, 70000);
    // Skipping January's occurrence leaves its minimum open and drops its scheduled extra.
    scheduled(&mut b, "2027-02-20");
    assert_eq!(row(&b, "2027-02", "2027-02", Some("2027-02-05")).needed, 60000);
}

/// This month's parts of a linked target: what's paid and what's still open of the plan's cost.
fn plan_parts(e: &EffectiveTarget) -> i64 {
    e.paid + e.required + e.scheduled_extra + e.unscheduled_extra
}

/// A6-F74: the review's shared category (Student & Personal Loans) on December 17. One loan's
/// plan is 250.00 on a 185.00 minimum, entered by its 250.00 transfer due December 20; the other's
/// 150.00 minimum is due on the 28th, and November's was missed. The category holds 320.00.
#[test]
fn a6_f74_a_shared_categorys_parts_add_up_to_its_plan_and_earlier_months_come_on_top() {
    let mut b = budget("2026-12");
    b.accounts.push(Account { extra: Default::default(), id: "boat".into(), name: "Boat".into(),
        kind: AccountKind::Tracking, opening_balance: -420_000, archived: false });
    let loans = b.extra.get_mut("loans").unwrap();
    loans[0]["monthlyPayment"] = json!(18500);
    loans[0]["payoffPlan"] = json!({"version": 1, "effectiveMonth": "2026-12", "firstDueDate": "2026-12-20", "dueDay": 20,
        "mode": "monthly", "acceptedMonthly": 25000, "fundFromCategory": true, "sourceAccountId": "cash",
        "linkedScheduleId": "car-transfer", "firstScheduleDate": "2026-12-20"});
    loans.as_array_mut().unwrap().push(json!({"accountId": "boat", "categoryId": "auto", "annualRateBasisPoints": 790,
        "monthlyPayment": 15000, "monthlyFees": 0, "rateHistory": [], "payoffPlan": {"version": 1, "effectiveMonth": "2026-11",
        "firstDueDate": "2026-11-28", "dueDay": 28, "mode": "required", "acceptedMonthly": 15000, "fundFromCategory": true,
        "sourceAccountId": "cash"}}));
    b.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": "2026-12-20", "anchorDate": "2026-12-20", "frequency": "monthly",
        "paused": false, "transaction": transfer("template", "2026-12-20", 25000)
    }]));
    b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
        .insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["boat", "car"]}));
    assign(&mut b, "2026-12", "auto", 32000);
    let r = row(&b, "2026-12", "2026-12", Some("2026-12-17"));
    let e = effective(&r);
    // The plan is December's 250 + 150; its parts are 335 of minimums and the scheduled 65.
    assert_eq!((e.amount, e.paid, e.required, e.scheduled_extra, e.unscheduled_extra), (40000, 0, 33500, 6500, 0));
    assert_eq!(plan_parts(e), e.amount);
    // November's missed 150 comes on top: 550 asked in all, 230 more than the 320 held, and
    // the 320 covers November first, so 170 of December's 400.
    assert_eq!((e.arrears, e.earlier_scheduled_extra), (15000, 0));
    assert_eq!((r.needed, r.target_funding_required, r.target_funding_funded), (23000, 40000, 17000));
    // Paying 100 of December's own: still 400 for the month, its parts still add up.
    b.transactions.push(transfer("part", "2026-12-17", 10000));
    let r = row(&b, "2026-12", "2026-12", Some("2026-12-17"));
    let e = effective(&r);
    assert_eq!((e.amount, e.paid, plan_parts(e)), (40000, 10000, 40000));
}

/// A6-F74: an earlier month's open 450 schedule asks for its extra 100 on top of February's plan;
/// February's parts add up to February's 450 alone.
#[test]
fn a6_f74_an_earlier_months_open_schedule_is_not_part_of_this_months_plan() {
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 20000);
    scheduled(&mut b, "2027-01-20");
    let feb = row(&b, "2027-02", "2027-02", Some("2027-02-05"));
    let e = effective(&feb);
    assert_eq!((e.amount, plan_parts(e)), (45000, 45000));
    assert_eq!((e.arrears, e.earlier_scheduled_extra), (35000, 10000));
    assert_eq!(e.arrears + e.earlier_scheduled_extra + plan_parts(e) - e.paid - feb.available, feb.needed);
}

#[test]
fn two_loans_sharing_a_category_reserve_400_once_in_due_order() {
    let mut b = budget("2027-01");
    b.accounts.push(Account { extra: Default::default(), id: "boat".into(), name: "Boat".into(),
        kind: AccountKind::Tracking, opening_balance: -600_000, archived: false });
    let loans = b.extra.get_mut("loans").unwrap();
    loans[0]["payoffPlan"]["acceptedMonthly"] = json!(35000);
    loans[0]["payoffPlan"]["firstDueDate"] = json!("2027-01-10");
    loans[0]["payoffPlan"]["dueDay"] = json!(10);
    loans.as_array_mut().unwrap().push(json!({"accountId": "boat", "categoryId": "auto", "annualRateBasisPoints": 500,
        "monthlyPayment": 20000, "monthlyFees": 0, "rateHistory": [], "payoffPlan": {"version": 1, "effectiveMonth": "2027-01",
        "firstDueDate": "2027-01-25", "dueDay": 25, "mode": "monthly", "acceptedMonthly": 20000, "fundFromCategory": true,
        "sourceAccountId": "cash"}}));
    b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
        .insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["boat", "car"]}));
    assign(&mut b, "2027-01", "auto", 40000);
    let r = row(&b, "2027-01", "2027-01", None);
    let e = effective(&r);
    assert_eq!((r.needed, r.month_target, e.unmet_required), (15000, 55000, 15000));
    let share = |id: &str| e.loans.iter().find(|s| s.loan_account_id == id).map(|s| (s.reserved, s.open)).unwrap();
    assert_eq!((share("car"), share("boat")), ((35000, 35000), (5000, 20000)));
    // A goal naming other loans than the plans that fund from it asks nothing until reviewed.
    b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
        .insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["car"]}));
    let r = row(&b, "2027-01", "2027-01", None);
    assert_eq!((r.needed, effective(&r).review, effective(&r).active), (0, Some(Review::Membership), false));
    // A bill scheduled from the category still asks for its money, in either Quick Assign.
    scheduled(&mut b, "2027-01-20");
    let r = row(&b, "2027-01", "2027-01", None);
    assert!(r.needed > 0);
    assert_eq!(effective(&r).other_scheduled, r.upcoming);
    for limit in [true, false] {
        let after = crate::workflows::apply(b.clone(), &json!({"type": "autoAssign", "month": "2027-01", "mode": "underfunded",
            "categories": ["auto"], "limitToAvailable": limit})).unwrap();
        assert_eq!(row(&after, "2027-01", "2027-01", None).needed, 0, "limited {limit}");
    }
}

#[test]
fn the_last_installment_is_capped_at_what_is_owed() {
    let mut b = budget("2027-01");
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -10000;
    let loans = b.extra.get_mut("loans").unwrap();
    loans[0]["monthlyPayment"] = json!(25000);
    loans[0]["payoffPlan"]["acceptedMonthly"] = json!(25000);
    let jan = row(&b, "2027-01", "2027-01", None);
    assert_eq!((jan.month_target, jan.needed), (10050, 10050), "the last payment includes the interest it posts");
    // Paid with the month's 0.50 interest: the cost stays for the month, and later months ask
    // for nothing.
    assign(&mut b, "2027-01", "auto", 10050);
    b.transactions.push(transfer("last", "2027-01-20", 10050));
    let jan = row(&b, "2027-01", "2027-01", None);
    assert_eq!((jan.month_target, jan.target_funding_funded, jan.needed), (10050, 10050, 0));
    let feb = row(&b, "2027-02", "2027-02", None);
    assert_eq!((feb.month_target, feb.needed, effective(&feb).loans[0].paid_off), (0, 0, true));
}

#[test]
fn limited_underfunded_funds_minimums_before_regular_targets_and_extras_last() {
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 20000);
    b.categories.push(Category { extra: Default::default(), id: "fun".into(), name: "Fun".into(), group: "Wants".into(), target: 10000 });
    let underfunded = |b: &Budget, ids: &[&str]| {
        let after = crate::workflows::apply(b.clone(), &json!({"type": "autoAssign", "month": "2027-02", "mode": "underfunded",
            "categories": ids, "limitToAvailable": true})).unwrap();
        let of = |id: &str| after.assignments.iter().find(|a| a.month == "2027-02" && a.category_id == id).map_or(0, |a| a.amount);
        (of("auto"), of("fun"))
    };
    // Enough for everything: the whole 600 and the regular target.
    assert_eq!(underfunded(&b, &["auto", "fun"]), (60000, 10000));
    // The checkpoints are 150, 500 and 600: with 550 to give, January's 150 and February's 350
    // come first, then the regular target, and the voluntary extra gets nothing.
    let ready = crate::engine::calculate_at(&b, "2027-02", "2027-02").unwrap().ready_to_assign;
    b.accounts[0].opening_balance -= ready - 55000;
    assert_eq!(underfunded(&b, &["auto", "fun"]), (50000, 5000));
    let requests = underfunded_requests(&row(&b, "2027-02", "2027-02", None), None).unwrap();
    assert_eq!(requests.0.iter().map(|r| r.2).collect::<Vec<_>>(), vec![15000, 50000]);
    assert_eq!(requests.1, 60000);
    // Without the limit a selection gets its full gap.
    let after = crate::workflows::apply(b.clone(), &json!({"type": "autoAssign", "month": "2027-02", "mode": "underfunded",
        "categories": ["auto"], "limitToAvailable": false})).unwrap();
    assert_eq!(after.assignments.iter().find(|a| a.month == "2027-02" && a.category_id == "auto").map(|a| a.amount), Some(60000));
}

/// L05 as the plan words it: the 600 gap (150 of January after the 200 carried, 350, and the
/// 100 extra) with 500 to assign covers the minimums and leaves the extra; with 600 and a 75.00
/// card payment target, the card gets 75 before the extra, which gets 25.
#[test]
fn l05_a_limited_quick_assign_covers_minimums_then_cards_then_the_extra() {
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 20000);
    // The sample's card payment category, with a 75.00 target.
    b.categories.iter_mut().find(|c| c.id == "payment").unwrap().target = 7500;
    let with = |capacity: i64, ids: &[&str]| {
        let mut b = b.clone();
        let ready = crate::engine::calculate_at(&b, "2027-02", "2027-02").unwrap().ready_to_assign;
        b.accounts[0].opening_balance -= ready - capacity;
        let after = crate::workflows::apply(b, &json!({"type": "autoAssign", "month": "2027-02", "mode": "underfunded",
            "categories": ids, "limitToAvailable": true})).unwrap();
        let of = |id: &str| after.assignments.iter().find(|a| a.month == "2027-02" && a.category_id == id).map_or(0, |a| a.amount);
        let left = row(&after, "2027-02", "2027-02", None);
        (of("auto"), of("payment"), left.needed, effective(&left).unmet_required, effective(&left).unmet_optional)
    };
    // 500: January's 150 and February's 350; the 100 extra stays needed, nothing required is left.
    assert_eq!(with(50000, &["auto"]), (50000, 0, 10000, 0, 10000));
    // 600 with the card: minimums, then the card's 75, then 25 of the extra.
    assert_eq!(with(60000, &["auto", "payment"]), (52500, 7500, 7500, 0, 7500));
}

#[test]
fn a_schedule_paying_more_than_the_plan_keeps_what_it_takes() {
    // The plan asks 450.00; its schedule pays 500.00. Reduce Overfunding would take 50.00 that
    // the schedule then asks back.
    let mut b = budget("2027-01");
    scheduled(&mut b, "2027-01-20");
    b.extra.get_mut("schedules").unwrap()[0]["transaction"] = serde_json::to_value(transfer("template", "2027-01-20", 50000)).unwrap();
    assign(&mut b, "2027-01", "auto", 50000);
    let r = row(&b, "2027-01", "2027-01", None);
    assert_eq!((r.needed, effective(&r).removable_surplus), (0, Some(0)));
}

#[test]
fn a_snoozed_linked_goal_shows_no_progress_while_the_row_shows_it_snoozed() {
    let mut b = budget("2027-01");
    assign(&mut b, "2027-01", "auto", 50000);
    assert_eq!(row(&b, "2027-01", "2027-01", None).target_progress, Some(100));
    snooze(&mut b, "2027-01-05");
    let r = row(&b, "2027-01", "2027-01", None);
    // As for any snoozed target: no progress, and the month's funding leaves it out.
    assert_eq!((r.available_indicator, r.target_progress, r.target_period), (AvailableIndicator::Snoozed, None, None));
    let s = crate::engine::calculate_at(&b, "2027-01", "2027-01").unwrap();
    assert_eq!(s.month_funding.targets, 0);
    // A minimum left uncovered still asks for money, so its bar stays.
    assign(&mut b, "2027-01", "auto", 10000);
    let r = row(&b, "2027-01", "2027-01", None);
    assert_eq!((r.needed, r.target_progress.is_some()), (25000, true));
}

#[test]
fn reduce_overfunding_takes_only_the_removable_surplus_from_a_linked_category() {
    let mut b = budget("2027-01");
    assign(&mut b, "2027-01", "auto", 50000);
    snooze(&mut b, "2027-01-02");
    let after = crate::workflows::apply(b, &json!({"type": "autoAssign", "month": "2027-01", "mode": "reduceOverfunding",
        "categories": ["auto"]})).unwrap();
    assert_eq!(after.assignments.iter().find(|a| a.category_id == "auto").map(|a| a.amount), Some(45000));
}

#[test]
fn reservations_are_funded_short_or_unknown_with_their_evidence() {
    let mut b = crate::test_support::sample();
    b.categories.retain(|c| c.id != "food");
    b.categories.push(Category { extra: Default::default(), id: "power".into(), name: "Power".into(), group: "Bills".into(), target: 0 });
    b.assignments = vec![Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "power".into(), amount: 10000 }];
    let bill = |id: &str, date: &str, amount: i64| {
        let mut t = crate::test_support::purchase();
        t.id = format!("{id}-template");
        t.account_id = "cash".into();
        t.amount = -amount;
        t.splits[0].category_id = Some("power".into());
        t.splits[0].amount = -amount;
        json!({"id": id, "nextDate": date, "anchorDate": date, "frequency": "never", "paused": false, "transaction": t})
    };
    b.extra.insert("schedules".into(), json!([bill("dec", "2026-12-20", 7000), bill("jan", "2027-01-10", 9000)]));
    let context = CalculationContext::new("2026-12", "2026-12-17").unwrap();
    let read = |b: &Budget| {
        let r = reservations(b, &context, "2027-01-31").unwrap();
        let of = |id: &str| r.items.iter().find(|i| matches!(&i.key, Key::Schedule { schedule_id, .. } if schedule_id == id)).cloned().unwrap();
        (of("dec"), of("jan"))
    };
    let (dec, jan) = read(&b);
    assert_eq!((dec.status, dec.reserved, dec.evidence), (Status::Funded, 7000, Evidence::Available));
    assert_eq!((jan.status, jan.reserved, jan.shortfall, jan.evidence), (Status::Unknown, 3000, None, Evidence::None));
    b.assignments.push(Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "power".into(), amount: 2000 });
    let (_, jan) = read(&b);
    assert_eq!((jan.status, jan.reserved, jan.shortfall, jan.evidence), (Status::Short, 5000, Some(4000), Evidence::Assignment));
    b.assignments.last_mut().unwrap().amount = 6000;
    let (_, jan) = read(&b);
    assert_eq!((jan.status, jan.shortfall), (Status::Funded, Some(0)));
    // A widget's bill finds its reservation by schedule and original due date.
    let r = reservations(&b, &context, "2027-01-31").unwrap();
    assert_eq!(r.schedule("jan", "2027-01-10").map(|r| r.status), Some(Status::Funded));
}

#[test]
fn a_later_month_that_moved_money_out_is_read_from_its_own_available() {
    let mut b = crate::test_support::sample();
    b.categories.retain(|c| c.id != "food");
    b.categories.push(Category { extra: Default::default(), id: "power".into(), name: "Power".into(), group: "Bills".into(), target: 0 });
    b.assignments = vec![
        Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "power".into(), amount: 10000 },
        Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "power".into(), amount: -5000 },
    ];
    let mut t = crate::test_support::purchase();
    t.id = "jan-template".into();
    t.account_id = "cash".into();
    t.amount = -8000;
    t.splits[0].category_id = Some("power".into());
    t.splits[0].amount = -8000;
    b.extra.insert("schedules".into(), json!([{"id": "jan", "nextDate": "2027-01-10", "anchorDate": "2027-01-10", "frequency": "never", "paused": false, "transaction": t}]));
    let context = CalculationContext::new("2026-12", "2026-12-17").unwrap();
    // December's 100.00 would cover it, but January moved 50.00 out: 50.00 is there for 80.00.
    let jan = reservations(&b, &context, "2027-01-31").unwrap().schedule("jan", "2027-01-10").cloned().unwrap();
    assert_eq!((jan.status, jan.reserved, jan.shortfall), (Status::Short, 5000, Some(3000)));
}

#[test]
fn a_bill_split_over_two_categories_doesnt_charge_its_whole_amount_to_the_first() {
    let mut b = crate::test_support::sample();
    b.categories.retain(|c| c.id != "food");
    for id in ["rent", "power"] {
        b.categories.push(Category { extra: Default::default(), id: id.into(), name: id.into(), group: "Bills".into(), target: 0 });
    }
    b.assignments = vec![
        Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "rent".into(), amount: 45000 },
        Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "power".into(), amount: 10000 },
    ];
    let mut split = crate::test_support::purchase();
    split.id = "split-template".into();
    split.account_id = "cash".into();
    split.amount = -50000;
    split.splits = vec![
        crate::domain::Split { extra: Default::default(), category_id: Some("rent".into()), amount: -40000 },
        crate::domain::Split { extra: Default::default(), category_id: Some("power".into()), amount: -10000 },
    ];
    let mut parking = crate::test_support::purchase();
    parking.id = "parking-template".into();
    parking.account_id = "cash".into();
    parking.amount = -5000;
    parking.splits[0].category_id = Some("rent".into());
    parking.splits[0].amount = -5000;
    b.extra.insert("schedules".into(), json!([
        {"id": "split", "nextDate": "2026-12-20", "anchorDate": "2026-12-20", "frequency": "never", "paused": false, "transaction": split},
        {"id": "parking", "nextDate": "2026-12-22", "anchorDate": "2026-12-22", "frequency": "never", "paused": false, "transaction": parking},
    ]));
    let context = CalculationContext::new("2026-12", "2026-12-17").unwrap();
    let r = reservations(&b, &context, "2026-12-31").unwrap();
    // Rent holds its 400.00 part and Power its 100.00; Rent's 50.00 left pays for parking.
    let split = r.schedule("split", "2026-12-20").cloned().unwrap();
    assert_eq!((split.status, split.reserved, split.shortfall), (Status::Funded, 50000, Some(0)));
    assert_eq!(r.schedule("parking", "2026-12-22").map(|r| r.status), Some(Status::Funded));
    // With Power 30.00 short, the bill is short by that alone.
    b.assignments[1].amount = 7000;
    let r = reservations(&b, &context, "2026-12-31").unwrap();
    let split = r.schedule("split", "2026-12-20").cloned().unwrap();
    assert_eq!((split.status, split.reserved, split.shortfall), (Status::Short, 47000, Some(3000)));
    // Missed, it's still each category's part.
    let late = CalculationContext::new("2026-12", "2026-12-23").unwrap();
    let r = reservations(&b, &late, "2026-12-31").unwrap();
    let missed = r.arrears.iter().find(|a| a.arrears.schedule_id.as_deref() == Some("split")).unwrap();
    assert_eq!((missed.status, missed.reserved, missed.shortfall), (Status::Short, 47000, Some(3000)));
}

#[test]
fn loan_reservations_follow_the_same_queue() {
    let mut b = budget("2027-01");
    assign(&mut b, "2027-01", "auto", 40000);
    let context = CalculationContext::new("2027-01", "2027-01-05").unwrap();
    let r = reservations(&b, &context, "2027-01-31").unwrap();
    let loan: Vec<_> = r.items.iter().filter(|i| i.source == Source::LoanPlan).collect();
    assert_eq!(loan.len(), 1);
    assert_eq!((loan[0].remaining, loan[0].reserved, loan[0].status, loan[0].shortfall), (45000, 40000, Status::Short, Some(5000)));
    // The engine says the same of the category.
    let e = effective(&row(&b, "2027-01", "2027-01", Some("2027-01-05"))).clone();
    assert_eq!((e.loans[0].reserved, e.unmet_optional), (40000, 5000));
    assert_eq!(loan_share(&b, &context, "car"), Some((40000, 5000)));
}

#[test]
fn the_forecast_counts_a_scheduled_350_and_a_planned_100_once() {
    let mut b = budget("2027-01");
    scheduled(&mut b, "2027-01-20");
    b.extra.get_mut("schedules").unwrap()[0]["transaction"] = json!(transfer("template", "2027-01-20", 35000));
    let (payments, incomplete) = loan_projection(&b, "2027-01-05", "2027-02-28");
    assert!(!incomplete);
    assert_eq!(payments.iter().map(|p| (p.due_date.as_str(), p.date.as_str(), p.amount)).collect::<Vec<_>>(),
        vec![("2027-01-20", "2027-01-20", 10000), ("2027-02-20", "2027-02-20", 10000)]);
    // A future-dated transfer already entered takes precedence: after 150 of January, 300 is left,
    // of which the schedule's 350 covers all.
    b.transactions.push(transfer("early", "2027-01-08", 15000));
    let (payments, _) = loan_projection(&b, "2027-01-05", "2027-01-31");
    assert_eq!(payments, vec![]);
    // Without a schedule, the plan's 450 is the cash, and one already due moves to tomorrow.
    let mut b = budget("2027-01");
    let (payments, _) = loan_projection(&b, "2027-01-20", "2027-02-28");
    assert_eq!(payments.iter().map(|p| (p.due_date.as_str(), p.date.as_str(), p.amount)).collect::<Vec<_>>(),
        vec![("2027-01-20", "2027-01-21", 45000), ("2027-02-20", "2027-02-20", 45000)]);
    // A missed minimum from an earlier month is one backlog payment; its extra lapsed.
    b.transactions.clear();
    let (payments, _) = loan_projection(&b, "2027-03-05", "2027-03-31");
    assert_eq!(payments.iter().map(|p| (p.due_date.as_str(), p.date.as_str(), p.amount, p.count)).collect::<Vec<_>>(),
        vec![("2027-01-20", "2027-03-06", 70000, 2), ("2027-03-20", "2027-03-20", 45000, 1)]);
}

#[test]
fn clients_ask_with_a_day_and_a_preview_from_another_day_is_refused() {
    let mut b = budget("2027-02");
    assign(&mut b, "2027-01", "auto", 20000);
    let read = crate::commands::read(&b, "calculate", &json!({"month": "2027-02", "asOfDate": "2027-02-05"})).unwrap();
    let auto = read["categories"].as_array().unwrap().iter().find(|c| c["id"] == "auto").unwrap();
    assert_eq!((auto["needed"].as_i64(), auto["effectiveTarget"]["overdue"].as_bool()), (Some(60000), Some(true)));
    assert_eq!(auto["effectiveTarget"]["kind"], "loan");
    assert_eq!(auto["effectiveTarget"]["edit"], "plan");
    let funding = crate::commands::read(&b, "fundingReservations", &json!({"asOfDate": "2027-02-05", "through": "2027-02-28"})).unwrap();
    assert!(funding["items"].as_array().unwrap().iter().any(|i| i["key"]["kind"] == "loan" && i["status"] == "short"));
    let month = crate::engine::current_month();
    let stale = crate::commands::apply_workflow(b, &json!({"asOfMonth": month, "action": {"type": "autoAssign", "month": month,
        "mode": "underfunded", "categories": ["auto"], "limitToAvailable": true, "expectedAsOfDate": "2000-01-01"}}), &month);
    assert_eq!(stale.err().as_deref(), Some("The date changed. Refresh the preview before applying it."));
}

#[test]
fn quick_assign_applied_directly_checks_the_preview_day_and_keeps_no_day() {
    // The desktop applies through workflows::apply, without commands.rs, on the real calendar.
    let mut b = budget("2027-02");
    b.extra.remove("calculationAsOfMonth");
    b.extra.remove("calculationAsOfDate");
    let month = crate::engine::current_month();
    let today = crate::calendar::local_today();
    let action = |day: &str| json!({"type": "autoAssign", "month": month, "mode": "underfunded", "categories": ["auto"],
        "limitToAvailable": false, "expectedAsOfMonth": month, "expectedAsOfDate": day});
    let yesterday = crate::calendar::parse_date(&today).unwrap().pred_opt().unwrap().format("%Y-%m-%d").to_string();
    for stale in [yesterday.as_str(), "2000-01-01", "not a day"] {
        // Yesterday in last month fails the month check first, which asks for a refresh too.
        let refused = crate::workflows::apply(b.clone(), &action(stale)).err().unwrap();
        assert!(refused.starts_with("The date changed") || refused.starts_with("The calendar month changed"), "{refused}");
    }
    let applied = crate::workflows::apply(b.clone(), &action(&today)).unwrap();
    assert!(!applied.extra.contains_key("calculationAsOfDate"));
    assert!(!applied.extra.contains_key("calculationAsOfMonth"));
    // The preview reports the day it used, which is what the client sends back.
    let preview = crate::quick_assign::underfunded_preview(&b, &month, &["auto".into()], false, Some(&month)).unwrap();
    assert_eq!(preview.as_of_date.as_deref(), Some(today.as_str()));
}

/// X14 on the shared fixture `shared/fixtures/loan-funding-x14.json`: January's 450 missed (a
/// 350 minimum), 200 carried, seen on February 5. Without a schedule and with a 350 schedule,
/// February needs 600; with January's 450 occurrence still open, 700. The lender's arrears stay
/// 350, and the open 450 is counted once in cash (Forecast) as in funding. Skipping January's
/// 450 occurrence (or scheduling only 350) gives 600 again. UPDATE_FIXTURES=1 writes the budgets and the engine's rows.
#[test]
fn x14_a_missed_january_needs_600_600_and_700_in_february_on_the_shared_fixture() {
    const FIXTURE: &str = include_str!("../../../../shared/fixtures/loan-funding-x14.json");
    let with_schedule = |amount: i64, next: &str| {
        let mut b = budget("2027-02");
        assign(&mut b, "2027-01", "auto", 20000);
        scheduled(&mut b, next);
        b.extra.get_mut("schedules").unwrap()[0]["transaction"] = json!(transfer("template", "2027-01-20", amount));
        b
    };
    let mut unscheduled = budget("2027-02");
    assign(&mut unscheduled, "2027-01", "auto", 20000);
    let variants = [
        ("unscheduled", unscheduled),
        ("schedule350", with_schedule(35000, "2027-01-20")),
        ("openSchedule450", with_schedule(45000, "2027-01-20")),
        ("skipped450", with_schedule(45000, "2027-02-20")),
    ];
    // (needed, arrears, loan cash in the Forecast through February 28)
    let expected = [(60000, 35000, 80000), (60000, 35000, 80000), (70000, 35000, 90000), (60000, 35000, 80000)];
    let (today, through) = ("2027-02-05", "2027-02-28");
    let mut out = vec![];
    for ((name, b), (needed, arrears, cash)) in variants.iter().zip(expected) {
        let r = row(b, "2027-02", "2027-02", Some(today));
        let e = effective(&r);
        assert_eq!((r.needed, e.arrears, r.available), (needed, arrears, 20000), "{name}");
        // The engine's due through February (05's 800/800/900) less the 200 carried.
        assert_eq!(e.arrears + e.earlier_scheduled_extra + e.scheduled_extra + e.required + e.unscheduled_extra - r.available, needed, "{name}");
        let mut b = b.clone();
        b.extra.remove("calculationAsOfMonth");
        let f = crate::reports::forecast(&b, today, through).unwrap();
        let scheduled: i64 = f.events.iter().filter(|e| e.schedule_id.as_deref() == Some("car-transfer") && e.account_id == "cash")
            .map(|e| -e.amount).sum();
        let planned: i64 = f.ahead.planned.iter().filter(|p| p.kind == crate::ahead::PlannedKind::Loan).map(|p| -p.amount).sum();
        assert_eq!(scheduled + planned, cash, "{name}: each installment's cash once");
        let open = f.due_now.iter().filter(|d| d.schedule_id.as_deref() == Some("car-transfer")).map(|d| d.count).sum::<usize>();
        assert!(open <= 1, "{name}: January's occurrence is due once");
        out.push(json!({"name": name, "budget": b, "asOfDate": today, "through": through,
            "expected": {"needed": needed, "arrears": arrears, "available": 20000, "loanCash": cash},
            "row": r, "dueNow": f.due_now, "plannedLoan": f.ahead.planned.iter().filter(|p| p.kind == crate::ahead::PlannedKind::Loan).collect::<Vec<_>>()}));
    }
    let generated = json!({"check": "X14", "variants": out});
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../shared/fixtures/loan-funding-x14.json");
        std::fs::write(path, serde_json::to_string_pretty(&generated).unwrap() + "\n").unwrap();
        return;
    }
    let fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    assert_eq!(fixture, serde_json::from_str::<serde_json::Value>(&generated.to_string()).unwrap(), "UPDATE_FIXTURES=1 after a deliberate change");
}

// ---------------------------------------------------------------------------------------------
// A part-paid linked loan occurrence: the category row, Quick assign, Reduce Overfunding and the
// Forecast ask only for its residual, and a loan category's other spending stays everyday spending
// (first shown as R1-01 to R1-04 in docs/plans/2026-12-17-implementation/reviews/area1-financial.md).
// They assert the plan's figures, not the code's.
mod part_paid_occurrences {
    use super::*;

    /// The car loan's linked 450 (or 350) schedule due January 20, 450 assigned in January, and a
    /// 150 **Part payment** entered on January 10 through `loanRecordPayment` against that occurrence.
    pub(super) fn part_paid(template: i64) -> Budget {
        let mut b = budget("2027-01");
        assign(&mut b, "2027-01", "auto", 45000);
        scheduled(&mut b, "2027-01-20");
        b.extra.get_mut("schedules").unwrap()[0]["transaction"] = json!(transfer("template", "2027-01-20", template));
        crate::loan_writes::record_payment(b, &json!({"id": "part", "loanAccountId": "car", "fromAccountId": "cash",
            "amount": 15000, "date": "2027-01-10", "asOfDate": "2027-01-10",
            "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-20"}})).unwrap()
    }

    /// R1-01. Seen on January 12, after the 150 part payment the occurrence holds 300 (200 required
    /// and 100 scheduled extra) and the category holds 300: nothing is needed, as the shared
    /// reservations (and so the widgets) already say. The engine's `upcoming` still counts the
    /// template's full 450, so the row asks for 150 more, marks Available as short of a
    /// scheduled payment, and Quick assign adds 150 the payment will never take. Plan 9.7
    /// (matched schedule amounts combined with the remainder, unrelated commitments once), 9.8
    /// ("After a $150 part payment, only $300 remains"), X05, X06.
    #[test]
    fn a_part_paid_linked_occurrence_asks_for_nothing_more_than_its_residual() {
        for template in [45000, 35000] {
            let b = part_paid(template);
            let r = row(&b, "2027-01", "2027-01", Some("2027-01-12"));
            let e = effective(&r);
            // What the timeline and the reservations agree on.
            assert_eq!((r.available, e.required + e.scheduled_extra + e.unscheduled_extra), (30000, 30000), "template {template}");
            let context = CalculationContext::new("2027-01", "2027-01-12").unwrap();
            let shared = reservations(&b, &context, "2027-01-31").unwrap();
            assert!(shared.items.iter().all(|i| i.status == Status::Funded), "template {template}: the reservations find it funded");
            // What the category row and Quick assign (Underfunded, same day) say of the same money.
            let mut day = b.clone();
            day.extra.insert("calculationAsOfDate".into(), json!("2027-01-12"));
            let after = crate::workflows::apply(day, &json!({"type": "autoAssign", "month": "2027-01", "mode": "underfunded",
                "categories": ["auto"], "limitToAvailable": false})).unwrap();
            let assigned = after.assignments.iter().find(|a| a.month == "2027-01" && a.category_id == "auto").map_or(0, |a| a.amount);
            // With 500 assigned instead, 350 is left for a 300 residual: 50 is removable.
            let mut over = b.clone();
            assign(&mut over, "2027-01", "auto", 50000);
            let removable = effective(&row(&over, "2027-01", "2027-01", Some("2027-01-12"))).removable_surplus;
            let got = (e.other_scheduled, r.needed, r.available_indicator == AvailableIndicator::Scheduled, assigned, removable);
            // No other commitment, nothing needed, Available covers what is scheduled, Quick assign
            // leaves January's 450 as it is, and Reduce Overfunding offers the 50.
            assert_eq!(got, (0, 0, false, 45000, Some(5000)),
                "template {template}: (otherScheduled, needed, Scheduled indicator, assigned after Quick assign, removable with 500)");
        }
    }

    /// R1-02. The Forecast from January 12 deducts the linked schedule's whole template on January
    /// 20 although `applySchedules` and **Enter now** post only the occurrence's residual. After
    /// the 150 part payment, 300 remains (plan 9.8, L01, X05 "no extra projected outflow", X13
    /// "Post 200 or 300"); the Forecast takes 450 (450 template) or 350 + a planned 100 (350 template).
    #[test]
    fn the_forecast_takes_only_the_residual_of_a_part_paid_linked_occurrence() {
        for template in [45000, 35000] {
            let mut b = part_paid(template);
            b.extra.remove("calculationAsOfMonth");
            // What will actually post on January 20.
            let posted = crate::commands::apply(b.clone(), "applySchedules", &json!({"through": "2027-01-20"})).unwrap().budget;
            let entered: i64 = posted.transactions.iter().filter(|t| t.id == "scheduled:car-transfer:2027-01-20").map(|t| -t.amount).sum();
            let f = crate::reports::forecast(&b, "2027-01-12", "2027-01-31").unwrap();
            let scheduled: i64 = f.events.iter().filter(|e| e.schedule_id.as_deref() == Some("car-transfer") && e.account_id == "cash")
                .map(|e| -e.amount).sum();
            let planned: i64 = f.ahead.planned.iter().filter(|p| p.kind == crate::ahead::PlannedKind::Loan).map(|p| -p.amount).sum();
            assert_eq!(scheduled + planned, 30000,
                "template {template}: 300 remains of January's 450 (the schedule will post {entered}); the Forecast takes {scheduled} + {planned}");
        }
    }

    const DUE_NOW: &str = include_str!("../../../../shared/fixtures/forecast-due-now.json");

    /// The B02 Forecast fixture's car loan with no schedules, and three months of history: each
    /// month a 450 transfer to the loan and a 50 phone bill, plus `fuel` of ordinary Auto spending.
    pub(super) fn with_history(fuel: i64) -> Budget {
        let f: serde_json::Value = serde_json::from_str(DUE_NOW).unwrap();
        let mut b: Budget = serde_json::from_value(f["budget"].clone()).unwrap();
        b.extra.remove("schedules");
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"].as_object_mut().unwrap().remove("linkedScheduleId");
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"].as_object_mut().unwrap().remove("firstScheduleDate");
        let entry = |id: &str, date: &str, category: &str, amount: i64, peer: Option<&str>| -> crate::domain::Transaction {
            serde_json::from_value(json!({"id": id, "date": date, "accountId": "cash", "payee": "", "memo": "", "amount": -amount,
                "status": "cleared", "splits": [{"categoryId": category, "amount": -amount}], "transferAccountId": peer,
                "transferStatus": peer.map(|_| "cleared")})).unwrap()
        };
        for (n, month) in ["2026-09", "2026-10", "2026-11"].iter().enumerate() {
            b.transactions.push(entry(&format!("loan{n}"), &format!("{month}-20"), "auto", 45000, Some("car")));
            b.transactions.push(entry(&format!("phone{n}"), &format!("{month}-01"), "phone", 5000, None));
            if fuel > 0 {
                b.transactions.push(entry(&format!("fuel{n}"), &format!("{month}-05"), "auto", fuel, None));
            }
        }
        crate::domain::validate(&b).unwrap();
        b
    }

    /// R1-03. Ordinary Auto spending (50 of fuel a month) in the loan's category is not a loan
    /// payment, yet the everyday estimate removes every Auto outflow as "historical loan spending".
    /// Plan 9.8: "Remove identified historical loan spending ... Preserve unrelated purchases in
    /// shared categories." 550 a month was spent, 450 of it the loan: everyday is 100, not 50.
    #[test]
    fn unrelated_spending_in_a_loan_category_stays_in_the_everyday_estimate() {
        let a = crate::reports::forecast(&with_history(5000), "2026-12-17", "2027-03-17").unwrap().ahead;
        assert_eq!((a.history_months, a.history_spending), (3, 55000));
        assert_eq!(a.everyday, 10000, "50 of phone and 50 of fuel are everyday spending; covered {}", a.covered);
    }

    /// R1-04. A plan that is not linked (fundFromCategory false: "Only Link target makes the plan
    /// drive it", plan 9.1) leaves Auto's own monthly 350 NEED target in place, as the plan allows
    /// for a manually funded category. The Forecast then takes both the target's 350 bill and the
    /// plan's 450 payment on each 20th, and removes Auto's history twice (as a bill category and as
    /// a loan category), so everyday spending drops from 50 to 0. Plan 8.6 "No target may duplicate
    /// a scheduled or planned outflow"; 9.8 "once".
    #[test]
    fn an_unlinked_plan_and_its_categorys_own_target_are_one_outflow_in_the_forecast() {
        let mut b = with_history(0);
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["fundFromCategory"] = json!(false);
        let auto = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
        auto.target = 35000;
        auto.extra.insert("goal".into(), json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_day": 20}));
        crate::domain::validate(&b).unwrap();
        let a = crate::reports::forecast(&b, "2026-12-17", "2027-01-31").unwrap().ahead;
        let on_the_20th: i64 = a.planned.iter().filter(|p| p.date == "2027-01-20" && p.category_id.as_deref() == Some("auto"))
            .map(|p| -p.amount).sum();
        assert_eq!(on_the_20th, 45000, "one car payment on January 20, not the target's bill and the plan's payment both");
        assert_eq!(a.everyday, 5000, "the phone's 50 stays everyday; Auto's history comes off once (covered {})", a.covered);
    }
}

// ---------------------------------------------------------------------------------------------
// Every reader of a part-paid occurrence's cash agrees with the loan timeline, and a planned
// loan's category counts its payment once.
mod part_paid_readers_agree {
    use super::*;
    use super::part_paid_occurrences::{part_paid, with_history};

    /// Seen on January 12 after the 150 part payment of January's occurrence (450 or 350
    /// template): the category row, Quick assign (limited and not), Reduce Overfunding, the
    /// reservations, the widgets, the Forecast and posting all take the same 300 (the 450
    /// template's 300 residual, or the 350 template's 200 and the plan's 100 outside it). X06.
    #[test]
    fn every_reader_of_a_part_paid_occurrence_takes_the_same_residual() {
        for template in [45000, 35000] {
            let residual = template - 15000;
            let planned = 30000 - residual;
            let mut b = part_paid(template);
            b.extra.insert("calculationAsOfDate".into(), json!("2027-01-12"));
            // The category row: the schedule's residual is all that's scheduled, and it's covered.
            let r = row(&b, "2027-01", "2027-01", Some("2027-01-12"));
            let e = effective(&r);
            assert_eq!((r.upcoming, r.needed, e.other_scheduled, r.available), (residual, 0, 0, 30000), "template {template}");
            assert_eq!((e.required, e.scheduled_extra, e.unscheduled_extra), (20000, (residual - 20000).max(0), planned), "template {template}");
            assert_ne!(r.available_indicator, AvailableIndicator::Scheduled, "template {template}");
            // Quick assign leaves the 450 as it is, limited or not; Reduce Overfunding takes the
            // 50 of 500 the residual doesn't need.
            for limit in [true, false] {
                let after = crate::workflows::apply(b.clone(), &json!({"type": "autoAssign", "month": "2027-01", "mode": "underfunded",
                    "categories": ["auto"], "limitToAvailable": limit})).unwrap();
                let assigned = after.assignments.iter().find(|a| a.month == "2027-01" && a.category_id == "auto").map(|a| a.amount);
                assert_eq!(assigned, Some(45000), "template {template}, limit {limit}");
            }
            let mut over = b.clone();
            assign(&mut over, "2027-01", "auto", 50000);
            let after = crate::workflows::apply(over, &json!({"type": "autoAssign", "month": "2027-01", "mode": "reduceOverfunding",
                "categories": ["auto"]})).unwrap();
            assert_eq!(after.assignments.iter().find(|a| a.category_id == "auto").map(|a| a.amount), Some(45000), "template {template}");
            // The reservations: the occurrence holds the residual, the plan its part outside it, funded.
            let context = CalculationContext::new("2027-01", "2027-01-12").unwrap();
            let shared = reservations(&b, &context, "2027-01-31").unwrap();
            let occurrence = shared.schedule("car-transfer", "2027-01-20").unwrap();
            assert_eq!((occurrence.remaining, occurrence.status), (residual, Status::Funded), "template {template}");
            let plan: i64 = shared.items.iter().filter(|i| i.source == Source::LoanPlan && i.due_date.starts_with("2027-01")).map(|i| i.remaining).sum();
            assert_eq!(plan, planned, "template {template}");
            assert!(shared.items.iter().filter(|i| i.due_date.starts_with("2027-01")).all(|i| i.status == Status::Funded));
            // The widgets read the same reservations: the schedule's bill is the residual, funded.
            let snapshot = crate::widgets::snapshot(&b, "2027-01-12").unwrap();
            let bill = snapshot.upcoming.iter().find(|x| x.schedule_id.as_deref() == Some("car-transfer")).unwrap();
            assert_eq!((bill.amount, bill.funding_status.as_str()), (residual, "funded"), "template {template}");
            // The Forecast and posting.
            let mut f = b.clone();
            f.extra.remove("calculationAsOfMonth");
            f.extra.remove("calculationAsOfDate");
            let forecast = crate::reports::forecast(&f, "2027-01-12", "2027-01-31").unwrap();
            let scheduled: Vec<i64> = forecast.events.iter().filter(|e| e.schedule_id.as_deref() == Some("car-transfer") && e.account_id == "cash")
                .map(|e| -e.amount).collect();
            let plan: i64 = forecast.ahead.planned.iter().filter(|p| p.kind == crate::ahead::PlannedKind::Loan).map(|p| -p.amount).sum();
            assert_eq!((scheduled, plan), (vec![residual], planned), "template {template}");
            let posted = crate::commands::apply(f, "applySchedules", &json!({"through": "2027-01-20"})).unwrap().budget;
            let entered: i64 = posted.transactions.iter().filter(|t| t.id == "scheduled:car-transfer:2027-01-20").map(|t| -t.amount).sum();
            assert_eq!(entered, residual, "template {template}");
        }
    }

    /// Past its due date the part-paid occurrence is due now for its residual only, counted once
    /// on the first future day; with February's occurrence also missed, the two are 300 + 450,
    /// never the template twice, and match what posting enters.
    #[test]
    fn an_overdue_part_paid_occurrence_is_due_now_for_its_residual() {
        let mut b = part_paid(45000);
        b.extra.remove("calculationAsOfMonth");
        let f = crate::reports::forecast(&b, "2027-01-25", "2027-01-31").unwrap();
        let due: Vec<(i64, usize, Option<&str>)> = f.due_now.iter().filter(|d| d.schedule_id.as_deref() == Some("car-transfer"))
            .map(|d| (d.amount, d.count, d.date.as_deref())).collect();
        assert_eq!(due, vec![(-30000, 1, Some("2027-01-26"))]);
        let cash: i64 = f.events.iter().filter(|e| e.schedule_id.as_deref() == Some("car-transfer") && e.account_id == "cash").map(|e| -e.amount).sum();
        let plan: i64 = f.ahead.planned.iter().filter(|p| p.kind == crate::ahead::PlannedKind::Loan).map(|p| -p.amount).sum();
        assert_eq!((cash, plan), (30000, 0));
        let f = crate::reports::forecast(&b, "2027-02-25", "2027-02-28").unwrap();
        let due: Vec<(i64, usize)> = f.due_now.iter().filter(|d| d.schedule_id.as_deref() == Some("car-transfer")).map(|d| (d.amount, d.count)).collect();
        assert_eq!(due, vec![(-75000, 2)]);
        let cash: i64 = f.events.iter().filter(|e| e.schedule_id.as_deref() == Some("car-transfer") && e.account_id == "cash").map(|e| -e.amount).sum();
        let plan: i64 = f.ahead.planned.iter().filter(|p| p.kind == crate::ahead::PlannedKind::Loan).map(|p| -p.amount).sum();
        assert_eq!((cash, plan), (75000, 0));
        let posted = crate::commands::apply(b, "applySchedules", &json!({"through": "2027-02-25"})).unwrap().budget;
        let entered: i64 = posted.transactions.iter().filter(|t| t.id.starts_with("scheduled:car-transfer:")).map(|t| -t.amount).sum();
        assert_eq!(entered, 75000);
    }

    /// A plan whose category link was declined (`fundFromCategory: false`) still has its own
    /// schedule, which enters only the residual: the ordinary category's row schedules 300 after
    /// the 150 part payment, not the template's 450, and asks for nothing more.
    #[test]
    fn an_unlinked_plans_own_schedule_counts_its_residual_in_an_ordinary_category() {
        let mut p = plan();
        p["fundFromCategory"] = json!(false);
        let mut b = planned(p);
        b.categories.retain(|c| c.id != "food");
        b.assignments.clear();
        b.extra.insert("calculationAsOfMonth".into(), json!("2027-01"));
        assign(&mut b, "2027-01", "auto", 45000);
        scheduled(&mut b, "2027-01-20");
        let before = row(&b, "2027-01", "2027-01", Some("2027-01-12"));
        assert!(before.effective_target.is_none());
        assert_eq!((before.upcoming, before.needed), (45000, 0));
        let b = crate::loan_writes::record_payment(b, &json!({"id": "part", "loanAccountId": "car", "fromAccountId": "cash",
            "amount": 15000, "date": "2027-01-10", "asOfDate": "2027-01-10",
            "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-20"}})).unwrap();
        let r = row(&b, "2027-01", "2027-01", Some("2027-01-12"));
        assert_eq!((r.available, r.upcoming, r.needed), (30000, 30000, 0));
        assert_ne!(r.available_indicator, AvailableIndicator::Scheduled);
        // February's occurrence is untouched: its whole template.
        assert_eq!(row(&b, "2027-02", "2027-01", Some("2027-01-12")).upcoming, 45000);
    }

    /// The R1-04 variant: an undated monthly target on the category an unlinked plan pays from
    /// would be everyday spending beside the plan's payment. The plan's payment is the one outflow
    /// (plan 8.6), so the target adds nothing, says why, and takes no new choice; once the loan is
    /// paid off the target counts again.
    #[test]
    fn an_undated_target_on_a_planned_loans_category_adds_nothing_while_the_loan_is_owed() {
        let mut b = with_history(0);
        b.transactions.clear();
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["fundFromCategory"] = json!(false);
        let auto = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
        auto.target = 35000;
        auto.extra.insert("goal".into(), json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1}));
        crate::domain::validate(&b).unwrap();
        let a = crate::reports::forecast(&b, "2026-12-17", "2027-01-31").unwrap().ahead;
        let part = a.treatments.iter().find(|t| t.category_id == "auto").unwrap();
        assert_eq!((part.suppressed, part.amount, a.target_spending, a.everyday), (Some("loan"), 0, 0, 0));
        let on_the_20th: i64 = a.planned.iter().filter(|p| p.date == "2027-01-20" && p.category_id.as_deref() == Some("auto")).map(|p| -p.amount).sum();
        assert_eq!(on_the_20th, 45000);
        let read = crate::forecast_treatment::read(&b, "auto", "2026-12-17", None).unwrap();
        assert_eq!((read.suppressed, read.offer, read.contribution), (Some("loan"), false, 0));
        let refused = crate::workflows::apply(b.clone(), &json!({"type": "setForecastTreatment", "categoryId": "auto", "treatment": "setAside"}));
        assert_eq!(refused.err().as_deref(), Some("The Forecast doesn't count this target right now. You can still reset its treatment to Automatic."));
        // Paid off: no planned payment, and the target is everyday spending again.
        b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = 0;
        let a = crate::reports::forecast(&b, "2026-12-17", "2027-01-31").unwrap().ahead;
        assert!(a.planned.iter().all(|p| p.kind != crate::ahead::PlannedKind::Loan));
        let part = a.treatments.iter().find(|t| t.category_id == "auto").unwrap();
        assert_eq!((part.suppressed, part.amount, a.everyday), (None, 35000, 35000));
    }

    /// A3-8 (X22's arrangement): January 1 installments paid by December 30 occurrences. Seen on
    /// December 15, each month asks for the transfer whose cash leaves in it, once: December for
    /// December 30, January for January 30. January holds what December leaves for the December
    /// 30 transfer, which pays its January 1 minimum, rather than asking for that minimum again;
    /// the shared reservations list the same 350 in December, and nothing more for January 1.
    #[test]
    fn a_cross_month_paired_occurrence_is_held_by_its_own_month() {
        let mut p = plan();
        for (k, v) in [("firstDueDate", json!("2027-01-01")), ("dueDay", json!(1)), ("mode", json!("required")),
            ("acceptedMonthly", json!(35000)), ("linkedScheduleId", json!("car-transfer")), ("firstScheduleDate", json!("2026-12-30"))] {
            p[k] = v;
        }
        let mut b = planned(p);
        b.categories.retain(|c| c.id != "food");
        b.assignments.clear();
        b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
        b.extra.insert("schedules".into(), json!([{"id": "car-transfer", "nextDate": "2026-12-30", "anchorDate": "2026-12-30",
            "frequency": "monthly", "paused": false, "transaction": transfer("template", "2026-12-30", 35000)}]));
        let figures = |b: &Budget, month: &str| {
            let r = row(b, month, "2026-12", Some("2026-12-15"));
            let e = effective(&r).clone();
            (r.needed, e.required, e.other_scheduled, e.held_for_earlier, e.held_until, r.target_period.as_ref().map_or(0, |p| p.funded))
        };
        assert_eq!(figures(&b, "2026-12").0, 35000);
        assert_eq!(figures(&b, "2027-01"), (35000, 0, 35000, 0, None, 0));
        assign(&mut b, "2026-12", "auto", 35000);
        assert_eq!(figures(&b, "2026-12").0, 0);
        // January holds December's 350 for its own January 1 minimum: funded, and January 30 asked for.
        assert_eq!(figures(&b, "2027-01"), (35000, 0, 35000, 35000, Some("2027-01-01".into()), 35000));
        let context = CalculationContext::new("2026-12", "2026-12-15").unwrap();
        let shared = reservations(&b, &context, "2027-01-31").unwrap();
        let rows: Vec<(&str, i64)> = shared.items.iter().map(|i| (i.due_date.as_str(), i.remaining)).collect();
        assert_eq!(rows, vec![("2026-12-30", 35000), ("2027-01-30", 35000)]);
        assert!(shared.items.iter().all(|i| i.source != Source::LoanPlan));
        assert_eq!(shared.schedule("car-transfer", "2026-12-30").map(|r| r.status), Some(Status::Funded));
    }

    /// History comes off once, whichever way the category counts: a loan paid off in the window
    /// leaves its category's dated bill to count again, and the bill's history no longer holds
    /// the loan payments that come off as loan history. 450 of loan and 50 of phone a month:
    /// everyday stays 50.
    #[test]
    fn a_paid_off_loans_payments_come_off_the_history_once_beside_its_categorys_bill() {
        let mut b = with_history(0);
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["fundFromCategory"] = json!(false);
        // The three payments paid the loan off.
        b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -135000;
        let auto = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
        auto.target = 35000;
        auto.extra.insert("goal".into(), json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_day": 20}));
        crate::domain::validate(&b).unwrap();
        let a = crate::reports::forecast(&b, "2026-12-17", "2027-01-31").unwrap().ahead;
        let on_the_20th: Vec<(crate::ahead::PlannedKind, i64)> = a.planned.iter().filter(|p| p.date == "2027-01-20" && p.category_id.as_deref() == Some("auto"))
            .map(|p| (p.kind, -p.amount)).collect();
        assert_eq!(on_the_20th, vec![(crate::ahead::PlannedKind::Bill, 35000)]);
        assert_eq!((a.history_spending, a.covered, a.everyday), (50000, 45000, 5000));
    }
}

#[test]
fn invalid_source_is_an_unavailable_plan_not_a_membership_change() {
    let mut b = budget("2027-01");
    b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["sourceAccountId"] = json!("gone");
    let issues = crate::loan_records::inspect(&b);
    assert!(!issues.is_empty());
    assert!(!issues.iter().any(|i| i.code == crate::loan_records::IssueCode::GoalMembership));
    let r = row(&b, "2027-01", "2027-01", None);
    assert_eq!(effective(&r).review, Some(Review::Unavailable));
    assert!(!effective(&r).active);
}

/// The plan's optional extra is what a loan's category snoozes, this month or a later one: the row
/// offers it while there is one, and the minimum is asked for all the same.
#[test]
fn a_plans_extra_is_snoozed_for_a_month() {
    use crate::snooze::Snooze;
    let b = budget("2027-01");
    let snooze = |b: &Budget, month: &str, on: bool| crate::workflows::apply(b.clone(),
        &json!({"type": "snoozeTarget", "categoryId": "auto", "month": month, "snoozed": on})).unwrap();
    for month in ["2027-01", "2027-02"] {
        let before = row(&b, month, "2027-01", None);
        let extra = effective(&before).unscheduled_extra;
        assert!(extra > 0 && before.snooze == Some(Snooze::Can), "{month}: {extra}");
        let on = snooze(&b, month, true);
        let after = row(&on, month, "2027-01", None);
        assert_eq!((after.snooze, effective(&after).snoozed, before.needed - after.needed), (Some(Snooze::On), true, extra), "{month}");
        assert!(after.needed > 0 && after.snoozed_until.is_some(), "{month}: the minimum");
        assert_eq!(row(&snooze(&on, month, false), month, "2027-01", None).needed, before.needed, "{month}");
    }
}
