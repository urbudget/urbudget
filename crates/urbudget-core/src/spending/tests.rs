use super::*;
use crate::domain::tests::*;
use crate::reports::{self, visitor_oracle as before};
use serde_json::json;
use std::collections::BTreeMap;

fn filter(from: &str, to: &str, accounts: &[&str], categories: &[&str]) -> Filter {
    Filter {
        from: from.into(),
        to: to.into(),
        account_ids: accounts.iter().map(|a| (*a).into()).collect(),
        category_ids: categories.iter().map(|c| (*c).into()).collect(),
    }
}

/// A small deterministic generator (a 64-bit LCG), so a seed always makes the same budget.
struct Seed(u64);
impl Seed {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.next(of.len() as u64) as usize]
    }
}

/// A year of synthetic activity with every shape the report treats differently: purchases and
/// refunds on cash and cards, card payments, spending that needs a category or was taken from
/// Unassigned on purpose, income, starting balances, transfers to and from tracking, investment
/// and property accounts in both directions, and splits mixing all of them with subcategories,
/// split payees and memos, and zero lines.
fn generated(seed: u64, count: usize) -> Budget {
    let mut r = Seed(seed);
    let mut b = sample();
    b.accounts.clear();
    b.categories.clear();
    b.assignments.clear();
    let account = |id: &str, kind: AccountKind, opening: i64, extra: Value| Account {
        id: id.into(), name: format!("Account {id}"), kind, opening_balance: opening, archived: false,
        extra: extra.as_object().cloned().unwrap_or_default(),
    };
    b.accounts = vec![
        account("cash", AccountKind::Cash, 500_000, json!({})),
        account("savings", AccountKind::Cash, 200_000, json!({})),
        account("card", AccountKind::Credit, -20_000, json!({})),
        account("card2", AccountKind::Credit, 0, json!({})),
        account("closed", AccountKind::Cash, 0, json!({})),
        account("tracking", AccountKind::Tracking, 50_000, json!({})),
        account("broker", AccountKind::Tracking, 0, json!({"accountType":"investment"})),
        account("house", AccountKind::Tracking, 0, json!({"accountType":"property"})),
        account("offbudget", AccountKind::Cash, 0, json!({"onBudget": false})),
    ];
    b.accounts[4].archived = true;
    for n in 0..8 {
        b.categories.push(Category { id: format!("c{n}"), name: format!("Category {n}"), group: format!("Group {}", n / 3),
            target: 10_000, extra: if n == 7 { json!({"hidden": true}).as_object().unwrap().clone() } else { Default::default() } });
    }
    for card in ["card", "card2"] {
        b.categories.push(Category { id: format!("pay-{card}"), name: format!("Pay {card}"), group: "Payments".into(), target: 0,
            extra: json!({"paymentAccountId": card}).as_object().unwrap().clone() });
    }
    let budgets = ["cash", "savings", "card", "card2", "closed"];
    let off = ["tracking", "broker", "house", "offbudget"];
    let categories = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"];
    let payees = ["Grocer", "Cafe", "Landlord", "Employer", "Pharmacy", ""];
    for n in 0..count {
        let month = 1 + r.next(12);
        let date = format!("2026-{month:02}-{:02}", 1 + r.next(28));
        let amount = -(100 + r.next(40_000) as i64);
        let mut t = purchase();
        t.id = format!("t{n:05}");
        t.date = date;
        t.account_id = r.pick(&budgets).into();
        t.payee = r.pick(&payees).into();
        t.memo = if r.next(3) == 0 { format!("memo {n}") } else { String::new() };
        t.amount = amount;
        t.status = [Cleared::Uncleared, Cleared::Cleared, Cleared::Reconciled][r.next(3) as usize];
        let category = r.pick(&categories);
        let mut split = Split { category_id: Some(category.into()), amount, extra: Default::default() };
        if r.next(4) == 0 {
            split.extra.insert("subcategoryId".into(), json!(format!("sc-{category}-{}", r.next(3))));
        }
        match r.next(14) {
            // A refund.
            0 => { t.amount = -amount / 3; split.amount = t.amount; }
            // Income for Unassigned.
            1 => { t.amount = -amount * 4; split.amount = t.amount; split.category_id = None; t.payee = "Employer".into(); }
            // Spending that needs a category, and spending taken from Unassigned on purpose.
            2 => { split.category_id = None; }
            3 => { split.category_id = None; split.extra.insert("unassigned".into(), json!(true)); }
            // A card payment, from a budget account to a card.
            4 => {
                t.account_id = "cash".into();
                t.transfer_account_id = Some(r.pick(&["card", "card2"]).into());
                split.category_id = None;
            }
            // Out to, or in from, an account off the budget, recorded on either side.
            5 => {
                let other = r.pick(&off);
                if r.next(2) == 0 {
                    t.transfer_account_id = Some(other.into());
                    if r.next(3) == 0 { split.category_id = None; }
                    if r.next(4) == 0 { split.category_id = None; split.extra.insert("unassigned".into(), json!(true)); }
                } else {
                    t.transfer_account_id = Some(t.account_id.clone());
                    t.account_id = other.into();
                    if r.next(2) == 0 { t.amount = -amount; split.amount = t.amount; }
                    if r.next(3) == 0 { split.category_id = None; split.extra.insert("unassigned".into(), json!(true)); }
                }
            }
            // A move within the budget.
            6 => { t.account_id = "cash".into(); t.transfer_account_id = Some("savings".into()); split.category_id = None; }
            // An off-budget account's own activity.
            7 => { t.account_id = r.pick(&off).into(); }
            // A starting balance.
            8 if n % 5 == 0 => {
                t.payee = "Starting Balance".into();
                t.extra.insert("startingBalance".into(), json!(true));
                t.amount = -amount;
                split.amount = t.amount;
                split.category_id = None;
            }
            // A split mixing everything, with its own payees and memos.
            9 | 10 | 11 => {
                let parts = 2 + r.next(4);
                t.splits = (0..parts).map(|p| {
                    let mut part = Split { category_id: Some(r.pick(&categories).into()), amount: -(r.next(9_000) as i64), extra: Default::default() };
                    match r.next(9) {
                        0 => { part.amount = -part.amount; }
                        1 => { part.category_id = None; part.extra.insert("transferAccountId".into(), json!(r.pick(&off))); }
                        2 => { part.extra.insert("transferAccountId".into(), json!(r.pick(&["broker", "house"]))); }
                        3 => { part.category_id = None; part.extra.insert("transferAccountId".into(), json!(r.pick(&["card", "savings"]))); }
                        4 => { part.amount = 0; }
                        5 => { part.category_id = None; }
                        _ => {}
                    }
                    if r.next(3) == 0 { part.extra.insert("payee".into(), json!(r.pick(&payees))); }
                    if r.next(4) == 0 { part.extra.insert("memo".into(), json!(format!("part {p}"))); }
                    if r.next(3) == 0 && part.category_id.is_some() {
                        part.extra.insert("subcategoryId".into(), json!(format!("sc-{p}")));
                    }
                    if part.extra.contains_key("transferAccountId") && r.next(2) == 0 {
                        part.extra.insert("transferStatus".into(), json!("cleared"));
                    }
                    part
                }).collect();
                t.amount = t.splits.iter().map(|p| p.amount).sum();
            }
            _ => {}
        }
        if t.splits.len() < 2 {
            t.splits = vec![split];
        }
        // A split never moves money to its own account.
        for part in &mut t.splits {
            if part.extra.get("transferAccountId").and_then(Value::as_str) == Some(t.account_id.as_str()) {
                part.extra.insert("transferAccountId".into(), json!(if t.account_id == "cash" { "savings" } else { "cash" }));
            }
        }
        if t.transfer_account_id.is_some() { t.transfer_status = Some(Cleared::Cleared); }
        b.transactions.push(t);
    }
    // Children for most of the labels: two of each category's three, one archived; the third,
    // and most of the split parts' labels, name no child of their line's category.
    let mut children = vec![];
    for category in categories {
        for n in 0..2 {
            children.push(json!({"id": format!("sc-{category}-{n}"), "categoryId": category, "name": format!("Child {n}"), "archived": n == 1 && category == "c3"}));
        }
    }
    children.push(json!({"id": "sc-0", "categoryId": "c0", "name": "Part"}));
    b.extra.insert("subcategories".into(), Value::Array(children));
    // Held values make an untyped tracking account an investment one too.
    b.extra.insert("investments".into(), json!([{
        "accountId": "tracking", "source": "manual", "sourceAccount": "", "asOf": "2026-06-01", "currency": "USD", "rate": "1",
        "total": 50_000, "positions": [], "cash": [], "values": [["2026-06-01", 50_000]], "syncedAt": ""
    }]));
    // Stored order is not the report's order.
    b.transactions.reverse();
    validate(&b).unwrap();
    b
}

