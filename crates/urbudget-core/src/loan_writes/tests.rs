use super::*;
use crate::commands::{apply as run_method, read};
use crate::loan_records::tests::{car_budget, plan, planned, transfer};
use crate::test_support::run_step;
use serde_json::json;

// ---------- The shared fixture ----------

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../../shared/fixtures/loan-writes.json")).unwrap()
}

fn merge(target: &mut Value, changes: &Value) {
    for (k, v) in changes.as_object().unwrap() {
        if v.is_null() {
            target.as_object_mut().unwrap().remove(k);
        } else {
            target[k] = v.clone();
        }
    }
}

fn case_budget(f: &Value, case: &Value) -> Budget {
    let mut raw = f["budget"].clone();
    if let Some(loan) = case.get("loan") {
        merge(&mut raw["loans"][0], loan);
    }
    if let Some(plan) = case.get("plan") {
        merge(&mut raw["loans"][0]["payoffPlan"], plan);
    }
    if let Some(ids) = case["schedules"].as_array() {
        raw["schedules"] = Value::Array(ids.iter().map(|id| f["schedules"][id.as_str().unwrap()].clone()).collect());
    }
    if let Some(list) = case["transactions"].as_array() {
        raw["transactions"].as_array_mut().unwrap().extend(list.iter().cloned());
    }
    serde_json::from_value(raw).unwrap()
}

/// Every saved charge component of `loan`: (due date, component, amount, source, posted, row ID).
fn charges(b: &Budget, loan: &str) -> Vec<Value> {
    let mut out = vec![];
    for fact in ChargeIndex::new(b).for_loan(loan) {
        let (loan_charges::ChargePeriod::Due(due), Some(ch)) = (&fact.period, &fact.charge) else { continue };
        for c in ChargeComponent::ALL.into_iter().filter(|c| ch.component(*c) > 0) {
            out.push(json!({"dueDate": due, "component": c, "amount": ch.component(c), "source": ch.source,
                "date": fact.posted, "id": fact.transaction_id}));
        }
    }
    out.sort_by_key(|v| (v["dueDate"].as_str().unwrap().to_owned(),
        ChargeComponent::ALL.iter().position(|c| json!(c) == v["component"]).unwrap()));
    out
}

fn check_case(f: &Value, case: &Value) {
    let name = case["name"].as_str().unwrap();
    let mut b = case_budget(f, case);
    assert_eq!(records::inspect(&b), vec![], "{name}: the starting budget reads");
    for step in case["steps"].as_array().unwrap() {
        let method = step["method"].as_str().unwrap_or("a patch");
        let result = run_step(b.clone(), step);
        if step["fails"] == true {
            assert!(result.is_err(), "{name}: {method} should be refused");
            continue;
        }
        b = result.unwrap_or_else(|e| panic!("{name}: {method}: {e}"));
        assert_eq!(records::inspect(&b), vec![], "{name}: {method} left valid records");
    }
    let as_of = case["asOfDate"].as_str().unwrap();
    let t = loan_timeline::for_loan(&b, "car", as_of).unwrap();
    let e = &case["expect"];
    let int = |k: &str| e.get(k).map(|v| v.as_i64().unwrap());
    if let Some(v) = int("owed") {
        assert_eq!(t.balance, v, "{name}: owed");
    }
    if let Some(v) = int("estimatedCharges") {
        assert_eq!(t.estimated_charges, v, "{name}: estimated charges");
    }
    if let Some(v) = int("suggested") {
        assert_eq!(t.suggested_payment(), v, "{name}: suggested");
    }
    if let Some(v) = int("transactionCount") {
        assert_eq!(b.transactions.len() as i64, v, "{name}: transactions");
    }
    if let Some(want) = e.get("charges").and_then(Value::as_array) {
        let got = charges(&b, "car");
        assert_eq!(got.len(), want.len(), "{name}: charges {got:?}");
        for (g, w) in got.iter().zip(want) {
            for (k, v) in w.as_object().unwrap() {
                assert_eq!(&g[k], v, "{name}: charge {k} of {g}");
            }
            if g["source"] == "generated" {
                let c: ChargeComponent = serde_json::from_value(g["component"].clone()).unwrap();
                assert_eq!(g["id"], json!(loan_charges::charge_id("car", g["dueDate"].as_str().unwrap(), c)), "{name}: contract ID");
            }
        }
    }
    for w in e.get("installments").and_then(Value::as_array).into_iter().flatten() {
        let due = w["dueDate"].as_str().unwrap();
        let i = t.installments.iter().find(|i| i.due_date == due).unwrap_or_else(|| panic!("{name}: no installment {due}"));
        let got = json!({"dueDate": due, "requiredRemaining": i.required_remaining(), "extraRemaining": i.extra_remaining(),
            "waived": i.waived, "status": i.status});
        for (k, v) in w.as_object().unwrap() {
            assert_eq!(&got[k], v, "{name}: installment {due} {k}");
        }
    }
    for (id, fields) in e.get("transactions").and_then(Value::as_object).into_iter().flatten() {
        let row = b.transactions.iter().find(|t| &t.id == id).unwrap_or_else(|| panic!("{name}: no transaction {id}"));
        let got = serde_json::to_value(row).unwrap();
        for (k, v) in fields.as_object().unwrap() {
            assert_eq!(got.get(k).unwrap_or(&Value::Null), v, "{name}: {id}.{k}");
        }
    }
    for (id, fields) in e.get("schedules").and_then(Value::as_object).into_iter().flatten() {
        let s = schedules::read(&b).unwrap().into_iter().find(|s| &s.id == id).unwrap_or_else(|| panic!("{name}: no schedule {id}"));
        let got = json!({"nextDate": s.next_date, "amount": s.transaction.amount, "paused": s.paused});
        for (k, v) in fields.as_object().unwrap() {
            assert_eq!(&got[k], v, "{name}: schedule {id}.{k}");
        }
    }
    if let Some(want) = e.get("reviews") {
        assert_eq!(&json!(t.reviews), want, "{name}: reviews");
    }
    if let Some(want) = e.get("repairs") {
        assert_eq!(&json!(t.repairs), want, "{name}: repairs");
    }
}

#[test]
fn every_shared_fixture_case_gives_its_exact_cents() {
    let f = fixture();
    let cases = f["cases"].as_array().unwrap();
    assert!(cases.len() >= 20);
    for case in cases {
        check_case(&f, case);
    }
}

// ---------- Helpers ----------

fn base(changes: Value) -> Budget {
    let mut p = plan();
    merge(&mut p, &changes);
    planned(p)
}

fn run(b: &Budget, method: &str, p: Value) -> Result<Budget, String> {
    run_method(b.clone(), method, &p).map(|o| o.budget)
}

fn pay(b: &Budget, id: &str, date: &str, amount: i64) -> Budget {
    run(b, "loanRecordPayment", json!({"id": id, "loanAccountId": "car", "fromAccountId": "cash", "amount": amount,
        "date": date, "asOfDate": date})).unwrap()
}

fn tl(b: &Budget, as_of: &str) -> Timeline {
    loan_timeline::for_loan(b, "car", as_of).unwrap()
}

fn with_schedule(b: &mut Budget, id: &str, amount: i64) {
    b.extra.insert("schedules".into(), json!([{
        "id": id, "nextDate": "2027-01-18", "anchorDate": "2027-01-18", "frequency": "monthly", "paused": false,
        "transaction": transfer("template", "2027-01-18", amount)
    }]));
}

fn linked(id: &str, amount: i64) -> Budget {
    let mut b = base(json!({"linkedScheduleId": id, "firstScheduleDate": "2027-01-18"}));
    with_schedule(&mut b, id, amount);
    assert_eq!(records::inspect(&b), vec![]);
    b
}

fn schedule(b: &Budget, id: &str) -> Schedule {
    schedules::read(b).unwrap().into_iter().find(|s| s.id == id).unwrap()
}

