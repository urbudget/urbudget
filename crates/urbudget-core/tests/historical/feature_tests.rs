//! Subcategory, payee-pair, loan and format cases of the merge (brief 01 wave 2a: A11, A15, A29,
//! A35, X03, X19 and the merge half of X01/X10). All data is synthetic.
use super::*;
use crate::domain::tests::{purchase, sample};
use crate::domain::{AccountKind, Cleared, Split};

fn defs(list: &[(&str, &str, &str)]) -> Value {
    json!(list.iter().map(|(id, parent, name)| json!({"id": id, "categoryId": parent, "name": name})).collect::<Vec<_>>())
}
fn with_children() -> Budget {
    let mut b = sample();
    b.categories.push(Category { extra: Default::default(), id: "dining".into(), name: "Dining".into(), group: "Living".into(), target: 0 });
    b.extra.insert("subcategories".into(), defs(&[("sc-coffee", "food", "Coffee"), ("sc-groceries", "food", "Groceries"), ("sc-bakery", "food", "Bakery"), ("sc-tea", "food", "Tea")]));
    let mut t = purchase();
    t.id = "t1".into();
    t.status = Cleared::Uncleared;
    t.splits[0].extra.insert("subcategoryId".into(), json!("sc-coffee"));
    b.transactions = vec![t];
    b.schema_version = 3;
    b
}
fn child(b: &Budget, t: &str, line: usize) -> Option<String> {
    b.transactions.iter().find(|x| x.id == t)?.splits.get(line)?.extra.get("subcategoryId")?.as_str().map(str::to_owned)
}
fn relabel(b: &mut Budget, t: &str, line: usize, to: Option<&str>) {
    let s = &mut b.transactions.iter_mut().find(|x| x.id == t).unwrap().splits[line];
    crate::subcategories::set_child(s, to.map(str::to_owned));
}
fn reviewed(conflicts: &[Conflict], side: &str) -> ReviewedChoices {
    conflicts.iter().map(|c| (c.key.clone(), ReviewedChoice { side: side.into(), fingerprint: c.fingerprint.clone() })).collect()
}

#[test]
fn a11_additions_disjoint_edits_competing_labels_clears_and_renames_settle_without_asking() {
    let base = with_children();
    // Independent additions keep both, in order.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra["subcategories"].as_array_mut().unwrap().push(json!({"id":"sc-snacks","categoryId":"food","name":"Snacks"}));
    remote.extra["subcategories"].as_array_mut().unwrap().push(json!({"id":"sc-lunch","categoryId":"food","name":"Lunch"}));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty() && merged.recovery.is_empty());
    let ids: Vec<&str> = merged.budget.extra["subcategories"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["sc-coffee", "sc-groceries", "sc-bakery", "sc-tea", "sc-snacks", "sc-lunch"]);

    // Clearing on one device and relabeling on another both survive, in both directions.
    for clearing_is_local in [true, false] {
        let (mut local, mut remote) = (base.clone(), base.clone());
        let (clearing, relabeling) = if clearing_is_local { (&mut local, &mut remote) } else { (&mut remote, &mut local) };
        clearing.transactions[0].status = Cleared::Cleared;
        relabel(relabeling, "t1", 0, Some("sc-groceries"));
        let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
        assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
        assert!(merged.recovery.is_empty());
        assert_eq!(merged.budget.transactions[0].status, Cleared::Cleared);
        assert_eq!(child(&merged.budget, "t1", 0).as_deref(), Some("sc-groceries"));
    }

    // Competing labels: the merging device keeps its own, and lists the other for recovery.
    for (mine, theirs) in [("sc-groceries", "sc-tea"), ("sc-tea", "sc-groceries")] {
        let (mut local, mut remote) = (base.clone(), base.clone());
        relabel(&mut local, "t1", 0, Some(mine));
        relabel(&mut remote, "t1", 0, Some(theirs));
        let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
        assert!(merged.conflicts.is_empty());
        assert_eq!(child(&merged.budget, "t1", 0).as_deref(), Some(mine));
        assert_eq!(merged.recovery, vec![LabelLoss { kind: "transaction", id: "t1".into(), field: "subcategoryId", local: json!(mine), remote: json!(theirs) }]);
        assert!(merged.needs_recovery_copy());
    }

    // An explicit clear is a change: alone it wins, against a relabel the merging device's.
    let (mut local, remote) = (base.clone(), base.clone());
    relabel(&mut local, "t1", 0, None);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(child(&merged.budget, "t1", 0), None);
    assert!(merged.recovery.is_empty());
    let mut remote = base.clone();
    relabel(&mut remote, "t1", 0, Some("sc-tea"));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(child(&merged.budget, "t1", 0), None);
    assert_eq!(merged.recovery[0].local, Value::Null);

    // Two renames of one definition: this device's name, without a question.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra["subcategories"][0]["name"] = json!("Coffee shop");
    remote.extra["subcategories"][0]["name"] = json!("Café");
    remote.extra["subcategories"][1]["archived"] = json!(true);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.budget.extra["subcategories"][0]["name"], "Coffee shop");
    assert_eq!(merged.budget.extra["subcategories"][1]["archived"], true, "an archive merges beside a rename");
    assert_eq!(merged.recovery, vec![LabelLoss { kind: "subcategory", id: "sc-coffee".into(), field: "name", local: json!("Coffee shop"), remote: json!("Café") }]);

    // Genuine money conflicts still show both paths, with each side's labels.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions[0].amount = -6000;
    local.transactions[0].splits[0].amount = -6000;
    remote.transactions[0].amount = -7000;
    remote.transactions[0].splits[0].amount = -7000;
    relabel(&mut remote, "t1", 0, Some("sc-tea"));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.conflicts.len(), 1);
    let c = &merged.conflicts[0];
    assert_eq!((c.key.as_str(), c.field.as_deref()), ("transaction/t1/amount", Some("amount")));
    // Each path as its two names, for the clients' isolating helper to join (brief 03 wave 3).
    assert_eq!(c.local["lines"][0]["category"], json!({"type": "categoryPath", "category": "Food", "subcategory": "Coffee"}));
    assert_eq!(c.remote["lines"][0]["category"], json!({"type": "categoryPath", "category": "Food", "subcategory": "Tea"}));
    assert!(merged.recovery.is_empty());
}

