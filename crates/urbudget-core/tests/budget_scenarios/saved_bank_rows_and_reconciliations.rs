//! Bank rows, reconciliations, fresh starts and payment retries through the actual save commands,
//! reopening the SQLite file after changes.
use super::*;
use urbudget_core::{
    accounts,
    bank_import::{self, BankTransaction, Choice, Row},
    bank_statement::{self, DateOrder},
    fresh_start,
    store::Store,
    sync_merge::{merge, merge_reviewed, ReviewedChoice},
};
// Persist each change by the same command API used by the store and reopen the result.
fn saved(b: &Budget, method: &str, params: Value) -> Result<Budget, String> {
    use urbudget_core::{commands::Step, store::Store};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("budget.db");
    let mut store = Store::open(&path).unwrap();
    let token = store.status().unwrap().token;
    let saved = store.save(b, &token).unwrap();
    let _ = store
        .edit_steps(
            &saved.token,
            vec![Step::Command {
                method: method.to_string(),
                params,
            }],
            M,
            Some(M),
         None)
        .map_err(|e| e.to_string())?;
    drop(store);
    let mut result = Store::open(&path).unwrap().load().unwrap().budget;
    result.extra.insert("calculationAsOfMonth".into(), json!(M));
    Ok(result)
}
fn bank(b: &Budget, rows: Vec<urbudget_core::bank_import::Choice>) -> Budget {
    let choices = rows
        .iter()
        .map(|r| json!({"row":r.row,"action":r.action,"matchId":r.match_id}))
        .collect::<Vec<Value>>();
    saved(
        b,
        "bankApply",
        json!({"accountId":"cash","choices":choices}),
    )
    .unwrap()
}
fn entry(id: &str, date: &str, amt: i64) -> BankTransaction {
    BankTransaction {
        fit: id.into(),
        date: date.into(),
        payee: "Shop".into(),
        memo: String::new(),
        amount: amt,
        transfer_account_id: None,
    }
}
fn import_one(b: &Budget) -> Budget {
    let rows = bank_import::review(b, "cash", vec![entry("p123", "2027-01-10", -10000)]).unwrap();
    let r = rows.into_iter().next().unwrap();
    let matched = r.suggested_match_id.clone();
    let action = if matched.is_some() { "match" } else { "new" };
    assert_eq!(json!(r)["suggestedAction"], action);
    bank(
        &b,
        vec![Choice {
            row: r,
            action: action.into(),
            match_id: matched,
        }],
    )
}
fn adjust(b: Budget, id: &str) -> Budget {
    saved(
        &b,
        "reconcile",
        json!({"accountId":"cash","date":"2027-01-12","adjustmentId":id,"balance":90000}),
    )
    .unwrap()
}
fn template(transfer: bool, reverse: bool) -> Budget {
    let mut b = base(0, Value::Null);
    extra(&mut b, "travel", 0, Value::Null);
    b.accounts.push(serde_json::from_value(json!({"id":"savings","name":"Savings","openingBalance":0,"kind":"cash","archived":false})).unwrap());
    txn(&mut b, "2027-01-10", "cash", -10000, "food");
    let part = if transfer {
        json!({"transferAccountId":"savings","transferStatus":"uncleared","amount":-8000})
    } else {
        json!({"categoryId":"travel","amount":-8000})
    };
    b.transactions[0].splits =
        serde_json::from_value(json!([{"categoryId":"food","amount":-2000},part])).unwrap();
    if reverse {
        b.transactions[0].splits.reverse();
    }
    sched(&mut b, "shared", "monthly");
    b
}
fn apply(b: Budget, posted: bool) -> Budget {
    let doc = "Date,Payee,Amount,Transaction ID\n2027-01-10,Shop,-100.00,pay10\n";
    let s = bank_statement::start(&b, "cash", doc, "test", "budget", None).unwrap();
    let mut review = bank_statement::preview_statement(&b, "cash", doc, &s)
        .unwrap()
        .review;
    let item = review.items.remove(0);
    let candidates = &review.candidate_sets[item.candidate_set].candidates;
    let row = item.row;
    let (action, matched) = if posted {
        let t = b.transactions[0].id.clone();
        assert!(candidates.contains(&t));
        ("match", Some(t))
    } else {
        assert!(row.schedule_link.is_some());
        ("schedule", None)
    };
    bank(
        &b,
        vec![Choice {
            row,
            action: action.into(),
            match_id: matched,
        }],
    )
}
fn path(transfer: bool, reverse: bool, posted: bool) -> Budget {
    let mut b = template(transfer, reverse);
    if posted {
        assert_eq!(
            schedules::apply(&mut b, "2027-01-10", None, None, false).unwrap(),
            1
        );
    }
    let mut r = apply(b, posted);
    assert_eq!(
        schedules::apply(&mut r, "2027-01-31", None, None, false).unwrap(),
        0
    );
    re(&r)
}
fn review(b: &Budget, lines: &str) -> Vec<Row> {
    let doc = format!("Date,Payee,Amount,Transaction ID\n{lines}");
    let mut s = bank_statement::start(b, "cash", &doc, "session", "audit", None).unwrap();
    s.structure.date_order = DateOrder {
        order: "ymd".into(),
        confirmed: true,
    };
    let p = bank_statement::preview_statement(b, "cash", &doc, &s).unwrap();
    p.review.items.into_iter().map(|v| v.row).collect()
}
fn import(b: Budget, rows: Vec<Row>) -> Budget {
    bank(
        &b,
        rows.into_iter()
            .map(|row| Choice {
                row,
                action: "new".into(),
                match_id: None,
            })
            .collect(),
    )
}
const X: &str = "2027-01-10,Cafe,-10.00,1001\n";
const Y: &str = "2027-01-22,Groceries,-90.00,1001\n";
const Z: &str = "2027-01-23,Fuel,-30.00,1001:2\n";
fn balance(b: &Budget) -> (i64, i64) {
    let s = summary(b, M);
    (s.accounts[0].balance, s.accounts[0].cleared)
}

