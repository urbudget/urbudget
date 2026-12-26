use serde_json::{json, Value};
use std::time::Duration;
use urbudget_core::{
    calendar::CalculationContext,
    commands,
    domain::{self, Budget},
    edit_review::Approval,
    engine, format, investments, loan_records, loan_timeline,
    patch::Patch,
    reports,
    store::Store,
    sync_merge::{merge_reviewed, ReviewedChoice, ReviewedChoices},
};
use urbudget_services::search::{contract::*, Sessions};

fn loan() -> Budget {
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/loan-writes.json"
    )))
    .unwrap();
    let mut b: Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
    format::raise_to_floor(&mut b, 2);
    b
}

fn run(b: Budget, method: &str, params: &Value) -> Budget {
    commands::apply(b, method, params).unwrap().budget
}

#[test]
fn keeping_one_part_of_a_payment_must_not_silently_discard_the_whole_transfer() {
    let base = loan();
    let local = run(
        base.clone(),
        "loanRecordPayment",
        &json!({
            "id":"both", "loanAccountId":"car", "amount":70000,
            "date":"2027-02-20", "asOfDate":"2027-02-20"
        }),
    );
    let mut cloud = base.clone();
    for due in ["2027-01-20", "2027-02-20"] {
        cloud = run(
            cloud,
            "loanWaive",
            &json!({
                "loanAccountId":"car", "id":format!("adj-{due}"), "dueDate":due,
                "component":"installment", "amount":35000
            }),
        );
    }
    let review = merge_reviewed(Some(&base), &local, &cloud, &ReviewedChoices::new()).unwrap();
    assert_eq!(review.conflicts.len(), 1);
    let conflict = &review.conflicts[0];
    for side in ["local", "cloud"] {
        let choices = ReviewedChoices::from([(
            conflict.key.clone(),
            ReviewedChoice {
                side: side.into(),
                fingerprint: conflict.fingerprint.clone(),
            },
        )]);
        let resolved = merge_reviewed(Some(&base), &local, &cloud, &choices).unwrap();
        assert!(resolved.conflicts.is_empty());
        let t = loan_timeline::for_loan(&resolved.budget, "car", "2027-02-20").unwrap();
        for inst in &t.installments[..2] {
            assert_eq!(
                inst.credited_required,
                if side == "local" { 35000 } else { 0 }
            );
            assert_eq!(inst.waived, if side == "cloud" { 35000 } else { 0 });
        }
        if side == "cloud" {
            assert!(
                resolved.budget.transactions.is_empty(),
                "orphaned payment charges"
            );
        }
    }
}

fn payment() -> Value {
    json!({"id":"ahead","loanAccountId":"car","fromAccountId":"cash",
        "amount":35000,"date":"2027-01-20","asOfDate":"2027-01-19"})
}

#[test]
fn a_retry_on_the_due_day_must_not_debit_cash_twice() {
    let mut p = payment();
    let b = run(loan(), "loanRecordPayment", &p);
    let posted = run(b, "applySchedules", &json!({"through":"2027-01-20"}));
    p["asOfDate"] = json!("2027-01-20");
    let cash = |b: &Budget| {
        b.transactions
            .iter()
            .filter(|t| t.account_id == "cash")
            .map(|t| t.amount)
            .sum::<i64>()
    };
    assert_eq!(cash(&posted), -35000);
    let retry = run(posted.clone(), "loanRecordPayment", &p);
    assert_eq!(cash(&retry), -35000);
    assert_eq!(retry.transactions, posted.transactions);
    p["amount"] = json!(40000);
    assert!(commands::apply(posted, "loanRecordPayment", &p).is_err());
}

#[test]
fn a_different_scheduled_amount_under_the_same_id_is_not_a_retry() {
    let mut p = payment();
    let b = run(loan(), "loanRecordPayment", &p);
    p["amount"] = json!(40000);
    assert!(
        commands::apply(b, "loanRecordPayment", &p).is_err(),
        "accepted a changed request without saving the new amount"
    );
}

