//! Deterministic device histories. Each case branches after a common sync,
//! publishes in either order, receives an offline edit and retries delivery.
use super::*;
use urbudget_core::sync_merge::{Merged, ReviewedChoices};

fn pending(b: &Budget, a: &Budget, z: &Budget) -> Merged {
    merge_reviewed(Some(b), a, z, &Default::default()).unwrap()
}
fn answers(m: &Merged, side: &str) -> ReviewedChoices {
    m.conflicts
        .iter()
        .map(|c| {
            (
                c.key.clone(),
                ReviewedChoice {
                    side: c.about["answers"].as_array().map(|answers| {
                        let index = usize::from(answers.len() > 1 && side == "cloud");
                        answers[index].as_str().unwrap().into()
                    }).unwrap_or_else(|| side.into()),
                    fingerprint: c.fingerprint.clone(),
                },
            )
        })
        .collect()
}
pub(super) fn choose(b: &Budget, a: &Budget, z: &Budget, side: &str) -> Budget {
    let first = pending(b, a, z);
    assert!(!first.conflicts.is_empty());
    let result = merge_reviewed(Some(b), a, z, &answers(&first, side)).unwrap();
    assert!(result.conflicts.is_empty(), "{:?}", result.conflicts);
    domain::validate(&result.budget).unwrap();
    result.budget
}

fn publish(b: &Budget, a: &Budget, z: &Budget, decision: Option<&str>) -> Budget {
    let first = pending(b, a, z);
    let published = if let Some(side) = decision {
        assert_eq!(first.conflicts.len(), 1, "{:?}", first.conflicts);
        let second = merge_reviewed(Some(b), a, z, &answers(&first, side)).unwrap();
        assert!(second.conflicts.is_empty(), "{:?}", second.conflicts);
        second.budget
    } else {
        assert!(first.conflicts.is_empty(), "{:?}", first.conflicts);
        first.budget
    };
    // A third device was offline throughout. Its unrelated change must survive.
    let mut offline = b.clone();
    offline.name = "Renamed offline".into();
    let third = pending(b, &offline, &published);
    assert!(third.conflicts.is_empty(), "{:?}", third.conflicts);
    let mut expected = published.clone();
    expected.name = offline.name;
    assert_eq!(third.budget, expected);
    // Acknowledging the new revision twice must leave all three copies identical.
    for prior in [a, z, &published] {
        let received = pending(prior, prior, &third.budget);
        assert!(received.conflicts.is_empty());
        assert_eq!(received.budget, expected);
        let retry = pending(&third.budget, &received.budget, &third.budget);
        assert!(retry.conflicts.is_empty());
        assert_eq!(retry.budget, expected);
    }
    third.budget
}

fn imported(b: &Budget, account: &str, peer: &str, date: &str, amount: i64) -> Budget {
    let item = BankTransaction {
        fit: format!("{account}-{date}-{amount}"),
        date: date.into(),
        amount,
        transfer_account_id: Some(peer.into()),
        payee: "Transfer".into(),
        memo: String::new(),
    };
    let row = bank_import::review(b, account, vec![item])
        .unwrap()
        .remove(0);
    bank_import::apply(
        b.clone(),
        account,
        vec![Choice {
            row,
            action: "new".into(),
            match_id: None,
        }],
    )
    .unwrap()
}

