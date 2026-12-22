//! Payee defaults and rules with subcategories (Request 35, plan 3.6; checks A13 and A28's
//! payee half) against the shared subcategory fixture.
use super::*;
use crate::domain::validate;
use crate::{commands, workflows};

const FIXTURE: &str = include_str!("../../../../shared/fixtures/subcategories.json");

fn base() -> Budget {
    let f: Value = serde_json::from_str(FIXTURE).unwrap();
    let b: Budget = serde_json::from_value(f["budget"].clone()).unwrap();
    validate(&b).unwrap();
    b
}
fn act(b: Budget, action: Value) -> Result<Budget, String> {
    workflows::apply(b, &action)
}
fn imported(id: &str, text: &str, amount: i64, category: Option<&str>) -> Transaction {
    let mut t: Transaction = serde_json::from_value(json!({"id": id, "date": "2026-10-20", "accountId": "card", "payee": text,
        "memo": "", "amount": amount, "status": "cleared", "splits": [{"categoryId": category, "amount": amount}],
        "transferAccountId": null, "transferStatus": null})).unwrap();
    t.extra.insert("importedPayee".into(), json!(text));
    t
}
fn pair(t: &Transaction) -> (Option<&str>, Option<&str>) {
    (t.splits[0].category_id.as_deref(), child_of(&t.splits[0]))
}
fn with_rules(rules: Value) -> Budget {
    let mut b = base();
    b.extra.insert("payeeRules".into(), rules);
    b
}

#[test]
fn a_rule_fills_its_whole_pair_and_a_default_its_own() {
    let mut b = with_rules(json!([
        {"id":"r1","match":"blue bottle","payee":"Blue Bottle","categoryId":"food","subcategoryId":"sc-coffee"},
        {"id":"r2","match":"market","payee":"Market","categoryId":null}
    ]));
    b.extra.insert("payees".into(), json!([{"id":"p","name":"Market","categoryId":"food","subcategoryId":"sc-groceries"}]));
    let mut t = imported("1", "SQ *BLUE BOTTLE 12", -450, None);
    workflows::apply_payee_rules(&b, &mut t);
    assert_eq!((t.payee.as_str(), pair(&t)), ("Blue Bottle", (Some("food"), Some("sc-coffee"))));
    // A rule that only renames brings the renamed payee's saved default pair along.
    let mut t = imported("2", "MARKET 0042", -900, None);
    workflows::apply_payee_rules(&b, &mut t);
    assert_eq!((t.payee.as_str(), pair(&t)), ("Market", (Some("food"), Some("sc-groceries"))));
    // A category already chosen stays, child and all.
    let mut t = imported("3", "SQ *BLUE BOTTLE 12", -450, Some("dining"));
    workflows::apply_payee_rules(&b, &mut t);
    assert_eq!(pair(&t), (Some("dining"), None));
}

#[test]
fn a_child_that_no_longer_holds_keeps_the_parent_and_shows_as_needing_an_update() {
    let b = with_rules(json!([
        {"id":"old","match":"kiosk","payee":"","categoryId":"food","subcategoryId":"sc-old"},
        {"id":"other","match":"deli","payee":"","categoryId":"food","subcategoryId":"sc-lunch"},
        {"id":"gone","match":"bakery","payee":"","categoryId":"food","subcategoryId":"sc-missing"}
    ]));
    for text in ["KIOSK 1", "DELI 2", "BAKERY 3"] {
        let mut t = imported("1", text, -100, None);
        workflows::apply_payee_rules(&b, &mut t);
        assert_eq!(pair(&t), (Some("food"), None), "{text}");
    }
    let (index, lines) = (Index::new(&b), Lines::new(&b));
    let rule = &b.extra["payeeRules"][0];
    let got = configured(&b, &index, &lines, rule, "card", None).unwrap();
    assert!(got.child_unavailable && got.subcategory_id.is_none());
    // A tracking account's line can't carry detail: parent only, also flagged.
    let mut tracking = b.clone();
    tracking.accounts[0].extra.insert("onBudget".into(), json!(false));
    let index = Index::new(&tracking);
    let lines = Lines::new(&tracking);
    let active = json!({"categoryId":"food","subcategoryId":"sc-coffee"});
    assert!(configured(&tracking, &index, &lines, &active, "cash", None).unwrap().child_unavailable);
}