const JAN_INTEREST: &str = "loan-charge:e215511a324c5a4bdc4f3854a6af483c7db29b33f6e418f0e5552977a46d882b";

// ---------- L03 · payment identity ----------

#[test]
fn reordering_the_saved_rows_changes_nothing_and_a_retry_adds_nothing() {
    for explicit in [false, true] {
        let mut b = base(json!({}));
        let mut first = json!({"id": "feb-02", "loanAccountId": "car", "fromAccountId": "cash", "amount": 45000,
            "date": "2027-02-02", "asOfDate": "2027-02-02"});
        if explicit {
            first["match"] = json!("2027-01-20");
        }
        b = run(&b, "loanRecordPayment", first.clone()).unwrap();
        b = pay(&b, "feb-20", "2027-02-20", 45000);
        let owed = tl(&b, "2027-02-20").owed();
        assert_eq!(owed, if explicit { 1_121_805 } else { 1_122_000 });
        // The same rows in reverse order, and the charges inserted first.
        let mut reversed = b.clone();
        reversed.transactions.reverse();
        assert_eq!(tl(&reversed, "2027-02-20").owed(), owed);
        // A retry of the first payment is the same payment: nothing more is saved.
        let again = run(&b, "loanRecordPayment", first.clone()).unwrap();
        assert_eq!(again.transactions, b.transactions);
        // The same ID with different content is refused.
        first["amount"] = json!(44000);
        assert!(run(&b, "loanRecordPayment", first).is_err());
    }
}

#[test]
fn a_payment_matched_to_a_covered_installment_or_off_the_calendar_is_refused() {
    let b = pay(&base(json!({})), "jan", "2027-01-20", 45000);
    let to = |due: &str| json!({"id": "x", "loanAccountId": "car", "fromAccountId": "cash", "amount": 100, "date": "2027-01-21",
        "asOfDate": "2027-01-21", "match": due});
    assert!(run(&b, "loanRecordPayment", to("2027-01-20")).is_err(), "January is paid");
    assert!(run(&b, "loanRecordPayment", to("2027-01-21")).is_err(), "not a due date");
    assert!(run(&b, "loanRecordPayment", to("2027-02-20")).is_ok());
}

// ---------- L04 / L07 / X08 · gross and split ----------

#[test]
fn collapse_keeps_each_installments_costs_on_its_own_date() {
    let mut split = run(&base(json!({})), "loanRecordPayment", json!({
        "id": "pay", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20",
        "costs": [{"component": "interest", "amount": 6000}]
    })).unwrap();
    let row = split.transactions.iter_mut().find(|t| t.id == "pay").unwrap();
    let mut second = row.splits[1].clone();
    second.amount = -5000;
    second.extra.insert(keys::LEG_ID.into(), json!("lg-second"));
    second.extra.get_mut(keys::LOAN_CHARGE).unwrap()["dueDate"] = json!("2027-02-20");
    second.extra.get_mut(keys::LOAN_CHARGE).unwrap()["interest"] = json!(5000);
    let mut next = records::split_allocations(&row.splits[0])[0].clone();
    next.due_date = Some("2027-02-20".into());
    next.cost_leg_ids = vec!["lg-second".into()];
    row.splits[0].extra.get_mut(keys::LOAN_ALLOCATIONS).unwrap().as_array_mut().unwrap().push(json!(next));
    row.splits[0].amount -= 40000;
    row.amount -= 45000;
    row.splits.push(second);
    assert_eq!(records::inspect(&split), vec![]);
    let collapsed = run(&split, "loanReshapePayment", json!({
        "transactionId":"pay", "loanAccountId":"car", "shape":"collapse", "chargeId":"a".repeat(100)
    })).unwrap();
    let costs: BTreeMap<_, _> = collapsed.transactions.iter().filter_map(records::header_charge)
        .map(|c| (c.due_date, c.interest)).collect();
    assert_eq!(costs, BTreeMap::from([("2027-01-20".into(), 6000), ("2027-02-20".into(), 5000)]));
    assert_eq!(tl(&collapsed, "2027-02-20").owed(), tl(&split, "2027-02-20").owed());
}

#[test]
fn gross_and_split_payments_both_leave_11610_owed_and_keep_their_shape_through_reorder_and_label_edits() {
    let gross = pay(&base(json!({})), "pay", "2027-01-20", 45000);
    let split = run(&base(json!({})), "loanRecordPayment", json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20", "costs": [{"component": "interest", "amount": 6000}]})).unwrap();
    assert_eq!((tl(&gross, "2027-01-20").owed(), tl(&split, "2027-01-20").owed()), (1_161_000, 1_161_000));
    // Cash spent is 450 either way.
    let cash = |b: &Budget| b.transactions.iter().filter(|t| t.account_id == "cash").map(|t| t.amount).sum::<i64>();
    assert_eq!((cash(&gross), cash(&split)), (-45000, -45000));
    // The split's legs: a 390 transfer owning the allocation, a 60 expense owning its charge.
    let t = split.transactions.iter().find(|t| t.id == "pay").unwrap();
    assert_eq!((t.splits[0].amount, t.splits[1].amount), (-39000, -6000));
    let leg = records::leg_id(&t.splits[1]).unwrap().to_owned();
    assert_eq!(records::split_allocations(&t.splits[0])[0].cost_leg_ids, vec![leg]);
    // X08: reordering the lines and changing a label keeps every link.
    let mut edited = split.clone();
    let row = edited.transactions.iter_mut().find(|t| t.id == "pay").unwrap();
    row.splits.reverse();
    row.memo = "Car, January".into();
    assert_eq!(records::inspect(&edited), vec![]);
    let (a, e) = (tl(&split, "2027-01-20"), tl(&edited, "2027-01-20"));
    assert_eq!((e.owed(), e.installments[0].credited(), e.installments[0].charge_posted), (a.owed(), 45000, 6000));
    // L07: a header allocation and a leg allocation together are refused.
    let mut both = split.clone();
    let row = both.transactions.iter_mut().find(|t| t.id == "pay").unwrap();
    row.extra.insert(keys::LOAN_ALLOCATIONS.into(), json!([{"version":1,"loanAccountId":"car","kind":"principalOnly","amount":45000}]));
    assert!(records::validate_write(Some(&split), &both).is_err());
    // A legId alone raises no format floor; loan evidence does.
    let mut legs_only = car_budget();
    let mut plain = transfer("plain", "2027-01-05", 100);
    plain.splits[0].extra.insert(keys::LEG_ID.into(), json!("lg-only"));
    legs_only.transactions.push(plain);
    assert!(crate::format::required(&legs_only).reasons.is_empty());
    assert!(crate::format::required(&split).reasons.contains(&crate::format::Reason::LoanPayments));
}

#[test]
fn reshaping_moves_the_allocation_and_keeps_the_bank_evidence_and_the_consumed_occurrence() {
    let mut b = linked("car-transfer", 35000);
    b = run(&b, "loanRecordPayment", json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 15000,
        "date": "2027-01-17", "asOfDate": "2027-01-17", "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-18"}})).unwrap();
    b.transactions.iter_mut().find(|t| t.id == "pay").unwrap().extra.insert("bankImportIds".into(), json!(["bank-1"]));
    let split = run(&b, "loanReshapePayment", json!({"transactionId": "pay", "loanAccountId": "car", "shape": "split",
        "costs": [{"component": "interest", "amount": 6000}], "replaces": [JAN_INTEREST]})).unwrap();
    let t = split.transactions.iter().find(|t| t.id == "pay").unwrap();
    assert_eq!(t.extra.get("bankImportIds"), Some(&json!(["bank-1"])));
    let a = &records::split_allocations(&t.splits[0])[0];
    assert_eq!((a.amount, a.scheduled_amount, a.due_date.as_deref()), (15000, Some(15000), Some("2027-01-20")));
    assert_eq!(tl(&split, "2027-01-17").owed(), tl(&b, "2027-01-17").owed(), "the estimate became the expense");
    let o = tl(&split, "2027-01-17").installments[0].occurrence.clone().unwrap();
    assert_eq!(o.remaining, 20000);
    // The review section shows the evidence moving and the estimate leaving.
    let s = section(&b, &split).unwrap();
    assert!(s["transactions"].as_array().unwrap().iter().any(|x| x["transactionId"] == "pay"));
    assert!(s["transactions"].as_array().unwrap().iter().any(|x| x["transactionId"] == JAN_INTEREST && x["after"].is_null()));
    // Collapsing needs a fresh ID for the kept cost.
    assert!(run(&split, "loanReshapePayment", json!({"transactionId": "pay", "loanAccountId": "car", "shape": "collapse", "chargeId": "pay"})).is_err());
}

