//! The money figures the apps read from the engine instead of working out themselves, through the
//! JSON reads exactly as the apps call them (`commands::read`).
use serde_json::{json, Value};
use urbudget_core::{commands, domain::Budget};

fn read(b: &Budget, method: &str, params: Value) -> Value {
    commands::read(b, method, &params).unwrap_or_else(|e| panic!("{method}: {e}"))
}

fn tx(id: &str, date: &str, account: &str, payee: &str, category: Option<&str>, amount: i64) -> Value {
    json!({"id": id, "date": date, "accountId": account, "payee": payee, "memo": "", "amount": amount, "status": "cleared",
        "splits": [{"categoryId": category, "amount": amount}], "transferAccountId": null, "transferStatus": null})
}

/// October 2026 on a budget with a target of each kind, cash and card overspending, a hidden
/// category carrying money in, and spending that still needs a category.
fn october() -> Budget {
    serde_json::from_value(json!({
        "schemaVersion": 3, "name": "Figures", "currency": "USD", "calculationAsOfMonth": "2026-10",
        "expectedIncome": 300000, "groupOrder": ["Bills", "Savings"],
        "accounts": [
            {"id": "cash", "name": "Checking", "kind": "cash", "archived": false, "openingBalance": 100000},
            {"id": "card", "name": "Card", "kind": "credit", "archived": false, "openingBalance": 0, "creditLimit": 50000}
        ],
        "categories": [
            {"id": "rent", "name": "Rent", "group": "Bills", "target": 50000, "goal": {"goal_type": "MF", "goal_creation_month": "2026-01-01"}},
            {"id": "save", "name": "Rainy day", "group": "Savings", "target": 100000, "goal": {"goal_type": "TB", "goal_creation_month": "2026-01-01"}},
            {"id": "fun", "name": "Fun", "group": "Living", "target": 0},
            {"id": "food", "name": "Food", "group": "Living", "target": 0},
            {"id": "old", "name": "Old", "group": "Living", "target": 0, "hidden": true},
            {"id": "payment", "name": "Card", "group": "Credit Card Payments", "target": 0, "paymentAccountId": "card"}
        ],
        "assignments": [
            {"month": "2026-09", "categoryId": "old", "amount": 5000},
            {"month": "2026-10", "categoryId": "rent", "amount": 30000},
            {"month": "2026-10", "categoryId": "save", "amount": 40000},
            {"month": "2026-10", "categoryId": "fun", "amount": 10000}
        ],
        "transactions": [
            tx("t1", "2026-10-03", "cash", "Fair", Some("fun"), -15000),
            tx("t2", "2026-10-04", "card", "Market", Some("food"), -5000),
            tx("t3", "2026-10-05", "cash", "Somewhere", None, -2000)
        ]
    })).unwrap()
}

fn row<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["categories"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()
}

#[test]
fn budget_rows_carry_their_pill_state_and_what_an_undated_balance_still_needs() {
    let s = read(&october(), "calculate", json!({"month": "2026-10"}));
    let status = |id: &str| row(&s, id)["status"].as_str().unwrap().to_owned();
    assert_eq!(status("rent"), "underfunded");
    assert_eq!(status("save"), "positive");
    assert_eq!(status("fun"), "negative");
    assert_eq!(status("food"), "credit");
    assert_eq!(status("old"), "positive");
    // The card's unfunded 50.00 is what its payment category asks for.
    assert_eq!(status("payment"), "underfunded");
    // 1,000.00 to save, 400.00 held: 600.00 more eventually; nothing for a dated or monthly target.
    assert_eq!(row(&s, "save")["eventually"], 60000);
    assert_eq!(row(&s, "rent")["eventually"], 0);
    // Needed with overspending, and what scheduled payments leave uncovered.
    let still = |id: &str| row(&s, id)["stillNeeded"].as_i64().unwrap();
    assert_eq!((still("rent"), still("fun"), still("save")), (20000, 5000, 0));
    assert_eq!(s["monthFunding"]["needed"].as_i64().unwrap(),
        s["categories"].as_array().unwrap().iter().filter(|c| c["id"] != "old").map(|c| c["stillNeeded"].as_i64().unwrap()).sum::<i64>());
    assert_eq!(row(&s, "rent")["scheduledGap"], 0);
    // Snoozed, it asks nothing, eventually included.
    let mut b = october();
    b.categories[1].extra.get_mut("goal").unwrap()["goal_snoozed_at"] = json!("2026-10-02");
    let snoozed = read(&b, "calculate", json!({"month": "2026-10"}));
    assert_eq!(row(&snoozed, "save")["eventually"], 0);
}

