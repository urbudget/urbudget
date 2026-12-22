use super::*;
use crate::commands::{apply as run_method, read as read_method};
use crate::loan_records::tests::{car_budget, plan, planned, transfer};
use crate::domain::Category;
use crate::loan_records::keys;

// ---------- The shared fixture ----------

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../../shared/fixtures/loan-payoff.json")).unwrap()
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

fn check(name: &str, what: &str, value: &Value, expect: Option<&Value>) {
    for (pointer, want) in expect.and_then(Value::as_object).into_iter().flatten() {
        let got = value.pointer(pointer).cloned().unwrap_or(Value::Null);
        assert_eq!(&got, want, "{name}: {what} {pointer}");
    }
}

/// A schedule read's rows say what its quote says: the same count, date, last amount and interest.
fn rows_agree(name: &str, read: &Value) {
    let estimate = &read["quote"]["estimate"];
    let rows = if read["projected"].is_null() { &read["current"] } else { &read["projected"] };
    if estimate.is_null() {
        return;
    }
    let schedule = rows["schedule"].as_array().unwrap();
    assert_eq!(rows["months"], estimate["paymentsLeft"], "{name}: payments");
    assert_eq!(schedule.len() as u64, estimate["paymentsLeft"].as_u64().unwrap(), "{name}: rows");
    assert_eq!(rows["payoffDate"], estimate["payoffDate"], "{name}: payoff");
    assert_eq!(schedule.last().unwrap()["payment"], estimate["lastAmount"], "{name}: last amount");
    assert_eq!(rows["totalInterest"], estimate["remainingInterest"], "{name}: interest");
    // A missed installment is paid from the as-of day (plan 9.8); otherwise on its due date.
    let as_of = read["quote"]["asOfDate"].as_str().unwrap();
    let first = estimate["firstDueDate"].as_str().unwrap().max(as_of);
    assert_eq!(schedule[0]["date"], json!(first), "{name}: first date");
}

#[test]
fn every_payoff_fixture_case_gives_its_exact_cents() {
    let f = fixture();
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut b = case_budget(&f, case);
        for step in case["steps"].as_array().into_iter().flatten() {
            let method = step["method"].as_str().unwrap();
            match run_method(b.clone(), method, &step["params"]) {
                Ok(outcome) => {
                    assert!(step["fails"] != true, "{name}: {method} should be refused");
                    b = outcome.budget;
                }
                Err(error) => assert!(step["fails"] == true, "{name}: {method}: {error}"),
            }
        }
        let before = b.clone();
        let method = case["method"].as_str().unwrap();
        let read = read_method(&b, method, &case["params"]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(b, before, "{name}: a read changes nothing");
        check(name, method, &read, case.get("expect"));
        check(name, "budget", &serde_json::to_value(&b).unwrap(), case.get("expectBudget"));
        if method == "loanSchedule" {
            rows_agree(name, &read);
        }
    }
}

// ---------- loanSchedule ----------

#[test]
fn a_draft_plans_rows_are_its_previews_and_a_planless_loan_projects_its_terms() {
    let b = car_budget();
    let read = schedule(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
    let current = read.current.as_ref().unwrap();
    assert_eq!((read.quote.basis, current.months, current.total_interest, current.schedule[0].date.as_str()),
        (Basis::Terms, 38, 119675, "2027-01-01"));
    assert!(read.projected.is_none());
    // The planner's what-if on a planless loan: $100 more a month.
    let more = schedule(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "scenario": {"acceptedMonthly": 45000}})).unwrap();
    let rows = more.projected.unwrap();
    assert_eq!((rows.months, rows.total_interest), (29, 91147));
    assert_eq!(more.quote.estimate.unwrap().payments_left, 29);
    // A draft plan (Set up payoff plan): the preview and its rows.
    let draft = schedule(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "plan": plan()})).unwrap();
    let e = draft.quote.estimate.as_ref().unwrap();
    let rows = draft.projected.as_ref().unwrap();
    assert_eq!((draft.quote.basis, rows.months, rows.payoff_date.as_str(), rows.schedule[0].date.as_str()),
        (Basis::Preview, e.payments_left, e.payoff_date.as_str(), "2027-01-20"));
    assert_eq!(draft.current.as_ref().unwrap().months, 38, "the saved terms beside it");
    // A loan that is paid off has no rows; nothing is guessed.
    let mut paid = car_budget();
    paid.transactions.push(transfer("all", "2026-12-10", 1_200_000));
    let read = schedule(&paid, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
    assert_eq!((read.quote.unavailable, read.current.is_none()), (Some(loan_timeline::Unavailable::PaidOff), true));
}

// ---------- loanPlanSetup ----------

#[test]
fn setup_suggests_a_first_due_date_from_what_the_loan_shows() {
    let b = car_budget();
    let at = |b: &Budget| setup(b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
    let s = at(&b).suggestion.unwrap();
    assert_eq!((s.first_due_date.as_str(), s.due_day, s.basis, s.approximate), ("2027-01-01", 1, SuggestBasis::NextMonth, true));
    // The day of the last payment into it.
    let mut paid = b.clone();
    paid.transactions.push(transfer("nov", "2026-11-28", 35000));
    let s = at(&paid).suggestion.unwrap();
    assert_eq!((s.first_due_date.as_str(), s.due_day, s.basis), ("2027-01-28", 28, SuggestBasis::LastPayment));
    // A day the next month doesn't have is clamped, and the day itself kept.
    let mut late = b.clone();
    late.transactions.push(transfer("dec", "2026-12-31", 35000));
    let s = setup(&late, &json!({"accountId": "car", "asOfDate": "2027-01-31"})).unwrap().suggestion.unwrap();
    assert_eq!((s.first_due_date.as_str(), s.due_day), ("2027-02-28", 31));
    // The one active monthly transfer into it: its next date, and it can be linked.
    let mut scheduled = paid.clone();
    scheduled.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": "2027-01-18", "anchorDate": "2026-11-18", "frequency": "monthly", "paused": false,
        "transaction": transfer("car-transfer:template", "2027-01-18", 35000)
    }]));
    let read = at(&scheduled);
    let s = read.suggestion.unwrap();
    assert_eq!((s.first_due_date.as_str(), s.basis), ("2027-01-18", SuggestBasis::Schedule));
    assert_eq!((read.schedules.len(), read.schedules[0].amount, read.schedules[0].linked), (1, 35000, false));
    assert_eq!(read.sources.iter().map(|m| m.account_id.as_str()).collect::<Vec<_>>(), vec!["cash"]);
    // A saved plan: its next installment, not a guess.
    let s = at(&planned(plan())).suggestion.unwrap();
    assert_eq!((s.first_due_date.as_str(), s.basis, s.approximate), ("2027-01-20", SuggestBasis::Plan, false));
    // A tracked balance without terms has nothing to suggest.
    let mut bare = b.clone();
    bare.extra.remove("loans");
    let read = at(&bare);
    assert_eq!((read.suggestion.is_none(), read.monthly_payment, read.state), (true, None, None));
}

