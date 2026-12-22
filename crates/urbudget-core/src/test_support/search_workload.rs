//! The shared search workload (Search UrBudget, Request 57, check S05): the L11 budget of
//! `desktop/src-tauri/tests/performance.rs` (50,000 transactions with five planned loans, split-heavy
//! receipts and labeled lines), with the text a search meets in real budgets: varied and unique
//! payee names, long memos, mixed scripts, incoming transfers with their own memos and flags, and
//! split lines with their own payees and memos. Deterministic: the same bytes on every machine.
//!
//! `examples/search_workload.rs` writes it as JSON for the clients' tests:
//!
//! ```text
//! cargo run -p urbudget-core --features test-support --example search_workload -- crates/target/search-workload/workload.json
//! ```
//!
//! The file holds `{"format","version","today","keystrokes","budget"}`. `keystrokes` is the typing
//! every client replays (each entry is the search field's whole text after one key), so register
//! timings compare like with like. Synthetic data only.
use crate::domain::*;
use crate::{commands, loan_records, schedules};
use chrono::{Months, NaiveDate};
use serde_json::{json, Value};

pub const FORMAT: &str = "urbudget-search-workload";
pub const VERSION: u32 = 1;
/// The day the workload is read on: the plan's sample day.
pub const TODAY: &str = "2026-12-17";

/// The phrases typed, one key at a time. The first three are the review's earlier probe
/// (`Market Maple`, `apples`, `xyz-no-hit`); the rest reach unique names, accents, Arabic marks
/// and an amount.
pub const PHRASES: &[&str] = &["Market Maple", "apples", "xyz-no-hit", "zephyr 0482", "café", "بقالة", "5.25"];

/// Every state of the search field while the phrases are typed, from one key to the whole phrase.
pub fn keystrokes() -> Vec<String> {
    PHRASES.iter().flat_map(|phrase| {
        let chars: Vec<char> = phrase.chars().collect();
        (1..=chars.len()).map(move |n| chars[..n].iter().collect::<String>())
    }).collect()
}

/// The workload as the file holds it.
pub fn document(b: &Budget) -> Value {
    json!({"format": FORMAT, "version": VERSION, "today": TODAY, "keystrokes": keystrokes(), "budget": b})
}

/// The L11 budget with search text: 50,000 transactions, 500 split receipts and one of 100 lines,
/// 24 monthly schedules and five planned loans, labeled.
pub fn build() -> Budget {
    let (plain, from, to) = fixture(50_000, 60, 100, 24);
    let mut b = crate::test_support::invariant::label(&extended(&plain, &from, &to, 500, 24, 5));
    words(&mut b);
    validate(&b).expect("the search workload is a valid budget");
    assert_eq!(loan_records::inspect(&b), vec![], "the loans still read as valid records");
    b
}

/// A smaller budget of the same shape, for tests that run with the ordinary suite.
pub fn small() -> Budget {
    let (plain, from, to) = fixture(2_000, 24, 30, 6);
    let mut b = crate::test_support::invariant::label(&extended(&plain, &from, &to, 40, 6, 2));
    words(&mut b);
    validate(&b).expect("the small search workload is a valid budget");
    b
}

// ---------------------------------------------------------------------------------------------
// The L11 generator, as performance.rs has it (`fixture` and `extended`).

