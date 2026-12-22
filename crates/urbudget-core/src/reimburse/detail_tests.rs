//! Money back with subcategories (Request 35, plan 3.4): checks A5, A6, A23 and the engine half
//! of A30, on the shared subcategory fixture.
use super::*;
use crate::commands;
use crate::subcategories::child_of;

const FIXTURE: &str = include_str!("../../../../shared/fixtures/subcategories.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}
/// The fixture's budget with only the A4 receipt: $45 Groceries and $5 Coffee on the card.
fn receipt() -> Budget {
    let f = fixture();
    let mut b: Budget = serde_json::from_value(f["budget"].clone()).unwrap();
    b.transactions = vec![serde_json::from_value(f["cases"]["A4"]["transactions"][0].clone()).unwrap()];
    domain::validate(&b).unwrap();
    b
}
fn tx(id: &str, account: &str, splits: Value) -> Transaction {
    let amount: i64 = splits.as_array().unwrap().iter().map(|s| s["amount"].as_i64().unwrap()).sum();
    serde_json::from_value(json!({"id": id, "date": "2026-10-20", "accountId": account, "payee": "Employer", "memo": "",
        "amount": amount, "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null})).unwrap()
}
fn new_deposit(expense: &str, amount: i64, id: &str) -> Request {
    serde_json::from_value(json!({"expenseId": expense, "amount": amount,
        "deposit": {"id": id, "accountId": "cash", "date": "2026-10-20"}})).unwrap()
}
fn existing(expense: &str, amount: i64, deposit: &str) -> Request {
    serde_json::from_value(json!({"expenseId": expense, "amount": amount, "existingId": deposit})).unwrap()
}
fn find<'b>(b: &'b Budget, id: &str) -> &'b Transaction {
    b.transactions.iter().find(|t| t.id == id).unwrap()
}
/// A transaction's lines paying back `expense`, as (category, child, cents).
fn back<'b>(t: &'b Transaction, expense: &str) -> Vec<(Option<&'b str>, Option<&'b str>, i64)> {
    t.splits.iter().filter(|s| link(s) == Some(expense)).map(|s| (s.category_id.as_deref(), child_of(s), s.amount)).collect()
}
fn left_of(b: &Budget, id: &str) -> i64 {
    left(b, find(b, id)).0
}

/// A5: two $25 returns each split $22.50 and $2.50; reversing one reopens $25, and unlinking a
/// carved deposit keeps its labels.
#[test]
fn two_halves_come_back_by_child_and_a_reversal_reopens_one() {
    let b = reimburse(receipt(), new_deposit("a4-receipt", 2500, "back-1")).unwrap();
    let b = reimburse(b, new_deposit("a4-receipt", 2500, "back-2")).unwrap();
    for id in ["back-1", "back-2"] {
        assert_eq!(back(find(&b, id), "a4-receipt"), [(Some("food"), Some("sc-groceries"), 2250), (Some("food"), Some("sc-coffee"), 250)], "{id}");
        assert!(find(&b, id).splits.iter().all(|s| s.extra[NEW_DEPOSIT] == json!(true)));
    }
    assert_eq!(left_of(&b, "a4-receipt"), 0);
    let reversed = reverse(b.clone(), "back-2", "a4-receipt", None).unwrap();
    assert!(!reversed.transactions.iter().any(|t| t.id == "back-2"));
    assert_eq!(left_of(&reversed, "a4-receipt"), 2500);
    // From money already in: unlinking keeps the lines' labels and reopens the $25.
    let mut b = receipt();
    b.transactions.push(tx("pay", "cash", json!([{"categoryId": null, "amount": 9000}])));
    let b = reimburse(b, existing("a4-receipt", 2500, "pay")).unwrap();
    assert_eq!(back(find(&b, "pay"), "a4-receipt"), [(Some("food"), Some("sc-groceries"), 2250), (Some("food"), Some("sc-coffee"), 250)]);
    assert!(back(find(&b, "pay"), "a4-receipt").len() == 2 && find(&b, "pay").splits.iter().filter(|s| link(s).is_some()).all(|s| s.extra[NEW_DEPOSIT] == json!(false)));
    let unlinked = reverse(b, "pay", "a4-receipt", Some(false)).unwrap();
    let labels: Vec<_> = find(&unlinked, "pay").splits.iter().map(|s| (s.category_id.as_deref(), child_of(s), s.amount)).collect();
    assert_eq!(labels, [(None, None, 6500), (Some("food"), Some("sc-groceries"), 2250), (Some("food"), Some("sc-coffee"), 250)]);
    assert_eq!(left_of(&unlinked, "a4-receipt"), 5000);
}

/// Plan 3.4's example: an earlier plain $25 return against $45 Groceries and $5 Coffee leaves
/// $25, which the next return splits $22.50 and $2.50.
#[test]
fn an_earlier_plain_return_takes_nothing_from_the_children() {
    let mut b = receipt();
    let mut plain = tx("plain", "cash", json!([{"categoryId": "food", "amount": 2500}]));
    plain.splits[0].extra.insert(LINK.into(), json!("a4-receipt"));
    b.transactions.push(plain);
    let b = reimburse(b, new_deposit("a4-receipt", 2500, "next")).unwrap();
    assert_eq!(back(find(&b, "next"), "a4-receipt"), [(Some("food"), Some("sc-groceries"), 2250), (Some("food"), Some("sc-coffee"), 250)]);
    // A return to a child counts against that child: after $45 back to Groceries, Coffee gets the rest.
    let mut b = receipt();
    let mut groceries = tx("g", "cash", json!([{"categoryId": "food", "subcategoryId": "sc-groceries", "amount": 4500}]));
    groceries.splits[0].extra.insert(LINK.into(), json!("a4-receipt"));
    b.transactions.push(groceries);
    let b = reimburse(b, new_deposit("a4-receipt", 500, "rest")).unwrap();
    assert_eq!(back(find(&b, "rest"), "a4-receipt"), [(Some("food"), Some("sc-coffee"), 500)]);
}

/// A6: with two one-cent lines under one parent, the first line wins the tie and the next cent
/// clears the other child; the categories' allocations are the legacy algorithm's.
#[test]
fn ties_go_to_the_first_child_and_category_shares_match_the_legacy_split() {
    let mut b = receipt();
    b.transactions = vec![tx("cents", "card", json!([
        {"categoryId": "food", "subcategoryId": "sc-groceries", "amount": -1},
        {"categoryId": "food", "subcategoryId": "sc-coffee", "amount": -1}
    ]))];
    let b = reimburse(b, new_deposit("cents", 1, "first")).unwrap();
    assert_eq!(back(find(&b, "first"), "cents"), [(Some("food"), Some("sc-groceries"), 1)]);
    let b = reimburse(b, new_deposit("cents", 1, "second")).unwrap();
    assert_eq!(back(find(&b, "second"), "cents"), [(Some("food"), Some("sc-coffee"), 1)]);
    // Another funded parent: the category totals are exactly the legacy category shares.
    let mut b = receipt();
    b.transactions = vec![tx("mixed", "card", json!([
        {"categoryId": "food", "subcategoryId": "sc-groceries", "amount": -1},
        {"categoryId": "dining", "subcategoryId": "sc-lunch", "amount": -1},
        {"categoryId": "food", "subcategoryId": "sc-coffee", "amount": -1}
    ]))];
    for amount in [1, 2, 3] {
        let expense = find(&b, "mixed");
        let (_, owed) = left(&b, expense);
        let legacy = shares(&owed, amount);
        let shown = preview(&b, &new_deposit("mixed", amount, "x")).unwrap();
        for (category, cents) in legacy {
            let total: i64 = shown.allocations.iter().filter(|a| a.category_id == category).map(|a| a.amount).sum();
            assert_eq!(total, cents, "{amount} {category:?}");
        }
    }
}

/// A deposit with `free` lines: the first $60, the others $1.
fn crowded(free: usize) -> Budget {
    let mut b = receipt();
    let mut splits = vec![json!({"categoryId": null, "amount": 6000})];
    splits.extend((1..free).map(|_| json!({"categoryId": null, "amount": 100})));
    b.transactions.push(tx("deposit", "cash", Value::Array(splits)));
    b
}

/// A23: 98 free lines take both children (100 lines); 99 take one $50 parent share after a
/// confirmation (100 lines); 100 can't take even that (101).
#[test]
fn a_deposit_near_the_line_limit_keeps_detail_reduces_it_or_refuses() {
    let request = existing("a4-receipt", 5000, "deposit");
    let b = crowded(98);
    let shown = preview(&b, &request).unwrap();
    assert_eq!((shown.line_count, shown.reduced_detail), (100, false));
    let saved = reimburse(b, request.clone()).unwrap();
    assert_eq!(find(&saved, "deposit").splits.len(), 100);
    assert_eq!(back(find(&saved, "deposit"), "a4-receipt"), [(Some("food"), Some("sc-groceries"), 4500), (Some("food"), Some("sc-coffee"), 500)]);

    let b = crowded(99);
    let shown = preview(&b, &request).unwrap();
    assert_eq!((shown.line_count, shown.full_line_count, shown.reduced_detail), (100, 101, true));
    assert_eq!(shown.allocations, [Allocation { category_id: Some("food".into()), subcategory_id: None, amount: 5000 }]);
    let err = reimburse(b.clone(), request.clone()).unwrap_err();
    assert!(err.starts_with(CONFIRM_REDUCED_DETAIL), "{err}");
    let confirmed = Request { confirmed_preview_key: Some(shown.preview_key.clone()), ..request.clone() };
    let saved = reimburse(b.clone(), confirmed.clone()).unwrap();
    assert_eq!(find(&saved, "deposit").splits.len(), 100);
    assert_eq!(back(find(&saved, "deposit"), "a4-receipt"), [(Some("food"), None, 5000)]);

    let b = crowded(100);
    let err = preview(&b, &request).unwrap_err();
    assert!(err.contains("101") && !err.contains("at least one category"), "{err}");
    assert!(reimburse(b, confirmed).is_err());
}

/// A30's engine half: a key the budget moved past is `STALE_PREVIEW:`, even when full detail now
/// fits; nothing is written; the command path takes the key and gives the same codes.
#[test]
fn a_confirmation_the_budget_moved_past_is_stale() {
    let request = existing("a4-receipt", 5000, "deposit");
    let b = crowded(99);
    let key = preview(&b, &request).unwrap().preview_key;
    // The deposit loses a line: the full detail fits now, so the confirmed reduction no longer holds.
    let mut moved = b.clone();
    let d = moved.transactions.iter_mut().find(|t| t.id == "deposit").unwrap();
    let last = d.splits.pop().unwrap();
    d.splits[0].amount += last.amount;
    let err = reimburse(moved.clone(), Request { confirmed_preview_key: Some(key.clone()), ..request.clone() }).unwrap_err();
    assert!(err.starts_with(crate::edit_review::STALE_PREVIEW), "{err}");
    // Through the engine command, as the phones send it.
    let params = |key: Option<&str>| {
        let mut p = json!({"expenseId": "a4-receipt", "amount": 5000, "existingId": "deposit"});
        if let Some(key) = key {
            p["confirmedPreviewKey"] = json!(key);
        }
        p
    };
    assert!(commands::apply(b.clone(), "reimburse", &params(None)).err().unwrap().starts_with(CONFIRM_REDUCED_DETAIL));
    assert!(commands::apply(moved, "reimburse", &params(Some(&key))).err().unwrap().starts_with(crate::edit_review::STALE_PREVIEW));
    let read = commands::read(&b, "reimbursementPreview", &params(None)).unwrap();
    assert_eq!((read["lineCount"].as_u64(), read["reducedDetail"].as_bool()), (Some(100), Some(true)));
    let saved = commands::apply(b, "reimburse", &params(read["previewKey"].as_str())).unwrap().budget;
    assert_eq!(find(&saved, "deposit").splits.len(), 100);
}

/// A share spanning free lines, and a stale same-parent child on a line reused whole, which
/// takes the share's child.
#[test]
fn shares_span_lines_and_a_reused_line_takes_the_shares_child() {
    let mut b = receipt();
    b.transactions.push(tx("two", "cash", json!([{"categoryId": null, "amount": 3000}, {"categoryId": null, "amount": 3000}])));
    let b = reimburse(b, existing("a4-receipt", 5000, "two")).unwrap();
    let lines: Vec<_> = find(&b, "two").splits.iter().map(|s| (s.category_id.as_deref(), child_of(s), s.amount, link(s).is_some())).collect();
    assert_eq!(lines, [(None, None, 1000, false), (Some("food"), Some("sc-groceries"), 3000, true),
        (Some("food"), Some("sc-groceries"), 1500, true), (Some("food"), Some("sc-coffee"), 500, true)]);
    let mut b = receipt();
    let mut stale = tx("stale", "cash", json!([
        {"categoryId": "food", "subcategoryId": "sc-coffee", "amount": 4500, "bankId": "kept"},
        {"categoryId": "food", "subcategoryId": "sc-groceries", "amount": 500}
    ]));
    stale.splits[0].extra.insert(LINK.into(), json!("deleted-expense"));
    b.transactions.push(stale);
    let b = reimburse(b, existing("a4-receipt", 5000, "stale")).unwrap();
    let t = find(&b, "stale");
    assert_eq!(back(t, "a4-receipt"), [(Some("food"), Some("sc-groceries"), 4500), (Some("food"), Some("sc-coffee"), 500)]);
    assert_eq!(t.splits[0].extra["bankId"], "kept");
}

/// An archived child the expense was spent under still comes back to it (the link authorizes it).
#[test]
fn an_archived_child_comes_back_through_the_command() {
    let mut b = receipt();
    b.transactions = vec![tx("old", "card", json!([{"categoryId": "food", "subcategoryId": "sc-old", "amount": -800}]))];
    let saved = commands::apply(b, "reimburse", &json!({"expenseId": "old", "amount": 800,
        "deposit": {"id": "back", "accountId": "cash", "date": "2026-10-20"}})).unwrap().budget;
    assert_eq!(back(find(&saved, "back"), "old"), [(Some("food"), Some("sc-old"), 800)]);
}

/// The bulk read every register reads its money-back marks and figures from.
#[test]
fn the_reimbursements_read_gives_each_expenses_figures_and_the_deposits() {
    let b = reimburse(receipt(), new_deposit("a4-receipt", 2000, "back-1")).unwrap();
    let read = commands::read(&b, "reimbursements", &json!({})).unwrap();
    // 50.00 spent, 20.00 back so far.
    assert_eq!(read, json!({"expenses": {"a4-receipt": {"spent": 5000, "reimbursed": 2000, "state": "partial"}}, "deposits": ["back-1"]}));
    let b = reimburse(b, new_deposit("a4-receipt", 3000, "back-2")).unwrap();
    let o = overview(&b, None);
    assert_eq!((o.expenses["a4-receipt"].state, o.deposits.len()), (BackState::Full, 2));
    // Asked for by ID, an expense with nothing back yet is there as none; money in or a transfer isn't.
    let mut b = receipt();
    b.transactions.push(tx("pay", "cash", json!([{"categoryId": null, "amount": 9000}])));
    let ids = ["a4-receipt".to_owned(), "pay".to_owned()].into_iter().collect();
    let o = overview(&b, Some(&ids));
    assert_eq!(o.expenses.keys().collect::<Vec<_>>(), vec!["a4-receipt"]);
    assert_eq!((o.expenses["a4-receipt"].spent, o.expenses["a4-receipt"].state), (5000, BackState::None));
    // The deposits and expenses it marks are the registers' marks.
    let b = reimburse(receipt(), new_deposit("a4-receipt", 2000, "back-1")).unwrap();
    let m = marks(&b);
    let o = overview(&b, None);
    assert_eq!(o.deposits.iter().map(String::as_str).collect::<std::collections::HashSet<_>>(), m.reimbursement);
    assert_eq!(o.expenses.keys().map(String::as_str).collect::<std::collections::HashSet<_>>(), m.reimbursed);
}
