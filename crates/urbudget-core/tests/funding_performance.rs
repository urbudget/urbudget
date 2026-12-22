//! Synthetic timings for funding and Forecast on a 50,000-transaction budget with two planned
//! loans (one dedicated category, one shared by two loans) and a linked monthly schedule.
//! No user data. Run: cargo test --release -p urbudget-core --test funding_performance -- --ignored --nocapture
use chrono::{Months, NaiveDate};
use serde_json::json;
use std::{hint::black_box, time::Instant};
use urbudget_core::domain::*;
use urbudget_core::{engine, quick_assign, reports};

const AS_OF: &str = "2026-12";
const TODAY: &str = "2026-12-17";

fn transaction(id: String, date: String, account: &str, amount: i64, category: Option<String>, peer: Option<&str>) -> Transaction {
    Transaction {
        extra: Default::default(), id, date, account_id: account.into(), payee: "Shop".into(), memo: String::new(), amount,
        status: Cleared::Cleared,
        splits: vec![Split { extra: Default::default(), category_id: category, amount }],
        transfer_account_id: peer.map(String::from), transfer_status: peer.map(|_| Cleared::Cleared),
    }
}

fn fixture() -> Budget {
    let end = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let months = 60u32;
    let start = end.checked_sub_months(Months::new(months - 1)).unwrap();
    let mut b = Budget::default();
    b.name = "Synthetic".into();
    b.currency = "USD".into();
    b.extra.insert("calculationAsOfMonth".into(), json!(AS_OF));
    for (id, kind, opening) in [
        ("cash", AccountKind::Cash, 50_000_000),
        ("savings", AccountKind::Cash, 20_000_000),
        ("car", AccountKind::Tracking, -1_200_000),
        ("boat", AccountKind::Tracking, -600_000),
        ("van", AccountKind::Tracking, -900_000),
    ] {
        b.accounts.push(Account { extra: Default::default(), id: id.into(), name: id.into(), kind, opening_balance: opening, archived: false });
    }
    for n in 0..80 {
        b.categories.push(Category { extra: Default::default(), id: format!("c{n}"), name: format!("Category {n}"),
            group: format!("Group {}", n / 10), target: 10_000 });
    }
    for (id, goal) in [("auto", json!(["car"])), ("toys", json!(["boat", "van"]))] {
        let mut c = Category { extra: Default::default(), id: id.into(), name: id.into(), group: "Loans".into(), target: 0 };
        c.extra.insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": goal}));
        b.categories.push(c);
    }
    let plan = |due: u32, accepted: i64, schedule: Option<&str>| {
        let mut p = json!({"version": 1, "effectiveMonth": "2026-01", "firstDueDate": format!("2026-01-{due:02}"), "dueDay": due,
            "mode": "monthly", "acceptedMonthly": accepted, "fundFromCategory": true, "sourceAccountId": "cash"});
        if let Some(id) = schedule {
            p["linkedScheduleId"] = json!(id);
            p["firstScheduleDate"] = json!(format!("2026-01-{due:02}"));
        }
        p
    };
    b.extra.insert("loans".into(), json!([
        {"accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 35000, "monthlyFees": 0,
         "rateHistory": [], "payoffPlan": plan(20, 45000, Some("car-transfer"))},
        {"accountId": "boat", "categoryId": "toys", "annualRateBasisPoints": 500, "monthlyPayment": 20000, "monthlyFees": 0,
         "rateHistory": [], "payoffPlan": plan(10, 20000, None)},
        {"accountId": "van", "categoryId": "toys", "annualRateBasisPoints": 700, "monthlyPayment": 30000, "monthlyFees": 0,
         "rateHistory": [], "payoffPlan": plan(25, 35000, None)},
    ]));
    let template = transaction("template".into(), "2026-12-20".into(), "cash", -45000, Some("auto".into()), Some("car"));
    b.extra.insert("schedules".into(), json!([{
        "id": "car-transfer", "nextDate": "2026-12-20", "anchorDate": "2026-01-20", "frequency": "monthly", "paused": false,
        "transaction": template,
    }]));
    let month = |n: u32| start.checked_add_months(Months::new(n)).unwrap();
    let mut count = 0usize;
    for m in 0..months {
        let first = month(m);
        let key = first.format("%Y-%m").to_string();
        b.transactions.push(transaction(format!("pay{m}"), format!("{key}-01"), "cash", 900_000, None, None));
        for (n, c) in b.categories.iter().filter(|c| c.target > 0).enumerate() {
            b.assignments.push(Assignment { extra: Default::default(), month: key.clone(), category_id: c.id.clone(), amount: 10_000 + n as i64 });
        }
        for (id, amount) in [("auto", 45000), ("toys", 55000)] {
            b.assignments.push(Assignment { extra: Default::default(), month: key.clone(), category_id: id.into(), amount });
        }
    }
    // Loan payments through November 2026, the car's as its linked schedule's entered occurrences.
    for m in 0..months {
        let key = month(m).format("%Y-%m").to_string();
        if key.as_str() < "2026-01" || key.as_str() >= AS_OF { continue; }
        let mut car = transaction(format!("scheduled:car-transfer:{key}-20"), format!("{key}-20"), "cash", -45000, Some("auto".into()), Some("car"));
        car.extra.insert("scheduleId".into(), json!("car-transfer"));
        car.extra.insert("scheduledDate".into(), json!(format!("{key}-20")));
        b.transactions.push(car);
        b.transactions.push(transaction(format!("boat{m}"), format!("{key}-10"), "cash", -20000, Some("toys".into()), Some("boat")));
        b.transactions.push(transaction(format!("van{m}"), format!("{key}-25"), "cash", -35000, Some("toys".into()), Some("van")));
    }
    while b.transactions.len() < 50_000 {
        let m = (count as u32) % months;
        let day = 2 + (count % 26);
        let date = format!("{}-{day:02}", month(m).format("%Y-%m"));
        b.transactions.push(transaction(format!("t{count}"), date, if count % 5 == 0 { "savings" } else { "cash" },
            -(500 + (count as i64 % 4000)), Some(format!("c{}", count % 80)), None));
        count += 1;
    }
    b
}

