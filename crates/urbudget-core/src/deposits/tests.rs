use super::*;
use crate::{commands, reports};
fn sample() -> Budget {
    serde_json::from_value(json!({"name":"Deposits","currency":"SAR","schemaVersion":3,"accounts":[
        {"id":"bank","name":"Checking","kind":"cash","openingBalance":60000000,"archived":false},
        {"id":"cd","name":"ANB","kind":"tracking","accountType":"termDeposit","openingBalance":0,"archived":false}],
        "categories":[{"id":"park","group":"Goals","name":"Deposit","target":0}],
        "assignments":[],"transactions":[]})).unwrap()
}
fn open() -> Value {
    json!({"accountId":"cd","mode":"open","date":"2026-11-24","maturity":"2026-12-24","principal":"500000","quoted":"1900","destination":"bank","reference":"0060","plan":"redeem"})
}
fn write(b: Budget, p: Value) -> Budget {
    commands::apply(b, "termDeposit", &p).unwrap().budget
}
fn pay(b: &Budget, mode: &str) -> Value {
    json!({"accountId":"cd","mode":mode,"id":terms(b).unwrap()[0].id,"date":"2026-12-24","profit":"1900","reference":"0061","maturity":"2027-01-24","destination":"bank"})
}
fn query(b: &Budget) -> Value {
    report(b, &json!({"today":"2026-12-31"})).unwrap()
}
#[test]
fn outcomes() {
    for (mode, checking, held, income) in [
        ("redeem", 60190000, 0, 190000),
        ("renewPrincipal", 10190000, 50000000, 190000),
        ("renewAll", 10000000, 50190000, 0),
    ] {
        let b = write(sample(), open());
        let f = reports::forecast(&b, "2026-12-01", "2026-12-31").unwrap();
        assert_eq!(f.closing_balances["bank"], 60190000);
        let action = pay(&b, mode);
        let b = write(b, action.clone());
        assert!(commands::apply(b.clone(), "termDeposit", &action).is_err());
        let r = reports::calculate(
            &b,
            &reports::Filter {
                from: "2026-11".into(),
                to: "2026-12".into(),
                account_ids: vec![],
                category_ids: vec![],
            },
        )
        .unwrap();
        assert_eq!(
            (
                r.income,
                r.spending,
                r.months[1].net_worth,
                r.months[1].market
            ),
            (income, 0, 60190000, 0)
        );
        let s = crate::domain::calculate(&b, "2026-12").unwrap();
        assert_eq!((s.income, s.ready_to_assign), (income, checking));
        let q = query(&b);
        assert_eq!(q["totals"]["earned"], 190000);
        assert_eq!(q["totals"]["balance"], held);
        assert_eq!(q["totals"]["difference"], 0);
        let f = reports::forecast(&b, "2027-01-01", "2027-01-31").unwrap();
        assert_eq!(f.ahead.income_monthly, 0);
        let mut bad = b.clone();
        bad.transactions.pop();
        assert!(validate(&bad).is_err());
    }
}
#[test]
fn category_activity_is_not_spending() {
    let mut p = open();
    p["categoryId"] = json!("park");
    let mut b = sample();
    b.assignments.push(Assignment {
        category_id: "park".into(),
        amount: 50000000,
        month: "2026-11".into(),
        extra: Default::default(),
    });
    let b = write(b, p);
    for mode in ["spentLastMonth", "averageSpent"] {
        let q = commands::read(
            &b,
            "autoAssignPreview",
            &json!({"mode":mode,"month":"2026-12","asOfMonth":"2026-12","categories":["park"]}),
        )
        .unwrap();
        assert_eq!(q["assigns"], 0);
    }
    let b = write(b.clone(), pay(&b, "redeem"));
    let s = crate::domain::calculate(&b, "2026-12").unwrap();
    assert_eq!(
        (s.income, s.available, s.ready_to_assign),
        (190000, 50000000, 10190000)
    )
}
#[test]
fn partial_and_periodic() {
    let mut p = open();
    p["interval"] = json!("1");
    p["maturity"] = json!("2027-01-24");
    let mut b = write(sample(), p);
    let mut a = pay(&b, "payout");
    a["profit"] = json!("950");
    b = write(b, a);
    assert_eq!(query(&b)["upcoming"][0]["cash"], 50095000);
    let mut a = pay(&b, "partial");
    a["profit"] = json!("0");
    a["principal"] = json!("100000");
    a["fee"] = json!("50");
    a["feeCategoryId"] = json!("park");
    b = write(b, a);
    assert_eq!(query(&b)["totals"]["principal"], 40000000);
    assert_eq!(query(&b)["totals"]["gain"], 90000);
}

