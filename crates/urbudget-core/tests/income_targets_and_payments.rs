//! What the Forecast, the widgets, targets, Quick assign and the card and loan payment forms say,
//! and that saving agrees with it: expected income and paydays, target edits and reductions, card
//! payment quotes and loan installments. Synthetic budgets in cents, as January 2027; the loan
//! budget is shared/fixtures/loan-writes.json.
mod common;

use common::january::*;
use serde_json::{json, Value};
use urbudget_core::{
    commands,
    domain::{self, Budget},
    engine, workflows,
};

fn compare(b: &Budget) -> Option<(String, i64)> {
    let w = urbudget_core::widgets::snapshot(b, "2027-01-02")
        .unwrap()
        .income
        .map(|i| (i.date, i.amount));
    let f = urbudget_core::reports::forecast(b, "2027-01-02", "2027-01-31").unwrap();
    if let Some((date, amount)) = &w {
        if date.starts_with(M) {
            assert!(
                f.events
                    .iter()
                    .any(|e| &e.date == date && e.amount == *amount)
                    || f.ahead
                        .planned
                        .iter()
                        .any(|e| &e.date == date && e.amount == *amount)
            );
        } else {
            assert!(!f.ahead.planned.iter().any(|e| e.amount > 0));
        }
    }
    w
}
fn payment_pair(b: &Budget, params: &Value) -> (bool, bool, String) {
    use urbudget_core::commands;
    let mut read = params.clone();
    read["accountId"] = read["loanAccountId"].take();
    read["from"] = read["fromAccountId"].take();
    let preview = commands::read(b, "loanPaymentPreview", &read);
    let save = commands::apply(b.clone(), "loanRecordPayment", params);
    let quoted = preview
        .as_ref()
        .ok()
        .is_some_and(|p| p["payment"].is_object());
    let detail = format!(
        "preview={:?} save={:?}",
        preview.as_ref().map(|p| p["unavailable"].clone()),
        save.as_ref().err()
    );
    (quoted, save.is_ok(), detail)
}
fn pay(id: &str, date: &str, n: i64) -> Value {
    json!({"loanAccountId":"car","fromAccountId":"cash","amount":n,"date":date,"asOfDate":date,"id":id,"match":"2027-01-20"})
}
#[test]
fn entered_paycheck() {
    let mut b = cash();
    b.extra.insert("expectedIncome".into(), json!(50000));
    b.extra.insert("payday".into(), json!(25));
    assert_eq!(compare(&b), Some(("2027-01-25".into(), 50000)));
    row(&mut b, "pay1", "2027-01-17", 50000);
    let w = compare(&b);
    b.transactions[0].date = "2027-01-01".into();
    assert_eq!(compare(&b), Some(("2027-02-25".into(), 50000)));
    assert_eq!(w, Some(("2027-01-17".into(), 50000)));
}
#[test]
fn multiple_scheduled_receipts_share_the_monthly_estimate() {
    let mut b = cash();
    b.extra.insert("expectedIncome".into(), json!(50000));
    b.extra.insert("payday".into(), json!(5));
    let due = |id: &str, date: &str, amount: i64| {
        json!({
            "id":id, "nextDate":date, "anchorDate":date, "frequency":"monthly", "paused":false,
            "transaction":{"id":format!("tx-{id}"), "accountId":"cash", "date":date, "payee":"Work", "memo":"",
                "amount":amount, "status":"uncleared", "splits":[{"categoryId":null,"amount":amount}]}
        })
    };
    b.extra.insert(
        "schedules".into(),
        json!([
            due("first", "2027-01-15", 20000),
            due("second", "2027-01-28", 20000)
        ]),
    );
    assert_eq!(compare(&b), Some(("2027-01-05".into(), 10000)));
    row(&mut b, "extra", "2027-01-09", 10000);
    assert_eq!(compare(&b), Some(("2027-01-09".into(), 10000)));
}
#[test]
fn visible_month_funding_uses_the_row_reduction_and_excludes_hidden_categories() {
    let mut b = cash();
    b.categories[0].target = 30000;
    assign(&mut b, 40000);
    cat(&mut b, "hidden", 20000);
    b.categories[1].extra.insert("hidden".into(), json!(true));
    let summary = engine::calculate_at(&b, M, M).unwrap();
    let f = &summary.month_funding;
    assert_eq!(
        (f.targets, f.met, f.required, f.funded, f.month_targets),
        (1, 1, 30000, 30000, 30000)
    );
    assert_eq!((f.extra_count, f.extra, f.needed), (1, 10000, 0));
    assert_eq!(f.extra, summary.categories[0].removable_surplus);
}
#[test]
fn estimated_paycheck() {
    let mut b = cash();
    for (id, d) in [("one", "2026-11-05"), ("two", "2026-12-05")] {
        row(&mut b, id, d, 50000);
    }
    b.extra.insert("expectedIncome".into(), json!(50000));
    row(&mut b, "other", "2027-01-01", 50000);
    b.transactions.last_mut().unwrap().payee = "Bonus".into();
    let w = compare(&b);
    b.extra.insert("payday".into(), json!(5));
    let typed = compare(&b);
    assert_eq!(w, typed);
    assert_eq!(typed, Some(("2027-02-05".into(), 50000)));
}
#[test]
fn future_goal_amount() {
    let mut b = cash();
    let g = json!({"goal_type":"MF","goal_creation_month":"2026-12-01","goal_target":100000,"provider":{"field":8}});
    b = workflows::apply(
        b,
        &json!({"type":"setTarget","categoryId":"food","target":10000,"goal":g}),
    )
    .unwrap();
    b=workflows::apply(b,&json!({"type":"setTargetChange","categoryId":"food","from":"2027-02","target":17500,"goal":g})).unwrap();
    let c = urbudget_core::targets::for_month(&b.categories[0], "2027-02");
    let s = engine::calculate_at(&b, "2027-02", M).unwrap();
    assert_eq!(s.categories[0].needed, 17500);
    assert_eq!(c.extra["goal"]["provider"]["field"], 8);
    assert_eq!(c.extra["goal"]["goal_target"], json!(c.target * 10));
}
#[test]
fn card_quote_changed() {
    // Model two distinct forms. Retrying a stable request ID must still work.
    // Only the quoted whole-balance path should require reconfirmation.
    use urbudget_core::accounts::{card_payment, card_payment_preview, CardPayment};
    let mut b = cash();
    card(&mut b);
    b.accounts[1].opening_balance = -50000;
    b.assignments.push(
        serde_json::from_value(json!({"categoryId":"pay","amount":50000,"month":M})).unwrap(),
    );
    let quote = |b: &Budget| card_payment_preview(b, "card", Some("cash"), Some(M)).unwrap();
    let before = quote(&b);
    let payment = |id: &str, n: i64| -> CardPayment {
        serde_json::from_value(json!({"id":id,"cardId":"card","fromId":"cash","date":"2027-01-05","amount":n,"revision":before.revision})).unwrap()
    };
    let after = card_payment(b.clone(), payment("on-other-device", 50000)).unwrap();
    let now = quote(&after);
    assert_eq!((before.owed, before.aside), (50000, Some(50000)));
    assert_eq!((now.owed, now.aside), (0, Some(0)));
    assert_ne!(now.revision, before.revision);
    let repeat = card_payment(after.clone(), payment("on-other-device", 50000)).unwrap();
    assert_eq!(repeat.transactions.len(), 1);
    let mut changed = b.clone();
    changed.assignments[0].amount = 10000;
    assert_ne!(quote(&changed).revision, before.revision);
    assert!(card_payment(changed, payment("assignment-change", 50000)).is_err());
    let mut wrong = payment("wrong", 123);
    wrong.choice = Some(urbudget_core::accounts::PaymentChoice::Balance);
    assert!(card_payment(b.clone(), wrong.clone()).is_err());
    wrong.choice = Some(urbudget_core::accounts::PaymentChoice::Other);
    wrong.amount = 60000;
    assert!(card_payment(b.clone(), wrong.clone()).is_ok());
    wrong.revision = None;
    assert!(card_payment(b.clone(), wrong).is_err());
    let mut renamed = b;
    renamed.accounts[1].name = "Different".to_owned();
    assert!(card_payment(renamed, payment("from-form", 50000)).is_err());
    let second = card_payment(after, payment("from-form", 50000));
    assert!(second.is_err());
}
#[test]
fn planned_payment_matrix() {
    let original = loan();
    let mut dif = vec![];
    let mut counted = 0;
    let mut valid = 0;
    for paid in [0, 12000, 45000] {
        let b = if paid == 0 {
            original.clone()
        } else {
            urbudget_core::commands::apply(original.clone(),"loanRecordPayment",&json!({"id":"first","loanAccountId":"car","fromAccountId":"cash","date":"2027-01-16","asOfDate":"2027-01-16","amount":paid})).unwrap().budget
        };
        for date in ["2027-01-04", "2027-01-20", "2027-02-28", "2027-03-03"] {
            for how in [
                Value::Null,
                json!("2027-01-20"),
                json!("2027-02-20"),
                json!("principal"),
            ] {
                for amount in [1, 9999, 35000, 45000, 45001, 110000] {
                    for day in ["2027-01-16", date] {
                        let p = json!({"loanAccountId":"car","fromAccountId":"cash","amount":amount,"date":date,"asOfDate":day,"id":"second","match":how});
                        let (q, s, d) = payment_pair(&b, &p);
                        counted += 1;
                        if q {
                            valid += 1;
                        }
                        if q != s {
                            dif.push(format!(
                                "paid={paid} {date} {day} {amount} {how} quoted={q} saved={s} {d}"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert_eq!((counted, valid), (576, 384));
    assert!(dif.is_empty(), "{dif:?}");
}
#[test]
fn unavailable_category() {
    let b = loan();
    let p = json!({"loanAccountId":"car","fromAccountId":"cash","amount":45000,"date":"2027-01-20","asOfDate":"2027-01-20","id":"payment1","categoryId":"no-longer-here"});
    let mut split = p.clone();
    split["categoryId"] = b.extra["loans"][0]["categoryId"].clone();
    split["costs"] = json!([{"component":"interest","amount":100,"categoryId":"missing"}]);
    let mut closed = split.clone();
    closed["costs"] = json!([]);
    let mut closed_budget = b.clone();
    closed_budget
        .accounts
        .iter_mut()
        .find(|a| a.id == "cash")
        .unwrap()
        .archived = true;
    for (budget, request) in [(&b, &p), (&b, &split), (&closed_budget, &closed)] {
        let (quoted, saved, detail) = payment_pair(budget, request);
        assert!(!quoted && !saved, "{detail}");
    }
}
#[test]
fn reduction_limits() {
    let mut n = 0;
    let mut positive = 0;
    for goal in [
        json!({"goal_type":"MF"}),
        json!({"goal_type":"TB"}),
        json!({"goal_type":"TBD","goal_target_date":"2027-04-28"}),
        json!({"goal_type":"NEED","goal_cadence":2,"goal_cadence_frequency":1,"goal_day":3}),
        json!({"goal_type":"NEED","goal_cadence":2,"goal_cadence_frequency":2,"goal_day":4,"goal_needs_whole_amount":false}),
        json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_needs_whole_amount":false}),
        json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_target_date":"2027-03-12"}),
        json!({"goal_type":"NEED","goal_cadence":13,"goal_cadence_frequency":1,"goal_target_date":"2027-04-01","goal_needs_whole_amount":false}),
        json!({"goal_type":"NEED","goal_cadence":0,"goal_target_date":"2027-01-20"}),
    ] {
        for prior in [0, 5000, 15000] {
            for assigned in [1, 3333, 5000, 10000, 15001, 30000, 59999] {
                for spent in [0, 3000, 12000, 40000] {
                    for snooze in [false, true] {
                        let mut b = cash();
                        b.categories[0].target = 10000;
                        let mut g = goal.clone();
                        g["goal_creation_month"] = json!("2026-12-01");
                        if snooze {
                            g["goal_snoozed_at"] = json!("2027-01-01");
                        }
                        b.categories[0].extra.insert("goal".into(), g);
                        b.assignments.push(
                            serde_json::from_value(
                                json!({"month":"2026-12","categoryId":"food","amount":prior}),
                            )
                            .unwrap(),
                        );
                        assign(&mut b, assigned);
                        if spent > 0 {
                            row(&mut b, "debit", "2027-01-03", -spent);
                        }
                        let before = engine::calculate_at(&b, M, M).unwrap();
                        let removable = before.categories[0].removable_surplus;
                        let after=workflows::apply(b.clone(),&json!({"type":"autoAssign","mode":"reduceOverfunding","month":M,"categories":["food"],"limitToAvailable":true})).unwrap();
                        let after_summary = engine::calculate_at(&after, M, M).unwrap();
                        assert_eq!(after_summary.categories[0].assigned, assigned - removable);
                        assert_eq!(after_summary.categories[0].removable_surplus, 0);
                        if removable > 0 {
                            positive += 1;
                            let mut active = after;
                            active.categories[0]
                                .extra
                                .get_mut("goal")
                                .unwrap()
                                .as_object_mut()
                                .unwrap()
                                .remove("goal_snoozed_at");
                            let safe = |v: &Budget| {
                                let sum = engine::calculate_at(v, M, M).unwrap();
                                let c = &sum.categories[0];
                                c.needed == 0
                                    && c.available >= 0
                                    && (goal["goal_type"] != "TB" || c.available >= 10000)
                            };
                            assert!(
                                safe(&active),
                                "reduction created a hole {goal} {prior} {assigned} {spent}"
                            );
                            if assigned > removable {
                                active
                                    .assignments
                                    .iter_mut()
                                    .find(|a| a.month == M)
                                    .unwrap()
                                    .amount -= 1;
                                assert!(
                                    !safe(&active),
                                    "a cent still free {goal} {prior} {assigned} {spent}"
                                );
                            }
                        }
                        n += 1;
                    }
                }
            }
        }
    }
    assert_eq!((n, positive), (1512, 740));
}
#[test]
fn timestamp_boundary() {
    let stamps = [
        "2027-02-03",
        "2027-02-03T09:30:00Z",
        "2027-02-03T25:00:00",
        "2027-02-03t09:30:00z",
        "2027-02-03 09:30:00+00:00",
        "2027-02-03T09:30:00.000",
    ];
    for stamp in stamps {
        let mut b = cash();
        b.categories[0].target = 10000;
        b.categories[0].extra.insert("targetChanges".into(),json!([{"from":"2027-02","target":17500,"goal":{"goal_type":"MF","goal_snoozed_at":stamp}}]));
        let result = engine::calculate_at(&b, "2027-03", M).unwrap();
        let target = urbudget_core::targets::for_month(&b.categories[0], "2027-03").target;
        assert_eq!(target, result.categories[0].needed);
        let versions = result.categories[0].target_versions.as_ref().unwrap();
        if stamp.contains("T25:") {
            assert!(versions.is_empty());
            assert_eq!(target, 10000);
        } else {
            assert_eq!(target, 17500);
            assert_eq!(versions.len(), 1);
            assert_eq!(versions[0].goal.as_ref().unwrap()["goal_snoozed_at"], stamp);
        }
        assert_eq!(result.month_funding.required, target);
        assert_eq!(result.month_funding.needed, target);
    }
}
#[test]
fn repeated_installment() {
    let b = commands::apply(
        loan(),
        "loanRecordPayment",
        &pay("first", "2027-01-20", 45000),
    )
    .unwrap()
    .budget;
    let p = pay("second", "2027-01-21", 45000);
    let mut read = p.clone();
    read["accountId"] = read["loanAccountId"].take();
    read["from"] = read["fromAccountId"].take();
    let view = commands::read(&b, "loanPaymentPreview", &read).unwrap_err();
    let err = commands::apply(b, "loanRecordPayment", &p).err().unwrap();
    assert_eq!(view, err);
}
#[test]
fn short_february() {
    let mut b = loan();
    b.accounts[1].opening_balance = -70000;
    let l = &mut b.extra.get_mut("loans").unwrap()[0];
    l["annualRateBasisPoints"] = json!(0);
    let p = &mut l["payoffPlan"];
    p["effectiveMonth"] = json!("2027-02");
    p["firstDueDate"] = json!("2027-02-28");
    p["dueDay"] = json!(31);
    p["acceptedMonthly"] = json!(35000);
    domain::validate(&b).unwrap();
    let args =
        json!({"accountId":"car","accountIds":["car"],"asOfDate":"2027-02-01","limit":35000});
    for method in ["loanCompare", "loanSummary", "loanSchedule"] {
        let q = commands::read(&b, method, &args).unwrap();
        let date = if method == "loanCompare" {
            &q["debts"][0]["payoffDate"]
        } else {
            &q["current"]["payoffDate"]
        };
        assert_eq!(date, "2027-03-31", "{method}");
    }
}
#[test]
fn extra_payment() {
    let b = loan();
    for (n, date) in [
        (45000, "2027-01-20"),
        (50000, "2027-01-20"),
        (45000, "2027-02-02"),
    ] {
        let p = pay("pmt", date, n);
        let mut read = p.clone();
        read["accountId"] = read["loanAccountId"].take();
        read["from"] = read["fromAccountId"].take();
        let view = commands::read(&b, "loanPaymentPreview", &read).unwrap();
        let after = commands::apply(b.clone(), "loanRecordPayment", &p)
            .unwrap()
            .budget;
        let tx = after.transactions.iter().find(|t| t.id == "pmt").unwrap();
        let due = &view["payment"]["applied"];
        let principal = if date == "2027-02-02" {
            10000
        } else {
            n - 45000
        };
        assert_eq!(due["principal"], principal);
        assert_eq!(tx.extra["loanAllocations"][0]["amount"], n - principal);
        println!(
            "{} {} view {} saved {}",
            n, date, view["payment"], tx.extra["loanAllocations"]
        );
    }
}
#[test]
fn payday() {
    let mut b = cash();
    row(&mut b, "pay1", "2026-11-05", 50000);
    row(&mut b, "pay2", "2026-12-05", 50000);
    for day in [25, 0] {
        b.extra.insert("expectedIncome".into(), json!(50000));
        b.extra.insert("payday".into(), json!(day));
        let f = urbudget_core::reports::forecast(&b, "2027-01-02", "2027-01-31").unwrap();
        let w = urbudget_core::widgets::snapshot(&b, "2027-01-02").unwrap();
        let wday = w.income.map(|i| i.date);
        println!(
            "typed {day}, forecast {:?} typed {} widget {:?}",
            f.ahead.payday, f.ahead.payday_typed, wday
        );
        assert_eq!(f.ahead.payday, if day == 0 { None } else { Some(25) });
        assert!(f.ahead.payday_typed);
        assert_eq!(wday.as_deref(), (day != 0).then_some("2027-01-25"));
    }
}
#[test]
fn widget_investment() {
    use urbudget_core::{reports, widgets};
    let mut b = cash();
    b.accounts.push(serde_json::from_value(json!({"id":"broker","name":"Broker","kind":"tracking","accountType":"investment","openingBalance":0,"archived":false})).unwrap());
    row(&mut b, "fund", "2027-01-02", -20000);
    b.transactions[0].transfer_account_id = Some("broker".into());
    b.transactions[0].transfer_status = Some(domain::Cleared::Cleared);
    for kind in ["investment", "otherLiability"] {
        b.accounts[1]
            .extra
            .insert("accountType".into(), json!(kind));
        domain::validate(&b).unwrap();
        let w = widgets::snapshot(&b, "2027-01-15").unwrap();
        let report = reports::calculate(
            &b,
            &serde_json::from_value(json!({"from":M,"to":M})).unwrap(),
        )
        .unwrap();
        let m = &report.months[0];
        println!(
            "{kind} spent widget {} report {} invested {}",
            w.spending.spent, m.spending, m.invested
        );
        assert_eq!(w.spending.spent, m.spending);
        assert_eq!(m.spending, if kind == "investment" { 0 } else { 20000 });
    }
}
#[test]
fn monthly_anchor() {
    let mut b = cash();
    b.categories[0].target = 30000;
    let mut g = json!({"goal_type":"NEED","goal_target":300000,"goal_cadence":1,"goal_cadence_frequency":1,"goal_needs_whole_amount":true,"goal_creation_month":"2027-01-01","goal_day":15,"goal_target_month":"2027-03-01"});
    for kept in [true, false] {
        if !kept {
            g.as_object_mut().unwrap().remove("goal_target_month");
        }
        b.categories[0].extra.insert("goal".into(), g.clone());
        let r = &engine::calculate_at(&b, M, M).unwrap().categories[0];
        println!(
            "kept first due month {kept} January amount {} required {}",
            r.month_target, r.target_funding_required
        );
        assert_eq!(r.month_target, if kept { 10000 } else { 30000 });
    }
}
#[test]
fn base_target_preserves_imports_snoozes_and_later_versions() {
    let mut b = cash();
    let category = &mut b.categories[0];
    category.target = 30000;
    category.extra.insert(
        "goal".into(),
        json!({"goal_type":"NEED","goal_cadence":1,"goal_target":300000,
        "goal_creation_month":"2027-01-01","goal_target_month":"2027-03-01",
        "goal_snoozed_at":"2027-01-02T04:12:19.12Z","provider":{"opaque":123}}),
    );
    let future = json!([{"from":"2027-04","target":1200,"unrecognized":true}]);
    category
        .extra
        .insert("targetChanges".into(), future.clone());
    let set = |b, a| urbudget_core::workflows::apply(b, &a);
    let b = set(
        b,
        json!({"type":"setTarget","categoryId":"food","target":33000}),
    )
    .unwrap();
    let mut draft = b.categories[0].extra["goal"].clone();
    assert_eq!(draft["goal_target"], 330000);
    draft.as_object_mut().unwrap().remove("provider");
    draft["goal_day"] = json!(21);
    let b = set(
        b,
        json!({"type":"setTarget","categoryId":"food","target":33000,"goal":draft}),
    )
    .unwrap();
    let b: Budget = serde_json::from_value(json!(b)).unwrap();
    let g = &b.categories[0].extra["goal"];
    assert_eq!(g["provider"]["opaque"], 123);
    assert_eq!(g["goal_target_month"], "2027-03-01");
    assert_eq!(g["goal_day"], 21);
    assert_eq!(g["goal_snoozed_at"], "2027-01-02T04:12:19.12Z");
    assert_eq!(b.categories[0].extra["targetChanges"], future);
    assert_eq!(
        engine::calculate_at(&b, M, M).unwrap().categories[0].needed,
        0
    );
    assert_eq!(
        urbudget_core::targets::for_month(&b.categories[0], "2027-04").target,
        1200
    );
    for bad in [
        json!({"goal_type":"LOAN"}),
        json!({"goal_snoozed_at":"2027-01-01T25:00:00"}),
        json!({"goal_day":32}),
    ] {
        assert!(set(
            b.clone(),
            json!({"type":"setTarget","categoryId":"food","target":1,"goal":bad})
        )
        .is_err());
    }
    let b = set(b, json!({"type":"removeTarget","categoryId":"food"})).unwrap();
    assert_eq!(b.categories[0].target, 0);
    assert!(!b.categories[0].extra.contains_key("targetChanges"));
    assert!(!b.categories[0].extra.contains_key("goal"));
    let b = set(
        b,
        json!({"type":"setTarget","categoryId":"food","target":34000,"treatment":"everyday"}),
    )
    .unwrap();
    assert_eq!(b.categories[0].extra["forecastTreatment"], "everyday");
    assert!(!b.categories[0].extra.contains_key("goal"));
}
#[test]
fn widget_respects_typed_income_and_clamps_the_day_without_repeating_paid_income() {
    let mut b = cash();
    b.extra.insert("expectedIncome".into(), json!(40000));
    b.extra.insert("payday".into(), json!(31));
    let income = |b: &Budget| {
        urbudget_core::widgets::snapshot(b, "2028-02-20")
            .unwrap()
            .income
    };
    row(&mut b, "a", "2028-02-04", 10000);
    let next = income(&b).unwrap();
    assert_eq!((next.date.as_str(), next.amount), ("2028-02-29", 30000));
    row(&mut b, "b", "2028-02-05", 30000);
    let next = income(&b).unwrap();
    assert_eq!((next.date.as_str(), next.amount), ("2028-03-31", 40000));
    b.extra.insert("expectedIncome".into(), json!(0));
    assert!(income(&b).is_none());
    b.extra.insert(
        "expectedIncomeChanges".into(),
        json!([{"from":"2028-03","amount":70000}]),
    );
    let next = income(&b).unwrap();
    assert_eq!((next.date.as_str(), next.amount), ("2028-03-31", 70000));
}
