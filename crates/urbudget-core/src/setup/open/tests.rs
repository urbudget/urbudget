use super::*;
use crate::setup::{build, Answers};

const MONTH: &str = "2026-11";

fn budget(change: impl FnOnce(&mut Value)) -> Budget {
    let mut answers = json!({
        "name": "Home", "currency": "USD",
        "accounts": [
            {"name": "Main", "type": "checking", "balance": 320000},
            {"name": "Savings", "type": "savings", "balance": 50000},
            {"name": "Visa", "type": "creditCard", "balance": 42000, "balanceMode": "owed"}
        ],
        "template": "everyday",
        "amounts": [
            {"category": "0.0", "amount": 150000},
            {"category": "1.0", "amount": 60000},
            {"category": "0.4", "amount": 90000, "period": "year"}
        ]
    });
    change(&mut answers);
    build(&serde_json::from_value::<Answers>(answers).unwrap()).unwrap()
}
/// A step's edits, saved together as an app saves them.
fn save(b: &Budget, answers: Value) -> Budget {
    changes(b, answers).iter().fold(b.clone(), |b, edit| crate::commands::apply(b, edit.method, &edit.params).unwrap().budget)
}
fn changes(b: &Budget, answers: Value) -> Vec<Edit> {
    edits(b, &serde_json::from_value(answers).unwrap()).unwrap()
}
fn named<'a>(b: &'a Budget, name: &str) -> &'a Category {
    b.categories.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("no category {name}"))
}

/// The desktop keeps the same rules in its own code (setup.ts), read against the same cases.
#[test]
fn the_steps_left_are_the_ones_the_budget_does_not_answer() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../../../../../shared/fixtures/setup-status.json")).unwrap();
    assert!(cases.len() > 10);
    for case in cases {
        let mut b = Budget::brand_new();
        let set = |key: &str| case["budget"].get(key).cloned();
        if let Some(list) = set("accounts") { b.accounts = serde_json::from_value(list).unwrap(); }
        if let Some(list) = set("categories") { b.categories = serde_json::from_value(list).unwrap(); }
        if let Some(list) = set("transactions") { b.transactions = serde_json::from_value(list).unwrap(); }
        for key in ["sample", "importedFrom", "ynabPlanId"] {
            if let Some(value) = set(key) { b.extra.insert(key.into(), value); }
        }
        let known: Known = serde_json::from_value(case["known"].clone()).unwrap();
        let seen = serde_json::to_value(status(&b, known)).unwrap();
        assert_eq!(seen, case["status"], "{}", case["name"]);
    }
}

#[test]
fn the_plan_funds_the_month_then_the_cards() {
    let b = budget(|_| {});
    let seen = plan(&b, MONTH).unwrap();
    assert_eq!((seen.have, seen.total, seen.left, seen.short), (370000, 259500, 110500, 0));
    assert_eq!((seen.cards, seen.card.as_deref(), seen.to_cards, seen.owed, seen.cards_short), (1, Some("Visa"), 42000, 42000, 0));
    assert_eq!(seen.spare.as_ref().unwrap().id, named(&b, "Emergency fund").id);
    let last = seen.groups.last().unwrap();
    assert_eq!((last.name.as_str(), last.amount), (CARD_PAYMENTS, 42000), "the cards come last");
    assert_eq!((seen.groups[0].categories[0].name.as_str(), seen.groups[0].amount), ("Rent or mortgage", 157500));
    // The budget itself is untouched.
    assert!(b.assignments.is_empty() && !b.extra.contains_key("calculationAsOfMonth"));

    // Less than the month costs: it stops at what there is, and offers nothing to put away.
    let short = plan(&budget(|a| a["accounts"] = json!([{"name": "Main", "type": "checking", "balance": 100000}])), MONTH).unwrap();
    assert_eq!((short.total, short.left, short.short), (100000, 0, 117500));
    assert!(short.spare.is_none() && short.cards == 0);

    // Enough for the month but not for all the card owes.
    let tight = plan(&budget(|a| { a["accounts"][0]["balance"] = json!(200000); a["accounts"][1]["balance"] = json!(30000); }), MONTH).unwrap();
    assert_eq!((tight.short, tight.to_cards, tight.owed, tight.cards_short, tight.left), (0, 12500, 42000, 29500, 0));

    let bare = plan(&Budget::brand_new(), MONTH).unwrap();
    assert!(bare.groups.is_empty() && bare.have == 0);
    assert!(plan(&b, "2026-13").is_err());
}

/// The budget keeps the name its language gave the category, whatever the app speaks now.
#[test]
fn what_is_left_is_offered_to_the_emergency_fund_in_every_language() {
    for name in std::iter::once("Emergency fund").chain(Language::ALL_TRANSLATED.iter().map(|language| tr_in(*language, "Emergency fund"))) {
        let mut b = budget(|_| {});
        let at = b.categories.iter().position(|c| c.name == "Emergency fund").unwrap();
        b.categories[at].name = name.into();
        assert_eq!(plan(&b, MONTH).unwrap().spare.map(|c| c.name).as_deref(), Some(name));
    }
    let mut none = budget(|_| {});
    none.categories.retain(|c| c.name != "Emergency fund");
    assert!(plan(&none, MONTH).unwrap().spare.is_none());
}