#[test]
fn linking_a_bank_row_must_preserve_the_scheduled_savings_transfer() {
    let result = |post_first| {
        let b = path(true, false, post_first);
        let s = summary(&b, M);
        (
            s.accounts[1].balance,
            s.net_worth,
            s.categories[0].activity,
            b.transactions[0].splits.len(),
        )
    };
    assert_eq!(result(true), (8000, 98000, -2000, 2));
    assert_eq!(result(false), result(true));
}

/// For each order and entry point: how many things the person is asked or told (questions plus
/// notes), and the cash that results. A merge may keep both sides' entries, but never silently.
fn merged(b: &Budget, l: &Budget, r: &Budget) -> Vec<(usize, i64)> {
    let mut out = vec![];
    for (a, z) in [(l, r), (r, l)] {
        for m in [
            merge(Some(b), a, z, &Default::default()).unwrap(),
            merge_reviewed(Some(b), a, z, &Default::default()).unwrap(),
        ] {
            out.push((m.conflicts.len() + m.notes.len(), balance(&re(&m.budget)).0));
        }
    }
    out
}
fn consensus(b: &Budget, l: &Budget, r: &Budget) {
    assert_eq!(balance(l).0, 90000);
    assert_eq!(balance(r).0, 90000);
    let obs = merged(b, l, r);
    assert!(
        obs.iter()
            .all(|&(told, cash)| told > 0 || cash == 90000),
        "Expected a question, a note or 90000 cents. Got (told, cash) {obs:?}"
    );
}

#[test]
fn one_bank_identity_is_counted_once_or_reviewed() {
    let b = base(0, Value::Null);
    let mut manual = b.clone();
    txn(&mut manual, "2027-01-10", "cash", -10000, "food");
    let l = import_one(&manual);
    let r = import_one(&b);
    assert_eq!(
        l.transactions[0].extra["bankImportIds"],
        r.transactions[0].extra["bankImportIds"]
    );
    consensus(&b, &l, &r);
}
#[test]
fn two_reconciliations_to_same_balance_must_not_stack_silently() {
    let b = base(0, Value::Null);
    consensus(
        &b,
        &adjust(b.clone(), "device-a"),
        &adjust(b.clone(), "device-b"),
    );
}
#[test]
fn reconciliation_on_just_one_side_control() {
    let b = base(0, Value::Null);
    let l = adjust(b.clone(), "device-a");
    assert_eq!(merged(&b, &l, &b), vec![(0, 90000); 4]);
}
fn post(b: &Budget, through: &str) -> Budget {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scratch.db");
    let mut store = Store::open(&path).unwrap();
    let token = store.status().unwrap().token;
    let saved = store.save(b, &token).unwrap();
    store.run_schedules(&saved.token, through).unwrap();
    drop(store);
    Store::open(&path).unwrap().load().unwrap().budget
}