// A December 31 forecast of January with no history, no scheduled income and just rent.
// If January has exactly one dated bill, only that bill should be deducted.
// A January target with no fixed day should be spread over the month.
fn january(december_has_day: bool, january_has_day: bool) -> i64 {
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/target-changes.json"
    )))
    .unwrap();
    let mut data = fixture["cases"][0]["budget"].clone();
    data["transactions"] = json!([]);
    data["assignments"] = json!([]);
    let cat = &mut data["categories"][0];
    if december_has_day {
        cat["goal"]["goal_day"] = json!(1);
    }
    if january_has_day {
        cat["targetChanges"][0]["goal"]["goal_day"] = json!(1);
    }
    let b: Budget = serde_json::from_value(data).unwrap();
    let f = reports::forecast(&b, "2026-12-31", "2027-01-31").unwrap();
    *f.ahead.change.last().unwrap()
}

#[test]
fn adding_a_due_day_does_not_also_spread_the_old_target() {
    assert_eq!(january(true, true), -165000);
    assert_eq!(january(false, true), -165000);
}

#[test]
fn removing_a_due_day_does_not_make_rent_disappear() {
    assert_eq!(january(true, false), january(false, false));
    assert!(january(true, false) < 0);
}

fn search_context(draft_generation: u64) -> SearchContext {
    SearchContext {
        scene: "main".into(),
        profile: String::new(),
        budget: Some(BudgetIdentity {
            id: "b1".into(),
            token: "same".to_owned(),
            draft_generation,
        }),
        access: Access::Open,
        platform: Platform::Desktop,
        capabilities: vec![],
        handlers: vec![],
        language: "en".into(),
        attention_revision: None,
        formatting: Formatting::default(),
        privacy: Privacy::default(),
        calculation: CalculationContext::new("2026-12", "2026-12-17").unwrap(),
        page: PageContext::default(),
    }
}

// Timing-sensitive. Two incremental refreshes share one save token.
#[test]
fn overlapping_search_refreshes_keep_both_edits() {
    let s = Sessions::default();
    let mut before: Budget = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/search-sample.json"
    )))
    .unwrap();
    let mut t = before.transactions[1].clone();
    for n in 0..4000 {
        t.id = format!("extra-{n}");
        before.transactions.push(t.clone());
    }
    let id = s
        .open(
            &search_context(1),
            ClientSources::default(),
            Some((before.clone(), Default::default())),
        )
        .unwrap()
        .session;
    let wait = || {
        assert_eq!(
            s.wait(&id, Duration::from_secs(10)).unwrap(),
            SourceState::Complete
        )
    };
    wait();
    let mut first = before.clone();
    first.transactions[0].memo = "albatross".into();
    let mut second = first.clone();
    second.transactions[1].memo = "kookaburra".into();
    let p1 = Patch::diff(&before, &first);
    let p2 = Patch::diff(&first, &second);
    s.refresh(&id, &search_context(2), Some(p1), Some(("same", 1)), || {
        Ok(Some((first, Default::default())))
    })
    .unwrap();
    s.refresh(&id, &search_context(3), Some(p2), Some(("same", 2)), || {
        Ok(Some((second, Default::default())))
    })
    .unwrap();
    wait();
    for (i, term) in ["albatross", "kookaburra"].iter().enumerate() {
        let page = s
            .query(
                &search_context(3),
                &SearchRequest {
                    session: id.clone(),
                    request: 1 + i as u64,
                    text: term.to_string(),
                    group: Some(GroupKind::Transactions),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            page.groups.iter().map(|g| g.hits.len()).sum::<usize>(),
            1,
            "missing {term} in generation 3"
        );
    }
}