#[test]
fn a11_two_devices_converge_after_two_further_syncs() {
    // A and B both relabel offline. A syncs first; B merges A's upload; A takes B's. Then no
    // device has anything left to merge or upload.
    let base = with_children();
    let (mut a, mut b) = (base.clone(), base.clone());
    relabel(&mut a, "t1", 0, Some("sc-tea"));
    a.transactions[0].memo = "From A".into();
    relabel(&mut b, "t1", 0, Some("sc-bakery"));
    b.transactions[0].status = Cleared::Cleared;
    // A uploads (cloud had nothing new).
    let cloud_1 = a.clone();
    // B merges the cloud's version: B's label stays, A's memo arrives, B's status stays.
    let on_b = merge(Some(&base), &b, &cloud_1, &Choices::new()).unwrap();
    assert!(on_b.conflicts.is_empty());
    assert_eq!(child(&on_b.budget, "t1", 0).as_deref(), Some("sc-bakery"));
    assert_eq!((on_b.budget.transactions[0].memo.as_str(), on_b.budget.transactions[0].status), ("From A", Cleared::Cleared));
    assert_eq!(on_b.recovery.len(), 1);
    let cloud_2 = on_b.budget.clone();
    // A takes B's result unchanged: a one-sided update, no recovery, nothing to upload.
    let on_a = merge(Some(&cloud_1), &a, &cloud_2, &Choices::new()).unwrap();
    assert!(on_a.conflicts.is_empty() && on_a.recovery.is_empty() && on_a.notes.is_empty());
    assert_eq!(on_a.budget, cloud_2);
    // A second sync on each: identical copies, nothing to do.
    for device in [&on_a.budget, &cloud_2] {
        let again = merge(Some(&cloud_2), device, &cloud_2, &Choices::new()).unwrap();
        assert!(again.conflicts.is_empty() && again.recovery.is_empty());
        assert_eq!(&again.budget, &cloud_2);
    }
}

#[test]
fn labels_reattach_by_line_identity_and_never_by_position_alone() {
    let mut base = with_children();
    // Two lines with leg IDs; an amount change on one side, a relabel on the other.
    let t = &mut base.transactions[0];
    t.amount = -8000;
    t.splits = vec![
        Split { extra: json!({"legId": "lg-a", "subcategoryId": "sc-coffee"}).as_object().unwrap().clone().into(), category_id: Some("food".into()), amount: -5000 },
        Split { extra: json!({"legId": "lg-b"}).as_object().unwrap().clone().into(), category_id: Some("dining".into()), amount: -3000 },
    ];
    let (mut local, mut remote) = (base.clone(), base.clone());
    // Reordered and resized on the cloud; relabeled here.
    remote.transactions[0].splits.reverse();
    remote.transactions[0].splits[0].amount = -2000;
    remote.transactions[0].splits[1].amount = -6000;
    remote.transactions[0].amount = -8000;
    relabel(&mut local, "t1", 0, Some("sc-groceries"));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let lines = &merged.budget.transactions[0].splits;
    assert_eq!((lines[1].amount, lines[1].extra["legId"].as_str(), lines[1].extra["subcategoryId"].as_str()), (-6000, Some("lg-a"), Some("sc-groceries")));
    assert!(!lines[0].extra.contains_key("subcategoryId"));

    // The same without leg IDs and a changed structure: no transplant, the unit is reviewed.
    let mut plain = base.clone();
    for s in &mut plain.transactions[0].splits {
        s.extra.remove("legId");
    }
    let (mut local, mut remote) = (plain.clone(), plain.clone());
    remote.transactions[0].splits.push(Split { extra: Default::default(), category_id: Some("food".into()), amount: -1000 });
    remote.transactions[0].splits[0].amount = -4000;
    relabel(&mut local, "t1", 0, Some("sc-groceries"));
    let merged = merge(Some(&plain), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["transaction/t1/amount"]);

    // An unchanged structure with distinct lines matches by position; amounts may change.
    let (mut local, mut remote) = (plain.clone(), plain.clone());
    remote.transactions[0].splits[0].amount = -4000;
    remote.transactions[0].splits[1].amount = -4000;
    relabel(&mut local, "t1", 0, Some("sc-tea"));
    let merged = merge(Some(&plain), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!((merged.budget.transactions[0].splits[0].amount, child(&merged.budget, "t1", 0).as_deref()), (-4000, Some("sc-tea")));

    // A changed parent never inherits the old parent's label: a move against a relabel asks.
    let (mut local, mut remote) = (base.clone(), base.clone());
    crate::subcategories::set_pair(&mut local.transactions[0].splits[0], Some("dining".into()), None);
    relabel(&mut remote, "t1", 0, Some("sc-tea"));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.conflicts.len(), 1);
    assert_eq!(merged.conflicts[0].local["lines"][0]["category"], "Dining");
    // A move alone carries no label to the new parent.
    let merged = merge(Some(&base), &local, &base, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.budget.transactions[0].splits[0].category_id.as_deref(), Some("dining"));
    assert_eq!(child(&merged.budget, "t1", 0), None);
}

#[test]
fn schedule_templates_settle_labels_beside_amount_edits() {
    let mut base = with_children();
    let mut template = base.transactions[0].clone();
    template.id = "template".into();
    base.extra.insert("schedules".into(), json!([{"id":"coffee","frequency":"monthly","nextDate":"2026-11-01","anchorDate":"2026-11-01","transaction":template}]));
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra["schedules"][0]["transaction"]["splits"][0]["subcategoryId"] = json!("sc-tea");
    remote.extra["schedules"][0]["transaction"]["amount"] = json!(-9000);
    remote.extra["schedules"][0]["transaction"]["splits"][0]["amount"] = json!(-9000);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let t = &merged.budget.extra["schedules"][0]["transaction"];
    assert_eq!((t["amount"].as_i64(), t["splits"][0]["subcategoryId"].as_str()), (Some(-9000), Some("sc-tea")));
    // Competing template labels: the merging device's.
    let mut remote = base.clone();
    remote.extra["schedules"][0]["transaction"]["splits"][0]["subcategoryId"] = json!("sc-bakery");
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.budget.extra["schedules"][0]["transaction"]["splits"][0]["subcategoryId"], "sc-tea");
    assert_eq!(merged.recovery[0].kind, "schedule");
}

#[test]
fn a29_payee_and_rule_pairs_are_reviewed_as_complete_pairs() {
    for start_child in [None, Some("sc-coffee")] {
        let mut base = with_children();
        let mut payee = json!({"id":"p1","name":"Corner Café","categoryId":"food"});
        let mut rule = json!({"id":"r1","match":"CORNER","payee":"Corner Café","categoryId":"food"});
        if let Some(c) = start_child {
            payee["subcategoryId"] = json!(c);
            rule["subcategoryId"] = json!(c);
        }
        base.extra.insert("payees".into(), json!([payee]));
        base.extra.insert("payeeRules".into(), json!([rule]));
        for local_moves in [true, false] {
            let (mut local, mut remote) = (base.clone(), base.clone());
            let (mover, labeler) = if local_moves { (&mut local, &mut remote) } else { (&mut remote, &mut local) };
            for key in ["payees", "payeeRules"] {
                // The moving side clears the child with the parent; the other picks Food › Bakery.
                mover.extra[key][0]["categoryId"] = json!("dining");
                mover.extra[key][0].as_object_mut().unwrap().remove("subcategoryId");
                labeler.extra[key][0]["subcategoryId"] = json!("sc-bakery");
            }
            let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
            let mut keys: Vec<&str> = merged.conflicts.iter().map(|c| c.key.as_str()).collect();
            keys.sort();
            assert_eq!(keys, ["payee/p1/categoryId", "payeeRule/r1/categoryId"]);
            let (moved, labeled) = (json!("Dining"), json!({"type": "categoryPath", "category": "Food", "subcategory": "Bakery"}));
            let c = merged.conflicts.iter().find(|c| c.key == "payee/p1/categoryId").unwrap();
            assert_eq!((&c.local, &c.remote), if local_moves { (&moved, &labeled) } else { (&labeled, &moved) });
            for side in ["local", "cloud"] {
                let resolved = merge_reviewed(Some(&base), &local, &remote, &reviewed(&merged.conflicts, side)).unwrap();
                assert!(resolved.conflicts.is_empty());
                for key in ["payees", "payeeRules"] {
                    let r = &resolved.budget.extra[key][0];
                    let pair = (r["categoryId"].as_str(), r.get("subcategoryId").and_then(Value::as_str));
                    // Never Dining › Bakery.
                    assert!(pair == (Some("dining"), None) || pair == (Some("food"), Some("sc-bakery")), "{pair:?}");
                }
            }
        }
    }
    // Same-parent competing labels settle; a rename against a new child merges independently.
    let mut base = with_children();
    base.extra.insert("payees".into(), json!([{"id":"p1","name":"Corner Café","categoryId":"food","subcategoryId":"sc-coffee","note":"kept"}]));
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra["payees"][0]["subcategoryId"] = json!("sc-tea");
    remote.extra["payees"][0]["subcategoryId"] = json!("sc-bakery");
    remote.extra["payees"][0]["name"] = json!("Corner Cafe");
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.budget.extra["payees"][0], json!({"id":"p1","name":"Corner Cafe","categoryId":"food","subcategoryId":"sc-tea","note":"kept"}));
    assert_eq!(merged.recovery[0].kind, "payee");
}

