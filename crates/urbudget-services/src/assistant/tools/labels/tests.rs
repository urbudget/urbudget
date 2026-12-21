//! A33 and A34 (plan section 11.1) through the assistant's dispatcher, and `project_loan` on the
//! shared loan reads.
use super::super::{call, sms_payee_history, sms_payee_history_spec, specs, Context, Names};
use crate::assistant::attachments::Files;
use crate::domain::Budget;
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("../../../../../../shared/fixtures/subcategories.json");

/// The shared A4 budget: Food's $45 Groceries and $5 Coffee on one card receipt, $10 cash with no
/// detail and a $5 Groceries refund; Dining has its own Lunch; Food's Old label is archived.
fn a4() -> Budget {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut b: Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
    b.transactions = serde_json::from_value(fixture["cases"]["A4"]["transactions"].clone()).unwrap();
    b
}
fn ctx<'a>(b: &'a Budget, files: &'a Files, today: &'a str, share_memos: bool) -> Context<'a> {
    Context { budget: b, today, month: &today[..7], share_memos, files, bank_sync: &Value::Null, import: None,
        platform: crate::assistant::guide::Platform::Desktop, selected: &[] }
}
fn ask(b: &Budget, name: &str, args: Value) -> Value {
    let files = Files::empty();
    call(name, &args, &ctx(b, &files, "2026-10-16", true)).output
}
/// No child's name appears: only IDs the caller already gave, or none.
fn names_none(output: &Value) {
    let text = output.to_string();
    for name in ["Groceries", "Coffee", "Old label", "Lunch"] {
        assert!(!text.contains(name), "{name} in {text}");
    }
}
fn october(more: Value) -> Value {
    let mut args = json!({ "from": "2026-10", "to": "2026-10" });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    args
}