#[test]
fn grouped_credit_requires_exact_allocations() {
    let mut a = open();
    a["principal"] = json!("500");
    a["quoted"] = json!("12");
    let mut b = write(sample(), a.clone());
    a["reference"] = json!("0061");
    b = write(b, a);
    let view = form(
        &b,
        &json!({"accountId":"cd","mode":"batch","today":"2026-12-24"}),
    )
    .unwrap();
    let mut action = view["params"].clone();
    action["destination"] = json!("bank");
    action["date"] = json!("2026-12-24");
    for t in terms(&b).unwrap() {
        action[format!("profit_{}", t.id)] = json!("12")
    }
    action["total"] = json!("1025");
    assert!(commands::apply(b.clone(), "termDeposit", &action).is_err());
    action["total"] = json!("1024");
    let b = write(b, action);
    assert_eq!(b.transactions.len(), 3);
    assert_eq!(b.transactions[2].splits.len(), 4);
    assert_eq!(query(&b)["totals"]["earned"], 2400);
    assert_eq!(
        crate::domain::calculate(&b, "2026-12").unwrap().income,
        2400
    );
    assert_eq!(query(&b)["totals"]["difference"], 0);
}
#[test]
fn store_round_trip_and_undo_do_not_downgrade() {
    use crate::{commands::Step, store::Store};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget.sqlite3");
    let mut store = Store::open_budget(&path, "cds").unwrap();
    let token = store.status().unwrap().token;
    let token = store.save(&sample(), &token).unwrap().token;
    let (edit, _) = store
        .edit_steps(
            &token,
            vec![Step::Command {
                method: "termDeposit".into(),
                params: open(),
            }],
            "2026-11",
            None,
            None,
        )
        .unwrap();
    let (after, status) = store.saved().unwrap();
    assert_eq!(after.schema_version, 5);
    assert_eq!(query(&after)["totals"]["balance"], 50000000);
    store.edit_patch(&status.token, edit.inverse).unwrap();
    drop(store);
    let after = Store::open_budget(&path, "cds")
        .unwrap()
        .load()
        .unwrap()
        .budget;
    assert_eq!(after.schema_version, 5);
    assert!(terms(&after).unwrap().is_empty() && after.transactions.is_empty());
}
#[test]
fn fresh_start_and_investment_exports() {
    let b = write(sample(), open());
    let fresh = crate::fresh_start::create(&b, "New", "2026-12-01").unwrap();
    assert_eq!(query(&fresh)["totals"]["difference"], 0);
    assert_eq!(query(&fresh)["totals"]["principal"], 50000000);
    let b = write(b.clone(), pay(&b, "redeem"));
    let filter = json!({"from":"2026-11","to":"2026-12","today":"2026-12-31","accountIds":["cd"]});
    let portfolio = commands::read(&b, "investmentsReport", &filter).unwrap();
    let cd = &portfolio["termDeposits"];
    assert_eq!(cd["combined"]["netIncome"], 190000);
    assert_eq!(cd["months"][0]["balance"], 50000000);
    assert_eq!(cd["months"][1]["gain"], 190000);
    assert_eq!(cd["months"][1]["balance"], 0);
    assert_eq!(portfolio["total"]["gain"], 0);
    let csv = commands::read(&b, "investmentsCsv", &filter).unwrap();
    assert!(csv
        .as_str()
        .unwrap()
        .contains("2026-12-24,0060,redeem,500000.00,1900.00,0.00"));
    let excluded = report(&b, &json!({"accountIds":["bank"]})).unwrap();
    assert_eq!(excluded["totals"]["earned"], 0);
    assert_eq!(excluded["activity"], json!([]));
}
#[test]
fn import_reference_and_ambiguous_equal_placements() {
    let mut b = write(sample(), open());
    let mut second = open();
    second["reference"] = json!("0007");
    b = write(b, second);
    let mut x = b.transactions[0].clone();
    x.id = "import".into();
    x.transfer_account_id = None;
    x.transfer_status = None;
    x.date = "2026-12-24".into();
    x.amount = 50190000;
    x.extra.insert("bankImportIds".into(), json!(["bankROW"]));
    x.splits[0].amount = x.amount;
    x.payee = "Maturity".into();
    x.memo = "".into();
    b.transactions.push(x);
    let mut action = pay(&b, "redeem");
    action["today"] = json!("2026-12-24");
    assert_eq!(form(&b, &action).unwrap()["fields"][0]["value"], "");
    b.transactions[2].memo = "CD 0060".into();
    assert_eq!(form(&b, &action).unwrap()["fields"][0]["value"], "import");
    action["transactionId"] = json!("import");
    let b = write(b, action);
    assert_eq!(b.transactions.len(), 3);
    assert_eq!(b.transactions[2].extra["bankImportIds"], json!(["bankROW"]));
    assert_eq!(query(&b)["totals"]["difference"], 0);
}