#[test]
fn three_device_histories_keep_cash_approvals_statements_and_transfers_consistent() {
    let mut state = 0xfade2027_u64;
    let mut draw = |range: i64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 32) as i64) % range
    };
    for i in 0..2048 {
        let cash = 50000 + draw(200000);
        let x = 100 + draw(cash - 100);
        let y = 100 + draw(cash - 100);
        let mut b = base(x, json!({"goal_type":"MF"}));
        b.accounts[0].opening_balance = cash;
        extra(&mut b, "rent", y, json!({"goal_type":"MF"}));
        let day = 1 + draw(15);
        let date = format!("2027-01-{day:02}");
        let (mut a, mut z) = (b.clone(), b.clone());
        let mut expected = cash;
        let mut decision = false;
        let mut pair = false;
        let mut assigned = 0;
        let mut short = false;
        match i % 5 {
            0 | 1 => {
                // Different months compete for today's cash. A negative assignment
                // after the tight month cannot erase its shortage.
                let future = format!("2027-{:02}", 2 + draw(8));
                if i % 5 == 1 {
                    ass(&mut b, "2027-12", "rent", -y);
                }
                a = auto(&b, M, "underfunded", &["food".into()], true);
                z = auto(&b, &future, "underfunded", &["rent".into()], true);
                // Both plans are kept; a combined shortfall is a note, not a question.
                assigned = x + y;
                short = x + y > cash;
            }
            2 => {
                card(&mut b, x);
                a = imported(&b, "cash", "cc", &date, -x);
                let gap = draw(15);
                z = imported(&b, "cc", "cash", &format!("2027-01-{:02}", day + gap), x);
                decision = gap <= 10;
                pair = true;
                expected -= if decision { x } else { 2 * x };
            }
            3 => {
                txn(&mut b, &date, "cash", -x, "food");
                b = domain::reconcile(b, "cash", cash - x, "2027-01-20", "initial").unwrap();
                a = b.clone();
                a.transactions[0].id = "reentered".into();
                a = domain::reconcile(a, "cash", cash - x, "2027-01-20", "again").unwrap();
                z = b.clone();
                let before = draw(2) == 1;
                txn(
                    &mut z,
                    if before { "2027-01-19" } else { "2027-01-21" },
                    "cash",
                    -y,
                    "rent",
                );
                let _ = before;
                expected -= x + y; // Both postings are kept, before or after the reconciliation.
            }
            _ => {
                // Independent debits can be equal. They are not bank matches.
                txn(&mut a, &date, "cash", -x, "food");
                let debit = if draw(2) == 1 { x } else { y };
                txn(&mut z, &date, "cash", -debit, "rent");
                z.transactions[0].id = "separate-debit".into();
                expected -= x + debit;
            }
        }
        for (l, r, reverse) in [(&a, &z, false), (&z, &a, true)] {
            let side = if pair || !reverse { "local" } else { "cloud" };
            let result = publish(&b, l, r, decision.then_some(side));
            assert_eq!(balance(&result).0, expected, "cash in history {i}");
            assert_eq!(
                result
                    .assignments
                    .iter()
                    .filter(|p| p.amount > 0)
                    .map(|p| p.amount)
                    .sum::<i64>(),
                assigned,
                "assignment in history {i}"
            );
            if assigned > 0 && !short {
                let shown = summary(&result, M);
                assert!(shown.future_shortfalls.is_empty() && shown.ready_to_assign >= 0);
            }
            if pair {
                assert_eq!(result.transactions.len(), if decision { 1 } else { 2 });
                assert_eq!(summary(&result, M).net_worth, cash - x);
            }
        }
    }
}

#[test]
fn an_old_approval_still_matters_after_the_next_paycheck_arrives() {
    let mut b = base(70000, json!({"goal_type":"MF"}));
    extra(&mut b, "rent", 70000, json!({"goal_type":"MF"}));
    // This historical fixture runs at a fixed month, independent of today's date.
    let mut a = crate::historical_approval::underfunded(&b, M, "food");
    let mut z = crate::historical_approval::underfunded(&b, F, "rent");
    for v in [&mut b, &mut a, &mut z] {
        v.extra.insert("calculationAsOfMonth".into(), json!(F));
        txn(v, "2027-02-01", "cash", 100000, "food");
        v.transactions[0].splits[0].category_id = None;
        v.transactions[0].splits[0]
            .extra
            .insert("unassigned".into(), json!(true));
        assert!(summary(v, F).ready_to_assign >= 0);
    }
    // January's approval left February short once both plans are combined: a note says so.
    let review = pending(&b, &a, &z);
    assert!(review.conflicts.is_empty());
    assert_eq!(review.notes.len(), 1, "{:?}", review.notes);
    assert!(review.notes[0].contains("February 2027"), "{:?}", review.notes);
}