#[test]
fn a33_setup_report_search_and_payee_history_give_the_a4_figures() {
    let mut b = a4();
    b.extra.insert("payeeRules".into(), json!([{ "id": "r1", "match": "Market", "payee": "", "categoryId": "food", "subcategoryId": "sc-groceries" }]));
    b.extra.insert("payees".into(), json!([{ "id": "p1", "name": "Kiosk", "categoryId": "food" }]));
    // Ordinary setup lists categories only; the scoped one, one category's children.
    let setup = ask(&b, "get_setup", json!({}));
    assert!(setup.get("error").is_none());
    names_none(&setup);
    assert!(!setup.to_string().contains("sc-"));
    let food = ask(&b, "get_setup", json!({ "parentCategoryId": "food" }));
    assert_eq!(food, json!({
        "category": { "id": "food", "name": "Food & Drinks", "group": "Everyday" },
        "canHaveSubcategories": true,
        "subcategories": [
            { "id": "sc-groceries", "name": "Groceries" },
            { "id": "sc-coffee", "name": "Coffee" },
            { "id": "sc-old", "name": "Old label", "archived": true }
        ]
    }));
    assert_eq!(ask(&b, "get_setup", json!({ "parentCategoryId": "card-payment" }))["canHaveSubcategories"], false);
    // The parent's $55, Coffee's $5 and plain $10, as decimal strings, from the shared breakdown.
    let report = ask(&b, "get_report", october(json!({ "parentCategoryId": "food" })));
    assert_eq!(report, json!({
        "from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "category": "Food & Drinks",
        "spent": "55.00", "transactions": 3, "lines": 4,
        "subcategories": [
            { "subcategoryId": "sc-groceries", "subcategory": "Groceries", "spent": "40.00", "transactions": 2, "lines": 2 },
            { "subcategoryId": "sc-coffee", "subcategory": "Coffee", "spent": "5.00", "transactions": 1, "lines": 1 },
            { "subcategoryId": null, "subcategory": null, "spent": "10.00", "transactions": 1, "lines": 1 }
        ],
        "selected": null
    }));
    let coffee = ask(&b, "get_report", october(json!({ "parentCategoryId": "food", "subcategory": { "mode": "id", "id": "sc-coffee" } })));
    assert_eq!(coffee["selected"], json!({ "subcategoryId": "sc-coffee", "subcategory": "Coffee", "spent": "5.00", "transactions": 1, "lines": 1 }));
    assert_eq!(coffee["spent"], "55.00", "the parent's total stays beside it");
    let plain = ask(&b, "get_report", october(json!({ "parentCategoryId": "food", "subcategory": { "mode": "none" } })));
    assert_eq!(plain["selected"]["spent"], "10.00");
    assert_eq!(ask(&b, "get_report", october(json!({ "parentCategoryId": "food", "accountIds": ["card"] })))["spent"], "45.00");
    assert_eq!(ask(&b, "get_report", october(json!({ "parentCategoryId": "food", "accountIds": ["cash"] })))["spent"], "10.00");
    // The unscoped report is as it was: no rows by child.
    let whole = ask(&b, "get_report", october(json!({})));
    assert_eq!(whole["spendingByCategory"][0], json!({ "categoryId": "food", "category": "Food & Drinks", "spent": "55.00" }));
    names_none(&whole);
    // Coffee's -5.00 line on the -50.00 purchase, and nothing of its Groceries sibling.
    let found = ask(&b, "find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-coffee" } }));
    assert_eq!((found["total"].clone(), found["lineCount"].clone(), found["lineTotal"].clone()), (json!(1), json!(1), json!("-5.00")));
    let receipt = &found["transactions"][0];
    assert_eq!((receipt["id"].as_str(), receipt["amount"].as_str()), (Some("a4-receipt"), Some("-50.00")));
    assert_eq!(receipt["lines"], json!([{ "lineKey": "a4-receipt:1", "subcategoryId": "sc-coffee", "subcategory": "Coffee", "amount": "-5.00" }]));
    assert!(receipt.get("splits").is_none() && !found.to_string().contains("Groceries"));
    // Every Food line, with full-scope totals whatever the page.
    let all = ask(&b, "find_transactions", json!({ "categoryId": "food", "includeSubcategories": true, "limit": 1 }));
    assert_eq!((all["total"].clone(), all["shown"].clone(), all["lineCount"].clone(), all["lineTotal"].clone()), (json!(3), json!(1), json!(4), json!("-55.00")));
    let next = ask(&b, "find_transactions", json!({ "categoryId": "food", "includeSubcategories": true, "limit": 1, "offset": 1 }));
    assert_eq!((next["offset"].clone(), next["transactions"][0]["id"].clone()), (json!(1), json!("a4-cash")));
    assert_eq!(next["transactions"][0]["lines"], json!([{ "lineKey": "a4-cash:0", "subcategoryId": null, "subcategory": null, "amount": "-10.00" }]));
    let refund = ask(&b, "find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-groceries" }, "accountId": "card" }));
    assert_eq!(refund["lineTotal"], "-40.00", "the refund's +5.00 nets against the purchase");
    assert_eq!(ask(&b, "find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-coffee" }, "accountId": "cash" }))["total"], 0);
    // The unscoped search is as it was.
    let plain_search = ask(&b, "find_transactions", json!({ "categoryId": "food" }));
    assert!(plain_search.get("lineCount").is_none() && plain_search["transactions"][0].get("lines").is_none());
    names_none(&plain_search);
    // Line occurrences under Food, and the rule's and saved payee's pair there.
    let history = ask(&b, "payee_history", json!({ "payees": ["Market", "Kiosk"], "parentCategoryId": "food" }));
    assert_eq!(history["payees"][0]["subcategories"], json!({
        "parentCategoryId": "food", "category": "Food & Drinks", "lines": 3,
        "counts": [
            { "subcategoryId": "sc-groceries", "subcategory": "Groceries", "lines": 2 },
            { "subcategoryId": "sc-coffee", "subcategory": "Coffee", "lines": 1 }
        ],
        "rule": { "subcategoryId": "sc-groceries", "subcategory": "Groceries" }
    }));
    assert_eq!(history["payees"][1]["subcategories"]["counts"], json!([{ "subcategoryId": null, "subcategory": null, "lines": 1 }]));
    assert_eq!(history["payees"][1]["subcategories"]["default"], json!({ "subcategoryId": null, "subcategory": null }));
    // Asked about Dining, Market's Food lines count for nothing and Food's labels stay unnamed.
    let dining = ask(&b, "payee_history", json!({ "payees": ["Market"], "parentCategoryId": "dining" }));
    assert_eq!(dining["payees"][0]["subcategories"]["lines"], 0);
    assert!(dining["payees"][0]["subcategories"].get("rule").is_none());
    names_none(&dining["payees"][0]["subcategories"]);
    names_none(&ask(&b, "payee_history", json!({ "payees": ["Market"] })));
}

