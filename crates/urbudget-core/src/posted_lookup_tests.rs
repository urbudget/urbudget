//! Requests 35, 36: whether a schedule already posted an occurrence (`scheduled:{schedule}:{date}`)
//! is looked up in one set per read in `occurrences::read`, `loan_timeline::build` and the bank
//! import's schedule links (65a4f195). Before, each formatted the id and compared it with every
//! transaction, once per occurrence, installment or schedule. The test keeps that scan as the
//! oracle and checks every date each read asks about against it, on the shared search workload's
//! small budget with linked loan schedules, posted and unposted occurrences, and ids that nearly
//! match. The ignored timing run reads the full workload. Synthetic data only.
use crate::calendar::CalculationContext;
use crate::domain::*;
use crate::loan_timeline::Status;
use crate::occurrences::{Key, Source};
use crate::test_support::search_workload;
use crate::{bank_import, loan_records, loan_timeline, occurrences, schedules};
use serde_json::{json, Value};

const AS_OF: &str = search_workload::TODAY;
const THROUGH: &str = "2027-03-31";

/// The lookup as it was: an id formatted and compared with every transaction.
fn posted_by_scan(b: &Budget, schedule: &str, date: &str) -> bool {
    b.transactions.iter().any(|t| t.id == format!("scheduled:{}:{date}", schedule))
}

fn linked_schedule(loan: &str) -> String {
    format!("{loan}-transfer")
}

fn is_schedule(key: &Key, id: &str) -> bool {
    matches!(key, Key::Schedule { schedule_id, .. } if schedule_id == id)
}

/// The workload with each loan paid by a linked monthly schedule from cash, next due on
/// 18 October, and each `(schedule, id, date)` added as a copy of its schedule's template.
fn with_linked_schedules(mut b: Budget, posts: &[(String, String, String)]) -> Budget {
    let mut list = b.extra["schedules"].clone();
    let loans = b.extra.get_mut("loans").and_then(Value::as_array_mut).expect("the workload's loans");
    for (k, record) in loans.iter_mut().enumerate() {
        let loan = record["accountId"].as_str().unwrap().to_owned();
        let schedule = linked_schedule(&loan);
        record["payoffPlan"]["linkedScheduleId"] = json!(schedule);
        record["payoffPlan"]["firstScheduleDate"] = json!("2026-01-18");
        let amount = record["payoffPlan"]["acceptedMonthly"].as_i64().unwrap();
        let template = json!({"id": "template", "date": "2026-10-18", "accountId": "cash", "payee": format!("Loan {k}"), "memo": "",
            "amount": -amount, "status": "uncleared", "splits": [{"categoryId": record["categoryId"], "amount": -amount}],
            "transferAccountId": loan, "transferStatus": "uncleared"});
        list.as_array_mut().unwrap().push(json!({"id": schedule, "nextDate": "2026-10-18", "anchorDate": "2026-01-18",
            "frequency": "monthly", "paused": false, "transaction": template}));
    }
    b.extra.insert("schedules".into(), list);
    let templates = schedules::read(&b).unwrap();
    for (schedule, id, date) in posts {
        let mut t = templates.iter().find(|s| &s.id == schedule).unwrap_or_else(|| panic!("schedule {schedule}")).transaction.clone();
        (t.id, t.date) = (id.clone(), date.clone());
        b.transactions.push(t);
    }
    validate(&b).expect("a valid budget");
    assert_eq!(loan_records::inspect(&b), vec![], "the loans and their linked schedules read as valid");
    b
}

