//! The phones' whole-budget edits as engine actions: groups, the budget's settings, bank links and
//! holdings links (workflows.rs and this module).
use crate::domain::{Account, AccountKind, Budget, Category};
use crate::workflows::apply;
use serde_json::{json, Value};

fn run(b: &Budget, action: Value) -> Result<Budget, String> {
    apply(b.clone(), &action)
}

fn category(id: &str, group: &str, hidden: bool) -> Category {
    let mut c = Category { extra: Default::default(), id: id.into(), name: id.into(), group: group.into(), target: 0 };
    if hidden { c.extra.insert("hidden".into(), json!(true)); }
    c
}

/// The sample with Living (Food), Bills (Rent), an empty group Later in the saved order, and Fun,
/// whose only category is hidden and which the saved order doesn't name.
fn grouped() -> Budget {
    let mut b = crate::test_support::sample();
    b.categories.push(category("rent", "Bills", false));
    b.categories.push(category("arcade", "Fun", true));
    b.extra.insert("groupOrder".into(), json!(["Bills", "Later", "Living", "Hidden categories"]));
    b
}

fn order(b: &Budget) -> Vec<String> {
    serde_json::from_value(b.extra["groupOrder"].clone()).unwrap()
}

#[test]
fn add_group_appends_to_the_full_order_and_refuses_taken_names() {
    let b = grouped();
    let added = run(&b, json!({"type": "addGroup", "name": "  Trips "})).unwrap();
    // The saved order, every group a category has, then the new one; the heading is no group.
    assert_eq!(order(&added), ["Bills", "Later", "Living", "Credit Card Payments", "Fun", "Trips"]);
    for taken in ["Later", "Fun", "Living"] {
        assert_eq!(run(&b, json!({"type": "addGroup", "name": taken})).unwrap_err(), format!("There is already a group called {taken}."));
    }
    assert_eq!(run(&b, json!({"type": "addGroup", "name": "  "})).unwrap_err(), "Enter a group name.");
    assert!(run(&b, json!({"type": "addGroup", "name": "x".repeat(201)})).is_err());
    // The hidden categories' heading is the phones' key for them: no group takes it, nor a rename.
    let reserved = "The name Hidden categories is kept for the list of hidden categories. Choose another name.";
    assert_eq!(run(&b, json!({"type": "addGroup", "name": "Hidden categories"})).unwrap_err(), reserved);
    assert_eq!(run(&b, json!({"type": "renameGroup", "from": "Bills", "to": "Hidden categories"})).unwrap_err(), reserved);
}

#[test]
fn delete_group_counts_hidden_members_and_needs_a_target() {
    let b = grouped();
    // Fun's only category is hidden: it still needs somewhere to go.
    let refused = "Choose a group to move its categories to.";
    assert_eq!(run(&b, json!({"type": "deleteGroup", "name": "Fun"})).unwrap_err(), refused);
    assert_eq!(run(&b, json!({"type": "deleteGroup", "name": "Fun", "moveTo": "Fun"})).unwrap_err(), refused);
    assert_eq!(run(&b, json!({"type": "deleteGroup", "name": "Fun", "moveTo": "Nowhere"})).unwrap_err(), refused);
    let moved = run(&b, json!({"type": "deleteGroup", "name": "Fun", "moveTo": "Bills"})).unwrap();
    let arcade = moved.categories.iter().find(|c| c.id == "arcade").unwrap();
    assert_eq!((arcade.group.as_str(), arcade.extra.get("hidden")), ("Bills", Some(&json!(true))));
    assert_eq!(order(&moved), ["Bills", "Later", "Living", "Credit Card Payments"]);
    // Into an empty group, which then shows.
    let into_empty = run(&b, json!({"type": "deleteGroup", "name": "Bills", "moveTo": "Later"})).unwrap();
    assert_eq!(into_empty.categories.iter().find(|c| c.id == "rent").unwrap().group, "Later");
    assert!(!order(&into_empty).contains(&"Bills".to_owned()));
}

#[test]
fn delete_empty_group_drops_it_from_the_order() {
    let b = grouped();
    let deleted = run(&b, json!({"type": "deleteGroup", "name": "Later"})).unwrap();
    assert_eq!(order(&deleted), ["Bills", "Living", "Credit Card Payments", "Fun"]);
    assert_eq!(deleted.categories, b.categories);
    // A group gone already (another device deleted it) is left so.
    let again = run(&deleted, json!({"type": "deleteGroup", "name": "Later"})).unwrap();
    assert_eq!(again, deleted);
}

