use super::*;
use crate::domain::{Cleared, Split};
use crate::loan_records::tests::{car_budget, plan, planned, transfer};
use serde_json::json;

fn with_plan(changes: Value) -> Budget {
    let mut p = plan();
    for (k, v) in changes.as_object().unwrap() {
        if v.is_null() { p.as_object_mut().unwrap().remove(k); } else { p[k] = v.clone(); }
    }
    planned(p)
}

fn timeline(b: &Budget, as_of: &str) -> Timeline {
    for_loan(b, "car", as_of).unwrap()
}

fn alloc(t: &mut Transaction, due: &str, amount: i64) {
    t.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment","dueDate":due,"amount":amount}]));
}

#[test]
fn the_12000_table_at_6_percent_with_a_350_minimum() {
    // Required: 38 payments ending February 20, 2030.
    let b = with_plan(json!({"mode": "required", "acceptedMonthly": 35000}));
    let e = timeline(&b, "2027-01-01").estimate(0).unwrap();
    assert_eq!((e.regular_monthly, e.first_due_date.as_str(), e.first_remaining), (35000, "2027-01-20", 35000));
    assert_eq!((e.payments_left, e.payoff_date.as_str(), e.last_amount, e.remaining_interest), (38, "2030-02-20", 24675, 119675));
    // 100 more each month: 29 payments.
    let e = timeline(&with_plan(json!({})), "2027-01-01").estimate(0).unwrap();
    assert_eq!((e.payments_left, e.payoff_date.as_str(), e.last_amount, e.remaining_interest), (29, "2029-05-20", 31147, 91147));
    // By December 20, 2028: 24 payments of the least whole-cent amount.
    let deadline = with_plan(json!({"mode": "deadline", "payoffBy": "2028-12-20"}));
    let e = timeline(&deadline, "2027-01-01").estimate(0).unwrap();
    assert_eq!((e.regular_monthly, e.payments_left, e.payoff_date.as_str(), e.last_amount, e.remaining_interest),
        (53185, 24, "2028-12-20", 53182, 76437));
    // A 2035 deadline is already met by the 350 minimum: the solver's 144.07 is floored.
    let late = with_plan(json!({"mode": "deadline", "payoffBy": "2035-12-20"}));
    let e = timeline(&late, "2027-01-01").estimate(0).unwrap();
    assert_eq!((e.solved_monthly, e.regular_monthly, e.payments_left), (Some(14407), 35000, 38));
    // No payment can meet a deadline that passed.
    let mut past = timeline(&deadline, "2027-01-01");
    past.plan.payoff_by = Some("2027-01-19".into());
    assert_eq!(past.estimate(0).unwrap_err(), Unavailable::Infeasible);
}

fn february(explicit: bool, both: bool) -> Budget {
    let mut b = with_plan(json!({}));
    let mut first = transfer("feb-02", "2027-02-02", 45000);
    if explicit {
        alloc(&mut first, "2027-01-20", 45000);
    }
    b.transactions.push(first);
    if both {
        b.transactions.push(transfer("feb-20", "2027-02-20", 45000));
    }
    b
}

#[test]
fn two_450_february_transfers_by_default_and_with_an_explicit_january_match() {
    // January's 350 was missed and its unscheduled 100 extra expired.
    let default = timeline(&february(false, true), "2027-02-21");
    let jan = &default.installments[0];
    let feb = &default.installments[1];
    assert_eq!((jan.credited_required, jan.credited_extra, jan.charge_estimated), (35000, 0, 6000));
    assert_eq!((feb.credited_required, feb.credited_extra, feb.charge_estimated), (35000, 10000, 6000));
    assert_eq!(default.applied[1].principal, 10000);
    assert_eq!(default.owed(), 1_122_000, "$11,220.00");

    let explicit = timeline(&february(true, true), "2027-02-21");
    let (jan, feb) = (&explicit.installments[0], &explicit.installments[1]);
    assert_eq!((jan.credited_required, jan.credited_extra, jan.charge_estimated), (35000, 0, 6000));
    assert_eq!(explicit.applied[0].principal, 10000, "above January's minimum, after its month: principal");
    assert_eq!((feb.credited_required, feb.credited_extra, feb.charge_estimated), (35000, 10000, 5805));
    assert_eq!(explicit.owed(), 1_121_805, "$11,218.05");

    // After February 2 the next suggested amounts differ.
    assert_eq!(timeline(&february(false, false), "2027-02-02").suggested_payment(), 35000);
    assert_eq!(timeline(&february(true, false), "2027-02-02").suggested_payment(), 45000);
}

