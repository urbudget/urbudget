//! Replacement and conversion (Request 35, plan 3.5): checks A10, A14, A27, A28 and X04.
use super::*;
use crate::domain::{validate, Transaction};
use crate::patch::Patch;
use crate::workflows;

fn tx(id: &str, date: &str, account: &str, splits: Value) -> Transaction {
    let amount: i64 = splits.as_array().unwrap().iter().map(|s| s["amount"].as_i64().unwrap()).sum();
    serde_json::from_value(json!({"id": id, "date": date, "accountId": account, "payee": "Cafe", "memo": "",
        "amount": amount, "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null})).unwrap()
}
/// A27's budget: $25 assigned to Coffee, $40 charged to it on the card, $475 assigned to Food &
/// Drinks and no other activity; Coffee also has a schedule, a rule and a payee default.
fn coffee() -> Budget {
    let mut b: Budget = serde_json::from_value(json!({
        "accounts": [
            {"id": "cash", "name": "Cash", "kind": "cash", "openingBalance": 100000, "archived": false},
            {"id": "card", "name": "Card", "kind": "credit", "openingBalance": 0, "archived": false}
        ],
        "categories": [
            {"id": "food", "name": "Food & Drinks", "group": "Living", "target": 0},
            {"id": "coffee", "name": "Coffee", "group": "Living", "target": 0},
            {"id": "card-payment", "name": "Card", "group": "Credit Card Payments", "target": 0, "paymentAccountId": "card"}
        ],
        "assignments": [
            {"month": "2026-10", "categoryId": "coffee", "amount": 2500},
            {"month": "2026-10", "categoryId": "food", "amount": 47500}
        ],
        "transactions": [],
        "schemaVersion": 2,
        "name": "Replacement",
        "currency": "USD"
    })).unwrap();
    b.extra.insert("calculationAsOfMonth".into(), json!("2026-10"));
    b.transactions.push(tx("latte", "2026-10-10", "card", json!([{"categoryId": "coffee", "amount": -4000}])));
    b.extra.insert("schedules".into(), json!([{"id": "weekly", "nextDate": "2026-11-02", "anchorDate": "2026-11-02", "frequency": "weekly",
        "paused": false, "transaction": tx("t", "2026-11-02", "card", json!([{"categoryId": "coffee", "amount": -500}]))}]));
    b.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "cafe", "payee": "Cafe", "categoryId": "coffee"},
        {"id": "f", "match": "market", "payee": "Market", "categoryId": "food"}]));
    b.extra.insert("payees".into(), json!([{"id": "p", "name": "Cafe", "categoryId": "coffee"}]));
    validate(&b).unwrap();
    b
}
fn act(b: Budget, action: Value) -> Result<Budget, String> {
    workflows::apply(b, &action)
}
fn row(b: &Budget, month: &str, id: &str) -> (i64, i64) {
    let s = crate::engine::calculate_at(b, month, month).unwrap();
    let c = s.categories.iter().find(|c| c.id == id).unwrap();
    (c.assigned, c.available)
}
fn reserved(b: &Budget) -> i64 {
    row(b, "2026-10", "card-payment").1
}
fn keep(mode: &str, id: &str) -> Value {
    json!({"mode": mode, "id": id})
}
fn convert(b: &Budget, mut action: Value) -> Result<Budget, String> {
    let shown = crate::commands::read(b, "categoryReplacementPreview", &action).unwrap();
    if let Some(error) = shown["error"].as_str() {
        return Err(error.to_owned());
    }
    action["type"] = json!("deleteCategory");
    action["confirmedPreviewKey"] = shown["previewKey"].clone();
    act(b.clone(), action)
}
fn child(b: &Budget, id: &str) -> Option<String> {
    b.transactions.iter().find(|t| t.id == id).and_then(|t| child_of(&t.splits[0]).map(str::to_owned))
}