#[test]
fn a29_same_name_payee_additions_keep_one_intact_default() {
    let base = with_children();
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra.insert("payees".into(), json!([{"id":"pl","name":"Bakery Street","categoryId":"food","subcategoryId":"sc-bakery","futureKey":1}]));
    remote.extra.insert("payees".into(), json!([{"id":"pr","name":"bakery street","categoryId":"dining"}]));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.budget.extra["payees"], json!([{"id":"pl","name":"Bakery Street","categoryId":"food","subcategoryId":"sc-bakery","futureKey":1}]));
}

/// Brief 01 wave 3: the pairs go through 03b's `merge_pair` / `take_pair`, so a pair is always one
/// side's whole and the two sides compare as 03b reads them: a category cleared to null on one
/// device and removed on the other is the same choice, not a question.
#[test]
fn a29_pairs_merge_through_03bs_contract_and_stay_whole() {
    let mut base = with_children();
    base.extra.insert("payees".into(), json!([{"id":"p1","name":"Corner Café","categoryId":"food","subcategoryId":"sc-coffee"}]));
    base.extra.insert("payeeRules".into(), json!([{"id":"r1","match":"CORNER","payee":"Corner Café","categoryId":"food","subcategoryId":"sc-coffee"}]));
    // Both cleared the default, as two writers write it.
    let (mut local, mut remote) = (base.clone(), base.clone());
    for key in ["payees", "payeeRules"] {
        local.extra[key][0]["categoryId"] = Value::Null;
        local.extra[key][0].as_object_mut().unwrap().remove("subcategoryId");
        let r = remote.extra[key][0].as_object_mut().unwrap();
        r.remove("categoryId");
        r.remove("subcategoryId");
    }
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    for key in ["payees", "payeeRules"] {
        let r = &merged.budget.extra[key][0];
        assert_eq!((r.get("categoryId").and_then(Value::as_str), r.get("subcategoryId")), (None, None), "{key}");
    }
    // A child cleared here against a new child there under the same parent: step 4 keeps this
    // device's whole pair (Food, no child) and lists the other; never a child from one side and
    // a category from the other.
    let (mut local, mut remote) = (base.clone(), base.clone());
    for key in ["payees", "payeeRules"] {
        local.extra[key][0].as_object_mut().unwrap().remove("subcategoryId");
        remote.extra[key][0]["subcategoryId"] = json!("sc-tea");
    }
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    for key in ["payees", "payeeRules"] {
        let r = &merged.budget.extra[key][0];
        assert_eq!((r["categoryId"].as_str(), r.get("subcategoryId")), (Some("food"), None), "{key}");
    }
    let mut kinds: Vec<&str> = merged.recovery.iter().map(|l| l.kind).collect();
    kinds.sort();
    assert_eq!(kinds, ["payee", "payeeRule"]);
    // Without a base, an absent child is no clear: the other side's child comes with its category.
    let merged = merge(None, &local, &remote, &Choices::new()).unwrap();
    for key in ["payees", "payeeRules"] {
        let r = &merged.budget.extra[key][0];
        assert_eq!((r["categoryId"].as_str(), r["subcategoryId"].as_str()), (Some("food"), Some("sc-tea")), "{key}");
    }
}

/// Same-name payees from the two sides: 03b's `surviving` picks the one with a default, this
/// side's first, and it keeps its own whole pair and unknown fields.
#[test]
fn a29_same_name_payees_keep_the_one_surviving_picks() {
    let base = with_children();
    // This side's has no default; the other's has Food › Bakery: the other's survives whole.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra.insert("payees".into(), json!([{"id":"pl","name":"Bakery Street"}]));
    remote.extra.insert("payees".into(), json!([{"id":"pr","name":" bakery street ","categoryId":"food","subcategoryId":"sc-bakery","futureKey":2}]));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.budget.extra["payees"], json!([{"id":"pr","name":" bakery street ","categoryId":"food","subcategoryId":"sc-bakery","futureKey":2}]));
    // Both with a default: this side's, as before.
    remote.extra["payees"][0]["name"] = json!("BAKERY STREET");
    local.extra["payees"][0]["categoryId"] = json!("dining");
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.budget.extra["payees"], json!([{"id":"pl","name":"Bakery Street","categoryId":"dining"}]));
    // Payees both sides already had, and different names, are untouched.
    let mut shared = base.clone();
    shared.extra.insert("payees".into(), json!([{"id":"a","name":"Shop"},{"id":"b","name":"Shop"}]));
    let (mut local, mut remote) = (shared.clone(), shared.clone());
    local.extra["payees"].as_array_mut().unwrap().push(json!({"id":"c","name":"Market"}));
    remote.extra["payees"].as_array_mut().unwrap().push(json!({"id":"d","name":"Kiosk","categoryId":"food"}));
    let merged = merge(Some(&shared), &local, &remote, &Choices::new()).unwrap();
    let ids: Vec<&str> = merged.budget.extra["payees"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["a", "b", "c", "d"]);
}

#[test]
fn a_deleted_definition_still_named_by_a_merged_line_comes_back_with_a_note() {
    let mut base = with_children();
    base.transactions.clear();
    let (mut local, mut remote) = (base.clone(), base.clone());
    // Undo of a create here; a purchase using it on the other device.
    local.extra["subcategories"].as_array_mut().unwrap().retain(|d| d["id"] != "sc-tea");
    let mut t = purchase();
    t.id = "t2".into();
    t.splits[0].extra.insert("subcategoryId".into(), json!("sc-tea"));
    remote.transactions.push(t);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    let ids: Vec<&str> = merged.budget.extra["subcategories"].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["sc-coffee", "sc-groceries", "sc-bakery", "sc-tea"]);
    assert_eq!(merged.notes.len(), 1);
    // Deleted and unused: stays deleted, no note.
    let merged = merge(Some(&base), &local, &base, &Choices::new()).unwrap();
    assert!(merged.budget.extra["subcategories"].as_array().unwrap().iter().all(|d| d["id"] != "sc-tea"));
    assert!(merged.notes.is_empty());
}