/// The small workload with occurrences posted (some on dates a schedule's walk still reaches, as
/// when another device posted them), one entered from a bank file, and ids that nearly match.
fn budget() -> Budget {
    let posted = [
        // Ordinary schedules: past dates (out of the arrears), a next date, later dates.
        ("schedule-1", "2025-03-02"), ("schedule-1", "2026-11-02"), ("schedule-1", "2027-01-02"),
        ("schedule-3", "2025-02-01"), ("schedule-3", "2026-12-19"),
        ("monthly-2", "2027-01-03"), ("monthly-2", "2027-03-03"),
        // Linked: paired installments, and a date past the timeline's installments.
        ("loan-0-transfer", "2026-03-18"), ("loan-0-transfer", "2026-11-18"), ("loan-0-transfer", "2027-02-18"),
        ("loan-1-transfer", "2026-12-18"),
    ].map(|(s, d)| (s.to_owned(), format!("scheduled:{s}:{d}"), d.to_owned()));
    // Near misses of dates the reads ask about: none of them is the occurrence.
    let near = [
        ("schedule-1", "scheduled:schedule-1:2025-04-02x", "2025-04-02"),
        ("schedule-1", "scheduled:schedule-1:2025-05-0", "2025-05-02"),
        ("schedule-1", "Scheduled:schedule-1:2025-06-02", "2025-06-02"),
        ("schedule-1", "scheduled:schedule-1:2025-07-02 ", "2025-07-02"),
        ("loan-0-transfer", "scheduled:loan-0-transfer:2026-04-18:again", "2026-04-18"),
        ("loan-0-transfer", "scheduled:loan-0-transfer-x:2026-05-18", "2026-05-18"),
        ("monthly-3", "scheduled:monthly-3:2027-01-04 ", "2027-01-04"),
    ].map(|(s, id, d)| (s.to_owned(), id.to_owned(), d.to_owned()));
    let mut b = with_linked_schedules(search_workload::small(), &[&posted[..], &near[..]].concat());
    // Entered from a bank file as monthly-4's next occurrence.
    let mut entered = schedules::read(&b).unwrap().into_iter().find(|s| s.id == "monthly-4").unwrap().transaction;
    (entered.id, entered.date) = ("bank-entered".into(), "2027-01-05".into());
    entered.extra.insert("scheduleId".into(), json!("monthly-4"));
    entered.extra.insert("scheduledDate".into(), json!("2027-01-05"));
    b.transactions.push(entered);
    validate(&b).expect("a valid budget");
    b
}

/// The dates a schedule's walk reaches through `THROUGH`.
fn walk(s: &schedules::Schedule) -> Vec<String> {
    let mut out = vec![];
    let mut due = s.next_date.clone();
    while let Some(date) = due.filter(|d| d.as_str() <= THROUGH) {
        due = schedules::next(&date, &s.anchor_date, &s.frequency).unwrap();
        out.push(date);
    }
    out
}

fn ctx() -> CalculationContext {
    CalculationContext::new(&AS_OF[..7], AS_OF).unwrap()
}

/// One row per open schedule of cash whose amount and transfer no other open schedule has, on
/// its next date.
fn import_rows(list: &[schedules::Schedule], linked: &[String]) -> Vec<(schedules::Schedule, bank_import::BankTransaction)> {
    let open: Vec<&schedules::Schedule> = list.iter()
        .filter(|s| !s.paused && !linked.contains(&s.id) && s.transaction.account_id == "cash" && s.next_date.is_some()).collect();
    let same = |a: &schedules::Schedule, b: &schedules::Schedule|
        (a.transaction.amount, &a.transaction.transfer_account_id) == (b.transaction.amount, &b.transaction.transfer_account_id);
    open.iter().filter(|s| open.iter().filter(|o| same(o, s)).count() == 1).map(|s| ((*s).clone(), bank_import::BankTransaction {
        fit: format!("row-{}", s.id), date: s.next_date.clone().unwrap(), payee: "STATEMENT".into(), memo: String::new(),
        amount: s.transaction.amount, transfer_account_id: s.transaction.transfer_account_id.clone(),
    })).collect()
}