#[test]
fn approved_investment_change_should_commit() {
    let mut b: Budget = serde_json::from_value(json!({
        "schemaVersion":3, "name":"Synthetic", "currency":"USD",
        "accounts":[
            {"id":"broker","name":"Brokerage","kind":"tracking","accountType":"investment","archived":false,
             "openingBalance":0}],
        "categories":[], "transactions":[
            {"id":"manual","date":"2026-11-07","accountId":"broker","amount":100,"status":"reconciled",
             "payee":"Broker","memo":"","splits":[{"unassigned":true,"amount":100}]}],"assignments":[],
        "investments":[
            {"accountId":"broker","source":"ibkr","sourceAccount":"U1","asOf":"2026-11-13","currency":"USD","rate":"1",
             "total":10000,"positions":[],"cash":[],"values":[["2026-11-13",10000]],"syncedAt":""}]
    })).unwrap();
    urbudget_core::reconciled::set(&mut b.accounts[0], true);
    investments::settle(&mut b);
    assert!(b.transactions.len() > 1);
    let mut s = Store::open(std::path::Path::new(":memory:")).unwrap();
    let token = s.status().unwrap().token;
    let token = s.save(&b, &token).unwrap().token;
    let manual = b
        .transactions
        .iter_mut()
        .find(|t| t.id == "manual")
        .unwrap();
    manual.amount = 200;
    manual.splits[0].amount = 200;
    let review = s.preview_budget(&token, b.clone()).unwrap();
    assert!(review.reconciled.is_some());
    s.approved(
        Some(Approval {
            preview_key: review.preview_key,
        }),
        |s| s.edit_whole(&token, b.clone()),
    )
    .unwrap();
    investments::settle(&mut b);
    assert_eq!(s.saved().unwrap().0.transactions, b.transactions);
}

#[test]
fn edited_payment_and_new_waiver_must_be_reviewed() {
    let base = run(
        loan(),
        "loanRecordPayment",
        &json!({"id":"old","loanAccountId":"car","amount":35000,"date":"2027-01-16","asOfDate":"2027-01-16","match":"principal"}),
    );
    let a = run(
        base.clone(),
        "loanRematch",
        &json!({"transactionId":"old","loanAccountId":"car","match":"2027-01-20"}),
    );
    let b = run(
        base.clone(),
        "loanWaive",
        &json!({"loanAccountId":"car","id":"adj-other","dueDate":"2027-01-20","component":"installment","amount":35000}),
    );
    for (l, r, paid) in [(&a, &b, "local"), (&b, &a, "cloud")] {
        let m = merge_reviewed(Some(&base), l, r, &ReviewedChoices::new()).unwrap();
        assert_eq!(m.conflicts.len(), 1);
        let conflict = &m.conflicts[0];
        for side in ["local", "cloud"] {
            let choices = ReviewedChoices::from([(
                conflict.key.clone(),
                ReviewedChoice {
                    side: side.into(),
                    fingerprint: conflict.fingerprint.clone(),
                },
            )]);
            let resolved = merge_reviewed(Some(&base), l, r, &choices).unwrap();
            assert!(resolved.conflicts.is_empty());
            let t = loan_timeline::for_loan(&resolved.budget, "car", "2027-01-20").unwrap();
            assert_eq!(
                t.installments[0].credited_required,
                if side == paid { 35000 } else { 0 }
            );
            assert_eq!(
                t.installments[0].waived,
                if side == paid { 0 } else { 35000 }
            );
            assert!(resolved
                .budget
                .transactions
                .iter()
                .any(|t| t.id == "old" && t.amount == -35000));
            if side != paid {
                assert_eq!(resolved.budget.transactions, base.transactions);
            }
        }
    }
}

#[test]
fn last_installment_should_match_linked_schedule_and_posting() {
    let mut b = loan();
    b.accounts[1].opening_balance = -10000;
    link_car_schedule(&mut b, 35000);
    loan_records::validate_write(Some(&loan()), &b).unwrap();
    let t = loan_timeline::for_loan(&b, "car", "2027-01-10").unwrap();
    let inst = &t.installments[0];
    let remaining = inst.occurrence.as_ref().unwrap().remaining;
    let forecast = urbudget_core::reports::forecast(&b, "2027-01-10", "2027-01-31").unwrap();
    let projected = forecast.balances["cash"]
        - forecast.closing_balances["cash"]
        - forecast.ahead.change.last().copied().unwrap();
    let (bills, _) = urbudget_core::widgets::short_bills(&b, "2027-01-10", 14).unwrap();
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].amount.abs(), 10050);
    let posted = run(b, "applySchedules", &json!({"through":"2027-01-18"}));
    let paid = -posted
        .transactions
        .iter()
        .filter(|t| t.account_id == "cash")
        .map(|t| t.amount)
        .sum::<i64>();
    assert_eq!(paid, 10050);
    assert_eq!(
        (inst.required_remaining(), remaining, projected),
        (paid, paid, paid)
    );
}