#[test]
fn the_month_totals_add_up_as_the_budget_page_shows_them() {
    let s = read(&october(), "calculate", json!({"month": "2026-10"}));
    // Carried over: the hidden category's September money.
    assert_eq!(s["carried"], 5000);
    assert_eq!(s["availableWithUncategorized"].as_i64().unwrap(), s["available"].as_i64().unwrap() - 2000);
    assert_eq!(s["activityWithUncategorized"].as_i64().unwrap(), s["activity"].as_i64().unwrap() - 2000);
    // Carried + assigned + activity = available, with uncategorized spending on both sides.
    assert_eq!(s["carried"].as_i64().unwrap() + s["assigned"].as_i64().unwrap() + s["activityWithUncategorized"].as_i64().unwrap(),
        s["availableWithUncategorized"].as_i64().unwrap());
    let groups: Vec<(String, bool, i64, i64, i64)> = s["groups"].as_array().unwrap().iter().map(|g| (g["name"].as_str().unwrap().to_owned(),
        g["hidden"].as_bool().unwrap(), g["assigned"].as_i64().unwrap(), g["activity"].as_i64().unwrap(), g["available"].as_i64().unwrap())).collect();
    let payment_available = row(&s, "payment")["available"].as_i64().unwrap();
    assert_eq!(groups, vec![
        ("Bills".to_owned(), false, 30000, 0, 30000),
        ("Savings".to_owned(), false, 40000, 0, 40000),
        ("Living".to_owned(), false, 10000, -20000, -10000),
        ("Credit Card Payments".to_owned(), false, 0, payment_available, payment_available),
        (String::new(), true, 0, 0, 5000),
    ]);
}

#[test]
fn month_funding_gives_its_percent_and_what_expected_income_leaves_after_targets() {
    let s = read(&october(), "calculate", json!({"month": "2026-10"}));
    let f = &s["monthFunding"];
    let (required, funded) = (f["required"].as_i64().unwrap(), f["funded"].as_i64().unwrap());
    assert_eq!((required, funded), (150000, 70000));
    assert_eq!(f["percent"], 46, "70,000 of 150,000 is 46.7%, rounded down");
    assert_eq!(f["expectedIncome"], 300000);
    assert_eq!(f["leftAfterTargets"].as_i64().unwrap(), 300000 - f["monthTargets"].as_i64().unwrap());
    // Nothing asked: 100%. No expected income: nothing left to say.
    let mut b = october();
    b.categories.iter_mut().for_each(|c| { c.target = 0; c.extra.remove("goal"); });
    b.extra.remove("expectedIncome");
    let f = read(&b, "calculate", json!({"month": "2026-10"}))["monthFunding"].clone();
    assert_eq!((f["required"].as_i64(), f["percent"].as_i64()), (Some(0), Some(100)));
    assert!(f["leftAfterTargets"].is_null() && f["expectedIncome"].is_null());
}

#[test]
fn category_moves_list_each_change_and_what_was_never_itemised() {
    let mut b = october();
    b.extra.insert("moneyMoves".into(), json!([
        {"at": "2026-10-01T09:00:00Z", "month": "2026-10", "description": "Assigned", "kind": "assign", "changes": [{"categoryId": "fun", "amount": 4000}]},
        {"at": "2026-10-02T09:00:00Z", "month": "2026-10", "description": "Moved", "kind": "move",
            "changes": [{"categoryId": "rent", "amount": -1000}, {"categoryId": "fun", "amount": 1000}]}
    ]));
    let moves = read(&b, "categoryMoves", json!({"categoryId": "fun", "month": "2026-10"}));
    assert_eq!(moves["assigned"], 10000);
    assert_eq!(moves["earlier"], 5000, "100.00 assigned, 50.00 itemised");
    assert_eq!(moves["moves"][1], json!({"index": 1, "at": "2026-10-02T09:00:00Z", "kind": "move", "description": "Moved",
        "amount": 1000, "otherCategoryId": "rent"}));
}