#[test]
fn every_posted_lookup_reads_as_the_per_transaction_scan_did() {
    let b = budget();
    let list = schedules::read(&b).unwrap();
    let loans = ["loan-0", "loan-1"];
    let linked: Vec<String> = loans.iter().map(|l| linked_schedule(l)).collect();
    let mut seen = [[0usize; 2]; 3]; // [occurrences, timeline, import][not posted, posted]

    // occurrences::read: an ordinary schedule's occurrence is covered, and out of its arrears,
    // exactly when the scan finds its id.
    let o = occurrences::read(&b, &ctx(), THROUGH).unwrap();
    assert!(!o.incomplete, "{:?}", o.reasons);
    for s in list.iter().filter(|s| !s.paused && !linked.contains(&s.id)) {
        let dates = walk(s);
        let items: Vec<(String, bool, i64)> = o.items.iter().filter(|i| is_schedule(&i.key, &s.id))
            .map(|i| (i.due_date.clone(), i.status == Status::Covered, i.covered)).collect();
        let expected: Vec<(String, bool, i64)> = dates.iter().filter(|d| d.as_str() >= AS_OF).map(|d| {
            let posted = posted_by_scan(&b, &s.id, d);
            seen[0][posted as usize] += 1;
            (d.clone(), posted, if posted { s.transaction.amount.abs() } else { 0 })
        }).collect();
        assert_eq!(items, expected, "{}'s items", s.id);
        let missed: Vec<&str> = o.arrears.iter().filter(|a| a.schedule_id.as_deref() == Some(s.id.as_str()))
            .flat_map(|a| a.missed.iter().map(|m| m.due_date.as_str())).collect();
        let expected: Vec<&str> = dates.iter().filter(|d| d.as_str() < AS_OF).filter(|d| {
            let posted = posted_by_scan(&b, &s.id, d);
            seen[0][posted as usize] += 1;
            !posted
        }).map(String::as_str).collect();
        assert_eq!(missed, expected, "{}'s arrears", s.id);
    }
    // A linked schedule's dates past its loan's installments are read the same way.
    for i in o.items.iter().filter(|i| i.source == Source::Schedule && linked.iter().any(|l| is_schedule(&i.key, l))) {
        let Key::Schedule { schedule_id, due_date } = &i.key else { unreachable!() };
        let posted = posted_by_scan(&b, schedule_id, due_date);
        seen[0][posted as usize] += 1;
        assert_eq!((i.status == Status::Covered, i.covered > 0), (posted, posted), "{schedule_id} {due_date}");
    }

    // loan_timeline: each installment's linked occurrence is posted exactly when the scan finds
    // its id, and skipped when it isn't posted and the schedule has moved past it.
    for loan in loans {
        let schedule = list.iter().find(|s| s.id == linked_schedule(loan)).unwrap();
        let t = loan_timeline::for_loan(&b, loan, AS_OF).unwrap();
        assert!(t.installments.len() >= 12, "{loan}: {}", t.installments.len());
        for inst in &t.installments {
            let occ = inst.occurrence.as_ref().unwrap_or_else(|| panic!("{loan} {} has its occurrence", inst.due_date));
            let posted = posted_by_scan(&b, &schedule.id, &occ.scheduled_date);
            seen[1][posted as usize] += 1;
            let skipped = !posted && schedule.next_date.as_deref().is_none_or(|next| occ.scheduled_date.as_str() < next);
            assert_eq!((occ.posted, occ.skipped), (posted, skipped), "{loan} {}", occ.scheduled_date);
        }
    }

    // The bank import offers a schedule's next occurrence only when neither the scan nor an
    // entry from a file says it is in.
    let rows = import_rows(&list, &linked);
    assert!(rows.len() >= 5, "{}", rows.len());
    let reviewed = bank_import::review(&b, "cash", rows.iter().map(|(_, r)| r.clone()).collect()).unwrap();
    for ((s, _), row) in rows.iter().zip(&reviewed) {
        let due = s.next_date.as_deref().unwrap();
        let entered = b.transactions.iter().any(|t| t.extra.get("scheduleId") == Some(&json!(s.id)) && t.extra.get("scheduledDate") == Some(&json!(due)));
        let posted = posted_by_scan(&b, &s.id, due);
        seen[2][posted as usize] += 1;
        assert_eq!(row.schedule_link.as_ref().map(|l| (l.schedule_id.as_str(), l.scheduled_date.as_str())),
            (!entered && !posted).then_some((s.id.as_str(), due)), "{}", s.id);
    }

    // Each read met both answers.
    for (read, [no, yes]) in ["occurrences", "timeline", "import"].iter().zip(seen) {
        assert!(no > 0 && yes > 0, "{read}: {no} not posted, {yes} posted");
    }
}