#[test]
fn a_category_cleared_on_purpose_stays_cleared_and_the_hint_is_never_stored() {
    let b = with_rules(json!([{"id":"r","match":"market","payee":"Market","categoryId":"food","subcategoryId":"sc-groceries"}]));
    let mut t = imported("new", "MARKET 7", -900, None);
    t.extra.insert(KEEP_CATEGORY.into(), json!(true));
    let saved = commands::apply(b.clone(), "saveTransaction", &json!({"transaction": t})).unwrap().budget;
    let stored = saved.transactions.iter().find(|t| t.id == "new").unwrap();
    // The rule still renames; the manual "no category" wins.
    assert_eq!((stored.payee.as_str(), pair(stored)), ("Market", (None, None)));
    assert!(!stored.extra.contains_key(KEEP_CATEGORY));
    // An edit sending the hint doesn't store it either.
    let mut edit = stored.clone();
    edit.extra.insert(KEEP_CATEGORY.into(), json!(true));
    let saved = commands::apply(saved, "saveTransaction", &json!({"transaction": edit})).unwrap().budget;
    assert!(!saved.transactions.iter().any(|t| t.extra.contains_key(KEEP_CATEGORY)));
    // Without the hint the rule fills its pair.
    let t = imported("other", "MARKET 8", -900, None);
    let saved = commands::apply(b, "saveTransaction", &json!({"transaction": t})).unwrap().budget;
    assert_eq!(pair(saved.transactions.iter().find(|t| t.id == "other").unwrap()), (Some("food"), Some("sc-groceries")));
}

/// A13: the preview's count and records are exactly what the apply changes, for a rename only,
/// a fill only, both, and nothing.
#[test]
fn the_preview_counts_and_names_what_the_apply_changes() {
    let mut b = with_rules(json!([
        {"id":"rename","match":"corner shop","payee":"Corner Shop","categoryId":null},
        {"id":"fill","match":"bakery","payee":"","categoryId":"food","subcategoryId":"sc-groceries"},
        {"id":"both","match":"blue bottle","payee":"Blue Bottle","categoryId":"food","subcategoryId":"sc-coffee"},
        {"id":"none","match":"nowhere","payee":"Nowhere","categoryId":"dining"}
    ]));
    b.transactions = vec![
        imported("t-rename", "CORNER SHOP 1", -100, Some("dining")),
        imported("t-fill", "BAKERY 2", -200, None),
        imported("t-both", "BLUE BOTTLE 3", -300, None),
        imported("t-kept", "BLUE BOTTLE 4", -300, Some("dining")),
        imported("t-other", "SOMEWHERE", -300, None),
    ];
    b.transactions[3].payee = "Blue Bottle".into();
    for (ids, expected, renamed, filled) in [
        (json!(["rename"]), vec!["t-rename"], 1, 0),
        (json!(["fill"]), vec!["t-fill"], 0, 1),
        (json!(["both"]), vec!["t-both"], 1, 1),
        (json!(["none"]), vec![], 0, 0),
        (Value::Null, vec!["t-rename", "t-fill", "t-both"], 2, 2),
    ] {
        let request = if ids.is_null() { json!({}) } else { json!({"ruleIds": ids}) };
        let shown = commands::read(&b, "payeeRulePreview", &request).unwrap();
        assert_eq!(shown["transactionIds"], json!(expected), "{request}");
        assert_eq!((shown["count"].as_u64().unwrap() as usize, shown["renamed"].as_u64().unwrap(), shown["filled"].as_u64().unwrap()), (expected.len(), renamed, filled));
        let mut action = json!({"type":"reapplyPayeeRules","confirmedPreviewKey": shown["previewKey"]});
        if !ids.is_null() {
            action["ruleIds"] = ids.clone();
        }
        let after = act(b.clone(), action).unwrap();
        let changed: Vec<&str> = after.transactions.iter().zip(&b.transactions).filter(|(a, o)| a != o).map(|(a, _)| a.id.as_str()).collect();
        assert_eq!(changed, expected, "{request}");
    }
    let after = act(b.clone(), json!({"type":"reapplyPayeeRules"})).unwrap();
    assert_eq!(pair(after.transactions.iter().find(|t| t.id == "t-both").unwrap()), (Some("food"), Some("sc-coffee")));
    assert_eq!(pair(after.transactions.iter().find(|t| t.id == "t-fill").unwrap()), (Some("food"), Some("sc-groceries")));
}

