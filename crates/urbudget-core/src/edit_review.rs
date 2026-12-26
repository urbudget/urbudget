//! The review of a proposed edit before it commits: what it changes, whether it adopts a newer
//! budget format (see `format`), what it changes of protected reconciled entries (see
//! `reconciled`) and which approvals it needs. Every user edit is checked against the same review
//! at the store's commit, so an approval given for one proposal can't be used for another.
//!
//! A local format change still commits with the edit after a verified backup.
//! Ask before changing sync availability or protected reconciled entries.
//!
//! # Error codes
//!
//! Errors that a client handles by asking the person or reloading start with one of these codes,
//! then a sentence in the language in use. They are stable: clients match the code, never the text.
//!
//! | Code | Meaning | What a client does |
//! | --- | --- | --- |
//! | `CONFIRM_SYNC:` | The edit would change which devices can sync this budget. | Show its sync warning before resubmitting with the preview key. |
//! | `CONFIRM_RECONCILED:` | The edit changes reconciled entries of a protected account and has no approval. Nothing changed. | Show the impact from `editPreview`; apply again with its `previewKey`. |
//! | `STALE_PREVIEW:` | The approval was given for another revision or another proposal. Nothing changed. | Preview again and ask again. |
//! | `CONFLICT:` | The budget changed since the client's token. Nothing changed. | Reload. |
//! | `UPDATE_REQUIRED:` | The budget, its file or its cloud copy needs a newer UrBudget. Nothing changed. | Show it read-only and suggest updating. |
//!
//! # Preview key
//!
//! `previewKey` is the SHA-256 of the canonical JSON (keys sorted, no whitespace) of the revision,
//! the edit as a normalized patch, the upgrade, the reconciled-entry impact and the as-of day when
//! the caller gave one. Normalizing leaves out the patch's own schema field, which the upgrade
//! states, and every `createdAt` and `at` time, which differ between a preview and its commit.
use crate::domain::Budget;
use crate::format::{self, Reason, Requirement};
use crate::patch::{Keyed, Patch};
use crate::reconciled;
use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

pub const CONFIRM_RECONCILED: &str = "CONFIRM_RECONCILED:";
pub const CONFIRM_SYNC: &str = "CONFIRM_SYNC:";
pub const STALE_PREVIEW: &str = "STALE_PREVIEW:";
pub const CONFLICT: &str = "CONFLICT:";
pub const UPDATE_REQUIRED: &str = format::UPDATE_REQUIRED;

/// A budget's adoption of a newer format, with the reasons for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upgrade {
    pub from: u32,
    pub to: u32,
    pub storage_from: u32,
    pub storage_to: u32,
    pub reasons: Vec<Reason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_impact: Option<SyncImpact>,
}

/// Bound into the preview key independently of the language used to show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncImpact { Held, OlderDevices }

impl SyncImpact {
    fn message(self) -> String {
        match self {
            Self::Held => t!("Saving this change will pause sync for this budget. This and later edits will stay on this device until the new sync format is available. Cancel to keep syncing."),
            Self::OlderDevices => t!("After this change, older apps will need an update to sync this budget. Your other budgets will keep syncing."),
        }
    }
}

/// An approval an edit needs before it can commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Needs {
    SyncChange,
    /// Changing reconciled entries of a protected account (F05).
    Reconciled,
}

/// Records of one kind an edit adds, changes and deletes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub added: usize,
    pub changed: usize,
    pub deleted: usize,
}

/// What an edit changes, by kind of record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub accounts: Counts,
    pub categories: Counts,
    pub transactions: Counts,
    pub assignments: usize,
    /// The budget-level extras it sets or removes, by key.
    pub extras: Vec<String>,
    pub renamed: bool,
}

/// The envelope a client shows before an edit that needs approval, and what it passes back.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_warning: Option<String>,
    /// The saved revision the edit applies to.
    pub revision: i64,
    pub summary: Summary,
    /// The newer format the edit adopts as it commits, without asking.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade: Option<Upgrade>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reconciled: Option<reconciled::Impact>,
    /// What other owners add about the same edit, by name. Each section is part of the key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<String, Value>,
    /// The approvals the edit needs; empty when it can commit as it is.
    pub approvals: Vec<Needs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    pub preview_key: String,
}

/// The approval argument of an apply path: the key of the review the person saw.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub preview_key: String,
}

/// What a store knows of the budget an edit applies to.
pub struct Basis<'a> {
    pub sync: Option<&'a crate::budgets::UpdateHold>,
    /// The saved budget, without heavy extras.
    pub before: &'a Budget,
    pub revision: i64,
    /// The schema the file says.
    pub schema: u32,
    /// What the saved content requires (`format::required`), kept for the revision.
    pub content: &'a Requirement,
}