#[test]
fn a_definition_keeps_its_parent_against_a_damaged_writer() {
    let base = with_children();
    let (mut local, remote) = (base.clone(), base.clone());
    local.extra["subcategories"][0]["categoryId"] = json!("dining");
    local.extra["subcategories"][0]["name"] = json!("Espresso");
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.budget.extra["subcategories"][0], json!({"id":"sc-coffee","categoryId":"food","name":"Espresso"}));
    assert_eq!(merged.notes.len(), 1);
}

#[test]
fn x01_distinct_features_on_two_plain_devices_converge_at_schema_3_and_f11_alone_stays_2() {
    let mut base = sample();
    base.transactions = vec![purchase()];
    assert_eq!(base.schema_version, 2);
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra.insert("subcategories".into(), defs(&[("sc-coffee", "food", "Coffee")]));
    crate::format::raise_to_floor(&mut local, 2);
    crate::reconciled::set(&mut remote.accounts[0], true);
    crate::format::raise_to_floor(&mut remote, 2);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!(merged.budget.schema_version, 3);
    assert!(crate::reconciled::protected(&merged.budget.accounts[0]));
    assert!(merged.budget.extra.contains_key("subcategories"));
    // A plain device's merge of an upgraded copy takes the floor too, even when it kept nothing.
    let merged = merge(Some(&base), &base, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.budget.schema_version, 3);
    // F11 alone on one side and an ordinary edit on the other: still schema 2.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.categories[0].extra.insert(crate::forecast_treatment::KEY.into(), json!("everyday"));
    remote.transactions[0].memo = "Lunch".into();
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.budget.schema_version, 2);
    assert_eq!(merged.budget.categories[0].extra[crate::forecast_treatment::KEY], "everyday");
}

#[test]
fn f05_and_f11_and_labels_survive_a_combined_merge() {
    let base = with_children();
    let (mut local, mut remote) = (base.clone(), base.clone());
    crate::reconciled::set(&mut local.accounts[1], true);
    relabel(&mut local, "t1", 0, Some("sc-tea"));
    remote.categories[0].extra.insert(crate::forecast_treatment::KEY.into(), json!("everyday"));
    remote.transactions[0].status = Cleared::Reconciled;
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty() && merged.recovery.is_empty());
    let b = &merged.budget;
    assert!(crate::reconciled::protected(&b.accounts[1]));
    assert_eq!(b.categories[0].extra[crate::forecast_treatment::KEY], "everyday");
    assert_eq!((b.transactions[0].status, child(b, "t1", 0).as_deref()), (Cleared::Reconciled, Some("sc-tea")));
}

#[test]
fn the_base_amount_and_cadence_are_one_choice() {
    let base = sample();
    let mut amount = base.clone();
    amount.categories[0].target += 15000;
    let mut weekly = base.clone();
    weekly.categories[0].extra.insert("goal".into(), json!({"goal_type":"NEED","goal_cadence":2}));
    let review = merge(Some(&base), &amount, &weekly, &Choices::new()).unwrap();
    assert_eq!(review.conflicts.len(), 1);
    assert_eq!(review.conflicts[0].key, "category/food/target");
    for (side, expected) in [("local", amount.clone()), ("cloud", weekly.clone())] {
        let resolved = merge(Some(&base), &amount, &weekly, &Choices::from([("*".into(), side.into())])).unwrap();
        assert_eq!(resolved.budget.categories[0], expected.categories[0]);
    }
}

#[test]
fn a_snooze_merges_apart_from_the_amount() {
    let mut base = sample();
    base.categories[0].extra.insert("goal".into(), json!({"goal_type":"NEED","goal_cadence":1,"goal_snoozed_at":null}));
    let mut amount = base.clone();
    amount.categories[0].target += 15000;
    let mut snoozed = base.clone();
    snoozed.categories[0].extra.get_mut("goal").unwrap()["goal_snoozed_at"] = json!("2026-12-01");
    for (local, remote) in [(&amount, &snoozed), (&snoozed, &amount)] {
        let merged = merge(Some(&base), local, remote, &Choices::new()).unwrap();
        assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
        let food = &merged.budget.categories[0];
        assert_eq!(food.target, amount.categories[0].target);
        assert_eq!(food.extra["goal"]["goal_snoozed_at"], "2026-12-01");
        assert_eq!(food.extra["goal"]["goal_cadence"], 1);
    }
    // A new cadence still asks with the amount, and the answer keeps the other side's snooze.
    let mut weekly = snoozed.clone();
    weekly.categories[0].extra.get_mut("goal").unwrap()["goal_cadence"] = json!(2);
    let review = merge(Some(&base), &amount, &weekly, &Choices::new()).unwrap();
    assert_eq!(review.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["category/food/target"]);
    let resolved = merge(Some(&base), &amount, &weekly, &Choices::from([("*".into(), "local".into())])).unwrap();
    let food = &resolved.budget.categories[0];
    assert_eq!((food.target, &food.extra["goal"]["goal_cadence"], &food.extra["goal"]["goal_snoozed_at"]), (amount.categories[0].target, &json!(1), &json!("2026-12-01")));
}