#[test]
fn a_preview_the_budget_moved_past_is_refused_and_a_fresh_one_applies() {
    let mut b = with_rules(json!([{"id":"r","match":"bakery","payee":"","categoryId":"food","subcategoryId":"sc-groceries"}]));
    b.transactions = vec![imported("1", "BAKERY 1", -200, None)];
    let shown = commands::read(&b, "payeeRulePreview", &json!({"ruleIds":["r"]})).unwrap();
    let mut moved = b.clone();
    moved.transactions.push(imported("2", "BAKERY 2", -200, None));
    let action = json!({"type":"reapplyPayeeRules","ruleIds":["r"],"confirmedPreviewKey": shown["previewKey"]});
    let err = act(moved.clone(), action.clone()).unwrap_err();
    assert!(err.starts_with(crate::edit_review::STALE_PREVIEW), "{err}");
    let fresh = commands::read(&moved, "payeeRulePreview", &json!({"ruleIds":["r"]})).unwrap();
    assert_eq!(fresh["count"], 2);
    let applied = act(moved, json!({"type":"reapplyPayeeRules","ruleIds":["r"],"confirmedPreviewKey": fresh["previewKey"]})).unwrap();
    assert!(applied.transactions.iter().all(|t| child_of(&t.splits[0]) == Some("sc-groceries")));
    // Saving a rule and running it in one step checks the same way, with the rule in the request.
    let rule = json!({"id":"new","match":"bakery 2","payee":"Bakery","categoryId":"dining"});
    let mut two = b.clone();
    two.transactions.push(imported("2", "BAKERY 2", -200, None));
    let shown = commands::read(&two, "payeeRulePreview", &json!({"rule": rule, "ruleIds":["new"]})).unwrap();
    assert_eq!(shown["transactionIds"], json!(["2"]));
    let saved = act(two.clone(), json!({"type":"savePayeeRule","rule": rule,"apply":true,"confirmedPreviewKey": shown["previewKey"]})).unwrap();
    assert_eq!(saved.transactions[1].payee, "Bakery");
    assert!(act(b, json!({"type":"savePayeeRule","rule": rule,"apply":true,"confirmedPreviewKey": shown["previewKey"]})).unwrap_err().starts_with(crate::edit_review::STALE_PREVIEW));
}

