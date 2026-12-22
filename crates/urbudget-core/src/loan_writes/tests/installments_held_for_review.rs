//! Loan installments held for review, matched, edited, deleted and paid off: a linked schedule
//! never posts again what a review holds, a matched payment's allocation stays equal to its cash,
//! and a paid-off loan's smaller last installment isn't overdue (first shown as A3-1 to A3-9 in
//! `docs/plans/2026-12-17-implementation/reviews/area3-loans.md`).
use super::*;
use crate::loan_timeline::Review;

/// A January 1 plan, 350 minimum only, with a linked monthly 350 schedule from January 1.
fn first_of_month(next: &str) -> Budget {
    let mut b = base(json!({"firstDueDate": "2027-01-01", "dueDay": 1, "mode": "required", "acceptedMonthly": 35000,
        "linkedScheduleId": "car-transfer", "firstScheduleDate": "2027-01-01"}));
    b.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": next, "anchorDate": "2027-01-01", "frequency": "monthly", "paused": false,
        "transaction": transfer("template", "2027-01-01", 35000)
    }]));
    assert_eq!(records::inspect(&b), vec![]);
    b
}

/// A3-1 (plan 9.5: "Pending review must not suppress a real payment or enable a second automatic
/// posting"; "Flag any related unentered schedule for review before a catch-up transfer"; X22).
/// An unmarked 350 arrives on January 30, two days before February 1, and is asked about. The
/// app opens on February 1 and enters what is due: the linked February occurrence must not post
/// a second 350 while that question is open.
#[test]
fn a_pending_next_installment_review_does_not_let_the_linked_schedule_post_again() {
    let b = run(&first_of_month("2027-01-01"), "applySchedules", json!({"through": "2027-01-01"})).unwrap();
    assert!(b.transactions.iter().any(|t| t.id == "scheduled:car-transfer:2027-01-01"), "January entered");
    // January 30: an unmarked payment, as an import or a register entry saves it.
    let mut b = b;
    b.transactions.push(transfer("early", "2027-01-30", 35000));
    let t = tl(&b, "2027-01-30");
    assert!(t.reviews.contains(&Review::NextInstallment { transaction_id: "early".into(), due_date: "2027-02-01".into() }),
        "precondition: the early payment is asked about, {:?}", t.reviews);
    // February 1: automatic entry of what is due (store::run_schedules → schedules::apply).
    let feb = run(&b, "applySchedules", json!({"through": "2027-02-01"})).unwrap();
    let second = feb.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-02-01");
    let paid: i64 = feb.transactions.iter().filter(|t| t.transfer_account_id.as_deref() == Some("car") && t.date.as_str() >= "2027-01-30")
        .map(|t| -t.amount).sum();
    assert!(second.is_none(),
        "the February occurrence was entered automatically for {:?} while the review was pending: {paid} paid toward one 35000 installment",
        second.map(|t| t.amount));
}

/// A3-2 (plan 9.7, "An overdue schedule for the full 450": "Mark that occurrence for review
/// before automatic late entry of the additional principal"; loan-records.md "Partials": "The
/// explicit 10000 remains scheduled pending review"; X13 "Late scheduled extras require review",
/// X14 "Review a late extra before posting").
/// The app isn't opened between January 17 and February 5. Automatic entry then posts January's
/// 450 occurrence backdated to January 18, so its 100 scheduled extra counts as January's and no
/// review is raised, while the same occurrence entered by `loanPostResidual` on February 1 is
/// reviewed.
#[test]
fn automatic_catch_up_holds_a_late_450_occurrence_for_review() {
    let b = linked("car-full", 45000);
    // The typed path: entered February 1, the last 100 is principal and reviewed.
    let typed = run(&b, "loanPostResidual", json!({"scheduleId": "car-full", "scheduledDate": "2027-01-18",
        "date": "2027-02-01", "asOfDate": "2027-02-01"})).unwrap();
    assert!(tl(&typed, "2027-02-05").reviews.iter().any(|r| matches!(r, Review::LateScheduledExtra { .. })));
    // The automatic path on February 5.
    let auto = run(&b, "applySchedules", json!({"through": "2027-02-05"})).unwrap();
    let row = auto.transactions.iter().find(|t| t.id == "scheduled:car-full:2027-01-18");
    let t = tl(&auto, "2027-02-05");
    let reviewed = t.reviews.iter().any(|r| matches!(r, Review::LateScheduledExtra { .. }));
    assert!(row.is_none() || reviewed,
        "entered automatically for {:?} dated {:?} with no review; January credited {} (extra {} of it)",
        row.map(|r| r.amount), row.map(|r| r.date.clone()), t.installments[0].credited(), t.installments[0].credited_extra);
}

