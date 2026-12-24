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
    // The plain fixture has no split transfer into cash. Count its cleared
    // source and destination legs separately, up to the fixture's fixed day.
    let day = b.extra["calculationAsOfDate"].as_str().unwrap();
    let mut through = b.accounts.iter().find(|a| a.id == "cash").unwrap().opening_balance;
    for t in b.transactions.iter().filter(|t| t.date.as_str() <= day) {
        if t.account_id == "cash" && t.status != Cleared::Uncleared { through += t.amount; }
        if t.transfer_account_id.as_deref() == Some("cash") && t.transfer_status != Some(Cleared::Uncleared) {
            through -= t.amount;
        }
    }
    let cash: i64 = b.accounts.iter().filter(|a| a.on_budget()).map(|a| {
        let amount = expected[a.id.as_str()];
        if a.kind == AccountKind::Credit { amount.max(0) } else { amount }
    }).sum();
    let selected = engine::calculate_at(b, to, to).unwrap();
    let history = engine::calculate_history(b, to).unwrap();
    // In this fixture the first card has only outflows and incoming payments.
    // When even all outflows together fit in its opening credit, no payment
    // can settle debt, regardless of the order of entries within the month.
    // Account summaries show today's balance even when viewing an earlier month.
    // Reconstruct each opening balance from both direct and split transfers.
    let mut flows = BTreeMap::new();
    for t in &b.transactions {
        let (out, incoming) = flows.entry(&t.date[..7]).or_insert((0i64, 0i64));
        if t.account_id == "card" { *out -= t.amount; }
        if t.transfer_account_id.as_deref() == Some("card") { *incoming -= t.amount; }
        for s in &t.splits {
            if s.extra.get("transferAccountId").and_then(|v| v.as_str()) == Some("card") {
                *incoming -= s.amount;
            }
        }
    }
    let mut opening = b.accounts.iter().find(|a| a.id == "card").unwrap().opening_balance;
    let mut reserve = 0i64;
    for (month, summary) in &history {
        let row = summary.categories.iter().find(|c| c.id == "pay-card").unwrap();
        assert_eq!(row.carried, reserve.max(0), "reserve carry in {month}");
        assert_eq!(row.available, row.carried + row.assigned + row.activity, "{month}");
        let (out, incoming) = flows.get(month.as_str()).copied().unwrap_or_default();
        if opening >= out {
            assert_eq!(row.paid, 0, "no debt to pay in {month}");
            assert_eq!(row.activity, 0, "positive card cash must leave the reserve intact in {month}");
        }
        opening += incoming - out;
        reserve = row.available;
    }
    assert_eq!(opening, expected["card"]);
    for summary in [&selected, &history[to]] {
        assert_eq!(summary.accounts.len(), expected.len());
        let rows = summary.categories.iter().zip(&b.categories)
            .filter(|(_, c)| c.extra.get("hidden").and_then(|v| v.as_bool()) != Some(true))
            .map(|(row, _)| row);
        let funding = &summary.month_funding;
        assert_eq!(funding.month_targets, rows.clone().map(|r| r.month_target).sum::<i64>());
        assert_eq!(funding.extra, rows.clone().map(|r| r.removable_surplus).sum::<i64>());
        assert_eq!(funding.overspent, rows.map(|r| (-r.available).max(0)).sum::<i64>());
        assert!(funding.funded <= funding.required && funding.met <= funding.targets);
        let account = summary.accounts.iter().find(|a| a.id == "cash").unwrap();
        assert_eq!(account.cleared_through_today.unwrap_or(account.cleared), through);
        // Positive card cash stays in the budget. A payment reserve remains
        // assigned until it is spent or moved. These fixtures have no overspending
        // or uncategorized cash at the end of the last month.
        let available: i64 = summary.categories.iter().map(|c| c.available).sum();
        assert_eq!(summary.ready_to_assign + available, cash);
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
        let (mut b, from, to) = fixture(count, months, categories, scheduled);
        // The statement balance would otherwise depend on the machine's date.
        b.extra.insert("calculationAsOfDate".into(), json!("2026-12-20"));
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
    // The summary includes funding, category status, account totals and group totals.
    // Report fingerprints include the expanded cash flow and spending figures.
    // Only the part of a card payment that pays off debt consumes its reserve.
    // Reports include margin, and category filters retain unassigned income.
    // Compared with 8838d890, only December's snooze flags and the empty
    // report subcategories map were added. All prior fields are byte-identical.
    // The independent balance, reserve and cash-flow assertions above guard the amounts.
    let expected: BTreeMap<String, String> = serde_json::from_value(json!({
        "long-history/filtered-reports":"4e9b8c0416e8091a57ef4f10b8af9ad53affdadf5edf7884ca448639e8cbe052",
        "long-history/history":"a942f43b507cf662921e39564da33691e01dfc3f7a883f8df12d4316144daca1",
        "long-history/reports":"65cfc438d2d133fe982277c1bc5b0a8c42c91823e41463d665b0d3c5c80efaa9",
        "long-history/selected":"fb895876b287012a432c3bf0b6dadc171bed1e9681ed6496f80f0b7b9014e97c",
        "representative/filtered-reports":"2890e8a75bb1cd1dd41517ed0fb0cd0dc375a3cb9ed8c64038691dc126866833",
        "representative/history":"a237a0b7dee3265bfa34327d75a9b8aa16a41403c8baa2d5475fe28f12169e7b",
        "representative/reports":"fc2062a8398b0cd81f6db09e008658b1e52d9430a38fc1fde3f987636185508b",
        "representative/selected":"22c529a2a599df2821ba202ac7e21f108b44c91c422c7d545df4159b83c6bfef",
        "schedule-heavy/filtered-reports":"eb59a9984cf16bec0ab4d0661a0a1971c9ea0367769ad8b6e8c6d11b8c6a8bb0",
        "schedule-heavy/history":"77437a98ff9fafdcf0896e03b7b62153a473e1aed1dc47f4bdd77f1af73eaf25",
        "schedule-heavy/reports":"23b8e222ad565fcdb7accaa36dc0d03f6fab41d40f217930d3ba39dd0a3783fd",
        "schedule-heavy/selected":"9dd470c825e6129194c7a6ee805ea9aee56ef7d97663f47cf65abcb3defc0996"
    })).unwrap();
    assert_eq!(hashes, expected, "synthetic accounting outputs changed");
}