#[test]
fn saving_a_rule_keeps_the_pair_whole_and_what_it_does_not_name() {
    let b = with_rules(json!([
        {"id":"a","match":"market","payee":"Market","categoryId":"food","subcategoryId":"sc-groceries","futureField":7},
        {"id":"b","match":"kiosk","payee":"","categoryId":"food","subcategoryId":"sc-old"}
    ]));
    let rules = |b: &Budget| b.extra["payeeRules"].clone();
    // Naming only the payee keeps the pair and unknown fields; the place in the list stays.
    let renamed = act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"a","match":"market","payee":"The Market"}})).unwrap();
    assert_eq!(rules(&renamed)[0], json!({"id":"a","match":"market","payee":"The Market","categoryId":"food","subcategoryId":"sc-groceries","futureField":7}));
    // A new category drops the old child, also when an older editor echoes it back.
    for rule in [json!({"id":"a","match":"market","categoryId":"dining"}), json!({"id":"a","match":"market","categoryId":"dining","subcategoryId":"sc-groceries"})] {
        let moved = act(b.clone(), json!({"type":"savePayeeRule","rule": rule})).unwrap();
        assert_eq!((rules(&moved)[0]["categoryId"].clone(), rules(&moved)[0].get(REFERENCE).cloned()), (json!("dining"), None));
    }
    // A child of the new category comes with it; another's, an archived one or one alone is refused.
    let lunch = act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"a","match":"market","categoryId":"dining","subcategoryId":"sc-lunch"}})).unwrap();
    assert_eq!(rules(&lunch)[0][REFERENCE], "sc-lunch");
    for rule in [
        json!({"id":"a","match":"market","categoryId":"dining","subcategoryId":"sc-coffee"}),
        json!({"id":"a","match":"market","subcategoryId":"sc-old"}),
        json!({"id":"a","match":"market","categoryId":null,"subcategoryId":"sc-coffee"}),
    ] {
        assert!(act(b.clone(), json!({"type":"savePayeeRule","rule": rule})).is_err(), "{rule}");
    }
    // Clearing the child on purpose keeps the parent; clearing the category clears both.
    let plain = act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"a","match":"market","subcategoryId":null}})).unwrap();
    assert_eq!((rules(&plain)[0]["categoryId"].clone(), rules(&plain)[0].get(REFERENCE).cloned()), (json!("food"), None));
    let cleared = act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"a","match":"market","categoryId":null}})).unwrap();
    assert_eq!((rules(&cleared)[0]["categoryId"].clone(), rules(&cleared)[0].get(REFERENCE).cloned()), (Value::Null, None));
    // An archived child the rule already had may stay while its text changes.
    let kept = act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"b","match":"kiosk 2"}})).unwrap();
    assert_eq!(rules(&kept)[1][REFERENCE], "sc-old");
    // Another rule's text is refused; a rule keeping its own is not. A new rule goes last.
    assert!(act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"c","match":"MARKET!","payee":"X"}})).unwrap_err().contains("already a rule"));
    assert!(act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"c","match":"  ","payee":"X"}})).is_err());
    assert!(act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"c","match":"deli","payee":""}})).is_err());
    let added = act(b.clone(), json!({"type":"savePayeeRule","rule":{"id":"c","match":"deli","payee":"Deli"}})).unwrap();
    assert_eq!(rules(&added)[2], json!({"id":"c","match":"deli","payee":"Deli","categoryId":null}));
    let deleted = act(added, json!({"type":"deletePayeeRule","id":"a"})).unwrap();
    assert_eq!(rules(&deleted).as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["b", "c"]);
    assert!(act(deleted, json!({"type":"deletePayeeRule","id":"a"})).is_err());
}

#[test]
fn saving_a_payee_keeps_its_default_pair_whole() {
    let mut b = base();
    b.extra.insert("payees".into(), json!([{"id":"p","name":"Market","categoryId":"food","subcategoryId":"sc-groceries","note":1}]));
    let payees = |b: &Budget| b.extra["payees"].clone();
    // A whole-record echo with a new category drops the old child (iOS and Android send the record back).
    let moved = act(b.clone(), json!({"type":"savePayee","record":{"id":"p","name":"Market","categoryId":"dining","subcategoryId":"sc-groceries","note":1}})).unwrap();
    assert_eq!(payees(&moved)[0], json!({"id":"p","name":"Market","categoryId":"dining","note":1}));
    let child = act(b.clone(), json!({"type":"savePayee","record":{"id":"p","name":"Market","subcategoryId":"sc-coffee"}})).unwrap();
    assert_eq!(payees(&child)[0][REFERENCE], "sc-coffee");
    assert!(act(b.clone(), json!({"type":"savePayee","record":{"id":"p","name":"Market","categoryId":"__rta","subcategoryId":"sc-coffee"}})).is_err());
    let unassigned = act(b.clone(), json!({"type":"savePayee","record":{"id":"p","name":"Market","categoryId":"__rta"}})).unwrap();
    assert_eq!(payees(&unassigned)[0], json!({"id":"p","name":"Market","categoryId":"__rta","note":1}));
    // A rename into an existing payee keeps one entry with one whole pair.
    let mut two = b.clone();
    two.extra.insert("payees".into(), json!([
        {"id":"p","name":"Market","categoryId":"food","subcategoryId":"sc-groceries"},
        {"id":"q","name":"Grocer","categoryId":"dining"}
    ]));
    let merged = act(two, json!({"type":"renamePayee","from":"Grocer","to":"Market"})).unwrap();
    assert_eq!(payees(&merged), json!([{"id":"p","name":"Market","categoryId":"food","subcategoryId":"sc-groceries"}]));
}

