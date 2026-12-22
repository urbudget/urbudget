use super::*;
use crate::domain::{Account, AccountKind, Category};
use serde_json::json;

fn category(id: &str) -> Category {
    Category { extra: Default::default(), id: id.into(), name: id.into(), group: "Bills".into(), target: 0 }
}

/// Three schedules in shapes other writers left: every field this version fills in left out or
/// null somewhere, and fields it doesn't know at each level (one null, one a float).
fn odd_schedules() -> Value {
    json!([
        {"id": "odd", "nextDate": "2026-11-01", "anchorDate": "2026-11-01", "frequency": "monthly",
         "futureField": {"nested": [1, 2.5, null], "flag": true}, "nullField": null,
         "transaction": {"id": "odd-t", "date": "2026-11-01", "accountId": "cash", "payee": "Landlord", "memo": "",
            "amount": -100000, "status": "uncleared", "transferStatus": null, "futureTemplate": "kept",
            "splits": [{"categoryId": "coffee", "amount": -100000, "futureLine": [true]}]}},
        {"id": "split", "anchorDate": "2026-11-05", "frequency": "monthly", "paused": false,
         "transaction": {"id": "split-t", "date": "2026-11-05", "accountId": "cash", "payee": "Gym", "memo": "m",
            "amount": -5000, "status": "uncleared", "transferAccountId": null,
            "splits": [{"categoryId": "food", "amount": -3000}, {"amount": -2000, "payee": "Landlord"}]}},
        {"id": "done", "nextDate": null, "anchorDate": "2026-10-01", "frequency": "never", "paused": true,
         "transaction": {"id": "done-t", "date": "2026-10-01", "accountId": "cash", "payee": "", "memo": "",
            "amount": 700, "status": "cleared",
            "splits": [{"categoryId": null, "unassigned": true, "amount": 700}]}},
    ])
}

fn schedule_budget() -> Budget {
    let mut b = crate::test_support::sample();
    b.categories.push(category("coffee"));
    b.extra.insert("schedules".into(), odd_schedules());
    crate::domain::validate(&b).unwrap();
    b
}

/// Two loans in shapes other writers left, and one this version can't read.
fn odd_loans() -> Value {
    let mut plan = crate::loan_records::tests::plan();
    plan["payoffBy"] = Value::Null;
    plan["futureKey"] = json!({"kept": [1.5]});
    json!([
        {"accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 35000,
         "monthlyFees": 0, "futureTerms": {"x": null}, "payoffPlan": plan},
        {"accountId": "bike", "categoryId": "coffee", "annualRateBasisPoints": 500, "monthlyPayment": 10000,
         "monthlyFees": 0, "rateHistory": [{"month": "2027-01", "annualRateMilliPercent": 4000, "futureRate": true}],
         "periodAdjustments": []},
        {"accountId": 7, "damaged": true},
    ])
}

fn loan_budget() -> Budget {
    let mut b = crate::loan_records::tests::planned(crate::loan_records::tests::plan());
    b.accounts.push(Account {
        extra: Default::default(), id: "bike".into(), name: "Bike loan".into(),
        kind: AccountKind::Tracking, opening_balance: -300_000, archived: false,
    });
    b.categories.push(category("coffee"));
    b.extra.insert("loans".into(), odd_loans());
    b
}

#[test]
fn every_stored_shape_reads_and_writes_back_byte_for_byte() {
    let b = schedule_budget();
    let mut copy = b.clone();
    put_schedules(&mut copy, &schedules(&b).unwrap().unwrap());
    assert_eq!(copy.extra["schedules"], odd_schedules());
    // Why writes don't use the reader's shape: it fills in what was left out.
    let read = json!(crate::schedules::read(&b).unwrap());
    assert_ne!(read, odd_schedules());
    assert_eq!((read[0]["paused"].clone(), read[0]["transaction"]["transferAccountId"].clone()), (json!(false), Value::Null));

    let mut b = loan_budget();
    for index in 0..2 {
        let loan = loan(&b, index).unwrap();
        put_loan(&mut b, index, &loan).unwrap();
    }
    assert!(loan(&b, 2).is_none(), "a damaged entry doesn't read");
    each_loan(&mut b, |_| {});
    assert_eq!(b.extra["loans"], odd_loans());
    // A new loan is the shape the first plan save always wrote.
    assert_eq!(json!(StoredLoan::new("van")), json!({"accountId": "van", "categoryId": "", "annualRateBasisPoints": 0,
        "monthlyPayment": 0, "monthlyFees": 0, "rateHistory": []}));
    assert_eq!(push_loan(&mut b, &StoredLoan::new("van")), Some(3));
}

