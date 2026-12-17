//! The accounting invariant over every shared fixture that carries a budget, through loan
//! writes, reimbursements and category replacement (plan section 11, Requests 35 and 36).
//! 03a's `definitions_and_child_metadata_never_change_any_figure` covers the subcategory cases
//! with its own figures; this closes the gaps: every fixture, synthetic labels on budgets that
//! have none, payee, rule and template children, the Forecast, occurrences, Quick assign and
//! loan reads, writes made on a labeled budget, reimbursements and replacement.
use super::*;
use crate::commands;
use crate::domain::{validate, Budget};
use crate::{engine, reimburse, workflows};
use serde_json::{json, Value};

const FIXTURES: &[(&str, &str)] = &[
    ("accounts", include_str!("../../../../../shared/fixtures/accounts.json")),
    ("investments-report", include_str!("../../../../../shared/fixtures/investments-report.json")),
    ("investments-report-legacy", include_str!("../../../../../shared/fixtures/investments-report-legacy.json")),
    ("loan-writes", include_str!("../../../../../shared/fixtures/loan-writes.json")),
    ("native-roundtrip", include_str!("../../../../../shared/fixtures/native-roundtrip.json")),
    ("patch-cases", include_str!("../../../../../shared/fixtures/patch-cases.json")),
    ("payee-choices", include_str!("../../../../../shared/fixtures/payee-choices.json")),
    ("subcategories", include_str!("../../../../../shared/fixtures/subcategories.json")),
];

/// Every object in the fixture that is a budget (it has accounts and transactions), by path.
fn budgets_in(path: String, v: &Value, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(o) => {
            if o.get("accounts").is_some_and(Value::is_array) && o.get("transactions").is_some_and(Value::is_array) {
                out.push((path.clone(), v.clone()));
            }
            for (k, x) in o {
                budgets_in(format!("{path}.{k}"), x, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                budgets_in(format!("{path}[{i}]"), x, out);
            }
        }
        _ => {}
    }
}

fn fixture(name: &str) -> Value {
    serde_json::from_str(FIXTURES.iter().find(|(n, _)| *n == name).unwrap().1).unwrap()
}

/// The subcategory fixture's cases are its budget with each case's transactions.
fn subcategory_case(name: &str) -> Budget {
    let f = fixture("subcategories");
    let mut raw = f["budget"].clone();
    raw["transactions"] = f["cases"][name]["transactions"].clone();
    serde_json::from_value(raw).unwrap()
}

#[test]
fn every_shared_fixture_budget_keeps_its_figures_without_and_with_labels() {
    let mut checked = 0;
    for (file, text) in FIXTURES {
        let mut found = vec![];
        budgets_in(file.to_string(), &serde_json::from_str(text).unwrap(), &mut found);
        assert!(!found.is_empty(), "{file} has no budget");
        for (path, raw) in found {
            let b: Budget = serde_json::from_value(raw).unwrap_or_else(|e| panic!("{path}: {e}"));
            // Fixtures that are deliberately refused stay out: the invariant is about figures.
            if validate(&b).is_err() {
                continue;
            }
            check(&path, &b);
            checked += 1;
        }
    }
    for case in ["A2", "A3", "A3cash", "A4"] {
        let b = subcategory_case(case);
        assert!(has_labels(&b), "{case} carries children");
        check(&format!("subcategories.cases.{case}"), &b);
        checked += 1;
    }
    // Every fixture file with a budget, its subcategory cases and the patch cases' both sides.
    assert!(checked >= 40, "only {checked} budgets checked");
}

