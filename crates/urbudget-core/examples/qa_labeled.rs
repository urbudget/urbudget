//! The labeled QA budget (Requests 35 and 36): turns the plain QA budget that
//! `desktop/scripts/qa/make-qa-budget.mjs` writes into one that uses this release's records, through
//! the real store and the same upgrade a person approves in the app.
//!
//!   cargo run -p urbudget-core --example qa_labeled -- label <budget.sqlite3>
//!   cargo run -p urbudget-core --example qa_labeled -- check <budget.sqlite3>
//!
//! `label` opens the file with `Store`, makes one edit on the saved budget and commits it with
//! `edit_whole`, the native save. Without approval the store refuses it with `CONFIRM_UPGRADE:`;
//! the approval is the key of `preview_budget`'s review, as the upgrade prompt sends it. The store
//! then adopts budget schema 3 and storage protocol 4 after its verified backup. The edit adds:
//! the A4 subcategory setup (a Food & Drinks category with Groceries, Coffee and an archived Old
//! label, and Lunch under Dining out) with A4's receipt, cash purchase and refund; children of
//! Groceries and Household on this year's split receipts and two refunds; payee defaults and payee
//! rules with children; a labeled monthly schedule; a home loan with a payoff plan, whose October
//! payment is recorded through `loanRecordPayment` so it brings its planned interest charge;
//! reconciled-entry protection (F05) on the current account; and the Money set aside treatment
//! (F11) on Vacation.
//!
//! `check` reads a file without changing it (`Store::read_only`) and prints its versions and what
//! it holds as one line of JSON. Synthetic data only.
use serde_json::{json, Value};
use std::path::Path;
use urbudget_core::domain::{validate, Budget, Category};
use urbudget_core::edit_review::{Approval, CONFIRM_UPGRADE};
use urbudget_core::store::Store;
use urbudget_core::subcategories::{KEY, REFERENCE};
use urbudget_core::{commands, spending, workflows};

/// The plain budget's own today and month.
const TODAY: &str = "2026-10-15";
const MONTH: &str = "2026-10";
const FOOD: &str = "qa-food-drinks";
const HOME: &str = "qa-home-loan";
const HOME_PAYMENT: &str = "qa-home-loan-payment";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("label"), Some(path)) => label(Path::new(path)),
        (Some("check"), Some(path)) => check(Path::new(path)),
        _ => Err("usage: qa_labeled label|check <budget.sqlite3>".into()),
    };
    match result {
        Ok(out) => println!("{out}"),
        Err(e) => {
            eprintln!("qa_labeled: {e}");
            std::process::exit(1);
        }
    }
}

fn id_of<'a>(list: impl IntoIterator<Item = (&'a str, &'a str)>, name: &str) -> Result<String, String> {
    list.into_iter().find(|(_, n)| *n == name).map(|(id, _)| id.to_owned()).ok_or_else(|| format!("no {name} in the plain QA budget"))
}

fn workflow(b: Budget, action: Value) -> Result<Budget, String> {
    workflows::apply(b, &action).map_err(|e| format!("{action}: {e}"))
}

fn command(b: Budget, method: &str, params: Value) -> Result<Budget, String> {
    commands::apply(b, method, &params).map(|o| o.budget).map_err(|e| format!("{method}: {e}"))
}