#[test]
fn checking_destinations_are_independent_and_match_the_actual_receipts() {
    let mut b = sample();
    for id in ["second", "third"] {
        let mut a = b.accounts[0].clone();
        a.id = id.into();
        a.name = id.into();
        a.opening_balance = 0;
        b.accounts.push(a);
    }
    let mut a = open();
    a["source"] = json!("bank");
    a["destination"] = json!("second");
    a["profitDestination"] = json!("third");
    let b = write(b, a);
    let f = reports::forecast(&b, "2026-12-01", "2026-12-31").unwrap();
    assert_eq!(
        (
            f.closing_balances["bank"],
            f.closing_balances["second"],
            f.closing_balances["third"]
        ),
        (10000000, 50000000, 190000)
    );
    let filter = |id: &str| reports::Filter {
        from: "2026-12".into(),
        to: "2026-12".into(),
        account_ids: vec![id.into()],
        category_ids: vec![],
    };
    let mut p = pay(&b, "redeem");
    p["destination"] = json!("second");
    let paid = write(b.clone(), p);
    let report = |id: &str| reports::calculate(&paid, &filter(id)).unwrap();
    assert_eq!(
        (
            report("bank").income,
            report("second").income,
            report("third").income
        ),
        (0, 0, 190000)
    );
    let balances = crate::accounts::balances(&paid).unwrap();
    assert_eq!(
        (
            balances["bank"],
            balances["second"],
            balances["third"],
            balances["cd"]
        ),
        (10000000, 50000000, 190000, 0)
    );
    assert_eq!(query(&paid)["totals"]["gain"], 190000);
    let mut p = pay(&b, "redeem");
    p["destination"] = json!("third");
    p["profitDestination"] = json!("");
    let paid = write(b, p);
    assert_eq!(crate::accounts::balances(&paid).unwrap()["third"], 50190000);
    assert_eq!(paid.transactions.len(), 2);
}
#[test]
fn imported_credit_to_an_unexpected_account_requires_review() {
    let mut b = write(sample(), open());
    let mut a = b.accounts[0].clone();
    a.id = "other".into();
    a.name = "Other".into();
    a.opening_balance = 0;
    b.accounts.push(a);
    let mut x = b.transactions[0].clone();
    x.id = "receipt".into();
    x.account_id = "other".into();
    x.transfer_account_id = None;
    x.transfer_status = None;
    x.date = "2026-12-24".into();
    x.amount = 50190000;
    x.extra.insert("bankImportIds".into(), json!(["bankROW"]));
    x.splits[0].amount = x.amount;
    x.payee = "Maturity".into();
    x.memo = "CD 0060".into();
    b.transactions.push(x);
    let mut p = pay(&b, "redeem");
    p["today"] = json!("2026-12-24");
    assert_eq!(form(&b, &p).unwrap()["fields"][0]["value"], "");
    p["match"] = json!("receipt");
    let f = form(&b, &p).unwrap();
    let mut args = f["params"].clone();
    for field in f["fields"].as_array().unwrap() {
        args[text(field, "name")] = field["value"].clone()
    }
    assert_eq!(args["destination"], "other");
    let b = write(b, args);
    assert_eq!(b.transactions.len(), 2);
    assert_eq!(crate::accounts::balances(&b).unwrap()["other"], 50190000);
    assert_eq!(query(&b)["totals"]["gain"], 190000);
}

