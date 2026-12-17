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
    assert_eq!((e.arrears, e.scheduled_extra, e.required, e.other_scheduled), (35000, 20000, 35000, 0));
    assert_eq!(feb.needed, 70000);
    // Skipping January's occurrence leaves its minimum open and drops its scheduled extra.
    scheduled(&mut b, "2027-02-20");
    assert_eq!(row(&b, "2027-02", "2027-02", Some("2027-02-05")).needed, 60000);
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
}

#[test]
fn the_last_installment_is_capped_at_what_is_owed() {
    let mut b = budget("2027-01");
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -10000;
    let loans = b.extra.get_mut("loans").unwrap();
    loans[0]["monthlyPayment"] = json!(25000);
    loans[0]["payoffPlan"]["acceptedMonthly"] = json!(25000);
    let jan = row(&b, "2027-01", "2027-01", None);
    assert_eq!((jan.month_target, jan.needed), (10000, 10000), "a 250 installment with 100 owed costs 100");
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
    let requests = underfunded_requests(&row(&b, "2027-02", "2027-02", None)).unwrap();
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
        assert_eq!(e.arrears + e.scheduled_extra + e.required + e.unscheduled_extra - r.available, needed, "{name}");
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