/// The plain budget with this release's records, as one edit.
fn labeled(plain: &Budget) -> Result<Budget, String> {
    let category = |name: &str| id_of(plain.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())), name);
    let account = |name: &str| id_of(plain.accounts.iter().map(|a| (a.id.as_str(), a.name.as_str())), name);
    let (groceries, household, dining, vacation) = (category("Groceries")?, category("Household")?, category("Dining out")?, category("Vacation")?);
    let (checking, visa, wallet) = (account("Al Rajhi Current")?, account("Visa Signature")?, account("Cash wallet")?);
    let mut b = plain.clone();

    // A4: a parent for Groceries and Coffee, beside the existing categories, funded for October.
    b.categories.push(serde_json::from_value::<Category>(json!({"id": FOOD, "name": "Food & Drinks", "group": "Everyday", "target": 0,
        "hidden": false, "note": null})).map_err(|e| e.to_string())?);
    if let Some(order) = b.extra.get_mut("categoryOrder").and_then(Value::as_array_mut) {
        order.push(json!(FOOD));
    }
    for (id, parent, name) in [("sc-groceries", FOOD, "Groceries"), ("sc-coffee", FOOD, "Coffee"), ("sc-old", FOOD, "Old label"),
        ("sc-lunch", dining.as_str(), "Lunch"), ("sc-produce", groceries.as_str(), "Produce"), ("sc-pantry", groceries.as_str(), "Pantry"),
        ("sc-cleaning", household.as_str(), "Cleaning")] {
        b = workflow(b, json!({"type": "createSubcategory", "id": id, "categoryId": parent, "name": name}))?;
    }
    b = workflow(b, json!({"type": "setSubcategoryArchived", "id": "sc-old", "archived": true}))?;
    b = workflow(b, json!({"type": "assignAmount", "month": MONTH, "categoryId": FOOD, "amount": 50000}))?;
    let line = |category: &str, child: Option<&str>, amount: i64| match child {
        Some(child) => json!({"categoryId": category, REFERENCE: child, "amount": amount}),
        None => json!({"categoryId": category, "amount": amount}),
    };
    let entry = |id: &str, date: &str, account: &str, payee: &str, memo: &str, splits: Vec<Value>| {
        let amount: i64 = splits.iter().map(|s| s["amount"].as_i64().unwrap_or_default()).sum();
        json!({"transaction": {"id": id, "date": date, "accountId": account, "payee": payee, "memo": memo, "amount": amount,
            "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null}})
    };
    for params in [
        entry("qa-a4-receipt", "2026-10-07", &visa, "Market", "", vec![line(FOOD, Some("sc-groceries"), -4500), line(FOOD, Some("sc-coffee"), -500)]),
        entry("qa-a4-cash", "2026-10-08", &wallet, "Kiosk", "", vec![line(FOOD, None, -1000)]),
        entry("qa-a4-refund", "2026-10-12", &visa, "Market", "Returned", vec![line(FOOD, Some("sc-groceries"), 500)]),
        entry("qa-refund-produce", "2026-10-13", &visa, "Lulu Hypermarket", "Returned", vec![line(&groceries, Some("sc-produce"), 2500)]),
        entry("qa-refund-cleaning", "2026-10-14", &visa, "Lulu Hypermarket", "Returned", vec![line(&household, Some("sc-cleaning"), 800)]),
    ] {
        b = command(b, "saveTransaction", params)?;
    }

    // This year's split receipts: their Groceries lines alternate Produce and Pantry, and their
    // Household lines are Cleaning.
    let mut labeled_receipts = 0;
    for t in b.transactions.iter_mut().filter(|t| t.date.as_str() >= "2026-01-01" && t.splits.len() > 1) {
        for s in &mut t.splits {
            let child = match s.category_id.as_deref() {
                Some(c) if c == groceries => if labeled_receipts % 2 == 0 { "sc-produce" } else { "sc-pantry" },
                Some(c) if c == household => "sc-cleaning",
                _ => continue,
            };
            s.extra.insert(REFERENCE.into(), json!(child));
        }
        labeled_receipts += 1;
    }
    if labeled_receipts == 0 {
        return Err("no split receipts in 2026".into());
    }

    // Payee defaults and rules with children.
    let payee = |name: &str| {
        b.extra.get("payees").and_then(Value::as_array).into_iter().flatten()
            .find(|p| p["name"] == name).and_then(|p| p["id"].as_str()).map(str::to_owned)
    };
    let defaults = [
        (payee("Lulu Hypermarket").ok_or("no Lulu payee")?, "Lulu Hypermarket", groceries.clone(), "sc-produce"),
        (payee("Market").unwrap_or_else(|| "qa-payee-market".into()), "Market", FOOD.to_owned(), "sc-groceries"),
        (payee("Al Baik").ok_or("no Al Baik payee")?, "Al Baik", dining.clone(), "sc-lunch"),
    ];
    for (id, name, category, child) in defaults {
        b = workflow(b, json!({"type": "savePayee", "record": {"id": id, "name": name, "categoryId": category, REFERENCE: child}}))?;
    }
    let rules = b.extra.get_mut("payeeRules").and_then(Value::as_array_mut).ok_or("no payee rules")?;
    for rule in rules.iter_mut().filter(|r| r["categoryId"] == json!(groceries)) {
        rule[REFERENCE] = json!("sc-pantry");
    }
    rules.push(json!({"id": "qa-rule-lulu", "match": "LULU", "payee": "Lulu Hypermarket", "categoryId": groceries, REFERENCE: "sc-produce"}));

    // A labeled monthly schedule.
    let schedule = json!({"id": "qa-lulu-monthly", "nextDate": "2026-11-05", "anchorDate": "2026-11-05", "frequency": "monthly", "paused": false,
        "transaction": {"id": "qa-lulu-monthly:template", "date": "2026-11-05", "accountId": visa, "payee": "Lulu Hypermarket", "memo": "Monthly shop",
            "amount": -42000, "status": "uncleared", "splits": [line(&groceries, Some("sc-produce"), -30000), line(&groceries, Some("sc-pantry"), -8000),
                line(&household, Some("sc-cleaning"), -4000)], "transferAccountId": null, "transferStatus": null}});
    b.extra.get_mut("schedules").and_then(Value::as_array_mut).ok_or("no schedules")?.push(schedule);

    // A home loan with a payoff plan from October and its monthly transfer linked from November.
    // October's installment is recorded through Record payment, so it brings its planned interest
    // charge. (The plain budget's car loan is paid off by then; it stays as it was, planless.)
    b.accounts.push(serde_json::from_value(json!({"id": HOME, "name": "Home loan", "kind": "tracking", "openingBalance": -45000000,
        "archived": false, "onBudget": false, "note": null})).map_err(|e| e.to_string())?);
    b.categories.push(serde_json::from_value::<Category>(json!({"id": HOME_PAYMENT, "name": "Home loan payment", "group": "Debt", "target": 0,
        "hidden": false, "note": null})).map_err(|e| e.to_string())?);
    if let Some(order) = b.extra.get_mut("categoryOrder").and_then(Value::as_array_mut) {
        order.push(json!(HOME_PAYMENT));
    }
    b = workflow(b, json!({"type": "assignAmount", "month": MONTH, "categoryId": HOME_PAYMENT, "amount": 300000}))?;
    b = command(b, "loanSavePlan", json!({"accountId": HOME,
        "terms": {"categoryId": HOME_PAYMENT, "annualRateBasisPoints": 450, "monthlyPayment": 300000, "monthlyFees": 0, "rateHistory": []},
        "plan": {"version": 1, "effectiveMonth": MONTH, "firstDueDate": "2026-10-15", "dueDay": 15, "mode": "monthly", "acceptedMonthly": 300000,
            "fundFromCategory": true, "sourceAccountId": checking},
        "funding": [{"categoryId": HOME_PAYMENT, "loanAccountIds": [HOME]}],
        "schedule": {"id": "qa-home-loan", "firstDate": "2026-11-15"}}))?;
    b = command(b, "loanRecordPayment", json!({"id": "qa-home-2026-10", "loanAccountId": HOME, "fromAccountId": checking, "amount": 300000,
        "date": "2026-10-15", "asOfDate": TODAY}))?;
    if !b.transactions.iter().any(|t| t.id.starts_with("loan-charge:")) {
        return Err("the recorded payment brought no planned charge".into());
    }

    // F05 and F11.
    b = workflow(b, json!({"type": "setReconciledProtection", "accountId": checking, "enabled": true}))?;
    b = workflow(b, json!({"type": "setForecastTreatment", "categoryId": vacation, "treatment": "setAside"}))?;
    validate(&b)?;
    Ok(b)
}

fn label(path: &Path) -> Result<String, String> {
    let before = Store::read_only(path, "", false)?;
    if before.schema != 2 {
        return Err(format!("expected the plain QA budget (schema 2), found schema {}", before.schema));
    }
    let mut store = Store::open(path)?;
    let snapshot = store.load()?;
    let budget = labeled(&snapshot.budget)?;
    // As the app does: the edit is refused until the person approves the upgrade it shows.
    let refused = match store.edit_whole(&snapshot.token, budget.clone()) {
        Err(e) if e.starts_with(CONFIRM_UPGRADE) => e,
        Err(e) => return Err(format!("expected {CONFIRM_UPGRADE}, got {e}")),
        Ok(_) => return Err("the upgrade was saved without approval".into()),
    };
    let review = store.preview_budget(&snapshot.token, budget.clone())?;
    let upgrade = serde_json::to_value(&review.upgrade).map_err(|e| e.to_string())?;
    let approval = Approval { preview_key: review.preview_key.clone() };
    store.approved(Some(approval), |s| s.edit_whole(&snapshot.token, budget))?;
    drop(store);
    Ok(json!({"refusedWithoutApproval": refused.split_whitespace().next(), "upgrade": upgrade, "after": facts(path)?}).to_string())
}

fn check(path: &Path) -> Result<String, String> {
    Ok(facts(path)?.to_string())
}

/// What a file is and holds, read without changing it. A legacy file (storage protocol 2, as the
/// plain generator writes it) is read through `Store::open` on a copy: opening is what migrates
/// its storage, and the original stays as it was.
fn facts(path: &Path) -> Result<Value, String> {
    let access = Store::read_only(path, "", true)?;
    let (b, opened) = match access.budget {
        Some(b) => (b, Value::Null),
        None => {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let copy = dir.path().join("budget.sqlite3");
            for suffix in ["", "-wal"] {
                let from = format!("{}{suffix}", path.display());
                if Path::new(&from).exists() {
                    std::fs::copy(&from, format!("{}{suffix}", copy.display())).map_err(|e| e.to_string())?;
                }
            }
            let budget = Store::open(&copy)?.load()?.budget;
            let after = Store::read_only(&copy, "", false)?;
            (budget, json!({"storage": after.storage, "schema": after.schema}))
        }
    };
    let lines = b.transactions.iter().flat_map(|t| &t.splits).filter(|s| s.extra.get(REFERENCE).is_some_and(|v| !v.is_null())).count();
    let with_child = |key: &str| b.extra.get(key).and_then(Value::as_array).into_iter().flatten().filter(|r| r.get(REFERENCE).is_some()).count();
    let schedule_lines = b.extra.get("schedules").and_then(Value::as_array).into_iter().flatten()
        .flat_map(|s| s["transaction"]["splits"].as_array().into_iter().flatten())
        .filter(|s| s.get(REFERENCE).is_some()).count();
    let plans = b.extra.get("loans").and_then(Value::as_array).into_iter().flatten().filter(|l| l.get("payoffPlan").is_some()).count();
    let breakdown = if b.categories.iter().any(|c| c.id == FOOD) {
        let request = spending::Request::read(&json!({"from": MONTH, "to": MONTH, "parentCategoryId": FOOD}))?;
        let rows = spending::breakdown(&b, &request)?.rows;
        json!(rows.iter().map(|r| (r.subcategory_id.clone().unwrap_or_else(|| "plain".into()), r.amount)).collect::<std::collections::BTreeMap<_, _>>())
    } else {
        Value::Null
    };
    Ok(json!({
        "storage": access.storage,
        "schema": access.schema,
        "budgetSchema": b.schema_version,
        "updateRequired": access.update_required,
        "copyOpenedThroughStore": opened,
        "valid": validate(&b).is_ok(),
        "transactions": b.transactions.len(),
        "subcategories": b.extra.get(KEY).and_then(Value::as_array).map_or(0, Vec::len),
        "labeledLines": lines,
        "payeeDefaultsWithChild": with_child("payees"),
        "payeeRulesWithChild": with_child("payeeRules"),
        "scheduleLinesWithChild": schedule_lines,
        "loanPlans": plans,
        "loanCharges": b.transactions.iter().filter(|t| t.id.starts_with("loan-charge:")).count(),
        "reconciledProtection": b.accounts.iter().filter(|a| urbudget_core::reconciled::protected(a)).count(),
        "forecastTreatments": b.categories.iter().filter(|c| c.extra.contains_key(urbudget_core::forecast_treatment::KEY)).count(),
        "foodAndDrinksOctober": breakdown,
    }))
}