#[test]
fn splitting_out_interest_keeps_what_a_payment_covers_of_later_installments() {
    let mut b = pay(&base(json!({})), "first", "2027-01-20", 35000);
    b = pay(&b, "pay", "2027-03-20", 80000);
    b.transactions.iter_mut().find(|t| t.id == "pay").unwrap().extra.remove(keys::LOAN_ALLOCATIONS);
    let credited = |b: &Budget| tl(b, "2027-03-20").installments.iter().map(|i| i.credited()).collect::<Vec<_>>();
    let before = credited(&b);
    assert!(before.iter().filter(|n| **n > 0).count() > 2, "the payment covers more than one installment: {before:?}");
    let split = run(&b, "loanReshapePayment", json!({"transactionId": "pay", "loanAccountId": "car", "shape": "split",
        "costs": [{"component": "interest", "amount": 6000}]})).unwrap();
    assert_eq!(credited(&split), before);
    let t = split.transactions.iter().find(|t| t.id == "pay").unwrap();
    assert_eq!(records::split_allocations(&t.splits[0]).iter().map(|a| a.amount).sum::<i64>(), 80000);
}

#[test]
fn next_months_need_leaves_out_what_a_part_payment_already_covered() {
    let needed = |b: &Budget| crate::engine::calculate_at(b, "2027-02", "2027-01").unwrap().categories.into_iter()
        .find(|c| c.id == schedule(b, "car-transfer").transaction.splits[0].category_id.clone().unwrap()).unwrap();
    let whole = linked("car-transfer", 35000);
    let part = run(&whole, "loanRecordPayment", json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 15000,
        "date": "2027-01-17", "asOfDate": "2027-01-17", "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-18"}})).unwrap();
    let (a, b) = (needed(&whole), needed(&part));
    assert!(a.earlier_scheduled - b.earlier_scheduled <= 35000 && b.earlier_scheduled <= 20000, "{} then {}", a.earlier_scheduled, b.earlier_scheduled);
}

// ---------- X13 · partials, residuals and races ----------

#[test]
fn a_part_payment_against_a_posted_or_unlinked_occurrence_is_refused() {
    let b = linked("car-transfer", 35000);
    let part = |sid: &str, date: &str| json!({"id": "p", "loanAccountId": "car", "fromAccountId": "cash", "amount": 15000,
        "date": "2027-01-17", "asOfDate": "2027-01-17", "occurrence": {"scheduleId": sid, "scheduledDate": date}});
    assert!(run(&b, "loanRecordPayment", part("other", "2027-01-18")).is_err());
    assert!(run(&b, "loanRecordPayment", part("car-transfer", "2027-01-19")).is_err());
    let entered = run(&b, "applySchedules", json!({"through": "2027-01-18"})).unwrap();
    assert!(run(&entered, "loanRecordPayment", part("car-transfer", "2027-01-18")).is_err(), "nothing left of it");
}

#[test]
fn enter_now_posts_the_residual_and_a_skip_leaves_the_minimum_open() {
    let b = run(&linked("car-transfer", 35000), "loanRecordPayment", json!({"id": "p", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 15000, "date": "2027-01-17", "asOfDate": "2027-01-17",
        "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-18"}})).unwrap();
    // Enter now, dated today: the residual alone, under the occurrence's ID.
    let now = run(&b, "applySchedules", json!({"through": "2027-01-17", "selected": "car-transfer"})).unwrap();
    let row = now.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-01-18").unwrap();
    assert_eq!((row.amount, row.date.as_str()), (-20000, "2027-01-17"));
    assert_eq!(schedule(&now, "car-transfer").transaction.amount, -35000, "the next template is unchanged");
    // Skip: nothing posts and the 200 minimum stays open after January.
    let skipped = run(&b, "applySchedules", json!({"through": "2027-01-18", "skip": true})).unwrap();
    assert!(!skipped.transactions.iter().any(|t| t.id.starts_with("scheduled:")));
    let feb = tl(&skipped, "2027-02-01");
    assert_eq!((feb.installments[0].required_remaining(), feb.installments[0].overdue), (20000, true));
    // Reversing the part payment brings the full template back.
    let mut reversed = b.clone();
    reversed.transactions.retain(|t| t.id != "p");
    let full = run(&reversed, "applySchedules", json!({"through": "2027-01-18"})).unwrap();
    assert_eq!(full.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-01-18").unwrap().amount, -35000);
    // The reversal leaves its estimate unneeded: removable without a waiver.
    let t = tl(&reversed, "2027-01-17");
    assert_eq!(t.repairs, vec![Repair::UnneededCharge { due_date: "2027-01-20".into(), transaction_id: JAN_INTEREST.into() }]);
    let cleaned = run(&reversed, "loanRepairCharge", json!({"loanAccountId": "car", "dueDate": "2027-01-20", "action": "delete",
        "transactionId": JAN_INTEREST})).unwrap();
    assert!(tl(&cleaned, "2027-01-17").repairs.is_empty());
}

#[test]
fn a_residual_is_bounded_by_what_is_owed_and_a_paid_off_loan_pauses_its_schedule() {
    let mut b = linked("car-transfer", 35000);
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -40000;
    // 400 owed: the January occurrence enters 350, then February only what is left.
    let jan = run(&b, "applySchedules", json!({"through": "2027-01-18"})).unwrap();
    let owed = tl(&jan, "2027-01-18").owed();
    assert_eq!(owed, 40000 + 200 - 35000);
    let feb = run(&jan, "applySchedules", json!({"through": "2027-02-18"})).unwrap();
    let row = feb.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-02-18").unwrap();
    // The final residual includes February's 0.26 interest it brings: 52.00 + 0.26.
    assert_eq!(row.amount, -(owed + 26));
    assert_eq!(tl(&feb, "2027-02-18").balance, 0);
    // Nothing is owed: March posts nothing and the schedule pauses for payoff.
    let mar = run(&feb, "applySchedules", json!({"through": "2027-03-18"})).unwrap();
    assert!(!mar.transactions.iter().any(|t| t.id == "scheduled:car-transfer:2027-03-18"));
    let s = schedule(&mar, "car-transfer");
    assert_eq!((s.paused, records::pause_reason(&s)), (true, Some(PauseReason::Payoff)));
}

// ---------- X14 · due facts ----------

#[test]
fn a_missed_january_gives_the_same_arrears_and_800_800_900_due_through_february() {
    // What the engine says is due through February 28 (07 subtracts the 200 carried).
    let due = |b: &Budget| {
        let t = tl(b, "2027-02-01");
        let mut total = 0;
        for i in t.installments.iter().filter(|i| i.due_date.as_str() <= "2027-02-28") {
            let own = i.required_remaining() + if t.extra_live(i) { i.extra_remaining() } else { 0 };
            let scheduled = i.occurrence.as_ref().map_or(0, |o| o.remaining);
            total += own.max(scheduled);
        }
        (t.installments[0].required_remaining(), total)
    };
    let unscheduled = base(json!({}));
    let three_fifty = linked("car-transfer", 35000);
    let four_fifty = linked("car-full", 45000);
    assert_eq!(due(&unscheduled), (35000, 80000));
    assert_eq!(due(&three_fifty), (35000, 80000));
    assert_eq!(due(&four_fifty), (35000, 90000));
    // The still-open 450 occurrence counts once: January's occurrence, not January plus it.
    let t = tl(&four_fifty, "2027-02-01");
    assert_eq!(t.installments[0].occurrence.as_ref().unwrap().remaining, 45000);
    // Posting it late consumes it: the last 100 is principal and reviewed.
    let late = run(&four_fifty, "loanPostResidual", json!({"scheduleId": "car-full", "scheduledDate": "2027-01-18",
        "date": "2027-02-01", "asOfDate": "2027-02-01"})).unwrap();
    let t = tl(&late, "2027-02-01");
    assert_eq!((t.installments[0].required_remaining(), t.applied[0].principal), (0, 10000));
    assert!(matches!(t.reviews[0], loan_timeline::Review::LateScheduledExtra { .. }));
}