fn switch(b: Budget, mode: &str) -> Budget {
    let preview = form(
        &b,
        &json!({"accountId":"cd","mode":mode,"today":"2026-12-01"}),
    )
    .unwrap();
    assert!(preview["review"].as_array().unwrap().len() >= 3);
    write(b, preview["params"].clone())
}
fn with_link(b: Budget, category: &str, amount: &str) -> Budget {
    let t = terms(&b).unwrap().into_iter().find(Term::pending).unwrap();
    write(
        b,
        json!({"accountId":"cd","mode":"link","id":t.id,"revision":revision(&t),"categoryId":category,"amount":amount}),
    )
}
#[test]
fn budgeted_cds_keep_category_assignments_and_forecast_only_real_cash() {
    let mut b = sample();
    b.assignments.push(Assignment {
        category_id: "park".into(),
        amount: 50000000,
        month: "2026-11".into(),
        extra: Default::default(),
    });
    let mut p = open();
    p["categoryId"] = json!("park");
    let off = write(b, p);
    let b = switch(off, "includeBudget");
    assert!(!crate::accounts::purchase_eligible(&b.accounts[1]));
    let b = with_link(b, "park", "400000");
    let s = calculate(&b, "2026-12").unwrap();
    assert_eq!(
        (s.available, s.ready_to_assign, s.income, s.net_worth),
        (50000000, 10000000, 0, 60000000)
    );
    let q = liquidity::report(&b, &json!({"today":"2026-12-01","through":"2026-12-31"})).unwrap();
    assert_eq!(q["budgetFunds"], 60000000);
    assert_eq!(q["liquid"], 10000000);
    assert_eq!(q["locked"], 50000000);
    assert_eq!(q["categories"][0]["accessible"], 10000000);
    let f = reports::forecast(&b, "2026-12-01", "2026-12-31").unwrap();
    assert!(!f.balances.contains_key("cd"));
    assert_eq!(f.closing_balances["bank"], 60190000);
    assert_eq!(query(&b)["totals"]["onBudgetBalance"], 50000000);
    let off = switch(b.clone(), "excludeBudget");
    assert_eq!(calculate(&off, "2026-12").unwrap().available, 0);
    assert_eq!(
        liquidity::report(&off, &json!({"today":"2026-12-01"})).unwrap()["linked"],
        0
    );
    for (mode, cash, locked, inflow) in [
        ("redeem", 60190000, 0, 50190000),
        ("renewAll", 10000000, 50190000, 0),
        ("renewPrincipal", 10190000, 50000000, 190000),
    ] {
        let next = write(b.clone(), pay(&b, mode));
        let r = reports::calculate(
            &next,
            &reports::Filter {
                from: "2026-11".into(),
                to: "2026-12".into(),
                account_ids: vec![],
                category_ids: vec![],
            },
        )
        .unwrap();
        assert_eq!(
            (r.income, r.spending, r.months[1].net_worth),
            (190000, 0, 60190000)
        );
        assert_eq!(
            (r.months[0].outflow, r.months[1].inflow),
            (50000000, inflow)
        );
        let s = calculate(&next, "2026-12").unwrap();
        assert_eq!(
            (s.ready_to_assign, s.available, s.income),
            (10190000, 50000000, 190000)
        );
        let data = liquidity::report(&next, &json!({"today":"2026-12-31"})).unwrap();
        assert_eq!(data["locked"], locked);
        assert_eq!(data["liquid"], cash);
        assert_eq!(data["linked"], if locked == 0 { 0 } else { 40000000 });
        assert_eq!(
            reports::forecast(&next, "2027-01-01", "2027-01-31")
                .unwrap()
                .ahead
                .income_monthly,
            0
        );
    }
}
#[test]
fn budget_cd_creation_partial_withdrawal_fees_and_links() {
    let mut b = sample();
    b.accounts.pop();
    let mut b = commands::apply(
        b,
        "accountCreate",
        &json!({"id":"cd","name":"CD","accountType":"termDeposit","onBudget":true}),
    )
    .unwrap()
    .budget;
    b.categories.push(
        serde_json::from_value(json!({"id":"home","name":"Home","group":"Saving","target":0}))
            .unwrap(),
    );
    assert!(b.accounts[1].on_budget());
    let b = with_link(
        with_link(write(b, open()), "park", "300000"),
        "home",
        "200000",
    );
    let t = terms(&b).unwrap().remove(0);
    assert!(commands::apply(b.clone(),"termDeposit",&json!({"accountId":"cd","mode":"link","id":t.id,"revision":revision(&t),"categoryId":"home","amount":"200001"})).is_err());
    let mut partial = pay(&b, "partial");
    partial["principal"] = json!("100000");
    partial["profit"] = json!("0");
    partial["fee"] = json!("20");
    partial["feeCategoryId"] = json!("home");
    let b = write(b, partial);
    let q = liquidity::report(&b, &json!({"today":"2026-12-31"})).unwrap();
    assert_eq!(q["linked"], 40000000);
    assert_eq!(q["categories"][0]["locked"], 16000000);
    assert_eq!(q["categories"][1]["locked"], 24000000);
    assert_eq!(q["liquid"], 19998000);
    let s = calculate(&b, "2026-12").unwrap();
    assert_eq!((s.income, s.activity), (0, -2000));
}
#[test]
fn liquidity_warns_before_a_later_maturity_and_stale_reviews_fail() {
    let mut b = switch(write(sample(), open()), "includeBudget");
    let form = form(
        &b,
        &json!({"mode":"excludeBudget","accountId":"cd","today":"2026-12-01"}),
    )
    .unwrap();
    b.transactions.push(serde_json::from_value(json!({"id":"bill","accountId":"bank","date":"2026-12-09","payee":"Bill","memo":"","amount":-15000000,"status":"uncleared",
        "splits":[{"categoryId":"park","amount":-15000000}]})).unwrap());
    assert!(commands::apply(b.clone(), "termDeposit", &form["params"]).is_err());
    let q = liquidity::report(&b, &json!({"today":"2026-12-01","through":"2026-12-31"})).unwrap();
    assert_eq!(q["scheduledShortfall"], 5000000);
    assert_eq!(q["firstScheduledShortfall"], "2026-12-09");
    assert_eq!(q["nextReceipt"], "2026-12-24");
    assert_eq!(q["liquid"], 10000000);
}

