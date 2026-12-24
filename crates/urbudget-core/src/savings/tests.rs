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