fn link_car_schedule(b: &mut Budget, amount: i64) {
    let plan = &mut b.extra.get_mut("loans").unwrap()[0]["payoffPlan"];
    plan["linkedScheduleId"] = json!("car-transfer");
    plan["firstScheduleDate"] = json!("2027-01-18");
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/loan-writes.json"
    )))
    .unwrap();
    let mut schedule = fixture["schedules"]["car-transfer"].clone();
    schedule["transaction"]["amount"] = json!(-amount);
    schedule["transaction"]["splits"][0]["amount"] = json!(-amount);
    b.extra.insert("schedules".into(), json!([schedule]));
}

#[test]
fn assistant_does_not_offer_an_unsavable_loan_goal_edit() {
    use urbudget_services::assistant::proposals::{CategoryOp, Change};
    let b = loan();
    for amount in [None, Some(10000)] {
        let change = Change::Categories {
            ops: vec![CategoryOp::Target {
                id: "auto".into(),
                amount,
                kind: "setAside".into(),
                by: None,
                since: "2027-01".into(),
            }],
        };
        assert!(
            change.run(b.clone()).is_err(),
            "offered an invalid loan target change"
        );
    }
}

#[test]
fn new_native_budget_with_broken_loan_goal() {
    use urbudget_services::runtime::Runtime;
    let mut b = loan();
    b.schema_version = 3;
    b.categories[0].extra.remove("goal");
    domain::validate(&b).unwrap();
    assert!(loan_records::validate_write(Some(&loan()), &b).is_err());
    let folder = tempfile::tempdir().unwrap();
    let rt = Runtime::new(folder.path()).unwrap();
    let mut good = loan();
    good.schema_version = 3;
    let id = rt.call("create_budget", json!({"budget":good, "localOnly":true})).unwrap();
    let opened = rt.call("library_open", json!({"id":id})).unwrap();
    let r = rt.call("edit_budget", json!({"steps":[{"patch":Patch::diff(&good, &b)}],"expectedToken":opened["token"]}));
    assert!(r.is_err(), "An edit permitted a broken loan goal");
}

#[test]
fn unconfirmed_plan_removal_is_blocked() {
    let result = commands::apply(
        loan(),
        "loanSavePlan",
        &json!({"accountId":"car","plan":null,"funding":[]}),
    );
    assert!(result.is_err(), "removed a plan without confirmation");
    let confirmed = json!({"accountId":"car","plan":null,"funding":[{"categoryId":"auto","loanAccountIds":[]}]});
    assert!(commands::apply(loan(), "loanSavePlan", &confirmed).is_ok());
}

#[test]
fn future_changes_must_be_calculable_if_valid() {
    let mut b = loan();
    b.extra.remove("loans");
    b.schema_version = 3;
    let weekly = json!({
        "from":"2027-01", "target":1_000_000_000_000i64,
        "goal":{"goal_type":"NEED","goal_cadence":2,"goal_day":5}
    });
    b.categories = (0..2000)
        .map(|i| {
            serde_json::from_value(json!({
                "id":format!("goal-{i}"),"name":format!("goal-{i}"),"group":"Bills",
                "target":1,"targetChanges":[weekly]
            }))
            .unwrap()
        })
        .collect();
    assert!(domain::validate(&b).is_err());
    // Half of the weekly targets end as the others start. The peak is safe.
    for (i, c) in b.categories.iter_mut().enumerate() {
        let changes = c
            .extra
            .get_mut("targetChanges")
            .unwrap()
            .as_array_mut()
            .unwrap();
        if i < 1000 {
            changes.push(json!({"from":"2027-02","target":1}));
        } else {
            changes[0]["from"] = json!("2027-02");
        }
    }
    domain::validate(&b).unwrap();
    for month in ["2026-12", "2027-01", "2027-02"] {
        engine::calculate(&b, month).unwrap();
    }
}