#[test]
fn budget_settings_validate_and_merge_number_format() {
    let mut b = crate::test_support::sample();
    b.extra.insert("numberFormat".into(), json!({"decimal": ".", "group": ",", "symbol": "after", "minus": "parentheses"}));
    let set = run(&b, json!({"type": "setBudgetSettings", "name": "  Home ", "currency": "EUR", "dateFormat": "dmy",
        "numberFormat": {"decimal": ",", "group": "."}})).unwrap();
    assert_eq!((set.name.as_str(), set.currency.as_str(), &set.extra["dateFormat"]), ("Home", "EUR", &json!("dmy")));
    // Merged: the symbol and a key another app keeps stay.
    assert_eq!(set.extra["numberFormat"], json!({"decimal": ",", "group": ".", "symbol": "after", "minus": "parentheses"}));
    // Only what's given changes.
    let symbol = run(&set, json!({"type": "setBudgetSettings", "numberFormat": {"symbol": "none"}})).unwrap();
    assert_eq!(symbol.extra["numberFormat"]["symbol"], "none");
    assert_eq!((symbol.name.as_str(), &symbol.extra["numberFormat"]["decimal"]), ("Home", &json!(",")));
    let formats = "Choose one of the date and number formats offered.";
    for bad in [json!({"dateFormat": "ymd"}), json!({"numberFormat": {"decimal": ";"}}), json!({"numberFormat": {"group": ","}}),
        json!({"numberFormat": {"symbol": "left"}}), json!({"numberFormat": {"spacing": "x"}}), json!({"numberFormat": "comma"})] {
        let mut action = bad.clone();
        action["type"] = json!("setBudgetSettings");
        assert_eq!(run(&set, action).unwrap_err(), formats, "{bad}");
    }
    for bad in [json!({"name": " "}), json!({"name": "x".repeat(201)}), json!({"currency": "eur"}), json!({"currency": "EURO"})] {
        let mut action = bad.clone();
        action["type"] = json!("setBudgetSettings");
        assert_eq!(run(&b, action).unwrap_err(), "Invalid budget name or currency.", "{bad}");
    }
    // A space between thousands, and none.
    for group in [" ", "'", ""] {
        let spaced = run(&b, json!({"type": "setBudgetSettings", "numberFormat": {"group": group}})).unwrap();
        assert_eq!(spaced.extra["numberFormat"]["group"], group);
    }
}

#[test]
fn flag_names_trim_cap_remove_and_keep_unknown() {
    let mut b = crate::test_support::sample();
    b.extra.insert("flagNames".into(), json!({"red": "Tax", "teal": "Another app's"}));
    let named = run(&b, json!({"type": "setBudgetSettings", "flagNames": {"blue": "  Reimburse  ", "green": "x".repeat(50)}})).unwrap();
    assert_eq!(named.extra["flagNames"], json!({"red": "Tax", "teal": "Another app's", "blue": "Reimburse", "green": "x".repeat(40)}));
    // An empty name gives the colour its own back.
    let cleared = run(&named, json!({"type": "setBudgetSettings", "flagNames": {"blue": " ", "green": null, "red": ""}})).unwrap();
    assert_eq!(cleared.extra["flagNames"], json!({"teal": "Another app's"}));
    // With no names left, the key goes.
    let mut only = crate::test_support::sample();
    only.extra.insert("flagNames".into(), json!({"red": "Tax"}));
    assert!(!run(&only, json!({"type": "setBudgetSettings", "flagNames": {"red": ""}})).unwrap().extra.contains_key("flagNames"));
    assert_eq!(run(&b, json!({"type": "setBudgetSettings", "flagNames": {"teal": "Mine"}})).unwrap_err(), "Choose a flag colour to name.");
}

/// Checking and Card, with a closed Savings account.
fn banked() -> Budget {
    let mut b = crate::test_support::sample();
    b.accounts.push(Account { extra: Default::default(), id: "savings".into(), name: "Savings".into(), kind: AccountKind::Cash, opening_balance: 0, archived: true });
    b
}

fn link(b: &Budget, id: &str) -> Option<Value> {
    b.accounts.iter().find(|a| a.id == id).unwrap().extra.get("simplefin").cloned()
}