#[test]
fn a34_scopes_that_dont_fit_are_refused_without_naming_a_label() {
    let b = a4();
    for (name, args) in [
        // No parent, or a parent that isn't a category.
        ("find_transactions", json!({ "includeSubcategories": true })),
        ("find_transactions", json!({ "subcategory": { "mode": "none" } })),
        ("find_transactions", json!({ "categoryId": "sc-coffee" })),
        ("find_transactions", json!({ "categoryId": "sc-coffee", "includeSubcategories": true })),
        ("find_transactions", json!({ "categoryId": 7, "includeSubcategories": true })),
        ("find_transactions", json!({ "categoryId": "food", "includeSubcategories": "yes" })),
        // Malformed or another parent's selector.
        ("find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-lunch" } })),
        ("find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id" } })),
        ("find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "all" } })),
        ("find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "none", "id": "sc-coffee" } })),
        ("find_transactions", json!({ "categoryId": "food", "subcategory": "sc-coffee" })),
        ("find_transactions", json!({ "categoryId": "food", "subcategory": null })),
        ("get_report", october(json!({ "parentCategoryId": "sc-coffee" }))),
        ("get_report", october(json!({ "parentCategoryId": "nope" }))),
        ("get_report", october(json!({ "parentCategoryId": "" }))),
        ("get_report", october(json!({ "subcategory": { "mode": "none" } }))),
        ("get_report", json!({ "parentCategoryId": "food" })),
        ("get_report", october(json!({ "parentCategoryId": "food", "subcategory": { "mode": "id", "id": "sc-lunch" } }))),
        ("get_report", october(json!({ "parentCategoryId": "food", "categoryIds": "food" }))),
        ("get_report", october(json!({ "categoryIds": ["sc-coffee"] }))),
        ("get_report", october(json!({ "parentCategoryId": "food", "categoryIds": ["sc-coffee"] }))),
        ("get_setup", json!({ "parentCategoryId": "sc-coffee" })),
        ("get_setup", json!({ "parentCategoryId": null })),
        ("get_setup", json!({ "parentCategoryId": "food", "subcategory": { "mode": "none" } })),
        ("payee_history", json!({ "payees": ["Market"], "parentCategoryId": "sc-groceries" })),
        ("payee_history", json!({ "payees": ["Market"], "parentCategoryId": ["food"] })),
        // A child where money goes: funding stays on categories.
        ("propose_budget_moves", json!({ "month": "2026-10", "moves": [{ "from": "ready_to_assign", "to": "sc-coffee", "amount": 5 }] })),
        ("propose_transaction_edits", json!({ "edits": [{ "id": "a4-cash", "categoryId": "sc-coffee" }] })),
    ] {
        let out = ask(&b, name, args.clone());
        assert!(out.get("error").is_some(), "{name} {args}: {out}");
        names_none(&out);
    }
    // A parent the filter leaves out has no rows: never the rest of the budget.
    let excluded = ask(&b, "get_report", october(json!({ "parentCategoryId": "food", "categoryIds": ["dining"] })));
    assert_eq!((excluded["spent"].clone(), excluded["subcategories"].clone()), (json!("0.00"), json!([])));
    // A selector with no lines finds nothing, not everything.
    let old = ask(&b, "find_transactions", json!({ "categoryId": "food", "subcategory": { "mode": "id", "id": "sc-old" } }));
    assert_eq!((old["total"].clone(), old["lineTotal"].clone()), (json!(0), json!("0.00")));
}