#[test]
fn transaction_scope_can_follow_its_own_cursor() {
    let s = Sessions::default();
    let mut before: Budget = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/search-sample.json"
    )))
    .unwrap();
    for row in &mut before.transactions {
        row.memo = "starling".into();
    }
    let session = s
        .open(&search_context(1), ClientSources::default(), Some((before, Default::default())))
        .unwrap()
        .session;
    assert_eq!(
        s.wait(&session, Duration::from_secs(10)).unwrap(),
        SourceState::Complete
    );
    let mut q = SearchRequest {
        session,
        request: 1,
        text: "starling".into(),
        scope: Scope::Transactions,
        page_size: Some(1),
        ..Default::default()
    };
    let p = s.query(&search_context(1), &q).unwrap();
    let g = p
        .groups
        .iter()
        .find(|g| g.kind == GroupKind::Transactions)
        .unwrap();
    assert!(g.more);
    q.cursor = Some(p.next_cursor.clone().unwrap());
    q.request = 2;
    let next = s.query(&search_context(1), &q).unwrap();
    assert!(!next.groups.is_empty());
}

#[test]
fn an_update_hold_should_protect_the_first_budget_immediately() {
    use urbudget_services::runtime::Runtime;
    let folder = tempfile::tempdir().unwrap();
    let rt = Runtime::new(folder.path()).unwrap();
    let mut b = loan();
    b.schema_version = 3;
    let save = |b: &Budget, token: &str| {
        rt.call("save_budget", json!({"budget":b,"expectedToken":token}))
    };
    let first = save(&b, "").unwrap();
    let id = rt.db.store().unwrap().id().to_owned();
    rt.library.lock().set_update_required(&id, true).unwrap();
    assert!(rt.library.lock().cloud_update_required(&id).unwrap());
    b.name = "This must not persist".into();
    let result = save(&b, first["token"].as_str().unwrap());
    let actual = rt.load().unwrap()["budget"]["name"].clone();
    assert!(result.is_err());
    assert_ne!(actual, json!(b.name));
}

#[test]
fn a_february_first_installment_preserves_the_chosen_due_day_in_march() {
    let mut b = loan();
    let plan = &mut b.extra.get_mut("loans").unwrap()[0]["payoffPlan"];
    plan["effectiveMonth"] = json!("2027-02");
    plan["firstDueDate"] = json!("2027-02-28");
    plan["dueDay"] = json!(31);
    loan_records::validate_write(Some(&loan()), &b).unwrap();
    let t = loan_timeline::for_loan(&b, "car", "2027-02-10").unwrap();
    let (_, projection) = t.project(45000, 0).unwrap();
    assert_eq!(projection.schedule[0].date, "2027-02-28");
    assert_eq!(projection.schedule[1].date, "2027-03-31");
}

#[test]
fn missing_funding_cannot_replace_an_ordinary_target() {
    let mut b = loan();
    let plan = b.extra.get_mut("loans").unwrap()[0]
        .as_object_mut()
        .unwrap()
        .remove("payoffPlan")
        .unwrap();
    b.categories[0].target = 12500;
    b.categories[0].extra.remove("goal");
    loan_records::validate_write(Some(&loan()), &b).unwrap();
    let attempt = |funding: Value| {
        commands::apply(
            b.clone(),
            "loanSavePlan",
            &json!({"accountId":"car","plan":plan,"funding":funding}),
        )
    };
    assert!(
        attempt(json!([])).is_err(),
        "the target was replaced without funding"
    );
    let accepted = attempt(json!([{"categoryId":"auto","loanAccountIds":["car"]}])).unwrap();
    assert_eq!(
        accepted.budget.categories[0].extra["goal"]["goal_type"],
        json!("LOAN")
    );
}

#[test]
fn extending_a_forecast_preserves_every_planned_extra() {
    let mut b = loan();
    b.accounts[1].opening_balance = -500000;
    let l = &mut b.extra.get_mut("loans").unwrap()[0];
    l["annualRateBasisPoints"] = json!(0);
    l["monthlyPayment"] = json!(30000);
    l["payoffPlan"]["acceptedMonthly"] = json!(50000);
    domain::validate(&b).unwrap();
    loan_records::validate_write(Some(&loan()), &b).unwrap();
    let mut linked = b.clone();
    link_car_schedule(&mut linked, 50000);
    loan_records::validate_write(Some(&loan()), &linked).unwrap();
    for m in 1..=7 {
        let month = format!("2027-{m:02}");
        let end = match m {
            2 => 28,
            4 | 6 => 30,
            _ => 31,
        };
        let through = format!("{month}-{end}");
        let f = reports::forecast(&b, "2027-01-10", &through).unwrap();
        let calc = CalculationContext::new(&month, "2027-01-10").unwrap();
        let s = engine::calculate_in(&b, &month, &calc).unwrap();
        let c = &s.categories[0];

        assert_eq!(c.needed, 50000, "{month}");
        assert_eq!(f.ahead.planned.len(), m as usize);
        assert!(f.ahead.planned.iter().all(|e| e.amount == -50000));
        assert!(!f.incomplete);
        let scheduled = reports::forecast(&linked, "2027-01-10", &through).unwrap();
        let outflow = scheduled.balances["cash"]
            - scheduled.closing_balances["cash"]
            - scheduled.ahead.change.last().copied().unwrap();
        assert_eq!(outflow, 50000 * m, "linked schedule through {month}");
        assert!(!scheduled.incomplete);
    }
}