/// The budgets the shared fixtures describe, with their filters.
fn fixtures() -> Vec<(String, Budget, Vec<Filter>)> {
    let mut out = vec![];
    let mut plain = sample();
    plain.transactions.push(purchase());
    out.push(("sample".into(), plain, vec![filter("2026-10", "2026-12", &[], &[])]));
    for (name, file) in [
        ("investments-report", include_str!("../../../../shared/fixtures/investments-report.json")),
        ("investments-report-legacy", include_str!("../../../../shared/fixtures/investments-report-legacy.json")),
    ] {
        let given: Value = serde_json::from_str(file).unwrap();
        let budget: Budget = serde_json::from_value(given["budget"].clone()).unwrap();
        let mut filters = vec![serde_json::from_value::<Filter>(given["filter"].clone()).unwrap()];
        let whole = &filters[0];
        filters.push(filter(&whole.from, &whole.to, &[], &[]));
        out.push((name.into(), budget, filters));
    }
    let roundtrip: Budget = serde_json::from_str(include_str!("../../../../shared/fixtures/native-roundtrip.json")).unwrap();
    out.push(("native-roundtrip".into(), roundtrip, vec![filter("2020-01", "2027-12", &[], &[])]));
    out
}

/// A few keys of each dimension a detail can be asked for in a report, and ones that match nothing.
fn keys(report: &reports::Report) -> Vec<(&'static str, String)> {
    let mut keys: Vec<(&str, String)> = vec![("category", "missing".into()), ("payee", "Nobody at all".into()), ("day", "2026-02-30".into())];
    keys.extend(report.categories.keys().take(4).map(|k| ("category", k.clone())));
    keys.extend(report.payees.keys().take(4).map(|k| ("payee", k.clone())));
    keys.extend(report.days.keys().step_by(report.days.len().max(4) / 4).map(|k| ("day", k.clone())));
    keys.extend(report.income_sources.keys().take(2).map(|k| ("payee", k.clone())));
    keys
}