#[test]
fn strip_and_label_touch_only_definitions_and_children() {
    let b = subcategory_case("A4");
    let plain = strip(&b);
    assert!(!has_labels(&plain));
    // Nothing else moved: the ledger, the payees and the schedules are the same.
    let mut back = serde_json::to_value(&b).unwrap();
    back.as_object_mut().unwrap().remove(KEY);
    for t in back["transactions"].as_array_mut().unwrap() {
        for s in t["splits"].as_array_mut().unwrap() {
            s.as_object_mut().unwrap().remove(REFERENCE);
        }
    }
    assert_eq!(back, serde_json::to_value(&plain).unwrap());
    // `label` adds to what is there and keeps existing choices.
    let labeled = label(&b);
    assert_eq!(strip(&labeled), plain);
    let receipt = labeled.transactions.iter().find(|t| t.id == "a4-receipt").unwrap();
    assert_eq!(receipt.splits[1].extra[REFERENCE], "sc-coffee");
    let ids: Vec<&str> = labeled.extra[KEY].as_array().unwrap().iter().filter_map(|d| d["id"].as_str()).collect();
    assert!(ids.contains(&"sc-groceries") && ids.iter().any(|id| id.starts_with(SYNTHETIC)));
    // Payee defaults, rules and template lines get choices too.
    let mut with_records = b.clone();
    with_records.extra.insert("payees".into(), json!([{"id": "p1", "name": "Market", "categoryId": "food"}, {"id": "p2", "name": "Bistro", "categoryId": "dining"}]));
    with_records.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "MKT", "payee": "Market", "categoryId": "food"}]));
    with_records.extra.insert("schedules".into(), json!([{"id": "s1", "nextDate": "2026-10-25", "anchorDate": "2026-10-25", "frequency": "monthly", "paused": false,
        "transaction": {"id": "s1-t", "date": "2026-10-25", "accountId": "cash", "payee": "Market", "memo": "", "amount": -700, "status": "uncleared",
            "splits": [{"categoryId": "food", "amount": -400}, {"categoryId": "dining", "amount": -300}], "transferAccountId": null, "transferStatus": null}}]));
    validate(&with_records).unwrap();
    let labeled = label(&with_records);
    validate(&labeled).unwrap();
    assert!(labeled.extra["payees"].as_array().unwrap().iter().any(|p| p.get(REFERENCE).is_some()));
    assert!(templates(&labeled).any(|s| s.get(REFERENCE).is_some()));
    assert_eq!(strip(&labeled), strip(&with_records));
    check("A4 with payees, rules and a schedule", &with_records);
}

/// Every loan-write case run on the fixture budget and on the same budget labeled: the same
/// writes succeed or fail, and each result has the same figures as its plain twin.
#[test]
fn loan_writes_on_a_labeled_budget_give_the_same_figures() {
    let f = fixture("loan-writes");
    for case in f["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut raw = f["budget"].clone();
        if let Some(ids) = case["schedules"].as_array() {
            raw["schedules"] = Value::Array(ids.iter().map(|id| f["schedules"][id.as_str().unwrap()].clone()).collect());
        }
        if let Some(list) = case["transactions"].as_array() {
            raw["transactions"].as_array_mut().unwrap().extend(list.iter().cloned());
        }
        for (key, target) in [("loan", "/loans/0"), ("plan", "/loans/0/payoffPlan")] {
            if let Some(changes) = case.get(key).and_then(Value::as_object) {
                let place = raw.pointer_mut(target).unwrap().as_object_mut().unwrap();
                for (k, v) in changes {
                    if v.is_null() { place.remove(k); } else { place.insert(k.clone(), v.clone()); }
                }
            }
        }
        let plain: Budget = serde_json::from_value(raw).unwrap();
        let (mut a, mut b) = (plain.clone(), label(&plain));
        for step in case["steps"].as_array().unwrap() {
            let method = step["method"].as_str().unwrap();
            let (x, y) = (commands::apply(a.clone(), method, &step["params"]), commands::apply(b.clone(), method, &step["params"]));
            assert_eq!(x.is_ok(), y.is_ok(), "{name}: {method} on the labeled budget: {:?} / {:?}", x.as_ref().err(), y.as_ref().err());
            if let (Ok(x), Ok(y)) = (x, y) {
                a = x.budget;
                b = y.budget;
            }
        }
        let mut scope = Scope::of(&a);
        scope.today = case["asOfDate"].as_str().unwrap().to_owned();
        assert_same_figures(name, &a, &b, &scope);
        assert_same_figures(name, &a, &strip(&b), &scope);
    }
}