/// Each schedule write through the workflows changes only the fields it sets: the record's other
/// fields, and every other record, save as they were.
#[test]
fn a_schedule_write_changes_only_what_it_sets() {
    let b = schedule_budget();
    let run = |action: Value| crate::workflows::apply(b.clone(), &action).unwrap().extra["schedules"].clone();
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut expected = odd_schedules();
        change(&mut expected);
        expected
    };

    let got = run(json!({"type": "changeSchedule", "id": "odd", "amount": -120000, "category": "food", "payee": "Owner",
        "frequency": "monthly", "nextDate": "2026-12-01"}));
    assert_eq!(got, changed(&|e| {
        let odd = &mut e[0];
        odd["nextDate"] = json!("2026-12-01");
        odd["transaction"]["date"] = json!("2026-12-01");
        odd["transaction"]["amount"] = json!(-120000);
        odd["transaction"]["payee"] = json!("Owner");
        odd["transaction"]["splits"][0]["amount"] = json!(-120000);
        odd["transaction"]["splits"][0]["categoryId"] = json!("food");
        odd["transaction"]["splits"][0]["unassigned"] = json!(false);
    }));
    let got = run(json!({"type": "changeSchedule", "id": "odd", "category": null}));
    assert_eq!(got, changed(&|e| {
        e[0]["transaction"]["splits"][0]["categoryId"] = Value::Null;
        e[0]["transaction"]["splits"][0]["unassigned"] = json!(true);
    }));
    assert_eq!(run(json!({"type": "setSchedulePaused", "id": "odd", "paused": true})), changed(&|e| e[0]["paused"] = json!(true)));
    assert_eq!(run(json!({"type": "deleteSchedule", "id": "split"})),
        changed(&|e| { e.as_array_mut().unwrap().remove(1); }));
    assert_eq!(run(json!({"type": "saveSchedule", "schedule": {"id": "odd", "futureField": "replaced"}})),
        changed(&|e| e[0]["futureField"] = json!("replaced")));
    let mut copy = odd_schedules()[2].clone();
    copy["id"] = json!("copy");
    assert_eq!(run(json!({"type": "saveSchedule", "schedule": copy.clone()})),
        changed(&|e| e.as_array_mut().unwrap().push(copy.clone())));
    assert_eq!(run(json!({"type": "renamePayee", "from": "Landlord", "to": "Owner"})), changed(&|e| {
        e[0]["transaction"]["payee"] = json!("Owner");
        e[1]["transaction"]["splits"][1]["payee"] = json!("Owner");
    }));
    assert_eq!(run(json!({"type": "deleteCategory", "id": "coffee", "replacement": "food"})), changed(&|e| {
        e[0]["transaction"]["splits"][0]["categoryId"] = json!("food");
        e[0]["transaction"]["splits"][0]["unassigned"] = json!(false);
    }));
}