fn capitalized(advanced: bool) -> (i64, i64) {
    let mut b = base(0, Value::Null);
    txn(&mut b, "2027-01-30", "cash", -10000, "food");
    sched(&mut b, "rent", "monthly");
    let s = schedules::read(&b).unwrap().pop().unwrap();
    let mut t = schedules::occurrence(&s, "2027-01-30", "2027-01-27");
    t.status = domain::Cleared::Cleared;
    t.extra.insert("approved".into(), json!(true));
    b.transactions.push(t);
    if advanced {
        b.extra["schedules"][0]["nextDate"] = json!("2027-02-28");
    }
    let fresh = fresh_start::create(&b, "New", "2027-01-28").unwrap();
    assert_eq!(balance(&b), balance(&fresh));
    (
        balance(&post(&b, "2027-01-31")).0,
        balance(&post(&fresh, "2027-01-31")).0,
    )
}
#[test]
fn fresh_start_preserves_already_posted_schedule_evidence() {
    assert_eq!(capitalized(false), (90000, 90000));
}
#[test]
fn advanced_schedule_control() {
    assert_eq!(capitalized(true), (90000, 90000));
}

fn pay(b: &Budget, through: &str, revision: &str) -> Budget {
    let p = json!({"id":"pay-one","cardId":"cc","fromId":"cash","date":"2027-01-11","through":through,"amount":10000,"revision":revision});
    saved(b, "cardPayment", p).unwrap()
}
fn payment() -> (Budget, String) {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    let preview = accounts::card_payment_preview(&b, "cc", Some("cash"), Some(M)).unwrap();
    let pending = pay(&b, "2027-01-10", &preview.revision);
    (pending, preview.revision)
}
#[test]
fn retry_while_pending_control() {
    let (b, revision) = payment();
    let r = pay(&b, "2027-01-10", &revision);
    assert_eq!(
        (schedules::read(&r).unwrap().len(), r.transactions.len()),
        (1, 0)
    );
}
#[test]
fn retry_on_due_date_should_recognize_payment_already_posted() {
    let (b, revision) = payment();
    let posted = post(&b, "2027-01-11");
    assert_eq!(balance(&posted).0, 90000);
    let replay = pay(&posted, "2027-01-11", &revision);
    assert_eq!(
        (
            balance(&replay).0,
            summary(&replay, M).accounts[1].balance,
            replay.transactions.len()
        ),
        (90000, 0, 1)
    );
}

fn statement(ids: [&str; 3]) -> (usize, i64) {
    let b = base(0, Value::Null);
    let data = format!(
        "2027-01-10,Cafe,-10.00,{}\n2027-01-22,Groceries,-90.00,{}\n2027-01-23,Fuel,-30.00,{}\n",
        ids[0], ids[1], ids[2]
    );
    let rows = review(&b, &data);
    assert_eq!(rows.len(), 3);
    assert!(rows
        .iter()
        .all(|r| !r.duplicate && r.suggested_action == "new"));
    let after = import(b, rows);
    (after.transactions.len(), balance(&after).0)
}
#[test]
fn three_rows_offered_as_new_must_not_save_only_two() {
    assert_eq!(statement(["1001", "1001", "1001:2"]), (3, 87000));
}
#[test]
fn distinct_statement_id_control() {
    assert_eq!(statement(["1001", "1002", "1003"]), (3, 87000));
}

#[test]
fn linked_splits_keep_their_categories_and_transfer_legs_in_both_orders() {
    for transfer in [false, true] {
        for reverse in [false, true] {
            let linked = path(transfer, reverse, false);
            let posted = path(transfer, reverse, true);
            assert_eq!(linked.transactions[0].splits, posted.transactions[0].splits);
            assert_eq!(balance(&linked), balance(&posted));
            assert_eq!(
                schedules::read(&linked).unwrap()[0].next_date.as_deref(),
                Some("2027-02-10")
            );
        }
    }
}