/// A reimbursement of the A4 receipt gives each envelope the same back whether its lines name
/// children or not, as a new deposit and carved out of an existing one, and so does reversing it.
#[test]
fn reimbursements_give_each_envelope_the_same_back_with_or_without_children() {
    let labeled = subcategory_case("A4");
    let plain = strip(&labeled);
    let scope = Scope::of(&labeled);
    let new = |b: &Budget| reimburse::reimburse(b.clone(), serde_json::from_value(json!({"expenseId": "a4-receipt", "amount": 2500,
        "deposit": {"id": "back-1", "accountId": "cash", "date": "2026-10-20", "payee": "Market"}})).unwrap()).unwrap();
    let with_deposit = |b: &Budget| {
        let mut b = b.clone();
        b.transactions.push(serde_json::from_value(json!({"id": "pay-in", "date": "2026-10-21", "accountId": "cash", "payee": "Friend", "memo": "",
            "amount": 6000, "status": "cleared", "splits": [{"categoryId": null, "amount": 6000}], "transferAccountId": null, "transferStatus": null})).unwrap());
        validate(&b).unwrap();
        reimburse::reimburse(b, serde_json::from_value(json!({"expenseId": "a4-receipt", "amount": 5000, "existingId": "pay-in"})).unwrap()).unwrap()
    };
    for (what, x, y) in [("new deposit", new(&labeled), new(&plain)), ("carved deposit", with_deposit(&labeled), with_deposit(&plain))] {
        let ids = ["back-1", "pay-in"];
        assert_eq!(allocations(&x, &ids), allocations(&y, &ids), "{what}: grouped allocations");
        assert!(allocations(&x, &ids).get("food").is_some_and(|n| *n > 0), "{what}: Food gets money back");
        // Labeled and plain deposits differ in line count (one line per child), so per-line
        // detail rows aren't compared between them; every financial figure is.
        assert_same_outcomes(what, &x, &y, &scope);
        assert_same_figures(what, &x, &strip(&x), &scope);
        let id = if what == "new deposit" { "back-1" } else { "pay-in" };
        let (rx, ry) = (reimburse::reverse(x.clone(), id, "a4-receipt", None).unwrap(), reimburse::reverse(y.clone(), id, "a4-receipt", None).unwrap());
        // A carved deposit keeps its lines when unlinked (plan 8), so the same applies.
        assert_same_outcomes(&format!("{what} reversed"), &rx, &ry, &scope);
        assert_same_figures(&format!("{what} reversed"), &rx, &strip(&rx), &scope);
    }
}