#[test]
fn a34_memos_selected_transactions_bank_texts_and_old_conversations_stay_parent_only() {
    let mut b = a4();
    b.transactions[0].memo = "receipt 42".into();
    b.transactions[0].splits[1].extra.insert("memo".into(), json!("flat white"));
    let files = Files::empty();
    // Memos off: no transaction memo, and never a line's.
    let hidden = call("find_transactions", &json!({ "categoryId": "food", "includeSubcategories": true }), &ctx(&b, &files, "2026-10-16", false)).output;
    assert!(!hidden.to_string().contains("receipt 42") && !hidden.to_string().contains("flat white"));
    let shown = call("find_transactions", &json!({ "categoryId": "food", "includeSubcategories": true }), &ctx(&b, &files, "2026-10-16", true)).output;
    assert!(shown.to_string().contains("receipt 42") && !shown.to_string().contains("flat white"));
    // Selected transactions in a message's note are parent-only, as before.
    let screen: crate::assistant::prompt::Screen = serde_json::from_value(json!({ "page": "transactions", "today": "2026-10-16", "selected": ["a4-receipt"] })).unwrap();
    let note = crate::assistant::prompt::context(&b, &screen, true, &[], None, false);
    assert!(note.contains("a4-receipt"));
    names_none(&json!(note));
    assert!(!note.contains("sc-"));
    // So is `Names::row` itself.
    names_none(&Names::new(&b).row(&b.transactions[0], true));
    // Bank texts get payees-only payee_history, whatever a model adds.
    let spec = sms_payee_history_spec();
    assert_eq!(spec.parameters["properties"].as_object().unwrap().keys().collect::<Vec<_>>(), ["payees"]);
    assert_eq!(spec.parameters["additionalProperties"], false);
    let forged = sms_payee_history(&json!({ "payees": ["Market"], "parentCategoryId": "food", "includeSubcategories": true }), &ctx(&b, &files, "2026-10-16", true));
    assert!(forged["payees"][0].get("subcategories").is_none());
    names_none(&forged);
    assert!(sms_payee_history(&json!({ "parentCategoryId": "food" }), &ctx(&b, &files, "2026-10-16", true)).get("error").is_some());
    // The assistant's own specs: the four reads take a scope, nothing else does, and no tool was added.
    let all = specs();
    for spec in &all {
        let properties = spec.parameters["properties"].as_object().unwrap();
        let scoped = ["parentCategoryId", "includeSubcategories", "subcategory"].iter().any(|k| properties.contains_key(*k));
        assert_eq!(scoped, ["get_setup", "get_report", "find_transactions", "payee_history"].contains(&spec.name), "{}", spec.name);
    }
    assert!(!all.iter().any(|s| s.name.contains("subcategor")));
    // The fixed instructions say how to ask, and carry no budget's labels.
    assert!(crate::assistant::prompt::INSTRUCTIONS.contains("get_setup and parentCategoryId"));
}