/// A27: both replacements give $500 assigned, $460 available and $40 reserved (up from $25);
/// only the conversion makes a Coffee path; undo restores both categories and the $25.
#[test]
fn replacing_funded_coffee_moves_the_money_the_same_way_with_or_without_the_label() {
    let b = coffee();
    assert_eq!(reserved(&b), 2500);
    let plain = act(b.clone(), json!({"type": "deleteCategory", "id": "coffee", "replacement": "food"})).unwrap();
    let kept = convert(&b, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("create", "sc-coffee")})).unwrap();
    for after in [&plain, &kept] {
        assert_eq!(row(after, "2026-10", "food"), (50000, 46000));
        assert_eq!(reserved(after), 4000);
        assert!(!after.categories.iter().any(|c| c.id == "coffee"));
    }
    assert_eq!(child(&plain, "latte"), None);
    assert_eq!(child(&kept, "latte").as_deref(), Some("sc-coffee"));
    assert_eq!(kept.extra[KEY], json!([{"id": "sc-coffee", "categoryId": "food", "name": "Coffee"}]));
    assert_eq!(kept.extra["schedules"][0]["transaction"]["splits"][0][REFERENCE], "sc-coffee");
    assert_eq!(kept.extra["payeeRules"][0], json!({"id": "r", "match": "cafe", "payee": "Cafe", "categoryId": "food", "subcategoryId": "sc-coffee"}));
    // The rule the replacement had already isn't relabelled.
    assert_eq!(kept.extra["payeeRules"][1].get(REFERENCE), None);
    assert_eq!(kept.extra["payees"][0][REFERENCE], "sc-coffee");
    // The preview's figures, month by month, are the plain replacement's.
    let shown = crate::commands::read(&b, "categoryReplacementPreview", &json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("create", "sc-coffee")})).unwrap();
    assert_eq!(shown["sameAsPlain"], true);
    assert_eq!(shown["counts"]["labeled"], 1);
    let october = shown["months"].as_array().unwrap().iter().find(|m| m["month"] == "2026-10").unwrap();
    assert_eq!((october["before"]["reserved"].as_i64(), october["after"]["reserved"].as_i64()), (Some(2500), Some(4000)));
    assert_eq!((october["before"]["source"].as_i64(), october["after"]["replacement"].as_i64()), (Some(-1500), Some(46000)));
    // Undo is one patch back.
    let mut undone = kept.clone();
    Patch::diff(&kept, &b).apply(&mut undone);
    assert_eq!(row(&undone, "2026-10", "coffee"), (2500, -1500));
    assert_eq!(reserved(&undone), 2500);
    assert!(undone.extra.get(KEY).is_none_or(|v| v.as_array().is_some_and(|l| l.is_empty())));
    // A purchase the replacement had already stays its own.
    let mut with_own = b.clone();
    with_own.transactions.push(tx("bread", "2026-10-11", "cash", json!([{"categoryId": "food", "amount": -300}])));
    let kept = convert(&with_own, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("create", "sc-coffee")})).unwrap();
    assert_eq!(child(&kept, "bread"), None);
}

