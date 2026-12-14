//! Deterministic synthetic timing and output parity. No user budgets or machine-specific paths.
//! Run: cargo test --test performance -- --ignored --nocapture
use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, hint::black_box, time::Instant};
use urbudget_lib::{domain::*, engine, reports, schedules};

fn fixture(transactions: usize, months: u32, categories: usize, scheduled: usize) -> (Budget, String, String) {
    let end = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let start = end.checked_sub_months(Months::new(months - 1)).unwrap();
    let month = |n| start.checked_add_months(Months::new(n)).unwrap().format("%Y-%m").to_string();
    let mut b = Budget::default();
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    for (id, kind, opening_balance) in [
        ("cash", AccountKind::Cash, 100_000_000),
        ("savings", AccountKind::Cash, 100_000_000),
        ("card", AccountKind::Credit, -100_000),
        ("card2", AccountKind::Credit, -50_000),
        ("tracking", AccountKind::Tracking, 500_000),
    ] {
        b.accounts.push(Account { id: id.into(), name: id.into(), kind, opening_balance,
            archived: false, extra: Default::default() });
    }
    for n in 0..categories {
        b.categories.push(Category { id: format!("c{n}"), name: format!("Category {n}"), group: format!("Group {}", n / 10),
            target: 10_000, extra: Default::default() });
    }
    for card in ["card", "card2"] {
        b.categories.push(Category { id: format!("pay-{card}"), name: format!("Pay {card}"), group: "Payments".into(),
            target: 0, extra: json!({"paymentAccountId": card}).as_object().unwrap().clone() });
    }
    for n in 0..months {
        for c in &b.categories {
            b.assignments.push(Assignment { extra: Default::default(), month: month(n), category_id: c.id.clone(), amount: 10_000 });
        }
    }
    for n in 0..transactions {
        let date = format!("{}-{:02}", month((n as u32) % months), 1 + (n / months as usize) % 28);
        let mut t = Transaction { id: format!("tx-{n:06}"), date, account_id: "cash".into(),
            payee: format!("Payee {}", n % 29), memo: "Synthetic benchmark transaction".into(), amount: -100 - (n as i64 % 500),
            status: Cleared::Cleared, splits: vec![], transfer_account_id: None, transfer_status: None,
            extra: json!({"source":{"id":format!("source-{n}"),"memo":"Representative imported metadata","approved":true}})
                .as_object().unwrap().clone().into() };
        let category = format!("c{}", n % categories);
        let mut split = Split { category_id: Some(category.clone()), amount: t.amount, extra: Default::default() };
        match n % 16 {
            0 => { t.amount = 100_000; split.category_id = None; }
            2 | 12 | 14 => { t.account_id = "card".into(); }
            3 => { t.amount = 70; }
            4 => { t.amount = -2000; t.transfer_account_id = Some("card".into()); }
            5 => { t.amount = -300; t.transfer_account_id = Some("tracking".into()); }
            6 => { t.account_id = "tracking".into(); t.amount = 300; t.transfer_account_id = Some("cash".into()); }
            7 => {
                t.amount = -900;
                t.splits = serde_json::from_value(json!([
                    {"categoryId":category,"amount":-400,"payee":"Split purchase"},
                    {"categoryId":null,"amount":-300,"transferAccountId":"card"},
                    {"categoryId":null,"amount":-200,"transferAccountId":"savings"}
                ])).unwrap();
            }
            8 => { t.account_id = "card".into(); t.amount = -200; t.transfer_account_id = Some("card2".into()); }
            9 => { split.category_id = None; split.extra.insert("unassigned".into(), json!(false)); }
            10 => { t.amount = -50; split.category_id = None; split.extra.insert("unassigned".into(), json!(true)); }
            _ => {}
        }
        if t.transfer_account_id.is_some() { t.transfer_status = Some(Cleared::Cleared); }
        if t.splits.is_empty() && !matches!(n % 16, 4 | 8) {
            split.amount = t.amount;
            t.splits.push(split);
        }
        t.set_created_at(&format!("{}T09:{:02}:00.000Z", t.date, n % 60));
        b.transactions.push(t);
    }
    let mut planned = vec![];
    for n in 0..scheduled {
        let mut transaction = b.transactions[if n % 4 == 0 { 4 } else if n % 6 == 0 { 7 } else { 1 }].clone();
        transaction.id = format!("template-{n}");
        if transaction.transfer_account_id.is_none() && transaction.splits.len() == 1 {
            transaction.splits[0].category_id = Some(format!("c{}", n % categories));
        }
        let due = format!("{}-{:02}", month(0), 1 + n % 28);
        planned.push(schedules::Schedule { extra: Default::default(), id: format!("schedule-{n}"), next_date: Some(due.clone()), anchor_date: due,
            frequency: if n % 3 == 0 { "weekly" } else { "monthly" }.into(), paused: n % 17 == 0, transaction });
    }
    b.extra.insert("schedules".into(), json!(planned));
    // Stored order must not be required to be chronological.
    b.transactions.reverse();
    validate(&b).unwrap();
    (b, month(0), format!("{}-{:02}", end.year(), end.month()))
}

fn measure<T: Serialize>(scenario: &str, operation: &str, mut run: impl FnMut() -> T) -> String {
    black_box(run());
    let mut elapsed = vec![];
    let mut digest = String::new();
    for _ in 0..3 {
        let start = Instant::now();
        let result = black_box(run());
        elapsed.push(start.elapsed().as_secs_f64() * 1000.0);
        // Serialization and hashing are outside the timed calculation.
        let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(&result).unwrap()));
        if !digest.is_empty() { assert_eq!(hash, digest, "nondeterministic {scenario}/{operation}"); }
        digest = hash;
    }
    elapsed.sort_by(f64::total_cmp);
    println!("{scenario}/{operation}: median {:.3} ms; sha256 {digest}", elapsed[1]);
    digest
}

