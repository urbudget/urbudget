//! Subcategories across bank matches, payee rules and account types: a child goes where its line
//! can no longer carry one (a transfer to an investment account), and Unassigned picked by hand
//! stays (first shown in `docs/plans/2026-12-17-implementation/reviews/area4-subcategories-imports.md`).
//! Synthetic data.
mod common;

use serde_json::json;
use urbudget_core::bank_import::{self, BankTransaction, Choice, Row};
use urbudget_core::commands;
use urbudget_core::domain::{Account, AccountKind, Budget, Category, Cleared, Split, Transaction};
use urbudget_core::subcategories::{self, child_of, Index, Lines, Resolution};

/// "main" on the budget, "broker" an investment account off it, an Investing category with a
/// Roth child, and a purchase in "main" filed under Investing › Roth.
fn budget() -> Budget {
    let mut b = common::budget("USD");
    let mut broker = Account { extra: Default::default(), id: "broker".into(), name: "Broker".into(), kind: AccountKind::Tracking, opening_balance: 0, archived: false };
    broker.extra.insert("accountType".into(), json!("investment"));
    b.accounts.push(broker);
    b.categories.push(Category { extra: Default::default(), id: "invest".into(), name: "Investing".into(), group: "Savings".into(), target: 0 });
    subcategories::create(&mut b, &json!({"id": "sc-roth", "categoryId": "invest", "name": "Roth"})).unwrap();
    let mut line = Split { extra: Default::default(), category_id: Some("invest".into()), amount: -40_000 };
    subcategories::set_child(&mut line, Some("sc-roth".into()));
    b.transactions.push(Transaction {
        extra: Default::default(),
        id: "buy".into(),
        date: "2026-10-24".into(),
        account_id: "main".into(),
        payee: "IBKR deposit".into(),
        memo: String::new(),
        amount: -40_000,
        status: Cleared::Cleared,
        splits: vec![line],
        transfer_account_id: None,
        transfer_status: None,
    });
    b
}

fn line(b: &Budget) -> (&Transaction, &Split) {
    let t = b.transactions.iter().find(|t| t.id == "buy").unwrap();
    (t, &t.splits[0])
}

/// Whether the saved child still holds on the line (an investment transfer can't carry one).
fn holds(b: &Budget) -> bool {
    let (t, s) = line(b);
    matches!(Index::new(b).line(&Lines::new(b), t, s), Resolution::Valid(_))
}

fn choose(row: Row, id: &str) -> Vec<Choice> {
    vec![Choice { row, action: "match".into(), match_id: Some(id.into()) }]
}

/// F1, ordinary match: a bank file row for "main" that says it went to the broker, matched to the
/// purchase. The purchase becomes a transfer across the budget's edge to an investment account,
/// which can't carry a subcategory (`Lines::eligible_at`). The phones' `bankApply` runs
/// `subcategories::settle` and drops the child; `bank_import::apply` itself, which the desktop's
/// file import, SimpleFIN on both apps, IBKR and the assistant's proposals call, keeps it.
#[test]
fn matching_a_purchase_to_a_broker_transfer_drops_its_subcategory_on_every_path() {
    let b = budget();
    let file = "Date,Payee,Memo,Amount,TransferAccountId\n2026-10-24,IBKR deposit,,-400.00,broker\n";
    let row = common::bank_rows(&b, "main", file, "csv", "ymd", false).unwrap().remove(0);
    assert_eq!(row.candidates, ["buy".to_string()]);

    // The phones: `commands::apply("bankApply")` settles the result.
    let p = json!({"accountId": "main", "choices": [{"row": row, "action": "match", "matchId": "buy"}]});
    let phone = commands::apply(b.clone(), "bankApply", &p).unwrap().budget;
    assert_eq!(line(&phone).0.transfer_account_id.as_deref(), Some("broker"));
    assert!(!holds(&phone));
    assert_eq!(child_of(line(&phone).1), None, "bankApply clears the child that no longer holds");

    // The desktop, SimpleFIN, IBKR and proposals: `bank_import::apply` alone.
    let desktop = bank_import::apply(b, "main", choose(row, "buy")).unwrap();
    assert_eq!(line(&desktop).0.transfer_account_id.as_deref(), Some("broker"));
    assert!(!holds(&desktop));
    assert_eq!(child_of(line(&desktop).1), None, "plan 3.6: converting an expense to a broker transfer removes ineligible detail");
}