/// A28: reuse an active child with the name, restore an archived one, a different name, and the
/// refusals; a stale or missing confirmation changes nothing.
#[test]
fn conversion_reuses_restores_or_names_and_refuses_what_it_cannot_do() {
    let mut b = coffee();
    b.extra.insert(KEY.into(), json!([{"id": "sc-c", "categoryId": "food", "name": "coffee"}, {"id": "sc-old", "categoryId": "food", "name": "Old", "archived": true}]));
    let shown = crate::commands::read(&b, "categoryReplacementPreview", &json!({"id": "coffee", "replacement": "food"})).unwrap();
    assert_eq!(shown["sameName"], json!([{"id": "sc-c", "name": "coffee", "archived": false}]));
    assert!(convert(&b, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("create", "sc-new")})).unwrap_err().contains("already has a subcategory"));
    let reused = convert(&b, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("reuse", "sc-c")})).unwrap();
    assert_eq!(child(&reused, "latte").as_deref(), Some("sc-c"));
    let restored = convert(&b, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("restore", "sc-old")})).unwrap();
    assert_eq!(child(&restored, "latte").as_deref(), Some("sc-old"));
    assert!(restored.extra[KEY][1].get("archived").is_none());
    assert!(convert(&b, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("reuse", "sc-old")})).is_err());
    let named = convert(&b, json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": {"mode": "create", "id": "sc-cafe", "name": "Café"}})).unwrap();
    assert_eq!(named.extra[KEY][2]["name"], "Café");
    // A source with subcategories, a payment category or Unassigned as the destination.
    let mut parent = coffee();
    parent.extra.insert(KEY.into(), json!([{"id": "sc-x", "categoryId": "coffee", "name": "Espresso", "archived": true}]));
    for (budget, replacement) in [(&parent, json!("food")), (&b, json!("card-payment")), (&b, json!("__rta")), (&b, Value::Null)] {
        let action = json!({"type": "deleteCategory", "id": "coffee", "replacement": replacement, "keepAsSubcategory": keep("create", "sc-n")});
        assert!(act(budget.clone(), action).is_err(), "{replacement}");
    }
    let shown = crate::commands::read(&parent, "categoryReplacementPreview", &json!({"id": "coffee", "replacement": "food"})).unwrap();
    assert_eq!(shown["keepOffered"], false);
    // Missing or stale consent.
    let action = json!({"type": "deleteCategory", "id": "coffee", "replacement": "food", "keepAsSubcategory": {"mode": "create", "id": "sc-n", "name": "Brew"}});
    assert!(act(b.clone(), action.clone()).unwrap_err().starts_with(crate::edit_review::STALE_PREVIEW));
    let key = crate::commands::read(&b, "categoryReplacementPreview", &action).unwrap()["previewKey"].clone();
    let mut moved = b.clone();
    moved.transactions.push(tx("mocha", "2026-10-12", "card", json!([{"categoryId": "coffee", "amount": -600}])));
    let mut confirmed = action.clone();
    confirmed["confirmedPreviewKey"] = key.clone();
    assert!(act(moved, confirmed.clone()).unwrap_err().starts_with(crate::edit_review::STALE_PREVIEW));
    assert!(act(b, confirmed).is_ok());
}

/// A14: a category used only by a schedule, a subcategory or a payee default is never deleted
/// as unused; an explicit replacement clears those references in one edit.
#[test]
fn a_category_used_only_by_plans_or_defaults_is_not_deleted_as_unused() {
    let mut b = coffee();
    b.transactions.clear();
    b.assignments.retain(|a| a.category_id != "coffee");
    let only = |keep: &str| {
        let mut b = b.clone();
        if keep != "schedules" { b.extra.remove("schedules"); }
        if keep != "payees" { b.extra.remove("payees"); }
        b.extra.remove("payeeRules");
        if keep == "definition" { b.extra.insert(KEY.into(), json!([{"id": "sc-e", "categoryId": "coffee", "name": "Espresso"}])); }
        b
    };
    for what in ["schedules", "payees", "definition"] {
        let b = only(what);
        assert!(act(b.clone(), json!({"type": "deleteCategory", "id": "coffee"})).unwrap_err().contains("still used"), "{what}");
        let cleared = act(b, json!({"type": "deleteCategory", "id": "coffee", "replacement": null})).unwrap();
        assert!(!cleared.categories.iter().any(|c| c.id == "coffee"));
        assert!(cleared.extra.get(KEY).is_none_or(|l| l.as_array().unwrap().is_empty()), "{what}");
        for key in ["schedules", "payees"] {
            assert!(!serde_json::to_string(&cleared.extra.get(key)).unwrap().contains("coffee"), "{what} {key}");
        }
    }
    // Unused (an empty assignment holds nothing): deleted without a replacement.
    let mut unused = only("none");
    unused.assignments.push(crate::domain::Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "coffee".into(), amount: 0 });
    let gone = act(unused, json!({"type": "deleteCategory", "id": "coffee"})).unwrap();
    assert!(!gone.assignments.iter().any(|a| a.category_id == "coffee"));
    // A loan's category without a payoff plan funding it follows the replacement, or is unpaired.
    let mut loan = only("none");
    loan.extra.insert("loans".into(), json!([{"accountId": "card", "categoryId": "coffee", "annualRateBasisPoints": 0, "monthlyPayment": 0, "monthlyFees": 0}]));
    assert!(act(loan.clone(), json!({"type": "deleteCategory", "id": "coffee"})).is_err());
    let moved = act(loan.clone(), json!({"type": "deleteCategory", "id": "coffee", "replacement": "food"})).unwrap();
    assert_eq!(moved.extra["loans"][0]["categoryId"], "food");
    let unpaired = act(loan, json!({"type": "deleteCategory", "id": "coffee", "replacement": "__rta"})).unwrap();
    assert_eq!(unpaired.extra["loans"][0]["categoryId"], "");
}