#[test]
fn setup_names_the_target_a_loan_goal_would_replace_and_every_member() {
    let mut b = car_budget();
    let auto = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
    auto.target = 40000;
    // Request 59: December's target is a change from a later month (42,000), and another follows.
    auto.extra.insert(crate::target_changes::KEY.into(), json!([{"from": "2026-12", "target": 42000}, {"from": "2027-03", "target": 45000}]));
    let p = json!({"accountId": "car", "asOfDate": "2026-12-17", "plan": plan()});
    let read = setup(&b, &p).unwrap();
    let change = &read.funding[0];
    assert_eq!((change.category_id.as_str(), change.before.clone(), change.after.clone(), change.replaces_target),
        ("auto", vec![], vec!["car".to_owned()], Some(42000)));
    assert_eq!(read.category.as_ref().map(|c| c.target), Some(42000));
    // The same save, confirmed as the setup says, is accepted. The loans' goal replaces the whole
    // target, its changes too.
    let funding: Vec<Value> = read.funding.iter().map(|f| json!({"categoryId": f.category_id, "loanAccountIds": f.after})).collect();
    let saved = run_method(b.clone(), "loanSavePlan", &json!({"accountId": "car", "plan": plan(), "funding": funding})).unwrap().budget;
    let auto = saved.categories.iter().find(|c| c.id == "auto").unwrap();
    assert_eq!((auto.target, auto.extra.get(crate::target_changes::KEY)), (0, None));
    // Not funding from the category: nothing to confirm.
    let mut own = plan();
    own["fundFromCategory"] = json!(false);
    assert!(setup(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "plan": own})).unwrap().funding.is_empty());
    // Moving the payment category in the same save: the new one gains the loan, the old one loses it.
    let mut shared = planned(plan());
    shared.categories.push(Category { extra: Default::default(), id: "car2".into(), name: "Car payments".into(), group: "Bills".into(), target: 0 });
    let read = setup(&shared, &json!({"accountId": "car", "asOfDate": "2026-12-17", "plan": plan(), "terms": {"categoryId": "car2"}})).unwrap();
    let pairs: Vec<(String, Vec<String>, Vec<String>)> = read.funding.iter().map(|f| (f.category_id.clone(), f.before.clone(), f.after.clone())).collect();
    assert_eq!(pairs, vec![("auto".into(), vec!["car".into()], vec![]), ("car2".into(), vec![], vec!["car".into()])]);
    assert_eq!(read.category.unwrap().id, "car2");
    assert!(setup(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "terms": {}})).is_err());
}

// ---------- loanCompare ----------

#[test]
fn a_strategys_order_is_fixed_at_the_start_with_stable_tie_breaks() {
    // Exact ties keep the given order; equal rates put the smaller balance first, equal balances the higher rate.
    assert_eq!(priority(&[500, 500, 500], &[6000, 6000, 6000], Strategy::HighestRate), vec![0, 1, 2]);
    assert_eq!(priority(&[900, 500, 700], &[6000, 6000, 6000], Strategy::HighestRate), vec![1, 2, 0]);
    assert_eq!(priority(&[500, 500, 500], &[4000, 9000, 6000], Strategy::SmallestBalance), vec![1, 2, 0]);
    assert_eq!(priority(&[500, 500, 500], &[6000, 6000, 6000], Strategy::SmallestBalance), vec![0, 1, 2]);
    // A debt with nothing owed has no place.
    assert_eq!(priority(&[0, 500], &[9000, 1000], Strategy::HighestRate), vec![1]);
}