fn resolve_both(b: &Budget, l: &Budget, r: &Budget) {
    for (a, z) in [(l, r), (r, l)] {
        let pending = merge_reviewed(Some(b), a, z, &Default::default()).unwrap();
        assert_eq!(pending.conflicts.len(), 1);
        let c = &pending.conflicts[0];
        for side in ["local", "cloud"] {
            let choice = ReviewedChoice {
                side: side.into(),
                fingerprint: c.fingerprint.clone(),
            };
            let result = merge_reviewed(Some(b), a, z, &[(c.key.clone(), choice)].into()).unwrap();
            assert!(result.conflicts.is_empty());
            assert_eq!(balance(&re(&result.budget)), (90000, 90000));
        }
    }
}

#[test]
fn resolving_a_bank_conflict_keeps_unrelated_edits_and_requires_a_current_decision() {
    let b = base(0, Value::Null);
    let mut manual = b.clone();
    txn(&mut manual, "2027-01-10", "cash", -10000, "food");
    let l = import_one(&manual);
    let mut r = import_one(&b);
    r.name = "Other device".into();
    resolve_both(&b, &l, &r);
    let pending = merge_reviewed(Some(&b), &l, &r, &Default::default()).unwrap();
    assert_eq!(pending.budget.name, "Other device");
    let c = &pending.conflicts[0];
    let choice = ReviewedChoice {
        side: "cloud".into(),
        fingerprint: c.fingerprint.clone(),
    };
    r.transactions[0].memo = "changed".into();
    let changed = merge_reviewed(Some(&b), &l, &r, &[(c.key.clone(), choice)].into()).unwrap();
    assert_eq!(changed.conflicts.len(), 1);
}

/// Both devices' entries are kept, as a local edit would keep them, and the person is told that
/// what was reconciled changed: no whole-budget choice.
fn noted(b: &Budget, l: &Budget, r: &Budget, cash: i64) {
    assert_eq!(merged(b, l, r), vec![(1, cash); 4]);
    let m = merge_reviewed(Some(b), l, r, &Default::default()).unwrap();
    assert!(m.conflicts.is_empty() && m.notes[0].contains("reconciled"), "{:?}", m.notes);
}

#[test]
fn a_generated_adjustment_is_reviewed_while_an_unidentified_legacy_row_is_preserved() {
    let b = base(0, Value::Null);
    let l = adjust(b.clone(), "adjust-a");
    let duplicate = adjust(b.clone(), "adjust-b");
    let mut actual = b.clone();
    txn(&mut actual, "2027-01-10", "cash", -10000, "food");
    let actual = adjust(actual, "unused");
    for peer in [&duplicate, &actual] {
        let review = merge_reviewed(Some(&b), &l, peer, &Default::default()).unwrap();
        assert_eq!(review.conflicts.len(), 1);
        assert_eq!(review.conflicts[0].about["adjustment"], true);
        assert_eq!(merged(&b, &l, peer), vec![(1, 80000); 4]);
    }
    let mut legacy = l.clone();
    legacy.transactions[0].extra.remove("reconciliation");
    noted(&b, &legacy, &actual, 80000);
    let mut later = b.clone();
    txn(&mut later, "2027-01-13", "cash", -10000, "food");
    assert_eq!(merged(&b, &l, &later), vec![(0, 80000); 4]);
}

#[test]
fn matching_amounts_alone_do_not_make_a_duplicate() {
    let b = base(0, Value::Null);
    let one = import(b.clone(), review(&b, X));
    let other = import(b.clone(), review(&b, &X.replace("1001", "1002")));
    assert_eq!(merged(&b, &one, &other), vec![(0, 98000); 4]);
}

#[test]
fn reused_ids_are_reviewed_and_reimports_are_stable_in_both_orders() {
    let b = base(0, Value::Null);
    let first = import(b.clone(), review(&b, X));
    let reused = review(&first, Y);
    assert!(!reused[0].duplicate && reused[0].possible_duplicate);
    assert_eq!(reused[0].suggested_action, "review");
    let both = import(first, reused);
    for lines in [format!("{X}{Y}"), format!("{Y}{X}")] {
        let rows = review(&both, &lines);
        assert!(rows.iter().all(|r| r.duplicate));
        assert_eq!(balance(&import(both.clone(), rows)).0, 90000);
    }
    let all = import(b.clone(), review(&b, &format!("{X}{Y}{Z}")));
    assert!(review(&all, &format!("{Z}{Y}{X}"))
        .iter()
        .all(|r| r.duplicate));
}