/// A10: deleting a parent with children into another category leaves no stale or crossed pairs.
#[test]
fn deleting_a_parent_with_children_leaves_no_crossed_pairs() {
    let mut b = coffee();
    b.extra.insert(KEY.into(), json!([{"id": "sc-e", "categoryId": "coffee", "name": "Espresso"}, {"id": "sc-g", "categoryId": "food", "name": "Groceries"}]));
    b.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!("sc-e"));
    b.extra["payeeRules"][0][REFERENCE] = json!("sc-e");
    b.extra["schedules"][0]["transaction"]["splits"][0][REFERENCE] = json!("sc-e");
    validate(&b).unwrap();
    let after = act(b.clone(), json!({"type": "deleteCategory", "id": "coffee", "replacement": "food"})).unwrap();
    assert_eq!(child(&after, "latte"), None);
    assert_eq!(after.extra[KEY], json!([{"id": "sc-g", "categoryId": "food", "name": "Groceries"}]));
    assert!(!serde_json::to_string(&after.extra).unwrap().contains("sc-e"));
    assert_eq!(row(&after, "2026-10", "food"), (50000, 46000));
    let mut undone = after.clone();
    Patch::diff(&after, &b).apply(&mut undone);
    assert_eq!(undone.extra[KEY], b.extra[KEY]);
    assert_eq!(child(&undone, "latte").as_deref(), Some("sc-e"));
}