#[test]
fn rejecting_early_payments_removes_only_their_interest() {
    for (day, amount, due) in [
        ("2027-01-10", 70000, None),
        ("2026-12-28", 35000, Some("2027-01-20")),
        ("2027-01-10", 35000, Some("2027-02-20")),
        ("2027-01-10", 35000, Some("2027-03-20")),
        ("2027-02-20", 70000, None),
    ] {
        let base = loan();
        let mut params =
            json!({"id":"early","loanAccountId":"car","amount":amount,"date":day,"asOfDate":day});
        if let Some(d) = due {
            params["match"] = json!(d);
        }
        let r = commands::apply(base.clone(), "loanRecordPayment", &params).unwrap();
        let local = r.budget;
        let mut cloud = base.clone();
        for d in ["2027-01-20", "2027-02-20", "2027-03-20"] {
            if due.is_none() && d == "2027-03-20" {
                continue;
            }
            if due.is_some_and(|due| due != d) {
                continue;
            }
            cloud = run(
                cloud,
                "loanWaive",
                &json!({"loanAccountId":"car","id":format!("adj-{d}"),"dueDate":d,"component":"installment","amount":35000}),
            );
        }
        let rev = merge_reviewed(Some(&base), &local, &cloud, &ReviewedChoices::new()).unwrap();
        assert!(!rev.conflicts.is_empty());
        let choices = rev
            .conflicts
            .iter()
            .map(|c| {
                (
                    c.key.clone(),
                    ReviewedChoice {
                        side: "cloud".into(),
                        fingerprint: c.fingerprint.clone(),
                    },
                )
            })
            .collect();
        let result = merge_reviewed(Some(&base), &local, &cloud, &choices).unwrap();
        assert!(result.conflicts.is_empty());
        let owed = |b: &Budget| {
            loan_timeline::for_loan(b, "car", "2027-03-20")
                .unwrap()
                .owed()
        };

        assert_eq!(owed(&result.budget), owed(&cloud), "{day} {due:?}");
        assert_eq!(result.budget.transactions, cloud.transactions);
    }
}

#[test]
fn a_future_target_keeps_its_forecast_choice_across_merge_months() {
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/target-changes.json"
    )))
    .unwrap();
    for mo in ["2026-12", "2027-01"] {
        let mut data = fixture["cases"][0]["budget"].clone();
        data["calculationAsOfMonth"] = json!(mo);
        data["categories"][0]["goal"]["goal_day"] = json!(1);
        data["categories"][0]["forecastTreatment"] = json!("setAside");
        let base: Budget = serde_json::from_value(data).unwrap();
        let mut a = base.clone();
        let mut b = base.clone();
        a.categories[0].group = "New group".into();
        b.categories[0].name = "New rent".into();
        let result = merge_reviewed(Some(&base), &a, &b, &ReviewedChoices::new()).unwrap();

        assert_eq!(
            result.budget.categories[0].extra.get("forecastTreatment"),
            Some(&json!("setAside"))
        );
        assert!(result.conflicts.is_empty());
    }
}

