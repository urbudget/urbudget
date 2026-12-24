//! A4, A9, A24, A25 and A32 (plan section 11.1) on the subcategory breakdown, the selector on
//! report details and the scoped CSV, from the shared fixture (`shared/fixtures/subcategories.json`).
use super::*;
use crate::domain::{Budget, Transaction};
use crate::reports;
use serde_json::{json, Value};

const FIXTURE: &str = include_str!("../../../../../shared/fixtures/subcategories.json");
const EXPECTED: &str = include_str!("../../../../../shared/fixtures/subcategories-expected.json");

/// The fixture's budget with a case's transactions, and extra definitions or lines when given.
fn budget(case: &str) -> Budget {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut b: Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
    b.transactions = serde_json::from_value(fixture["cases"][case]["transactions"].clone()).unwrap();
    b
}
fn line(id: &str, date: &str, account: &str, payee: &str, splits: Value) -> Transaction {
    let amount: i64 = splits.as_array().unwrap().iter().map(|s| s["amount"].as_i64().unwrap()).sum();
    serde_json::from_value(json!({"id": id, "date": date, "accountId": account, "payee": payee, "memo": "", "amount": amount,
        "status": "cleared", "splits": splits, "transferAccountId": null, "transferStatus": null})).unwrap()
}
fn define(b: &mut Budget, more: Value) {
    let list = b.extra.get_mut("subcategories").unwrap().as_array_mut().unwrap();
    list.extend(more.as_array().unwrap().iter().cloned());
}
fn request(p: Value) -> Request {
    Request::read(&p).unwrap()
}
fn october(accounts: &[&str], categories: &[&str]) -> Value {
    json!({"from": "2026-10", "to": "2026-10", "accountIds": accounts, "categoryIds": categories, "parentCategoryId": "food"})
}
fn month(month: &str, accounts: &[&str]) -> reports::Filter {
    reports::Filter { from: month.into(), to: month.into(), account_ids: accounts.iter().map(|a| (*a).into()).collect(), category_ids: vec![] }
}
/// The lines behind a row, or behind all of them: `reportDetails`' for Food.
fn lines(b: &Budget, f: &reports::Filter, selector: Option<&LineSelector>) -> Vec<reports::Contribution> {
    reports::details_of(b, f, "category", "food", selector).unwrap()
}
fn child(r: &Row) -> Option<&str> {
    r.bucket.subcategory_id.as_deref()
}