#[test]
fn one_debt_at_its_minimum_compares_as_its_own_projection() {
    let b = car_budget();
    let c = compare(&b, &json!({"asOfDate": "2026-12-17", "limit": 35000, "strategy": "highestRate", "accountIds": ["car"]})).unwrap();
    let alone = loan_reads::summary(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap().estimate.unwrap();
    let debt = &c.debts[0];
    assert_eq!((debt.payments, debt.interest), (alone.payments_left, alone.remaining_interest));
    assert_eq!(c.total.as_ref().unwrap().interest, c.minimums_only.as_ref().unwrap().interest);
    assert_eq!((c.extra, c.leftover, c.unavailable), (0, 35000 - 24675, None));
}

#[test]
fn a_comparison_refuses_what_it_cant_work_out() {
    let mut b = car_budget();
    // 60% on $12,000 is $600 of interest a month: a $500 minimum and $550 a month never get there.
    b.extra.get_mut("loans").unwrap()[0]["annualRateBasisPoints"] = json!(6000);
    b.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(50000);
    let c = compare(&b, &json!({"asOfDate": "2026-12-17", "limit": 55000, "accountIds": ["car"]})).unwrap();
    assert_eq!((c.unavailable, c.total.is_none(), c.strategy), (Some(CompareUnavailable::Never), true, Strategy::HighestRate));
    // Paid off, damaged or unknown accounts.
    let mut paid = car_budget();
    paid.transactions.push(transfer("all", "2026-12-10", 1_250_000));
    let c = compare(&paid, &json!({"asOfDate": "2026-12-17", "limit": 35000, "accountIds": ["car"]})).unwrap();
    assert_eq!((c.unavailable, c.excluded[0].reason, c.excluded[0].owed), (Some(CompareUnavailable::NoDebts), Excluded::PaidOff, -50000));
    let mut damaged = car_budget();
    damaged.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(-5);
    let c = compare(&damaged, &json!({"asOfDate": "2026-12-17", "limit": 35000, "accountIds": ["car"]})).unwrap();
    assert_eq!(c.excluded[0].reason, Excluded::NeedsRepair);
    for bad in [json!({"asOfDate": "2026-12-17", "limit": 1, "accountIds": ["nope"]}), json!({"asOfDate": "2026-12-17", "limit": -1}),
        json!({"asOfDate": "2026-12-17", "limit": 1, "accountIds": ["car", "car"]}), json!({"limit": 1}),
        json!({"asOfDate": "2026-12-17", "limit": 1, "strategy": "random"})] {
        assert!(compare(&car_budget(), &bad).is_err(), "{bad}");
    }
}

#[test]
fn a_dated_rate_change_and_fees_count_in_a_comparison() {
    let mut b = car_budget();
    b.extra.get_mut("loans").unwrap()[0]["rateHistory"] = json!([{"month": "2027-07", "annualRateMilliPercent": 9000}]);
    b.extra.get_mut("loans").unwrap()[0]["monthlyFees"] = json!(500);
    let c = compare(&b, &json!({"asOfDate": "2026-12-17", "limit": 35000, "accountIds": ["car"]})).unwrap();
    let alone = loan_reads::summary(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap().estimate.unwrap();
    assert_eq!((c.debts[0].payments, c.debts[0].interest, c.debts[0].fees), (alone.payments_left, alone.remaining_interest, alone.remaining_fees));
    assert_eq!(c.debts[0].rate, 6000, "the rate at the start");
}

/// The release screenshots' three debts (scripts/screenshots/release-seed.mjs, variant `release`)
/// with what each owes on 18 Dec 2026: an Auto Loan whose December 5 installment isn't entered, a
/// Personal Loan that missed November 28's, and a Student Loan paying more than its minimum on
/// the 20th, the last two funded from one category.
fn three_debts() -> Budget {
    use crate::domain::{Account, AccountKind};
    let mut b = crate::test_support::sample();
    for (id, name, owed) in [("auto", "Auto Loan", 808_345), ("student", "Student Loan", 1_240_000), ("personal", "Personal Loan", 420_000)] {
        b.accounts.push(Account { extra: Default::default(), id: id.into(), name: name.into(), kind: AccountKind::Tracking, opening_balance: -owed, archived: false });
    }
    for (id, members) in [("car-payment", json!(["auto"])), ("other-loans", json!(["personal", "student"]))] {
        let goal = json!({"goal": {"goal_type": "LOAN", "loanAccountIds": members}});
        b.categories.push(Category { extra: goal.as_object().unwrap().clone(), id: id.into(), name: id.into(), group: "Bills".into(), target: 0 });
    }
    let plan = |first: &str, day: u32, mode: &str, monthly: i64| json!({"version": 1, "effectiveMonth": &first[..7], "firstDueDate": first,
        "dueDay": day, "mode": mode, "acceptedMonthly": monthly, "fundFromCategory": true, "sourceAccountId": "cash"});
    let loan = |id: &str, category: &str, rate: i64, minimum: i64, plan: Value| json!({"accountId": id, "categoryId": category,
        "annualRateBasisPoints": rate, "monthlyPayment": minimum, "monthlyFees": 0, "rateHistory": [], "payoffPlan": plan});
    b.extra.insert("loans".into(), json!([
        loan("auto", "car-payment", 549, 32000, plan("2026-12-05", 5, "required", 32000)),
        loan("student", "other-loans", 425, 18500, plan("2026-12-20", 20, "monthly", 25000)),
        loan("personal", "other-loans", 790, 15000, plan("2026-11-28", 28, "required", 15000)),
    ]));
    b
}

const SEED_DAY: &str = "2026-12-18";

/// A planned debt's own payoff at `monthly` (its plan's amount when `None`), as its plan reads it.
fn plan_at(b: &Budget, id: &str, monthly: Option<i64>) -> loan_timeline::Estimate {
    let scenario = monthly.map_or(Value::Null, |m| json!({"acceptedMonthly": m}));
    loan_reads::summary(b, &json!({"accountId": id, "asOfDate": SEED_DAY, "scenario": scenario})).unwrap().estimate.unwrap()
}

#[test]
fn alone_at_its_minimum_a_debt_is_paid_off_when_its_plan_says() {
    let b = three_debts();
    // The plans as the loan pages show them (the screenshots): Feb 2029 and Jun 2029.
    let auto = plan_at(&b, "auto", None);
    assert_eq!((auto.first_due_date.as_str(), auto.payoff_date.as_str(), auto.payments_left, auto.last_amount, auto.remaining_interest),
        ("2026-12-05", "2029-02-05", 27, 28970, 52625));
    let personal = plan_at(&b, "personal", None);
    assert_eq!((personal.first_due_date.as_str(), personal.payoff_date.as_str(), personal.payments_left, personal.remaining_interest),
        ("2026-11-28", "2029-06-28", 32, 45769));
    // Compare used to start every debt on the 1st of next month and so dropped the overdue
    // installments: Mar 2029 for the Auto Loan, Aug 2029 for the Personal Loan alone. Now each
    // overdue one is paid now and the rest on the plan's due day, as the plan pays them.
    for (id, minimum) in [("auto", 32000), ("personal", 15000), ("student", 18500)] {
        let plan = plan_at(&b, id, Some(minimum));
        let c = compare(&b, &json!({"asOfDate": SEED_DAY, "limit": minimum, "accountIds": [id]})).unwrap();
        let (d, total) = (&c.debts[0], c.total.as_ref().unwrap());
        assert_eq!((d.payoff_date.as_deref(), d.payments, d.interest), (Some(plan.payoff_date.as_str()), plan.payments_left, plan.remaining_interest), "{id}");
        // Its time is its plan's payments left, an overdue installment counted as one.
        assert_eq!((total.payoff_date.as_deref(), total.months), (Some(plan.payoff_date.as_str()), plan.payments_left), "{id}");
    }
}

#[test]
fn at_the_minimums_together_a_debt_is_never_paid_off_later_than_its_plan() {
    let b = three_debts();
    let c = compare(&b, &json!({"asOfDate": SEED_DAY, "limit": 65500, "strategy": "highestRate"})).unwrap();
    let debt = |id: &str| c.debts.iter().find(|d| d.account_id == id).unwrap();
    assert_eq!((c.required, c.start.as_str(), c.order.clone()), (65500, "2027-01-01", vec!["personal".to_owned(), "auto".into(), "student".into()]));
    // The screenshots' Compare said Mar 2029 for the Auto Loan; its plan says Feb 2029.
    let auto = debt("auto");
    assert_eq!((auto.payoff_date.as_deref(), auto.payments, auto.interest), (Some("2029-02-05"), 27, 52625));
    // The Personal Loan is first in the order: from February 2029 the Auto Loan's payment moves
    // to it, so it's paid off sooner than its plan (June), never later.
    let personal = debt("personal");
    assert_eq!((personal.payoff_date.as_deref(), personal.payments, personal.interest), (Some("2029-03-28"), 29, 45440));
    let total = c.total.as_ref().unwrap();
    assert_eq!((total.payoff_date.as_deref(), total.months, total.interest), (Some("2030-04-20"), 41, 221831));
    // Paying only the minimums, every debt is its own plan at its minimum.
    let alone: i64 = [("auto", 32000), ("personal", 15000), ("student", 18500)].iter().map(|&(id, m)| plan_at(&b, id, Some(m)).remaining_interest).sum();
    assert_eq!(c.minimums_only.as_ref().unwrap().interest, alone);
    // At any amount and either strategy, more money never moves a payoff later than the debt's
    // own plan at its minimum.
    for strategy in ["highestRate", "smallestBalance"] {
        for limit in [65500, 66000, 70000, 80000, 120000] {
            let c = compare(&b, &json!({"asOfDate": SEED_DAY, "limit": limit, "strategy": strategy})).unwrap();
            for d in &c.debts {
                let plan = plan_at(&b, &d.account_id, Some(d.minimum));
                assert!(d.payoff_date.as_deref().unwrap() <= plan.payoff_date.as_str(), "{strategy} {limit}: {} {:?} after {}", d.name, d.payoff_date, plan.payoff_date);
            }
        }
    }
}

#[test]
fn a_part_paid_installment_counts_what_it_already_received() {
    let mut p = plan();
    p["mode"] = json!("required");
    p["acceptedMonthly"] = json!(35000);
    let mut b = planned(p);
    // $100 of January 20's $350, so the period's interest is estimated with it (already charged).
    b.transactions.push(transfer("part", "2027-01-20", 10000));
    let quote = loan_reads::summary(&b, &json!({"accountId": "car", "asOfDate": "2027-01-25"})).unwrap();
    let open = quote.first_open.as_ref().unwrap();
    assert_eq!((open.due_date.as_str(), open.credited_required, open.overdue, open.charge_estimated > 0), ("2027-01-20", 10000, true, true));
    let plan = quote.estimate.unwrap();
    let c = compare(&b, &json!({"asOfDate": "2027-01-25", "limit": 35000, "accountIds": ["car"]})).unwrap();
    let d = &c.debts[0];
    assert_eq!((d.payoff_date.as_deref(), d.payments, d.interest), (Some(plan.payoff_date.as_str()), plan.payments_left, plan.remaining_interest));
    // The monthly amount starts next month: more each month changes nothing before February.
    let more = compare(&b, &json!({"asOfDate": "2027-01-25", "limit": 50000, "accountIds": ["car"]})).unwrap();
    assert!(more.debts[0].payoff_date < d.payoff_date && more.debts[0].payments < d.payments);
    assert_eq!(more.start, "2027-02-01");
}

// ---------- loanUncharged ----------

#[test]
fn uncharged_payments_go_by_the_charge_classifier_not_a_flag() {
    let mut b = car_budget();
    b.transactions.push(transfer("dec-05", "2026-12-05", 35000));
    b.transactions.push(transfer("dec-20", "2026-12-20", 35000));
    let at = |b: &Budget| uncharged(b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
    assert_eq!(at(&b), vec!["dec-05".to_owned()], "only what is in by the day");
    // A row flagged as interest, without its month in its ID or a marker, doesn't cover the month.
    let charge = |id: &str| crate::domain::Transaction {
        extra: Default::default(), id: id.into(), date: "2026-12-05".into(), account_id: "car".into(), payee: "Loan interest".into(),
        memo: "".into(), amount: -6000, status: crate::domain::Cleared::Uncleared, splits: vec![], transfer_account_id: None, transfer_status: None,
    };
    let mut flagged = b.clone();
    let mut row = charge("old-interest");
    row.extra.insert("loanInterest".into(), json!(true));
    flagged.transactions.push(row);
    assert_eq!(at(&flagged), vec!["dec-05".to_owned()]);
    // A legacy ID or YNAB's marker does.
    let mut legacy = b.clone();
    legacy.transactions.push(charge("loan-interest:car:2026-12"));
    assert!(at(&legacy).is_empty());
    let mut ynab = b.clone();
    let mut row = charge("ynab-interest");
    row.extra.insert("source".into(), json!({"debt_transaction_type": "interest"}));
    ynab.transactions.push(row);
    assert!(at(&ynab).is_empty());
    // A planned month says what's missing in its repairs instead; no rate and no fees, nothing to add.
    let mut planned_month = planned(plan());
    planned_month.transactions.push(transfer("jan-05", "2027-01-05", 35000));
    assert!(uncharged(&planned_month, &json!({"accountId": "car", "asOfDate": "2027-01-10"})).unwrap().is_empty());
    let mut free = b.clone();
    free.extra.get_mut("loans").unwrap()[0]["annualRateBasisPoints"] = json!(0);
    assert!(at(&free).is_empty());
}

#[test]
fn the_reads_answer_through_the_engine_and_change_nothing() {
    let b = planned(plan());
    for (method, p) in [
        ("loanSchedule", json!({"accountId": "car", "asOfDate": "2026-12-17"})),
        ("loanPlanSetup", json!({"accountId": "car", "asOfDate": "2026-12-17"})),
        ("loanCompare", json!({"asOfDate": "2026-12-17", "limit": 50000})),
        ("loanUncharged", json!({"accountId": "car", "asOfDate": "2026-12-17"})),
    ] {
        assert!(!crate::commands::changes_budget(method));
        read_method(&b, method, &p).unwrap_or_else(|e| panic!("{method}: {e}"));
        assert!(read_method(&b, method, &json!({})).is_err(), "{method} needs its parameters");
    }
    assert_eq!(b, planned(plan()));
}

// ---------- loanReshapeSetup ----------

#[test]
fn the_reshape_sheet_asks_for_the_costs_and_previews_with_the_review_section() {
    let b = planned(plan());
    let b = run_method(b, "loanRecordPayment", &json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 45000,
        "date": "2027-01-20", "asOfDate": "2027-01-20"})).unwrap().budget;
    let kept = b.clone();
    let ask = |extra: Value| {
        let mut p = json!({"loanAccountId": "car", "transactionId": "pay", "asOfDate": "2027-01-20"});
        merge(&mut p, &extra);
        reshape_setup(&b, &p)
    };
    let setup = ask(json!({})).unwrap();
    assert_eq!((setup.shape, setup.due_date.as_str(), setup.gross, setup.preview.is_none()), (ReshapeShape::Split, "2027-01-20", 45000, true));
    let estimate = &setup.estimates[0];
    assert_eq!((setup.estimates.len(), estimate.interest), (1, 6000), "January's generated interest");
    // The answers: one interest line in place of the estimate. What's owed stays; the section shows it.
    let answered = ask(json!({"costs": [{"component": "interest", "amount": 6000, "categoryId": "auto"}], "replaces": [estimate.transaction_id]})).unwrap();
    let preview = answered.preview.unwrap();
    assert_eq!(preview.owed_before, preview.owed_after);
    let section = preview.section.unwrap();
    assert!(section["transactions"].as_array().unwrap().iter().any(|x| x["transactionId"] == estimate.transaction_id && x["after"].is_null()));
    assert_eq!(b, kept, "nothing saved");
    // Saved through the typed write, then the split collapses back with a fresh charge ID.
    let split = run_method(b.clone(), "loanReshapePayment", &json!({"transactionId": "pay", "loanAccountId": "car", "shape": "split",
        "costs": [{"component": "interest", "amount": 6000, "categoryId": "auto"}], "replaces": [estimate.transaction_id]})).unwrap().budget;
    let back = reshape_setup(&split, &json!({"loanAccountId": "car", "transactionId": "pay", "asOfDate": "2027-01-20"})).unwrap();
    assert_eq!((back.shape, back.cost_lines.len(), back.cost_lines[0].amount), (ReshapeShape::Collapse, 1, 6000));
    let collapsed = reshape_setup(&split, &json!({"loanAccountId": "car", "transactionId": "pay", "asOfDate": "2027-01-20", "chargeId": "pay-charge"})).unwrap();
    assert_eq!(collapsed.preview.unwrap().owed_after, preview.owed_after);
    // Not a loan payment, or a loan without a plan.
    assert!(ask(json!({"transactionId": "nope"})).is_err());
    let mut legacy = car_budget();
    legacy.transactions.push(transfer("old", "2026-12-05", 35000));
    assert!(reshape_setup(&legacy, &json!({"loanAccountId": "car", "transactionId": "old", "asOfDate": "2026-12-17"})).is_err());
}

#[test]
fn a_lenders_row_becomes_one_installments_statement_split_by_the_person() {
    let b = planned(plan());
    let mut b = run_method(b, "loanRecordPayment", &json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 35000,
        "date": "2027-01-20", "asOfDate": "2027-01-20"})).unwrap().budget;
    // 04's lender's row: a debit on the loan that says no month (05's UnknownCharge).
    b.transactions.push(serde_json::from_value(json!({"id": "lender", "date": "2027-01-22", "accountId": "car", "payee": "Lender", "memo": "",
        "amount": -6500, "status": "uncleared", "splits": [{"amount": -6500}]})).unwrap());
    let kept = b.clone();
    let ask = |extra: Value| {
        let mut p = json!({"loanAccountId": "car", "transactionId": "lender", "asOfDate": "2027-01-25"});
        merge(&mut p, &extra);
        statement_setup(&b, &p)
    };
    let setup = ask(json!({})).unwrap();
    assert_eq!((setup.due_date.as_str(), setup.amount, setup.preview.is_none()), ("2027-01-20", 6500, true), "the nearest installment");
    assert!(setup.due_dates.contains(&"2027-02-20".to_owned()));
    let estimate = setup.estimates[0].transaction_id.clone();
    assert_eq!((setup.estimates.len(), setup.estimates[0].interest), (1, 6000));
    // Parts that don't add up to the charge preview nothing.
    assert!(ask(json!({"interest": 6000, "fees": 400})).unwrap().preview.is_none());
    let answered = ask(json!({"interest": 6000, "fees": 500, "replaces": [estimate]})).unwrap();
    let preview = answered.preview.unwrap();
    assert_eq!(preview.owed_before - preview.owed_after, 6000, "the estimate it replaces goes");
    assert_eq!(b, kept, "nothing saved");
    // Saved through 05's typed write, the row is the installment's statement and the estimate is gone.
    let saved = run_method(b.clone(), "loanRepairCharge", &json!({"loanAccountId": "car", "dueDate": "2027-01-20", "action": "useStatement",
        "transactionId": "lender", "interest": 6000, "fees": 500, "replaces": [estimate]})).unwrap().budget;
    assert!(!saved.transactions.iter().any(|t| t.id == estimate));
    let charge = loan_records::header_charge(saved.transactions.iter().find(|t| t.id == "lender").unwrap()).unwrap();
    assert_eq!((charge.source, charge.due_date.as_str(), charge.interest, charge.fees), (loan_records::ChargeSource::Statement, "2027-01-20", 6000, 500));
    // Not a debit on the loan, a generated estimate, or another installment's day.
    assert!(ask(json!({"transactionId": "pay"})).is_err());
    assert!(ask(json!({"transactionId": estimate})).is_err());
    assert!(ask(json!({"dueDate": "2027-01-21"})).is_err());
    assert!(read_method(&b, "loanStatementSetup", &json!({"loanAccountId": "car", "transactionId": "lender", "asOfDate": "2027-01-25"})).is_ok());
}