// An independent check of the fixture's ledger, unaffected by the
// presentation fields included in the JSON fingerprints.
fn check_balances(b: &Budget, to: &str, filter: &reports::Filter) {
    let mut expected: BTreeMap<&str, i64> = b.accounts.iter()
        .map(|a| (a.id.as_str(), a.opening_balance)).collect();
    for t in &b.transactions {
        *expected.get_mut(t.account_id.as_str()).unwrap() += t.amount;
        if let Some(id) = &t.transfer_account_id {
            *expected.get_mut(id.as_str()).unwrap() -= t.amount;
        }
        for s in &t.splits {
            if let Some(id) = s.extra.get("transferAccountId").and_then(|v| v.as_str()) {
                *expected.get_mut(id).unwrap() -= s.amount;
            }
        }
    }
    let selected = engine::calculate_at(b, to, to).unwrap();
    let history = engine::calculate_history(b, to).unwrap();
    for summary in [&selected, &history[to]] {
        assert_eq!(summary.accounts.len(), expected.len());
        for account in &summary.accounts {
            assert_eq!(account.balance, expected[account.id.as_str()], "{}", account.id);
            assert_eq!(account.cleared + account.uncleared, account.balance);
        }
        assert_eq!(summary.net_worth, expected.values().sum::<i64>());
    }
    // The fixture has no investments. Category filters leave income intact.
    let filtered = reports::calculate(b, filter).unwrap();
    let accounts = reports::calculate(b, &reports::Filter {
        account_ids: filter.account_ids.clone(), from: filter.from.clone(),
        to: filter.to.clone(), category_ids: vec![],
    }).unwrap();
    assert_eq!(filtered.months.len(), accounts.months.len());
    for (narrow, all) in filtered.months.iter().zip(&accounts.months) {
        assert_eq!(narrow.income, all.income, "{}", all.month);
        assert_eq!(narrow.inflow - narrow.outflow, narrow.income - narrow.spending, "{}", all.month);
    }
}

#[test]
#[ignore = "deterministic synthetic engine/report benchmark; run explicitly with --ignored --nocapture"]
fn synthetic_engine_and_report_performance() {
    let mut hashes = BTreeMap::new();
    for (name, count, months, categories, scheduled) in [
        ("representative", 10_000, 60, 60, 0),
        ("long-history", 30_000, 120, 100, 0),
        ("schedule-heavy", 1000, 24, 80, 48),
    ] {
        let (b, from, to) = fixture(count, months, categories, scheduled);
        println!("fixture {name}: {count} transactions, {months} months, {categories} ordinary categories, {scheduled} schedules");
        hashes.insert(format!("{name}/selected"), measure(name, "selected", || engine::calculate_at(black_box(&b), &to, &to).unwrap()));
        hashes.insert(format!("{name}/history"), measure(name, "history", || engine::calculate_history(black_box(&b), &to).unwrap()));
        let mut filter = reports::Filter { from, to, account_ids: vec![], category_ids: vec![] };
        hashes.insert(format!("{name}/reports"), measure(name, "reports", || reports::calculate(black_box(&b), &filter).unwrap()));
        filter.account_ids = vec!["cash".into(), "card".into()];
        filter.category_ids = (0..10).map(|n| format!("c{n}")).chain(["__uncategorized".into()]).collect();
        check_balances(&b, &filter.to, &filter);
        hashes.insert(format!("{name}/filtered-reports"), measure(name, "filtered-reports", || reports::calculate(black_box(&b), &filter).unwrap()));
    }
    println!("output hashes: {}", serde_json::to_string(&hashes).unwrap());
    // Summaries include target progress, period and availability indicators.
    // Reports include margin, and category filters retain unassigned income.
    // The independent balance and cash-flow assertions above guard the amounts.
    let expected: BTreeMap<String, String> = serde_json::from_value(json!({
        "long-history/filtered-reports":"8616466aa771ee3593c1309d2da518d4f82d3c0ab27974bdd1ff9c03d5095478",
        "long-history/history":"1fb743a367dc60a2da978b02314093760d84febfc032b8341f8df33d5f88b623",
        "long-history/reports":"19639745e91275ad56f939c85479694f4ab0c8f525f1178251f60c527d199db1",
        "long-history/selected":"7615165fe3d4aa0240cccd93b2052e05062fee7382c2abcced56b80db8ae4a72",
        "representative/filtered-reports":"91c56bfc01450058f625fbcca6077f2dc707e20fb2fe0f82d75de06d42c2e4f4",
        "representative/history":"5e413cf5834d3069f0792f5e765e9a18e4f4c7036149410a2a58740fc42ac323",
        "representative/reports":"2b484f73edd1d99204d41ed1cd321bfbcce21d741c81ba5d02e03b5c0372f399",
        "representative/selected":"a1277d3296cb7a76bfa17941833c67a6cadb6bcc331be8699f7a0ee925dfe2e7",
        "schedule-heavy/filtered-reports":"482449da0b2bbe16b2871183d5e723dd87ba28d201e5c3f531966b6a1fcf9743",
        "schedule-heavy/history":"1d60debc16db41d08319c7c7a775dddb7fd564825c399b958878fbc7cb603029",
        "schedule-heavy/reports":"e32d578606a404af0d1762218397c51e2d70f04e4ad232e473c51455d24f53de",
        "schedule-heavy/selected":"1627aad8333b17677ad35ff35d5a63dc936855ab0167cd1866fe0feeddb37b5e"
    })).unwrap();
    assert_eq!(hashes, expected, "synthetic accounting outputs changed");
}