#[test]
fn bank_link_keeps_last_sync_for_the_same_account_and_clears_other_links() {
    let mut b = banked();
    b.accounts[0].extra.insert("simplefin".into(), json!({"id": "sf-1", "from": "2026-09-01", "lastSync": "2026-10-10", "flipSigns": false}));
    let relinked = run(&b, json!({"type": "setBankLink", "accountId": "cash", "bankId": "sf-1", "from": "2026-08-01", "flipSigns": true})).unwrap();
    assert_eq!(link(&relinked, "cash"), Some(json!({"id": "sf-1", "from": "2026-08-01", "lastSync": "2026-10-10", "flipSigns": true})));
    // Linking it to another account moves the link: one budget account per bank account, a new start.
    let moved = run(&relinked, json!({"type": "setBankLink", "accountId": "card", "bankId": "sf-1", "from": "2026-10-01",
        "name": "Visa", "org": "Bank"})).unwrap();
    assert_eq!(link(&moved, "cash"), None, "the key goes, it isn't set to null");
    assert_eq!(link(&moved, "card"), Some(json!({"id": "sf-1", "from": "2026-10-01", "name": "Visa", "org": "Bank"})));
    // Another bank account replaces the account's own link.
    let other = run(&b, json!({"type": "setBankLink", "accountId": "cash", "bankId": "sf-2", "from": "2026-10-01"})).unwrap();
    assert_eq!(link(&other, "cash"), Some(json!({"id": "sf-2", "from": "2026-10-01"})));
}

#[test]
fn unlink_bank_unlinks_every_account() {
    let mut b = banked();
    for (i, bank) in [(0, "sf-1"), (1, "sf-1"), (2, "sf-2")] {
        b.accounts[i].extra.insert("simplefin".into(), json!({"id": bank, "from": "2026-09-01"}));
    }
    let unlinked = run(&b, json!({"type": "unlinkBank", "bankId": "sf-1"})).unwrap();
    assert_eq!((link(&unlinked, "cash"), link(&unlinked, "card")), (None, None));
    assert!(link(&unlinked, "savings").is_some());
    assert_eq!(unlinked.transactions, b.transactions);
    // Nothing linked to it any more: no change.
    assert_eq!(run(&unlinked, json!({"type": "unlinkBank", "bankId": "sf-1"})).unwrap(), unlinked);
}

#[test]
fn unlink_holdings_drops_the_key_when_empty() {
    let mut b = banked();
    b.extra.insert("investments".into(), json!([{"accountId": "cash", "positions": []}, {"accountId": "card", "positions": []}]));
    let one = run(&b, json!({"type": "unlinkHoldings", "accountId": "cash"})).unwrap();
    assert_eq!(one.extra["investments"], json!([{"accountId": "card", "positions": []}]));
    let none = run(&one, json!({"type": "unlinkHoldings", "accountId": "card"})).unwrap();
    assert!(!none.extra.contains_key("investments"));
}

#[test]
fn unknown_and_wrong_ids_are_refused() {
    let b = banked();
    let refused = |action: Value| run(&b, action).unwrap_err();
    assert_eq!(refused(json!({"type": "setBankLink", "accountId": "missing", "bankId": "sf-1", "from": "2026-10-01"})), "Choose an account.");
    assert_eq!(refused(json!({"type": "setBankLink", "accountId": "savings", "bankId": "sf-1", "from": "2026-10-01"})), "Choose an account.", "a closed account");
    assert_eq!(refused(json!({"type": "setBankLink", "accountId": "cash", "bankId": "", "from": "2026-10-01"})), "Invalid bank identifiers");
    assert_eq!(refused(json!({"type": "setBankLink", "accountId": "cash", "bankId": "sf-1", "from": "2026-02-30"})), "Invalid date");
    assert_eq!(refused(json!({"type": "unlinkBank", "bankId": ""})), "Invalid bank identifiers");
    assert_eq!(refused(json!({"type": "unlinkHoldings", "accountId": "missing"})), "Account not found.");
    assert!(run(&b, json!({"type": "deleteGroup"})).is_err());
    assert!(run(&b, json!({"type": "addGroup"})).is_err());
}

#[test]
fn backfill_is_explicit_persists_through_reopen_and_never_steals_an_existing_link() {
    let mut b = banked();
    let metadata = json!({"id":"sf-1","from":"2026-08-01","lastSync":"2026-10-10","org":"Bank","flipSigns":true,"future":7});
    b.accounts[0].extra.insert("simplefin".into(), metadata.clone());
    let mut action = json!({"type":"setBankLink","accountId":"cash","bankId":"sf-1","from":"2026-08-01"});
    let updated = run(&b, action.clone()).unwrap();
    assert_eq!(link(&updated, "cash"), Some(metadata));
    action["backfill"] = json!(true);
    let backfill = run(&b, action.clone()).unwrap();
    let restored: Budget = serde_json::from_slice(&serde_json::to_vec(&backfill).unwrap()).unwrap();
    assert_eq!(link(&restored, "cash"), Some(json!({"id":"sf-1","from":"2026-08-01","org":"Bank","flipSigns":true,"future":7})));
    action["accountId"] = json!("card");
    action["requireUnlinked"] = json!(true);
    assert!(run(&restored, action).is_err());
    assert!(link(&restored, "card").is_none());
}
