//! Assistant proposals and subcategories (Request 35, plan 3.7 and A20/A26): proposals stay
//! parent-only, a new parent drops the old one's subcategory on a transaction or a template, and
//! the same parent keeps it. The occurrence posted afterwards carries no stale detail.
use serde_json::{json, Value};
use urbudget_core::{domain::{validate, Budget}, schedules};
use urbudget_services::assistant::proposals::{Change, Edit, ScheduleOp};

const FIXTURE: &str = include_str!("../../../shared/fixtures/subcategories.json");

fn budget() -> Budget {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    let mut b: Budget = serde_json::from_value(fixture["budget"].clone()).unwrap();
    b.transactions = serde_json::from_value(fixture["cases"]["A2"]["transactions"].clone()).unwrap();
    b.extra.insert("schedules".into(), json!([{"id": "coffee", "nextDate": "2026-10-25", "anchorDate": "2026-10-25", "frequency": "monthly", "paused": false,
        "transaction": {"id": "template", "date": "2026-10-25", "accountId": "card", "payee": "Corner Café", "memo": "", "amount": -500,
            "status": "uncleared", "transferAccountId": null, "transferStatus": null,
            "splits": [{"categoryId": "food", "subcategoryId": "sc-coffee", "amount": -500}]}}]));
    validate(&b).unwrap();
    b
}
fn template_line(b: &Budget) -> &Value {
    &b.extra["schedules"][0]["transaction"]["splits"][0]
}

#[test]
fn a20_a_proposal_moving_a_labeled_schedule_to_another_parent_leaves_no_stale_detail() {
    let b = budget();
    let change = |category: &str| Change::Schedules { ops: vec![ScheduleOp::Change {
        id: "coffee".into(), amount: None, payee: None, category: Some(Some(category.into())), frequency: None, next_date: None,
    }] };
    // The same parent restated keeps its subcategory.
    let same = change("food").run(b.clone()).unwrap();
    assert_eq!(template_line(&same)["subcategoryId"], "sc-coffee");
    // Another parent: the template has none, and neither has what it posts.
    let mut moved = change("dining").run(b.clone()).unwrap();
    assert_eq!(template_line(&moved)["categoryId"], "dining");
    assert!(template_line(&moved).get("subcategoryId").is_none());
    assert_eq!(schedules::apply(&mut moved, "2026-10-25", None, None, false).unwrap(), 1);
    let posted: Vec<_> = moved.transactions.iter().filter(|t| t.id.starts_with("scheduled:")).collect();
    assert_eq!(posted.len(), 1, "one occurrence, no duplicate payment");
    assert_eq!(posted[0].splits[0].category_id.as_deref(), Some("dining"));
    assert!(posted[0].splits[0].extra.get("subcategoryId").is_none());
}

#[test]
fn a26_proposals_keep_or_drop_a_transactions_subcategory_and_never_set_one() {
    let b = budget();
    let edit = |category: Option<&str>| Change::Edits { edits: vec![Edit {
        id: "a2-coffee".into(), category: Some(category.map(str::to_owned)), ..Edit::default()
    }], rules: vec![] };
    let line = |b: &Budget| b.transactions.iter().find(|t| t.id == "a2-coffee").unwrap().splits[0].clone();
    assert_eq!(line(&edit(Some("food")).run(b.clone()).unwrap()).extra.get("subcategoryId"), Some(&json!("sc-coffee")));
    let moved = line(&edit(Some("dining")).run(b.clone()).unwrap());
    assert_eq!(moved.category_id.as_deref(), Some("dining"));
    assert!(moved.extra.get("subcategoryId").is_none());
    assert!(line(&edit(None).run(b.clone()).unwrap()).extra.get("subcategoryId").is_none());
    // A schedule the assistant adds is parent-only, whatever its JSON says.
    let mut schedule = b.extra["schedules"][0].clone();
    schedule["id"] = json!("added");
    let added = Change::Schedules { ops: vec![ScheduleOp::Add { schedule }] }.run(b.clone()).unwrap();
    let line = &added.extra["schedules"][1]["transaction"]["splits"][0];
    assert_eq!(line["categoryId"], "food");
    assert!(line.get("subcategoryId").is_none());
}