/// The visitor gives exactly the report, the lines and the details the pre-visitor code gave, and
/// each line's key names the saved split it came from.
fn assert_same(name: &str, b: &Budget, f: &Filter) {
    let now = reports::calculate(b, f);
    let then = before::calculate(b, f);
    let report = match (now, then) {
        (Ok(now), Ok(then)) => {
            assert_eq!(serde_json::to_value(&now).unwrap(), serde_json::to_value(&then).unwrap(), "{name} {}..{} report", f.from, f.to);
            now
        }
        (Err(now), Err(then)) => return assert_eq!(now, then, "{name} refused alike"),
        (now, then) => panic!("{name}: {:?} vs {:?}", now.err(), then.err()),
    };
    // Every line the report counts, zero ones included, in the same order.
    let mut then = vec![];
    before::calculate_with(b, f, |t, saved_id, account_id, part, category_id, amount| {
        then.push(before::Contribution {
            transaction_id: saved_id.into(), date: t.date.clone(), account_id: account_id.into(), category_id: category_id.into(),
            payee: ledger::split_payee(t, part).into(), memo: part.extra.get("memo").and_then(Value::as_str).unwrap_or(&t.memo).into(), amount,
        });
    }).unwrap();
    let saved: HashMap<&str, &Transaction> = b.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut now = vec![];
    let mut seen = HashSet::new();
    visit(b, f, |line| {
        now.push(before::Contribution {
            transaction_id: line.saved_id.into(), date: line.entry.date.clone(), account_id: line.account_id.into(),
            category_id: line.category_id.into(), payee: line.payee().into(), memo: line.memo().into(), amount: line.amount,
        });
        assert!(seen.insert(line.line_key()), "{name}: one visit per line, {}", line.line_key());
        let split = &saved[line.saved_id].splits[line.ordinal];
        assert_eq!(split.amount.abs(), line.amount.abs(), "{name}: {} is that split", line.line_key());
        match split.category_id.as_deref() {
            Some(category) => assert_eq!(category, line.category_id),
            None => assert_eq!(line.category_id, ledger::UNCATEGORIZED_CATEGORY),
        }
        assert_eq!(line.subcategory_id(), split.extra.get("subcategoryId").and_then(Value::as_str));
    }).unwrap();
    assert_eq!(now, then, "{name} {}..{} lines", f.from, f.to);
    for (dimension, key) in keys(&report) {
        let now = reports::details(b, f, dimension, &key).unwrap();
        let shape: Vec<_> = now.iter().map(|c| before::Contribution {
            transaction_id: c.transaction_id.clone(), date: c.date.clone(), account_id: c.account_id.clone(),
            category_id: c.category_id.clone(), payee: c.payee.clone(), memo: c.memo.clone(), amount: c.amount,
        }).collect();
        assert_eq!(shape, before::details(b, f, dimension, &key).unwrap(), "{name} {dimension} {key}");
        let index = crate::subcategories::Index::new(b);
        let lines = crate::subcategories::Lines::new(b);
        for row in &now {
            let (id, ordinal) = row.line_key.rsplit_once(':').unwrap();
            assert_eq!(id, row.transaction_id);
            let split = &saved[id].splits[ordinal.parse::<usize>().unwrap()];
            // The child the saved split resolves to in this revision; a reference that doesn't hold is plain.
            let child = index.line_child(&lines, saved[id], split).map(|d| d.id.as_str());
            assert_eq!(row.subcategory_id.as_deref(), child, "{name} {}", row.line_key);
            if row.subcategory_id.is_some() {
                assert_eq!(row.subcategory_id.as_deref(), split.extra.get("subcategoryId").and_then(Value::as_str));
            }
        }
    }
    assert_breakdowns_match(name, b, f);
}