/// Request 59: `targetChanges` merges as the category's other extras do (F11's path), as one
/// field beside `target` and `goal`. Two devices that each add a different month both changed it,
/// so that is one choice of whole list; a removal on one side with a base edit on the other merges
/// without asking. Nothing raises the schema.
#[test]
fn target_changes_merge_as_a_category_extra() {
    use crate::target_changes::KEY;
    let mut base = sample();
    base.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
    base.categories[0].extra.insert(KEY.into(), json!([{"from": "2027-01", "target": 25000}]));
    let add = |b: &Budget, from: &str, target: i64| crate::workflows::apply(b.clone(), &json!({
        "type": "setTargetChange", "categoryId": "food", "from": from, "target": target, "goal": null})).unwrap();
    let months = |b: &Budget| -> Vec<String> {
        b.categories[0].extra.get(KEY).and_then(Value::as_array).into_iter().flatten()
            .map(|e| e["from"].as_str().unwrap().to_owned()).collect()
    };
    // Two devices add different months: one question about the whole list.
    let (local, remote) = (add(&base, "2027-07", 30000), add(&base, "2027-03", 27000));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["category/food/targetChanges"]);
    assert_eq!(merged.conflicts[0].field.as_deref(), Some(KEY));
    for (side, expected) in [("local", ["2027-01", "2027-07"]), ("cloud", ["2027-01", "2027-03"])] {
        let chosen = merge(Some(&base), &local, &remote, &Choices::from([("*".to_owned(), side.to_owned())])).unwrap();
        assert!(chosen.conflicts.is_empty(), "{side}");
        assert_eq!(months(&chosen.budget), expected, "{side}");
        assert_eq!(chosen.budget.schema_version, 2);
    }
    // One device removes January (the list goes with its last change), the other edits the base:
    // both stay, without a question.
    let removed = crate::workflows::apply(base.clone(), &json!({"type": "removeTargetChange", "categoryId": "food", "from": "2027-01"})).unwrap();
    let mut edited = base.clone();
    edited.categories[0].target = 22000;
    let merged = merge(Some(&base), &removed, &edited, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!((merged.budget.categories[0].target, merged.budget.categories[0].extra.get(KEY)), (22000, None));
    // One device adds July, the other edits the base: both, and each month reads its own.
    let merged = merge(Some(&base), &add(&base, "2027-07", 30000), &edited, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    let food = &merged.budget.categories[0];
    assert_eq!((food.target, months(&merged.budget)), (22000, vec!["2027-01".to_owned(), "2027-07".to_owned()]));
    assert_eq!(["2026-12", "2027-01", "2027-07"].map(|m| crate::targets::for_month(food, m).target), [22000, 25000, 30000]);
    assert_eq!(merged.budget.schema_version, 2);
}

#[test]
fn a_discarded_combination_keeps_neither_its_notes_nor_its_recovery_list() {
    let mut b = with_children();
    b.categories.push(Category { id: "spare".into(), name: "Spare".into(), ..b.categories[0].clone() });
    let (mut local, mut remote) = (b.clone(), b.clone());
    local.categories.retain(|c| c.id != "spare");
    remote.extra.insert("payees".into(), json!([{"id":"merchant","name":"Merchant","categoryId":"spare"}]));
    let at = |b: &Budget| b.categories.iter().position(|c| c.id == "payment").unwrap();
    let (li, ri) = (at(&local), at(&remote));
    local.categories[li].id = "local-payment".into();
    remote.categories[ri].id = "remote-payment".into();
    relabel(&mut local, "t1", 0, Some("sc-tea"));
    relabel(&mut remote, "t1", 0, Some("sc-bakery"));
    let merged = merge_reviewed(Some(&b), &local, &remote, &ReviewedChoices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["budget/validation"]);
    assert!(merged.notes.is_empty() && merged.recovery.is_empty() && !merged.needs_recovery_copy());
}

// ---------- Loans ----------

fn loan(id: &str, category: &str, funded: bool) -> Value {
    let mut plan = crate::loan_records::tests::plan();
    plan["fundFromCategory"] = json!(funded);
    json!({"accountId": id, "categoryId": category, "annualRateBasisPoints": 600, "monthlyPayment": 35000, "monthlyFees": 0, "rateHistory": [], "payoffPlan": plan})
}
/// Car (X) and boat (Y) with plans and no funding links; Auto (C) eligible and unused; optionally
/// Zed (Z) already funded from Auto.
fn two_plans(with_z: bool) -> Budget {
    let mut b = crate::loan_records::tests::car_budget();
    let tracking = |id: &str, name: &str| crate::domain::Account { extra: Default::default(), id: id.into(), name: name.into(), kind: AccountKind::Tracking, opening_balance: -500_000, archived: false };
    b.accounts.push(tracking("boat", "Boat loan"));
    b.categories.push(Category { extra: Default::default(), id: "boatpay".into(), name: "Boat".into(), group: "Bills".into(), target: 0 });
    let mut loans = vec![loan("car", "boatpay", false), loan("boat", "boatpay", false)];
    if with_z {
        b.accounts.push(tracking("zed", "Zed loan"));
        loans.push(loan("zed", "auto", true));
        b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.insert("goal".into(), json!({"goal_type":"LOAN","loanAccountIds":["zed"]}));
    }
    b.extra.insert("loans".into(), json!(loans));
    b.schema_version = 3;
    b
}
/// Links `loan` to Auto alone with the rest of Auto's current members, as one confirmed edit.
fn link(b: &mut Budget, id: &str) {
    let list = b.extra["loans"].as_array_mut().unwrap();
    let entry = list.iter_mut().find(|l| l["accountId"] == id).unwrap();
    entry["categoryId"] = json!("auto");
    entry["payoffPlan"]["fundFromCategory"] = json!(true);
    let auto = b.categories.iter_mut().find(|c| c.id == "auto").unwrap();
    let mut members: Vec<String> = auto.extra.get("goal").and_then(|g| g["loanAccountIds"].as_array().cloned()).unwrap_or_default()
        .iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
    members.push(id.into());
    members.sort();
    auto.extra.insert("goal".into(), json!({"goal_type":"LOAN","loanAccountIds":members}));
    auto.target = 0;
}
fn members(b: &Budget) -> Vec<String> {
    b.categories.iter().find(|c| c.id == "auto").and_then(|c| c.extra.get("goal")).map(|g| {
        g["loanAccountIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
    }).unwrap_or_default()
}
fn funding(b: &Budget, id: &str) -> (String, bool) {
    let l = b.extra["loans"].as_array().unwrap().iter().find(|l| l["accountId"] == id).unwrap();
    (l["categoryId"].as_str().unwrap().to_owned(), l["payoffPlan"]["fundFromCategory"] == true)
}

#[test]
fn x19_two_offline_links_to_one_category_are_one_choice_with_exact_outcomes() {
    for with_z in [false, true] {
        let base = two_plans(with_z);
        assert_eq!(crate::loan_records::inspect(&base), vec![]);
        let (mut local, mut remote) = (base.clone(), base.clone());
        link(&mut local, "car");
        link(&mut remote, "boat");
        // An unrelated edit on each side merges as usual.
        local.categories[0].name = "Food & drink".into();
        remote.accounts[0].name = "Checking".into();
        for b in [&local, &remote] {
            assert_eq!(crate::loan_records::inspect(b), vec![]);
        }
        let z: Vec<String> = if with_z { vec!["zed".into()] } else { vec![] };
        let with = |id: &str| { let mut m = z.clone(); m.push(id.into()); m.sort(); m };
        for local_first in [true, false] {
            let (l, r) = if local_first { (&local, &remote) } else { (&remote, &local) };
            let (mine, theirs) = if local_first { ("car", "boat") } else { ("boat", "car") };
            let pending = merge_reviewed(Some(&base), l, r, &ReviewedChoices::new()).unwrap();
            assert_eq!(pending.conflicts.len(), 1, "{:?}", pending.conflicts);
            let c = &pending.conflicts[0];
            assert_eq!((c.key.as_str(), c.kind, c.field.as_deref()), ("funding/auto", "loan", Some("funding")));
            let name = |id: &str| if id == "car" { "Car loan" } else { "Boat loan" };
            let shown = |id: &str| { let mut names: Vec<&str> = z.iter().map(|_| "Zed loan").collect(); names.insert(0, name(id)); names.sort(); names };
            let listed = |v: &Value| { let mut n: Vec<String> = v["categories"][0]["loans"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_owned()).collect(); n.sort(); n };
            assert_eq!(listed(&c.local), shown(mine));
            assert_eq!(listed(&c.remote), shown(theirs));
            for (answer, kept, restored) in [("local", mine, theirs), ("cloud", theirs, mine)] {
                let resolved = merge_reviewed(Some(&base), l, r, &reviewed(&pending.conflicts, answer)).unwrap();
                assert!(resolved.conflicts.is_empty(), "{:?}", resolved.conflicts);
                let b = &resolved.budget;
                assert_eq!(members(b), with(kept), "exact set, never a union");
                assert_eq!(funding(b, kept), ("auto".into(), true));
                assert_eq!(funding(b, restored), ("boatpay".into(), false), "the other link goes back to its base");
                if with_z {
                    assert_eq!(funding(b, "zed"), ("auto".into(), true));
                }
                assert_eq!(crate::loan_records::inspect(b), vec![]);
                assert_eq!((b.categories[0].name.as_str(), b.accounts[0].name.as_str()), ("Food & drink", "Checking"));
                // A second sync of the result has nothing left to decide.
                let again = merge_reviewed(Some(b), b, b, &ReviewedChoices::new()).unwrap();
                assert!(again.conflicts.is_empty());
            }
            // A stale answer (the cloud moved on) applies to nothing.
            let mut advanced = r.clone();
            link(&mut advanced, if mine == "car" { "car" } else { "boat" });
            let stale = merge_reviewed(Some(&base), l, &advanced, &reviewed(&pending.conflicts, "local")).unwrap();
            assert_eq!(stale.conflicts.len(), 1);
            assert_ne!(stale.conflicts[0].fingerprint, c.fingerprint);
        }
        // Without an answer (cancel), this side stands in and nothing is decided.
        let pending = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
        assert_eq!(pending.conflicts.len(), 1);
        // The wildcard answers it like any other.
        let all = merge(Some(&base), &local, &remote, &[("*".to_string(), "cloud".to_string())].into()).unwrap();
        assert!(all.conflicts.is_empty());
        assert_eq!(members(&all.budget), with("boat"));
    }
}

#[test]
fn a_planned_loan_merges_as_one_agreement_and_a_legacy_loan_by_field() {
    let mut base = two_plans(false);
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra["loans"][0]["payoffPlan"]["acceptedMonthly"] = json!(50000);
    remote.extra["loans"][0]["monthlyPayment"] = json!(40000);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["loan/car/payoffPlan"]);
    assert_eq!(merged.conflicts[0].local["type"], "loanPlan");
    assert_eq!(merged.conflicts[0].local["acceptedMonthly"], 50000);
    // A legacy loan without a plan keeps merging field by field.
    base.extra["loans"][1].as_object_mut().unwrap().remove("payoffPlan");
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.extra["loans"][1]["monthlyPayment"] = json!(30000);
    remote.extra["loans"][1]["monthlyFees"] = json!(500);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty());
    assert_eq!((merged.budget.extra["loans"][1]["monthlyPayment"].as_i64(), merged.budget.extra["loans"][1]["monthlyFees"].as_i64()), (Some(30000), Some(500)));
}

