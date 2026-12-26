use super::*;
use urbudget_core::test_support::{purchase, sample};
use urbudget_core::format::NEW_BUDGET_SCHEMA;

fn call(method: &str, budget: impl Serialize, params: Value) -> Value {
    serde_json::from_str(&invoke_json(
        &json!({"version":1,"method":method,"budget":budget,"params":params}).to_string(),
    ))
    .unwrap()
}
fn value(response: Value) -> Value {
    assert_eq!(response["ok"], true, "{response}");
    response["value"].clone()
}

#[test]
fn malformed_and_unsupported_requests_return_structured_errors() {
    for input in [
        "",
        "{",
        "null",
        r#"{"version":2,"method":"defaultBudget"}"#,
        r#"{"version":1,"method":"defaultBudget","params":[]}"#,
        r#"{"version":1,"method":"calculate"}"#,
    ] {
        let response: Value = serde_json::from_str(&invoke_json(input)).unwrap();
        assert_eq!(response["ok"], false, "{input}");
        assert!(response["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty()));
    }
    assert_eq!(
        call("calculate", sample(), json!({"month":"2026-1"}))["ok"],
        false
    );
    assert_eq!(
        call(
            "calculate",
            sample(),
            json!({"month":"2026-10","asOfMonth":"2026-13"})
        )["ok"],
        false
    );
}

// loanProjection has an arm of its own here, outside the engine's `commands::read`.
#[test]
fn loan_projection_needs_no_budget() {
    let terms = loans::Terms {
        account_id: "loan".into(),
        category_id: "food".into(),
        annual_rate_basis_points: 500,
        monthly_payment: 10000,
        monthly_fees: 50,
        rate_history: vec![],
    };
    let direct = loans::project_with(100000, &terms, "2026-10-01", 500, 1000).unwrap();
    assert_eq!(
        value(call(
            "loanProjection",
            Value::Null,
            json!({"balance":100000,"terms":terms,"start":"2026-10-01","extra":500,"lump":1000})
        )),
        encode(direct).unwrap()
    );
}

/// The phones' `invoke` reads the budget it's sent; a change is an edit's step, saved by the store
/// (`edit_budget`), and is refused here.
#[test]
fn a_change_is_refused_and_a_read_answers() {
    for (method, params) in [
        ("workflow", json!({"action":{"type":"moveMoney","month":"2026-10","from":"__rta","to":"food","amount":5000}})),
        ("saveTransaction", json!({"transaction":purchase(),"through":"2026-10-21"})),
        ("applySchedules", json!({"through":"2026-10-21"})),
        ("reconcile", json!({"accountId":"cash","balance":97500,"date":"2026-10-21","adjustmentId":"reconcile-1"})),
    ] {
        let reply = call(method, sample(), params);
        assert_eq!(reply["ok"], false, "{method}");
        assert_eq!(reply["error"], format!("{method} changes the budget: send it as a step of edit_budget."));
    }
    let mut budget = encode(sample()).unwrap();
    budget["futureClientSetting"] = json!({"nested":[1,2,3]});
    let summary = value(call("calculate", &budget, json!({"month":"2026-10","asOfMonth":"2026-10"})));
    assert_eq!(summary["accounts"][0]["balance"], 100000);
    let dates = value(call("scheduleDates", Value::Null, json!({"nextDate":"2026-10-31","frequency":"monthly","count":2})));
    assert_eq!(dates, json!({"following":["2026-11-30","2026-12-31"]}));
}

#[test]
fn new_budgets_are_valid() {
    let empty = value(call(
        "defaultBudget",
        Value::Null,
        json!({"currency":"USD","name":"Native"}),
    ));
    assert_eq!(empty["currency"], "USD");
    assert_eq!(empty["accounts"], json!([]));
    assert_eq!(empty["categories"], json!([]), "no template, no categories");
    // Templates and imports must also be writable at the release floor.
    assert_eq!(empty["schemaVersion"], NEW_BUDGET_SCHEMA);
    let family = value(call(
        "defaultBudget",
        Value::Null,
        json!({"currency":"USD","name":"Native","template":"family"}),
    ));
    let names: Vec<&str> = family["categories"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 18);
    assert!(names.contains(&"Childcare"));
    assert_eq!(family["groupOrder"], json!(["Home", "Kids", "Needs", "Family time", "Savings"]));
    assert_eq!(family["schemaVersion"], NEW_BUDGET_SCHEMA);
    let budget = serde_json::from_value(family).unwrap();
    assert!(urbudget_core::format::required_schema(&budget) <= NEW_BUDGET_SCHEMA);
    assert_eq!(
        call("defaultBudget", Value::Null, json!({"template":"nope"}))["ok"],
        false
    );
    let templates = value(call("budgetTemplates", Value::Null, json!({})));
    assert_eq!(templates["default"], "everyday");
    let ids: Vec<&str> = templates["templates"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["everyday", "simple", "family", "student", "self-employed", "empty"]);
    assert_eq!(templates["templates"][0]["groups"][0]["categories"][0], "Rent or mortgage");
    let demo = value(call(
        "sampleBudget",
        Value::Null,
        json!({"month":"2026-10"}),
    ));
    let summary = value(call(
        "calculate",
        demo,
        json!({"month":"2026-10","asOfMonth":"2026-10"}),
    ));
    assert_eq!(summary["readyToAssign"], 255000);
    // Its Everyday account paid rent, electricity, the gift, the pantry shop and a lunch.
    assert_eq!(summary["accounts"][0]["balance"], 1850000 - 500000 - 31840 - 57500 - 12400 - 4500);
}

/// The phones' sample is the engine's (`guide::practice::sample_budget`), as the desktop's is: a card with its payment category,
/// several groups with targets, a handful of purchases and one overspent category.
#[test]
fn the_sample_budget_has_a_card_three_groups_and_one_overspent_category() {
    let demo = value(call("sampleBudget", Value::Null, json!({"month":"2026-10","currency":"USD"})));
    let ids = |list: &str| demo[list].as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    // The apps know a sample made before this one by these two ids.
    assert_eq!(ids("accounts"), ["sample-checking", "sample-savings", "sample-card"]);
    assert!(ids("transactions").contains(&"sample-market".to_owned()));
    assert_eq!(demo["transactions"].as_array().unwrap().len(), 9);
    // Groceries and Dining out have subcategories (Request 35), so it's made at schema 3, with no
    // upgrade to ask about.
    assert_eq!(demo["schemaVersion"], 3);
    let subcategories = demo["subcategories"].as_array().unwrap().iter()
        .map(|d| (d["categoryId"].as_str().unwrap(), d["name"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(subcategories, [("sample-groceries", "Fresh food"), ("sample-groceries", "Pantry"), ("sample-dining", "Dinners"), ("sample-dining", "Lunches")]);
    let labelled = demo["transactions"].as_array().unwrap().iter().filter(|t| t["splits"][0]["subcategoryId"].is_string())
        .map(|t| t["id"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(labelled, ["sample-market", "sample-dinner", "sample-pantry", "sample-lunch"]);
    let breakdown = value(call("subcategoryBreakdown", demo.clone(), json!({"from":"2026-10","to":"2026-10","parentCategoryId":"sample-groceries"})));
    let rows = breakdown["rows"].as_array().unwrap().iter().map(|r| (r["subcategoryId"].as_str(), r["amount"].as_i64().unwrap())).collect::<Vec<_>>();
    assert_eq!(rows, [(Some("sc-sample-fresh-food"), 28750), (Some("sc-sample-pantry"), 12400), (None, 19225)]);
    assert_eq!(demo["accounts"][2]["kind"], "credit");
    let payment = &demo["categories"][0];
    assert_eq!((payment["paymentAccountId"].as_str(), payment["group"].as_str()), (Some("sample-card"), Some("Credit Card Payments")));
    let mut groups = Vec::new();
    for category in demo["categories"].as_array().unwrap() {
        let group = category["group"].as_str().unwrap();
        if !groups.contains(&group) {
            groups.push(group);
        }
        assert!(category["paymentAccountId"].is_string() || category["target"].as_i64().unwrap() > 0, "{category}");
    }
    assert_eq!(groups, ["Credit Card Payments", "Essentials", "Everyday joys", "Saving for later"]);
    assert_eq!(demo["transactions"][5]["date"], "2026-10-12");

    let summary = value(call("calculate", demo.clone(), json!({"month":"2026-10","asOfMonth":"2026-10"})));
    let available = |id: &str| summary["categories"].as_array().unwrap().iter().find(|row| row["id"] == id).unwrap()["available"].as_i64().unwrap();
    let overspent = summary["categories"].as_array().unwrap().iter().filter(|row| row["available"].as_i64().unwrap() < 0).map(|row| row["id"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(overspent, ["sample-gifts"]);
    assert_eq!(available("sample-gifts"), -7500);
    assert_eq!(available("sample-groceries"), 180000 - 28750 - 19225 - 12400);
    assert_eq!(available("sample-dining"), 120000 - 18500 - 4500);
    // What was bought on the card is set aside to pay it, with what it already owed.
    assert_eq!(available("sample-card-payment"), 150000 + 28750 + 2600 + 18500 + 19225);
    let balance = |id: &str| summary["accounts"].as_array().unwrap().iter().find(|row| row["id"] == id).unwrap()["balance"].as_i64().unwrap();
    assert_eq!(balance("sample-savings"), 4250000);
    assert_eq!(balance("sample-card"), -(150000 + 28750 + 2600 + 18500 + 19225));

    // Made early in the month, nothing is dated after today.
    let early = value(call("sampleBudget", Value::Null, json!({"month":"2026-10","today":"2026-10-05"})));
    let dates = early["transactions"].as_array().unwrap().iter().map(|row| row["date"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(dates, ["2026-10-02", "2026-10-04", "2026-10-05", "2026-10-05", "2026-10-05", "2026-10-05", "2026-10-05", "2026-10-05", "2026-10-05"]);
    // Another month's today leaves the sample's own days.
    let other = value(call("sampleBudget", Value::Null, json!({"month":"2026-10","today":"2026-11-02"})));
    assert_eq!(other["transactions"], demo["transactions"]);

    // It still goes out as YNAB's export files and comes back, card included. The register lists
    // accounts by their transactions, so the savings account, which has none, isn't in it.
    let files = ["exportRegister", "exportPlan"].map(|method| value(call(method, demo.clone(), json!({}))).as_str().unwrap().as_bytes().to_vec());
    let rebuilt = value(call(
        "importYnabFiles",
        Value::Null,
        json!({"files":[{"name":"Sample - Register.csv","bytes":files[0]},{"name":"Sample - Plan.csv","bytes":files[1]}],"dateOrder":"","currency":"USD"}),
    ));
    assert_eq!(rebuilt["accounts"].as_array().unwrap().len(), 2, "{rebuilt}");
    assert_eq!(rebuilt["transactions"].as_array().unwrap().len(), 9);
    assert_eq!(rebuilt["categories"].as_array().unwrap().len(), 10);
    assert_eq!(rebuilt["schemaVersion"], NEW_BUDGET_SCHEMA, "a YNAB import makes a new budget");
    let budget = serde_json::from_value(rebuilt.clone()).unwrap();
    assert!(urbudget_core::format::required_schema(&budget) <= NEW_BUDGET_SCHEMA);
}

#[test]
fn register_export_can_be_limited_to_listed_transactions_and_one_account() {
    let mut budget = sample();
    budget.transactions.push(purchase());
    let mut other = purchase();
    other.id = "other".into();
    other.payee = "Bakery".into();
    budget.transactions.push(other);
    let all = value(call("exportRegister", &budget, json!({})));
    assert_eq!(all, encode(ynab::export_register(&budget).unwrap()).unwrap());
    let listed = value(call("exportRegister", &budget, json!({"ids":["other"]})));
    let text = listed.as_str().unwrap();
    assert!(text.contains("Bakery"), "{text}");
    assert_eq!(text.lines().count(), 2, "{text}");
    let none = value(call("exportRegister", &budget, json!({"accountId":"no-such-account"})));
    assert_eq!(none.as_str().unwrap().lines().count(), 1);
}

#[test]
fn a_bank_file_import_is_a_session_the_phones_fix_and_review() {
    let content = "Date,Payee,Amount
2026-10-01,Bakery,-3.20
2026-10-02,Grocer,n/a
2026-10-03,Lunch,-8.50
";
    let base = json!({"accountId": "cash", "content": content});
    let with = |more: Value| {
        let mut params = base.clone();
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    let session = value(call("bankSession", sample(), with(json!({"sessionId": "s1", "budgetId": "b1"}))));
    assert_eq!(session["scope"]["account"], "cash");
    // Only the line that doesn't read, for a phone.
    let problems = value(call("bankStatement", sample(), with(json!({"session": session, "problemsOnly": true}))));
    let lines = problems["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["status"]["kind"], "attention");
    assert_eq!(problems["counts"]["ready"], 2);
    // Its amount given, it reads, and the review has all three.
    let fixes = json!({
        "scope": session["scope"], "baseRevision": 0, "baseStructure": session["structure"],
        "fields": [{"line": lines[0]["id"], "lineVersion": 0, "field": "amount", "from": "n/a", "to": "-12.40"}],
    });
    let applied = value(call("bankApplyFixes", sample(), with(json!({"session": session, "fixes": fixes}))));
    assert_eq!(applied["results"][0]["applied"], true);
    let preview = value(call("bankImportPreview", sample(), with(json!({"session": applied["session"]}))));
    let amounts: Vec<i64> = preview["review"]["items"].as_array().unwrap().iter().map(|i| i["amount"].as_i64().unwrap()).collect();
    assert_eq!(amounts, [-320, -1240, -850]);
    assert_eq!(preview["lines"].as_array().unwrap().len(), 3);
    // A phone's review carries the line it fixed (to undo), not every line.
    let short = value(call("bankImportPreview", sample(), with(json!({"session": applied["session"], "problemsOnly": true}))));
    assert_eq!(short["statement"]["lines"].as_array().unwrap().len(), 1);
    assert_eq!(short["statement"]["lines"][0]["fixed"], true);
    assert_eq!(short["review"]["items"].as_array().unwrap().len(), 3);
    // Another import's fix is refused.
    let mut elsewhere = fixes.clone();
    elsewhere["scope"]["session"] = json!("s2");
    assert_eq!(call("bankApplyFixes", sample(), with(json!({"session": session, "fixes": elsewhere})))["ok"], false);
    // A file the assistant prepared reads the standard way.
    let prepared = value(call("bankSession", sample(), with(json!({"sessionId": "s3", "prepared": true}))));
    assert_eq!(prepared["structure"]["dateOrder"], json!({"order": "ymd", "confirmed": true}));
    assert_eq!(prepared["structure"]["columns"]["amount"], "Amount");
}
