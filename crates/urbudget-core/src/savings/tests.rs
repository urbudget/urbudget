use super::*;

use crate::{commands, reports};
fn sample() -> Budget {
    serde_json::from_value(json!({"name":"Savings","currency":"SAR","schemaVersion":3,"accounts":[
        {"id":"save","name":"Rainy day","kind":"cash","accountType":"savings","openingBalance":3650000,"archived":false},
        {"id":"bank","name":"Checking","kind":"cash","openingBalance":5000000,"archived":false},
        {"id":"cd","name":"Term","kind":"tracking","accountType":"termDeposit","openingBalance":0,"archived":false}],
        "categories":[{"id":"home","group":"Goals","name":"Home","target":0},{"id":"trip","group":"Goals","name":"Trip","target":0}],
        "assignments":[{"month":"2024-01","categoryId":"home","amount":50000}],"transactions":[]})).unwrap()
}
fn write(b: Budget, mut p: Value) -> Budget {
    p["accountId"] = json!("save");
    commands::apply(b, "savings", &p).unwrap().budget
}
fn configured() -> Budget {
    write(
        sample(),
        json!({"mode":"configure","rate":"1","date":"2024-01-01"}),
    )
}
fn jan(b: &Budget) -> Value {
    report(b, &json!({"today":"2024-01-31"})).unwrap()
}
#[test]
fn credits_are_real_income_once_and_goals_only_reference_funded_cash() {
    let b = write(
        configured(),
        json!({"mode":"goal","categoryId":"home","target":"2000"}),
    );
    let b = write(b, json!({"mode":"goal","categoryId":"trip"}));
    let s = calculate(&b, "2024-01").unwrap();
    assert_eq!(s.ready_to_assign, 8600000);
    let r = jan(&b);
    assert_eq!(r["goals"][0]["available"], 50000);
    assert_eq!(r["goals"][0]["progress"], 25);
    assert_eq!(r["goals"].as_array().unwrap().len(), 2);
    let b = write(
        b,
        json!({"mode":"credit","date":"2024-01-31","amount":"30.56","destination":"bank"}),
    );
    let r = jan(&b);
    assert_eq!(r["savings"]["earned"], 3056);
    assert_eq!(r["savings"]["distributed"], 3056);
    assert_eq!(r["savings"]["growth"], 0);
    assert_eq!(r["combined"]["balance"], 3650000);
    let s = calculate(&b, "2024-01").unwrap();
    assert_eq!(
        (s.ready_to_assign, s.income, s.deposit_income),
        (8603056, 3056, 3056)
    );
    assert_eq!(
        reports::forecast(&b, "2024-02-01", "2024-02-29")
            .unwrap()
            .ahead
            .income_monthly,
        0
    );
    let mut bad = b.clone();
    bad.transactions[0].amount += 1;
    assert!(validate(&bad).is_err());
    let b = write(b, json!({"mode":"unlinkCredit","id":"2024-01-31"}));
    assert_eq!(b.transactions.len(), 1);
    let mut p = json!({"mode":"credit","accountId":"save","date":"2024-01-31","amount":"30.56","destination":"bank"});
    assert!(commands::apply(b.clone(), "savings", &p).is_err());
    p["transactionId"] = json!(b.transactions[0].id);
    let b = write(b, p.clone());
    assert_eq!(b.transactions.len(), 1);
    assert!(commands::apply(b, "savings", &p).is_err());
}
#[test]
fn projections_use_dated_terms_compounding_and_destination() {
    let b = configured();
    let f = reports::forecast(&b, "2024-01-17", "2024-02-29").unwrap();
    assert_eq!(f.closing_balances["save"], 3650000 + 3100 + 2902);
    let b = write(
        b,
        json!({"mode":"configure","date":"2024-01-21","rate":"٢","destination":"bank"}),
    );
    let f = reports::forecast(&b, "2024-01-17", "2024-02-29").unwrap();
    assert_eq!(f.closing_balances["bank"], 5000000 + 4200 + 5800);
    assert_eq!(f.closing_balances["save"], 3650000);
    assert_eq!(f.savings_interest[0].amount, 4200);
    assert!(!f.events.is_empty() && f.events.iter().all(|e| e.expected));
    assert_eq!(b.transactions.len(), 0);
    let b = write(
        b,
        json!({"mode":"configure","date":"2024-02-01","rate":"0"}),
    );
    assert_eq!(
        reports::forecast(&b, "2024-02-01", "2024-03-31")
            .unwrap()
            .savings_interest
            .len(),
        0
    );
}
#[test]
fn savings_deposit_transfers_do_not_create_growth_or_income() {
    let p = json!({"mode":"open","accountId":"cd","source":"save","date":"2024-01-16","maturity":"2024-02-16","principal":"3650","quoted":"10","destination":"save","reference":"001","plan":"redeem"});
    let b = commands::apply(configured(), "termDeposit", &p)
        .unwrap()
        .budget;
    let r = jan(&b);
    assert_eq!(r["combined"]["balance"], 3650000);
    assert_eq!(r["combined"]["growth"], 0);
    assert_eq!(r["combined"]["netEarnings"], 0);
    assert_eq!(r["combined"]["locked"], 365000);
    assert_eq!(r["savings"]["average"], 3461613);
    let r = report(&b, &json!({"today":"2024-01-31","accountIds":["cd"]})).unwrap();
    assert_eq!(r["combined"]["balance"], 365000);
    assert_eq!(r["combined"]["liquid"], 0);
    let f = reports::forecast(&b, "2024-01-20", "2024-01-31").unwrap();
    assert_eq!(f.savings_interest[0].amount, 2940);
    let b = write(
        b,
        json!({"mode":"configure","date":"2024-01-01","rate":"1","method":"minimum365"}),
    );
    assert_eq!(
        reports::forecast(&b, "2024-01-20", "2024-01-31")
            .unwrap()
            .savings_interest[0]
            .amount,
        2790
    );
    let b = write(
        b,
        json!({"mode":"configure","date":"2024-01-01","rate":"1","method":"daily360","frequency":"3","payDay":"31"}),
    );
    let f = reports::forecast(&b, "2024-01-20", "2024-03-31").unwrap();
    assert_eq!(f.savings_interest[0].date, "2024-03-31");
    assert_eq!(f.savings_interest[0].amount, 8913);
    let csv = csv(&b, &json!({"today":"2024-01-31"})).unwrap();
    assert!(csv.contains("32850.00,3650.00,36500.00"));
}
#[test]
fn new_credit_and_stale_form() {
    let mut b = configured();
    let mut p = form(&b, &json!({"mode":"credit","accountId":"save"})).unwrap()["params"].clone();
    p["date"] = json!("2024-01-30");
    p["amount"] = json!("21.23");
    b = write(b, p.clone());
    let r = jan(&b);
    assert_eq!(r["savings"]["growth"], 2123);
    assert_eq!(r["savings"]["netContributions"], 0);
    assert_eq!(r["savings"]["retained"], 2123);
    assert!(r["savings"]["yieldPercent"].as_f64().unwrap() > 0.);
    p["date"] = json!("2024-01-31");
    assert!(commands::apply(b, "savings", &p).is_err());
}