// ---------- loanRepairChoices ----------

fn planned_with(changes: Value) -> Budget {
    let mut p = plan();
    merge(&mut p, &changes);
    planned(p)
}

fn with_transfer_schedule(b: &mut Budget, id: &str, amount: i64) {
    b.extra.insert("schedules".into(), json!([{
        "id": id, "nextDate": "2027-01-18", "anchorDate": "2027-01-18", "frequency": "monthly", "paused": false,
        "transaction": transfer("template", "2027-01-18", amount)
    }]));
}

fn apply(b: &Budget, method: &str, params: Value) -> Budget {
    run_method(b.clone(), method, &params).unwrap_or_else(|e| panic!("{method}: {e}")).budget
}

fn paid(b: &Budget, id: &str, date: &str, amount: i64) -> Budget {
    apply(b, "loanRecordPayment", json!({"id": id, "loanAccountId": "car", "fromAccountId": "cash", "amount": amount, "date": date, "asOfDate": date}))
}

fn choices(b: &Budget, as_of: &str, transaction: Option<&str>) -> Value {
    let mut p = json!({"loanAccountId": "car", "asOfDate": as_of});
    if let Some(id) = transaction {
        p["transactionId"] = json!(id);
    }
    let before = b.clone();
    let read = read_method(b, "loanRepairChoices", &p).unwrap();
    assert_eq!(b, &before, "a read changes nothing");
    read
}