#[test]
fn a_quick_assign_preview_is_what_the_action_does_for_every_option() {
    let b = october();
    let ids = ["rent", "save", "fun", "food", "payment"];
    let options = read(&b, "autoAssignOptions", json!({"month": "2026-10", "categories": ids, "limitToAvailable": true,
        "asOfMonth": "2026-10", "asOfDate": "2026-10-15"}));
    for mode in urbudget_core::workflows::QUICK_ASSIGN {
        let p = read(&b, "autoAssignPreview", json!({"month": "2026-10", "mode": mode, "categories": ids, "limitToAvailable": true,
            "asOfMonth": "2026-10", "asOfDate": "2026-10-15"}));
        let mut applied = b.clone();
        applied.extra.insert("calculationAsOfDate".into(), json!("2026-10-15"));
        let applied = urbudget_core::workflows::apply(applied, &json!({"type": "autoAssign", "month": "2026-10", "mode": mode,
            "categories": ids, "limitToAvailable": true})).unwrap();
        let after = read(&applied, "calculate", json!({"month": "2026-10"}));
        let changes = p["changes"].as_array().unwrap();
        for c in changes {
            assert_eq!(row(&after, c["id"].as_str().unwrap())["assigned"], c["after"], "{mode}");
            assert_eq!(row(&after, c["id"].as_str().unwrap())["available"], c["availableAfter"], "{mode}");
        }
        let net: i64 = changes.iter().map(|c| c["after"].as_i64().unwrap() - c["before"].as_i64().unwrap()).sum();
        assert_eq!(p["net"].as_i64().unwrap(), net, "{mode}");
        assert_eq!(p["assigns"].as_i64().unwrap() - p["returns"].as_i64().unwrap(), net, "{mode}");
        assert_eq!(p["count"].as_u64().unwrap() as usize, changes.len(), "{mode}");
        assert_eq!(p["unassignedAfter"], after["readyToAssign"], "{mode}");
        let overspent = after["categories"].as_array().unwrap().iter().filter(|c| c["available"].as_i64().unwrap() < 0).count();
        assert_eq!(p["overspentAfter"].as_u64().unwrap() as usize, overspent, "{mode}");
        // The options list says the same of each.
        assert_eq!(options[mode], json!({"net": p["net"], "count": p["count"], "assigns": p["assigns"], "returns": p["returns"]}), "{mode}");
    }
    // Resetting Assigned returns everything the selection had.
    let reset = read(&b, "autoAssignPreview", json!({"month": "2026-10", "mode": "resetAssigned", "categories": ["rent", "fun"],
        "asOfMonth": "2026-10"}));
    assert_eq!((reset["net"].as_i64(), reset["assigns"].as_i64(), reset["returns"].as_i64(), reset["count"].as_u64()),
        (Some(-40000), Some(0), Some(40000), Some(2)));
    assert!(commands::read(&b, "autoAssignPreview", &json!({"month": "2026-10", "mode": "nonsense", "categories": ["rent"]})).is_err());
}