#[test]
fn explicit_credit_does_not_compound_until_tomorrow_or_duplicate_the_forecast() {
    let b = write(
        sample(),
        json!({"mode":"configure","date":"2024-01-01","rate":"10"}),
    );
    let mut b = write(
        b,
        json!({"mode":"credit","date":"2024-01-31","amount":"310"}),
    );
    let f = reports::forecast(&b, "2024-01-15", "2024-02-29").unwrap();
    assert_eq!(f.events.len(), 2);
    assert_eq!(f.savings_interest.len(), 1);
    assert_eq!(f.savings_interest[0].amount, 29246);
    b = write(b, json!({"mode":"unlinkCredit","id":"2024-01-31"}));
    b.transactions[0].payee = "Bank interest".into();
    let f = reports::forecast(&b, "2024-01-15", "2024-02-29").unwrap();
    assert_eq!(f.events.len(), 2);
    assert!(f.savings_interest[0].covered);
    assert_eq!(f.closing_balances["save"], 3650000 + 31000 + 29246);
    b.transactions[0].payee = "Salary".into();
    let f = reports::forecast(&b, "2024-01-15", "2024-01-31").unwrap();
    assert_eq!(f.events.len(), 2);
    assert!(!f.savings_interest[0].covered);
}
#[test]
fn fresh_start_carries_unrounded_accrual_after_an_intra_month_transfer() {
    for method in ["minimum365", "daily360", "daily365"] {
        let mut b = write(
            sample(),
            json!({"mode":"configure","date":"2024-01-01","rate":"4.1234","method":method}),
        );
        let mut tx:Transaction=serde_json::from_value(json!({"id":"move","date":"2024-01-11","accountId":"bank","transferAccountId":"save",
            "status":"cleared","transferStatus":"cleared","payee":"","memo":"","amount":-450000,"splits":[]})).unwrap();
        tx.splits
            .push(crate::deposits::split("move", -450000, None, None, ""));
        b.transactions.push(tx);
        let next = crate::fresh_start::create(&b, "New", "2024-01-15").unwrap();
        assert!(next.transactions.is_empty());
        let f = |b: &Budget| {
            reports::forecast(b, "2024-01-15", "2024-03-31")
                .unwrap()
                .closing_balances
        };
        assert_eq!(f(&b), f(&next));
        let r = jan(&b);
        assert_eq!(r["savings"]["growth"], 450000);
        assert_eq!(r["savings"]["earned"], 0);
        let s = calculate(&b, "2024-01").unwrap();
        assert_eq!((s.income, s.ready_to_assign), (0, 8600000));
    }
}
#[test]
fn unallocated_cd_cash_is_in_the_total_once_and_outside_locked_principal() {
    let mut b = sample();
    b.accounts[2].opening_balance = 12300;
    let data = jan(&b);
    assert_eq!(data["combined"]["balance"], 3662300);
    assert_eq!(data["combined"]["unallocated"], 12300);
    assert_eq!(data["combined"]["locked"], 0);
}