#[test]
fn a4_rows_lines_and_selectors_match_the_shared_expected_figures() {
    let b = budget("A4");
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let a4 = &expected["cases"]["A4"];
    let whole = breakdown(&b, &request(october(&["cash", "card"], &["food"]))).unwrap();
    let rows: Vec<_> = whole.rows.iter().map(|r| (child(r), r.amount, r.transaction_count, r.line_count)).collect();
    assert_eq!(rows, [(Some("sc-groceries"), 4000, 2, 2), (Some("sc-coffee"), 500, 1, 1), (None, 1000, 1, 1)]);
    assert_eq!(whole.rows[0].amount, a4["spending"]["sc-groceries"]);
    assert_eq!(whole.rows[1].amount, a4["spending"]["sc-coffee"]);
    assert_eq!(whole.rows[2].amount, a4["spending"]["plain"]);
    assert_eq!((whole.total, whole.transaction_count, whole.line_count), (5500, a4["transactions"].as_u64().unwrap() as usize, a4["lines"].as_u64().unwrap() as usize));
    let of_food = lines(&b, &month("2026-10", &[]), None);
    let listed: Vec<_> = of_food.iter().map(|l| (l.transaction_id.as_str(), l.line_key.as_str(), l.subcategory_id.as_deref(), l.amount)).collect();
    assert_eq!(listed, [
        ("a4-receipt", "a4-receipt:0", Some("sc-groceries"), 4500),
        ("a4-receipt", "a4-receipt:1", Some("sc-coffee"), 500),
        ("a4-cash", "a4-cash:0", None, 1000),
        ("a4-refund", "a4-refund:0", Some("sc-groceries"), -500),
    ]);
    // On the wire, No subcategory is an explicit null, and rows come without their lines.
    let wire = serde_json::to_value(&whole).unwrap();
    assert_eq!(wire["rows"][2], json!({"subcategoryId": null, "amount": 1000, "transactionCount": 1, "lineCount": 1}));
    assert_eq!(wire["rows"][1]["name"], "Coffee");
    assert!(wire.get("lines").is_none());
    // By account: the card's $45, the cash's $10.
    for (account, total) in [("card", "card"), ("cash", "cash")] {
        let one = breakdown(&b, &request(october(&[account], &["food"]))).unwrap();
        assert_eq!(json!(one.total), a4["byAccount"][total], "{account}");
    }
    // Each selector: the subtotal from the breakdown and the lines from report details agree.
    for case in a4["selectors"].as_array().unwrap() {
        let selector: LineSelector = serde_json::from_value(case["selector"].clone()).unwrap();
        let mut p = october(&[], &[]);
        p["selector"] = serde_json::to_value(&selector).unwrap();
        let narrowed = breakdown(&b, &request(p)).unwrap();
        let wanted: Vec<&str> = case["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        assert_eq!(json!(narrowed.selected.as_ref().unwrap().amount), case["spending"], "{selector:?}");
        assert_eq!(narrowed.total, 5500, "the parent's total stays");
        assert_eq!(narrowed.rows, whole.rows, "and every row");
        let details = lines(&b, &month("2026-10", &[]), Some(&selector));
        assert_eq!(details.iter().map(|d| d.line_key.as_str()).collect::<Vec<_>>(), wanted);
        assert_eq!(json!(details.iter().map(|d| d.amount).sum::<i64>()), case["spending"]);
    }
    // The scoped CSV: one row per month and bucket, definition order, plain last; a selector keeps its own row.
    let header = "Month,CategoryId,Category,SubcategoryId,Subcategory,Amount\n";
    assert_eq!(csv(&b, &request(october(&[], &[]))).unwrap(), format!("{header}\
        2026-10,food,Food & Drinks,sc-groceries,Groceries,40.00\n\
        2026-10,food,Food & Drinks,sc-coffee,Coffee,5.00\n\
        2026-10,food,Food & Drinks,,,10.00\n"));
    let mut coffee = october(&[], &[]);
    coffee["subcategory"] = json!({"mode": "id", "id": "sc-coffee"});
    assert_eq!(csv(&b, &request(coffee)).unwrap(), format!("{header}2026-10,food,Food & Drinks,sc-coffee,Coffee,5.00\n"));
    // Labels move no money: Food has $445 left and the card's payment category $45.
    let summary = crate::engine::calculate(&b, "2026-10").unwrap();
    let food = summary.categories.iter().find(|c| c.id == "food").unwrap();
    let card = summary.categories.iter().find(|c| c.id == "card-payment").unwrap();
    assert_eq!((food.activity, food.available, card.available), (-5500, 44500, 4500));
}

#[test]
fn a9_a_refund_only_month_is_negative_and_an_excluded_parent_shows_nothing() {
    let mut b = budget("A4");
    b.transactions = vec![
        line("sep", "2026-09-20", "card", "Market", json!([{"categoryId": "food", "subcategoryId": "sc-groceries", "amount": -2000}])),
        line("back", "2026-10-02", "card", "Market", json!([{"categoryId": "food", "subcategoryId": "sc-groceries", "amount": 2000}])),
    ];
    let refund_only = breakdown(&b, &request(october(&[], &[]))).unwrap();
    assert_eq!(refund_only.rows.iter().map(|r| (child(r), r.amount)).collect::<Vec<_>>(), [(Some("sc-groceries"), -2000)]);
    assert_eq!(refund_only.total, -2000);
    let both = breakdown(&b, &request(json!({"from": "2026-09", "to": "2026-10", "parentCategoryId": "food"}))).unwrap();
    assert_eq!(both.rows.iter().map(|r| (r.amount, r.transaction_count, r.line_count)).collect::<Vec<_>>(), [(0, 2, 2)], "net zero with activity stays");
    let file = csv(&b, &request(json!({"from": "2026-09", "to": "2026-10", "parentCategoryId": "food"}))).unwrap();
    assert_eq!(file, "Month,CategoryId,Category,SubcategoryId,Subcategory,Amount\n2026-09,food,Food & Drinks,sc-groceries,Groceries,20.00\n2026-10,food,Food & Drinks,sc-groceries,Groceries,-20.00\n");
    // Leaving the parent out of the filter leaves it out of every answer, CSV included.
    let excluded = json!({"from": "2026-09", "to": "2026-10", "categoryIds": ["dining"], "parentCategoryId": "food"});
    let none = breakdown(&b, &request(excluded.clone())).unwrap();
    assert!(none.rows.is_empty() && none.total == 0 && none.transaction_count == 0);
    assert_eq!(csv(&b, &request(excluded)).unwrap(), "Month,CategoryId,Category,SubcategoryId,Subcategory,Amount\n");
}

#[test]
fn a24_zero_lines_offsetting_activity_accounts_and_empty_intersections_agree_everywhere() {
    let mut b = budget("A4");
    b.transactions.extend([
        // A zero line under Coffee: no Coffee activity of its own.
        line("zero", "2026-10-03", "cash", "Kiosk", json!([{"categoryId": "food", "subcategoryId": "sc-old", "amount": 0}, {"categoryId": "food", "amount": -300}])),
        // An equal purchase and refund under the archived label: a zero row with activity.
        line("buy", "2026-10-04", "cash", "Old shop", json!([{"categoryId": "food", "subcategoryId": "sc-old", "amount": -700}])),
        line("return", "2026-10-05", "cash", "Old shop", json!([{"categoryId": "food", "subcategoryId": "sc-old", "amount": 700}])),
    ]);
    let whole = breakdown(&b, &request(october(&[], &[]))).unwrap();
    let old = whole.rows.iter().find(|r| child(r) == Some("sc-old")).unwrap();
    assert_eq!((old.amount, old.transaction_count, old.line_count, old.bucket.archived), (0, 2, 2, true), "zero line left out, offsetting kept");
    let of_food = lines(&b, &month("2026-10", &[]), None);
    assert!(!of_food.iter().any(|l| l.amount == 0));
    // Screens, the lines listed and the export add up to the report's figure.
    let report = reports::calculate(&b, &month("2026-10", &[])).unwrap();
    assert_eq!(whole.total, report.categories["food"]);
    assert_eq!(report.figures.subcategories["food"].rows.iter().map(|r| (&r.bucket, r.amount)).collect::<Vec<_>>(),
        whole.rows.iter().map(|r| (&r.bucket, r.amount)).collect::<Vec<_>>(), "the report's own rows are the breakdown's");
    assert_eq!(of_food.iter().map(|l| l.amount).sum::<i64>(), whole.total);
    assert_eq!(whole.rows.iter().map(|r| r.amount).sum::<i64>(), whole.total);
    let file = csv(&b, &request(october(&[], &[]))).unwrap();
    let exported: i64 = file.lines().skip(1).map(|row| {
        let amount = row.rsplit(',').next().unwrap();
        let (units, cents) = amount.trim_start_matches('-').split_once('.').unwrap();
        let n = units.parse::<i64>().unwrap() * 100 + cents.parse::<i64>().unwrap();
        if amount.starts_with('-') { -n } else { n }
    }).sum();
    assert_eq!(exported, whole.total);
    assert!(file.contains("2026-10,food,Food & Drinks,sc-old,Old label,0.00\n"));
    // Accounts left out stay out; an empty intersection never shows the rest.
    let cash = breakdown(&b, &request(october(&["cash"], &["food"]))).unwrap();
    assert!(lines(&b, &month("2026-10", &["cash"]), None).iter().all(|l| l.account_id == "cash"));
    assert_eq!(cash.total, 1000 + 300);
    let nothing = breakdown(&b, &request(october(&["cash"], &["dining"]))).unwrap();
    assert!(nothing.rows.is_empty());
    let no_accounts_of_it = breakdown(&b, &request(october(&["missing-account"], &[]))).unwrap();
    assert!(no_accounts_of_it.rows.is_empty());
}

#[test]
fn a25_the_csv_keeps_invariant_two_decimal_amounts_and_protects_formula_like_text() {
    let mut b = budget("A4");
    b.currency = "JPY".into();
    b.categories[0].name = "=Food".into();
    define(&mut b, json!([
        {"id": "sc-c1", "categoryId": "food", "name": "+Coffee"},
        {"id": "sc-c2", "categoryId": "food", "name": "+coffee "},
        {"id": "sc-at", "categoryId": "food", "name": "@cmd"}
    ]));
    b.transactions = vec![
        // Identical amounts on one receipt, under two same-named children.
        line("receipt", "2026-10-07", "card", "Market", json!([
            {"categoryId": "food", "subcategoryId": "sc-c1", "amount": -700},
            {"categoryId": "food", "subcategoryId": "sc-c2", "amount": -700}
        ])),
        line("refund", "2026-10-09", "card", "Market", json!([{"categoryId": "food", "subcategoryId": "sc-at", "amount": 5000}])),
    ];
    let whole = breakdown(&b, &request(october(&[], &[]))).unwrap();
    assert_eq!(lines(&b, &month("2026-10", &[]), None).iter().map(|l| l.line_key.clone()).collect::<Vec<_>>(),
        ["receipt:0", "receipt:1", "refund:0"], "distinct line keys for equal amounts");
    let ordinals: Vec<_> = whole.rows.iter().map(|r| (child(r).unwrap(), r.bucket.ordinal)).collect();
    assert_eq!(ordinals, [("sc-c1", Some(1)), ("sc-c2", Some(2)), ("sc-at", None)]);
    assert_eq!(csv(&b, &request(october(&[], &[]))).unwrap(), concat!(
        "Month,CategoryId,Category,SubcategoryId,Subcategory,Amount\n",
        "2026-10,food,'=Food,sc-c1,'+Coffee,7.00\n",
        "2026-10,food,'=Food,sc-c2,'+coffee ,7.00\n",
        "2026-10,food,'=Food,sc-at,'@cmd,-50.00\n",
    ));
    assert_eq!(protect("-1+1"), "'-1+1");
    assert_eq!(protect("\tx"), "'\tx");
    assert_eq!(protect("Plain"), "Plain");
    // A selector exports just its bucket.
    let mut p = october(&[], &[]);
    p["selector"] = json!({"categoryId": "food", "detail": "child", "subcategoryId": "sc-at"});
    assert_eq!(csv(&b, &request(p)).unwrap(), "Month,CategoryId,Category,SubcategoryId,Subcategory,Amount\n2026-10,food,'=Food,sc-at,'@cmd,-50.00\n");
}

#[test]
fn a32_category_payee_and_day_give_the_same_lines_and_children_resolve_by_their_own_parent() {
    let mut b = budget("A4");
    define(&mut b, json!([{"id": "sc-dining-coffee", "categoryId": "dining", "name": "Coffee"}]));
    b.transactions.extend([
        line("bistro", "2026-10-07", "cash", "Market", json!([{"categoryId": "dining", "subcategoryId": "sc-dining-coffee", "amount": -900}])),
        line("old", "2026-10-07", "cash", "Market", json!([{"categoryId": "food", "subcategoryId": "sc-old", "amount": -100}])),
        line("stray", "2026-10-07", "cash", "Market", json!([{"categoryId": "food", "subcategoryId": "sc-lunch", "amount": -200}])),
    ]);
    let f = reports::Filter { from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![], category_ids: vec![] };
    let of = |dimension: &str, key: &str| -> Vec<(String, String, Option<String>, i64)> {
        reports::details(&b, &f, dimension, key).unwrap().into_iter()
            .map(|c| (c.line_key, c.category_id, c.subcategory_id, c.amount)).collect()
    };
    let by_category = of("category", "food");
    let receipt: Vec<_> = by_category.iter().filter(|l| l.0.starts_with("a4-receipt")).cloned().collect();
    let by_payee: Vec<_> = of("payee", "Market").into_iter().filter(|l| l.0.starts_with("a4-receipt")).collect();
    let by_day: Vec<_> = of("day", "2026-10-07").into_iter().filter(|l| l.0.starts_with("a4-receipt")).collect();
    assert_eq!(receipt, by_payee);
    assert_eq!(receipt, by_day);
    let day = of("day", "2026-10-07");
    let under = |key: &str| day.iter().find(|l| l.0 == key).unwrap().2.clone();
    assert_eq!(under("bistro:0").as_deref(), Some("sc-dining-coffee"), "Dining's own Coffee");
    assert_eq!(under("a4-receipt:1").as_deref(), Some("sc-coffee"), "Food's Coffee");
    assert_eq!(under("old:0").as_deref(), Some("sc-old"), "an archived child still reads");
    assert_eq!(under("stray:0"), None, "another category's child is the parent's own spending");
    let wire = serde_json::to_value(reports::details(&b, &f, "day", "2026-10-07").unwrap()).unwrap();
    assert!(wire.as_array().unwrap().iter().find(|r| r["lineKey"] == "stray:0").unwrap().get("subcategoryId").is_none(), "omitted, not null");
    // The archived and plain rows of the breakdown.
    let whole = breakdown(&b, &request(october(&[], &[]))).unwrap();
    assert!(whole.rows.iter().any(|r| child(r) == Some("sc-old") && r.bucket.archived));
    assert_eq!(child(whole.rows.last().unwrap()), None);
    assert_eq!(whole.rows.last().unwrap().amount, 1000 + 200);
    // Selectors that don't fit are refused, never widened.
    let selector = |v: Value| -> LineSelector { serde_json::from_value(v).unwrap() };
    let coffee = selector(json!({"categoryId": "food", "detail": "child", "subcategoryId": "sc-coffee"}));
    assert!(reports::details_of(&b, &f, "payee", "Market", Some(&coffee)).is_err(), "not on a payee");
    assert!(reports::details_of(&b, &f, "day", "2026-10-07", Some(&coffee)).is_err(), "nor a day");
    assert!(reports::details_of(&b, &f, "category", "dining", Some(&coffee)).is_err(), "nor another category");
    for wrong in [
        json!({"categoryId": "food", "detail": "child", "subcategoryId": "sc-dining-coffee"}),
        json!({"categoryId": "food", "detail": "child", "subcategoryId": "sc-missing"}),
        json!({"categoryId": "food", "detail": "child", "subcategoryId": " "}),
        json!({"categoryId": "food", "detail": "child"}),
        json!({"categoryId": "food", "detail": "plain", "subcategoryId": "sc-coffee"}),
        json!({"categoryId": "food", "detail": "all", "subcategoryId": "sc-coffee"}),
    ] {
        assert!(reports::details_of(&b, &f, "category", "food", Some(&selector(wrong.clone()))).is_err(), "{wrong}");
        let mut p = october(&[], &[]);
        p["selector"] = wrong.clone();
        assert!(breakdown(&b, &request(p)).is_err(), "{wrong}");
    }
    let archived = selector(json!({"categoryId": "food", "detail": "child", "subcategoryId": "sc-old"}));
    assert_eq!(reports::details_of(&b, &f, "category", "food", Some(&archived)).unwrap().len(), 1, "archived children stay readable");
}

#[test]
fn the_reads_are_routed_and_malformed_requests_are_refused() {
    let b = budget("A4");
    let read = |method: &str, p: Value| crate::commands::read(&b, method, &p);
    let whole = read("subcategoryBreakdown", october(&[], &[])).unwrap();
    assert_eq!(whole["total"], 5500);
    assert_eq!(read("subcategoryCsv", october(&[], &[])).unwrap().as_str().unwrap().lines().count(), 4);
    let narrowed = read("reportDetails", json!({"from": "2026-10", "to": "2026-10", "dimension": "category", "key": "food",
        "selector": {"categoryId": "food", "detail": "plain"}})).unwrap();
    assert_eq!(narrowed.as_array().unwrap().iter().map(|r| r["lineKey"].as_str().unwrap()).collect::<Vec<_>>(), ["a4-cash:0"]);
    // The short form saved views and the assistant use reads the same.
    let short = read("reportDetails", json!({"from": "2026-10", "to": "2026-10", "dimension": "category", "key": "food",
        "subcategory": {"mode": "none"}})).unwrap();
    assert_eq!(short, narrowed);
    // `reportDrill` adds the narrowed lines up and gives the whole category's total beside them.
    let drill = read("reportDrill", json!({"from": "2026-10", "to": "2026-10", "dimension": "category", "key": "food",
        "subcategory": {"mode": "none"}})).unwrap();
    assert_eq!(drill["items"], narrowed);
    assert_eq!(drill["total"], narrowed.as_array().unwrap().iter().map(|r| r["amount"].as_i64().unwrap()).sum::<i64>());
    assert_eq!(drill["whole"], whole["total"]);
    let mut p = october(&[], &[]);
    p["subcategory"] = json!({"mode": "id", "id": "sc-coffee"});
    assert_eq!(read("subcategoryBreakdown", p).unwrap()["selected"]["amount"], 500);
    // The old requests still work as they did.
    assert_eq!(read("reportDetails", json!({"from": "2026-10", "to": "2026-10", "dimension": "payee", "key": "Market"})).unwrap().as_array().unwrap().len(), 3);
    for bad in [
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "extra": true}),
        json!({"from": "2026-10", "to": "2026-10"}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "nope"}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "selector": null}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "selector": {"categoryId": "food", "detail": "some"}}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "selector": {"categoryId": "food", "detail": "all", "x": 1}}),
        json!({"from": "2026-11", "to": "2026-10", "parentCategoryId": "food"}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "sc-coffee"}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "subcategory": null}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "subcategory": {"mode": "all"}}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "subcategory": {"mode": "id"}}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "subcategory": {"mode": "id", "id": "sc-lunch"}}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "subcategory": {"mode": "none", "id": "sc-coffee"}}),
        json!({"from": "2026-10", "to": "2026-10", "parentCategoryId": "food", "subcategory": {"mode": "none"},
            "selector": {"categoryId": "food", "detail": "plain"}}),
    ] {
        assert!(read("subcategoryBreakdown", bad.clone()).is_err(), "{bad}");
        assert!(read("subcategoryCsv", bad.clone()).is_err(), "{bad}");
    }
    assert!(read("reportDetails", json!({"from": "2026-10", "to": "2026-10", "dimension": "category", "key": "food", "selector": null})).is_err());
    assert!(read("reportDetails", json!({"from": "2026-10", "to": "2026-10", "dimension": "day", "key": "2026-10-07",
        "selector": {"categoryId": "food", "detail": "all"}})).is_err());
}