/// A27's control with ordinary replacement: $25 assigned to Coffee and $40 charged to it on the
/// card, $475 assigned to Food & Drinks. Replacing Coffee with Food & Drinks gives $500
/// assigned, $460 available and $40 reserved for the card, up from $25, whether or not the
/// budget has definitions and children (on the moved purchase, a destination purchase, a payee
/// default, a rule and a template). Opt-in conversion (Keep as a subcategory) is brief 03b's and
/// not in this build; its comparison is listed as outstanding in reports/qa-tooling.md.
#[test]
fn ordinary_replacement_keeps_the_figures_and_the_a27_control() {
    let raw = json!({"schemaVersion": 2, "name": "A27", "currency": "USD",
        "accounts": [{"id": "cash", "name": "Cash", "kind": "cash", "openingBalance": 100000, "archived": false},
            {"id": "card", "name": "Card", "kind": "credit", "openingBalance": 0, "archived": false}],
        "categories": [{"id": "food", "name": "Food & Drinks", "group": "Everyday", "target": 0},
            {"id": "coffee", "name": "Coffee", "group": "Everyday", "target": 0},
            {"id": "card-payment", "name": "Card", "group": "Credit Card Payments", "target": 0, "paymentAccountId": "card"}],
        "assignments": [{"month": "2026-10", "categoryId": "coffee", "amount": 2500}, {"month": "2026-10", "categoryId": "food", "amount": 47500}],
        "transactions": [{"id": "latte", "date": "2026-10-09", "accountId": "card", "payee": "Cafe", "memo": "", "amount": -4000, "status": "cleared",
            "splits": [{"categoryId": "coffee", "amount": -4000}], "transferAccountId": null, "transferStatus": null}],
        "calculationAsOfMonth": "2026-10"});
    let plain: Budget = serde_json::from_value(raw).unwrap();
    validate(&plain).unwrap();
    let mut labeled = plain.clone();
    labeled.extra.insert(KEY.into(), json!([{"id": "sc-espresso", "categoryId": "coffee", "name": "Espresso"},
        {"id": "sc-groceries", "categoryId": "food", "name": "Groceries"}]));
    labeled.transactions[0].splits[0].extra.insert(REFERENCE.into(), json!("sc-espresso"));
    labeled.extra.insert("payees".into(), json!([{"id": "p1", "name": "Cafe", "categoryId": "coffee", REFERENCE: "sc-espresso"}]));
    labeled.extra.insert("payeeRules".into(), json!([{"id": "r1", "match": "CAFE", "payee": "Cafe", "categoryId": "coffee", REFERENCE: "sc-espresso"}]));
    validate(&labeled).unwrap();
    let scope = Scope::of(&plain);
    let coffee = |b: &Budget| engine::calculate_at(b, "2026-10", "2026-10").unwrap();
    let reserve = |s: &crate::domain::Summary| s.categories.iter().find(|c| c.id == "card-payment").unwrap().available;
    assert_eq!(reserve(&coffee(&plain)), 2500, "the control starts with $25 reserved");
    let replace = |b: &Budget| workflows::apply(b.clone(), &json!({"type": "deleteCategory", "id": "coffee", "replacement": "food"})).unwrap();
    let (x, y) = (replace(&labeled), replace(&plain));
    assert_same_figures("ordinary replacement", &x, &y, &scope);
    let s = coffee(&y);
    let food = s.categories.iter().find(|c| c.id == "food").unwrap();
    assert_eq!((food.assigned, food.available, reserve(&s)), (50000, 46000, 4000));
    // Ordinary replacement makes no Coffee path: the moved purchase is plain under the destination.
    assert!(x.transactions[0].splits[0].extra.get(REFERENCE).is_none_or(Value::is_null), "{:?}", x.transactions[0].splits[0]);
    // A pre-existing plain destination purchase stays plain.
    let mut with_plain = labeled.clone();
    with_plain.transactions.push(serde_json::from_value(json!({"id": "bread", "date": "2026-10-10", "accountId": "cash", "payee": "Bakery", "memo": "",
        "amount": -300, "status": "cleared", "splits": [{"categoryId": "food", "amount": -300}], "transferAccountId": null, "transferStatus": null})).unwrap());
    let replaced = replace(&with_plain);
    assert!(replaced.transactions.iter().find(|t| t.id == "bread").unwrap().splits[0].extra.get(REFERENCE).is_none());
    assert_same_figures("ordinary replacement with a plain destination purchase", &replaced, &replace(&strip(&with_plain)), &scope);
}

/// The comparison is not vacuous: a one-cent change to the ledger changes the fingerprints, and
/// the synthetic labels do resolve (the breakdown sees the children the figures ignore).
#[test]
fn the_fingerprints_notice_money_and_the_synthetic_labels_resolve() {
    let b = subcategory_case("A4");
    let scope = Scope::of(&b);
    let mut moved = b.clone();
    moved.transactions.iter_mut().find(|t| t.id == "a4-cash").map(|t| { t.amount -= 1; t.splits[0].amount -= 1; });
    validate(&moved).unwrap();
    let (x, y) = (figures(&b, &scope), figures(&moved, &scope));
    let changed: Vec<&String> = x.keys().filter(|k| x[*k] != y[*k]).collect();
    for key in ["history", "report/0", "summary/2026-10", "details/category/food"] {
        assert!(changed.iter().any(|k| *k == key), "{key} should change with a cent: {changed:?}");
    }
    let labeled = label(&strip(&b));
    let request = crate::spending::Request::read(&json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food"})).unwrap();
    let rows = crate::spending::breakdown(&labeled, &request).unwrap().rows;
    assert!(rows.iter().any(|r| r.subcategory_id.as_deref().is_some_and(|id| id.starts_with(SYNTHETIC))), "{rows:?}");
    let plain_rows = crate::spending::breakdown(&strip(&b), &request).unwrap().rows;
    assert!(plain_rows.iter().all(|r| r.subcategory_id.is_none()));
    assert_eq!(rows.iter().map(|r| r.amount).sum::<i64>(), plain_rows.iter().map(|r| r.amount).sum::<i64>());
}