#[test]
fn a_promoted_payee_does_not_restart_the_transaction_cursor() {
    let mut b: Budget = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/search-sample.json"
    )))
    .unwrap();
    for row in &mut b.transactions {
        row.payee = "Starling".into()
    }
    let s = Sessions::default();
    let ctx = search_context(1);
    let session = s
        .open(&ctx, ClientSources::default(), Some((b, Default::default())))
        .unwrap()
        .session;
    assert_eq!(
        s.wait(&session, Duration::from_secs(8)).unwrap(),
        SourceState::Complete
    );
    let mut q = SearchRequest {
        session,
        request: 1,
        text: "starling".into(),
        scope: Scope::Transactions,
        page_size: Some(1),
        ..Default::default()
    };
    let mut seen = std::collections::HashSet::new();
    for n in 1..=5 {
        q.request = n;
        let p = s.query(&ctx, &q).unwrap();

        assert_eq!(p.best.is_some(), n == 1);
        assert_eq!(p.groups.len(), 1);
        assert_eq!(p.groups[0].hits.len(), 1);
        assert!(seen.insert(p.groups[0].hits[0].key.clone()));
        assert_eq!(p.next_cursor.is_some(), n < 5);
        q.cursor = p.next_cursor;
    }
}

#[test]
fn lightweight_fresh_start_retains_subcategories_and_holdings() {
    let source: Budget = serde_json::from_value(json!({
        "schemaVersion":3,"name":"Source","currency":"USD",
        "accounts":[
            {"id":"cash","name":"Checking","kind":"cash","archived":false,"openingBalance":50000},
            {"id":"broker","name":"Brokerage","kind":"tracking","archived":false,"accountType":"investment","openingBalance":10000}
        ],
        "assignments":[],
        "categories":[{"id":"food","group":"Bills","name":"Food","target":0}],
        "subcategories":[{"id":"tea","categoryId":"food","name":"Tea"}],
        "transactions":[{"id":"pending","date":"2000-02-01","accountId":"cash","amount":-250,
            "payee":"Cafe","memo":"","status":"uncleared",
            "splits":[{"amount":-250,"categoryId":"food","subcategoryId":"tea"}]}],
        "investments":[{"accountId":"broker","source":"ibkr","sourceAccount":"U1","asOf":"2000-02-01",
            "currency":"USD","rate":"1","total":10000,"cash":[],"syncedAt":"",
            "positions":[{"symbol":"EXAMPLE","name":"Example Fund","kind":"FUND","currency":"USD",
                "quantity":"1","price":"100","value":10000,"cost":9000,"gain":1000}],
            "values":[["2000-01-01",9000],["2000-02-01",10000]]}]
    })).unwrap();
    let native = urbudget_core::fresh_start::create(&source, "New", "2000-03-01").unwrap();
    let mut light = native.clone();
    light.extra.remove("investments");
    light.extra.remove("subcategories");
    let desktop = urbudget_core::fresh_start::prepare(light, &source).unwrap();
    assert_eq!(desktop.extra["investments"], native.extra["investments"]);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fresh.sqlite3");
    {
        let mut store = Store::open(&path).unwrap();
        let token = store.status().unwrap().token;
        store.save(&desktop, &token).unwrap();
    }
    let reopened = Store::open(&path).unwrap().load().unwrap().budget;
    let child = &reopened.extra["subcategories"][0];
    let split = &reopened.transactions[0].splits[0];
    assert_eq!(child["name"], "Tea");
    assert_eq!(child["id"], split.extra["subcategoryId"]);
    assert_eq!(child["categoryId"], split.category_id.as_deref().unwrap());
    let held = &reopened.extra["investments"][0];
    assert_eq!(held["positions"][0]["symbol"], "EXAMPLE");
    assert_eq!(held["values"], json!([["2000-02-01", 10000]]));
    assert_eq!(
        source.extra["investments"][0]["values"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn french_register_recognizes_the_mobile_partial_reimbursement_label() {
    use urbudget_core::i18n::{with_language, Language};
    use urbudget_core::search::{
        matcher::RegisterIndex,
        query::{Query, ResolvedQuery},
    };
    let fixture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/search-register.json"
    )))
    .unwrap();
    let b: Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
    let ix = RegisterIndex::prepare(&b);
    for term in ["remboursés", "reimbursed"] {
        let q: Query = serde_json::from_value(json!({"text":term})).unwrap();
        let rq = ResolvedQuery::resolve(&q, "", "2026-12-17", ix.format()).unwrap();
        let hits = with_language(Language::French, || ix.hits(&rq, &ix.query(&rq)));

        assert_eq!(hits.len(), 2, "{term}");
    }
}