#[test]
fn labels_never_change_the_default_report_csv_or_the_ynab_register() {
    let labelled = budget("A4");
    let mut plain = labelled.clone();
    plain.extra.remove("subcategories");
    for t in &mut plain.transactions {
        for s in &mut t.splits {
            s.extra.remove("subcategoryId");
        }
    }
    let f = || reports::Filter { from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![], category_ids: vec![] };
    assert_eq!(reports::csv(&labelled, &reports::calculate(&labelled, &f()).unwrap()).unwrap(),
        reports::csv(&plain, &reports::calculate(&plain, &f()).unwrap()).unwrap());
    assert_eq!(crate::ynab::export_register(&labelled).unwrap(), crate::ynab::export_register(&plain).unwrap());
    let header = crate::ynab::export_register(&labelled).unwrap().lines().next().unwrap().to_owned();
    assert_eq!(header.split(',').count(), 11, "the fixed 11-column register");
}

/// 20.00 moved from cash to an investment account under Food: Activity, but not Spending.
fn invest(b: &mut Budget) {
    b.accounts.push(serde_json::from_value(json!({"id": "broker", "name": "Broker", "kind": "tracking", "openingBalance": 0,
        "archived": false, "accountType": "investment"})).unwrap());
    let mut moved = line("a4-invest", "2026-10-09", "cash", "Broker", json!([{"categoryId": "food", "amount": -2000}]));
    moved.transfer_account_id = Some("broker".into());
    moved.transfer_status = Some(crate::domain::Cleared::Cleared);
    b.transactions.push(moved);
}