fn measure<T>(operation: &str, mut run: impl FnMut() -> T) {
    black_box(run());
    let mut elapsed = vec![];
    for _ in 0..5 {
        let start = Instant::now();
        black_box(run());
        elapsed.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    elapsed.sort_by(f64::total_cmp);
    println!("funding-50k/{operation}: median {:.2} ms (min {:.2}, max {:.2})", elapsed[2], elapsed[0], elapsed[4]);
}

#[test]
#[ignore = "synthetic timing; run explicitly with --ignored --nocapture"]
fn funding_and_forecast_timings_on_fifty_thousand_transactions() {
    let b = fixture();
    validate(&b).unwrap();
    println!("fixture: {} transactions, {} categories, {} assignments", b.transactions.len(), b.categories.len(), b.assignments.len());
    measure("calculate selected month", || engine::calculate_at(&b, AS_OF, AS_OF).unwrap());
    measure("calculate next month", || engine::calculate_at(&b, "2027-01", AS_OF).unwrap());
    measure("calculate history", || engine::calculate_history(&b, AS_OF).unwrap());
    measure("forecast 6 months", || reports::forecast(&b, TODAY, "2027-06-17").unwrap());
    measure("forecast 12 months", || reports::forecast(&b, TODAY, "2027-12-17").unwrap());
    let all: Vec<String> = b.categories.iter().map(|c| c.id.clone()).collect();
    measure("quick assign limited preview", || quick_assign::underfunded_preview(&b, AS_OF, &all, true, Some(AS_OF)).unwrap());
    // The Budget calendar's default period and its longest (plan.rs, Requests 72 and 73).
    measure("plan 3 back, 12 ahead", || urbudget_core::plan::plan(&b, TODAY, "2026-09", "2027-12").unwrap());
    measure("plan 36 ahead", || urbudget_core::plan::plan(&b, TODAY, "2026-12", "2029-11").unwrap());
}