#[test]
fn todays_calendar_month_rule_still_applies_without_a_plan() {
    // The same two transfers through Record payment on a loan without a plan: one 60.00 charge
    // under the legacy ID, 11,160.00 owed, and no new record shapes.
    let mut b = car_budget();
    let terms = loan_records::loan_for(&b, "car").unwrap().record.unwrap().terms();
    for (id, date) in [("feb-02", "2027-02-02"), ("feb-20", "2027-02-20")] {
        loans::record_through(&mut b, &terms, "cash", 45000, date, id, "2027-02-28").unwrap();
    }
    let charges: Vec<_> = b.transactions.iter().filter(|t| crate::loan_charges::is_charge(t)).collect();
    assert_eq!(charges.len(), 1);
    assert_eq!((charges[0].id.as_str(), charges[0].amount), ("loan-interest:car:2027-02", -6000));
    assert_eq!(charges[0].extra.get("loanInterest"), Some(&json!(true)));
    assert!(charges[0].extra.get("loanCharge").is_none());
    assert!(crate::format::required(&b).reasons.is_empty(), "a planless loan stays at the old schema");
    assert_eq!(for_loan(&b, "car", "2027-02-28").unwrap_err(), Unavailable::NoPlan);
    let owed = -crate::engine::calculate(&b, "2027-02").unwrap().accounts.iter().find(|a| a.id == "car").unwrap().balance;
    assert_eq!(owed, 1_116_000);
}

fn schedule(b: &mut Budget, id: &str, anchor: &str, next: &str, amount: i64) {
    b.extra.insert("schedules".into(), json!([{
        "id": id, "nextDate": next, "anchorDate": anchor, "frequency": "monthly", "paused": false,
        "transaction": transfer("template", anchor, amount)
    }]));
}

fn fixture(id: &str, template: i64) -> Budget {
    let mut b = with_plan(json!({"linkedScheduleId": id, "firstScheduleDate": "2027-01-18"}));
    schedule(&mut b, id, "2027-01-18", "2027-01-18", template);
    let mut partial = transfer(&format!("partial-{id}"), "2027-01-17", 15000);
    partial.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment",
        "dueDate":"2027-01-20","amount":15000,"scheduleId":id,"scheduledDate":"2027-01-18","scheduledAmount":15000}]));
    b.transactions.push(partial);
    assert_eq!(loan_records::inspect(&b), vec![]);
    b
}

#[test]
fn partial_fixture_a_leaves_200_scheduled_and_an_independent_100_extra() {
    let b = fixture("car-transfer", 35000);
    let t = timeline(&b, "2027-01-17");
    let jan = &t.installments[0];
    let occ = jan.occurrence.as_ref().unwrap();
    assert_eq!((occ.scheduled_date.as_str(), occ.covered, occ.remaining), ("2027-01-18", 15000, 20000));
    assert_eq!((jan.required_remaining(), jan.extra_remaining(), jan.status), (20000, 10000, Status::Partial));
    assert_eq!(t.suggested_payment(), 30000);
    // Across January 31: the unscheduled extra expired; the 200 minimum is still scheduled.
    let t = timeline(&b, "2027-02-01");
    let jan = &t.installments[0];
    assert_eq!((jan.occurrence.as_ref().unwrap().remaining, jan.required_remaining(), jan.overdue), (20000, 20000, true));
    assert_eq!(t.suggested_payment(), 20000);
    // The residual under the canonical ID with its scheduled credit settles the installment.
    let mut entered = b.clone();
    let mut residual = transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 20000);
    residual.extra.insert("scheduleId".into(), json!("car-transfer"));
    residual.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    residual.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment",
        "dueDate":"2027-01-20","amount":20000,"scheduleId":"car-transfer","scheduledDate":"2027-01-18","scheduledAmount":20000}]));
    entered.transactions.push(residual);
    let t = timeline(&entered, "2027-01-18");
    let jan = &t.installments[0];
    assert_eq!((jan.status, jan.occurrence.as_ref().unwrap().remaining, jan.charge_estimated), (Status::Covered, 0, 6000));
    assert_eq!(t.reviews, vec![]);
}