#[test]
fn deliberate_shortages_are_preserved_and_no_new_gap_can_hide_behind_them() {
    let b = base(0, Value::Null);
    let mut a = b.clone();
    ass(&mut a, M, "food", 120000);
    let mut z = b.clone();
    z.categories[0].name = "Groceries".into();
    let result = pending(&b, &a, &z);
    assert!(result.conflicts.is_empty() && result.notes.is_empty());
    assert_eq!(summary(&result.budget, M).ready_to_assign, -20000);
    ass(&mut z, F, "food", 1000);
    let deeper = pending(&b, &a, &z);
    assert!(deeper.conflicts.is_empty());
    assert_eq!(deeper.notes.len(), 1, "{:?}", deeper.notes);
    assert_eq!(deeper.budget.categories[0].name, "Groceries");
    assert_eq!(deeper.budget.assignments.len(), 2);
}

#[test]
fn opposite_imports_require_an_explicit_current_decision() {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    let a = imported(&b, "cash", "cc", "2027-01-10", -10000);
    let mut z = imported(&b, "cc", "cash", "2027-01-11", 10000);
    let wait = pending(&b, &a, &z);
    assert_eq!(wait.conflicts.len(), 1);
    let bulk = merge(Some(&b), &a, &z, &[("*".into(), "local".into())].into()).unwrap();
    assert_eq!(bulk.conflicts.len(), 1);
    let mut device = answers(&wait, "local");
    device.values_mut().next().unwrap().side = "local".into();
    assert_eq!(merge_reviewed(Some(&b), &a, &z, &device).unwrap().conflicts.len(), 1);
    z.transactions[0].memo = "Second receipt".into();
    let stale = merge_reviewed(Some(&b), &a, &z, &answers(&wait, "local")).unwrap();
    assert_eq!(stale.conflicts.len(), 1);
    let joined = choose(&b, &a, &z, "local");
    assert_eq!(
        joined.transactions[0].extra["transferSource"]["memo"],
        "Second receipt"
    );
    assert_eq!(
        joined.transactions[0].extra["transferImport"]["date"],
        "2027-01-11"
    );
    // Each plausible candidate must be reviewable. A credit cannot match twice.
    let mut repeated = a.clone();
    let another = imported(&b, "cash", "cc", "2027-01-12", -10000);
    repeated.transactions.extend(another.transactions);
    let m = pending(&b, &repeated, &z);
    assert_eq!(m.conflicts.len(), 2);
    assert!(m.conflicts.iter().all(|c| c.key.starts_with("transfer/")));
    let invalid = merge_reviewed(Some(&b), &repeated, &z, &answers(&m, "local")).unwrap();
    assert_eq!(invalid.conflicts.len(), 2);
    assert!(invalid.notes.iter().any(|n| n.contains("only one transfer")));
    for candidate in &m.conflicts {
        let mut choices = answers(&m, "cloud");
        choices.get_mut(&candidate.key).unwrap().side = candidate.about["answers"][0].as_str().unwrap().into();
        let joined = merge_reviewed(Some(&b), &repeated, &z, &choices).unwrap();
        assert!(joined.conflicts.is_empty());
        assert_eq!(joined.budget.transactions.len(), 2);
        let matched = joined.budget.transactions.iter().find(|t| t.extra.contains_key("transferImport")).unwrap();
        assert_eq!(matched.date, candidate.local["date"].as_str().unwrap());
    }
}

#[test]
fn one_review_cannot_drop_an_earlier_decision_when_another_problem_is_found() {
    let mut b = base(0, Value::Null);
    card(&mut b, 10000);
    let mut a = imported(&b, "cash", "cc", "2027-01-10", -10000);
    let mut z = imported(&b, "cc", "cash", "2027-01-11", 10000);
    a.name = "First".into();
    z.name = "Other".into();
    let first = pending(&b, &a, &z);
    assert_eq!(first.conflicts.len(), 1);
    let second = merge_reviewed(Some(&b), &a, &z, &answers(&first, "local")).unwrap();
    assert_eq!(second.conflicts.len(), 2);
    let resolved = merge_reviewed(Some(&b), &a, &z, &answers(&second, "local")).unwrap();
    assert!(resolved.conflicts.is_empty());
    assert_eq!(resolved.budget.name, "First");
    assert_eq!(resolved.budget.transactions.len(), 1);
}