#[test]
fn assigning_funds_the_plan_and_the_leftover_when_asked() {
    // The money is assigned in the calendar's month: a preview left open past its end is refused.
    let month = crate::engine::calculation_month(&budget(|_| {}));
    let unassigned = |b: &Budget| domain::calculate(b, &month).unwrap().ready_to_assign;
    let assign = |spare: bool| json!({"step": "assign", "month": month, "toSpare": spare});
    let fund = |b: &Budget| b.assignments.iter().find(|a| a.category_id == named(b, "Emergency fund").id).map_or(0, |a| a.amount);
    let b = budget(|_| {});
    let kept = save(&b, assign(false));
    assert_eq!((unassigned(&kept), fund(&kept)), (110500, 0));
    let away = save(&b, assign(true));
    assert_eq!((unassigned(&away), fund(&away)), (0, 110500));
    // With a target of its own, it keeps what that got.
    let mut own = budget(|_| {});
    own.categories.iter_mut().find(|c| c.name == "Emergency fund").unwrap().target = 1000;
    let own = save(&own, assign(true));
    assert_eq!((unassigned(&own), fund(&own)), (0, 110500));
    // Nothing to assign makes no edit.
    assert!(changes(&Budget::brand_new(), assign(true)).is_empty());
}

#[test]
fn accounts_and_categories_are_added_with_the_persons_groups_first() {
    let b = save(&Budget::brand_new(), json!({"step": "accounts", "accounts": [
        {"name": " Visa ", "type": "creditCard", "balance": 42000, "balanceMode": "owed"},
        {"name": "Main", "type": "checking", "balance": -500, "balanceMode": "signed"},
        {"name": " ", "type": "cash", "balance": 900}
    ]}));
    assert_eq!(b.accounts.iter().map(|a| (a.name.as_str(), a.opening_balance)).collect::<Vec<_>>(), [("Visa", -42000), ("Main", -500)]);
    let b = save(&b, json!({"step": "categories", "template": "everyday", "leftOut": ["0.0"], "added": ["Pets", ""]}));
    let groups: Vec<String> = grouped(&b).into_iter().map(|(name, _)| name).collect();
    assert_eq!((groups.first().map(String::as_str), groups.last().map(String::as_str)), (Some("Bills"), Some(CARD_PAYMENTS)));
    assert_eq!(named(&b, "Pets").group, "Other");
    assert!(!b.categories.iter().any(|c| c.name == "Rent or mortgage"));
    let seen = page(&b).unwrap();
    assert_eq!(seen.accounts.iter().map(|a| (a.kind, a.card, a.balance)).collect::<Vec<_>>(), [("creditCard", true, -42000), ("checking", false, -500)]);
    assert!(seen.groups.iter().all(|g| g.name != CARD_PAYMENTS && g.categories.iter().all(|c| c.unused && c.plain)));
    let everyday = budget_templates::list().into_iter().find(|t| t.id == "everyday").unwrap();
    assert_eq!(seen.groups[0].categories.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), everyday.groups[0].categories[1..]);
}

#[test]
fn an_unused_category_is_left_out_and_an_emptied_group_goes() {
    let mut b = budget(|_| {});
    let savings: Vec<String> = b.categories.iter().filter(|c| c.group == "Savings").map(|c| c.id.clone()).collect();
    let rent = named(&b, "Rent or mortgage").id.clone();
    b = workflows::apply(b, &json!({"type": "assignAmount", "month": MONTH, "categoryId": rent, "amount": 500})).unwrap();
    assert!(!page(&b).unwrap().groups[0].categories[0].unused);
    let removed: Vec<&String> = savings.iter().chain([&rent]).collect();
    let after = save(&b, json!({"step": "categories", "removed": removed}));
    assert!(after.categories.iter().any(|c| c.id == rent), "one with money in it stays");
    assert!(!workflows::full_group_order(&after).iter().any(|g| g == "Savings"));
    // A new category about to fill the group keeps it.
    let other = save(&b, json!({"step": "categories", "added": ["Pets"]}));
    let swapped = save(&other, json!({"step": "categories", "added": ["Cats"], "removed": [named(&other, "Pets").id]}));
    assert_eq!(swapped.categories.iter().filter(|c| c.group == "Other").map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Cats"]);
}

#[test]
fn amounts_are_saved_as_plain_targets() {
    let mut b = budget(|_| {});
    let id = |target: i64| b.categories.iter().find(|c| c.target == target).unwrap().id.clone();
    let (rent, food, dated) = (id(150000), id(60000), b.categories[1].id.clone());
    b.categories[1].extra.insert("goal".into(), json!({"goal_type": "NEED", "goal_cadence": 1}));
    b.categories[1].target = 700;
    assert!(changes(&b, json!({"step": "amounts", "amounts": [{"category": rent, "amount": 150000}], "expectedIncome": 0})).is_empty());
    let after = save(&b, json!({"step": "amounts", "expectedIncome": 400000, "amounts": [
        {"category": rent, "amount": 100000, "period": "year"}, {"category": food, "amount": 0}, {"category": dated, "amount": 5}
    ]}));
    let target = |id: &str| after.categories.iter().find(|c| c.id == id).unwrap().target;
    assert_eq!((target(&rent), target(&food), target(&dated)), (8334, 0, 700), "a target of another kind is left alone");
    assert_eq!(page(&after).unwrap().expected_income, 400000);
    let cleared = save(&after, json!({"step": "amounts", "amounts": [], "expectedIncome": 0}));
    assert!(!cleared.extra.contains_key("expectedIncome"));
}