#[test]
fn invalid_rates_and_duplicate_links_are_refused() {
    for rate in ["-1", "100.0001", "1.00111", "NaN", "1e3"] {
        assert!(commands::apply(
            sample(),
            "savings",
            &json!({"accountId":"save","mode":"configure","date":"2024-01-01","rate":rate})
        )
        .is_err());
    }
    let mut b = write(sample(), json!({"mode":"goal","categoryId":"trip"}));
    b.accounts[1]
        .extra
        .insert("accountType".into(), json!("savings"));
    assert!(commands::apply(
        b,
        "savings",
        &json!({"mode":"goal","accountId":"bank","categoryId":"trip"})
    )
    .is_err());
}

#[test]
fn an_accounts_own_page_lists_every_credit_whatever_the_period() {
    let b = write(
        configured(),
        json!({"mode":"credit","amount":"30","date":"2024-01-31","through":"2024-01-31","destination":"save"}),
    );
    let one = report(&b, &json!({"today":"2024-03-15","from":"2024-03","to":"2024-03","accountId":"save"})).unwrap();
    assert_eq!(one["credits"], json!([]));
    assert_eq!((&one["accounts"][0]["history"][0]["amount"], &one["accounts"][0]["history"][0]["id"]), (&json!(3000), &json!("2024-01-31")));
    assert!(report(&b, &json!({"today":"2024-03-15"})).unwrap()["accounts"][0]["history"].is_null());
}
#[test]
fn a_form_opens_on_what_is_likely_and_says_when_its_less_used_fields_hold_something() {
    let ask = |b: &Budget, p: Value| {
        let mut p = p;
        p["accountId"] = json!("save");
        p["today"] = json!("2024-01-31");
        form(b, &p).unwrap()
    };
    // The category with the most waiting in it is the likely goal, not the first of the list.
    let mut b = configured();
    assert_eq!(ask(&b, json!({"mode":"goal"}))["fields"][0]["value"], "home");
    b.assignments.push(serde_json::from_value(json!({"month":"2024-01","categoryId":"trip","amount":90000})).unwrap());
    assert_eq!(ask(&b, json!({"mode":"goal"}))["fields"][0]["value"], "trip");
    // A default under More options stays there; a choice someone made is in sight.
    let credit = ask(&b, json!({"mode":"credit"}));
    assert_eq!(credit["expanded"], false);
    // With no entry that could be the credit, there's no list to match it from and nothing said about one.
    let names = |form: &Value| form["fields"].as_array().unwrap().iter().map(|f| f["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert!(!names(&credit).contains(&"transactionId".to_owned()) && credit["message"] == "");
    let mut paid = b.clone();
    paid.transactions.push(serde_json::from_value(json!({"id":"t1","date":"2024-01-31","accountId":"save","payee":"Interest","memo":"","amount":3056,"status":"cleared","splits":[{"amount":3056,"memo":""}]})).unwrap());
    let credit = ask(&paid, json!({"mode":"credit"}));
    assert_eq!(names(&credit)[0], "transactionId");
    assert_ne!(credit["message"], "");
    assert_eq!(ask(&b, json!({"mode":"configure"}))["expanded"], false);
    let b = write(b, json!({"mode":"configure","rate":"1","date":"2024-01-01","method":"minimum365"}));
    assert_eq!(ask(&b, json!({"mode":"configure"}))["expanded"], true);
}

#[test]
fn compatible_savings_report_preserves_the_ledger_and_only_exports_known_figures() {
    let mut b = sample();
    b.accounts.retain(|a| a.id != "cd");
    b.schema_version = 2;
    b.accounts[0].name = "=Reserve".into();
    let original = serde_json::to_value(&b).unwrap();
    let p = json!({"today":"2024-01-31","from":"2024-01","to":"2024-01","accountIds":["save"]});
    let view = commands::read(&b, "savingsReport", &p).unwrap();
    assert_eq!(view["balancesOnly"], true);
    assert_eq!(view["accounts"][0]["average"], 3650000);
    assert_eq!(view["combined"]["balance"], 3650000);
    let export = csv(&b, &p).unwrap();
    assert!(export.contains("'=Reserve"));
    assert!(export.contains("2024-01,36500.00,0.00"));
    assert!(!export.contains("Interest") && !export.contains("yield"));
    assert_eq!(original, serde_json::to_value(&b).unwrap());
    b.schema_version = 5;
    assert_eq!(report(&b, &p).unwrap()["balancesOnly"], true);
    assert!(!csv(&b, &p).unwrap().contains("Period yield %"));
}

#[test]
fn goal_only_savings_do_not_imply_interest_is_measured() {
    let goal = write(sample(), json!({"mode":"goal","categoryId":"home","target":"2000"}));
    let p = json!({"today":"2024-01-31","from":"2024-01","to":"2024-01","accountIds":["save"]});
    let data = report(&goal, &p).unwrap();
    assert_eq!(data["balancesOnly"], true);
    assert_eq!(data["goals"][0]["available"], 50000);
    assert_eq!(report(&configured(), &p).unwrap()["balancesOnly"], false);
}

fn into(b: &mut Budget, account: &str, date: &str, payee: &str, amount: i64) {
    b.transactions.push(serde_json::from_value(json!({"id":format!("{account}-{date}-{payee}"),"accountId":account,"date":date,"payee":payee,"memo":"",
        "amount":amount,"status":"cleared","splits":[{"amount":amount,"categoryId":null}]})).unwrap());
}
#[test]
fn interest_forecast_from_its_rate_is_not_usual_income_too() {
    let mut b = configured();
    for month in ["2024-02", "2024-03", "2024-04"] {
        into(&mut b, "bank", &format!("{month}-01"), "Employer", 400000);
        into(&mut b, "save", &format!("{month}-28"), "INTEREST PAYMENT", 3000);
    }
    let usual = |b: &Budget| reports::forecast(b, "2024-05-02", "2024-05-31").unwrap().ahead.income_monthly;
    assert_eq!(usual(&b), 400000);
    // Nothing forecasts the interest without a rate: it's income like any other.
    let mut plain = b.clone();
    plain.extra.remove(KEY);
    assert_eq!(usual(&plain), 403000);
    // Interest somewhere else is somebody else's.
    into(&mut b, "bank", "2024-04-20", "Bond interest", 30000);
    assert_eq!(usual(&b), 410000);
}
#[test]
fn an_account_interest_is_paid_into_stays_open() {
    let mut b = write(sample(), json!({"mode":"configure","rate":"1","date":"2024-01-01","destination":"bank"}));
    let close = |b: &Budget, id: &str| commands::apply(b.clone(), "accountUpdate", &json!({"id":id,"archived":true}));
    assert_eq!(close(&b, "bank").err().unwrap(), "The interest on Rainy day is paid into this account. Choose another account for it first.");
    assert!(close(&b, "save").is_ok());
    b.accounts[1].archived = true;
    let f = serde_json::to_value(reports::forecast(&b, "2024-02-01", "2024-02-29").unwrap()).unwrap();
    assert_eq!(f["closedPayouts"], json!([{"accountId":"save","name":"Rainy day","destination":"Checking"}]));
}
#[test]
fn a_goal_goes_with_its_category() {
    let replace = |b: &Budget, to: Value| {
        commands::apply(b.clone(), "workflow", &json!({"action":{"type":"deleteCategory","id":"home","replacement":to}})).unwrap().budget
    };
    let b = write(configured(), json!({"mode":"goal","categoryId":"home","target":"2000"}));
    let shown = commands::read(&b, "categoryReplacementPreview", &json!({"id":"home","replacement":"trip"})).unwrap();
    assert_eq!((&shown["used"], &shown["usage"]["savingsGoals"], &shown["counts"]["savingsGoals"]), (&json!(true), &json!(1), &json!(1)));
    let goals = |b: &Budget| jan(b)["goals"].as_array().unwrap().iter().map(|g| (g["category"].clone(), g["target"].clone(), g["available"].clone())).collect::<Vec<_>>();
    assert_eq!(goals(&replace(&b, json!("trip"))), [(json!("Trip"), json!(200000), json!(50000))]);
    assert_eq!(goals(&replace(&b, json!("__rta"))), []);
    // The replacement's own goal stays as it is.
    let both = write(b.clone(), json!({"mode":"goal","categoryId":"trip","target":"30"}));
    assert_eq!(goals(&replace(&both, json!("trip"))), [(json!("Trip"), json!(3000), json!(50000))]);
    // Used by a goal alone, it isn't deleted as if nothing used it.
    let mut idle = b.clone();
    idle.assignments.clear();
    assert!(!crate::category_replace::unused(&idle, "home"));
    assert!(commands::apply(idle, "workflow", &json!({"action":{"type":"deleteCategory","id":"home"}})).is_err());
    // One an earlier version left behind isn't shown by its id.
    let mut old = b.clone();
    old.categories.retain(|c| c.id != "home");
    old.assignments.clear();
    assert_eq!(goals(&old), []);
    // Nor does it keep the account from becoming another type.
    let change = |b: Budget| commands::apply(b, "accountUpdate", &json!({"id":"save","accountType":"checking"}));
    let goal_only = |mut b: Budget| { b.extra.get_mut(KEY).unwrap()[0]["terms"] = json!([]); b };
    assert!(change(goal_only(b)).is_err(), "a goal that still shows does");
    let changed = change(goal_only(old)).unwrap().budget;
    assert!(!changed.extra.contains_key(KEY));
}
#[test]
fn only_a_savings_accounts_own_interest_is_taken_out_of_usual_income() {
    let mut b = write(sample(), json!({"mode":"configure","rate":"1","date":"2024-01-01","destination":"bank"}));
    let into = |id: &str, account: &str, payee: &str| serde_json::from_value(json!({"id":id,"date":"2024-01-31","accountId":account,"payee":payee,"memo":"","amount":3056,"status":"cleared","splits":[{"amount":3056,"memo":""}]})).unwrap();
    b.transactions = vec![into("plain", "bank", "Interest"), into("paid", "bank", "INTEREST PAYMENT"), into("named", "bank", "Rainy day interest"), into("own", "save", "Bond interest"),
        into("bond", "bank", "Bond interest"), into("loan", "bank", "Interest from Sam"), into("salary", "bank", "Salary")];
    let mut out: Vec<_> = income_apart(&b).into_iter().collect();
    out.sort();
    assert_eq!(out, ["named", "own", "paid", "plain"]);
    // The planner, the forecast and the reports leave the same out.
    let history = crate::engine::calculate_history(&b, "2024-01").unwrap();
    let january = history.get("2024-01").unwrap();
    assert_eq!((january.income, january.deposit_income), (7 * 3056, 4 * 3056));
}
#[test]
fn an_account_with_no_rate_pays_into_none() {
    let close = |b: Budget| commands::apply(b, "accountUpdate", &json!({"id":"bank","archived":true}));
    let at = |rate: &str| write(sample(), json!({"mode":"configure","rate":rate,"date":"2024-01-01","destination":"bank"}));
    assert!(close(at("1")).is_err());
    assert!(close(at("0")).is_ok());
}