#[test]
fn partial_fixture_b_keeps_the_scheduled_extra_in_the_occurrence_across_month_end() {
    let b = fixture("car-full", 45000);
    let t = timeline(&b, "2027-01-17");
    let jan = &t.installments[0];
    assert_eq!((jan.occurrence.as_ref().unwrap().remaining, jan.required_remaining(), jan.extra_remaining()), (30000, 20000, 10000));
    // After January 31 the lender is owed only the 200 minimum; the 300 occurrence stays.
    let t = timeline(&b, "2027-02-01");
    let jan = &t.installments[0];
    assert_eq!((jan.occurrence.as_ref().unwrap().remaining, jan.required_remaining()), (30000, 20000));
    // Kept after month end, the 300 residual consumes the occurrence: its last 100 is principal
    // and the late extra is reviewed.
    let mut late = b.clone();
    let mut residual = transfer("scheduled:car-full:2027-01-18", "2027-02-02", 30000);
    residual.extra.insert("scheduleId".into(), json!("car-full"));
    residual.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    residual.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment",
        "dueDate":"2027-01-20","amount":30000,"scheduleId":"car-full","scheduledDate":"2027-01-18","scheduledAmount":30000}]));
    late.transactions.push(residual);
    let t = timeline(&late, "2027-02-02");
    assert_eq!((t.installments[0].required_remaining(), t.applied[1].principal), (0, 10000));
    assert!(matches!(t.reviews[0], Review::LateScheduledExtra { .. }));
    assert_eq!(t.installments[0].occurrence.as_ref().unwrap().remaining, 0);
}

#[test]
fn a_december_30_occurrence_pays_a_january_1_installment_only_when_paired() {
    let mut b = with_plan(json!({"firstDueDate": "2027-01-01", "dueDay": 1, "acceptedMonthly": 35000,
        "linkedScheduleId": "pay", "firstScheduleDate": "2026-12-30"}));
    schedule(&mut b, "pay", "2026-12-30", "2027-01-30", 35000);
    let mut paired = transfer("scheduled:pay:2026-12-30", "2026-12-30", 35000);
    paired.extra.insert("scheduleId".into(), json!("pay"));
    paired.extra.insert("scheduledDate".into(), json!("2026-12-30"));
    b.transactions.push(paired);
    b.transactions.push(transfer("unmarked", "2026-12-31", 10000));
    let t = timeline(&b, "2027-01-01");
    let jan = &t.installments[0];
    assert_eq!((jan.credited_required, jan.status, jan.overdue), (35000, Status::Covered, false));
    assert_eq!(t.applied[1].principal, 10000, "a December 31 payment never prepays January");
    assert_eq!(t.reviews, vec![]);
    // The pairing is by index from each anchor: January 30 pays February 1.
    assert_eq!(jan.occurrence.as_ref().unwrap().scheduled_date, "2026-12-30");
    assert_eq!(t.installments.len(), 2, "through the as-of month and the next installment");
    let feb = timeline(&b, "2027-02-01");
    assert_eq!(feb.installments[1].occurrence.as_ref().unwrap().scheduled_date, "2027-01-30");
    // Without the pairing a December payment two days early is asked about, never applied.
    let mut unpaired = b.clone();
    unpaired.transactions[0].extra.remove("scheduleId");
    let t = timeline(&unpaired, "2027-01-01");
    assert_eq!((t.installments[0].credited_required, t.installments[0].status), (0, Status::Review));
}

#[test]
fn an_unmarked_payment_seven_days_early_is_asked_about_and_eight_days_is_principal() {
    for (date, asked) in [("2027-01-25", true), ("2027-01-24", false), ("2027-01-30", true)] {
        let mut b = with_plan(json!({"firstDueDate": "2027-01-01", "dueDay": 1, "acceptedMonthly": 35000}));
        b.transactions.push(transfer("jan", "2027-01-01", 35000));
        b.transactions.push(transfer("early", date, 35000));
        let t = timeline(&b, "2027-01-31");
        assert_eq!(t.installments[0].status, Status::Covered);
        assert_eq!(t.applied[1].principal, 35000, "{date}: never applied without a choice");
        let feb = t.installments.get(1).map(|i| i.status);
        let reviewed = t.reviews.iter().any(|r| matches!(r, Review::NextInstallment { due_date, .. } if due_date == "2027-02-01"));
        assert_eq!(reviewed, asked, "{date}");
        if asked { assert_eq!(feb, Some(Status::Review)); }
    }
    // A manual January 18 payment covers a January 20 minimum.
    let mut b = with_plan(json!({"acceptedMonthly": 35000}));
    b.transactions.push(transfer("jan-18", "2027-01-18", 35000));
    assert_eq!(timeline(&b, "2027-01-20").installments[0].status, Status::Covered);
}