/// Each category's breakdown and CSV give exactly the frozen code's details and monthly figures:
/// the same lines in the same order, a total equal to the report's, rows that add up to it.
fn assert_breakdowns_match(name: &str, b: &Budget, f: &Filter) {
    let Ok(then) = before::calculate(b, f) else { return };
    for category in &b.categories {
        let request = |selector: Value| {
            let mut p = json!({"from": f.from, "to": f.to, "accountIds": f.account_ids, "categoryIds": f.category_ids, "parentCategoryId": category.id});
            if !selector.is_null() { p["selector"] = selector; }
            crate::spending::Request::read(&p).unwrap()
        };
        let whole = crate::spending::breakdown(b, &request(Value::Null)).unwrap();
        let frozen = before::details(b, f, "category", &category.id).unwrap();
        let shape: Vec<_> = whole.lines.iter().map(|l| before::Contribution {
            transaction_id: l.transaction_id.clone(), date: l.date.clone(), account_id: l.account_id.clone(),
            category_id: l.category_id.clone(), payee: l.payee.clone(), memo: l.memo.clone(), amount: l.amount,
        }).collect();
        assert_eq!(shape, frozen, "{name} {} lines", category.id);
        assert_eq!(whole.total, then.categories.get(&category.id).copied().unwrap_or(0), "{name} {} total", category.id);
        assert_eq!(whole.rows.iter().map(|r| r.amount).sum::<i64>(), whole.total);
        assert_eq!(whole.rows.iter().map(|r| r.line_count).sum::<usize>(), whole.lines.len());
        let saved: HashSet<&str> = frozen.iter().map(|c| c.transaction_id.as_str()).collect();
        assert_eq!(whole.transaction_count, saved.len());
        // The CSV's months add up to the frozen report's months.
        let file = crate::spending::csv(b, &request(Value::Null)).unwrap();
        let mut months: BTreeMap<String, i64> = BTreeMap::new();
        for row in file.lines().skip(1) {
            let cells: Vec<&str> = row.split(',').collect();
            let amount = cells[cells.len() - 1];
            let (units, cents) = amount.trim_start_matches('-').split_once('.').unwrap();
            let n = units.parse::<i64>().unwrap() * 100 + cents.parse::<i64>().unwrap();
            *months.entry(cells[0].to_owned()).or_default() += if amount.starts_with('-') { -n } else { n };
        }
        for month in &then.months {
            let shown = frozen.iter().any(|c| c.date.starts_with(&month.month));
            assert_eq!(months.get(&month.month).copied(), shown.then(|| month.categories.get(&category.id).copied().unwrap_or(0)),
                "{name} {} {}", category.id, month.month);
        }
        // Plain and each child's selection partition the lines.
        let plain = crate::spending::breakdown(b, &request(json!({"categoryId": category.id, "detail": "plain"}))).unwrap();
        let mut parts = plain.lines.len();
        for child in crate::subcategories::Index::new(b).children(&category.id) {
            let one = crate::spending::breakdown(b, &request(json!({"categoryId": category.id, "detail": "child", "subcategoryId": child.id}))).unwrap();
            assert!(one.lines.iter().all(|l| l.subcategory_id.as_deref() == Some(child.id.as_str())));
            parts += one.lines.len();
        }
        assert_eq!(parts, whole.lines.len(), "{name} {}", category.id);
    }
}

