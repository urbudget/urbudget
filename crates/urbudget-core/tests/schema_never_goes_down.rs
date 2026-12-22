//! A budget's format never goes down: keeping this device's whole version over a newer cloud
//! copy keeps the cloud's schema (first shown as A2-F2 in
//! `docs/plans/2026-12-17-implementation/reviews/area2-storage-sync.md`). Synthetic data.
mod common;

use serde_json::json;
use urbudget_core::domain::{Budget, Category};
use urbudget_core::sync_merge::{merge_reviewed, ReviewedChoice, ReviewedChoices};

/// A2-F2, plan 5.2: "For an existing budget, the output is the highest of its current durable
/// floor, incoming supported schema, and the schema required by the resulting content. No
/// schema-only downgrade through a recovery patch, merge, old backup, undo …"; 5.3: "Reject a
/// downgrade … before replacing data or advancing sync history."
///
/// This device's file is plain (schema 2). The cloud copy is schema 3 (another device added a
/// subcategory). The two can't be combined, so the merge asks for a whole version
/// (`budget/validation`), and the person keeps this device's. `merge_inner` computes the floor
/// (`max(local, remote)` = 3) before validation, then the fallback assigns `local.clone()` after
/// it, so the result says schema 2. `cloud::v2::process_budget` then raises it only to this
/// file's floor (2) and uploads it: the cloud budget goes from schema 3 back to 2, and older
/// apps may write it again while the other devices are already upgraded.
#[test]
fn keeping_this_devices_whole_version_keeps_the_clouds_newer_schema() {
    let mut base = common::budget("SAR");
    let category = |id: &str| Category { extra: Default::default(), id: id.into(), name: id.into(), group: "Living".into(), target: 0 };
    base.categories.extend([category("food"), category("spare")]);
    let (mut local, mut remote) = (base.clone(), base.clone());
    // The two versions are valid alone; combined, the card has two payment categories (the
    // existing whole-version case in `sync_merge::tests`).
    local.categories.retain(|c| c.id != "spare");
    remote.extra.insert("payees".into(), json!([{"id": "merchant", "name": "Merchant", "categoryId": "spare"}]));
    let at = |b: &Budget| b.categories.iter().position(|c| c.id == "card-payment").unwrap();
    let (li, ri) = (at(&local), at(&remote));
    local.categories[li].id = "local-payment".into();
    remote.categories[ri].id = "remote-payment".into();
    // The cloud copy was upgraded by another device: a subcategory, so schema 3.
    remote.extra.insert("subcategories".into(), json!([{"id": "sc-coffee", "categoryId": "food", "name": "Coffee"}]));
    urbudget_core::format::raise_to_floor(&mut remote, 2);
    assert_eq!((local.schema_version, remote.schema_version), (2, 3));
    for b in [&base, &local, &remote] {
        urbudget_core::domain::validate(b).unwrap();
    }

    let asked = merge_reviewed(Some(&base), &local, &remote, &ReviewedChoices::new()).unwrap();
    assert_eq!(asked.conflicts.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["budget/validation"]);
    let keep_local: ReviewedChoices = asked
        .conflicts
        .iter()
        .map(|c| (c.key.clone(), ReviewedChoice { side: "local".into(), fingerprint: c.fingerprint.clone() }))
        .collect();
    let mut kept = merge_reviewed(Some(&base), &local, &remote, &keep_local).unwrap();
    assert!(kept.conflicts.is_empty());
    // What `process_budget` does next with this file's own floor (2).
    urbudget_core::format::raise_to_floor(&mut kept.budget, local.schema_version);
    assert_eq!(
        kept.budget.schema_version, 3,
        "the chosen whole version would be saved and uploaded at schema {} over a schema-3 cloud copy",
        kept.budget.schema_version
    );
}