/// Times the three reads on the full search workload (50,611 transactions, 48 schedules, five
/// loans) with a linked schedule on each loan and some occurrences posted, and prints a digest
/// of what they return, so two builds can be compared for speed and for identical results:
///
/// ```text
/// cd crates && cargo test --release --locked -p urbudget-core --lib posted_lookup_tests::timing -- --ignored --nocapture
/// ```
///
/// `POSTED_TIMING_RUNS` (default 5) sets how many times each read runs; medians are printed.
#[test]
#[ignore = "a timing run on the 50,000-transaction workload"]
fn timing() {
    use sha2::{Digest, Sha256};
    use std::{hint::black_box, time::Instant};
    let runs: usize = std::env::var("POSTED_TIMING_RUNS").ok().and_then(|r| r.parse().ok()).unwrap_or(5);
    let started = Instant::now();
    let plain = search_workload::build();
    // The same workload as the search branch's report reads (its file's sha256 starts 6b267b9c).
    let file = serde_json::to_vec(&search_workload::document(&plain)).unwrap();
    println!("search workload: {} transactions, file sha256 {:x}", plain.transactions.len(), Sha256::digest(&file));
    // Posted: every eighth date of each schedule's walk, from its first or its second, so the
    // reads meet both answers.
    let mut posts = vec![];
    let linked_plain = with_linked_schedules(plain.clone(), &[]);
    for (j, s) in schedules::read(&linked_plain).unwrap().into_iter().enumerate() {
        for date in walk(&s).into_iter().skip(j % 2).step_by(8) {
            posts.push((s.id.clone(), format!("scheduled:{}:{date}", s.id), date));
        }
    }
    let b = with_linked_schedules(plain, &posts);
    let list = schedules::read(&b).unwrap();
    let linked: Vec<String> = list.iter().filter(|s| s.id.ends_with("-transfer")).map(|s| s.id.clone()).collect();
    let rows: Vec<bank_import::BankTransaction> = import_rows(&list, &linked).into_iter().map(|(_, r)| r).collect();
    println!("workload: {} transactions, {} schedules ({} linked), {} loans, {} posted, {} import rows, built in {:.1} s",
        b.transactions.len(), list.len(), linked.len(), loan_records::read_loans(&b).len(), posts.len(), rows.len(),
        started.elapsed().as_secs_f64());

    let median = |mut ms: Vec<f64>| { ms.sort_by(f64::total_cmp); ms[ms.len() / 2] };
    let time = |f: &mut dyn FnMut()| -> Vec<f64> {
        f(); // warm-up, untimed
        (0..runs).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).collect()
    };
    let occurrences_ms = time(&mut || { black_box(occurrences::read(&b, &ctx(), THROUGH).unwrap()); });
    let timeline_ms = time(&mut || { black_box(loan_timeline::for_loan(&b, "loan-0", AS_OF).unwrap()); });
    let import_ms = time(&mut || { black_box(bank_import::review(&b, "cash", rows.clone()).unwrap()); });

    // Everything the reads return (an arrears group's missed dates too), every loan's timeline.
    let mut digest = Sha256::new();
    digest.update(format!("{:?}", occurrences::read(&b, &ctx(), THROUGH).unwrap()));
    for loan in loan_records::read_loans(&b).iter().filter_map(|l| l.account_id.clone()) {
        digest.update(format!("{:?}", loan_timeline::for_loan(&b, &loan, AS_OF).unwrap()));
    }
    digest.update(serde_json::to_vec(&bank_import::review(&b, "cash", rows.clone()).unwrap()).unwrap());
    let fmt = |ms: &[f64]| ms.iter().map(|m| format!("{m:.1}")).collect::<Vec<_>>().join(" ");
    println!("occurrences::read through {THROUGH}: median {:.1} ms [{}]", median(occurrences_ms.clone()), fmt(&occurrences_ms));
    println!("loan_timeline::for_loan(loan-0): median {:.2} ms [{}]", median(timeline_ms.clone()), fmt(&timeline_ms));
    println!("bank_import::review(cash, {} rows): median {:.1} ms [{}]", rows.len(), median(import_ms.clone()), fmt(&import_ms));
    println!("results sha256 {:x}", digest.finalize());
}