/// The parts of a review the enforcement at commit needs, without the summary.
#[derive(Debug)]
pub struct Checked {
    /// The schema the result is saved at.
    pub schema: u32,
    pub upgrade: Option<Upgrade>,
    pub reconciled: Option<reconciled::Impact>,
}
impl Checked {
    fn sync_impact(&self) -> Option<SyncImpact> {
        self.upgrade.as_ref().and_then(|u| u.sync_impact)
    }

    pub fn approvals(&self) -> Vec<Needs> {
        self.reconciled.iter().map(|_| Needs::Reconciled)
            .chain(self.sync_impact().map(|_| Needs::SyncChange)).collect()
    }
}

/// The schema of the result and the approvals `patch` over `basis` needs. `incoming` is the
/// schema the proposed budget says; a newer one than this build knows is refused.
pub fn check(basis: &Basis, patch: &Patch, incoming: u32) -> Result<Checked, String> {
    format::check_schema(incoming)?;
    let by_patch = format::required_by_patch(patch);
    let schema = format::floor(basis.schema, incoming, basis.content.schema.max(by_patch.schema));
    // Every app library store carries its hold, including device-only budgets.
    // A standalone projection or a remote replay is not a local save.
    if basis.sync.is_some() {
        format::check_authoring(basis.schema, schema)?;
    }
    let sync_impact = if basis.schema == format::DEFAULT_BUDGET_SCHEMA && schema > basis.schema {
        basis.sync.map(|hold| hold.sync_impact()).transpose()?.flatten()
    } else { None };
    let upgrade = (schema > basis.schema).then(|| {
        let mut reasons = by_patch.reasons.clone();
        if basis.content.schema > basis.schema {
            reasons.extend(basis.content.reasons.iter().copied());
        }
        Upgrade {
            sync_impact,
            from: basis.schema,
            to: schema,
            storage_from: format::storage_protocol_for(basis.schema),
            storage_to: format::storage_protocol_for(schema),
            reasons: reasons.into_iter().collect(),
        }
    });
    Ok(Checked { schema, upgrade, reconciled: reconciled::impact(basis.before, patch) })
}

/// The full review of `patch` over `basis`, with its key.
pub fn review(basis: &Basis, patch: &Patch, incoming: u32, as_of: Option<&str>) -> Result<Review, String> {
    let checked = check(basis, patch, incoming)?;
    Ok(envelope(basis, patch, checked, as_of))
}

/// What other owners add about an edit, by name: brief 05's `loans` (`loan_writes::section`).
pub fn sections(before: &Budget, patch: &Patch) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    if before.extra.contains_key(crate::loan_records::keys::LOANS)
        || patch.extras.as_ref().is_some_and(|e| e.set.contains_key(crate::loan_records::keys::LOANS))
    {
        let mut after = before.clone();
        patch.clone().apply(&mut after);
        if let Some(loans) = crate::loan_writes::section(before, &after) {
            out.insert("loans".to_owned(), loans);
        }
    }
    out
}

fn envelope(basis: &Basis, patch: &Patch, checked: Checked, as_of: Option<&str>) -> Review {
    let approvals = checked.approvals();
    let sections = sections(basis.before, patch);
    let preview_key = key(basis.revision, patch, checked.upgrade.as_ref(), checked.reconciled.as_ref(), &sections, as_of);
    Review {
        sync_warning: checked.sync_impact().map(SyncImpact::message),
        revision: basis.revision,
        summary: summarize(basis.before, patch),
        upgrade: checked.upgrade,
        reconciled: checked.reconciled,
        sections,
        approvals,
        as_of: as_of.map(str::to_owned),
        preview_key,
    }
}

/// Commits only with the approvals the edit needs: returns the schema to save it at, or the
/// error that says what is missing. Nothing is computed beyond `check` for an edit that needs
/// none, an upgrade included.
pub fn enforce(basis: &Basis, patch: &Patch, incoming: u32, as_of: Option<&str>, approval: Option<&Approval>) -> Result<Checked, String> {
    let checked = check(basis, patch, incoming)?;
    if checked.approvals().is_empty() {
        return Ok(checked);
    }
    let Some(approval) = approval else {
        if let Some(impact) = checked.sync_impact() {
            return Err(format!("{CONFIRM_SYNC} {}", impact.message()));
        }
        return Err(confirm_reconciled());
    };
    let expected = key(basis.revision, patch, checked.upgrade.as_ref(), checked.reconciled.as_ref(), &sections(basis.before, patch), as_of);
    if approval.preview_key != expected {
        return Err(stale_preview());
    }
    Ok(checked)
}