#[test]
fn month_end_due_days_keep_their_day_and_zero_interest_amortizes_evenly() {
    let b = with_plan(json!({"firstDueDate": "2027-01-31", "dueDay": 31}));
    let t = timeline(&b, "2027-03-31");
    let dates: Vec<_> = t.installments.iter().map(|i| i.due_date.as_str()).collect();
    assert_eq!(dates, ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"]);
    let leap = with_plan(json!({"firstDueDate": "2028-01-29", "dueDay": 29, "effectiveMonth": "2028-01"}));
    let t = timeline(&leap, "2028-03-01");
    assert_eq!(t.installments[1].due_date, "2028-02-29");
    let mut zero = with_plan(json!({"mode": "required", "acceptedMonthly": 35000}));
    zero.extra.get_mut("loans").unwrap()[0]["annualRateBasisPoints"] = json!(0);
    let e = timeline(&zero, "2027-01-01").estimate(0).unwrap();
    assert_eq!((e.payments_left, e.last_amount, e.remaining_interest, e.payoff_date.as_str()), (35, 10000, 0, "2029-11-20"));
}

#[test]
fn a_partly_paid_first_installment_projects_its_remainder_then_the_regular_amount() {
    let mut b = with_plan(json!({}));
    let mut partial = transfer("p", "2027-01-17", 15000);
    alloc(&mut partial, "2027-01-20", 15000);
    b.transactions.push(partial);
    let t = timeline(&b, "2027-01-17");
    let (e, projection) = t.project(45000, 0).unwrap();
    assert_eq!((e.first_due_date.as_str(), e.first_remaining, projection.schedule[1].payment), ("2027-01-20", 30000, 45000));
    // The period was charged on the 12,000 before the partial, once.
    assert_eq!((t.installments[0].charge_estimated, projection.schedule[0].interest), (6000, 0));
}

fn cleared(mut t: Transaction) -> Transaction {
    t.status = Cleared::Cleared;
    t.transfer_status = Some(Cleared::Cleared);
    t
}

#[test]
fn two_fresh_starts_keep_identical_due_and_charge_facts() {
    let mut b = with_plan(json!({}));
    let mut jan = cleared(transfer("jan", "2027-01-18", 45000));
    alloc(&mut jan, "2027-01-20", 45000);
    let mut charge = cleared(transfer(&crate::loan_charges::charge_id("car", "2027-01-20", ChargeComponent::Interest), "2027-01-20", 6000));
    charge.account_id = "car".into();
    charge.transfer_account_id = None;
    charge.transfer_status = None;
    charge.splits = vec![Split { category_id: None, amount: -6000, extra: Default::default() }];
    charge.extra.insert("loanInterest".into(), json!(true));
    charge.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"generated","interest":6000}));
    // Charges are saved with the payments that bring them (wave 2's generator): the February one too.
    let mut feb_charge = charge.clone();
    feb_charge.id = crate::loan_charges::charge_id("car", "2027-02-20", ChargeComponent::Interest);
    feb_charge.date = "2027-02-18".into();
    feb_charge.amount = -5835;
    feb_charge.splits[0].amount = -5835;
    feb_charge.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-02-20","source":"generated","interest":5835}));
    let mut legacy = charge.clone();
    legacy.id = "loan-interest:car:2026-12".into();
    legacy.date = "2027-01-02".into();
    legacy.extra.remove("loanCharge");
    b.transactions.extend([jan, charge, feb_charge, legacy, cleared(transfer("feb", "2027-02-18", 45000)), transfer("mar", "2027-03-18", 45000)]);
    assert_eq!(loan_records::inspect(&b), vec![]);
    let facts = |b: &Budget| {
        let t = timeline(b, "2027-03-20");
        let index = ChargeIndex::new(b);
        (t.installments.iter().map(|i| (i.due_date.clone(), i.credited_required, i.credited_extra, i.charge_posted)).collect::<Vec<_>>(),
         t.owed(), index.month_covered("car", "2026-12"), index.due_charged("car", "2027-01-20"))
    };
    let before = facts(&b);
    let once = crate::fresh_start::create(&b, "Once", "2027-01-31").unwrap();
    assert!(once.transactions.iter().all(|t| t.date.as_str() > "2027-01-31"));
    assert_eq!(facts(&once), before);
    let twice = crate::fresh_start::create(&once, "Twice", "2027-02-28").unwrap();
    assert_eq!(facts(&twice), before);
    let history = &twice.extra["freshStartHistory"];
    assert_eq!(history["loanInterestMonths"], json!({"car": ["2026-12"]}), "the ID's month, not the posting date's");
    assert_eq!(history["loanPeriods"], json!([
        {"version":1,"loanAccountId":"car","dueDate":"2027-01-20","paid":45000,"interest":6000,"fees":0,"escrow":0,"unclassified":0},
        {"version":1,"loanAccountId":"car","dueDate":"2027-02-20","paid":45000,"interest":5835,"fees":0,"escrow":0,"unclassified":0},
    ]));
    // Unknown history keys and older fields survive both.
    let mut marked = b.clone();
    marked.extra.insert("freshStartHistory".into(), json!({"bankImportIds": ["bank:1"], "loanInterestMonths": {"boat": ["2026-01"]}, "futureKey": {"kept": 1}}));
    let twice = crate::fresh_start::create(&crate::fresh_start::create(&marked, "1", "2027-01-31").unwrap(), "2", "2027-02-28").unwrap();
    let history = &twice.extra["freshStartHistory"];
    assert_eq!((history["futureKey"].clone(), history["bankImportIds"].clone()), (json!({"kept": 1}), json!(["bank:1"])));
    assert_eq!(history["loanInterestMonths"], json!({"boat": ["2026-01"], "car": ["2026-12"]}));
}