/// A3-3 (loan-records.md "Ownership": "Reject … any disagreement with the saved cents"; "Apply
/// this validation in the shared Rust writer"). A payment matched to January (a header
/// allocation of 45000) is corrected in the register to 300. The save must refuse it or keep the
/// allocation equal to the cash; it saves the 45000 allocation on a 30000 transfer, and January
/// reads as paid in full.
#[test]
fn editing_a_matched_payments_amount_keeps_its_allocation_equal_to_the_cash() {
    let b = run(&base(json!({})), "loanRecordPayment", json!({"id": "jan", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20", "match": "2027-01-20"})).unwrap();
    let mut edited = b.transactions.iter().find(|t| t.id == "jan").unwrap().clone();
    assert!(edited.extra.contains_key(keys::LOAN_ALLOCATIONS), "precondition: an explicit match is saved");
    edited.amount = -30000;
    edited.splits[0].amount = -30000;
    let Ok(after) = run(&b, "saveTransaction", json!({"transaction": edited})) else { return };
    let issues: Vec<_> = records::inspect(&after).into_iter().map(|i| i.code).collect();
    let jan = tl(&after, "2027-01-20").installments[0].clone();
    assert!(issues.is_empty() && jan.credited() == 30000,
        "saved with issues {issues:?}; January credited {} from 30000 of cash, status {:?}", jan.credited(), jan.status);
}

/// A3-4 (plan 9.6 "Corrections and payoff": "Strip match and occurrence metadata from
/// duplicates"). **Duplicate** on a payment matched to January keeps its header
/// `loanAllocations`: the copy (moved to February, as a person reusing last month's payment does)
/// still pays January, and February stays open.
#[test]
fn a_duplicated_loan_payment_keeps_no_match() {
    let b = run(&base(json!({})), "loanRecordPayment", json!({"id": "jan", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20", "match": "2027-01-20"})).unwrap();
    let copied = crate::workflows::apply(b, &json!({"type": "bulk", "ids": ["jan"], "operation": "duplicate"})).unwrap();
    let mut copy = copied.transactions.iter().find(|t| t.id.starts_with("copy-")).unwrap().clone();
    let kept = copy.extra.get(keys::LOAN_ALLOCATIONS).cloned();
    copy.date = "2027-02-20".into();
    let moved = run(&copied, "saveTransaction", json!({"transaction": copy})).unwrap();
    let feb = tl(&moved, "2027-02-20").installments[1].clone();
    assert!(kept.is_none(), "the copy keeps the match {kept:?}; moved to February 20 it leaves February credited {} ({:?})",
        feb.credited(), feb.status);
}

/// A3-5 (plan 9.6 "For zero from reconciliation alone, offer Confirm paid off"; the summary's own
/// `owed` and `linked_occurrence`'s payoff test both include unsaved estimates). With 200 of
/// January's interest still estimated but unsaved (its row deleted in the register, a
/// `missingCharge` repair), **Confirm paid off** succeeds and pauses the schedule for payoff.
#[test]
fn confirm_paid_off_is_refused_while_an_estimated_charge_is_still_owed() {
    let mut b = linked("car-transfer", 35000);
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -40000;
    let paid = pay(&b, "final", "2027-01-20", 40000);
    assert_eq!(tl(&paid, "2027-01-20").balance, 200, "precondition: January's 2.00 interest was charged");
    let deleted = crate::workflows::apply(paid, &json!({"type": "bulk", "ids": [JAN_INTEREST], "operation": "delete"})).unwrap();
    let t = tl(&deleted, "2027-01-20");
    assert_eq!((t.balance, t.owed()), (0, 200), "precondition: the estimate is owed but not saved");
    let confirmed = run(&deleted, "loanConfirmPayoff", json!({"loanAccountId": "car", "asOfDate": "2027-01-20"}));
    assert!(confirmed.is_err(), "confirmed paid off with {} still owed by the engine's own reading", t.owed());
}

/// A3-6 (module doc of loan_writes.rs and reports/05-wave2.md: "Every write is idempotent on
/// retry: the same request again changes nothing"). A delete-with-waiver retried with the same
/// waiver ID is refused instead of changing nothing.
#[test]
fn a_retried_delete_with_waiver_changes_nothing() {
    let b = pay(&base(json!({})), "jan", "2027-01-20", 45000);
    let p = json!({"loanAccountId": "car", "dueDate": "2027-01-20", "action": "delete", "transactionId": JAN_INTEREST,
        "waive": true, "waiverId": "adj-review-a3"});
    let once = run(&b, "loanRepairCharge", p.clone()).unwrap();
    let again = run(&once, "loanRepairCharge", p);
    assert!(again.as_ref().is_ok_and(|a| a.transactions == once.transactions && a.extra == once.extra),
        "the retry was {:?}", again.err());
}

/// A3-7 (loan-records.md "Charges": a statement replaces only "the superseded estimate" of its
/// own period; `repair_charge` refuses a generated row for the asked period but not another's).
/// `useStatement` for February accepts January's generated estimate row as "the statement": the
/// row keeps January's contract ID but now holds a February statement charge, and **Add
/// estimate** can never restore January (its ID is taken).
#[test]
fn use_statement_refuses_another_periods_generated_estimate() {
    let b = pay(&base(json!({})), "jan", "2027-01-20", 45000);
    let b = pay(&b, "feb", "2027-02-20", 45000);
    let r = run(&b, "loanRepairCharge", json!({"loanAccountId": "car", "dueDate": "2027-02-20", "action": "useStatement",
        "transactionId": JAN_INTEREST, "interest": 6000}));
    let Ok(after) = r else { return };
    let row = after.transactions.iter().find(|t| t.id == JAN_INTEREST).unwrap();
    let re_added = run(&after, "loanRepairCharge", json!({"loanAccountId": "car", "dueDate": "2027-01-20", "action": "addEstimate"}));
    panic!("January's estimate {JAN_INTEREST} became {:?}; January's repairs {:?}; Add estimate for January then gives {} charge rows for it",
        row.extra.get(keys::LOAN_CHARGE), tl(&after, "2027-02-20").repairs,
        re_added.map(|a| charges(&a, "car").iter().filter(|c| c["dueDate"] == "2027-01-20").count()).unwrap_or(0));
}

/// A3-8 (plan 9.7/8.5: a pending scheduled payment is reserved and projected once; X22: "Only
/// the explicitly paired December occurrence credits January"). A January 1 installment paid by
/// its paired December 30 occurrence, seen on December 15 with nothing assigned: December asks
/// for the December 30 transfer (as another schedule) and January asks again for the January 1
/// minimum that transfer pays, beside the January 30 transfer. Two transfers of 350 are due in
/// the two months; 1,050 is asked for until December is funded.
#[test]
fn a_cross_month_paired_occurrence_is_asked_for_once() {
    let mut b = base(json!({"firstDueDate": "2027-01-01", "dueDay": 1, "mode": "required", "acceptedMonthly": 35000,
        "linkedScheduleId": "car-transfer", "firstScheduleDate": "2026-12-30"}));
    b.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": "2026-12-30", "anchorDate": "2026-12-30", "frequency": "monthly", "paused": false,
        "transaction": transfer("template", "2026-12-30", 35000)
    }]));
    b.categories.retain(|c| c.id != "food");
    b.assignments.clear();
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    assert_eq!(records::inspect(&b), vec![]);
    let row = |b: &Budget, month: &str| {
        let context = crate::calendar::CalculationContext::new(month, "2026-12-15").unwrap();
        crate::engine::calculate_in(b, month, &context).unwrap().categories.into_iter().find(|c| c.id == "auto").unwrap()
    };
    // Once December holds its 350, January's own request comes out right (its carry offsets it).
    let mut funded = b.clone();
    funded.assignments.push(crate::domain::Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "auto".into(), amount: 35000 });
    assert_eq!((row(&funded, "2026-12").needed, row(&funded, "2027-01").needed), (0, 35000));
    // Before it does, the December 30 transfer is asked for in both months.
    let (dec, jan) = (row(&b, "2026-12"), row(&b, "2027-01"));
    let e = jan.effective_target.as_ref().unwrap();
    assert_eq!(dec.needed + jan.needed, 70000,
        "December needs {}, January needs {} (required {}, other scheduled {})", dec.needed, jan.needed, e.required, e.other_scheduled);
}

/// A3-9 (plan 9.5: "Count installments, including the smaller last one"; plan 9.7 "A paid
/// minimum alone never produces a past-due lender warning"). A 400 loan paid off by its linked
/// schedule (350 in January, the 52.26 residual in February) owes nothing, yet its last
/// installment keeps the full 350 minimum: after February 20 it reads as overdue, and the shared
/// due list (`occurrences::read`, behind widgets and reservations) lists a missed loan bill.
/// (The quote's `suggestedPayment`/`firstOpen` on a paid-off loan is already assigned to 06
/// wave 2; this is the timeline's `overdue` and the due list.)
#[test]
fn a_paid_off_loans_smaller_last_installment_is_not_overdue_or_a_missed_bill() {
    let mut b = linked("car-transfer", 35000);
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -40000;
    let b = run(&b, "applySchedules", json!({"through": "2027-02-18"})).unwrap();
    let t = tl(&b, "2027-03-01");
    assert_eq!(t.owed(), 0, "precondition: paid off");
    let feb = &t.installments[1];
    let context = crate::calendar::CalculationContext::new("2027-03", "2027-03-01").unwrap();
    let due = crate::occurrences::read(&b, &context, "2027-03-31").unwrap();
    let missed: Vec<_> = due.arrears.iter().map(|a| (a.source, a.total)).collect();
    assert!(!feb.overdue && missed.is_empty(),
        "paid off, yet February ({} credited) is overdue: {}, required remaining {}; missed bills {missed:?}",
        feb.credited(), feb.overdue, feb.required_remaining());
}

/// A3-1, answered: the person answers **Pay next installment** (`loanRematch` to February 1).
/// February is paid and no review is left (an explicit allocation raises no `OpenOccurrence`),
/// and automatic entry on February 1 posts the still-unentered linked occurrence in full anyway.
#[test]
fn an_answered_next_installment_does_not_let_the_linked_schedule_post_again() {
    let mut b = run(&first_of_month("2027-01-01"), "applySchedules", json!({"through": "2027-01-01"})).unwrap();
    b.transactions.push(transfer("early", "2027-01-30", 35000));
    let answered = run(&b, "loanRematch", json!({"transactionId": "early", "loanAccountId": "car", "match": "2027-02-01"})).unwrap();
    let t = tl(&answered, "2027-01-31");
    assert_eq!(t.installments[1].required_remaining(), 0, "precondition: February is paid");
    let feb = run(&answered, "applySchedules", json!({"through": "2027-02-01"})).unwrap();
    let second = feb.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-02-01");
    assert!(second.is_none(), "February paid by the answered payment, then entered again for {:?}; reviews before entry {:?}",
        second.map(|t| t.amount), t.reviews);
}