/// Runs an answer's writes in order, as a client does in one change, with the `adj-` IDs it makes.
fn answer(b: &Budget, writes: &Value) -> Budget {
    let mut b = b.clone();
    for (i, w) in writes.as_array().unwrap().iter().enumerate() {
        let mut params = w["params"].clone();
        if let Some(key) = w["needsId"].as_str() {
            params[key] = json!(format!("adj-test-{i}"));
        }
        b = apply(&b, w["method"].as_str().unwrap(), params);
        assert_eq!(loan_records::inspect(&b), vec![], "{w}: valid records");
    }
    b
}

fn repairs(b: &Budget, as_of: &str) -> Value {
    read_method(b, "loanSummary", &json!({"accountId": "car", "asOfDate": as_of})).unwrap()
}

#[test]
fn a_missing_charge_is_waived_part_by_part_and_the_waiver_restored() {
    let mut b = planned_with(json!({}));
    b.extra.get_mut("loans").unwrap()[0]["monthlyFees"] = json!(1000);
    let mut b = paid(&b, "pay", "2027-01-20", 45000);
    // Another writer removed January's estimates: the missing-charge review.
    b.transactions.retain(|t| !t.id.starts_with(loan_charges::CHARGE_PREFIX));
    assert_eq!(repairs(&b, "2027-01-21")["repairs"][0]["kind"], "missingCharge");
    let c = choices(&b, "2027-01-21", None);
    let parts = &c["missing"][0]["components"];
    assert_eq!((parts[0]["component"].as_str(), parts[0]["amount"].as_i64()), (Some("interest"), Some(6000)));
    assert_eq!((parts[1]["component"].as_str(), parts[1]["amount"].as_i64()), (Some("unclassified"), Some(1000)));
    // Waive the interest: the fees are estimated in the same change, so nothing is dropped.
    let waived = answer(&b, &parts[0]["waive"]);
    let read = repairs(&waived, "2027-01-21");
    assert!(read.get("repairs").is_none(), "{read}");
    let estimates: Vec<&str> = waived.transactions.iter().filter(|t| t.id.starts_with(loan_charges::CHARGE_PREFIX)).map(|t| t.id.as_str()).collect();
    assert_eq!(estimates, vec![loan_charges::charge_id("car", "2027-01-20", loan_records::ChargeComponent::Unclassified)]);
    // The waiver shows where it is, and Restore takes it away again.
    let c = choices(&waived, "2027-01-21", None);
    assert_eq!((c["waivers"][0]["dueDate"].as_str(), c["waivers"][0]["component"].as_str(), c["waivers"][0]["amount"].as_i64()),
        (Some("2027-01-20"), Some("interest"), Some(6000)));
    let restored = answer(&waived, &json!([c["waivers"][0]["restore"]]));
    assert_eq!(choices(&restored, "2027-01-21", None)["waivers"], json!([]));
    // Or every part at once.
    let all = answer(&b, &choices(&b, "2027-01-21", None)["missing"][0]["waiveAll"]);
    assert!(repairs(&all, "2027-01-21").get("repairs").is_none());
    assert!(!all.transactions.iter().any(|t| t.id.starts_with(loan_charges::CHARGE_PREFIX)));
}