// ---------- L10 · lifecycle ----------

#[test]
fn closing_the_source_pauses_the_linked_schedule_and_reopening_leaves_it_for_review() {
    let b = linked("car-transfer", 35000);
    let impact = read(&b, "accountUpdatePreview", &json!({"id": "cash", "archived": true})).unwrap();
    assert_eq!(impact["loans"], json!([{"loanAccountId": "car", "role": "source", "scheduleId": "car-transfer",
        "schedule": "pause", "needsSource": true}]));
    let closed = run(&b, "accountUpdate", json!({"id": "cash", "archived": true})).unwrap();
    let s = schedule(&closed, "car-transfer");
    assert_eq!((s.paused, records::pause_reason(&s)), (true, Some(PauseReason::Closed)));
    // A paused schedule enters nothing.
    assert_eq!(run_method(closed.clone(), "applySchedules", &json!({"through": "2027-01-31"})).unwrap().count, Some(0));
    let reopened = run(&closed, "accountUpdate", json!({"id": "cash", "archived": false})).unwrap();
    let s = schedule(&reopened, "car-transfer");
    assert_eq!((s.paused, records::pause_reason(&s)), (true, Some(PauseReason::Review)), "never resumes on its own");
    let resumed = run(&reopened, "loanResume", json!({"scheduleId": "car-transfer", "asOfDate": "2027-01-10"})).unwrap();
    let s = schedule(&resumed, "car-transfer");
    assert_eq!((s.paused, records::pause_reason(&s)), (false, None));
    // A manual pause stays manual through a close and reopen.
    let manual = run(&b, "loanPause", json!({"scheduleId": "car-transfer", "reason": "manual"})).unwrap();
    let after = run(&run(&manual, "accountUpdate", json!({"id": "cash", "archived": true})).unwrap(), "accountUpdate", json!({"id": "cash", "archived": false})).unwrap();
    assert_eq!(records::pause_reason(&schedule(&after, "car-transfer")), Some(PauseReason::Manual));
    // An account without loans shows no loan effects.
    let none = read(&car_budget(), "accountUpdatePreview", &json!({"id": "cash", "archived": true})).unwrap();
    assert!(none.get("loans").is_none());
}

#[test]
fn resuming_after_missed_occurrences_needs_a_date_on_the_schedules_calendar() {
    let b = run(&linked("car-transfer", 35000), "loanPause", json!({"scheduleId": "car-transfer", "reason": "manual"})).unwrap();
    assert!(run(&b, "loanResume", json!({"scheduleId": "car-transfer", "asOfDate": "2027-03-01"})).is_err());
    assert!(run(&b, "loanResume", json!({"scheduleId": "car-transfer", "asOfDate": "2027-03-01", "nextDate": "2027-03-17"})).is_err());
    let resumed = run(&b, "loanResume", json!({"scheduleId": "car-transfer", "asOfDate": "2027-03-01", "nextDate": "2027-03-18"})).unwrap();
    assert_eq!(schedule(&resumed, "car-transfer").next_date.as_deref(), Some("2027-03-18"));
    // Only a schedule that pays a loan takes a loan pause reason.
    let mut other = linked("car-transfer", 35000);
    other.extra.insert("schedules".into(), json!([{"id": "rent", "nextDate": "2027-01-01", "anchorDate": "2027-01-01",
        "frequency": "monthly", "paused": false, "transaction": crate::test_support::purchase()}]));
    assert!(run(&other, "loanPause", json!({"scheduleId": "rent", "reason": "manual"})).is_err());
}

#[test]
fn confirm_paid_off_needs_a_zero_balance_and_pauses_the_linked_schedule() {
    let mut b = linked("car-transfer", 35000);
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -40000;
    let p = json!({"loanAccountId": "car", "asOfDate": "2027-01-20"});
    assert!(run(&b, "loanConfirmPayoff", p.clone()).is_err());
    let paid = pay(&b, "final", "2027-01-20", 40200);
    assert_eq!(tl(&paid, "2027-01-20").balance, 0);
    let done = run(&paid, "loanConfirmPayoff", p).unwrap();
    let s = schedule(&done, "car-transfer");
    assert_eq!((s.paused, records::pause_reason(&s), s.next_date.as_deref()), (true, Some(PauseReason::Payoff), Some("2027-01-18")));
    assert!(records::loan_for(&done, "car").unwrap().plan().is_some(), "the plan stays as history");
}

#[test]
fn a_damaged_loan_takes_no_typed_write_and_an_unsupported_record_blocks_all() {
    let mut b = base(json!({}));
    b.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(0);
    let p = json!({"id": "x", "loanAccountId": "car", "fromAccountId": "cash", "amount": 100, "date": "2027-01-20", "asOfDate": "2027-01-20"});
    assert_eq!(run(&b, "loanRecordPayment", p.clone()).unwrap_err(), "The payoff plan for Car loan is invalid.");
    let mut newer = base(json!({}));
    newer.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["version"] = json!(2);
    assert!(run(&newer, "loanRecordPayment", p).unwrap_err().contains("newer version"));
}

#[test]
fn a_loan_plan_joins_a_shared_category_only_with_the_confirmed_set_and_can_be_detached() {
    let b = base(json!({}));
    b.accounts.iter().find(|a| a.id == "car").unwrap();
    let mut b = b;
    b.accounts.push(Account { extra: Map::new(), id: "bike".into(), name: "Bike loan".into(), kind: AccountKind::Tracking,
        opening_balance: -300_000, archived: false });
    let terms = json!({"categoryId": "auto", "annualRateBasisPoints": 500, "monthlyPayment": 15000, "monthlyFees": 0});
    let mut bike_plan = plan();
    bike_plan["acceptedMonthly"] = json!(15000);
    bike_plan["mode"] = json!("required");
    let save = |funding: Value, plan: Value| json!({"accountId": "bike", "terms": terms, "plan": plan, "funding": funding});
    // Unconfirmed: the Auto target would gain a loan nobody saw.
    assert_eq!(run(&b, "loanSavePlan", save(json!([]), bike_plan.clone())).unwrap_err(),
        "The loans funded from Auto don't match the loans its target lists.");
    // A stale confirmation (only the bike) is refused too.
    assert!(run(&b, "loanSavePlan", save(json!([{"categoryId": "auto", "loanAccountIds": ["bike"]}]), bike_plan.clone())).is_err());
    let shared = run(&b, "loanSavePlan", save(json!([{"categoryId": "auto", "loanAccountIds": ["car", "bike"]}]), bike_plan.clone())).unwrap();
    let goal = &shared.categories.iter().find(|c| c.id == "auto").unwrap().extra["goal"];
    assert_eq!(goal["loanAccountIds"], json!(["bike", "car"]));
    // Detach the bike: its plan stops funding from Auto, with the confirmed remaining set.
    let mut detached_plan = bike_plan.clone();
    detached_plan["fundFromCategory"] = json!(false);
    let detached = run(&shared, "loanSavePlan", json!({"accountId": "bike", "plan": detached_plan,
        "funding": [{"categoryId": "auto", "loanAccountIds": ["car"]}]})).unwrap();
    assert_eq!(detached.categories.iter().find(|c| c.id == "auto").unwrap().extra["goal"]["loanAccountIds"], json!(["car"]));
    // A second plan can't link the car's schedule.
    let mut l = linked("car-transfer", 35000);
    l.accounts.push(Account { extra: Map::new(), id: "bike".into(), name: "Bike loan".into(), kind: AccountKind::Tracking,
        opening_balance: -300_000, archived: false });
    let mut second = bike_plan.clone();
    second["fundFromCategory"] = json!(false);
    second["linkedScheduleId"] = json!("car-transfer");
    second["firstScheduleDate"] = json!("2027-01-18");
    assert!(run(&l, "loanSavePlan", json!({"accountId": "bike", "terms": terms, "plan": second})).is_err());
}