#[test]
fn a_budget_month_gives_every_category_with_subcategories_its_activity_and_its_own_row() {
    let mut b = budget("A4");
    // Activity -55.00 is the spending; the subcategories spent 45.00, so 10.00 is the category's own.
    let food = |b: &Budget| activity(b, "2026-10").unwrap().categories["food"].clone();
    let whole = food(&b);
    assert_eq!((whole.total, whole.activity, whole.excluded, whole.own), (5500, -5500, 0, 1000));
    invest(&mut b);
    let whole = food(&b);
    assert_eq!((whole.total, whole.activity, whole.excluded, whole.own), (5500, -7500, -2000, 3000));
    let plain = whole.rows.iter().find(|r| child(r).is_none()).unwrap().amount;
    assert_eq!(whole.own, plain - whole.excluded);
    // Its rows are the breakdown's, for each category that has subcategories and no other: Dining
    // spent nothing, and is there with none.
    let month = activity(&b, "2026-10").unwrap();
    assert_eq!(month.categories.keys().collect::<Vec<_>>(), ["dining", "food"]);
    assert_eq!(month.categories["dining"], CategoryActivity { total: 0, rows: vec![], activity: 0, excluded: 0, own: 0 });
    assert_eq!(whole.rows, breakdown(&b, &request(october(&[], &[]))).unwrap().rows);
    // On the wire, and refused for anything but a month.
    let wire = crate::commands::read(&b, "subcategoryActivity", &json!({"month": "2026-10"})).unwrap();
    assert_eq!(wire["categories"]["food"]["rows"][1]["name"], "Coffee");
    assert!(crate::commands::read(&b, "subcategoryActivity", &json!({"month": "2026-13"})).is_err());
    // Without subcategories there's nothing to work out.
    b.extra.remove("subcategories");
    assert!(activity(&b, "2026-10").unwrap().categories.is_empty());
}