#[test]
fn the_visitor_matches_the_report_and_details_before_it_on_the_shared_fixtures() {
    for (name, b, filters) in fixtures() {
        for f in &filters {
            assert_same(&name, &b, f);
            let accounts: Vec<&str> = b.accounts.iter().take(2).map(|a| a.id.as_str()).collect();
            assert_same(&name, &b, &filter(&f.from, &f.to, &accounts, &[]));
            let categories: Vec<&str> = b.categories.iter().take(2).map(|c| c.id.as_str()).collect();
            assert_same(&name, &b, &filter(&f.from, &f.to, &[], &categories));
        }
    }
}

#[test]
fn the_visitor_matches_the_report_and_details_before_it_on_seeded_generated_budgets() {
    let filters = [
        filter("2026-01", "2026-12", &[], &[]),
        filter("2026-04", "2026-09", &[], &[]),
        filter("2026-07", "2026-07", &[], &[]),
        filter("2025-11", "2027-02", &[], &[]),
        filter("2026-01", "2026-12", &["cash", "card"], &[]),
        filter("2026-03", "2026-10", &["savings", "closed"], &["c1", "c3", ledger::UNCATEGORIZED_CATEGORY]),
        filter("2026-01", "2026-12", &["tracking", "broker"], &[]),
        filter("2026-01", "2026-12", &[], &["c2"]),
        filter("2026-01", "2026-12", &[], &[ledger::UNCATEGORIZED_CATEGORY]),
        filter("2026-01", "2026-12", &[], &["pay-card", "c7"]),
        filter("2026-01", "2026-12", &["card2"], &["missing-category"]),
        filter("2026-12", "2026-01", &[], &[]),
        filter("2026-1", "2026-12", &[], &[]),
    ];
    for seed in 1..=10 {
        let b = generated(seed, 300);
        for f in &filters {
            assert_same(&format!("seed {seed}"), &b, f);
        }
    }
}