#[test]
fn a_damaged_or_newer_plan_gives_a_reason_not_an_estimate() {
    let mut b = with_plan(json!({}));
    b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["version"] = json!(2);
    assert_eq!(for_loan(&b, "car", "2027-01-01").unwrap_err(), Unavailable::NewerVersion);
    let mut b = with_plan(json!({}));
    b.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(-1);
    assert_eq!(for_loan(&b, "car", "2027-01-01").unwrap_err(), Unavailable::NeedsRepair);
    assert_eq!(for_loan(&b, "nothing", "2027-01-01").unwrap_err(), Unavailable::NoLoan);
}

#[test]
fn a_gross_transfer_and_a_confirmed_principal_and_interest_split_leave_the_same_amount_owed() {
    // Gross: 450 to the loan, January's 60 interest estimated on 12,000.
    let mut gross = with_plan(json!({}));
    gross.transactions.push(transfer("gross", "2027-01-20", 45000));
    let g = timeline(&gross, "2027-01-20");
    // Split: 390 to the loan and a confirmed 60 interest expense linked to it.
    let mut split = with_plan(json!({}));
    let mut t = transfer("split", "2027-01-20", 45000);
    t.transfer_account_id = None;
    t.transfer_status = None;
    t.splits = vec![
        Split { category_id: Some("auto".into()), amount: -39000, extra: json!({
            "transferAccountId": "car", "transferStatus": "uncleared", "legId": "lg-pay",
            "loanAllocations": [{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":45000,"costLegIds":["lg-int"]}]
        }).as_object().unwrap().clone().into() },
        Split { category_id: Some("auto".into()), amount: -6000, extra: json!({
            "legId": "lg-int", "loanCharge": {"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"sibling","interest":6000}
        }).as_object().unwrap().clone().into() },
    ];
    split.transactions.push(t);
    assert_eq!(loan_records::inspect(&split), vec![]);
    let s = timeline(&split, "2027-01-20");
    assert_eq!((g.owed(), s.owed()), (1_161_000, 1_161_000), "$11,610 owed either way");
    assert_eq!((g.installments[0].charge_estimated, g.installments[0].charge_posted), (6000, 0));
    assert_eq!((s.installments[0].charge_estimated, s.installments[0].charge_posted), (0, 6000), "no second interest");
    assert_eq!((s.installments[0].credited_required, s.installments[0].credited_extra), (35000, 10000), "450 credited");
}