#[test]
fn the_schedules_summary_counts_every_occurrence_in_the_window_and_each_accounts_side() {
    let mut b = october();
    let schedule = |id: &str, next: Option<&str>, frequency: &str, paused: bool, t: Value| json!({"id": id, "nextDate": next,
        "anchorDate": next.unwrap_or("2026-10-01"), "frequency": frequency, "paused": paused, "transaction": t});
    let mut payment = tx("pay-template", "2026-10-20", "cash", "Card", None, -20000);
    payment["splits"] = json!([]);
    payment["transferAccountId"] = json!("card");
    b.extra.insert("schedules".into(), json!([
        // Missed on the 1st and due again on November 1st: both still to enter.
        schedule("rent", Some("2026-10-01"), "monthly", false, tx("rent-template", "2026-10-01", "cash", "Landlord", Some("rent"), -50000)),
        // Weekly pay: four paydays in the window, not just the next one.
        schedule("pay", Some("2026-10-16"), "weekly", false, tx("pay-in", "2026-10-16", "cash", "Employer", None, 100000)),
        // A card payment is money out of checking and money in to the card.
        schedule("card", Some("2026-10-20"), "monthly", false, payment),
        schedule("gym", Some("2026-10-12"), "monthly", true, tx("gym-template", "2026-10-12", "cash", "Gym", Some("fun"), -3000)),
        schedule("done", None, "never", false, tx("done-template", "2026-09-12", "cash", "Old", Some("fun"), -3000))
    ]));
    let s = read(&b, "schedulesSummary", json!({"today": "2026-10-10"}));
    assert_eq!(s["through"], "2026-11-09");
    assert_eq!((s["active"].as_u64(), s["paused"].as_u64()), (Some(3), Some(1)));
    assert_eq!((s["due"].as_u64(), s["goingOut"].as_i64(), s["comingIn"].as_i64()), (Some(7), Some(120000), Some(400000)));
    // Each account counts what's due in it: the card payment in checking and in the card.
    assert_eq!(s["accounts"], json!([
        {"accountId": "cash", "due": 7, "comingIn": 400000, "goingOut": 120000},
        {"accountId": "card", "due": 1, "comingIn": 20000, "goingOut": 0}
    ]));
    // An occurrence already entered isn't due any more.
    let mut entered = tx("rent-oct", "2026-10-01", "cash", "Landlord", Some("rent"), -50000);
    entered["scheduleId"] = json!("rent");
    entered["scheduledDate"] = json!("2026-10-01");
    b.transactions.push(serde_json::from_value(entered).unwrap());
    let s = read(&b, "schedulesSummary", json!({"today": "2026-10-10"}));
    assert_eq!((s["due"].as_u64(), s["goingOut"].as_i64()), (Some(6), Some(70000)));
    assert_eq!((s["accounts"][0]["due"].as_u64(), s["accounts"][1]["due"].as_u64()), (Some(6), Some(1)));
}