/// F1, `filed`: the broker's own row joined to the bank side a payee rule already filed under
/// Investing › Roth (plan 3.6 names this branch). Joined, the bank side keeps its category across
/// the budget's edge, and should lose the child that no longer holds.
#[test]
fn joining_a_filed_purchase_to_the_brokers_row_drops_its_subcategory() {
    let mut b = budget();
    // The broker account's holdings, as a sync leaves them: `bank_import` then treats it as a
    // broker's account and offers filed purchases as its other side.
    b.extra.insert("investments".into(), json!([{
        "accountId": "broker", "source": "ibkr", "sourceAccount": "U0000000", "asOf": "2026-10-31",
        "currency": "USD", "rate": "1", "total": 40000, "positions": [], "cash": [], "values": [["2026-10-31", 40000]],
        "syncedAt": "2026-10-31T00:00:00Z"
    }]));
    assert!(urbudget_core::investments::find(&b, "broker").is_some());
    let raw = BankTransaction { fit: "ibkr-1".into(), date: "2026-10-24".into(), payee: "Deposit".into(), memo: String::new(), amount: 40_000, transfer_account_id: None };
    let row = bank_import::review(&b, "broker", vec![raw]).unwrap().remove(0);
    assert_eq!(row.transfer_candidates, ["buy".to_string()]);
    let after = bank_import::apply(b, "broker", choose(row, "buy")).unwrap();
    let (t, s) = line(&after);
    assert_eq!((t.transfer_account_id.as_deref(), s.category_id.as_deref()), (Some("broker"), Some("invest")));
    assert!(!holds(&after));
    assert_eq!(child_of(s), None, "plan 3.6: converting an expense to a broker transfer in `filed` removes ineligible detail");
}

/// F2: a new inflow left to Unassigned on purpose (the editors write `unassigned: true` only when
/// Unassigned is picked by hand) is filled by a payee rule on save. Money out chosen the same way
/// is kept (`payee_rules::empty` reads `explicitly_unassigned` for outflows only), and the editors
/// never send `keepCategory` for Unassigned (03 wave 3 contract), so nothing protects the inflow.
/// Plan 3.6, "Manual choice": an explicitly selected parent, child or Unassigned wins.
#[test]
fn money_in_left_to_unassigned_by_hand_is_not_filled_by_a_rule() {
    let mut b = common::budget("USD");
    b.categories.push(Category { extra: Default::default(), id: "shop".into(), name: "Shopping".into(), group: "Living".into(), target: 0 });
    b.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "Marketplace", "payee": "", "categoryId": "shop"}]));
    let entry = |id: &str, amount: i64| {
        let mut line = Split { extra: Default::default(), category_id: None, amount };
        line.extra.insert("unassigned".into(), json!(true));
        Transaction {
            extra: Default::default(), id: id.into(), date: "2026-10-24".into(), account_id: "main".into(),
            payee: "Marketplace".into(), memo: String::new(), amount, status: Cleared::Uncleared,
            splits: vec![line], transfer_account_id: None, transfer_status: None,
        }
    };
    // Money out picked as Unassigned stays Unassigned.
    let b = urbudget_core::workflows::upsert_transaction(b, entry("out", -2_000)).unwrap();
    let out = b.transactions.iter().find(|t| t.id == "out").unwrap();
    assert_eq!(out.splits[0].category_id, None);
    // Money in picked as Unassigned is given the rule's category.
    let b = urbudget_core::workflows::upsert_transaction(b, entry("in", 2_000)).unwrap();
    let inflow = b.transactions.iter().find(|t| t.id == "in").unwrap();
    assert_eq!(inflow.splits[0].category_id, None, "plan 3.6: an explicitly selected Unassigned wins over a rule");
}

/// The review's note on `account_update` (lead fix): a tracking account whose type moves into the
/// invested set can no longer take a child on the transfers to it. `accounts::update` drops it on
/// every path, the desktop's `account_update` included, as the phones' `accountUpdate` did.
#[test]
fn an_account_type_moving_into_the_invested_set_drops_the_childs_on_its_transfers() {
    let mut b = budget();
    b.accounts.iter_mut().find(|a| a.id == "broker").unwrap().extra.insert("accountType".into(), json!("property"));
    // The purchase becomes a transfer across the budget's edge to the property account, which keeps its child.
    let file = "Date,Payee,Memo,Amount,TransferAccountId\n2026-10-24,IBKR deposit,,-400.00,broker\n";
    let row = common::bank_rows(&b, "main", file, "csv", "ymd", false).unwrap().remove(0);
    let b = bank_import::apply(b, "main", choose(row, "buy")).unwrap();
    assert_eq!(line(&b).0.transfer_account_id.as_deref(), Some("broker"));
    assert!(holds(&b), "a transfer to a property account carries a child");
    let change = urbudget_core::accounts::AccountUpdate { id: "broker".into(), account_type: Some("investment".into()), ..Default::default() };
    let after = urbudget_core::accounts::update(b, change).unwrap();
    assert_eq!(child_of(line(&after).1), None, "plan 3.6: a line that can't carry a child loses it");
    assert_eq!(line(&after).1.category_id.as_deref(), Some("invest"), "the parent stays");
}
