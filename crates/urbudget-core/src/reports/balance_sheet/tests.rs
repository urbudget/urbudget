use super::*;
use serde_json::{json, Value};

/// The shared investments fixture's budget: a checking account, four accounts with holdings
/// (Long term, Pension, Trading and Euro funds) and one valued by hand (Old workplace plan).
fn fixture() -> Budget {
    let path = format!("{}/../../shared/fixtures/investments-report.json", env!("CARGO_MANIFEST_DIR"));
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    serde_json::from_value(kept["budget"].clone()).unwrap()
}
fn range(from: &str, to: &str) -> Filter {
    serde_json::from_value(json!({"from": from, "to": to})).unwrap()
}
fn sheet(b: &Budget, from: &str, to: &str) -> BalanceSheet {
    read(b, &range(from, to), Some("2026-11-17")).unwrap()
}
fn holdings_of<'a>(b: &'a mut Budget, account: &str) -> &'a mut Value {
    b.extra.get_mut(crate::investments::KEY).and_then(Value::as_array_mut).unwrap().iter_mut().find(|e| e["accountId"] == account).unwrap()
}
/// (key, section, start, end) of each line.
fn lines(lines: &[SheetLine]) -> Vec<(&str, &str, Option<i64>, i64)> {
    lines.iter().map(|l| (l.key.as_str(), l.section, l.start, l.end)).collect()
}

/// A budget of these accounts, transactions and holdings records, in October 2026.
fn budget(accounts: Value, transactions: &[Value], held: Value) -> Budget {
    serde_json::from_value(json!({"schemaVersion": 3, "name": "Sheet", "currency": "USD", "accounts": accounts, "categories": [],
        "assignments": [], "transactions": transactions, "investments": held})).unwrap()
}
fn account(id: &str, kind: &str, type_: &str) -> Value {
    let mut a = json!({"id": id, "name": id, "kind": kind, "archived": false, "openingBalance": 0});
    if !type_.is_empty() {
        a["accountType"] = json!(type_);
    }
    a
}
fn tx(id: &str, date: &str, account: &str, amount: i64) -> Value {
    json!({"id": id, "date": date, "accountId": account, "payee": "Someone", "memo": "", "amount": amount, "status": "cleared",
        "splits": [{"categoryId": null, "amount": amount}], "transferAccountId": null, "transferStatus": null})
}
/// What a broker said an account held on `as_of`: positions of these kinds and values, and cash.
fn held(account: &str, as_of: &str, positions: &[(&str, &str, i64)], cash: i64, values: Value) -> Value {
    let positions: Vec<Value> = positions
        .iter()
        .map(|(symbol, kind, value)| json!({"symbol": symbol, "name": symbol, "kind": kind, "currency": "USD", "quantity": "1", "price": "1",
            "value": value, "cost": null, "gain": null, "isin": format!("ISIN{symbol}")}))
        .collect();
    let total = positions.iter().map(|p| p["value"].as_i64().unwrap()).sum::<i64>() + cash;
    json!({"accountId": account, "source": "ibkr", "sourceAccount": "U1", "asOf": as_of, "currency": "USD", "rate": "1", "total": total,
        "positions": positions, "cash": [{"currency": "USD", "amount": "0", "value": cash}], "values": values, "syncedAt": as_of})
}