#[test]
fn a_completed_index_rejects_a_patch_based_on_an_older_draft() {
    let b: Budget = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/search-sample.json"
    )))
    .unwrap();
    let mut first = b.clone();
    first.transactions[0].memo = "albatross".into();
    let mut second = b.clone();
    second.transactions[1].memo = "kookaburra".into();
    let p1 = Patch::diff(&b, &first);
    let p2 = Patch::diff(&b, &second);
    let s = Sessions::default();
    let id = s
        .open(&search_context(1), ClientSources::default(), Some((b, Default::default())))
        .unwrap()
        .session;
    let ready = || {
        assert_eq!(
            s.wait(&id, Duration::from_secs(10)).unwrap(),
            SourceState::Complete
        )
    };
    ready();
    s.refresh(&id, &search_context(2), Some(p1), Some(("same", 1)), || {
        Ok(Some((first, Default::default())))
    })
    .unwrap();
    ready();
    // Both clients' patches were derived from generation 1. The second draft reverted memo 0.
    s.refresh(&id, &search_context(3), Some(p2), Some(("same", 1)), || {
        Ok(Some((second, Default::default())))
    })
    .unwrap();
    ready();
    for (n, word) in ["albatross", "kookaburra"].iter().enumerate() {
        let page = s
            .query(
                &search_context(3),
                &SearchRequest {
                    session: id.clone(),
                    request: 1 + n as u64,
                    text: word.to_string(),
                    group: Some(GroupKind::Transactions),
                    ..Default::default()
                },
            )
            .unwrap();

        assert_eq!(page.groups.iter().map(|g| g.hits.len()).sum::<usize>(), n);
    }
}

#[test]
fn report_destinations_reject_missing_children_even_without_a_parent() {
    let b: Budget = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/fixtures/search-sample.json"
    )))
    .unwrap();
    let s = Sessions::default();
    let ctx = search_context(1);
    let cat = b.categories[0].id.clone();
    let session = s
        .open(&ctx, ClientSources::default(), Some((b, Default::default())))
        .unwrap()
        .session;
    assert_eq!(
        s.wait(&session, Duration::from_secs(8)).unwrap(),
        SourceState::Complete
    );
    for category_id in [None, Some(cat)] {
        let alone = category_id.is_none();
        let d = urbudget_core::search::registry::to(
            "report.spending.categories",
            DestinationArgs {
                category_id,
                subcategory_id: Some("missing-123".into()),
                ..Default::default()
            },
        );
        let r = s.resolve(&session, &ctx, d).unwrap();

        assert!(!r.valid, "child alone = {alone}");
    }
}

#[test]
fn keeping_a_rematch_against_deletion_still_reviews_the_waiver() {
    let base = run(
        loan(),
        "loanRecordPayment",
        &json!({"id":"old","loanAccountId":"car","amount":35000,"date":"2027-01-16","asOfDate":"2027-01-16","match":"principal"}),
    );
    let a = run(
        base.clone(),
        "loanRematch",
        &json!({"transactionId":"old","loanAccountId":"car","match":"2027-01-20"}),
    );
    let mut deleted = base.clone();
    deleted.transactions.retain(|t| t.id != "old");
    let b = run(
        deleted,
        "loanWaive",
        &json!({"loanAccountId":"car","id":"adj-other","dueDate":"2027-01-20","component":"installment","amount":35000}),
    );
    for (local, cloud, side) in [(&a, &b, "local"), (&b, &a, "cloud")] {
        let rev = merge_reviewed(Some(&base), local, cloud, &ReviewedChoices::new()).unwrap();
        let choices = rev
            .conflicts
            .iter()
            .filter(|c| !c.key.starts_with("period/"))
            .map(|c| {
                (
                    c.key.clone(),
                    ReviewedChoice {
                        side: side.into(),
                        fingerprint: c.fingerprint.clone(),
                    },
                )
            })
            .collect();
        let result = merge_reviewed(Some(&base), local, cloud, &choices).unwrap();

        assert!(result
            .conflicts
            .iter()
            .any(|c| c.key.starts_with("period/")));
    }
}