#[test]
fn sync_takes_whole_pairs_and_asks_only_across_categories() {
    let p = |c: Option<&str>, s: Option<&str>| json!({"categoryId": c, "subcategoryId": s});
    let base = p(Some("food"), Some("sc-groceries"));
    assert_eq!(merge_pair(Some(&base), &base, &base), PairMerge::Same);
    assert_eq!(merge_pair(Some(&base), &p(Some("dining"), None), &base), PairMerge::Local);
    assert_eq!(merge_pair(Some(&base), &base, &p(Some("food"), Some("sc-coffee"))), PairMerge::Cloud);
    assert_eq!(merge_pair(Some(&base), &p(Some("food"), None), &p(Some("food"), Some("sc-coffee"))), PairMerge::Local);
    assert_eq!(merge_pair(Some(&base), &p(Some("dining"), Some("sc-lunch")), &p(Some("food"), Some("sc-coffee"))), PairMerge::Review);
    assert_eq!(merge_pair(None, &p(Some("dining"), None), &p(Some("food"), None)), PairMerge::Review);
    let mut into = json!({"id":"r","categoryId":"food","subcategoryId":"sc-groceries","match":"x"});
    take_pair(&mut into, &p(Some("dining"), None));
    assert_eq!(into, json!({"id":"r","categoryId":"dining","match":"x"}));
    let list = [json!({"name":"A"}), json!({"name":"A","categoryId":"food","subcategoryId":"sc-coffee"})];
    assert_eq!(surviving(&list, "A"), Some(1));
}

#[test]
fn imports_and_shortcuts_get_configured_pairs_only() {
    let mut b = with_rules(json!([{"id":"r","match":"blue bottle","payee":"Blue Bottle","categoryId":"food","subcategoryId":"sc-coffee"}]));
    b.extra.insert("payees".into(), json!([{"id":"p","name":"Market","categoryId":"food","subcategoryId":"sc-groceries"}]));
    let evidence = evidence(&b, "SQ *Blue-Bottle 12");
    assert_eq!((evidence.normalized.as_str(), evidence.rule_id.as_deref()), ("sq blue bottle 12", Some("r")));
    // The winning rule's configured pair for a card line.
    let rule = payee_rule(&b, "BLUE BOTTLE 1").unwrap();
    let got = configured(&b, &Index::new(&b), &Lines::new(&b), rule, "card", None).unwrap();
    assert_eq!((rule["id"].as_str(), got.subcategory_id.as_deref()), (Some("r"), Some("sc-coffee")));
    assert_eq!(usual_child(&b, "Blue Bottle", "food", "card").as_deref(), Some("sc-coffee"));
    assert_eq!(usual_child(&b, "Market", "food", "card").as_deref(), Some("sc-groceries"));
    // Only for exactly that parent, and never from history.
    assert_eq!(usual_child(&b, "Market", "dining", "card"), None);
    b.transactions = vec![serde_json::from_value(json!({"id":"h","date":"2026-10-01","accountId":"card","payee":"Kiosk","memo":"","amount":-100,
        "status":"cleared","splits":[{"categoryId":"food","subcategoryId":"sc-coffee","amount":-100}],"transferAccountId":null,"transferStatus":null})).unwrap()];
    assert_eq!(usual_child(&b, "Kiosk", "food", "card"), None);
    // A refund gets a child only when every expense it may refund agrees on one active child.
    let line = |child: Option<&str>| {
        let mut t = b.transactions[0].clone();
        crate::subcategories::set_child(&mut t.splits[0], child.map(String::from));
        t
    };
    let (coffee, coffee2, groceries, plain) = (line(Some("sc-coffee")), line(Some("sc-coffee")), line(Some("sc-groceries")), line(None));
    assert_eq!(refund_child(&b, "card", "food", &[(&coffee, &coffee.splits[0]), (&coffee2, &coffee2.splits[0])]).as_deref(), Some("sc-coffee"));
    assert_eq!(refund_child(&b, "card", "food", &[(&coffee, &coffee.splits[0]), (&groceries, &groceries.splits[0])]), None);
    assert_eq!(refund_child(&b, "card", "food", &[(&coffee, &coffee.splits[0]), (&plain, &plain.splits[0])]), None);
    assert_eq!(refund_child(&b, "card", "food", &[]), None);
}