#[test]
fn visited_lines_add_up_to_the_report_by_month_category_payee_and_day() {
    for seed in [3, 7, 11] {
        let b = generated(seed, 600);
        for f in [filter("2026-01", "2026-12", &[], &[]), filter("2026-02", "2026-08", &["cash", "card", "savings"], &["c0", "c4", ledger::UNCATEGORIZED_CATEGORY])] {
            let report = reports::calculate(&b, &f).unwrap();
            let mut months: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
            let mut payees: BTreeMap<String, i64> = BTreeMap::new();
            let mut days: BTreeMap<String, i64> = BTreeMap::new();
            let mut saved = HashSet::new();
            let mut last = String::new();
            visit(&b, &f, |line| {
                assert!(line.entry.date >= last, "in the report's order");
                last = line.entry.date.clone();
                *months.entry(line.entry.date[..7].into()).or_default().entry(line.category_id.into()).or_default() += line.amount;
                if line.amount != 0 {
                    *payees.entry(line.payee().into()).or_default() += line.amount;
                    *days.entry(line.entry.date.clone()).or_default() += line.amount;
                    saved.insert(line.saved_id.to_owned());
                }
            }).unwrap();
            for month in &report.months {
                assert_eq!(month.categories, months.remove(&month.month).unwrap_or_default(), "{}", month.month);
            }
            assert!(months.is_empty(), "no line outside the months");
            assert_eq!(payees, report.payees.iter().map(|(k, v)| (k.clone(), v.amount)).collect::<BTreeMap<_, _>>());
            assert_eq!(days, report.days);
            assert_eq!(saved.len(), report.transaction_count);
        }
        // The generated year has every shape the report treats differently.
        let whole = filter("2026-01", "2026-12", &[], &[]);
        let report = reports::calculate(&b, &whole).unwrap();
        assert!(report.invested != 0 && report.income != 0 && report.spending != 0, "seed {seed}");
        assert!(report.categories.contains_key(ledger::UNCATEGORIZED_CATEGORY), "seed {seed}");
        let (mut legs, mut refunds, mut labelled, mut tracked) = (0, 0, 0, 0);
        visit(&b, &whole, |line| {
            legs += usize::from(line.entry.id.contains(":leg:") && line.ordinal > 0);
            refunds += usize::from(line.amount < 0);
            labelled += usize::from(line.subcategory_id().is_some());
            tracked += usize::from(line.entry.account_id != line.account_id);
        }).unwrap();
        assert!(legs > 0 && refunds > 0 && labelled > 0 && tracked > 0, "seed {seed}: {legs} {refunds} {labelled} {tracked}");
    }
}

/// A4: a $45 Groceries and $5 Coffee card receipt, $10 cash with no detail, a $5 Groceries refund
/// on that card. Food spent $55 over three saved transactions and four lines; the card's $45, the
/// cash's $10.
fn a4() -> Budget {
    let mut b = sample();
    let mut sale = purchase();
    sale.id = "sale".into();
    sale.amount = -5000;
    sale.splits = serde_json::from_value(json!([
        {"categoryId":"food","subcategoryId":"sc-groceries","amount":-4500},
        {"categoryId":"food","subcategoryId":"sc-coffee","amount":-500}
    ])).unwrap();
    let mut plain = purchase();
    plain.id = "plain".into();
    plain.account_id = "cash".into();
    plain.amount = -1000;
    plain.splits[0].amount = -1000;
    let mut refund = purchase();
    refund.id = "refund".into();
    refund.date = "2026-10-20".into();
    refund.amount = 500;
    refund.splits = serde_json::from_value(json!([{"categoryId":"food","subcategoryId":"sc-groceries","amount":500}])).unwrap();
    b.transactions.extend([sale, plain, refund]);
    b.extra.insert("subcategories".into(), json!([
        {"id":"sc-groceries","categoryId":"food","name":"Groceries"},
        {"id":"sc-coffee","categoryId":"food","name":"Coffee"}
    ]));
    b
}