#[test]
fn an_overlap_keeps_the_lenders_statement_and_removes_the_estimate_it_replaces() {
    let b = paid(&planned_with(json!({})), "pay", "2027-01-20", 45000);
    let estimate = loan_charges::charge_id("car", "2027-01-20", loan_records::ChargeComponent::Interest);
    let mut both = b.clone();
    let mut stmt = crate::loan_writes::charge_row("car", "2027-01-20", loan_records::ChargeComponent::Interest, 6000, "2027-01-21", "2027-01-21T00:00:00.000Z");
    stmt.id = "stmt-jan".into();
    stmt.extra.insert(keys::LOAN_CHARGE.into(), json!({"version": 1, "loanAccountId": "car", "dueDate": "2027-01-20", "source": "statement", "interest": 6000}));
    both.transactions.push(stmt);
    let c = choices(&both, "2027-01-21", None);
    let charges = c["overlaps"][0]["charges"].as_array().unwrap();
    let generated = charges.iter().find(|x| x["transactionId"] == estimate.as_str()).unwrap();
    let statement = charges.iter().find(|x| x["transactionId"] == "stmt-jan").unwrap();
    assert_eq!((generated["source"].as_str(), generated["reassign"].as_bool()), (Some("generated"), Some(false)));
    assert_eq!((statement["source"].as_str(), statement["reassign"].as_bool(), statement.get("remove")), (Some("statement"), Some(true), None));
    let kept = answer(&both, &json!([generated["remove"]]));
    assert!(repairs(&kept, "2027-01-21").get("repairs").is_none());
    assert!(kept.transactions.iter().any(|t| t.id == "stmt-jan") && !kept.transactions.iter().any(|t| t.id == estimate));
    // From the register, the same estimate goes without a waiver: the statement replaces it.
    let e = &choices(&both, "2027-01-21", Some(&estimate))["estimate"];
    assert_eq!((e["required"].as_bool(), e["remove"].get("needsId")), (Some(false), None));
}

#[test]
fn removing_a_still_needed_estimate_from_the_register_waives_it_in_the_same_change() {
    let b = paid(&planned_with(json!({})), "pay", "2027-01-20", 45000);
    let estimate = loan_charges::charge_id("car", "2027-01-20", loan_records::ChargeComponent::Interest);
    let e = &choices(&b, "2027-01-21", Some(&estimate))["estimate"];
    assert_eq!((e["dueDate"].as_str(), e["component"].as_str(), e["amount"].as_i64(), e["required"].as_bool()),
        (Some("2027-01-20"), Some("interest"), Some(6000), Some(true)));
    assert_eq!((e["remove"]["needsId"].as_str(), e["remove"]["params"]["waive"].as_bool()), (Some("waiverId"), Some(true)));
    let removed = answer(&b, &json!([e["remove"]]));
    assert!(!removed.transactions.iter().any(|t| t.id == estimate));
    assert!(repairs(&removed, "2027-01-21").get("repairs").is_none(), "no missing charge: it is waived");
    assert_eq!(choices(&removed, "2027-01-21", None)["waivers"][0]["amount"], 6000);
    // A row that isn't a generated estimate isn't asked about.
    assert!(read_method(&b, "loanRepairChoices", &json!({"loanAccountId": "car", "asOfDate": "2027-01-21", "transactionId": "pay"})).is_err());
}

#[test]
fn a_raced_transfer_is_answered_by_choosing_the_payment_that_covers_it() {
    let mut b = planned_with(json!({"linkedScheduleId": "car-transfer", "firstScheduleDate": "2027-01-18"}));
    with_transfer_schedule(&mut b, "car-transfer", 35000);
    let mut b = apply(&b, "loanRecordPayment", json!({"id": "part", "loanAccountId": "car", "fromAccountId": "cash", "amount": 15000,
        "date": "2027-01-17", "asOfDate": "2027-01-17", "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2027-01-18"}}));
    let mut full = transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 35000);
    full.extra.insert("scheduleId".into(), json!("car-transfer"));
    full.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    b.transactions.push(full);
    let c = choices(&b, "2027-01-19", None);
    let row = &c["coverage"][0];
    assert_eq!((row["scheduledDate"].as_str(), row["amount"].as_i64()), (Some("2027-01-18"), Some(35000)));
    let payments = row["payments"].as_array().unwrap();
    assert_eq!(payments.iter().map(|p| p["amount"].as_i64().unwrap()).collect::<Vec<_>>(), vec![15000, 35000]);
    for p in payments {
        let kept = answer(&b, &json!([p["keep"]]));
        let read = repairs(&kept, "2027-01-19");
        assert!(read.get("repairs").is_none(), "{read}");
        assert_eq!(read["owed"], repairs(&b, "2027-01-19")["owed"], "both payments stay");
    }
}