#[test]
fn accounts_carry_credit_left_and_the_sections_their_totals() {
    let mut b = october();
    b.accounts.push(serde_json::from_value(json!({"id": "house", "name": "House", "kind": "tracking", "archived": false, "openingBalance": 30000000})).unwrap());
    b.accounts.push(serde_json::from_value(json!({"id": "iou", "name": "IOU", "kind": "tracking", "archived": false, "openingBalance": 5000, "netWorth": false})).unwrap());
    b.accounts.push(serde_json::from_value(json!({"id": "old", "name": "Old", "kind": "cash", "archived": true, "openingBalance": 700})).unwrap());
    let s = read(&b, "calculate", json!({"month": "2026-10"}));
    let account = |id: &str| s["accounts"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap().clone();
    // 500.00 limit, 50.00 owed: 450.00 left. No limit, nothing to say.
    assert_eq!(account("card")["creditLeft"], 45000);
    assert!(account("cash")["creditLeft"].is_null());
    let cash = account("cash")["balance"].as_i64().unwrap();
    // The IOU is left out of net worth, so out of its section's total.
    assert_eq!(s["accountTotals"], json!({"cash": cash, "credit": -5000, "tracking": 30000000, "closed": 700}));
}

#[test]
fn the_card_payment_preview_says_what_isnt_set_aside_yet() {
    let b = october();
    let p = read(&b, "cardPaymentPreview", json!({"cardId": "card", "month": "2026-10"}));
    // The card owes 50.00 and its payment category holds nothing of it.
    assert_eq!((p["owed"].as_i64(), p["aside"].as_i64(), p["notSetAside"].as_i64()), (Some(5000), Some(0), Some(5000)));
}

#[test]
fn a_rows_scheduled_gap_is_what_its_bills_take_beyond_available() {
    let mut b = october();
    b.extra.insert("schedules".into(), json!([{"id": "rent", "nextDate": "2026-10-25", "anchorDate": "2026-10-25", "frequency": "monthly",
        "paused": false, "transaction": tx("rent-template", "2026-10-25", "cash", "Landlord", Some("rent"), -45000)}]));
    let s = read(&b, "calculate", json!({"month": "2026-10"}));
    // 450.00 due, 300.00 held: 150.00 not covered.
    assert_eq!(row(&s, "rent")["upcoming"], 45000);
    assert_eq!(row(&s, "rent")["scheduledGap"], 15000);
}

/// August to October: two paydays, spending each month, a refund, and October's card purchase.
fn three_months() -> Budget {
    let mut b = october();
    for t in [
        tx("a1", "2026-08-01", "cash", "Employer", None, 300000),
        tx("a2", "2026-08-10", "cash", "Market", Some("food"), -20000),
        tx("s1", "2026-09-01", "cash", "Employer", None, 300000),
        tx("s2", "2026-09-12", "cash", "Market", Some("food"), -40000),
        tx("s3", "2026-09-13", "cash", "Fair", Some("fun"), 1000),
    ] {
        b.transactions.push(serde_json::from_value(t).unwrap());
    }
    b
}

#[test]
fn a_report_carries_each_views_headline_figures() {
    let r = read(&three_months(), "reports", json!({"from": "2026-08", "to": "2026-10", "today": "2026-10-15"}));
    let n = |v: &Value| v.as_i64().unwrap_or_else(|| panic!("not a number: {v}"));
    // Spending by group, the month's and the range's; spending without a category has its own key.
    assert_eq!(r["groups"], json!({"Living": 79000, "__uncategorized": 2000}));
    assert_eq!(r["months"][2]["groups"], json!({"Living": 20000, "__uncategorized": 2000}));
    // Income and spending: the surplus, its rate (thousandths of a percent) and running total.
    assert_eq!((n(&r["netIncome"]), n(&r["surplusRate"])), (519000, 86500));
    assert_eq!(r["months"][0]["surplusRate"], 93333);
    assert_eq!(r["months"][2]["surplusRate"], Value::Null);
    assert_eq!(r["months"].as_array().unwrap().iter().map(|m| n(&m["runningNetIncome"])).collect::<Vec<_>>(), [280000, 541000, 519000]);
    assert_eq!((&r["surplusMonths"], &r["bestMonth"], &r["incomeLead"]), (&json!(2), &json!("2026-08"), &json!("spendingLess")));
    // Cash flow: each month's net and its running total, the range's in, out and net.
    let mut running = 0;
    for m in r["months"].as_array().unwrap() {
        assert_eq!(n(&m["netFlow"]), n(&m["inflow"]) - n(&m["outflow"]));
        running += n(&m["netFlow"]);
        assert_eq!(n(&m["runningNetFlow"]), running);
    }
    assert_eq!((n(&r["netFlow"]), n(&r["netFlow"])), (running, n(&r["inflow"]) - n(&r["outflow"])));
    // Net worth: 1,000.00 before August, its monthly changes, and the rest of it beyond markets.
    assert_eq!(n(&r["openingNetWorth"]), 100000);
    assert_eq!(r["months"].as_array().unwrap().iter().map(|m| n(&m["netWorthChange"])).collect::<Vec<_>>(), [280000, 261000, -22000]);
    assert_eq!((n(&r["netWorthChange"]), n(&r["market"]), n(&r["otherChange"])), (519000, 0, 519000));
    // Balances: each account from before the range to its end, with its low and high.
    assert_eq!(r["accountsRange"], json!([
        {"accountId": "cash", "start": 100000, "end": 624000, "change": 524000, "low": 380000, "high": 641000, "idle": false},
        {"accountId": "card", "start": 0, "end": -5000, "change": -5000, "low": -5000, "high": 0, "idle": false}
    ]));
    assert_eq!(r["biggestMover"], "cash");
    // Income, categories and payees.
    assert_eq!((n(&r["incomeReceived"]), n(&r["incomeTakenOut"]), &r["biggestSource"], n(&r["incomeMonths"])), (600000, 0, &json!("Employer"), 2));
    assert_eq!((n(&r["spendingPerMonth"]), n(&r["categoriesWithSpending"]), &r["biggestCategory"]), (27000, 3, &json!("food")));
    // The other averages over the same three months, rounded half up as every average is.
    assert_eq!((n(&r["incomePerMonth"]), n(&r["surplusPerMonth"])), (200000, 173000));
    assert_eq!(n(&r["netFlowPerMonth"]), (2 * n(&r["netFlow"]) + 3).div_euclid(6));
    assert_eq!((n(&r["groupsWithSpending"]), &r["biggestGroup"]), (2, &json!("Living")));
    assert_eq!((n(&r["payeeSpending"]), n(&r["payeeRefunds"]), n(&r["topFivePayees"])), (81000, 0, 81000));
    assert_eq!((n(&r["transactionCount"]), n(&r["averagePerTransaction"])), (6, 13500));
    assert_eq!(r["payees"]["Market"]["average"], 21667);
    // October's 220.00 against August's 200.00: ten percent more, so up.
    assert_eq!(r["trend"], json!({"months": 1, "recent": 22000, "earlier": 20000, "change": 10000, "direction": "up"}));
    // Few enough groups and sources that nothing folds; each has its place in the palette.
    assert_eq!(r["folds"]["groups"]["other"], json!(null));
    assert_eq!(r["folds"]["incomeSources"]["parts"], json!([{"key": "Employer", "slot": 0, "amount": 600000, "months": [300000, 300000, 0]}]));
    // The calendar runs to the 15th: 76 days, five with spending (the refund's day isn't one),
    // listed most first with the Biggest day leading, and the days it draws.
    assert_eq!(r["calendar"], json!({"days": 76, "average": 1066, "noSpendDays": 71,
        "biggestDay": {"date": "2026-09-12", "amount": 40000}, "weekdays": [364, 2000, 0, 0, 0, 0, 5000],
        "biggestDays": [{"date": "2026-09-12", "amount": 40000}, {"date": "2026-08-10", "amount": 20000}, {"date": "2026-10-03", "amount": 15000},
            {"date": "2026-10-04", "amount": 5000}, {"date": "2026-10-05", "amount": 2000}],
        "from": "2026-08-01", "to": "2026-10-15"}));
    assert_eq!(r["spendingPerDay"], 1066);
    // Money in and out a month, and each group's, category's and source's average, a month and a day.
    assert_eq!((n(&r["inflowPerMonth"]), n(&r["outflowPerMonth"])), ((n(&r["inflow"]) * 2 + 3).div_euclid(6), (n(&r["outflow"]) * 2 + 3).div_euclid(6)));
    assert_eq!(r["averages"]["groups"], json!({"Living": 26333, "__uncategorized": 667}));
    assert_eq!(r["averages"]["groupsPerDay"], json!({"Living": 1039, "__uncategorized": 26}));
    assert_eq!(r["averages"]["incomeSources"], json!({"Employer": 200000}));
    assert_eq!(r["averages"]["categories"]["food"], 21667);
    // September spent the most; October is still going, so August is the least of those over.
    assert_eq!((&r["highestMonth"], &r["lowestMonth"]), (&json!("2026-09"), &json!("2026-08")));
    // From 1,000.00 to 6,190.00: 519% up; markets made none of it.
    assert_eq!((&r["netWorthChangeRate"], &r["marketShare"]), (&json!(519000), &Value::Null));
    // October is still going: September is compared with August.
    assert_eq!(r["changes"], json!({"month": "2026-09", "months": 1,
        "groups": {"Living": {"change": 19000, "average": 20000}},
        "categories": {"food": {"change": 20000, "average": 20000}, "fun": {"change": -1000, "average": 0}}}));
    let ages: Vec<i64> = r["ageOfMoneyByMonth"].as_object().unwrap().values().filter_map(Value::as_i64).collect();
    assert_eq!((r["cashAge"]["highest"].as_i64(), r["cashAge"]["lowest"].as_i64()), (ages.iter().copied().max(), ages.iter().copied().min()));

    // Without a today, October is the month compared, against the two before it.
    let whole = read(&three_months(), "reports", json!({"from": "2026-08", "to": "2026-10"}));
    assert_eq!(whole["calendar"]["days"], 92);
    assert_eq!(whole["changes"]["groups"], json!({"Living": {"change": -9500, "average": 29500}, "__uncategorized": {"change": 2000, "average": 0}}));
}

#[test]
fn a_drill_adds_up_its_lines_and_income_drills_by_source() {
    let b = three_months();
    let d = read(&b, "reportDrill", json!({"from": "2026-08", "to": "2026-10", "dimension": "payee", "key": "Market"}));
    assert_eq!((&d["total"], &d["transactionCount"], &d["average"]), (&json!(65000), &json!(3), &json!(21667)));
    // The lines newest first, as the register lists them; `reportDetails` keeps the report's order.
    let mut details = read(&b, "reportDetails", json!({"from": "2026-08", "to": "2026-10", "dimension": "payee", "key": "Market"}));
    details.as_array_mut().unwrap().reverse();
    assert_eq!(d["items"], details);
    assert!(d.get("whole").is_none());
    // A refund counts against its payee: 150.00 less 10.00 over two transactions.
    let fair = read(&b, "reportDrill", json!({"from": "2026-08", "to": "2026-10", "dimension": "payee", "key": "Fair"}));
    assert_eq!((&fair["total"], &fair["transactionCount"], &fair["average"]), (&json!(14000), &json!(2), &json!(7000)));
    // Income by source: money received is positive, as the report's incomeSources.
    let pay = read(&b, "reportDrill", json!({"from": "2026-08", "to": "2026-10", "dimension": "income", "key": "Employer"}));
    assert_eq!((&pay["total"], &pay["transactionCount"]), (&json!(600000), &json!(2)));
    assert_eq!(pay["items"].as_array().unwrap().iter().map(|c| c["amount"].as_i64().unwrap()).collect::<Vec<_>>(), [300000, 300000]);
    assert_eq!(pay["items"][0]["categoryId"], "");
    let nothing = read(&b, "reportDrill", json!({"from": "2026-10", "to": "2026-10", "dimension": "income", "key": "Employer"}));
    assert_eq!((&nothing["total"], &nothing["transactionCount"], &nothing["average"]), (&json!(0), &json!(0), &Value::Null));
}

#[test]
fn the_forecast_gives_its_daily_line_lowest_point_month_ends_and_coming_ups_balance() {
    let mut b = october();
    for t in [
        tx("f1", "2026-10-20", "cash", "Landlord", Some("rent"), -50000),
        tx("f2", "2026-11-15", "cash", "Employer", None, 300000),
    ] {
        b.transactions.push(serde_json::from_value(t).unwrap());
    }
    let mut paid: Value = tx("f3", "2026-11-02", "cash", "Card", None, -5000);
    paid["transferAccountId"] = json!("card");
    paid["transferStatus"] = json!("cleared");
    b.transactions.push(serde_json::from_value(paid).unwrap());
    let f = read(&b, "forecast", json!({"today": "2026-10-10", "through": "2026-12-31", "accountIds": []}));
    let ints = |v: &Value| v.as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect::<Vec<_>>();
    // 1,000.00 less 170.00 in cash, 50.00 on the card: 780.00 at the end of today, in both of the
    // budget's accounts (none asked for is every one).
    assert_eq!((&f["opening"], &f["accountCount"]), (&json!(78000), &json!(2)));
    // The card payment moves money between two of the accounts: it's neither in nor out.
    assert_eq!((&f["knownIn"], &f["knownOut"]), (&json!(300000), &json!(50000)));
    let (known, line, change) = (ints(&f["known"]), ints(&f["line"]), ints(&f["ahead"]["change"]));
    assert_eq!(known.len(), 83);
    assert_eq!((known[0], known[9], known[10], known[82]), (78000, 78000, 28000, 328000));
    for i in 0..line.len() {
        assert_eq!(line[i], known[i] + change.get(i).or(change.last()).copied().unwrap_or(0));
    }
    let low = (0..line.len()).fold(0, |low, i| if line[i] < line[low] { i } else { low });
    assert_eq!(f["lowest"]["balance"], line[low]);
    assert_eq!(f["end"], *line.last().unwrap());
    assert_eq!(f["monthEnds"].as_array().unwrap().iter().map(|p| p["date"].as_str().unwrap()).collect::<Vec<_>>(), ["2026-10-31", "2026-11-30", "2026-12-31"]);
    assert_eq!(f["monthEnds"][1]["balance"], line[51]);
    // Coming up's balance runs from the opening through known and planned lines alike.
    let mut running = 78000;
    for l in f["comingUp"].as_array().unwrap() {
        running += l["amount"].as_i64().unwrap();
        assert_eq!(l["balance"], running);
    }
    assert_eq!(f["comingUp"].as_array().unwrap().iter().filter(|l| l.get("event").is_some()).count(), 2);
    // Of the cash account alone, the card payment is money out.
    let cash = read(&b, "forecast", json!({"today": "2026-10-10", "through": "2026-12-31", "accountIds": ["cash"]}));
    assert_eq!((&cash["opening"], &cash["knownOut"], &cash["accountCount"]), (&json!(83000), &json!(55000), &json!(1)));
    // An account that isn't in the budget isn't one of them.
    let asked = read(&b, "forecast", json!({"today": "2026-10-10", "through": "2026-12-31", "accountIds": ["cash", "nowhere"]}));
    assert_eq!(asked["accountCount"], 1);
}