#[test]
fn every_detail_dimension_names_each_contributing_line_and_its_subcategory() {
    let b = a4();
    let f = filter("2026-10", "2026-10", &["cash", "card"], &["food"]);
    let lines = |dimension: &str, key: &str| -> Vec<Value> {
        reports::details(&b, &f, dimension, key).unwrap().iter().map(|c| serde_json::to_value(c).unwrap())
            .map(|c| json!([c["transactionId"], c["lineKey"], c.get("subcategoryId"), c["amount"]])).collect()
    };
    let expected = vec![
        json!(["plain", "plain:0", null, 1000]),
        json!(["sale", "sale:0", "sc-groceries", 4500]),
        json!(["sale", "sale:1", "sc-coffee", 500]),
        json!(["refund", "refund:0", "sc-groceries", -500]),
    ];
    assert_eq!(lines("category", "food"), expected);
    assert_eq!(lines("payee", "Shop"), expected);
    let mut by_day = lines("day", "2026-10-15");
    by_day.extend(lines("day", "2026-10-20"));
    assert_eq!(by_day, expected);
    let total: i64 = reports::details(&b, &f, "category", "food").unwrap().iter().map(|c| c.amount).sum();
    assert_eq!(total, 5500);
    let report = reports::calculate(&b, &f).unwrap();
    assert_eq!((report.categories["food"], report.transaction_count), (5500, 3));
    // A plain line leaves the key out rather than sending null; the line key is always there.
    let plain = serde_json::to_value(&reports::details(&b, &f, "category", "food").unwrap()[0]).unwrap();
    assert!(plain.get("subcategoryId").is_none());
    assert_eq!(plain["lineKey"], "plain:0");
    // The card alone is $45 and the cash alone $10.
    let card: i64 = reports::details(&b, &filter("2026-10", "2026-10", &["card"], &["food"]), "category", "food").unwrap().iter().map(|c| c.amount).sum();
    let cash: i64 = reports::details(&b, &filter("2026-10", "2026-10", &["cash"], &["food"]), "category", "food").unwrap().iter().map(|c| c.amount).sum();
    assert_eq!((card, cash), (4500, 1000));
}

#[test]
fn a_split_transfers_lines_keep_their_position_in_the_saved_record() {
    // A7: two same-amount lines with different subcategories on one receipt, beside a transfer leg
    // to the card (internal, so no spending) and one to a tracking account.
    let mut b = a4();
    let mut tracking = b.accounts[0].clone();
    tracking.id = "invest".into();
    tracking.kind = AccountKind::Tracking;
    b.accounts.push(tracking);
    let mut receipt = purchase();
    receipt.id = "receipt".into();
    receipt.account_id = "cash".into();
    receipt.splits = serde_json::from_value(json!([
        {"categoryId":null,"amount":-2000,"transferAccountId":"card"},
        {"categoryId":"food","subcategoryId":"sc-coffee","amount":-700},
        {"categoryId":"food","subcategoryId":"sc-groceries","amount":-700},
        {"categoryId":"food","amount":-300,"transferAccountId":"invest","payee":"Move"}
    ])).unwrap();
    receipt.amount = receipt.splits.iter().map(|s| s.amount).sum();
    b.transactions = vec![receipt];
    let before = b.clone();
    let rows = reports::details(&b, &filter("2026-10", "2026-10", &[], &[]), "category", "food").unwrap();
    let keys: Vec<_> = rows.iter().map(|r| (r.line_key.as_str(), r.subcategory_id.as_deref(), r.amount, r.transaction_id.as_str())).collect();
    assert_eq!(keys, [("receipt:1", Some("sc-coffee"), 700, "receipt"), ("receipt:2", Some("sc-groceries"), 700, "receipt"),
        ("receipt:3", None, 300, "receipt")]);
    assert_eq!(b, before);
}

#[test]
fn scoped_reads_refuse_what_the_report_refuses() {
    let b = a4();
    for f in [filter("2026-11", "2026-10", &[], &[]), filter("2026-1", "2026-10", &[], &[]), filter("1900-01", "2026-10", &[], &[])] {
        assert_eq!(visit(&b, &f, |_| {}).err(), reports::calculate(&b, &f).err());
        assert!(reports::details(&b, &f, "category", "food").is_err());
    }
    assert!(reports::details(&b, &filter("2026-10", "2026-10", &[], &[]), "subcategory", "food").is_err());
}