#[test]
fn a_late_scheduled_extra_is_kept_as_principal_or_counted_toward_the_next_installment() {
    let mut b = planned_with(json!({"linkedScheduleId": "car-full", "firstScheduleDate": "2027-01-18"}));
    with_transfer_schedule(&mut b, "car-full", 45000);
    let late = apply(&b, "loanPostResidual", json!({"scheduleId": "car-full", "scheduledDate": "2027-01-18", "date": "2027-02-01", "asOfDate": "2027-02-01"}));
    let quote = repairs(&late, "2027-02-01");
    assert_eq!(quote["reviews"][0]["kind"], "lateScheduledExtra");
    let row = &choices(&late, "2027-02-01", None)["lateExtras"][0];
    assert_eq!((row["dueDate"].as_str(), row["extra"].as_i64(), row["nextDueDate"].as_str()), (Some("2027-01-20"), Some(10000), Some("2027-02-20")));
    let principal = answer(&late, &json!([row["principal"]]));
    let read = repairs(&principal, "2027-02-01");
    assert_eq!(read["reviews"], json!([]));
    assert_eq!(read["owed"], quote["owed"], "the same money, now saved as principal");
    let next = answer(&late, &json!([row["next"]]));
    let read = repairs(&next, "2027-02-01");
    assert_eq!(read["reviews"], json!([]));
    let t = loan_timeline::for_loan(&next, "car", "2027-02-01").unwrap();
    assert_eq!((t.installments[0].required_remaining(), t.installments[0].occurrence.as_ref().unwrap().remaining), (0, 0));
    assert_eq!(t.installments[1].required_remaining(), 25000, "February has the extra 100");
}

#[test]
fn a_paid_off_quote_offers_no_installment_or_payment() {
    let mut b = planned_with(json!({}));
    b.transactions.push(transfer("all", "2026-12-10", 1_250_000));
    let q = repairs(&b, "2026-12-17");
    assert_eq!((q["unavailable"].as_str(), q.get("firstOpen"), q.get("suggestedPayment")), (Some("paidOff"), None, None));
}

// ---------- Figures the apps read instead of working out ----------

#[test]
fn projections_carry_their_total_cost_years_and_what_a_scenario_saves() {
    let b = car_budget();
    let base = schedule(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
    let current = base.current.as_ref().unwrap();
    // 12,000.00 owed plus 1,196.75 interest.
    assert_eq!(current.total_cost, base.quote.owed + current.total_interest + current.total_fees);
    assert_eq!(current.total_cost, 1_200_000 + 119675);
    // By year: every row once, in date order, adding up to the whole.
    assert_eq!(current.years.first().map(|y| y.year.as_str()), Some("2027"));
    assert_eq!(current.years.iter().map(|y| y.payments).sum::<usize>(), current.months);
    assert_eq!(current.years.iter().map(|y| y.interest).sum::<i64>(), current.total_interest);
    assert_eq!(current.years[0].payments, 12);
    assert!((base.interest_saved, base.months_saved) == (None, None), "nothing to compare without a scenario");
    let more = schedule(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "scenario": {"acceptedMonthly": 45000}})).unwrap();
    // 38 payments and 1,196.75 interest at the minimum; 29 and 911.47 at 450.00.
    assert_eq!((more.interest_saved, more.months_saved), (Some(119675 - 91147), Some(38 - 29)));
    let wire = serde_json::to_value(&more).unwrap();
    assert_eq!(wire["projected"]["totalCost"], json!(1_200_000 + 91147));
    assert_eq!(wire["interestSaved"], json!(119675 - 91147));
}

#[test]
fn installments_say_what_is_still_due_and_quotes_what_the_category_is_asked_for() {
    let b = planned(plan());
    let read = loan_reads::summary(&b, &json!({"accountId": "car", "asOfDate": "2027-01-10"})).unwrap();
    let open = read.first_open.as_ref().unwrap();
    let wire = serde_json::to_value(open).unwrap();
    assert_eq!(wire["requiredRemaining"], json!(open.required_remaining()));
    assert_eq!(wire["requiredRemaining"], json!((open.required - open.credited_required).max(0)));
    assert!(wire.get("firstCredit").is_none() && wire.get("chargeBase").is_none(), "kept to the engine");
    if let (Some(funded), Some(remaining)) = (read.funded, read.remaining) {
        assert_eq!(read.funding_total, Some(funded + remaining));
    }
}

#[test]
fn a_comparison_says_the_interest_it_saves_on_the_minimums() {
    let b = three_debts();
    let c = compare(&b, &json!({"asOfDate": SEED_DAY, "limit": 100000})).unwrap();
    let (total, minimums) = (c.total.as_ref().unwrap(), c.minimums_only.as_ref().unwrap());
    assert_eq!(c.interest_saved, Some(minimums.interest - total.interest));
    assert!(c.interest_saved.unwrap() > 0);
}

#[test]
fn the_loans_overview_adds_up_what_is_owed_on_every_loan() {
    let b = three_debts();
    let o = loan_reads::overview(&b, &json!({"asOfDate": SEED_DAY})).unwrap();
    assert_eq!(o.loans.iter().map(|l| l.account_id.as_str()).collect::<Vec<_>>(), vec!["auto", "student", "personal"]);
    for l in &o.loans {
        assert_eq!(l.owed, loan_reads::summary(&b, &json!({"accountId": l.account_id, "asOfDate": SEED_DAY})).unwrap().owed.max(0));
    }
    assert_eq!((o.count, o.owed), (3, o.loans.iter().map(|l| l.owed).sum()));
    assert!(o.owed >= 808_345 + 1_240_000 + 420_000);
}

#[test]
fn reshape_rows_add_up_their_parts() {
    let b = planned(plan());
    let b = run_method(b, "loanRecordPayment", &json!({"id": "pay", "loanAccountId": "car", "fromAccountId": "cash", "amount": 45000,
        "date": "2027-01-20", "asOfDate": "2027-01-20"})).unwrap().budget;
    let setup = reshape_setup(&b, &json!({"loanAccountId": "car", "transactionId": "pay", "asOfDate": "2027-01-20"})).unwrap();
    let e = &setup.estimates[0];
    assert_eq!(e.total, e.interest + e.fees + e.escrow + e.unclassified);
    assert_eq!(setup.cost_total, 0, "a whole payment has no cost lines yet");
    let estimate = e.transaction_id.clone();
    let split = run_method(b, "loanReshapePayment", &json!({"transactionId": "pay", "loanAccountId": "car", "shape": "split",
        "costs": [{"component": "interest", "amount": 6000, "categoryId": "auto"}], "replaces": [estimate]})).unwrap().budget;
    let back = reshape_setup(&split, &json!({"loanAccountId": "car", "transactionId": "pay", "asOfDate": "2027-01-20"})).unwrap();
    assert_eq!(back.cost_total, 6000);
}