#[test]
fn a_plan_saved_with_a_new_schedule_links_it_in_one_change_and_removing_the_plan_keeps_the_terms() {
    let mut b = car_budget();
    let saved = run(&b, "loanSavePlan", json!({"accountId": "car", "plan": plan(),
        "funding": [{"categoryId": "auto", "loanAccountIds": ["car"]}],
        "schedule": {"id": "car-transfer", "firstDate": "2027-01-18"}})).unwrap();
    let entry = records::loan_for(&saved, "car").unwrap();
    let p = entry.plan().unwrap();
    assert_eq!((p.linked_schedule_id.as_deref(), p.first_schedule_date.as_deref()), (Some("car-transfer"), Some("2027-01-18")));
    let s = schedule(&saved, "car-transfer");
    assert_eq!((s.transaction.amount, s.transaction.account_id.as_str(), s.frequency.as_str()), (-45000, "cash", "monthly"));
    assert!(crate::format::required(&saved).reasons.contains(&crate::format::Reason::LoanPlans));
    // Removing the plan needs its funding released too; the terms stay.
    assert!(run(&saved, "loanSavePlan", json!({"accountId": "car", "plan": null})).is_err());
    let removed = run(&saved, "loanSavePlan", json!({"accountId": "car", "plan": null,
        "funding": [{"categoryId": "auto", "loanAccountIds": []}]})).unwrap();
    assert!(removed.categories.iter().find(|c| c.id == "auto").unwrap().extra.get("goal").is_none());
    let entry = records::loan_for(&removed, "car").unwrap();
    assert_eq!((entry.plan().is_none(), entry.record.unwrap().monthly_payment), (true, 35000));
    // New terms in the same change; a plan below the new minimum is refused.
    b = saved;
    let raise = json!({"accountId": "car", "terms": {"categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 50000, "monthlyFees": 0}});
    assert!(run(&b, "loanSavePlan", raise).is_err());
}

#[test]
fn a_new_payment_source_moves_the_linked_transfer_and_removing_it_pauses_for_review() {
    let mut b = linked("car-transfer", 35000);
    b.accounts.push(Account { extra: Map::new(), id: "savings".into(), name: "Savings".into(), kind: AccountKind::Cash,
        opening_balance: 100_000, archived: false });
    let mut moved_plan = plan();
    moved_plan["linkedScheduleId"] = json!("car-transfer");
    moved_plan["firstScheduleDate"] = json!("2027-01-18");
    moved_plan["sourceAccountId"] = json!("savings");
    let moved = run(&b, "loanSavePlan", json!({"accountId": "car", "plan": moved_plan})).unwrap();
    assert_eq!(schedule(&moved, "car-transfer").transaction.account_id, "savings");
    let s = section(&b, &moved).unwrap();
    assert_eq!((s["schedules"][0]["before"]["accountId"].clone(), s["schedules"][0]["after"]["accountId"].clone()), (json!("cash"), json!("savings")));
    // The edit preview of the same step carries it, so the person sees it before saving.
    let review = crate::edit_review::preview(&b, &json!({"revision": 1, "steps": [{"method": "loanSavePlan",
        "params": {"accountId": "car", "plan": moved_plan}}]})).unwrap();
    assert_eq!(review.sections["loans"]["schedules"], s["schedules"]);
    let mut no_source = moved_plan.clone();
    no_source.as_object_mut().unwrap().remove("sourceAccountId");
    let removed = run(&moved, "loanSavePlan", json!({"accountId": "car", "plan": no_source})).unwrap();
    let s = schedule(&removed, "car-transfer");
    assert_eq!((s.transaction.account_id.as_str(), s.paused, records::pause_reason(&s)), ("savings", true, Some(PauseReason::Review)));
}

#[test]
fn an_import_of_the_same_payments_and_a_planless_loan_keep_their_rules() {
    // applyLoanPayments for a planned loan generates once; a retried schedule run adds nothing.
    let mut b = base(json!({}));
    b.transactions.push(transfer("imported", "2027-01-20", 45000));
    let once = run(&b, "applyLoanPayments", json!({"ids": ["imported"], "through": "2027-01-20"})).unwrap();
    assert_eq!(charges(&once, "car").len(), 1);
    assert_eq!(tl(&once, "2027-01-20").owed(), 1_161_000);
    // A planless loan records through the calendar-month rule: a legacy ID, no new records.
    let planless = run(&car_budget(), "loanRecordPayment", json!({"id": "p", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20"})).unwrap();
    assert!(planless.transactions.iter().any(|t| t.id == "loan-interest:car:2027-01"));
    assert!(crate::format::required(&planless).reasons.is_empty());
    assert!(run(&car_budget(), "loanRecordPayment", json!({"id": "p", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 45000, "date": "2027-01-20", "asOfDate": "2027-01-20", "match": "principal"})).is_err());
    // A future payment becomes a one-time schedule and posts no charge yet.
    let now = pay(&base(json!({})), "later", "2027-02-20", 45000);
    let ahead = json!({"id": "ahead", "loanAccountId": "car", "fromAccountId": "cash", "amount": 45000, "date": "2027-03-20", "asOfDate": "2027-02-20"});
    let future = run(&now, "loanRecordPayment", ahead.clone()).unwrap();
    assert!(!future.transactions.iter().any(|t| t.id == "ahead"));
    assert_eq!(charges(&future, "car"), charges(&now, "car"));
    assert_eq!(schedules::read(&future).unwrap().len(), 1);
    // Retried, it is already scheduled: nothing more.
    let again = run(&future, "loanRecordPayment", ahead).unwrap();
    assert_eq!(schedules::read(&again).unwrap().len(), 1);
}

// ---------- X21 · charges ----------

#[test]
fn two_components_on_one_date_use_their_own_ids_and_a_waiver_stops_one() {
    let mut b = base(json!({"monthlyEscrow": 1500}));
    b.extra.get_mut("loans").unwrap()[0]["monthlyFees"] = json!(2500);
    let waived = run(&b, "loanWaive", json!({"loanAccountId": "car", "id": "adj-fees", "dueDate": "2027-01-20",
        "component": "fees", "amount": 1000, "reason": "Lender waived the fee"})).unwrap();
    let paid = pay(&waived, "pay", "2027-01-20", 45000);
    let got: Vec<(String, i64)> = charges(&paid, "car").iter().map(|c| (c["component"].as_str().unwrap().to_owned(), c["amount"].as_i64().unwrap())).collect();
    assert_eq!(got, vec![("interest".into(), 6000), ("escrow".into(), 1500)]);
    // An adjustment ID already used for another fact is refused; the same fact is a retry.
    assert!(run(&waived, "loanWaive", json!({"loanAccountId": "car", "id": "adj-fees", "dueDate": "2027-01-20",
        "component": "fees", "amount": 1000, "reason": "Lender waived the fee"})).is_ok());
    assert!(run(&waived, "loanWaive", json!({"loanAccountId": "car", "id": "adj-fees", "dueDate": "2027-02-20",
        "component": "fees", "amount": 1000})).is_err());
    // A waiver for a date off the plan's calendar is refused.
    assert!(run(&b, "loanWaive", json!({"loanAccountId": "car", "id": "adj-x", "dueDate": "2027-01-21",
        "component": "installment", "amount": 100})).is_err());
}

#[test]
fn a_correction_keeps_the_estimates_key_and_two_writers_charges_are_both_kept_for_review() {
    let b = pay(&base(json!({})), "pay", "2027-01-20", 45000);
    let corrected = run(&b, "loanRepairCharge", json!({"loanAccountId": "car", "dueDate": "2027-01-20", "action": "correct",
        "transactionId": JAN_INTEREST, "amount": 6010})).unwrap();
    assert_eq!(charges(&corrected, "car")[0]["amount"], 6010);
    assert_eq!(corrected.transactions.iter().filter(|t| t.id == JAN_INTEREST).count(), 1);
    // Another writer's statement for the same component: both rows stay, one overlap repair.
    let mut both = b.clone();
    let mut stmt = charge_row("car", "2027-01-20", ChargeComponent::Interest, 6000, "2027-01-21", "2027-01-21T00:00:00.000Z");
    stmt.id = "stmt-jan".into();
    stmt.extra.insert(keys::LOAN_CHARGE.into(), json!({"version": 1, "loanAccountId": "car", "dueDate": "2027-01-20", "source": "statement", "interest": 6000}));
    both.transactions.push(stmt);
    let t = tl(&both, "2027-01-21");
    assert_eq!(t.repairs, vec![Repair::ChargeOverlap { due_date: "2027-01-20".into(), component: ChargeComponent::Interest,
        transaction_ids: vec![JAN_INTEREST.into(), "stmt-jan".into()] }]);
}

#[test]
fn fresh_start_history_counts_as_a_charge_and_suppresses_generation() {
    let mut b = base(json!({}));
    b.extra.insert("freshStartHistory".into(), json!({"loanPeriods": [{"version": 1, "loanAccountId": "car", "dueDate": "2027-01-20",
        "paid": 0, "interest": 6000}]}));
    let paid = pay(&b, "pay", "2027-01-20", 45000);
    assert!(charges(&paid, "car").is_empty());
    assert_eq!(tl(&paid, "2027-01-20").estimated_charges, 0);
}

// ---------- Review sections ----------

#[test]
fn the_edit_preview_carries_the_loan_section_in_its_key() {
    let b = pay(&base(json!({})), "jan", "2027-01-20", 30000);
    let steps = json!([{"method": "loanWaive", "params": {"loanAccountId": "car", "id": "adj-short", "dueDate": "2027-01-20",
        "component": "installment", "amount": 5000}}]);
    let review = crate::edit_review::preview(&b, &json!({"revision": 3, "steps": steps})).unwrap();
    let loans = &review.sections["loans"];
    assert_eq!(loans["adjustments"][0]["added"][0]["id"], "adj-short");
    assert!(loans["transactions"].as_array().unwrap().is_empty());
    // A change elsewhere has no loan section.
    let rename = crate::edit_review::preview(&b, &json!({"revision": 3, "patch": {"name": "Renamed"}})).unwrap();
    assert!(rename.sections.is_empty());
    // The key covers the section: the same edit over a budget without the payment differs.
    let other = crate::edit_review::preview(&base(json!({})), &json!({"revision": 3, "steps": steps})).unwrap();
    assert_ne!(other.preview_key, review.preview_key);
}

#[test]
fn every_typed_write_is_one_engine_method() {
    for m in METHODS {
        assert!(crate::commands::changes_budget(m), "{m}");
        assert!(run_method(base(json!({})), m, &json!({})).is_err(), "{m} refuses empty params");
    }
}

// ---------- Brief 06: the answers the payoff screens give ----------

/// X13's race: a $150 part against the January transfer, then the full $350 posting from another
/// device. Both stay; one competing-coverage repair.
fn raced() -> Budget {
    let b = run(&linked("car-transfer", 35000), "loanRecordPayment", json!({"id": "part", "loanAccountId": "car", "fromAccountId": "cash",
        "amount": 15000, "date": "2027-01-17", "asOfDate": "2027-01-17",
        "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-18"}})).unwrap();
    let mut raced = b.clone();
    let mut full = transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 35000);
    full.extra.insert("scheduleId".into(), json!("car-transfer"));
    full.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    raced.transactions.push(full);
    raced
}

#[test]
fn keeping_one_payment_for_a_raced_occurrence_strips_it_from_the_other_and_keeps_both_payments() {
    let b = raced();
    let t = tl(&b, "2027-01-19");
    assert_eq!(t.repairs, vec![Repair::CompetingCoverage { schedule_id: "car-transfer".into(), scheduled_date: "2027-01-18".into(),
        transaction_ids: vec!["part".into(), "scheduled:car-transfer:2027-01-18".into()] }]);
    let keep = |id: &str| run(&b, "loanKeepCoverage", json!({"loanAccountId": "car", "scheduleId": "car-transfer",
        "scheduledDate": "2027-01-18", "transactionId": id, "asOfDate": "2027-01-19"}));
    for id in ["part", "scheduled:car-transfer:2027-01-18"] {
        let kept = keep(id).unwrap();
        assert_eq!(records::inspect(&kept), vec![], "{id}: valid records");
        let after = tl(&kept, "2027-01-19");
        assert!(after.repairs.iter().all(|r| !matches!(r, Repair::CompetingCoverage { .. })), "{id}: {:?}", after.repairs);
        // Nothing moved: the same payments, the same balance, January covered the same way.
        assert_eq!(kept.transactions.len(), b.transactions.len(), "{id}");
        assert_eq!((after.balance, after.installments[0].required_remaining()), (t.balance, t.installments[0].required_remaining()), "{id}");
        assert_eq!(after.installments[0].occurrence.as_ref().unwrap().remaining, 0, "{id}: nothing to enter again");
        // A retry changes nothing.
        let again = run(&kept, "loanKeepCoverage", json!({"loanAccountId": "car", "scheduleId": "car-transfer",
            "scheduledDate": "2027-01-18", "transactionId": id, "asOfDate": "2027-01-19"})).unwrap();
        assert_eq!(again, kept, "{id}: retry");
    }
    // Only a payment in the competing set can be kept.
    assert!(keep("other").is_err());
}

#[test]
fn an_estimate_a_confirmed_statement_replaces_can_be_removed_without_a_waiver() {
    let b = pay(&base(json!({})), "pay", "2027-01-20", 45000);
    let delete = json!({"loanAccountId": "car", "dueDate": "2027-01-20", "action": "delete", "transactionId": JAN_INTEREST});
    // Still required: a replacement or a waiver first.
    assert!(run(&b, "loanRepairCharge", delete.clone()).is_err());
    let mut both = b.clone();
    let mut stmt = charge_row("car", "2027-01-20", ChargeComponent::Interest, 6000, "2027-01-21", "2027-01-21T00:00:00.000Z");
    stmt.id = "stmt-jan".into();
    stmt.extra.insert(keys::LOAN_CHARGE.into(), json!({"version": 1, "loanAccountId": "car", "dueDate": "2027-01-20", "source": "statement", "interest": 6000}));
    both.transactions.push(stmt);
    let kept = run(&both, "loanRepairCharge", delete.clone()).unwrap();
    assert!(tl(&kept, "2027-01-21").repairs.is_empty());
    assert!(kept.transactions.iter().any(|t| t.id == "stmt-jan"));
    // Waiving what a statement already covers would count it twice: refused.
    let mut waive = delete.clone();
    waive["waive"] = json!(true);
    waive["waiverId"] = json!("adj-twice");
    assert!(run(&both, "loanRepairCharge", waive).is_err());
}

/// A3-1 after the hold: once the person keeps the early payment as extra principal, automatic
/// entry posts February's transfer, which the question had held.
#[test]
fn a_held_occurrence_posts_once_its_question_is_answered_as_extra_principal() {
    let mut b = base(json!({"firstDueDate": "2027-01-01", "dueDay": 1, "mode": "required", "acceptedMonthly": 35000,
        "linkedScheduleId": "car-transfer", "firstScheduleDate": "2027-01-01"}));
    b.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": "2027-01-01", "anchorDate": "2027-01-01", "frequency": "monthly", "paused": false,
        "transaction": transfer("template", "2027-01-01", 35000)
    }]));
    let mut b = run(&b, "applySchedules", json!({"through": "2027-01-01"})).unwrap();
    b.transactions.push(transfer("early", "2027-01-30", 35000));
    let held = run(&b, "applySchedules", json!({"through": "2027-02-01"})).unwrap();
    assert!(!held.transactions.iter().any(|t| t.id == "scheduled:car-transfer:2027-02-01"));
    assert_eq!(schedule(&held, "car-transfer").next_date.as_deref(), Some("2027-02-01"), "it waits at February");
    let answered = run(&held, "loanRematch", json!({"transactionId": "early", "loanAccountId": "car", "match": "principal"})).unwrap();
    let entered = run(&answered, "applySchedules", json!({"through": "2027-02-01"})).unwrap();
    let row = entered.transactions.iter().find(|t| t.id == "scheduled:car-transfer:2027-02-01").expect("February entered");
    assert_eq!((row.amount, row.date.as_str()), (-35000, "2027-02-01"));
    // The person's own Enter is never held.
    let entered_now = run(&held, "applySchedules", json!({"through": "2027-02-01", "selected": "car-transfer"})).unwrap();
    assert!(entered_now.transactions.iter().any(|t| t.id == "scheduled:car-transfer:2027-02-01"));
}