fn with_schedule() -> Budget {
    let mut b = crate::loan_records::tests::planned(crate::loan_records::tests::plan());
    let template = crate::loan_records::tests::transfer("template", "2027-01-18", 35000);
    b.extra.insert("schedules".into(), json!([{"id":"car-transfer","frequency":"monthly","nextDate":"2027-01-18","anchorDate":"2027-01-18","transaction":template}]));
    b.schema_version = 3;
    b
}
fn claim(id: &str, date: &str, amount: i64) -> Transaction {
    let mut t = crate::loan_records::tests::transfer(id, date, amount);
    t.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":amount,
        "scheduleId":"car-transfer","scheduledDate":"2027-01-18","scheduledAmount":amount}]));
    t
}

#[test]
fn loan_payments_merge_money_date_and_allocation_as_one_unit() {
    let mut base = with_schedule();
    base.transactions.push(claim("pay", "2027-01-17", 35000));
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions.last_mut().unwrap().date = "2027-01-16".into();
    remote.transactions.last_mut().unwrap().extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"principalOnly","amount":35000}]));
    remote.transactions.last_mut().unwrap().memo = "Extra".into();
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["transaction/pay/amount"]);
    let c = &merged.conflicts[0];
    assert_eq!((c.local["date"].as_str(), c.remote["date"].as_str()), (Some("2027-01-16"), Some("2027-01-17")));
    assert_eq!(c.local["loans"][0]["dueDate"], "2027-01-20");
    assert_eq!(c.remote["loans"][0]["dueDate"], Value::Null);
    assert_eq!(merged.budget.transactions.last().unwrap().memo, "Extra", "the memo still merges on its own");
}

#[test]
fn x03_two_claims_on_one_occurrence_are_reviewed_and_fitting_partials_stay() {
    let base = with_schedule();
    assert_eq!(crate::loan_records::inspect(&base), vec![]);
    // Two partial payments: both stay, no question, whether they fit the 350.00 occurrence or not.
    for (here, there) in [(15000, 20000), (25000, 20000)] {
        let (mut local, mut remote) = (base.clone(), base.clone());
        local.transactions.push(claim("partial-here", "2027-01-15", here));
        remote.transactions.push(claim("partial-there", "2027-01-16", there));
        let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
        assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
        assert_eq!(merged.budget.transactions.len(), base.transactions.len() + 2);
    }
    let mut entered = crate::loan_records::tests::transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 35000);
    entered.extra.insert("scheduleId".into(), json!("car-transfer"));
    entered.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    // The automatic entry here against a part payment there: two real payments, both stay (X13).
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions.push(entered.clone());
    remote.transactions.push(claim("part-1", "2027-01-17", 20000));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert_eq!(merged.budget.transactions.len(), base.transactions.len() + 2);
    // The automatic entry here against a bank payment matched to all of the occurrence there:
    // the same money twice, one choice.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions.push(entered);
    remote.transactions.push(claim("bank-1", "2027-01-17", 35000));
    let merged = merge_reviewed(Some(&base), &local, &remote, &ReviewedChoices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["coverage/car-transfer/2027-01-18"]);
    let c = &merged.conflicts[0];
    assert_eq!((c.kind, c.local["type"].as_str(), c.local["entries"][0]["amount"].as_i64()), ("loan", Some("loanCoverage"), Some(-35000)));
    for (answer, kept, gone) in [("local", "scheduled:car-transfer:2027-01-18", "bank-1"), ("cloud", "bank-1", "scheduled:car-transfer:2027-01-18")] {
        let resolved = merge_reviewed(Some(&base), &local, &remote, &reviewed(&merged.conflicts, answer)).unwrap();
        assert!(resolved.conflicts.is_empty());
        let ids: Vec<&str> = resolved.budget.transactions.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&kept) && !ids.contains(&gone), "{ids:?}");
    }
}