/// For tests: the review of `steps` or a `patch` over `budget`, the saved budget at `revision`.
/// The apps ask their runtime's `edit_preview`, which knows the stored records.
#[cfg(test)]
pub(crate) fn preview(budget: &Budget, p: &Value) -> Result<Review, String> {
    let revision = p["revision"].as_i64().ok_or_else(|| "Missing revision".to_owned())?;
    let mut after = budget.clone();
    if let Some(steps) = p.get("steps").filter(|s| !s.is_null()) {
        let steps: Vec<crate::commands::Step> = serde_json::from_value(steps.clone()).map_err(|e| format!("Invalid steps: {e}"))?;
        after = crate::commands::apply_steps(after, steps)?;
    } else if let Some(patch) = p.get("patch").filter(|s| !s.is_null()) {
        let patch: Patch = serde_json::from_value(patch.clone()).map_err(|e| format!("Invalid patch: {e}"))?;
        patch.apply(&mut after);
    } else {
        return Err("Missing steps or patch".into());
    }
    let patch = crate::store::prepare_local(budget, &mut after, false)?;
    let content = format::required(budget);
    let basis = Basis { sync: None, before: budget, revision, schema: budget.schema_version, content: &content };
    review(&basis, &patch, after.schema_version, p["asOfMonth"].as_str())
}

pub fn confirm_reconciled() -> String {
    format!("{CONFIRM_RECONCILED} {}", t!("This change affects reconciled entries in an account that asks before they change. Review and confirm it to save it."))
}
pub fn stale_preview() -> String {
    format!("{STALE_PREVIEW} {}", t!("The budget or this change is different from what you reviewed. Review it again."))
}

/// Keys sorted at every level, no whitespace.
pub fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            let fields: Vec<String> = sorted.into_iter().map(|(k, v)| format!("{}:{}", json!(k), canonical(v))).collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => format!("[{}]", items.iter().map(canonical).collect::<Vec<_>>().join(",")),
        _ => value.to_string(),
    }
}

/// Drops the times a preview and its commit can't share.
fn normalize(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("createdAt");
            map.remove("at");
            map.values_mut().for_each(normalize);
        }
        Value::Array(items) => items.iter_mut().for_each(normalize),
        _ => {}
    }
}

/// The preview key of a proposal: see the module's documentation.
pub fn key(
    revision: i64,
    patch: &Patch,
    upgrade: Option<&Upgrade>,
    impact: Option<&reconciled::Impact>,
    sections: &BTreeMap<String, Value>,
    as_of: Option<&str>,
) -> String {
    let mut edit = serde_json::to_value(Patch { schema_version: None, ..patch.clone() }).unwrap_or(Value::Null);
    normalize(&mut edit);
    let mut body = json!({"revision": revision, "patch": edit, "upgrade": upgrade, "reconciled": impact});
    if !sections.is_empty() {
        body["sections"] = json!(sections);
    }
    if let Some(day) = as_of {
        body["asOf"] = json!(day);
    }
    format!("{:x}", Sha256::digest(canonical(&body).as_bytes()))
}

fn count<T: Keyed>(before: &[T], change: Option<&crate::patch::Collection<T>>) -> Counts {
    let Some(change) = change else { return Counts::default() };
    let known: HashSet<&str> = before.iter().map(Keyed::key).collect();
    let added = change.upsert.iter().filter(|x| !known.contains(x.key())).count();
    Counts { added, changed: change.upsert.len() - added, deleted: change.delete.len() }
}