/// X04: a category funding a loan's payoff plan, with a rule and a reconciled purchase. The
/// loan's disposition is chosen; its payments keep their evidence; a reconciled purchase only
/// gets the label.
#[test]
fn a_funded_loan_category_needs_a_choice_and_keeps_its_payments_as_paid() {
    use crate::loan_records::tests::{plan, planned, transfer};
    let mut b = planned(plan());
    b.transactions.push(transfer("pay", "2026-10-20", 35000));
    let mut bought = tx("oil", "2026-10-05", "cash", json!([{"categoryId": "auto", "amount": -2000}]));
    bought.status = crate::domain::Cleared::Reconciled;
    b.transactions.push(bought);
    b.categories.push(Category { extra: Default::default(), id: "car-costs".into(), name: "Car costs".into(), group: "Bills".into(), target: 0 });
    b.extra.insert("payeeRules".into(), json!([{"id": "r", "match": "garage", "payee": "Garage", "categoryId": "auto"}]));
    validate(&b).unwrap();
    let base = json!({"id": "auto", "replacement": "car-costs", "keepAsSubcategory": keep("create", "sc-auto")});
    let shown = crate::commands::read(&b, "categoryReplacementPreview", &base).unwrap();
    assert_eq!((shown["fundedLoans"].clone(), shown["replacementTarget"].clone()), (json!(["car"]), json!("none")));
    assert!(shown["error"].as_str().unwrap().contains("payoff plan"));
    let mut moved = base.clone();
    moved["loans"] = json!("move");
    let after = convert(&b, moved.clone()).unwrap();
    let goal = &after.categories.iter().find(|c| c.id == "car-costs").unwrap().extra["goal"];
    assert_eq!(goal, &json!({"goal_type": "LOAN", "loanAccountIds": ["car"]}));
    assert_eq!(after.extra["loans"][0]["categoryId"], "car-costs");
    assert_eq!(child(&after, "pay"), None);
    assert_eq!(child(&after, "oil").as_deref(), Some("sc-auto"));
    assert_eq!(after.extra["payeeRules"][0][REFERENCE], "sc-auto");
    // A replacement with its own target, or funding another loan, needs its own consent.
    let mut own = b.clone();
    let costs = own.categories.iter_mut().find(|c| c.id == "car-costs").unwrap();
    costs.target = 10000;
    // Request 59: a change from a later month goes with the target the loans' goal replaces.
    costs.extra.insert(crate::target_changes::KEY.into(), json!([{"from": "2027-01", "target": 12000}]));
    assert!(convert(&own, moved.clone()).unwrap_err().contains("target of its own"));
    let mut relinked = moved.clone();
    relinked["relinkTarget"] = json!(true);
    let after = convert(&own, relinked).unwrap();
    let costs = after.categories.iter().find(|c| c.id == "car-costs").unwrap();
    assert_eq!((costs.target, costs.extra.get(crate::target_changes::KEY)), (0, None));
    // Unlinking keeps the loan and stops funding it from a category.
    let mut unlinked = base.clone();
    unlinked["loans"] = json!("unlink");
    let after = convert(&b, unlinked).unwrap();
    assert_eq!((after.extra["loans"][0]["categoryId"].clone(), after.extra["loans"][0]["payoffPlan"]["fundFromCategory"].clone()), (json!(""), json!(false)));
}

fn assigned_in(b: &Budget, month: &str) -> i64 {
    b.assignments.iter().filter(|a| a.month == month).map(|a| a.amount).sum()
}