/// The plain L11-shaped budget (`transactions` over `months` months, `categories` categories and
/// `scheduled` schedules), with its first and last month: the one fixture benchmarks share.
pub fn fixture(transactions: usize, months: u32, categories: usize, scheduled: usize) -> (Budget, String, String) {
    let end = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let start = end.checked_sub_months(Months::new(months - 1)).unwrap();
    let month = |n| start.checked_add_months(Months::new(n)).unwrap().format("%Y-%m").to_string();
    let mut b = Budget::default();
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    for (id, name, kind, opening_balance) in [
        ("cash", "Checking", AccountKind::Cash, 100_000_000),
        ("savings", "Savings", AccountKind::Cash, 100_000_000),
        ("card", "Visa", AccountKind::Credit, -100_000),
        ("card2", "Store card", AccountKind::Credit, -50_000),
        ("tracking", "Brokerage", AccountKind::Tracking, 500_000),
    ] {
        b.accounts.push(Account { id: id.into(), name: name.into(), kind, opening_balance, archived: false, extra: Default::default() });
    }
    for n in 0..categories {
        b.categories.push(Category { id: format!("c{n}"), name: category_name(n), group: format!("Group {}", n / 10),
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
    b.transactions.reverse();
    validate(&b).unwrap();
    (b, month(0), format!("{}-{:02}", end.format("%Y"), end.format("%m")))
}

fn months_between(from: &str, to: &str) -> Vec<String> {
    let mut out = vec![];
    let mut d = NaiveDate::parse_from_str(&format!("{from}-01"), "%Y-%m-%d").unwrap();
    while d.format("%Y-%m").to_string().as_str() <= to {
        out.push(d.format("%Y-%m").to_string());
        d = d.checked_add_months(Months::new(1)).unwrap();
    }
    out
}

fn extended(plain: &Budget, from: &str, to: &str, receipts: usize, schedules: usize, loans: usize) -> Budget {
    let mut b = plain.clone();
    let months = months_between(from, to);
    let categories: Vec<String> = b.categories.iter().filter(|c| c.payment_account().is_none()).map(|c| c.id.clone()).collect();
    let receipt = |id: String, date: String, account: &str, lines: usize, seed: usize| -> Transaction {
        let splits: Vec<Value> = (0..lines).map(|i| json!({"categoryId": categories[(seed + i * 7) % categories.len()],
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

// ---------------------------------------------------------------------------------------------
// Search text. Only names, memos, flags and transfer sides change: every amount, date, account and
// category stays, so the accounting is L11's.

const PLACES: &[&str] = &[
    "Maple", "Cedar", "Harbor", "Summit", "Willow", "Juniper", "Copper", "Granite", "Meadow", "Riverside",
    "Lantern", "Orchard", "Beacon", "Hollow", "Prairie", "Quarry", "Saffron", "Tidewater", "Upland", "Vista",
];
const TRADES: &[&str] = &[
    "Market", "Pharmacy", "Bakery", "Hardware", "Cinema", "Garage", "Books", "Florist", "Diner", "Clinic",
    "Laundry", "Outfitters", "Pet Supply", "Tea House", "Barber", "Electric", "Gym", "Optics", "Toys", "Station",
];
const SUFFIXES: &[&str] = &["", "", "", " Express", " & Co.", " West", ": East", ", Rail"];
/// Names in the apps' other scripts and languages, some with marks a search folds away.
const WORLD: &[&str] = &[
    "بقالة الحي", "بَقَّالَة النُّور", "مخبز الأمل", "صيدلية الشفاء", "ألوان للمفروشات", "قهوة ألف",
    "コンビニ東京", "スーパーさくら", "ドラッグストア", "편의점 서울", "마트 행복", "超市便利", "書店人文", "咖啡館",
    "Продукты у дома", "Аптека Ёлка", "İstanbul Çarşı", "Işık Market", "Straße Bäckerei", "Großmarkt",
    "Łódź Delikatesy", "Café Crème", "Crêperie Élise", "Pâtisserie Noël", "Açaí Paulista", "Ñandú Tienda",
    "Ｆｕｌｌ Ｗｉｄｔｈ Ｍａｒｔ", "Maple Market", "Maple Market Express", "Elm counter",
];
const WORDS: &[&str] = &[
    "weekly", "groceries", "refill", "receipt", "shared", "dinner", "school", "shoes", "repair", "gift", "parking",
    "fuel", "lunch", "invoice", "deposit", "monthly", "family", "trip", "coffee", "apples", "soap", "bread",
    "batteries", "notebook", "medicine", "tickets", "rent", "utilities", "subscription", "renewal", "spare", "parts",
];
const ITEMS: &[&str] = &[
    "apples", "soap", "bread", "milk", "rice", "olive oil", "detergent", "tea", "eggs", "lemons",
    "shampoo", "cereal", "tomatoes", "dates", "yogurt", "batteries", "light bulbs", "napkins", "sponges", "flour",
];
const FLAGS: &[&str] = &["red", "orange", "yellow", "green", "blue", "purple"];

fn category_name(n: usize) -> String {
    const NAMES: &[&str] = &["Groceries", "Household", "Dining out", "Transport", "Utilities", "Health", "Clothing", "Gifts",
        "Education", "Entertainment"];
    format!("{} {}", NAMES[n % NAMES.len()], n / NAMES.len())
}

/// A stable mix of `n`, so neighbours differ.
fn mix(n: usize) -> usize {
    let mut x = n as u64 ^ 0x9e37_79b9_7f4a_7c15;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ (x >> 31)) as usize
}

fn payee(n: usize) -> String {
    let m = mix(n);
    if n % 50 == 0 {
        // Unique names: one per 50 transactions, 1,000 in all.
        return format!("Zephyr Atelier {:05}", n / 50 * 7 % 100_000);
    }
    if m % 9 == 0 {
        return WORLD[m / 9 % WORLD.len()].into();
    }
    format!("{} {}{}", PLACES[m % PLACES.len()], TRADES[m / 7 % TRADES.len()], SUFFIXES[m / 131 % SUFFIXES.len()])
}

fn memo(n: usize) -> String {
    let m = mix(n.wrapping_add(17));
    match n % 4 {
        // A long memo: 20 to 34 words, and the transaction's own number.
        0 => {
            let count = 20 + m % 15;
            let mut words: Vec<&str> = (0..count).map(|i| WORDS[(m / 3 + i * 11) % WORDS.len()]).collect();
            words.insert(count / 2, if m % 5 == 0 { "بَقَّالَة" } else if m % 5 == 1 { "café" } else { "note" });
            format!("{} #{n}", words.join(" "))
        }
        1 => String::new(),
        2 => WORDS[m % WORDS.len()].to_string(),
        _ => format!("{} {}", WORDS[m % WORDS.len()], WORDS[m / 5 % WORDS.len()]),
    }
}

fn words(b: &mut Budget) {
    let mut n = 0usize;
    for t in &mut b.transactions {
        n += 1;
        let m = mix(n);
        // The loan writes stamp what they add with the time they ran: the workload's own instead.
        if t.created_at().is_some_and(|at| !at.starts_with(t.date.as_str())) {
            let at = format!("{}T18:00:00.000Z", t.date);
            t.set_created_at(&at);
        }
        // Loan payments and interest keep what the loan writes gave them.
        if t.extra.contains_key("loan") || t.id.starts_with("loan-") {
            continue;
        }
        t.payee = payee(n);
        t.memo = memo(n);
        if m % 11 == 0 {
            t.extra.insert("flag".into(), json!(FLAGS[m / 11 % FLAGS.len()]));
        }
        if m % 13 == 0 {
            t.extra.insert("approved".into(), json!(false));
        }
        let whole_transfer = t.transfer_account_id.is_some();
        let lines = t.splits.len();
        for (i, s) in t.splits.iter_mut().enumerate() {
            if crate::ledger::transfer(s).is_some() {
                // An incoming leg with its own memo, flag and clearing.
                s.extra.insert("transferSource".into(), json!({"memo": format!("{} leg {i}", WORDS[(m + i) % WORDS.len()]),
                    "flag_color": FLAGS[(m + i) % FLAGS.len()]}));
                s.extra.insert("transferStatus".into(), json!(if (m + i) % 3 == 0 { "uncleared" } else { "cleared" }));
            } else if lines > 1 {
                s.extra.insert("memo".into(), json!(ITEMS[(m / 3 + i * 7) % ITEMS.len()]));
                if (m + i) % 6 == 0 {
                    s.extra.insert("payee".into(), json!(payee(n * 31 + i)));
                }
            }
        }
        if whole_transfer {
            t.extra.insert("transferSource".into(), json!({"memo": format!("moved {}", WORDS[m % WORDS.len()]),
                "flag_color": FLAGS[m % FLAGS.len()]}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_workload_is_valid_and_has_search_text() {
        let b = small();
        assert!(b.transactions.iter().any(|t| t.payee.starts_with("Zephyr Atelier")));
        assert!(b.transactions.iter().any(|t| t.memo.len() > 120));
        assert!(b.transactions.iter().any(|t| t.payee.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))));
        assert!(b.transactions.iter().any(|t| t.splits.iter().any(|s| s.extra.contains_key("transferSource"))));
        assert!(b.transactions.iter().any(|t| t.splits.len() >= 12));
        assert_eq!(keystrokes().first().map(String::as_str), Some("M"));
        assert!(keystrokes().contains(&"Market Maple".to_string()));
    }

    #[test]
    fn the_workload_is_deterministic() {
        assert_eq!(serde_json::to_string(&small()).unwrap(), serde_json::to_string(&small()).unwrap());
    }
}