/// Writers that change schedules in the reader's shape (entering, moving a later transaction
/// ahead, the loan and import writes) keep the stored form of every field they left alone.
#[test]
fn a_schedule_changed_in_the_readers_shape_keeps_the_rest_as_stored() {
    let b = schedule_budget();
    let mut list = crate::schedules::read(&b).unwrap();
    list[1].paused = true;
    list[0].extra.insert("loanPauseReason".into(), json!("manual"));
    list[2].transaction.splits[0].category_id = Some("food".into());
    let mut new = list[2].clone();
    new.id = "new".into();
    list.push(new.clone());
    let mut saved = b.clone();
    save_read(&mut saved, &list);
    let mut expected = odd_schedules();
    expected[1]["paused"] = json!(true);
    expected[0]["loanPauseReason"] = json!("manual");
    expected[2]["transaction"]["splits"][0]["categoryId"] = json!("food");
    expected.as_array_mut().unwrap().push(json!(new));
    assert_eq!(saved.extra["schedules"], expected);

    // Passing over one occurrence moves its next date; a schedule with no next date (one stored
    // without one, a one-time one done) goes, as entering always did.
    let mut skipped = b.clone();
    crate::schedules::apply(&mut skipped, "2026-11-01", Some("odd"), None, true).unwrap();
    let mut expected = odd_schedules();
    expected[0]["nextDate"] = json!("2026-12-01");
    expected.as_array_mut().unwrap().truncate(1);
    assert_eq!(skipped.extra["schedules"], expected);

    // A transaction entered for a later day becomes a schedule of its own, written whole.
    let mut later = b.clone();
    let mut t = crate::test_support::purchase();
    (t.id, t.date, t.status) = ("later".into(), "2026-12-15".into(), crate::domain::Cleared::Uncleared);
    later.transactions.push(t);
    assert_eq!(crate::schedules::schedule_future(&mut later, "2026-10-20").unwrap(), 1);
    let after = later.extra["schedules"].as_array().unwrap();
    assert_eq!((&after[..3], after[3]["id"].clone(), after[3]["paused"].clone()), (odd_schedules().as_array().unwrap().as_slice(), json!("later"), json!(false)));
}

#[test]
fn marking_an_imported_template_changes_only_that_line() {
    let mut b = schedule_budget();
    b.extra["schedules"][2]["transaction"]["splits"][0].as_object_mut().unwrap().remove("unassigned");
    let before = b.extra["schedules"].clone();
    b.extra.insert("sourceExport".into(), json!({"data": {"plan": {"categories": [{"id": "food", "name": "Food"}]}}}));
    b.extra.insert("scheduledTransactions".into(), json!([{"id": "done", "category_id": "food"}]));
    crate::ynab::normalize_import_metadata(&mut b);
    let mut expected = before;
    expected[2]["transaction"]["splits"][0]["unassigned"] = json!(false);
    assert_eq!(b.extra["schedules"], expected);
}

/// Each loan write changes only the fields it sets; the plan is kept as written (its null and
/// unknown key included), and the other entries, a damaged one too, save as they were.
#[test]
fn a_loan_write_changes_only_what_it_sets() {
    let b = loan_budget();
    let run = |b: &Budget, method: &str, p: Value| crate::commands::apply(b.clone(), method, &p).unwrap().budget;
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut expected = odd_loans();
        change(&mut expected);
        expected
    };

    let waived = run(&b, "loanWaive", json!({"loanAccountId": "car", "id": "adj-1", "dueDate": "2027-01-20",
        "component": "installment", "amount": 100}));
    let added = waived.extra["loans"][0]["periodAdjustments"].clone();
    assert_eq!(added[0]["id"], "adj-1");
    assert_eq!(waived.extra["loans"], changed(&|e| e[0]["periodAdjustments"] = added.clone()));
    let restored = run(&waived, "loanRestoreWaiver", json!({"loanAccountId": "car", "id": "adj-1"}));
    assert_eq!(restored.extra["loans"], odd_loans(), "the emptied list goes, as it was before");

    let terms = json!({"categoryId": "auto", "annualRateBasisPoints": 700, "monthlyPayment": 36000, "monthlyFees": 500,
        "rateHistory": [{"month": "2027-02", "annualRateMilliPercent": 7000}]});
    let saved = run(&b, "loanSavePlan", json!({"accountId": "car", "terms": terms}));
    assert_eq!(saved.extra["loans"], changed(&|e| {
        for (key, value) in terms.as_object().unwrap() {
            e[0][key] = value.clone();
        }
    }));
    let mut plan = odd_loans()[0]["payoffPlan"].clone();
    plan["acceptedMonthly"] = json!(46000);
    let saved = run(&b, "loanSavePlan", json!({"accountId": "car", "plan": plan}));
    assert_eq!(saved.extra["loans"], changed(&|e| e[0]["payoffPlan"] = plan.clone()));

    let moved = crate::workflows::apply(b.clone(), &json!({"type": "deleteCategory", "id": "coffee", "replacement": "food"})).unwrap();
    assert_eq!(moved.extra["loans"], changed(&|e| e[1]["categoryId"] = json!("food")));
}