/// A28 through sync (brief 01 wave 3): a conversion on one device merges with the other
/// device's edits made meanwhile. Unrelated edits and a rule's other fields merge in; a new
/// purchase on Coffee there keeps Coffee for it; a different October plan there is one choice of
/// whole month. No answer assigns money twice, and the result validates and converges.
#[test]
fn a28_a_conversion_merges_with_the_other_devices_edits_without_assigning_twice() {
    use crate::sync_merge::{merge, merge_reviewed, Choices, ReviewedChoice, ReviewedChoices};
    let base = coffee();
    let action = json!({"id": "coffee", "replacement": "food", "keepAsSubcategory": keep("create", "sc-coffee")});
    let converted = convert(&base, action).unwrap();
    // Elsewhere: the budget renamed and the Cafe rule's match edited.
    let mut other = base.clone();
    other.name = "Shared".into();
    other.extra.get_mut("payeeRules").unwrap()[0]["match"] = json!("cafe ");
    let merged = merge(Some(&base), &converted, &other, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let m = &merged.budget;
    assert_eq!(m.name, "Shared");
    assert_eq!(m.extra["payeeRules"][0], json!({"id": "r", "match": "cafe ", "payee": "Cafe", "categoryId": "food", "subcategoryId": "sc-coffee"}));
    assert!(!m.categories.iter().any(|c| c.id == "coffee"));
    assert_eq!((row(m, "2026-10", "food"), child(m, "latte").as_deref()), ((50000, 46000), Some("sc-coffee")));
    assert_eq!((assigned_in(m, "2026-10"), m.schema_version), (50000, 3));
    validate(m).unwrap();
    assert!(merge(Some(m), m, m, &Choices::new()).unwrap().conflicts.is_empty(), "converges");

    // A purchase on Coffee there: Coffee stays for it, with nothing assigned; October's total too.
    let mut spent = base.clone();
    spent.transactions.push(tx("mocha", "2026-10-12", "card", json!([{"categoryId": "coffee", "amount": -600}])));
    let merged = merge(Some(&base), &converted, &spent, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let m = &merged.budget;
    assert!(m.categories.iter().any(|c| c.id == "coffee"), "kept for the new purchase");
    assert_eq!((row(m, "2026-10", "coffee").0, row(m, "2026-10", "food").0, assigned_in(m, "2026-10")), (0, 50000, 50000));
    assert_eq!(child(m, "latte").as_deref(), Some("sc-coffee"));
    validate(m).unwrap();

    // Five more for Coffee there: October is one choice of whole plan; neither answer doubles it.
    let mut funded = base.clone();
    funded.assignments.iter_mut().find(|a| a.category_id == "coffee").unwrap().amount = 3000;
    let merged = merge_reviewed(Some(&base), &converted, &funded, &ReviewedChoices::new()).unwrap();
    assert_eq!(merged.conflicts.len(), 1, "{:?}", merged.conflicts);
    for (answer, total) in [("local", 50000), ("cloud", 50500)] {
        let answers: ReviewedChoices = merged.conflicts.iter()
            .map(|c| (c.key.clone(), ReviewedChoice { side: answer.into(), fingerprint: c.fingerprint.clone() })).collect();
        let resolved = merge_reviewed(Some(&base), &converted, &funded, &answers).unwrap();
        assert!(resolved.conflicts.is_empty(), "{answer}");
        assert_eq!(assigned_in(&resolved.budget, "2026-10"), total, "{answer}");
        validate(&resolved.budget).unwrap();
    }
}

/// A28's cancel and redo, in the store (brief 01 wave 3): a preview that isn't applied changes
/// nothing; the conversion is one edit, so Undo restores Coffee with its $25 and Redo makes the
/// same conversion again, with no new consent asked for a history step.
#[test]
fn a28_cancel_changes_nothing_and_undo_and_redo_move_the_whole_conversion() {
    use crate::commands::Step;
    let base = coffee();
    let dir = tempfile::tempdir().unwrap();
    let mut store = crate::store::Store::open_budget(&dir.path().join("budget.sqlite3"), "b").unwrap();
    let token = store.status().unwrap().token;
    let token = store.save(&base, &token).unwrap().token;
    let mut action = json!({"type": "deleteCategory", "id": "coffee", "replacement": "food", "keepAsSubcategory": keep("create", "sc-coffee")});
    // Cancel: the preview is read and closed. It's of this month, as the workflow step runs.
    let shown = store.read_draft(None, |b| {
        let mut b = b.clone();
        b.extra.insert("calculationAsOfMonth".into(), json!(crate::engine::current_month()));
        crate::commands::read(&b, "categoryReplacementPreview", &action)
    }).unwrap();
    assert_eq!(store.status().unwrap().token, token);
    assert_eq!(store.saved().unwrap().0, base);
    // Confirmed: one edit.
    action["confirmedPreviewKey"] = shown["previewKey"].clone();
    let step: Step = serde_json::from_value(json!({"method": "workflow", "params": {"action": action}})).unwrap();
    // The budget's first subcategory: the review says it adopts the newer format, which needs no
    // approval (the owner's decision of 19 December 2026).
    let review = store.preview_steps(&token, vec![step.clone()], None).unwrap();
    assert!(review.approvals.is_empty());
    assert_eq!(review.upgrade.as_ref().map(|u| u.to), Some(3));
    let (edit, _) = store.edit_steps(&token, vec![step], "2026-10", None, None).unwrap();
    assert_eq!(edit.patch.schema_version, Some(3));
    let converted = store.saved().unwrap().0;
    assert_eq!((child(&converted, "latte").as_deref(), row(&converted, "2026-10", "food")), (Some("sc-coffee"), (50000, 46000)));
    // Undo: Coffee and its $25 come back, the label goes.
    let undone = store.edit_patch(&edit.status.token, edit.inverse).unwrap();
    let back = store.saved().unwrap().0;
    assert_eq!((row(&back, "2026-10", "coffee"), reserved(&back), child(&back, "latte")), ((2500, -1500), 2500, None));
    assert_eq!((&back.categories, &back.assignments, &back.transactions), (&base.categories, &base.assignments, &base.transactions));
    assert_eq!((&back.extra["payeeRules"], &back.extra["payees"], &back.extra["schedules"]), (&base.extra["payeeRules"], &base.extra["payees"], &base.extra["schedules"]));
    // Redo: the same conversion, no partial state.
    store.edit_patch(&undone.status.token, undone.inverse).unwrap();
    let again = store.saved().unwrap().0;
    assert_eq!((&again.categories, &again.assignments, &again.transactions, &again.extra), (&converted.categories, &converted.assignments, &converted.transactions, &converted.extra));
}

/// V-ios-month: the summary a client shows is of the calculation month, or of a later month the
/// change moves, never the rollover after it that `months` ends with. On 17 December that's
/// December, not January; and only the month itself shows the overspending a replacement covers.
#[test]
fn the_summary_is_of_the_calculation_month_not_the_rollover_after_it() {
    let preview = |b: &Budget, request: Value| crate::commands::read(b, "categoryReplacementPreview", &request).unwrap();
    let months = |shown: &Value| -> Vec<String> { shown["months"].as_array().unwrap().iter().map(|m| m["month"].as_str().unwrap().to_owned()).collect() };
    let b = coffee();
    let shown = preview(&b, json!({"id": "coffee", "replacement": "food"}));
    assert_eq!(months(&shown), ["2026-10", "2026-11"]);
    assert_eq!(shown["summaryMonth"], "2026-10");
    let figures = |shown: &Value, month: &str, key: &str| {
        let m = shown["months"].as_array().unwrap().iter().find(|m| m["month"] == month).unwrap().clone();
        (m["before"][key].as_i64().unwrap(), m["after"][key].as_i64().unwrap())
    };
    // October: Food covers Coffee's $15 overspending. November, the rollover, has none to cover.
    assert_eq!(figures(&shown, "2026-10", "overspending"), (-1500, 0));
    assert_eq!(figures(&shown, "2026-11", "overspending"), (0, 0));

    // 17 December, the history in October: December, with January only as its rollover.
    let mut december = b.clone();
    december.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    let shown = preview(&december, json!({"id": "coffee", "replacement": crate::category_replace::UNASSIGNED}));
    assert_eq!(shown["summaryMonth"], "2026-12");
    assert_eq!(months(&shown).last().map(String::as_str), Some("2027-01"));
    assert_eq!(figures(&shown, "2026-12", "readyToAssign").1 - figures(&shown, "2026-12", "readyToAssign").0, 2500, "Coffee's $25 goes back");

    // Money assigned to a later month: that month, the last the change moves.
    let mut ahead = december.clone();
    ahead.assignments.push(serde_json::from_value(json!({"month": "2027-02", "categoryId": "coffee", "amount": 1000})).unwrap());
    let shown = preview(&ahead, json!({"id": "coffee", "replacement": "food"}));
    assert_eq!(shown["summaryMonth"], "2027-02");
    assert_eq!(months(&shown).last().map(String::as_str), Some("2027-03"));

    // Nothing to move: no months, so no summary.
    let mut spare = b.clone();
    spare.categories.push(serde_json::from_value(json!({"id": "spare", "name": "Spare", "group": "Living", "target": 0})).unwrap());
    let shown = preview(&spare, json!({"id": "spare", "replacement": "food"}));
    assert_eq!((shown["months"].as_array().map(Vec::len), &shown["summaryMonth"]), (Some(0), &Value::Null));
}
