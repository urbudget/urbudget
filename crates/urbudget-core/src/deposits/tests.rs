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
        // Nothing is entered for it: the apps say it's expected.
        assert!(f.events.iter().filter(|e| e.schedule_id.is_none()).all(|e| e.expected && e.payee.starts_with("Term deposit · ")));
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
    assert_eq!((&cd["allocation"][0]["gain"], &cd["allocation"][0]["certificates"]), (&json!(190000), &json!(0)));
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
    // What the apps warn of is the lower of the two lines, and the same figure is the lowest they show.
    let least = q["minimum"].as_i64().unwrap().min(-5000000);
    assert_eq!(q["gap"]["amount"], -least);
    assert_eq!(q["lowest"]["amount"], least);
    assert!(q["gap"]["date"].as_str().unwrap() <= "2026-12-09");
    // A balance a day from today, so the chart shows the dip on its day and not only at month's end.
    let day = |key: &str| q[key].as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect::<Vec<_>>();
    let (known, line) = (day("known"), day("line"));
    assert_eq!((known.len(), line.len()), (31, 31));
    assert_eq!((known[0], known[7], known[8]), (10000000, 10000000, -5000000));
    assert_eq!(known.iter().chain(&line).min(), Some(&least));
    assert_eq!((*known.last().unwrap(), *line.last().unwrap()), (q["months"][0]["known"].as_i64().unwrap(), q["end"].as_i64().unwrap()));
    b.transactions.pop();
    let q = liquidity::report(&b, &json!({"today":"2026-12-01","through":"2026-12-31"})).unwrap();
    assert!(q["gap"].is_null() && q["lowest"]["amount"].as_i64().unwrap() >= 0);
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

#[test]
fn a_certificate_says_how_far_it_is_and_what_settles_it() {
    let b = write(sample(), open());
    let at = |b: &Budget, today: &str| report(b, &json!({"today":today,"accountId":"cd"})).unwrap()["certificates"][0].clone();
    let half = at(&b, "2026-12-09");
    assert_eq!((&half["progress"], &half["daysLeft"], &half["earned"]), (&json!(50), &json!(15), &json!(0)));
    assert_eq!((&half["next"]["due"], &half["next"]["soon"], &half["next"]["actions"]), (&json!(false), &json!(false), &json!([])));
    let near = at(&b, "2026-12-17");
    assert_eq!((&near["next"]["soon"], &near["next"]["date"], &near["next"]["principal"], &near["next"]["profit"]),
        (&json!(true), &json!("2026-12-24"), &json!(50000000), &json!(190000)));
    let late = at(&b, "2026-12-29");
    assert_eq!((&late["progress"], &late["daysLeft"], &late["next"]["due"], &late["next"]["soon"]), (&json!(100), &json!(-5), &json!(true), &json!(false)));
    // What the plan says is offered when the day comes; without a plan, both ways out are.
    for (plan, actions) in [("redeem", json!(["redeem"])), ("renewPrincipal", json!(["renewPrincipal"])), ("renewAll", json!(["renewAll"])), ("review", json!(["redeem", "renewAll"]))] {
        let mut p = open();
        p["plan"] = json!(plan);
        assert_eq!(at(&write(sample(), p), "2026-12-24")["next"]["actions"], actions);
    }
    // A payment before maturity is recorded as profit, whatever the plan.
    let mut p = open();
    p["maturity"] = json!("2027-11-24");
    p["interval"] = json!("1");
    let monthly = at(&write(sample(), p), "2026-12-24");
    assert_eq!((&monthly["next"]["maturity"], &monthly["next"]["actions"]), (&json!(false), &json!(["payout"])));
    // Settled, it has nothing next and keeps what it earned.
    let action = pay(&b, "redeem");
    let done = at(&write(b, action), "2026-12-31");
    assert_eq!((&done["next"], &done["earned"]), (&Value::Null, &json!(190000)));
}