/// `loan_records`' car loan: 12,000.00 owed at 6% with 350.00 a month, its terms only.
fn car() -> Budget {
    let mut b = urbudget_core::test_support::sample();
    b.accounts.push(serde_json::from_value(json!({ "id": "car", "name": "Car loan", "kind": "tracking", "openingBalance": -1_200_000, "archived": false })).unwrap());
    b.accounts[0].opening_balance = 5_000_000;
    b.categories.push(serde_json::from_value(json!({ "id": "auto", "name": "Auto", "group": "Bills", "target": 0 })).unwrap());
    b.extra.insert("loans".into(), json!([{ "accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 35000, "monthlyFees": 0, "rateHistory": [] }]));
    b
}

#[test]
fn project_loan_answers_from_the_shared_loan_reads() {
    use urbudget_core::loan_reads;
    let files = Files::empty();
    let loan = |b: &Budget, today: &str, args: Value| call("project_loan", &args, &ctx(b, &files, today, true)).output;
    // Terms only: the calendar-month projection from the 1st of next month, as loanSummary has it.
    let b = car();
    let read = loan_reads::summary(&b, &json!({ "accountId": "car", "asOfDate": "2026-12-17" })).unwrap();
    let e = read.estimate.unwrap();
    let out = loan(&b, "2026-12-17", json!({ "accountId": "car" }));
    assert_eq!((out["basis"].as_str(), out["balance"].as_str(), out["annualRatePercent"].as_f64()), (Some("terms"), Some("12000.00"), Some(6.0)));
    assert_eq!(out["asIs"]["months"], e.payments_left);
    assert_eq!(out["asIs"]["payoffDate"], e.payoff_date);
    assert_eq!(out["asIs"]["totalInterest"], "1196.75");
    assert_eq!(out["withExtra"]["months"], out["asIs"]["months"]);
    assert_eq!(out["interestSaved"], "0.00");
    // More each month pays it off sooner, for less interest.
    let faster = loan(&b, "2026-12-17", json!({ "accountId": "car", "extraMonthly": 100 }));
    assert_eq!(faster["withExtra"]["monthlyPayment"], "450.00");
    assert!(faster["withExtra"]["months"].as_u64() < faster["asIs"]["months"].as_u64());
    assert!(faster["interestSaved"].as_str().unwrap() > "0.00");
    // A one-off payment now, and a payoff date to work the monthly amount out for.
    let lump = loan(&b, "2026-12-17", json!({ "accountId": "car", "lump": 2000 }));
    assert_eq!(lump["withExtra"]["lump"], "2000.00");
    assert!(lump["withExtra"]["months"].as_u64() < lump["asIs"]["months"].as_u64());
    let by = loan(&b, "2026-12-17", json!({ "accountId": "car", "payoffBy": "2028-12-01" }));
    assert!(by["withExtra"].get("monthlyNeeded").is_some(), "{by}");
    assert!(by["withExtra"]["payoffDate"].as_str().unwrap() <= "2028-12-01");
    // A saved plan: its installments, its next due date and its monthly amount.
    let mut planned = car();
    planned.extra.get_mut("loans").unwrap()[0]["payoffPlan"] = json!({ "version": 1, "effectiveMonth": "2027-01", "firstDueDate": "2027-01-20", "dueDay": 20,
        "mode": "monthly", "acceptedMonthly": 45000, "fundFromCategory": false, "sourceAccountId": "cash" });
    let plan = loan(&planned, "2027-02-02", json!({ "accountId": "car" }));
    let read = loan_reads::summary(&planned, &json!({ "accountId": "car", "asOfDate": "2027-02-02" })).unwrap();
    assert_eq!(plan["basis"], "plan", "{plan}");
    assert_eq!(plan["asIs"]["months"], read.estimate.as_ref().unwrap().payments_left);
    assert_eq!(plan["monthlyPayment"], "450.00");
    assert_eq!(plan["nextDue"]["date"], "2027-01-20", "January is still open on 2 February");
    let more = loan(&planned, "2027-02-02", json!({ "accountId": "car", "extraMonthly": 50 }));
    assert_eq!(more["withExtra"]["monthlyPayment"], "500.00");
    // What it can't answer, it says.
    for (args, why) in [
        (json!({ "accountId": "cash" }), "no saved terms"),
        (json!({ "accountId": "nope" }), "No account"),
        (json!({ "accountId": "car", "extraMonthly": -5 }), "negative"),
        (json!({ "accountId": "car", "payoffBy": "2026-01-01" }), "after today"),
        (json!({ "accountId": "car", "firstPayment": "soon" }), "date"),
    ] {
        let out = loan(&b, "2026-12-17", args.clone());
        assert!(out["error"].as_str().is_some_and(|e| e.contains(why)), "{args}: {out}");
    }
    assert_eq!(b, car(), "nothing saved");
}