#[test]
fn matching_an_existing_bank_payment_conflicts_with_a_new_scheduled_entry() {
    let mut base = with_schedule();
    base.transactions.push(crate::loan_records::tests::transfer("bank-1", "2027-01-17", 35000));
    let (mut local, mut remote) = (base.clone(), base.clone());
    let mut entered = crate::loan_records::tests::transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 35000);
    entered.extra.insert("scheduleId".into(), json!("car-transfer"));
    entered.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    local.transactions.last_mut().unwrap().memo = "Keep this note".into();
    local.transactions.push(entered);
    *remote.transactions.last_mut().unwrap() = claim("bank-1", "2027-01-17", 35000);
    let review = merge_reviewed(Some(&base), &local, &remote, &ReviewedChoices::new()).unwrap();
    assert_eq!(review.conflicts.len(), 1);
    for answer in ["local", "cloud"] {
        let result = merge_reviewed(Some(&base), &local, &remote, &reviewed(&review.conflicts, answer)).unwrap();
        assert!(result.conflicts.is_empty());
        let bank = result.budget.transactions.iter().find(|t| t.id == "bank-1").unwrap();
        assert_eq!(bank.memo, "Keep this note");
        assert_eq!(bank.extra.contains_key("loanAllocations"), answer == "cloud");
        assert_eq!(result.budget.transactions.iter().any(|t| t.id.starts_with("scheduled:")), answer == "local");
    }
}

#[test]
fn x03_two_devices_adopt_a_loan_plan_and_subcategories_and_both_survive() {
    let mut base = crate::loan_records::tests::car_budget();
    base.transactions = vec![purchase()];
    let (mut a, mut b) = (base.clone(), base.clone());
    // A: a plan funded from Auto. B: Food › Coffee on the purchase. Both adopted on their own.
    a = { let mut p = crate::loan_records::tests::planned(crate::loan_records::tests::plan()); p.transactions = a.transactions.clone(); p };
    crate::format::raise_to_floor(&mut a, 2);
    b.extra.insert("subcategories".into(), defs(&[("sc-coffee", "food", "Coffee")]));
    b.transactions[0].splits[0].extra.insert("subcategoryId".into(), json!("sc-coffee"));
    b.transactions[0].status = Cleared::Reconciled;
    crate::format::raise_to_floor(&mut b, 2);
    let merged = merge(Some(&base), &a, &b, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty() && merged.recovery.is_empty(), "{:?}", merged.conflicts);
    let m = &merged.budget;
    assert_eq!(m.schema_version, 3);
    assert!(m.extra["loans"][0]["payoffPlan"].is_object());
    assert_eq!(child(m, "tx", 0).as_deref(), Some("sc-coffee"));
    assert_eq!(crate::loan_records::inspect(m), vec![]);
    // Converges: the other device takes the result as it is.
    let again = merge(Some(m), m, m, &Choices::new()).unwrap();
    assert!(again.conflicts.is_empty());
}

fn waive(b: &mut Budget, id: &str, kind: &str, amount: i64) {
    let loan = &mut b.extra.get_mut("loans").unwrap()[0];
    let list = loan.as_object_mut().unwrap().entry("periodAdjustments").or_insert(json!([]));
    list.as_array_mut().unwrap().push(json!({"version":1,"id":id,"kind":kind,"dueDate":"2027-01-20","component":"installment","amount":amount}));
}
fn adjustments(b: &Budget) -> Vec<String> {
    b.extra["loans"][0].get("periodAdjustments").and_then(Value::as_array).into_iter().flatten()
        .filter_map(|a| a["id"].as_str().map(str::to_owned)).collect()
}

/// Brief 01 wave 3 (2a's limits, `loan-records.md#merge` item 3): a waiver here against a full
/// payment there is one reviewed choice for the due period; each answer keeps one side's claim
/// and the result reads with no loan issue. A waiver and a payment that fit stay.
#[test]
fn x03_a_waiver_against_a_payment_for_one_due_period_is_reviewed() {
    let base = with_schedule();
    for (kind, label) in [("waiver", "Waived installment"), ("openingCredit", "Opening credit")] {
        let (mut local, mut remote) = (base.clone(), base.clone());
        waive(&mut local, "adj-1", kind, 35000);
        remote.transactions.push(crate::loan_records::tests::transfer("pay-1", "2027-01-15", 35000));
        let merged = merge_reviewed(Some(&base), &local, &remote, &ReviewedChoices::new()).unwrap();
        assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["period/car/2027-01-20"], "{kind}");
        let c = &merged.conflicts[0];
        assert_eq!((c.kind, c.field.as_deref(), c.label.as_str(), c.about["date"].as_str()), ("loan", Some("coverage"), "Car loan", Some("2027-01-20")));
        assert_eq!((c.local["type"].as_str(), c.local["entries"][0]["payee"].as_str(), c.local["entries"][0]["amount"].as_i64()), (Some("loanCoverage"), Some(label), Some(35000)));
        assert_eq!(c.remote["entries"][0]["amount"].as_i64(), Some(-35000));
        for (answer, waived, paid) in [("local", true, false), ("cloud", false, true)] {
            let resolved = merge_reviewed(Some(&base), &local, &remote, &reviewed(&merged.conflicts, answer)).unwrap();
            assert!(resolved.conflicts.is_empty(), "{:?}", resolved.conflicts);
            let b = &resolved.budget;
            assert_eq!(adjustments(b) == ["adj-1"], waived, "{kind} {answer}");
            assert_eq!(b.transactions.iter().any(|t| t.id == "pay-1"), paid, "{kind} {answer}");
            assert_eq!(crate::loan_records::inspect(b), vec![]);
            // Converges: merged again with itself, nothing to ask.
            assert!(merge(Some(b), b, b, &Choices::new()).unwrap().conflicts.is_empty());
        }
        // The other way round: the payment here, the waiver there.
        let flipped = merge_reviewed(Some(&base), &remote, &local, &ReviewedChoices::new()).unwrap();
        assert_eq!(flipped.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["period/car/2027-01-20"]);
    }
    // A 150.00 waiver here and a 200.00 payment there fit the 350.00 minimum: both stay.
    let (mut local, mut remote) = (base.clone(), base.clone());
    waive(&mut local, "adj-1", "waiver", 15000);
    remote.transactions.push(crate::loan_records::tests::transfer("pay-1", "2027-01-15", 20000));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert_eq!(adjustments(&merged.budget), ["adj-1"]);
    assert!(merged.budget.transactions.iter().any(|t| t.id == "pay-1"));
    // Two plain payments beyond the minimum are confirmed partials: both stay, no question.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions.push(crate::loan_records::tests::transfer("pay-here", "2027-01-14", 30000));
    remote.transactions.push(crate::loan_records::tests::transfer("pay-there", "2027-01-15", 30000));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert_eq!(merged.budget.transactions.len(), base.transactions.len() + 2);
}