#[test]
fn bank_entries_to_look_at_come_with_their_certificate_on_the_accounts_own_page() {
    let mut b = write(sample(), open());
    let mut x = b.transactions[0].clone();
    x.id = "import".into();
    x.transfer_account_id = None;
    x.transfer_status = None;
    x.date = "2026-12-24".into();
    x.amount = 50190000;
    x.extra.insert("bankImportIds".into(), json!(["bankROW"]));
    x.splits[0].amount = x.amount;
    x.payee = "Maturity".into();
    b.transactions.push(x);
    let id = terms(&b).unwrap()[0].id.clone();
    let own = report(&b, &json!({"today":"2026-12-24","accountId":"cd"})).unwrap();
    assert_eq!(own["matches"], json!([{"transactionId":"import","accountId":"bank","payee":"Maturity","date":"2026-12-24","amount":50190000,
        "actions":[{"mode":"redeem","id":id,"reference":"0060"}]}]));
    // Two reports of the same day differ in this alone.
    assert_eq!(report(&b, &json!({"today":"2026-12-24","accountIds":["cd"]})).unwrap()["matches"], json!([]));
    let f = form(&b, &json!({"accountId":"cd","mode":"redeem","id":id,"today":"2026-12-24","match":"import"})).unwrap();
    let field = |name: &str| f["fields"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap().clone();
    let entry = field("transactionId");
    assert_eq!((&entry["role"], &entry["value"]), (&json!("entry"), &json!("import")));
    assert_eq!(entry["options"][1]["entry"], json!({"date":"2026-12-24","account":"Checking","payee":"Maturity","amount":50190000}));
    assert_eq!((&field("destination")["role"], &field("destination")["more"]), (&json!("account"), &Value::Null));
    assert_eq!((&field("fee")["more"], &field("profitDestination")["more"]), (&json!(true), &json!(true)));
    assert_eq!((&field("categoryId")["options"][1]["group"], &field("categoryId")["options"][1]["label"]), (&json!("Goals"), &json!("Deposit")));
}
/// The sum a form shows as its figures are typed is what saving it does, for every step; and a
/// certificate that's only a number is called one.
#[test]
fn a_form_adds_up_to_what_is_saved() {
    let mut a = open();
    a["reference"] = json!("0060");
    let b = write(sample(), a);
    let id = terms(&b).unwrap()[0].id.clone();
    for mode in ["redeem", "partial", "payout", "renewAll", "renewPrincipal"] {
        let f = form(&b, &json!({"accountId":"cd","mode":mode,"id":id,"today":"2026-12-24"})).unwrap();
        assert_eq!(f["term"]["name"], "Certificate 0060");
        let fields = f["fields"].as_array().unwrap();
        let mut p = f["params"].clone();
        for x in fields {
            p[text(x, "name")] = x["value"].clone()
        }
        p["profit"] = json!("12");
        p["fee"] = json!("2");
        p["feeCategoryId"] = json!("park");
        p["date"] = json!("2026-12-24");
        if mode == "partial" {
            p["principal"] = json!("100")
        }
        let typed = |list: &Value| -> i64 {
            list.as_array().unwrap().iter().filter_map(|k| money(&p, k.as_str().unwrap()).unwrap()).sum()
        };
        let total = f["total"]["base"].as_i64().unwrap() + typed(&f["total"]["add"]) - typed(&f["total"]["less"]);
        let after = write(b.clone(), p);
        let rows = terms(&after).unwrap();
        let saved = if mode == "renewAll" {
            rows.iter().find(|t| t.pending()).unwrap().principal
        } else {
            let paid = rows.iter().find(|t| t.id == id).unwrap().payments.last().unwrap().clone();
            paid.principal + paid.profit - paid.fee
        };
        assert_eq!(total, saved, "{mode}");
    }
    // Paid at maturity, the account is asked for with what happens then; paid now, before the rest.
    let names = |mode: &str| -> Vec<String> {
        let f = form(&b, &json!({"accountId":"cd","mode":mode,"id":id,"today":"2026-12-24"})).unwrap();
        f["fields"].as_array().unwrap().iter().filter(|x| x["more"] != true).map(|x| text(x, "name").to_owned()).collect()
    };
    assert_eq!(names("renewAll").last().unwrap(), "destination");
    assert_eq!(names("renewPrincipal")[2], "destination");
    let mut worded = open();
    worded["reference"] = json!("Harbor 12");
    let b = write(sample(), worded);
    assert_eq!(query(&b)["certificates"][0]["name"], "Harbor 12");
}

fn monthly(rate: &str) -> Budget {
    let mut b = sample();
    b.accounts[1].opening_balance = 10_000_000;
    write(
        b,
        json!({"accountId":"cd","mode":"existing","date":"2026-01-01","maturity":"2027-01-01","principal":"100000","rate":rate,"interval":"1","destination":"bank","reference":"0060","plan":"redeem"}),
    )
}
fn step(b: Budget, mode: &str, more: Value) -> Budget {
    let mut p = json!({"accountId":"cd","mode":mode,"id":terms(&b).unwrap()[0].id,"destination":"bank"});
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    write(b, p)
}
fn still_to_come(b: &Budget) -> Vec<(String, i64)> {
    terms(b).unwrap()[0].projections().into_iter().map(|(date, profit, _)| (date, profit)).collect()
}
#[test]
fn a_payment_settles_its_date_whatever_the_bank_made_of_the_month() {
    let b = monthly("5");
    assert_eq!(still_to_come(&b)[..2], [("2026-02-01".to_owned(), 41666), ("2026-03-01".to_owned(), 41667)]);
    // 31 days, then 28: neither is an even share.
    let b = step(b, "payout", json!({"date":"2026-02-01","profit":"424.66"}));
    let b = step(b, "payout", json!({"date":"2026-03-02","profit":"383.56"}));
    let left = still_to_come(&b);
    assert_eq!((left.len(), left[0].0.as_str()), (10, "2026-04-01"));
    assert_eq!(left.iter().map(|r| r.1).sum::<i64>(), 500000 - 42466 - 38356, "the estimate stays the whole term's");
    let report = report(&b, &json!({"today":"2026-03-15"})).unwrap();
    assert_eq!((&report["certificates"][0]["next"]["date"], &report["certificates"][0]["next"]["due"]), (&json!("2026-04-01"), &json!(false)));
    // One missed stays due; one recorded late isn't taken for the next.
    let b = step(monthly("5"), "payout", json!({"date":"2026-03-01","profit":"383.56"}));
    assert_eq!(still_to_come(&b)[..2].iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["2026-02-01", "2026-04-01"]);
    let b = step(monthly("5"), "payout", json!({"date":"2026-02-20","profit":"424.66"}));
    assert_eq!(still_to_come(&b)[0].0, "2026-03-01");
    // Three months in one credit, and what was paid before the certificate was added.
    let b = step(monthly("5"), "payout", json!({"date":"2026-04-01","profit":"1232.88"}));
    assert_eq!(still_to_come(&b)[0].0, "2026-05-01");
    let mut rows = terms(&monthly("5")).unwrap();
    rows[0].paid_before = 80822;
    assert_eq!(rows[0].projections()[0].0, "2026-04-01");
    // Nothing is due yet and something small came: it settles no date.
    let b = step(monthly("5"), "payout", json!({"date":"2026-01-10","profit":"10"}));
    assert_eq!(still_to_come(&b)[0].0, "2026-02-01");
    // One month in two credits: the next month's is still to come.
    let b = step(monthly("5"), "payout", json!({"date":"2026-02-01","profit":"208.33"}));
    let b = step(b, "payout", json!({"date":"2026-02-03","profit":"208.34"}));
    assert_eq!(still_to_come(&b)[0].0, "2026-03-01");
    // Two months paid in full, then half taken out: what was one share is two of the smaller ones.
    let b = step(monthly("5"), "payout", json!({"date":"2026-02-01","profit":"416.66"}));
    let b = step(b, "payout", json!({"date":"2026-03-01","profit":"416.67"}));
    let b = step(b, "partial", json!({"date":"2026-03-02","principal":"50000","profit":"0"}));
    let b = step(b, "edit", json!({"date":"2026-01-01","maturity":"2027-01-01","principal":"100000","rate":"5","interval":"1","reference":"0060","plan":"redeem"}));
    assert_eq!(still_to_come(&b)[0].0, "2026-04-01");
}
#[test]
fn money_taken_out_early_stops_earning_that_day() {
    let b = step(monthly("5"), "partial", json!({"date":"2026-07-02","principal":"50000","profit":"0"}));
    let mut rows = terms(&b).unwrap();
    assert_eq!(rows[0].estimate(), None, "the old quote went with the withdrawal");
    rows[0].rate = Some(500);
    // 182 days on all of it, 183 on half.
    assert_eq!(rows[0].estimate(), Some(249_315 + 125_343));
    rows[0].payments.clear();
    assert_eq!(rows[0].estimate(), Some(500000));
}
#[test]
fn an_early_end_asks_what_the_bank_paid() {
    let b = monthly("5");
    let id = terms(&b).unwrap()[0].id.clone();
    let profit = |mode: &str, today: &str| {
        let f = form(&b, &json!({"accountId":"cd","mode":mode,"id":id,"today":today})).unwrap();
        let field = f["fields"].as_array().unwrap().iter().find(|f| f["name"] == "profit").unwrap()["value"].clone();
        (field, f["message"].is_string())
    };
    for mode in ["redeem", "renewAll", "renewPrincipal"] {
        assert_eq!(profit(mode, "2026-06-01"), (json!(""), true), "{mode}");
        assert_eq!(profit(mode, "2027-01-01"), (json!("5000.00"), false), "{mode}");
    }
}
#[test]
fn an_early_end_is_not_recorded_without_what_the_bank_paid() {
    let b = monthly("5");
    let end = |b: &Budget, mode: &str, date: &str, more: Value| {
        let mut p = json!({"accountId":"cd","mode":mode,"id":terms(b).unwrap()[0].id,"destination":"bank","date":date,"maturity":"2028-01-01","rate":"5","interval":"1","reference":"0060","plan":"redeem"});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        commands::apply(b.clone(), "termDeposit", &p).map(|_| ())
    };
    let asked = Err("Enter the profit the bank paid, or 0 if it paid none.".to_owned());
    for mode in ["redeem", "renewAll", "renewPrincipal"] {
        assert_eq!(end(&b, mode, "2026-06-01", json!({})), asked, "{mode}");
        assert_eq!(end(&b, mode, "2026-06-01", json!({"profit":""})), asked, "{mode}");
    }
    assert_eq!(end(&b, "redeem", "2026-06-01", json!({"profit":"0"})), Ok(()));
    assert_eq!(end(&b, "renewAll", "2026-06-01", json!({"profit":"12"})), Ok(()));
    let mut matured = b.clone();
    matured.extra.get_mut(KEY).unwrap()[0]["maturity"] = json!("2026-12-01");
    assert_eq!(end(&matured, "redeem", "2026-12-01", json!({})), Ok(()), "on its day a blank is none, as before");
}
#[test]
fn a_rate_keeps_its_four_decimals_and_older_versions_read_the_nearest() {
    let b = monthly("4.1250");
    let row = &b.extra[KEY][0];
    assert_eq!((&row["rate"], &row["ratePpm"]), (&json!(413), &json!(41250)));
    assert_eq!(terms(&b).unwrap()[0].estimate(), Some(412500));
    assert_eq!(query(&b)["certificates"][0]["ratePpm"], 41250);
    let id = row["id"].clone();
    let shown = |b: &Budget| {
        let f = form(b, &json!({"accountId":"cd","mode":"edit","id":id,"today":"2026-06-01"})).unwrap();
        f["fields"].as_array().unwrap().iter().find(|f| f["name"] == "rate").unwrap()["value"].clone()
    };
    assert_eq!(shown(&b), "4.125");
    // Two decimals are saved as they always were.
    let plain = monthly("4,25");
    assert_eq!((&plain.extra[KEY][0]["rate"], plain.extra[KEY][0].get("ratePpm")), (&json!(425), None));
    // An earlier version that changed the rate and kept the rest is believed.
    let mut changed = b.clone();
    changed.extra.get_mut(KEY).unwrap()[0]["rate"] = json!(500);
    assert_eq!(terms(&changed).unwrap()[0].estimate(), Some(500000));
    assert!(commands::apply(sample(), "termDeposit", &json!({"accountId":"cd","mode":"existing","date":"2026-01-01","maturity":"2027-01-01","principal":"1","rate":"4.12345","destination":"bank","reference":"1"})).is_err());
}
#[test]
fn an_account_a_certificate_pays_into_stays_open() {
    let mut b = monthly("5");
    b.accounts.push(serde_json::from_value(json!({"id":"other","name":"Other","kind":"cash","openingBalance":0,"archived":false})).unwrap());
    let close = |b: Budget, id: &str| commands::apply(b, "accountUpdate", &json!({"id":id,"archived":true})).map(|o| o.budget);
    assert_eq!(close(b.clone(), "bank").unwrap_err(), "Certificate 0060 pays into this account. Choose another account for it first.");
    assert!(close(b.clone(), "other").is_ok());
    assert!(serde_json::to_value(reports::forecast(&b, "2026-12-15", "2027-01-31").unwrap()).unwrap().get("closedPayouts").is_none());
    // Renewed with its profit, it pays into no account.
    let mut renews = b.clone();
    renews.extra.get_mut(KEY).unwrap()[0]["plan"] = json!("renewAll");
    renews.extra.get_mut(KEY).unwrap()[0]["interval"] = json!(0);
    assert!(close(renews, "bank").is_ok());
    // One closed by an earlier version: the forecast says what it leaves out.
    b.accounts[0].archived = true;
    let f = serde_json::to_value(reports::forecast(&b, "2026-12-15", "2027-01-31").unwrap()).unwrap();
    assert_eq!(f["closedPayouts"], json!([{"accountId":"cd","name":"Certificate 0060","destination":"Checking"}]));
    let f = serde_json::to_value(reports::forecast(&b, "2026-12-15", "2026-12-31").unwrap()).unwrap();
    assert!(f.get("closedPayouts").is_none(), "nothing was due by then");
}

#[test]
fn a_split_credit_keeps_earlier_arrears_and_the_same_forecast() {
    let one = step(monthly("5"), "payout", json!({"date":"2026-03-01","profit":"383.56"}));
    let first = step(monthly("5"), "payout", json!({"date":"2026-03-01","profit":"191.78"}));
    let split = step(first, "payout", json!({"date":"2026-03-02","profit":"191.78"}));
    assert_eq!(still_to_come(&split), still_to_come(&one));
    let view = report(&split, &json!({"today":"2026-03-15"})).unwrap();
    let next = &view["certificates"][0]["next"];
    assert_eq!(next["date"], "2026-02-01");
    assert_eq!(next["due"], true);

    // A genuine catch-up in the same period also settles February.
    let caught_up = step(split, "payout", json!({"date":"2026-03-03","profit":"424.66"}));
    assert_eq!(still_to_come(&caught_up)[0].0, "2026-04-01");
}