/// A3-2 after the catch-up: the late 450 is entered on the day it's entered, and its review is
/// answered by the same choices as a typed late entry (loanRepairChoices' late extra).
#[test]
fn a_late_automatic_catch_up_is_answered_like_a_typed_late_entry() {
    let b = linked("car-full", 45000);
    let auto = run(&b, "applySchedules", json!({"through": "2027-02-05"})).unwrap();
    let row = auto.transactions.iter().find(|t| t.id == "scheduled:car-full:2027-01-18").unwrap();
    assert_eq!((row.amount, row.date.as_str()), (-45000, "2027-02-05"));
    let t = tl(&auto, "2027-02-05");
    assert_eq!(t.reviews, vec![loan_timeline::Review::LateScheduledExtra { transaction_id: row.id.clone(), due_date: "2027-01-20".into() }]);
    let choices = crate::loan_views::read(&auto, "loanRepairChoices", &json!({"loanAccountId": "car", "asOfDate": "2027-02-05"})).unwrap();
    let late = &choices["lateExtras"][0];
    assert_eq!(late["extra"], 10000);
    let w = &late["principal"];
    let kept = run(&auto, w["method"].as_str().unwrap(), w["params"].clone()).unwrap();
    assert_eq!(tl(&kept, "2027-02-05").reviews, vec![]);
    assert_eq!(tl(&kept, "2027-02-05").owed(), t.owed());
}