// ---------- Rates, the payment target offer and Add's charge (second simplification pass) ----------

fn with_rates(mut b: Budget) -> Budget {
    b.extra.get_mut("loans").unwrap()[0]["rateHistory"] =
        json!([{"month": "2026-06", "annualRateMilliPercent": 5250}, {"month": "2027-02", "annualRateMilliPercent": 4875}]);
    b
}

#[test]
fn overview_rows_carry_payment_and_rate_on_the_as_of_day() {
    let mut b = with_rates(car_budget());
    b.accounts.push(crate::domain::Account { extra: Default::default(), id: "boat".into(), name: "Boat".into(),
        kind: crate::domain::AccountKind::Tracking, opening_balance: -50_000, archived: false });
    let row = |day: &str, id: &str| {
        let read = read_method(&b, "loansOverview", &json!({"asOfDate": day})).unwrap();
        read["loans"].as_array().unwrap().iter().find(|l| l["accountId"] == id).unwrap().clone()
    };
    assert_eq!((row("2026-12-17", "car")["monthlyPayment"].clone(), row("2026-12-17", "car")["rate"].clone()), (json!(35000), json!(5250)));
    assert_eq!(row("2027-02-01", "car")["rate"], 4875);
    assert_eq!(row("2026-05-31", "car")["rate"], 6000, "before the history, the terms' rate");
    let boat = row("2026-12-17", "boat");
    assert!(boat.get("monthlyPayment").is_none() && boat.get("rate").is_none(), "no terms saved");
}

#[test]
fn summary_rate_follows_rate_history() {
    let rate = |b: &Budget, day: &str| read_method(b, "loanSummary", &json!({"accountId": "car", "asOfDate": day})).unwrap()["rate"].clone();
    let b = with_rates(car_budget());
    assert_eq!((rate(&b, "2026-12-17"), rate(&b, "2027-02-10")), (json!(5250), json!(4875)));
    assert_eq!(rate(&with_rates(planned(plan())), "2027-01-20"), json!(5250), "a planned loan's too");
    assert_eq!(read_method(&b, "loanSummary", &json!({"accountId": "cash", "asOfDate": "2026-12-17"})).unwrap().get("rate"), None);
}

#[test]
fn offers_payment_target_flags() {
    let offers = |b: &Budget| read_method(b, "loanSummary", &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap()["offersPaymentTarget"] == true;
    let edit = |b: &Budget, change: &dyn Fn(&mut Budget)| { let mut b = b.clone(); change(&mut b); b };
    let b = car_budget();
    assert!(offers(&b));
    // Once used, not again; a debt payment target of another amount is offered again.
    let used = crate::workflows::apply(b.clone(), &json!({"type": "setTarget", "categoryId": "auto",
        "loanPayment": {"accountId": "car", "month": "2026-12"}})).unwrap();
    assert!(!offers(&used));
    assert!(offers(&edit(&used, &|b| b.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(40000))));
    // A plan, even one that doesn't fund from the category; a linked loan goal.
    let mut unfunded = plan();
    unfunded["fundFromCategory"] = json!(false);
    assert!(!offers(&planned(unfunded)));
    assert!(!offers(&edit(&b, &|b| { b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
        .insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["car"]})); })));
    // No category, no payment, or terms that don't read.
    assert!(!offers(&edit(&b, &|b| b.extra.get_mut("loans").unwrap()[0]["categoryId"] = json!(""))));
    assert!(!offers(&edit(&b, &|b| b.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(0))));
    assert!(read_method(&b, "loanSummary", &json!({"accountId": "cash", "asOfDate": "2026-12-17"})).unwrap()["offersPaymentTarget"] == false);
}

/// A loan of `owed` cents at `bp` hundredths of a percent with `fees`, paid 100.00 on the 5th and
/// the 12th of December.
fn december(owed: i64, bp: i64, fees: i64) -> Budget {
    let mut b = car_budget();
    b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -owed;
    let loan = &mut b.extra.get_mut("loans").unwrap()[0];
    loan["annualRateBasisPoints"] = json!(bp);
    loan["monthlyFees"] = json!(fees);
    b.transactions.push(transfer("dec-05", "2026-12-05", 10000));
    b.transactions.push(transfer("dec-12", "2026-12-12", 10000));
    b
}

#[test]
fn uncharged_lists_nothing_when_the_charge_would_be_zero() {
    let at = |b: &Budget| uncharged(b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
    assert_eq!(at(&december(1_200_000, 600, 0)), vec!["dec-05".to_owned(), "dec-12".to_owned()]);
    // Nothing owed before the month's first payment, or interest that rounds to 0 with no fees:
    // Add would post nothing, so it isn't offered.
    assert!(at(&december(0, 600, 0)).is_empty());
    assert!(at(&december(-5_000, 600, 0)).is_empty());
    assert!(at(&december(99, 600, 0)).is_empty());
    // Fees are a charge of their own.
    assert_eq!(at(&december(0, 600, 1500)).len(), 2);
}

#[test]
fn uncharged_and_apply_use_the_same_charge() {
    let charged = |b: &Budget| b.transactions.iter().find(|t| t.id == loan_charges::legacy_id("car", "2026-12")).map(|t| -t.amount);
    for owed in [-5_000, 0, 99, 100, 50_000, 1_200_000] {
        for bp in [0, 1, 600, 2_400] {
            for fees in [0, 1, 1_500] {
                let b = december(owed, bp, fees);
                let ids = uncharged(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
                let all = json!(["dec-05", "dec-12"]);
                let added = run_method(b.clone(), "applyLoanPayments", &json!({"ids": all, "through": "2026-12-17"})).unwrap().budget;
                let expected = loans::legacy_charge(&b, &loan_records::loan_for(&b, "car").unwrap().record.unwrap().terms(), "2026-12-05",
                    &["dec-05".to_owned(), "dec-12".to_owned()].into());
                assert_eq!(!ids.is_empty(), charged(&added).is_some(), "owed {owed}, rate {bp}, fees {fees}: Add offered only when it posts");
                if !ids.is_empty() {
                    assert_eq!(charged(&added), Some(expected), "owed {owed}, rate {bp}, fees {fees}");
                    let through_add = run_method(b.clone(), "applyLoanPayments", &json!({"ids": ids, "through": "2026-12-17"})).unwrap().budget;
                    assert_eq!(charged(&through_add), Some(expected));
                }
            }
        }
    }
}