/// What `patch` changes of `before`, by kind of record.
pub fn summarize(before: &Budget, patch: &Patch) -> Summary {
    let mut extras: Vec<String> = patch.extras.iter()
        .flat_map(|e| e.set.keys().chain(e.delete.iter()))
        .cloned()
        .collect();
    extras.sort();
    extras.dedup();
    Summary {
        accounts: count(&before.accounts, patch.accounts.as_ref()),
        categories: count(&before.categories, patch.categories.as_ref()),
        transactions: count(&before.transactions, patch.transactions.as_ref()),
        assignments: patch.assignments.as_ref().map_or(0, |a| a.upsert.len() + a.delete.len()),
        extras,
        renamed: patch.name.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tests::{purchase, sample};
    use crate::domain::Cleared;

    fn basis<'a>(before: &'a Budget, content: &'a Requirement) -> Basis<'a> {
        Basis { sync: None, before, revision: 7, schema: before.schema_version, content }
    }

    #[test]
    fn an_ordinary_edit_needs_no_approval_and_keeps_the_schema() {
        let before = sample();
        let content = format::required(&before);
        let mut after = before.clone();
        after.transactions.push(purchase());
        let patch = Patch::diff(&before, &after);
        let checked = enforce(&basis(&before, &content), &patch, after.schema_version, None, None).unwrap();
        assert_eq!(checked.schema, 2);
        assert!(checked.approvals().is_empty());
        let review = review(&basis(&before, &content), &patch, 2, None).unwrap();
        assert_eq!(review.summary.transactions, Counts { added: 1, changed: 0, deleted: 0 });
        assert!(review.approvals.is_empty());
    }

    /// The owner's decision of 19 December 2026: adopting the newer format never asks. The review
    /// still says what it adopts and why, and its key binds the upgrade as before.
    #[test]
    fn an_upgrade_needs_no_approval_and_its_review_says_what_it_adopts() {
        let before = sample();
        let content = format::required(&before);
        let mut after = before.clone();
        crate::reconciled::set(&mut after.accounts[0], true);
        let patch = Patch::diff(&before, &after);
        let b = basis(&before, &content);
        let checked = enforce(&b, &patch, 2, None, None).unwrap();
        assert_eq!(checked.schema, 3);
        assert!(checked.approvals().is_empty());
        let review = review(&b, &patch, 2, None).unwrap();
        assert!(review.approvals.is_empty());
        let upgrade = review.upgrade.as_ref().unwrap();
        assert_eq!((upgrade.from, upgrade.to, upgrade.storage_from, upgrade.storage_to), (2, 3, 3, 4));
        assert_eq!(upgrade.reasons, vec![Reason::ReconciledProtection]);
        assert_eq!(review.preview_key, key(7, &patch, Some(upgrade), None, &BTreeMap::new(), None));
        assert!(!serde_json::to_string(&review).unwrap().contains("\"approvals\":[\"upgrade\"]"));
        // A key given anyway, even another review's, changes nothing: there is nothing to approve.
        let other = Approval { preview_key: "another review".into() };
        assert_eq!(enforce(&b, &patch, 2, None, Some(&other)).unwrap().schema, 3);
        // A schema this build doesn't know is refused, approved or not.
        assert!(format::is_update_required(&enforce(&b, &patch, format::MAX_BUDGET_SCHEMA + 1, None, None).unwrap_err()));
        assert!(format::is_update_required(&enforce(&b, &patch, format::MAX_BUDGET_SCHEMA + 1, None, Some(&other)).unwrap_err()));
    }

    #[test]
    fn times_do_not_change_the_key_and_keys_are_canonical() {
        let before = sample();
        let mut one = before.clone();
        let mut t = purchase();
        t.set_created_at("2026-12-17T10:00:00.000000000Z");
        one.transactions.push(t.clone());
        let mut two = before.clone();
        t.set_created_at("2026-12-17T10:00:01.000000000Z");
        two.transactions.push(t);
        let key_of = |after: &Budget| key(1, &Patch::diff(&before, after), None, None, &BTreeMap::new(), None);
        assert_eq!(key_of(&one), key_of(&two));
        assert_eq!(canonical(&json!({"b": [1, {"d": 2, "c": 3}], "a": null})), r#"{"a":null,"b":[1,{"c":3,"d":2}]}"#);
    }

    #[test]
    fn a_protected_reconciled_change_asks_and_a_schema_3_budget_needs_no_upgrade() {
        let mut before = sample();
        before.schema_version = 3;
        crate::reconciled::set(&mut before.accounts[1], true);
        let mut t = purchase();
        t.status = Cleared::Reconciled;
        before.transactions.push(t);
        let content = format::required(&before);
        let mut after = before.clone();
        after.transactions[0].amount = -6_000;
        after.transactions[0].splits[0].amount = -6_000;
        let patch = Patch::diff(&before, &after);
        let b = basis(&before, &content);
        assert!(enforce(&b, &patch, 3, None, None).unwrap_err().starts_with(CONFIRM_RECONCILED));
        let review = review(&b, &patch, 2, None).unwrap();
        assert_eq!(review.approvals, vec![Needs::Reconciled]);
        assert!(review.upgrade.is_none(), "an older incoming schema never lowers or raises it");
        let approval = Approval { preview_key: review.preview_key };
        assert_eq!(enforce(&b, &patch, 2, None, Some(&approval)).unwrap().schema, 3);
        // Another revision, another proposal or another day is another review.
        let later = Basis { revision: 8, ..basis(&before, &content) };
        assert!(enforce(&later, &patch, 2, None, Some(&approval)).unwrap_err().starts_with(STALE_PREVIEW));
        let mut other = after.clone();
        other.name = "Renamed".into();
        assert!(enforce(&b, &Patch::diff(&before, &other), 2, None, Some(&approval)).unwrap_err().starts_with(STALE_PREVIEW));
        assert!(enforce(&b, &patch, 2, Some("2026-12-17"), Some(&approval)).unwrap_err().starts_with(STALE_PREVIEW));
    }
}