#[test]
fn retry_cannot_replace_a_different_card_payment() {
    let (b, revision) = payment();
    let p = json!({"id":"pay-one","cardId":"cc","fromId":"cash","date":"2027-01-11","through":"2027-01-11","amount":12000,"revision":revision});
    assert!(saved(&b, "cardPayment", p.clone()).is_err());
    let mut entered = post(&b, "2027-01-11");
    assert!(saved(&entered, "cardPayment", p).is_err());
    entered.transactions[0].status = domain::Cleared::Reconciled;
    let retried = pay(&entered, "2027-01-11", &revision);
    assert_eq!(retried.transactions, entered.transactions);
}

#[test]
fn fresh_start_preserves_a_gap_before_a_later_settled_occurrence() {
    let mut b = base(0, Value::Null);
    txn(&mut b, "2027-01-30", "cash", -10000, "food");
    sched(&mut b, "rent", "monthly");
    let s = schedules::read(&b).unwrap().pop().unwrap();
    let mut paid = schedules::occurrence(&s, "2027-02-28", "2027-01-27");
    paid.status = domain::Cleared::Cleared;
    paid.extra.insert("approved".into(), json!(true));
    b.transactions.push(paid);
    let fresh = fresh_start::create(&b, "One", "2027-01-28").unwrap();
    let again = fresh_start::create(&re(&fresh), "Two", "2027-01-29").unwrap();
    let forecast = reports::forecast(&again, "2027-01-29", "2027-02-28").unwrap();
    assert_eq!(forecast.closing_balances["cash"], 80000);
    assert_eq!(balance(&post(&again, "2027-02-28")).0, 80000);
}

#[test]
fn desktop_and_native_fresh_starts_retire_a_paid_one_time_schedule() {
    let mut b = base(0, Value::Null);
    txn(&mut b, "2027-01-30", "cash", -10000, "food");
    sched(&mut b, "rent", "never");
    let s = schedules::read(&b).unwrap().pop().unwrap();
    let mut paid = schedules::occurrence(&s, "2027-01-30", "2027-01-27");
    paid.status = domain::Cleared::Cleared;
    paid.extra.insert("approved".into(), json!(true));
    b.transactions.push(paid);
    let native = fresh_start::create(&b, "New", "2027-01-28").unwrap();
    let mut snapshot = native.clone();
    snapshot
        .extra
        .insert("schedules".into(), b.extra["schedules"].clone());
    let desktop = fresh_start::prepare(snapshot, &b).unwrap();
    for result in [native, desktop] {
        assert!(schedules::read(&result).unwrap().is_empty());
        assert_eq!(balance(&post(&result, "2027-01-31")).0, 90000);
    }
}

#[test]
fn explicit_manual_copies_and_shared_receipt_groups_are_not_bank_conflicts() {
    let b = base(0, Value::Null);
    let mut left = b.clone();
    txn(&mut left, "2027-01-10", "cash", -1000, "food");
    let mut right = left.clone();
    for (side, id) in [(&mut left, "one"), (&mut right, "two")] {
        let t = &mut side.transactions[0];
        t.id = format!("bank:{id}");
        t.extra
            .insert("bankImportIds".into(), json!([t.id, "shared-group"]));
        t.extra
            .insert("bankImportMatches".into(), json!({"cash":t.id}));
    }
    assert_eq!(merged(&b, &left, &right), vec![(0, 98000); 4]);
    right.transactions[0].id = "bank:manual:explicitly-duplicated".into();
    right.transactions[0].extra = left.transactions[0].extra.clone();
    assert_eq!(merged(&b, &left, &right), vec![(0, 98000); 4]);
}

#[path = "statements_paydays_and_projections.rs"]
mod statements_paydays_and_projections;
#[path = "synced_forecasts_and_loans.rs"]
mod synced_forecasts_and_loans;
