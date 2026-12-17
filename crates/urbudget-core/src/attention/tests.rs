//! Search plan 7, build sequence: regression tests for the shared reads before anything else.
use crate::domain::{Account, AccountKind, Budget, Cleared, Split, Transaction};
use crate::guide::{explain, journey};
use crate::test_support::{purchase, sample};
use serde_json::json;

const SAMPLE: &str = include_str!("../../../../docs/plans/2026-12-17-search-review/search-sample.json");
const TODAY: &str = "2026-12-17";

fn search_sample() -> Budget {
    let b: Budget = serde_json::from_str(SAMPLE).unwrap();
    crate::domain::validate(&b).unwrap();
    b
}

/// The sample with only the two-leg Checking → Savings move (and the schedule template).
fn only_legs() -> Budget {
    let mut b = search_sample();
    b.transactions.retain(|t| t.id == "legs");
    b
}

#[test]
fn an_internal_split_transfer_needs_no_category_in_the_checkin() {
    let b = only_legs();
    let checkin = journey::checkin(&b, TODAY).unwrap();
    let step = checkin.steps.iter().find(|s| s.id == "categorize").unwrap();
    assert!(step.done, "{:?}", step.detail.text);
    assert_eq!(step.detail.text, "Everything has a category.");
}

#[test]
fn an_internal_split_transfer_is_not_waiting_for_a_category_in_the_first_month_guide() {
    // Five moves between two budget accounts, each split in two legs: none needs a category, so
    // the guide's "Waiting for a category" (five or more) must not show.
    let mut b = only_legs();
    let legs = b.transactions[0].clone();
    b.transactions.clear();
    for n in 0..5 {
        let mut t = legs.clone();
        t.id = format!("legs-{n}");
        t.date = format!("2026-12-1{n}");
        b.transactions.push(t);
    }
    let seen: Vec<String> = ["welcome", "overspent", "cardDebt", "newMonth", "income", "card", "allAssigned", "savingsMove"]
        .iter().map(|s| s.to_string()).collect();
    let tip = crate::guide::tip(&b, "2026-12", TODAY, &seen).unwrap();
    assert_ne!(tip.as_ref().map(|t| t.id), Some("toCategorize"), "{tip:?}");
}

/// Cash pays the card by one line of a split, the other line a purchase in Food.
fn split_payment(b: &mut Budget) {
    let mut t = purchase();
    t.id = "split-pay".into();
    t.account_id = "cash".into();
    t.amount = -5_000;
    t.splits = vec![
        Split { extra: Default::default(), category_id: Some("food".into()), amount: -2_000 },
        Split { extra: json!({"transferAccountId": "card", "transferStatus": "cleared"}).as_object().unwrap().clone().into(), category_id: None, amount: -3_000 },
    ];
    b.transactions.push(t);
}

#[test]
fn a_split_card_payment_is_paid_to_the_card_in_how_it_adds_up() {
    let mut b = sample();
    split_payment(&mut b);
    let e = explain::explain(&b, "2026-10", &explain::Subject::Category { id: "payment".into() }).unwrap();
    assert_eq!(e.lines.iter().map(|l| l.amount).sum::<i64>(), e.total.amount, "{e:#?}");
    let paid = e.lines.iter().find(|l| l.label == "Paid to Card").map(|l| l.amount);
    assert_eq!(paid, Some(-3_000), "{e:#?}");
    // Nothing was bought on the card: what is set aside for purchases is 0.
    assert_eq!(e.lines.iter().find(|l| l.label == "Card purchases set aside").map(|l| l.amount), Some(0), "{e:#?}");
}

#[test]
fn a_split_move_between_two_cards_is_not_a_payment() {
    let mut b = sample();
    b.accounts.push(Account { extra: Default::default(), id: "card2".into(), name: "Store card".into(), kind: AccountKind::Credit, opening_balance: -20_000, archived: false });
    let mut payment2 = b.categories[1].clone();
    payment2.id = "payment2".into();
    payment2.name = "Store card payment".into();
    payment2.extra.insert("paymentAccountId".into(), json!("card2"));
    b.categories.push(payment2);
    b.transactions.push(Transaction {
        extra: Default::default(),
        id: "balance-move".into(),
        date: "2026-10-12".into(),
        account_id: "card2".into(),
        payee: String::new(),
        memo: String::new(),
        amount: -4_000,
        status: Cleared::Cleared,
        splits: vec![Split { extra: json!({"transferAccountId": "card", "transferStatus": "cleared"}).as_object().unwrap().clone().into(), category_id: None, amount: -4_000 }],
        transfer_account_id: None,
        transfer_status: None,
    });
    let e = explain::explain(&b, "2026-10", &explain::Subject::Category { id: "payment".into() }).unwrap();
    assert!(e.lines.iter().all(|l| !l.label.starts_with("Paid to")), "{e:#?}");
    assert_eq!(e.lines.iter().map(|l| l.amount).sum::<i64>(), e.total.amount);
}