/// Two schedules claiming one due period (one device posts the plan's schedule, the other pays
/// the same installment through another schedule): one reviewed choice. Through one schedule it
/// stays the occurrence review alone.
#[test]
fn x03_two_schedules_for_one_due_period_are_reviewed() {
    let base = with_schedule();
    let (mut local, mut remote) = (base.clone(), base.clone());
    let mut entered = crate::loan_records::tests::transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 35000);
    entered.extra.insert("scheduleId".into(), json!("car-transfer"));
    entered.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    local.transactions.push(entered);
    let template = crate::loan_records::tests::transfer("template-2", "2027-01-19", 35000);
    remote.extra["schedules"].as_array_mut().unwrap().push(json!({"id":"car-other","frequency":"monthly","nextDate":"2027-02-19","anchorDate":"2027-01-19","transaction":template}));
    let mut other = crate::loan_records::tests::transfer("scheduled:car-other:2027-01-19", "2027-01-19", 35000);
    other.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":35000,
        "scheduleId":"car-other","scheduledDate":"2027-01-19","scheduledAmount":35000}]));
    remote.transactions.push(other);
    let merged = merge_reviewed(Some(&base), &local, &remote, &ReviewedChoices::new()).unwrap();
    assert_eq!(merged.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["period/car/2027-01-20"]);
    for (answer, kept, gone) in [("local", "scheduled:car-transfer:2027-01-18", "scheduled:car-other:2027-01-19"),
                                 ("cloud", "scheduled:car-other:2027-01-19", "scheduled:car-transfer:2027-01-18")] {
        let resolved = merge_reviewed(Some(&base), &local, &remote, &reviewed(&merged.conflicts, answer)).unwrap();
        assert!(resolved.conflicts.is_empty(), "{:?}", resolved.conflicts);
        let ids: Vec<&str> = resolved.budget.transactions.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&kept) && !ids.contains(&gone), "{ids:?}");
    }
    // Two partial payments through the two schedules that fit the minimum stay.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions.push(claim("partial-here", "2027-01-15", 15000));
    let mut part = crate::loan_records::tests::transfer("partial-there", "2027-01-16", 20000);
    part.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":20000,
        "scheduleId":"car-other","scheduledDate":"2027-01-19","scheduledAmount":20000}]));
    remote.extra["schedules"].as_array_mut().unwrap().push(json!({"id":"car-other","frequency":"monthly","nextDate":"2027-01-19","anchorDate":"2027-01-19","transaction":template_of(20000)}));
    remote.transactions.push(part);
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
}
fn template_of(amount: i64) -> Transaction {
    crate::loan_records::tests::transfer("template-2", "2027-01-19", amount)
}

/// X13's race fixture, as the cross-device check builds it: a car loan with a 350.00 minimum,
/// a plan from October and its linked schedule on the 18th.
fn x13_base() -> Budget {
    let b: Budget = serde_json::from_value(json!({
        "schemaVersion": 2, "name": "X13", "currency": "USD",
        "accounts": [{"id": "checking", "name": "Checking", "kind": "cash", "openingBalance": 500000, "archived": false},
            {"id": "car", "name": "Loan car", "kind": "tracking", "openingBalance": -1200000, "archived": false}],
        "categories": [{"id": "food", "name": "Food", "group": "Everyday", "target": 0}, {"id": "auto", "name": "Pay auto", "group": "Debt", "target": 0}],
        "transactions": [], "assignments": []
    })).unwrap();
    steps(b, vec![json!({"method": "loanSavePlan", "params": {"accountId": "car",
        "terms": {"categoryId": "auto", "annualRateBasisPoints": 600, "monthlyPayment": 35000, "monthlyFees": 0, "rateHistory": []},
        "plan": {"version": 1, "effectiveMonth": "2026-10", "firstDueDate": "2026-10-20", "dueDay": 20, "mode": "monthly", "acceptedMonthly": 35000, "fundFromCategory": true, "sourceAccountId": "checking"},
        "funding": [{"categoryId": "auto", "loanAccountIds": ["car"]}],
        "schedule": {"id": "car-transfer", "firstDate": "2026-10-18", "amount": 35000}}})])
}
fn steps(b: Budget, list: Vec<Value>) -> Budget {
    let mut b = crate::commands::apply_steps(b, list.into_iter().map(|s| serde_json::from_value(s).unwrap()).collect()).unwrap();
    crate::format::raise_to_floor(&mut b, 2);
    b
}
fn pay(id: &str, amount: i64, date: &str) -> Value {
    json!({"method": "loanRecordPayment", "params": {"id": id, "loanAccountId": "car", "fromAccountId": "checking", "amount": amount, "date": date, "asOfDate": date,
        "occurrence": {"scheduleId": "car-transfer", "scheduledDate": "2026-10-18"}}})
}

/// X13 (brief 01 wave 3, QA tooling's defect): a full posting raced offline against a 150.00
/// part payment keeps both real payments, with no question: the schedule's own posting and a
/// full payment entered by hand. The period shows the credit, one charge stays, and the result
/// converges.
#[test]
fn x13_a_full_posting_raced_against_a_part_payment_keeps_both_payments() {
    let base = x13_base();
    assert_eq!(crate::loan_records::inspect(&base), vec![]);
    let part = steps(base.clone(), vec![pay("partial-car-transfer", 15000, "2026-10-17")]);
    for (kind, full, id) in [
        ("schedule posting", json!({"method": "applySchedules", "params": {"through": "2026-10-18"}}), "scheduled:car-transfer:2026-10-18"),
        ("entered payment", pay("full-car-transfer", 35000, "2026-10-18"), "full-car-transfer"),
    ] {
        let posted = steps(base.clone(), vec![full]);
        // The device with the full posting syncs second, as in the check; then the other way.
        for (local, remote) in [(&posted, &part), (&part, &posted)] {
            let merged = merge_reviewed(Some(&base), local, remote, &ReviewedChoices::new()).unwrap();
            assert!(merged.conflicts.is_empty(), "{kind}: {:?}", merged.conflicts.iter().map(|c| &c.key).collect::<Vec<_>>());
            let m = &merged.budget;
            for wanted in ["partial-car-transfer", id] {
                assert!(m.transactions.iter().any(|t| t.id == wanted), "{kind}: {wanted} kept");
            }
            let charges = m.transactions.iter().filter(|t| t.id.starts_with(crate::loan_charges::CHARGE_PREFIX)).count();
            assert_eq!(charges, 1, "{kind}: one charge");
            assert_eq!(crate::loan_records::inspect(m), vec![], "{kind}");
            // October's 350.00 is paid, the rest is credit; the loan lists the race for review.
            let timeline = crate::loan_timeline::for_loan(m, "car", "2026-10-31").unwrap();
            let october = timeline.installments.iter().find(|i| i.due_date == "2026-10-20").unwrap();
            assert_eq!((october.required_remaining(), october.status), (0, crate::loan_timeline::Status::Covered), "{kind}");
            let paid: i64 = timeline.applied.iter().map(|a| a.amount).sum();
            assert_eq!(paid, 50000, "{kind}: both payments count");
            assert!(timeline.repairs.iter().any(|r| matches!(r, crate::loan_timeline::Repair::CompetingCoverage { transaction_ids, .. }
                if transaction_ids.iter().any(|t| t == "partial-car-transfer") && transaction_ids.iter().any(|t| t == id))), "{kind}: {:?}", timeline.repairs);
            let again = merge(Some(m), m, m, &Choices::new()).unwrap();
            assert!(again.conflicts.is_empty(), "{kind}: converges");
        }
    }
}