#[test]
fn a_short_account_below_zero_stays_among_assets_and_an_overdrawn_one_is_owed() {
    // Short 500.00 of a stock with 200.00 cash: worth -300.00, all of it what it holds.
    let b = budget(
        json!([account("bank", "cash", ""), account("short", "tracking", "investment")]),
        &[tx("s", "2026-10-01", "short", -30_000), tx("b", "2026-10-02", "bank", -5_000)],
        json!([held("short", "2026-10-15", &[("XYZ", "STK", -50_000)], 20_000, json!([["2026-10-01", -30_000]]))]),
    );
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(lines(&s.assets), [("short:kind:Stocks", "Stocks", Some(0), -50_000), ("short:cash", BROKER_CASH, Some(0), 20_000)]);
    assert_eq!(lines(&s.debts), [("bank", OVERDRAWN, Some(0), 5_000)]);
    assert_eq!((s.totals.assets.end, s.totals.debts.end, s.totals.net_worth.end), (-30_000, 5_000, -35_000));
    assert!(s.crossed);
    // Net worth reads it the same way: the short account lowers what is owned.
    let report = calculate_on(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!((report.months[0].assets, report.months[0].debt), (-30_000, 5_000));
    // Without the short position it is a debt like any other.
    let mut long = b.clone();
    holdings_of(&mut long, "short")["positions"][0]["value"] = json!(10_000);
    let s = read(&long, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(lines(&s.debts), [("bank", OVERDRAWN, Some(0), 5_000), ("short", OVERDRAWN, Some(0), 30_000)]);
    let report = calculate_on(&long, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!((report.months[0].assets, report.months[0].debt), (0, 35_000));
}

#[test]
fn a_start_of_nothing_is_known_though_the_account_was_tracked_before_the_range() {
    // Valued at nothing from August, then 1,000.00 put in during October.
    let mut b = budget(
        json!([account("acct", "tracking", "investment")]),
        &[tx("in", "2026-10-10", "acct", 100_000)],
        json!([held("acct", "2026-10-15", &[("XYZ", "STK", 80_000)], 20_000, json!([["2026-08-05", 0], ["2026-10-15", 100_000]]))]),
    );
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert!(s.portfolio.as_ref().unwrap().accounts[0].joined.as_str() < "2026-10");
    assert_eq!(lines(&s.assets), [("acct:kind:Stocks", "Stocks", Some(0), 80_000), ("acct:cash", BROKER_CASH, Some(0), 20_000)]);
    assert!(s.start_unknown.is_empty());
    // Holding something at the start with no record of what: its parts' starts aren't known.
    b.transactions.push(serde_json::from_value(tx("before", "2026-09-10", "acct", 50_000)).unwrap());
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(s.start_unknown, ["acct"]);
    assert!(s.assets.iter().all(|l| l.start.is_none()) && s.sections.assets.iter().all(|t| t.start.is_none()));
}

#[test]
fn a_bank_balance_keeps_its_start_beside_a_broker_known_only_as_a_whole() {
    // The broker's history says 500.00 before October and not what in; the bank and what a friend owes are known.
    let mut record = held("acct", "2026-10-15", &[("XYZ", "STK", 130_000)], 20_000, json!([["2026-09-30", 50_000], ["2026-10-15", 151_250]]));
    record["other"] = json!(1_250);
    let mut b = budget(
        json!([account("bank", "cash", ""), account("acct", "tracking", "investment"), account("friend", "tracking", "receivable")]),
        &[
            tx("start", "2026-09-01", "bank", 600_000), tx("before", "2026-09-10", "acct", 50_000), tx("lent", "2026-09-12", "friend", 9_000),
            tx("in", "2026-10-10", "acct", 101_250), tx("pay", "2026-10-02", "bank", 7_000), tx("back", "2026-10-03", "friend", -4_000),
        ],
        json!([record]),
    );
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(s.start_unknown, ["acct"]);
    let sections = |s: &BalanceSheet| -> Vec<(&'static str, Option<i64>, i64)> { s.sections.assets.iter().map(|t| (t.section, t.start, t.end)).collect() };
    assert_eq!(sections(&s), [
        (CASH, Some(600_000), 607_000), (BROKER_CASH, None, 20_000), ("Stocks", None, 130_000), (ACCRUED, None, 1_250), (RECEIVABLES, Some(9_000), 5_000),
    ]);
    // What no section has of the start is what the account was worth then.
    let known: i64 = s.sections.assets.iter().filter_map(|t| t.start).sum();
    assert_eq!(s.totals.assets.start - known, s.by_account.iter().find(|a| a.account_id == "acct").unwrap().start);
    // The cash on hand is both kinds.
    assert_eq!((s.cash.liquid, s.cash.budget, s.cash.broker, s.cash.other), (627_000, 607_000, 20_000, 0));
    // The bank's row is the same figure whether or not the broker's start is known.
    b.transactions.retain(|t| t.id != "before");
    let known = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(sections(&known)[0], (CASH, Some(600_000), 607_000));
}

#[test]
fn stocks_and_funds_starts_are_unknown_only_where_the_source_began_telling_them_apart() {
    let b = fixture();
    let s = sheet(&b, "2026-01", "2026-11");
    // Long term's December snapshot didn't tell funds from stocks; Trading's Stocks start is known.
    assert_eq!(s.mixed, ["broker"]);
    let start = |key: &str| s.assets.iter().find(|l| l.key == key).unwrap().start;
    assert_eq!((start("broker:kind:Stocks"), start("broker:kind:Funds"), start("broker:kind:Bonds")), (None, None, Some(500_000)));
    assert_eq!((start("trading:kind:Stocks"), start("trading:kind:Funds")), (Some(0), Some(0)));
    let section = |name: &str| s.sections.assets.iter().find(|t| t.section == name).unwrap().start;
    assert_eq!((section("Stocks"), section("Funds"), section("Bonds")), (None, None, Some(500_000)));
    // Together they are known: Long term 4,100.00 less 3,250.00, Trading 1,130.00, Euro funds 1,144.00.
    assert_eq!(s.stocks_and_funds, Some(850_000 + 1_130_000 + 1_144_000));
    // Not with another account's start unknown.
    let mut b = b;
    let mut extra = account("extra", "tracking", "investment");
    extra["openingBalance"] = json!(100_000);
    b.accounts.push(serde_json::from_value(extra).unwrap());
    let record = held("extra", "2026-11-17", &[("XYZ", "STK", 100_000)], 0, json!([["2025-11-30", 100_000], ["2026-11-17", 100_000]]));
    b.extra.get_mut(crate::investments::KEY).and_then(Value::as_array_mut).unwrap().push(record);
    let s = sheet(&b, "2026-01", "2026-11");
    assert_eq!((s.mixed.as_slice(), s.start_unknown.as_slice(), s.stocks_and_funds), (["broker".to_string()].as_slice(), ["extra".to_string()].as_slice(), None));
}

#[test]
fn money_put_in_is_the_portfolios_and_the_ledger_says_how_far_it_is_from_the_balances() {
    let mut b = fixture();
    let s = sheet(&b, "2026-01", "2026-11");
    let (change, portfolio) = (s.investments.unwrap(), s.portfolio.unwrap());
    assert_eq!((change.start, change.put, change.gain, change.end), (portfolio.total.start, portfolio.total.put, portfolio.total.gain, portfolio.total.end));
    assert_eq!((change.balances, change.difference), (change.end - change.start, 0));
    // Borrowing to buy moves neither: Trading owes its broker 3,000.00 with its balance the same.
    holdings_of(&mut b, "trading")["cash"] = json!([{"currency": "USD", "amount": "-3000", "value": -300_000}]);
    let s = sheet(&b, "2026-01", "2026-11");
    assert_eq!(s.investments.as_ref().map(|c| c.difference), Some(0));
    assert_eq!(lines(&s.debts), [("trading:margin", MARGIN, Some(0), 300_000)]);
    // An account first valued in the range had 500.00 on its ledger before: put in, by the
    // portfolio, with the 100.00 after, though its balance only moved by the 100.00.
    let b = budget(
        json!([account("acct", "tracking", "investment")]),
        &[tx("before", "2026-09-05", "acct", 50_000), tx("more", "2026-10-12", "acct", 10_000)],
        json!([held("acct", "2026-10-15", &[("XYZ", "STK", 60_000)], 0, json!([["2026-10-05", 50_000], ["2026-10-15", 60_000]]))]),
    );
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    let change = s.investments.unwrap();
    assert_eq!((change.put, change.gain, change.balances), (s.portfolio.as_ref().unwrap().total.put, 0, 10_000));
    assert_eq!((change.put, change.difference), (60_000, -50_000));
}

#[test]
fn budget_cash_is_the_budgets_own_cash_accounts_above_zero() {
    let mut b = fixture();
    let mut stash = account("stash", "cash", "savings");
    (stash["openingBalance"], stash["onBudget"]) = (json!(50_000), json!(false));
    b.accounts.push(serde_json::from_value(stash).unwrap());
    let s = sheet(&b, "2026-01", "2026-11");
    // Everyday's 41,900.00 only; the off-budget savings is other cash.
    assert_eq!((s.cash.liquid, s.cash.budget, s.cash.broker, s.cash.other), (4_190_000 + 50_000 + 585_000, 4_190_000, 585_000, 50_000));
    assert!(s.cash.show_broker);
}

#[test]
fn months_covered_round_half_up_and_say_when_it_is_over_ten_years() {
    // With some categories chosen it is still said, against their spending.
    let b = crate::test_support::sample();
    let mut b = b;
    b.transactions.push(crate::test_support::purchase());
    let mut f = range("2026-10", "2026-10");
    f.category_ids = vec!["food".into()];
    let s = read(&b, &f, Some("2026-10-20")).unwrap();
    // 1,000.00 of cash against 50.00 of food: twenty months.
    assert_eq!(s.cash.covered, Some(Coverage { tenths: 200, months: 20, more_than_ten_years: false }));
    assert_eq!(coverage(996, 100, 1), Some(Coverage { tenths: 100, months: 10, more_than_ten_years: false }));
    assert_eq!(coverage(4, 100, 1), None);
    assert_eq!(coverage(5, 100, 1), Some(Coverage { tenths: 1, months: 0, more_than_ten_years: false }));
    assert_eq!(coverage(12_000, 100, 1).map(|c| c.more_than_ten_years), Some(false));
    assert_eq!(coverage(12_001, 100, 1).map(|c| c.more_than_ten_years), Some(true));
    // A month's spending is the range's over its months.
    assert_eq!(coverage(300, 300, 3), Some(Coverage { tenths: 30, months: 3, more_than_ten_years: false }));
    assert_eq!((coverage(0, 100, 1), coverage(100, 0, 1), coverage(100, -5, 1)), (None, None, None));
}

#[test]
fn an_account_with_nothing_to_spread_at_the_end_is_still_spread_when_its_start_had_parts() {
    // September's snapshot had 500.00 of stocks; today's holdings list nothing.
    let mut record = held("acct", "2026-10-15", &[], 0, json!([["2026-09-01", 50_000], ["2026-10-15", 60_000]]));
    record["snapshots"] = json!([{"funds": true, "month": "2026-09", "asOf": "2026-09-30", "total": 50_000, "byKind": {"Stocks": 50_000}, "cash": 0, "other": 0}]);
    let b = budget(
        json!([account("acct", "tracking", "investment")]),
        &[tx("in", "2026-09-01", "acct", 50_000), tx("more", "2026-10-10", "acct", 10_000)],
        json!([record]),
    );
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(lines(&s.assets), [("acct:rest", OTHER_INVESTMENTS, Some(0), 60_000), ("acct:kind:Stocks", "Stocks", Some(50_000), 0)]);
    // With nothing listed at either end it is one line.
    let mut plain = b.clone();
    holdings_of(&mut plain, "acct").as_object_mut().unwrap().remove("snapshots");
    let s = read(&plain, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(lines(&s.assets), [("acct", OTHER_INVESTMENTS, Some(50_000), 60_000)]);
}

#[test]
fn broker_cash_is_a_row_only_when_an_account_here_has_holdings() {
    let mut f = range("2026-01", "2026-11");
    f.account_ids = vec!["checking".into()];
    let s = read(&fixture(), &f, Some("2026-11-17")).unwrap();
    assert!(!s.cash.show_broker);
    assert_eq!((s.cash.broker, &s.investments, s.portfolio.is_none()), (0, &None, true));
    assert_eq!(lines(&s.assets), [("checking", CASH, Some(6_000_000), 4_190_000)]);
}

#[test]
fn accounts_first_tracked_in_the_range_are_in_the_portfolios_order() {
    let s = sheet(&fixture(), "2026-01", "2026-11");
    let joined: Vec<(&str, &str)> = s.investments.as_ref().unwrap().first_tracked.iter().map(|j| (j.account_id.as_str(), j.joined.as_str())).collect();
    assert_eq!(joined, [("trading", "2026-08-03"), ("euro", "2026-02-27")]);
}

#[test]
fn a_section_lists_its_holdings_only_when_they_are_all_in_its_lines() {
    let mut b = fixture();
    let s = sheet(&b, "2026-01", "2026-11");
    assert_eq!(s.held.keys().collect::<Vec<_>>(), ["Bonds", "Funds", "Options", "Stocks"]);
    assert_eq!(s.held["Bonds"], ["US91282CJZ59", "BUND EUR"]);
    // Not for a range that ends before this month.
    assert!(read(&b, &range("2026-01", "2026-11"), Some("2026-12-02")).unwrap().held.is_empty());
    // A stock in an account listed whole (one below zero by its ledger and short nothing) takes
    // the Stocks section's holdings away, and only that section's.
    let record = held("owing", "2026-11-17", &[("XYZ", "STK", 10_000)], 0, json!([["2026-11-01", -20_000]]));
    b.extra.get_mut(crate::investments::KEY).and_then(Value::as_array_mut).unwrap().push(record);
    b.accounts.push(serde_json::from_value(account("owing", "tracking", "investment")).unwrap());
    b.transactions.push(serde_json::from_value(tx("owe", "2026-11-01", "owing", -20_000)).unwrap());
    let s = sheet(&b, "2026-01", "2026-11");
    assert_eq!(lines(&s.debts), [("owing", OVERDRAWN, Some(0), 20_000)]);
    assert_eq!(s.held.keys().collect::<Vec<_>>(), ["Bonds", "Funds", "Options"]);
}

#[test]
fn the_totals_are_the_lines_and_net_worth_is_the_reports() {
    let mut b = fixture();
    holdings_of(&mut b, "trading")["cash"] = json!([{"currency": "USD", "amount": "-3000", "value": -300_000}]);
    let mut card = account("card", "tracking", "creditCard");
    card["openingBalance"] = json!(-40_000);
    b.accounts.push(serde_json::from_value(card).unwrap());
    let mut apart = account("house", "tracking", "property");
    (apart["openingBalance"], apart["netWorth"]) = (json!(30_000_000), json!(false));
    b.accounts.push(serde_json::from_value(apart).unwrap());
    for (from, to) in [("2026-01", "2026-11"), ("2026-03", "2026-08"), ("2026-11", "2026-11")] {
        let s = sheet(&b, from, to);
        let report = calculate_on(&b, &range(from, to), Some("2026-11-17")).unwrap();
        let sum = |lines: &[SheetLine]| -> (Option<i64>, i64) { (lines.iter().map(|l| l.start).sum(), lines.iter().map(|l| l.end).sum()) };
        // Where every line's start is known, they add up to the total's.
        for (lines, total) in [(&s.assets, s.totals.assets), (&s.debts, s.totals.debts)] {
            let (start, end) = sum(lines);
            assert_eq!(end, total.end, "{from}");
            assert!(start.is_none_or(|start| start == total.start), "{from}");
        }
        for (sections, lines) in [(&s.sections.assets, &s.assets), (&s.sections.debts, &s.debts)] {
            for t in sections {
                let of: Vec<SheetLine> = lines.iter().filter(|l| l.section == t.section).cloned().collect();
                assert_eq!(sum(&of), (t.start, t.end), "{from} {}", t.section);
            }
        }
        let last = report.months.last().unwrap();
        assert_eq!((s.totals.net_worth.start, s.totals.net_worth.end), (report.figures.opening_net_worth, last.net_worth), "{from}");
        assert_eq!((s.totals.assets.end, s.totals.debts.end), (last.assets, last.debt), "{from}");
        assert_eq!(lines(&s.apart), [("house", "property", Some(30_000_000), 30_000_000)]);
    }
}

#[test]
fn an_accounts_type_is_the_one_chosen_else_the_imported_one_else_a_guess_from_its_kind() {
    let with = |kind: &str, extra: Value| -> Account {
        let mut a = account("a", kind, "");
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(a).unwrap()
    };
    assert_eq!(account_type(&with("tracking", json!({"accountType": "mortgage", "source": {"type": "savings"}})), 100), "mortgage");
    assert_eq!(account_type(&with("tracking", json!({"source": {"type": "otherLiability"}})), 100), "otherDebt");
    assert_eq!(account_type(&with("tracking", json!({"accountType": "nonsense", "source": {"type": "retirement"}})), -100), "retirement");
    assert_eq!(account_type(&with("credit", json!({})), 100), "creditCard");
    assert_eq!(account_type(&with("cash", json!({})), -100), "checking");
    assert_eq!((account_type(&with("tracking", json!({})), -100), account_type(&with("tracking", json!({})), 0)), ("otherDebt", "otherAsset"));
    // And the section each goes in on its own side of zero.
    assert_eq!(
        ["checking", "retirement", "vehicle", "receivable", "creditCard", "lineOfCredit", "studentLoan", "medicalDebt", "otherDebt", "otherAsset"].map(section_of),
        [CASH, OTHER_INVESTMENTS, "vehicles", RECEIVABLES, "creditCards", MARGIN, "loans", "otherDebts", "otherDebts", "otherAssets"]
    );
}

#[test]
fn the_read_takes_the_reports_filter_and_today() {
    let b = fixture();
    let answer = crate::commands::read(&b, "balanceSheet", &json!({"from": "2026-01", "to": "2026-11", "accountIds": [], "today": "2026-11-17"})).unwrap();
    let mut expected = serde_json::to_value(sheet(&b, "2026-01", "2026-11")).unwrap();
    assert_eq!(answer, expected);
    expected = answer;
    assert_eq!((&expected["startUnknown"], &expected["cash"]["showBroker"], &expected["investments"]["firstTracked"][0]["accountId"]), (&json!([]), &json!(true), &json!("trading")));
    assert_eq!(expected["assets"][1], json!({"key": "broker:kind:Funds", "accountId": "broker", "section": "Funds", "part": "kind", "asOf": "2026-11-17", "start": null, "end": 3_200_000}));
    assert!(crate::commands::read(&b, "balanceSheet", &json!({"from": "2026-12", "to": "2026-11"})).is_err());
}

#[test]
fn by_account_starts_from_the_balance_and_margin_even_where_the_parts_starts_are_unknown() {
    // Holding 500.00 before October with no record of what, 1,000.00 put in during October.
    let b = budget(
        json!([account("bank", "cash", ""), account("acct", "tracking", "investment")]),
        &[tx("before", "2026-09-10", "acct", 50_000), tx("in", "2026-10-10", "acct", 100_000), tx("b", "2026-10-02", "bank", 7_000)],
        json!([held("acct", "2026-10-15", &[("XYZ", "STK", 130_000)], 20_000, json!([["2026-10-15", 150_000]]))]),
    );
    let s = read(&b, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap();
    assert_eq!(s.start_unknown, ["acct"]);
    let by: Vec<(&str, i64, i64, i64)> = s.by_account.iter().map(|a| (a.account_id.as_str(), a.start, a.end, a.change)).collect();
    assert_eq!(by, [("bank", 0, 7_000, 7_000), ("acct", 50_000, 150_000, 100_000)]);
    // Each account's end is what its lines add up to.
    for a in &s.by_account {
        assert_eq!(a.end, s.assets.iter().filter(|l| l.account_id == a.account_id).map(|l| l.end).sum::<i64>());
    }
    // An overdrawn account is owed, not By account's.
    let owed = budget(json!([account("bank", "cash", "")]), &[tx("b", "2026-10-02", "bank", -7_000)], json!([]));
    assert!(read(&owed, &range("2026-10", "2026-10"), Some("2026-10-20")).unwrap().by_account.is_empty());
}