/// A payment that covers an installment before its linked transfer's date: the transfer isn't
/// missing yet, so Needs a look doesn't say it "hasn't been recorded" until its date comes (the
/// phones' loan form listed January's transfer in December). From that date it's asked about,
/// and automatic entry still holds it for the answer rather than paying the installment twice.
#[test]
fn a_linked_transfer_is_asked_about_only_from_its_date_and_held_for_the_answer_then() {
    let mut b = linked("car-transfer", 35000);
    b.transactions.push(transfer("early", "2027-01-10", 35000));
    let before = tl(&b, "2027-01-12");
    assert_eq!(before.reviews, vec![], "a transfer due on the 18th isn't missing on the 12th");
    assert_eq!((before.installments[0].required_remaining(), before.installments[0].status), (0, loan_timeline::Status::Covered));
    let open = loan_timeline::Review::OpenOccurrence {
        due_date: "2027-01-20".into(), schedule_id: "car-transfer".into(), scheduled_date: "2027-01-18".into(),
    };
    assert_eq!(tl(&b, "2027-01-18").reviews, vec![open.clone()]);
    assert_eq!(tl(&b, "2027-01-25").reviews, vec![open]);
    let entered = run(&b, "applySchedules", json!({"through": "2027-01-18"})).unwrap();
    assert!(!entered.transactions.iter().any(|t| t.id == "scheduled:car-transfer:2027-01-18"), "held for the question");
}

// ---------- Loan details, payments and the payment target (second simplification pass) ----------

fn category(id: &str, name: &str) -> Category {
    Category { extra: Map::new(), id: id.into(), name: name.into(), group: "Bills".into(), target: 0 }
}

fn auto(b: &Budget) -> &Category {
    b.categories.iter().find(|c| c.id == "auto").unwrap()
}

#[test]
fn save_plan_with_terms_only_keeps_plan_and_unknown_fields() {
    let mut b = base(json!({}));
    b.extra.get_mut("loans").unwrap()[0]["futureKey"] = json!({"kept": true});
    let terms = json!({"categoryId": "auto", "annualRateBasisPoints": 700, "monthlyPayment": 40000, "monthlyFees": 0,
        "rateHistory": [{"month": "2027-03", "annualRateMilliPercent": 6500, "note": "another app's"}]});
    let saved = run(&b, "loanSavePlan", json!({"accountId": "car", "terms": terms})).unwrap();
    let raw = &saved.extra["loans"][0];
    assert_eq!(raw["payoffPlan"], b.extra["loans"][0]["payoffPlan"]);
    assert_eq!(raw["futureKey"], json!({"kept": true}));
    assert_eq!((raw["monthlyPayment"].clone(), raw["annualRateBasisPoints"].clone()), (json!(40000), json!(700)));
    assert_eq!(raw["rateHistory"], json!([{"month": "2027-03", "annualRateMilliPercent": 6500}]), "a rate's unknown fields are dropped");
    assert_eq!(auto(&saved).extra["goal"], auto(&b).extra["goal"]);
}

#[test]
fn remove_terms_releases_a_funded_loan_from_its_target() {
    let b = base(json!({}));
    // The record taken away on its own, as the apps' patches did, was refused: the target would
    // list a loan with no plan.
    let mut alone = b.clone();
    alone.extra.insert("loans".into(), json!([]));
    let patch = crate::commands::Step::Patch { patch: crate::patch::Patch::diff(&b, &alone) };
    assert_eq!(crate::commands::apply_steps(b.clone(), vec![patch]).unwrap_err(),
        "The loans funded from Auto don't match the loans its target lists.");
    let removed = run(&b, "loanRemoveTerms", json!({"accountId": "car"})).unwrap();
    assert!(records::loan_for(&removed, "car").is_none());
    assert_eq!((auto(&removed).extra.get("goal"), auto(&removed).target), (None, 0), "a target left with no loan goes");
    assert_eq!(records::inspect(&removed), vec![]);
    // Confirmed sets must be the ones the change leaves.
    assert!(run(&b, "loanRemoveTerms", json!({"accountId": "car", "funding": [{"categoryId": "auto", "loanAccountIds": ["car"]}]})).is_err());
    assert_eq!(run(&b, "loanRemoveTerms", json!({"accountId": "car", "funding": [{"categoryId": "auto", "loanAccountIds": []}]})).unwrap(), removed);
    // A retry finds nothing to remove and changes nothing.
    assert_eq!(run(&removed, "loanRemoveTerms", json!({"accountId": "car"})).unwrap(), removed);
    // As before, payments that carry the plan's evidence keep the details from going.
    let paid = pay(&b, "p1", "2027-01-20", 45000);
    assert_eq!(run(&paid, "loanRemoveTerms", json!({"accountId": "car"})).unwrap_err(),
        "The transaction on 2027-01-20 has invalid loan payment details.");

    // A target shared with another loan keeps that one.
    let mut shared = b.clone();
    shared.accounts.push(Account { extra: Map::new(), id: "bike".into(), name: "Bike loan".into(), kind: AccountKind::Tracking,
        opening_balance: -300_000, archived: false });
    let mut bike_plan = plan();
    bike_plan["acceptedMonthly"] = json!(15000);
    bike_plan["mode"] = json!("required");
    shared.extra.get_mut("loans").unwrap().as_array_mut().unwrap().push(json!({"accountId": "bike", "categoryId": "auto",
        "annualRateBasisPoints": 500, "monthlyPayment": 15000, "monthlyFees": 0, "payoffPlan": bike_plan}));
    shared.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
        .insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["bike", "car"]}));
    assert_eq!(records::inspect(&shared), vec![]);
    let left = run(&shared, "loanRemoveTerms", json!({"accountId": "car"})).unwrap();
    assert_eq!(auto(&left).extra["goal"]["loanAccountIds"], json!(["bike"]));
    assert!(records::loan_for(&left, "bike").is_some());
}