#[test]
fn membership_and_link_undo_survive_reopening_the_budget() {
    use crate::{commands::Step, store::Store};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("on-budget.sqlite3");
    let mut store = Store::open_budget(&path, "cds").unwrap();
    let token = store.status().unwrap().token;
    let base = write(sample(), open());
    let token = store.save(&base, &token).unwrap().token;
    let preview = form(
        &base,
        &json!({"mode":"includeBudget","accountId":"cd","today":"2026-12-01"}),
    )
    .unwrap();
    let t = terms(&base).unwrap().remove(0);
    let steps = vec![preview["params"].clone(),json!({"mode":"link","accountId":"cd","id":t.id,"revision":revision(&t),"categoryId":"park","amount":"200"})]
        .into_iter().map(|params|Step::Command{method:"termDeposit".into(),params}).collect();
    let (edit, _) = store
        .edit_steps(&token, steps, "2026-12", None, None)
        .unwrap();
    drop(store);
    let mut store = Store::open_budget(&path, "cds").unwrap();
    let (after, status) = store.saved().unwrap();
    assert!(after.accounts[1].on_budget());
    assert_eq!(
        liquidity::report(&after, &json!({"today":"2026-12-01"})).unwrap()["linked"],
        20000
    );
    let fresh = crate::fresh_start::create(&after, "New", "2026-12-01").unwrap();
    assert_eq!(
        liquidity::report(&fresh, &json!({"today":"2026-12-01"})).unwrap()["linked"],
        20000
    );
    store.edit_patch(&status.token, edit.inverse).unwrap();
    let (restored, _) = store.saved().unwrap();
    assert!(!restored.accounts[1].on_budget());
    assert!(terms(&restored).unwrap()[0].links.is_empty());
}