// ---------- This release: labels, receipts, schedules and loans (Requests 35 and 36) ----------
// The plain fixture above and its hashes stay as they were; these budgets are built from it.

use std::path::PathBuf;
use urbudget_core::test_support::invariant;
use urbudget_core::{bank_import, commands, loan_reads, loan_records, payee_choice, quick_assign, spending, store::Store, subcategories};

/// The months a fixture covers, oldest first.
fn months_between(from: &str, to: &str) -> Vec<String> {
    let mut out = vec![];
    let mut d = NaiveDate::parse_from_str(&format!("{from}-01"), "%Y-%m-%d").unwrap();
    while d.format("%Y-%m").to_string().as_str() <= to {
        out.push(d.format("%Y-%m").to_string());
        d = d.checked_add_months(Months::new(1)).unwrap();
    }
    out
}

fn ordinary(b: &Budget) -> Vec<String> {
    b.categories.iter().filter(|c| c.payment_account().is_none()).map(|c| c.id.clone()).collect()
}

/// What this release adds to a generated budget, without labels: split-heavy receipts (2 to 12
/// lines, and one of 100 lines), monthly schedules of one to three lines, and `loans` tracked
/// loans with payoff plans whose payments go through the loan writes (`loanRecordPayment`), so
/// each brings its planned interest charge.
fn extended(plain: &Budget, from: &str, to: &str, receipts: usize, schedules: usize, loans: usize) -> Budget {
    let mut b = plain.clone();
    let months = months_between(from, to);
    let categories = ordinary(&b);
    let receipt = |id: String, date: String, account: &str, lines: usize, seed: usize| -> Transaction {
        let splits: Vec<serde_json::Value> = (0..lines).map(|i| json!({"categoryId": categories[(seed + i * 7) % categories.len()],
            "amount": -(100 + ((seed * 31 + i * 17) % 900) as i64), "memo": format!("Item {i}")})).collect();
        let amount: i64 = splits.iter().map(|s| s["amount"].as_i64().unwrap()).sum();
        serde_json::from_value(json!({"id": id, "date": date, "accountId": account, "payee": format!("Store {}", seed % 13), "memo": "Receipt",
            "amount": amount, "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null})).unwrap()
    };
    for n in 0..receipts {
        let date = format!("{}-{:02}", months[n % months.len()], 1 + (n * 5) % 28);
        b.transactions.push(receipt(format!("receipt-{n:05}"), date, if n % 3 == 0 { "cash" } else { "card" }, 2 + n % 11, n));
    }
    b.transactions.push(receipt("receipt-100-lines".into(), format!("{to}-02"), "card", 100, 1));
    let mut list = b.extra.get("schedules").cloned().unwrap_or(json!([]));
    for n in 0..schedules {
        let lines = 1 + n % 3;
        let mut template = serde_json::to_value(receipt(format!("monthly-{n}-template"), "2027-01-01".into(), "cash", lines, n * 3)).unwrap();
        let day = 1 + n % 28;
        template["date"] = json!(format!("2027-01-{day:02}"));
        list.as_array_mut().unwrap().push(json!({"id": format!("monthly-{n}"), "nextDate": format!("2027-01-{day:02}"),
            "anchorDate": format!("2026-01-{day:02}"), "frequency": "monthly", "paused": false, "transaction": template}));
    }
    b.extra.insert("schedules".into(), list);
    // Loans with payoff plans from January 2026, each paid monthly from cash on the 18th.
    let mut records = vec![];
    for k in 0..loans {
        let (account, category) = (format!("loan-{k}"), format!("loan-category-{k}"));
        b.accounts.push(Account { id: account.clone(), name: format!("Loan {k}"), kind: AccountKind::Tracking,
            opening_balance: -(1_200_000 + 400_000 * k as i64), archived: false, extra: Default::default() });
        b.categories.push(Category { id: category.clone(), name: format!("Loan payment {k}"), group: "Debt".into(), target: 0,
            extra: json!({"goal": {"goal_type": "LOAN", "loanAccountIds": [account]}}).as_object().unwrap().clone() });
        records.push(json!({"accountId": account, "categoryId": category, "annualRateBasisPoints": 450 + 75 * k as i64,
            "monthlyPayment": 30_000 + 5_000 * k as i64, "monthlyFees": 0, "rateHistory": [],
            "payoffPlan": {"version": 1, "effectiveMonth": "2026-01", "firstDueDate": "2026-01-20", "dueDay": 20, "mode": "monthly",
                "acceptedMonthly": 40_000 + 5_000 * k as i64, "fundFromCategory": true, "sourceAccountId": "cash"}}));
    }
    if loans > 0 {
        b.extra.insert("loans".into(), json!(records));
    }
    validate(&b).unwrap();
    for k in 0..loans {
        for month in months_between("2026-01", "2026-11") {
            let date = format!("{month}-18");
            let params = json!({"id": format!("loan-{k}-paid-{month}"), "loanAccountId": format!("loan-{k}"), "fromAccountId": "cash",
                "amount": 40_000 + 5_000 * k as i64, "date": date, "asOfDate": date});
            b = commands::apply(b, "loanRecordPayment", &params).unwrap_or_else(|e| panic!("loan {k} {month}: {e}")).budget;
        }
    }
    assert_eq!(loan_records::inspect(&b), vec![], "the loans read as valid records");
    b
}

/// Median of `rounds` timed runs after one warm-up, without a determinism check (for runs that
/// write or return what isn't serializable).
fn time<T>(scenario: &str, operation: &str, rounds: usize, mut run: impl FnMut(usize) -> T) -> f64 {
    black_box(run(0));
    let mut elapsed: Vec<f64> = (1..=rounds).map(|i| {
        let start = Instant::now();
        black_box(run(i));
        start.elapsed().as_secs_f64() * 1000.0
    }).collect();
    elapsed.sort_by(f64::total_cmp);
    let median = elapsed[elapsed.len() / 2];
    println!("{scenario}/{operation}: median {median:.3} ms (max {:.3} ms, {rounds} runs)", elapsed[elapsed.len() - 1]);
    median
}

/// The budget in a real SQLite file through the store, as the apps keep it.
fn stored(b: &Budget) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let token = store.load().unwrap().token;
    store.save(b, &token).unwrap();
    (dir, path)
}

/// Saves one line through the store as the register does: its amount moved by a cent, down then
/// back up, so every save is a real change. `current` is the saved record, kept in step.
fn save_line(store: &mut Store, token: &mut String, current: &mut serde_json::Value, to: &str, n: usize) {
    let delta = if n % 2 == 0 { 1 } else { -1 };
    current["amount"] = json!(current["amount"].as_i64().unwrap() - delta);
    current["splits"][0]["amount"] = json!(current["splits"][0]["amount"].as_i64().unwrap() - delta);
    let step = serde_json::from_value(json!({"method": "saveTransaction", "params": {"transaction": current}})).unwrap();
    let (edit, _) = store.edit_steps(token, vec![step], to, Some(to), None).unwrap();
    *token = edit.status.token;
}
fn record(b: &Budget, id: &str) -> serde_json::Value {
    serde_json::to_value(b.transactions.iter().find(|t| t.id == id).unwrap()).unwrap()
}

/// Times what a person waits for on one budget: opening the file, the picker's subcategory
/// index and search, saving a line, a report with and without the breakdown, the Forecast range
/// and a sync merge. Returns each median by operation.
fn operations(scenario: &str, b: &Budget, to: &str) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let (_dir, path) = stored(b);
    out.insert("load".into(), time(scenario, "load", 5, |_| {
        let mut store = Store::open(&path).unwrap();
        store.load().unwrap().budget.transactions.len()
    }));
    out.insert("index".into(), time(scenario, "index", 5, |_| {
        let index = subcategories::Index::new(b);
        let lines = subcategories::Lines::new(b);
        (index.len(), lines.ordinary("c0"))
    }));
    let index = subcategories::Index::new(b);
    let lines = subcategories::Lines::new(b);
    let parents = ordinary(b);
    out.insert("search".into(), time(scenario, "search", 5, |_| {
        // Typing in the picker: every definition by name, then each parent's children with paths.
        let query = subcategories::name_key("detail a");
        let found = index.list().iter().filter(|d| subcategories::name_key(&d.name).contains(&query)).count();
        let children: usize = parents.iter().take(20).map(|p| index.children(p).count()).sum();
        (found, children)
    }));
    out.insert("resolve-lines".into(), time(scenario, "resolve-lines", 5, |_| {
        b.transactions.iter().flat_map(|t| t.splits.iter().map(move |s| (t, s))).filter(|(t, s)| index.line_child(&lines, t, s).is_some()).count()
    }));
    out.insert("payee-projection".into(), time(scenario, "payee-projection", 5, |_| payee_choice::projection(b).contexts.len()));
    // Saving a line through the store: the receipt's first line, then back, on a real file.
    let target = if b.transactions.iter().any(|t| t.id == "receipt-00001") { "receipt-00001" } else { "tx-000001" };
    let mut store = Store::open(&path).unwrap();
    let loaded = store.load().unwrap();
    let (mut token, mut current) = (loaded.token, record(&loaded.budget, target));
    out.insert("save-line".into(), time(scenario, "save-line", 5, |n| save_line(&mut store, &mut token, &mut current, to, n)));
    let from = months_between("2026-01", to).first().cloned().unwrap();
    let filter = reports::Filter { from: from.clone(), to: to.into(), account_ids: vec![], category_ids: vec![] };
    out.insert("report".into(), time(scenario, "report", 5, |_| reports::calculate(b, &filter).unwrap().months.len()));
    let request = spending::Request::read(&json!({"from": from, "to": to, "parentCategoryId": "c1"})).unwrap();
    out.insert("breakdown".into(), time(scenario, "breakdown", 5, |_| spending::breakdown(b, &request).unwrap().rows.len()));
    out.insert("report+breakdown".into(), time(scenario, "report+breakdown", 5, |_| {
        (reports::calculate(b, &filter).unwrap().months.len(), spending::breakdown(b, &request).unwrap().rows.len())
    }));
    out.insert("forecast".into(), time(scenario, "forecast", 5, |_| reports::forecast(b, "2026-12-15", "2027-12-31").unwrap()));
    // A sync merge with an edit on each side; on a labeled budget the cloud also relabels a line.
    let (mut local, mut remote) = (b.clone(), b.clone());
    local.transactions.iter_mut().find(|t| t.id == "tx-000100").unwrap().memo = "Edited here".into();
    let t = remote.transactions.iter_mut().find(|t| t.id == "tx-000203").unwrap();
    t.amount -= 1;
    t.splits[0].amount -= 1;
    if let Some(t) = remote.transactions.iter_mut().find(|t| t.id == "receipt-00002") {
        t.splits[1].extra.insert(subcategories::REFERENCE.into(), json!(format!("{}0-b", invariant::SYNTHETIC)));
    }
    let choices = urbudget_core::sync_merge::Choices::new();
    out.insert("sync-merge".into(), time(scenario, "sync-merge", 5, |_| {
        let merged = urbudget_core::sync_merge::merge(Some(b), &local, &remote, &choices).unwrap();
        assert!(merged.conflicts.is_empty(), "{scenario}: the merge asked {:?}", merged.conflicts);
        merged.budget.transactions.len()
    }));
    out
}

/// Small generated budgets, plain-extended and labeled, keep every figure: run with the
/// ordinary suite.
#[test]
fn generated_budgets_keep_the_accounting_invariant() {
    let (plain, from, to) = fixture(2_000, 24, 30, 12);
    let extended = extended(&plain, &from, &to, 40, 12, 3);
    let labeled = invariant::label(&extended);
    assert!(invariant::has_labels(&labeled) && !invariant::has_labels(&extended));
    assert!(labeled.transactions.iter().any(|t| t.splits.len() == 100));
    invariant::check("generated, labeled", &labeled);
    invariant::check("generated, plain", &plain);
}

#[test]
#[ignore = "labeled budget timings and invariant; run explicitly with --ignored --nocapture"]
fn labeled_budget_performance() {
    let mut table: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    for (name, count, months, categories, scheduled, receipts, schedules, loans) in [
        ("representative", 10_000, 60, 60, 0, 200, 24, 3),
        ("long-history", 30_000, 120, 100, 0, 600, 24, 3),
    ] {
        let (plain, from, to) = fixture(count, months, categories, scheduled);
        let started = Instant::now();
        let content = extended(&plain, &from, &to, receipts, schedules, loans);
        let labeled = invariant::label(&content);
        println!("fixture {name}: {count} transactions plus {receipts} receipts, one of 100 lines, {schedules} monthly schedules, {loans} planned loans; built in {:.1} s; {} definitions",
            started.elapsed().as_secs_f64(), labeled.extra["subcategories"].as_array().unwrap().len());
        let started = Instant::now();
        invariant::check(&format!("{name}, labeled"), &labeled);
        println!("{name}: accounting invariant held in {:.1} s", started.elapsed().as_secs_f64());
        table.insert(format!("{name}/plain"), operations(&format!("{name}-plain"), &plain, &to));
        table.insert(format!("{name}/extended"), operations(&format!("{name}-extended"), &content, &to));
        table.insert(format!("{name}/labeled"), operations(&format!("{name}-labeled"), &labeled, &to));
    }
    println!("timings: {}", serde_json::to_string(&table).unwrap());
    // Labels on the same content: flag anything 20% slower (noisy machines: reported, not failed).
    for name in ["representative", "long-history"] {
        let (plain, labeled) = (&table[&format!("{name}/extended")], &table[&format!("{name}/labeled")]);
        for (op, ms) in labeled {
            let base = plain[op];
            if *ms > base * 1.2 && *ms - base > 1.0 {
                println!("SLOWER {name}/{op}: labeled {ms:.3} ms against {base:.3} ms unlabeled ({:+.0}%)", (ms / base - 1.0) * 100.0);
            }
        }
    }
}

/// L11: 50,000 transactions with several planned loans. Month navigation, Quick assign, a loan
/// read, register edits (a status tap and a full line save) and a 100-row bank import each stay
/// within a bound.
#[test]
#[ignore = "L11 scale benchmark; run explicitly with --ignored --nocapture"]
fn l11_fifty_thousand_transactions_with_loans() {
    let (plain, from, to) = fixture(50_000, 60, 100, 24);
    let started = Instant::now();
    let b = invariant::label(&extended(&plain, &from, &to, 500, 24, 5));
    println!("fixture l11: {} transactions, {} loans, built in {:.1} s", b.transactions.len(), 5, started.elapsed().as_secs_f64());
    let scenario = "l11";
    let mut worst = BTreeMap::new();
    for month in months_between("2026-07", "2027-01") {
        let ms = time(scenario, &format!("month {month}"), 3, |_| engine::calculate_at(&b, &month, &to).unwrap().categories.len());
        worst.insert("month navigation", ms.max(*worst.get("month navigation").unwrap_or(&0.0)));
    }
    let categories = ordinary(&b);
    worst.insert("quick assign", time(scenario, "quick-assign", 3, |_| quick_assign::underfunded_preview(&b, &to, &categories, true, Some(&to)).unwrap().assigned));
    let mut loan = 0.0f64;
    for k in 0..5 {
        let params = json!({"accountId": format!("loan-{k}"), "asOfDate": "2026-12-15"});
        loan = loan.max(time(scenario, &format!("loan-{k} read"), 3, |_| loan_reads::summary(&b, &params).unwrap().owed));
    }
    worst.insert("loan read", loan);
    let (_dir, path) = stored(&b);
    let mut store = Store::open(&path).unwrap();
    let mut token = store.load().unwrap().token;
    worst.insert("status tap", time(scenario, "status-tap", 3, |n| {
        let value = if n % 2 == 0 { "uncleared" } else { "cleared" };
        let step = serde_json::from_value(json!({"method": "workflow", "params": {"action": {"type": "bulk", "ids": ["tx-000123"],
            "operation": "status", "value": value, "accountId": "all"}}})).unwrap();
        let (edit, _) = store.edit_steps(&token, vec![step], &to, Some(&to), None).unwrap();
        token = edit.status.token;
    }));
    let mut current = record(&store.load().unwrap().budget, "receipt-00001");
    worst.insert("register edit", time(scenario, "register-edit", 3, |n| save_line(&mut store, &mut token, &mut current, &to, n)));
    // A bank import of 100 new rows, saved as the phones save it. Each round's review is of the
    // budget as it then is, outside the time.
    let mut imports = vec![];
    for round in 0..4 {
        let current = store.saved().unwrap().0;
        let raw = (0..100).map(|i| bank_import::BankTransaction { fit: format!("perf-{round}-{i}"), date: "2026-12-10".into(),
            payee: format!("Bank payee {i}"), memo: String::new(), amount: -(1_000 + i as i64), transfer_account_id: None }).collect();
        let choices: Vec<_> = bank_import::review(&current, "cash", raw).unwrap().into_iter()
            .map(|row| json!({"row": row, "action": "new", "matchId": null})).collect();
        let step = serde_json::from_value(json!({"method": "bankApply", "params": {"accountId": "cash", "choices": choices}})).unwrap();
        let start = Instant::now();
        let (edit, _) = store.edit_steps(&token, vec![step], &to, Some(&to), None).unwrap();
        // The first is a warm-up, as in `time`.
        if round > 0 { imports.push(start.elapsed().as_secs_f64() * 1000.0); }
        token = edit.status.token;
    }
    imports.sort_by(f64::total_cmp);
    println!("{scenario}/bank-import-100: median {:.3} ms (max {:.3} ms, 3 runs)", imports[1], imports[2]);
    worst.insert("import", imports[1]);
    println!("l11 worst medians: {}", serde_json::to_string(&worst).unwrap());
    // Bounds with room for a loaded machine; a status tap stays the fast path.
    for (what, bound) in [("month navigation", 1_500.0), ("quick assign", 3_000.0), ("loan read", 1_000.0), ("status tap", 2_500.0), ("register edit", 5_000.0), ("import", 10_000.0)] {
        assert!(worst[what] < bound, "L11 {what}: {:.1} ms is over {bound} ms", worst[what]);
    }
}