#[test]
fn remove_terms_of_an_unfunded_loan() {
    let mut b = car_budget();
    b.transactions.push(transfer("dec-05", "2026-12-05", 35000));
    let removed = run(&b, "loanRemoveTerms", json!({"accountId": "car"})).unwrap();
    assert_eq!(removed.extra["loans"], json!([]));
    assert_eq!((removed.categories.clone(), removed.transactions.clone()), (b.categories.clone(), b.transactions.clone()),
        "its payments and categories stay");
    // With an account edit, as the account form saves it: one change.
    let steps: Vec<crate::commands::Step> = serde_json::from_value(json!([
        {"method": "accountUpdate", "params": {"id": "car", "name": "Car"}},
        {"method": "loanRemoveTerms", "params": {"accountId": "car"}},
    ])).unwrap();
    let both = crate::commands::apply_steps(b.clone(), steps).unwrap();
    assert_eq!((both.accounts.iter().find(|a| a.id == "car").unwrap().name.as_str(), both.extra["loans"].clone()), ("Car", json!([])));
    assert!(run(&b, "loanRemoveTerms", json!({"accountId": "car", "extra": 1})).is_err(), "unknown fields are refused");
}

#[test]
fn record_payment_relink_sets_category_only_without_plan_and_category() {
    let pay = |relink: bool| json!({"id": "p1", "loanAccountId": "car", "fromAccountId": "cash", "amount": 35000,
        "date": "2026-12-05", "asOfDate": "2026-12-05", "categoryId": "debt", "relink": relink});
    let mut b = car_budget();
    b.categories.push(category("debt", "Debt"));
    // A loan whose category is there keeps it.
    let kept = run(&b, "loanRecordPayment", pay(true)).unwrap();
    assert_eq!(kept.extra["loans"][0]["categoryId"], "auto");
    assert_eq!(kept.transactions.iter().find(|t| t.id == "p1").unwrap().splits[0].category_id.as_deref(), Some("debt"));
    // None chosen: only with `relink`, in the same change as the payment.
    let mut none = b.clone();
    none.extra.get_mut("loans").unwrap()[0]["categoryId"] = json!("");
    assert_eq!(run(&none, "loanRecordPayment", pay(false)).unwrap().extra["loans"][0]["categoryId"], "");
    let relinked = run(&none, "loanRecordPayment", pay(true)).unwrap();
    assert_eq!(relinked.extra["loans"][0]["categoryId"], "debt");
    assert!(relinked.transactions.iter().any(|t| t.id == "p1"));
    // One deleted since: the loan reads again with the payment's.
    let mut gone = b.clone();
    gone.extra.get_mut("loans").unwrap()[0]["categoryId"] = json!("deleted");
    assert!(run(&gone, "loanRecordPayment", pay(false)).is_err(), "a loan needing repair takes no payment");
    assert_eq!(run(&gone, "loanRecordPayment", pay(true)).unwrap().extra["loans"][0]["categoryId"], "debt");
    // A plan's category never moves.
    let mut planned = base(json!({}));
    planned.categories.push(category("debt", "Debt"));
    planned.extra.get_mut("loans").unwrap()[0]["categoryId"] = json!("");
    planned.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.remove("goal");
    let mut unfunded = plan();
    unfunded["fundFromCategory"] = json!(false);
    planned.extra.get_mut("loans").unwrap()[0]["payoffPlan"] = unfunded;
    let mut b = planned.clone();
    relink(&mut b, &serde_json::from_value(pay(true)).unwrap());
    assert_eq!(b, planned);
}

#[test]
fn payment_target_from_loan_terms_follows_start_rules() {
    let set = |b: &Budget| crate::workflows::apply(b.clone(),
        &json!({"type": "setTarget", "categoryId": "auto", "loanPayment": {"accountId": "car", "month": "2026-12"}}));
    let debt = |b: &Budget| auto(b).extra["goal"].clone();
    // None before: it starts in the month shown, without the changes an older app left.
    let mut b = car_budget();
    b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
        .insert("targetChanges".into(), json!([{"from": "2027-03", "target": 9000}]));
    let fresh = set(&b).unwrap();
    assert_eq!((auto(&fresh).target, debt(&fresh)), (35000, json!({"goal_creation_month": "2026-12-01", "goal_type": "DEBT",
        "goal_needs_whole_amount": null, "goal_target": 350000})));
    assert!(auto(&fresh).extra.get("targetChanges").is_none());
    // A plain amount stays without a start, and keeps its changes from later months.
    let mut plain = b.clone();
    plain.categories.iter_mut().find(|c| c.id == "auto").unwrap().target = 20000;
    let made = set(&plain).unwrap();
    assert_eq!(debt(&made), json!({"goal_type": "DEBT", "goal_needs_whole_amount": null, "goal_target": 350000}));
    assert_eq!(auto(&made).extra["targetChanges"], json!([{"from": "2027-03", "target": 9000}]));
    // Another kind keeps its start, and the fields another app keeps.
    let mut need = plain.clone();
    need.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.insert("goal".into(), json!({"goal_type": "NEED",
        "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_creation_month": "2026-06-01", "providerNote": "kept"}));
    assert_eq!(debt(&set(&need).unwrap()), json!({"goal_creation_month": "2026-06-01", "goal_type": "DEBT",
        "goal_needs_whole_amount": null, "goal_target": 350000, "providerNote": "kept"}));
    // A debt payment target keeps its goal, with the new amount.
    let mut owed = plain.clone();
    owed.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.insert("goal".into(), json!({"goal_type": "DEBT",
        "goal_target": 200000, "goal_creation_month": "2026-01-01", "goal_snoozed_at": "2026-12-03"}));
    assert_eq!(debt(&set(&owed).unwrap()), json!({"goal_type": "DEBT", "goal_target": 350000, "goal_creation_month": "2026-01-01",
        "goal_snoozed_at": "2026-12-03", "goal_needs_whole_amount": null}));
    // One change, which one Undo takes back.
    assert_eq!(crate::patch::Patch::diff(&b, &fresh).categories.unwrap().upsert.len(), 1);
}

#[test]
fn payment_target_refused_without_saved_payment() {
    let action = |account: &str, month: &str| json!({"type": "setTarget", "categoryId": "auto", "loanPayment": {"accountId": account, "month": month}});
    let b = car_budget();
    assert_eq!(crate::workflows::apply(b.clone(), &action("checking", "2026-12")).unwrap_err(), "Enter the loan's monthly payment as a positive amount.");
    assert_eq!(crate::workflows::apply(b.clone(), &action("car", "2026-13")).unwrap_err(), "Choose a valid month.");
    let mut damaged = b.clone();
    damaged.extra.get_mut("loans").unwrap()[0]["annualRateBasisPoints"] = json!("six");
    assert!(crate::workflows::apply(damaged, &action("car", "2026-12")).is_err(), "terms that don't read");
    // A linked goal's target is its plan's.
    assert_eq!(crate::workflows::apply(base(json!({})), &action("car", "2026-12")).unwrap_err(),
        "A loan's payoff plan sets this target. Change the plan instead.");
}

// ---------- Installments held for review (first shown in reviews/area3-loans.md) ----------

mod installments_held_for_review;