#[test]
fn retained_income_is_gross_and_its_fee_is_spending_once() {
    let b = with_link(
        switch(write(sample(), open()), "includeBudget"),
        "park",
        "500000",
    );
    let mut action = pay(&b, "renewAll");
    action["fee"] = json!("20");
    assert!(commands::apply(b.clone(), "termDeposit", &action).is_err());
    action["feeCategoryId"] = json!("park");
    let b = write(b, action);
    let s = calculate(&b, "2026-12").unwrap();
    assert_eq!(
        (s.income, s.activity, s.net_worth),
        (190000, -2000, 60188000)
    );
    let r = reports::calculate(
        &b,
        &reports::Filter {
            from: "2026-12".into(),
            to: "2026-12".into(),
            account_ids: vec![],
            category_ids: vec![],
        },
    )
    .unwrap();
    assert_eq!(
        (
            r.income,
            r.spending,
            r.months[0].inflow,
            r.months[0].outflow
        ),
        (190000, 2000, 0, 0)
    );
    let q = liquidity::report(&b, &json!({"today":"2026-12-31"})).unwrap();
    assert_eq!(q["linked"], 50000000);
    assert_eq!(q["unlinked"], 188000);
    assert_eq!(q["categories"][0]["fundingGap"], 50000000);
    let t = terms(&b).unwrap().into_iter().find(Term::pending).unwrap();
    let remove = form(
        &b,
        &json!({"accountId":"cd","mode":"unlink","id":t.id,"categoryId":"park"}),
    )
    .unwrap();
    let updated = write(b, remove["params"].clone());
    assert_eq!(
        liquidity::report(&updated, &json!({"today":"2026-12-31"})).unwrap()["linked"],
        0
    );
    assert_eq!(
        calculate(&updated, "2026-12").unwrap().ready_to_assign,
        s.ready_to_assign
    );
}

#[test]
fn replacing_a_linked_category_merges_reservations_even_while_off_budget() {
    let mut b = sample();
    b.categories.push(
        serde_json::from_value(json!({"id":"other","name":"Other","group":"Savings","target":0}))
            .unwrap(),
    );
    let b = switch(write(b, open()), "includeBudget");
    let b = with_link(with_link(b, "park", "300"), "other", "200");
    let mut b = switch(b, "excludeBudget");
    let mut request = json!({"id":"park","replacement":"other"});
    let view = crate::category_replace::preview(&b, &request).unwrap();
    assert_eq!(view["usage"]["termDeposits"], 1);
    assert_eq!(view["used"], true);
    request["confirmedPreviewKey"] = view["previewKey"].clone();
    crate::category_replace::delete(&mut b, &request).unwrap();
    let mut b = switch(b, "includeBudget");
    let state = liquidity::report(&b, &json!({"today":"2026-12-01"})).unwrap();
    assert_eq!(state["linked"], 50000);
    assert_eq!(state["categories"][0]["categoryId"], "other");
    assert_eq!(state["categories"][0]["locked"], 50000);
    let mut request = json!({"id":"other","replacement":null});
    request["confirmedPreviewKey"] =
        crate::category_replace::preview(&b, &request).unwrap()["previewKey"].clone();
    crate::category_replace::delete(&mut b, &request).unwrap();
    assert!(terms(&b).unwrap()[0].links.is_empty());
}
