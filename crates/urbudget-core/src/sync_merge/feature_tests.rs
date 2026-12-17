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
    // Two partial payments that together fit the 350.00 occurrence: both stay, no question.
    let (mut local, mut remote) = (base.clone(), base.clone());
    local.transactions.push(claim("partial-here", "2027-01-15", 15000));
    remote.transactions.push(claim("partial-there", "2027-01-16", 20000));
    let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert_eq!(merged.budget.transactions.len(), base.transactions.len() + 2);
    // The automatic entry here against a bank payment matched to the same occurrence there.
    let (mut local, mut remote) = (base.clone(), base.clone());
    let mut entered = crate::loan_records::tests::transfer("scheduled:car-transfer:2027-01-18", "2027-01-18", 35000);
    entered.extra.insert("scheduleId".into(), json!("car-transfer"));
    entered.extra.insert("scheduledDate".into(), json!("2027-01-18"));
    local.transactions.push(entered);
    remote.transactions.push(claim("bank-1", "2027-01-17", 20000));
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
