//! Two devices' edits merged (`sync_merge::merge` and `merge_reviewed`): what merges without a
//! question, what is kept with a note, what a review's answers must cover across revisions, and
//! what a reconciliation asks to approve. Synthetic budgets in cents, as January 2027.
mod common;

use common::january::*;
use serde_json::json;
use urbudget_core::{
    domain::{self, Budget},
    engine, quick_assign,
    sync_merge::merge,
    sync_merge::{merge_reviewed, ReviewedChoice},
    workflows,
};

fn approve_from_preview(b: &Budget, month: &str, c: &str) -> Budget {
    let ids = vec![c.to_string()];
    let q = quick_assign::underfunded_preview(b, month, &ids, true, None).unwrap();
    assert!(q.future_shortfalls.is_empty());
    assert!(q.unassigned_after >= 0);
    let mut action = json!({"type":"autoAssign","mode":"underfunded","month":month,"categories":ids,"limitToAvailable":true,
 "expectedChanges":q.changes,"expectedUnassignedAfter":q.unassigned_after,"expectedAsOfMonth":q.as_of_month,
 "expectedFunding":{"capacity":q.capacity,"futureReadyToAssign":q.future_ready_to_assign,"futureShortfalls":q.future_shortfalls}});
    if let Some(day) = q.as_of_date {
        action["expectedAsOfDate"] = json!(day);
    }
    let mut v = workflows::apply(b.clone(), &action).unwrap();
    v.extra
        .insert("calculationAsOfMonth".into(), json!(q.as_of_month));
    v
}
/// A combined shortfall is kept with a note, as a local edit that overspends is: both devices'
/// changes survive, field by field.
fn check_kept(b: &Budget, a: &Budget, z: &Budget) {
    for (x, y) in [(a, z), (z, a)] {
        let result = merge_reviewed(Some(b), x, y, &Default::default()).unwrap();
        assert!(result.conflicts.is_empty());
        assert_eq!(result.notes.len(), 1, "{:?}", result.notes);
        assert_eq!(ready(&result.budget), -20000);
        assert_eq!(result.budget.accounts, a.accounts);
        assert_eq!(result.budget.categories, z.categories);
        assert_eq!(result.budget.assignments, a.assignments);
        for t in &result.budget.transactions {
            let wanted = [a, z]
                .iter()
                .find_map(|v| v.transactions.iter().find(|x| x.id == t.id && !b.transactions.contains(x)))
                .unwrap();
            assert_eq!(t, wanted);
        }
        assert_eq!(result.budget.transactions.len(), b.transactions.len());
    }
}
#[test]
fn old_version_answer() {
    // Reproduce a structural conflict like the existing feature test that
    // changes the payment category ID on both sides. Neither input is malformed.
    let mut b = cash();
    card(&mut b);
    let (mut l, mut r) = (b.clone(), b.clone());
    l.categories[1].id = "local-pay".into();
    r.categories[1].id = "remote-pay".into();
    for p in [&l, &r] {
        domain::validate(p).unwrap();
    }
    let m = merge(Some(&b), &l, &r, &Default::default()).unwrap();
    let k = &m.conflicts[0];
    assert_eq!(k.key, "budget/validation");
    let old = [(k.key.clone(), "local".to_owned())].into_iter().collect();
    let v2 = [(
        k.key.clone(),
        ReviewedChoice {
            fingerprint: k.fingerprint.clone(),
            side: "local".into(),
        },
    )]
    .into_iter()
    .collect();
    row(&mut r, "newPay", "2027-01-08", 35000);
    let newer = merge(Some(&b), &l, &r, &Default::default()).unwrap();
    assert_ne!(newer.conflicts[0].fingerprint, k.fingerprint);
    let result = merge(Some(&b), &l, &r, &old).unwrap();
    let safe = merge_reviewed(Some(&b), &l, &r, &v2).unwrap();
    for pending in [result, safe] {
        assert_eq!(pending.conflicts.len(), 1);
        assert_eq!(
            pending.conflicts[0].fingerprint,
            newer.conflicts[0].fingerprint
        );
    }
}
#[test]
fn a_second_stage_whole_choice_requires_the_answers_that_reached_it() {
    use urbudget_core::sync_merge::ReviewedChoices;
    let mut base = cash();
    card(&mut base);
    let mut l = base.clone();
    let mut r = base.clone();
    l.accounts[0].name = "Wallet".to_owned();
    r.accounts[0].name = "Cash".to_owned();
    l.categories[1].id = "left-payment".into();
    r.categories[1].id = "right-payment".into();
    let mut answers = ReviewedChoices::new();
    let run = |answers: &ReviewedChoices| merge_reviewed(Some(&base), &l, &r, answers).unwrap();
    let first = run(&answers);
    let field = first
        .conflicts
        .iter()
        .find(|d| d.key == "account/cash/name")
        .unwrap();
    answers.insert(
        field.key.clone(),
        ReviewedChoice {
            fingerprint: field.fingerprint.clone(),
            side: "cloud".into(),
        },
    );
    let next = run(&answers);
    let whole = next
        .conflicts
        .iter()
        .find(|d| d.key == "budget/validation")
        .unwrap();
    assert!(next.conflicts.iter().any(|d| d.key == field.key));
    answers.insert(
        whole.key.clone(),
        ReviewedChoice {
            fingerprint: whole.fingerprint.clone(),
            side: "local".into(),
        },
    );
    let selected = run(&answers);
    assert!(selected.conflicts.is_empty());
    assert_eq!(selected.budget, l);
    answers.remove(&field.key);
    assert_eq!(run(&answers).conflicts[0].key, field.key);
}
#[test]
fn intervening_approval() {
    // February loses cash to January overspending. March receives new income.
    // Keep every approval receipt and move the same device histories across the boundary.
    let j = "2027-01";
    let f = "2027-02";
    let m = "2027-03";
    let mut b = cash();
    cat(&mut b, "first", 10000);
    cat(&mut b, "housing", 30000);
    cat(&mut b, "later", 30000);
    row(&mut b, "unplanned", "2027-01-05", -50000);
    row(&mut b, "pay", "2027-03-01", 100000);
    let mut l = approve_from_preview(&b, j, "first");
    when(&mut l, f);
    when(&mut b, f);
    let mut l = approve_from_preview(&l, f, "housing");
    let mut r = approve_from_preview(&b, m, "later");
    assert_eq!(l.extra["moneyMoves"][0]["approval"]["asOfMonth"], j);
    assert_eq!(l.extra["moneyMoves"][1]["approval"]["asOfMonth"], f);
    assert_eq!(r.extra["moneyMoves"][0]["approval"]["asOfMonth"], f);
    for v in [&mut l, &mut r, &mut b] {
        when(v, m);
        domain::validate(v).unwrap();
    }
    for (a, z) in [(&l, &r), (&r, &l)] {
        let out = merge_reviewed(Some(&b), a, z, &Default::default()).unwrap();
        // Both plans are kept, with a note that February is short.
        assert!(out.conflicts.is_empty());
        assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
        let mut combined = a.clone();
        combined.assignments.extend(z.assignments.clone());
        for (date, expected) in [(j, 30000), (f, -20000), (m, 80000)] {
            let sums = engine::calculate_at(&combined, date, date).unwrap();
            assert_eq!(sums.future_ready_to_assign, expected);
        }
    }
    for v in [&mut l, &mut r, &mut b] {
        when(v, f);
    }
    let out = merge_reviewed(Some(&b), &l, &r, &Default::default()).unwrap();
    assert!(out.conflicts.is_empty() && !out.notes.is_empty());
    for v in [&mut l, &mut r, &mut b] {
        when(v, m);
    }
    let out = merge_reviewed(Some(&b), &l, &r, &Default::default()).unwrap();
    assert!(out.conflicts.is_empty() && !out.notes.is_empty());
}
#[test]
fn clearing_in_another_account_needs_no_approval() {
    // A reconciliation confirms its own account's reconciled rows. Clearing an entry in
    // another account is an ordinary edit on the fast and the full path alike.
    use urbudget_core::{commands::Step, store::Store};
    let mut base = cash();
    row(&mut base, "prior", "2027-01-02", -10000);
    base = domain::reconcile(base, "cash", 90000, "2027-01-12", "adjust").unwrap();
    base.accounts.push(serde_json::from_value(json!({"id":"savings","kind":"cash","name":"Savings","openingBalance":50000,"archived":false})).unwrap());
    row(&mut base, "other", "2027-01-04", -1000);
    base.transactions[1].account_id = "savings".into();
    let tmp = tempfile::tempdir().unwrap();
    for forced in [false, true] {
        let file = tmp.path().join(format!("case{forced}.db"));
        let mut db = Store::open(&file).unwrap();
        let token = db.status().unwrap().token;
        db.save(&base, &token).unwrap();
        let token = db.load_light().unwrap().token;
        let params = json!({"action":{"type":"bulk","ids":["other"],"operation":"status","value":"uncleared","accountId":"all"}});
        let steps = vec![Step::Command { method: "workflow".into(), params }];
        let asof = if forced { None } else { Some(M) };
        let day = if forced { None } else { Some("2027-01-15") };
        db.edit_steps(&token, steps, M, asof, day).unwrap();
        drop(db);
        let after = Store::open(&file).unwrap().saved().unwrap().0;
        let status = |id: &str| after.transactions.iter().find(|t| t.id == id).unwrap().status;
        assert_eq!(status("other"), domain::Cleared::Uncleared);
        assert_eq!(status("prior"), domain::Cleared::Reconciled);
    }
}
#[test]
fn reconciliations_on_two_devices_merge_without_a_question() {
    let mut b = cash();
    row(&mut b, "first", "2027-01-01", -10000);
    let a = domain::reconcile(b.clone(), "cash", 90000, "2027-01-10", "adjust").unwrap();
    let mut right = b.clone();
    row(&mut right, "second", "2027-01-06", -5000);
    let r = domain::reconcile(right, "cash", 85000, "2027-01-12", "adjust2").unwrap();
    let sorted = |b: &Budget| {
        let mut rows: Vec<_> = b.transactions.iter().map(|t| (t.id.clone(), t.amount, t.status)).collect();
        rows.sort_by(|x, y| x.0.cmp(&y.0));
        rows
    };
    for (left, right) in [(&a, &r), (&r, &a)] {
        let merged = merge_reviewed(Some(&b), left, right, &Default::default()).unwrap();
        assert!(merged.conflicts.is_empty());
        assert_eq!(sorted(&merged.budget), sorted(&r));
    }
}
#[test]
fn whole_answer_during_unrelated_question() {
    let mut b = cash();
    card(&mut b);
    b.accounts[0].opening_balance = 0;
    row(&mut b, "pay1", "2027-01-01", 50000);
    row(&mut b, "pay2", "2027-01-02", 50000);
    assign(&mut b, 60000);
    let (mut l, mut r) = (b.clone(), b.clone());
    l.categories[1].id = "local-pay".into();
    r.categories[1].id = "remote-pay".into();
    edit_income(&mut l, 0, 20000);
    edit_income(&mut r, 1, 20000);
    let first = merge(Some(&b), &l, &r, &Default::default()).unwrap();
    assert_eq!(first.conflicts[0].key, "budget/validation");
    let choice = [(first.conflicts[0].key.clone(), "local".to_owned())]
        .into_iter()
        .collect();
    r.categories[1].id = "pay".into();
    let next = merge(Some(&b), &l, &r, &Default::default()).unwrap();
    let stale = merge(Some(&b), &l, &r, &choice).unwrap();
    // The shortfall is a note, and the earlier whole-version answer doesn't apply to it.
    assert!(next.conflicts.is_empty() && !next.notes.is_empty());
    assert!(stale.conflicts.is_empty());
    assert_eq!(stale.budget.transactions[1].amount, 20000);
}
#[test]
fn consecutive_reviews_keep_corrections() {
    let mut b = cash();
    b.accounts[0].opening_balance = 0;
    row(&mut b, "income1", "2027-01-01", 50000);
    row(&mut b, "income2", "2027-01-02", 50000);
    assign(&mut b, 60000);
    let (mut l, mut r, mut third) = (b.clone(), b.clone(), b.clone());
    edit_income(&mut l, 0, 20000);
    edit_income(&mut r, 1, 20000);
    let l = domain::reconcile(l, "cash", 70000, "2027-01-12", "adj").unwrap();
    third.accounts[0].name = "Joint account".into();
    for v2 in [false, true] {
        for (a, z, corrected) in [(&l, &r, "cloud"), (&r, &l, "local")] {
            let run = |choices: &urbudget_core::sync_merge::ReviewedChoices| if v2 {
                merge_reviewed(Some(&b), a, z, choices)
            } else {
                let plain = choices.iter().map(|(k, v)| (k.clone(), v.side.clone())).collect();
                merge(Some(&b), a, z, &plain)
            }
            .unwrap();
            // One device reconciled the second paycheck and the other corrected its amount: that
            // one entry is a question. Keep the correction.
            let first = run(&Default::default());
            assert_eq!(first.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["transaction/income2/amount"]);
            let c = &first.conflicts[0];
            let choices = [(c.key.clone(), ReviewedChoice { fingerprint: c.fingerprint.clone(), side: corrected.into() })].into();
            let m = run(&choices);
            // The combination leaves January short and changes what was reconciled: two notes.
            assert!(m.conflicts.is_empty());
            assert_eq!(m.notes.len(), 2, "{:?}", m.notes);
            let saved = m.budget;
            assert_eq!(ready(&saved), -20000);
            for (u, v) in [(&third, &saved), (&saved, &third)] {
                let m = merge_reviewed(Some(&b), u, v, &Default::default()).unwrap();
                assert!(m.conflicts.is_empty());
                assert_eq!(m.budget.accounts[0].name, "Joint account");
                assert_eq!(ready(&m.budget), -20000);
                assert_eq!(m.budget.transactions.iter().map(|t| t.amount).collect::<Vec<_>>(), [20000, 20000]);
            }
        }
    }
}
#[test]
fn reconciling_at_two_dates_merges_without_a_question() {
    let mut b = cash();
    row(&mut b, "a", "2027-01-02", -10000);
    let mut z = b.clone();
    row(&mut z, "b", "2027-01-09", -1500);
    let confirm = |date| domain::reconcile(b.clone(), "cash", 90000, date, "adj").unwrap();
    let (early, late) = (confirm("2027-01-03"), confirm("2027-01-12"));
    // Identical register entries, but the statement cutoff is now part of
    // the proof. It is the only difference between these two checkpoints.
    let mut projected = early.clone();
    let proof = &mut projected.transactions[0].extra.get_mut("postingFacts").unwrap()[0]["proof"];
    assert_eq!(proof["through"], "2027-01-03");
    proof["through"] = json!("2027-01-12");
    assert_eq!(projected, late);
    for (x, y) in [(&early, &z), (&z, &early)] {
        let m = merge_reviewed(Some(&b), x, y, &Default::default()).unwrap();
        assert!(m.conflicts.is_empty() && m.notes.is_empty());
        assert_eq!(m.budget.transactions.len(), 2);
    }
}
#[test]
fn assignment_and_income() {
    let mut b = cash();
    b.accounts[0].opening_balance = 0;
    row(&mut b, "pay", "2027-01-01", 100000);
    let mut a = b.clone();
    assign(&mut a, 70000);
    a.accounts[0].name = "A".into();
    let mut z = b.clone();
    edit_income(&mut z, 0, 50000);
    z.categories[0].name = "Z".into();
    let mut both = z.clone();
    assign(&mut both, 70000);
    assert_eq!(ready(&both), -20000);
    println!("combined ready {}", ready(&both));
    check_kept(&b, &a, &z);
}
#[test]
fn income_only() {
    let mut b = cash();
    b.accounts[0].opening_balance = 0;
    row(&mut b, "pay1", "2027-01-01", 50000);
    row(&mut b, "pay2", "2027-01-02", 50000);
    assign(&mut b, 60000);
    let mut a = b.clone();
    edit_income(&mut a, 0, 20000);
    let mut z = b.clone();
    edit_income(&mut z, 1, 20000);
    let mut both = a.clone();
    edit_income(&mut both, 1, 20000);
    assert_eq!(ready(&both), -20000);
    println!("combined ready {}", ready(&both));
    check_kept(&b, &a, &z);
}
#[test]
fn reentered_plus_later() {
    let mut b = cash();
    row(&mut b, "old", "2027-01-05", -10000);
    let b = domain::reconcile(b, "cash", 90000, "2027-01-20", "initial").unwrap();
    let mut l = b.clone();
    l.transactions[0].id = "reentered".into();
    let l = domain::reconcile(l, "cash", 90000, "2027-01-20", "again").unwrap();
    for (date, expected) in [("2027-01-19", true), ("2027-01-21", false)] {
        let mut r = b.clone();
        row(&mut r, "new", date, -3000);
        let m = merge_reviewed(Some(&b), &l, &r, &Default::default()).unwrap();
        println!(
            "day {date} conflict {:?}",
            m.conflicts
                .iter()
                .map(|c| c.key.as_str())
                .collect::<Vec<_>>()
        );
        // Entries dated before the reconciliation are kept like any other: the next
        // reconciliation includes them. Nothing reconciled changed, so there is no note.
        let _ = expected;
        assert!(m.conflicts.is_empty() && m.notes.is_empty(), "{:?}", m.notes);
    }
}
#[test]
fn two_new_deficits_are_noted_and_do_not_repeat_after_sync() {
    let mut b = cash();
    b.accounts[0].opening_balance = 0;
    row(&mut b, "pay", "2027-01-01", 100000);
    let mut a = b.clone();
    assign(&mut a, 70000);
    let mut more = a.assignments[0].clone();
    more.amount = 10000;
    more.month = "2027-02".into();
    a.assignments.push(more);
    let mut z = b.clone();
    edit_income(&mut z, 0, 50000);
    let merged = merge_reviewed(Some(&b), &a, &z, &Default::default()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.notes.len(), 2, "{:?}", merged.notes);
    assert_eq!(merged.budget.transactions, z.transactions);
    assert_eq!(merged.budget.assignments, a.assignments);
    let mut third = b.clone();
    third.name = "Third device".into();
    let next = merge_reviewed(Some(&b), &merged.budget, &third, &Default::default()).unwrap();
    assert!(next.conflicts.is_empty());
    assert_eq!(next.budget.name, third.name);
    assert_eq!(next.budget.transactions, z.transactions);
    assert_eq!(next.budget.assignments, a.assignments);
}
#[test]
fn plans_on_two_devices_are_both_kept_with_a_note() {
    let b = cash();
    let mut a = b.clone();
    assign(&mut a, 70000);
    let mut z = b.clone();
    assign(&mut z, 70000);
    z.assignments[0].month = "2027-02".into();
    let mut later = z.assignments[0].clone();
    later.month = "2027-03".into();
    later.amount = 5000;
    z.assignments.push(later.clone());
    let history = json!([{"month":"2027-03","provider":"keep"}]);
    z.extra.insert("moneyMoves".into(), history.clone());
    for (left, right) in [(&a, &z), (&z, &a)] {
        let merged = merge_reviewed(Some(&b), left, right, &Default::default()).unwrap();
        assert!(merged.conflicts.is_empty());
        assert!(!merged.notes.is_empty());
        assert_eq!(merged.budget.assignments.len(), 3);
        assert!(merged.budget.assignments.contains(&later));
        assert!(merged.budget.assignments.contains(&a.assignments[0]));
        assert!(merged.budget.assignments.contains(&z.assignments[0]));
        assert_eq!(merged.budget.extra["moneyMoves"], history);
    }
}