#[test]
fn the_report_carries_each_categorys_rows_with_their_months_averages_colours_and_change() {
    let mut b = budget("A4");
    let more: Vec<Value> = (1..=7).map(|i| json!({"id": format!("sc-n{i}"), "categoryId": "food", "name": format!("N{i}")})).collect();
    define(&mut b, json!(more));
    let spend = |id: &str, date: &str, child: Option<&str>, amount: i64| {
        let mut s = json!({"categoryId": "food", "amount": -amount});
        if let Some(c) = child { s["subcategoryId"] = json!(c); }
        line(id, date, "cash", "Shop", json!([s]))
    };
    b.transactions = vec![
        spend("a", "2026-08-03", Some("sc-groceries"), 3000), spend("b", "2026-09-03", Some("sc-groceries"), 1000),
        spend("c", "2026-10-03", Some("sc-groceries"), 6000), spend("d", "2026-08-09", Some("sc-coffee"), 500),
        spend("e", "2026-10-09", None, 700), spend("f", "2026-09-10", Some("sc-old"), 900),
        spend("g", "2026-10-11", Some("sc-n6"), 300), spend("h", "2026-10-11", Some("sc-n7"), -200),
    ];
    let of = |b: &Budget, to: &str, today: Option<&str>| {
        let f = reports::Filter { from: "2026-08".into(), to: to.into(), account_ids: vec![], category_ids: vec![] };
        reports::calculate_on(b, &f, today).unwrap()
    };
    let report = of(&b, "2026-10", None);
    let food = &report.figures.subcategories["food"];
    let shape: Vec<_> = food.rows.iter().map(|r| (r.bucket.subcategory_id.as_deref(), r.slot, r.amount, r.months.clone(), r.average)).collect();
    // Coffee and Groceries come first in the budget; the archived one takes a colour after every
    // active one, so with nine active it has none, and neither have the eighth and ninth.
    assert_eq!(shape, [
        (Some("sc-groceries"), Some(0), 10000, vec![3000, 1000, 6000], 3333),
        (Some("sc-old"), None, 900, vec![0, 900, 0], 300),
        (Some("sc-coffee"), Some(1), 500, vec![500, 0, 0], 167),
        (Some("sc-n6"), None, 300, vec![0, 0, 300], 100),
        (Some("sc-n7"), None, -200, vec![0, 0, -200], -67),
        (None, None, 700, vec![0, 0, 700], 233),
    ]);
    // Other is the folded ones: above zero for the ring, signed for a month.
    let other = food.other.as_ref().unwrap();
    assert_eq!((other.keys.clone(), other.amount, other.months.clone()), (vec!["sc-old".into(), "sc-n6".into(), "sc-n7".into()], 1200, vec![0, 900, 100]));
    // October against August and September: 60.00 against 20.00 a month.
    let change = |i: usize| food.rows[i].change.as_ref().map(|c| (c.change, c.average));
    assert_eq!((change(0), change(2), change(5)), (Some((4000, 2000)), Some((-250, 250)), Some((700, 0))));
    assert_eq!(report.figures.changes.as_ref().unwrap().categories["food"].change, food.rows.iter().filter_map(|r| r.change.as_ref()).map(|c| c.change).sum::<i64>());
    // The rows add up to the category's figure, in the range and in each month.
    assert_eq!(food.rows.iter().map(|r| r.amount).sum::<i64>(), report.categories["food"]);
    for (i, m) in report.months.iter().enumerate() {
        assert_eq!(food.rows.iter().map(|r| r.months[i]).sum::<i64>(), m.categories.get("food").copied().unwrap_or(0));
    }
    assert_eq!(food.average_per_day, Some(reports::figures::round_div(report.categories["food"], 92)));
    // This month, still going, isn't the one compared; one month alone has nothing to compare.
    let going = of(&b, "2026-10", Some("2026-10-15"));
    assert_eq!(going.figures.changes.as_ref().unwrap().month, "2026-09");
    assert_eq!(going.figures.subcategories["food"].rows[0].change.as_ref().map(|c| c.change), Some(-2000));
    assert!(of(&b, "2026-08", None).figures.subcategories["food"].rows.iter().all(|r| r.change.is_none()));
    // A budget without subcategories has none of it.
    b.extra.remove("subcategories");
    assert!(of(&b, "2026-10", None).figures.subcategories.is_empty());
}
