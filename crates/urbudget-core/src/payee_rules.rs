//! Payee defaults and payee rules with subcategories (Requests 35 and 42, brief 03b; plan 3.6).
//!
//! A saved payee's default and a payee rule each keep one configured pair: `categoryId` with an
//! optional `subcategoryId` of that category. Nothing else gives a line a child: what a payee
//! was last used with, the bank names list (`KnownPayees`, `BankNames`), SMS templates and
//! imports stay parent-only. A pair is always read, written and merged whole; a child is never
//! carried to another parent.
//!
//! One logic fills lines for new transactions, for running the rules again, and for the
//! preview that counts what running them again would change, so the count and the records a
//! preview names are the ones the apply changes.
//!
//! Contracts for the other briefs (each documented where it is defined):
//! - 03a: [`active_child`], the shared resolver behind `payee_choice`'s saved defaults, and
//!   [`KEEP_CATEGORY`], the hint an editor sends when the person cleared the category on purpose.
//! - 04: [`evidence`], [`rule_pair`] and [`refund_child`].
//! - 09: [`usual_child`] for "The usual".
//! - 01: [`PAIR`], [`merge_pair`], [`take_pair`] and [`surviving`] for the sync merge.
use crate::domain::{Budget, Split, Transaction};
use crate::subcategories::{child_of, set_pair, Choice, Index, Lines, Resolution, REFERENCE};
use crate::t;
use crate::workflows::{bank_key, bank_text, normalize_payee, payee_rule, placeholder};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// Unassigned as a payee's default (the pickers' "Ready to assign"). It never has a child.
pub const UNASSIGNED: &str = "__rta";
/// The fields of a pair, which sync and every write keep together.
pub const PAIR: [&str; 2] = ["categoryId", REFERENCE];
/// A new transaction's hint that its editor's category was cleared on purpose (03a's manual
/// "no category"): rules may still rename the payee but don't fill the category. It is never
/// stored.
pub const KEEP_CATEGORY: &str = "keepCategory";
/// The longest match text and payee name a rule takes, as the editors limit them.
const MAX_TEXT: usize = 200;

fn text<'a>(record: &'a Value, key: &str) -> Option<&'a str> {
    record.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A configured pair as it reads for one line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pair {
    pub category_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    /// A child was configured but doesn't hold here (archived, deleted, another category's, or
    /// a line that can't carry one): the parent alone is used, and the payee or rule needs
    /// updating.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub child_unavailable: bool,
}

/// Where a filled pair came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "source", rename_all = "camelCase")]
pub enum Origin {
    Rule {
        #[serde(rename = "ruleId")]
        rule_id: String,
    },
    Default {
        payee: String,
    },
}

/// The shared resolver (03a's integration point in `payee_choice`): the configured `child` as
/// it reads under `parent`, as `(active child, wanted but unavailable)`. Only an active,
/// unambiguous child of exactly this parent, on a line that can carry one, comes through.
pub fn active_child<'a>(index: &'a Index, parent: &str, child: Option<&str>, eligible: impl FnOnce() -> bool) -> (Option<&'a str>, bool) {
    match index.resolve(Some(parent), child, eligible) {
        Resolution::Plain => (None, false),
        Resolution::Valid(d) if !d.archived => (Some(d.id.as_str()), false),
        _ => (None, true),
    }
}

/// A payee's or rule's pair for a line in `account` (a transfer's other account `peer`): `None`
/// when its category isn't one a line can take (none, deleted, or an import placeholder).
pub fn configured(b: &Budget, index: &Index, lines: &Lines, record: &Value, account: &str, peer: Option<&str>) -> Option<Pair> {
    let parent = text(record, "categoryId")?;
    if placeholder(b, parent) || !b.categories.iter().any(|c| c.id == parent) {
        return None;
    }
    let (child, unavailable) = active_child(index, parent, text(record, REFERENCE), || lines.eligible_at(account, peer, Some(parent)));
    Some(Pair { category_id: parent.to_owned(), subcategory_id: child.map(str::to_owned), child_unavailable: unavailable })
}

/// The saved payee whose default a payee name has: the first saved under that name.
pub fn saved_default<'a>(b: &'a Budget, name: &str) -> Option<&'a Value> {
    b.extra.get("payees")?.as_array()?.iter().find(|p| p["name"] == name)
}

/// The pair the rules give `t`'s line: the winning `rule`'s own, or (when `default`) the saved
/// default of the payee it ends up with. A rule's category that no longer holds fills nothing:
/// it doesn't fall back to the default.
pub fn winning_pair(b: &Budget, index: &Index, lines: &Lines, t: &Transaction, rule: Option<&Value>, default: bool) -> Option<(Origin, Pair)> {
    let at = |record: &Value| configured(b, index, lines, record, &t.account_id, t.transfer_account_id.as_deref());
    if let Some(rule) = rule.filter(|r| text(r, "categoryId").is_some()) {
        let id = text(rule, "id").unwrap_or_default().to_owned();
        return at(rule).map(|pair| (Origin::Rule { rule_id: id }, pair));
    }
    if !default {
        return None;
    }
    at(saved_default(b, &t.payee)?).map(|pair| (Origin::Default { payee: t.payee.clone() }, pair))
}

/// What the rules did to one transaction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    pub renamed: bool,
    pub filled: bool,
}

/// Renames a payee by the best rule for its bank text and fills in a missing category with the
/// winning pair (see `workflows::apply_rule`, which calls this). `fresh` is a transaction being
/// added; `keep` is [`KEEP_CATEGORY`].
pub fn run(b: &Budget, index: &Index, lines: &Lines, t: &mut Transaction, fresh: bool, only: Option<&HashSet<&str>>, keep: bool) -> Effect {
    if t.transfer_account_id.is_some() {
        return Effect::default();
    }
    let rule = payee_rule(b, bank_text(t));
    if only.is_some_and(|ids| !rule.and_then(|r| r["id"].as_str()).is_some_and(|id| ids.contains(id))) {
        return Effect::default();
    }
    let mut effect = Effect::default();
    // A rule may only set a category: an empty "rename to" keeps the payee.
    let name = rule.and_then(|r| r["payee"].as_str()).map(str::trim).filter(|n| !n.is_empty());
    if let Some(name) = name {
        if t.payee != name {
            t.payee = name.into();
            effect.renamed = true;
        }
    }
    if !keep {
        let default = name.is_some() || t.extra.contains_key("importedPayee");
        effect.filled = fill(b, index, lines, t, fresh, rule, default);
    }
    effect
}

/// Whether `t`'s one line has no category a rule may fill: money out not left to Unassigned on
/// purpose, money in being added and not marked Ready to Assign by the person, or an import
/// placeholder. Plan 3.6: an explicitly selected Unassigned wins; a fresh inflow nobody chose for
/// keeps today's rule fill.
fn empty(b: &Budget, t: &Transaction, split: &Split, fresh: bool) -> bool {
    match split.category_id.as_deref() {
        None if t.amount < 0 => !crate::ledger::explicitly_unassigned(t, split),
        None => fresh && !crate::ledger::explicitly_unassigned(t, split),
        Some(id) => placeholder(b, id),
    }
}

/// Fills `t`'s one empty line with the winning pair. Returns whether it changed.
pub fn fill(b: &Budget, index: &Index, lines: &Lines, t: &mut Transaction, fresh: bool, rule: Option<&Value>, default: bool) -> bool {
    let on_budget = b.accounts.iter().any(|a| a.id == t.account_id && a.on_budget());
    let [split] = t.splits.as_slice() else { return false };
    if !on_budget || !empty(b, t, split, fresh) || crate::ledger::transfer(split).is_some() {
        return false;
    }
    let Some((_, pair)) = winning_pair(b, index, lines, t, rule, default) else { return false };
    if split.category_id.as_deref() == Some(pair.category_id.as_str()) && child_of(split) == pair.subcategory_id.as_deref() {
        return false;
    }
    set_pair(&mut t.splits[0], Some(pair.category_id), pair.subcategory_id);
    true
}

/// The rules for a transaction being added. A [`KEEP_CATEGORY`] hint is read and dropped.
pub fn apply_new(b: &Budget, t: &mut Transaction) {
    let keep = t.extra.remove(KEEP_CATEGORY).is_some_and(|v| v == json!(true));
    run(b, &Index::new(b), &Lines::new(b), t, true, None, keep);
}

/// One transaction running the rules again would change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub id: String,
    pub renamed: bool,
    pub filled: bool,
}

/// Runs the rules again over the budget's transactions, or only where the best rule is one of
/// `only`, and says which changed.
pub fn reapply(b: &mut Budget, only: Option<&HashSet<&str>>) -> Vec<Changed> {
    let mut list = std::mem::take(&mut b.transactions);
    let mut changed = Vec::new();
    {
        let (index, lines) = (Index::new(b), Lines::new(b));
        for t in &mut list {
            let e = run(b, &index, &lines, t, false, only, false);
            if e.renamed || e.filled {
                changed.push(Changed { id: t.id.clone(), renamed: e.renamed, filled: e.filled });
            }
        }
    }
    b.transactions = list;
    changed
}

fn rule_ids(p: &Value) -> Option<Vec<String>> {
    p.get("ruleIds").and_then(Value::as_array).map(|ids| ids.iter().filter_map(Value::as_str).map(String::from).collect())
}

/// What a rule edit and running the rules again would change, on a copy: the request is
/// `payeeRulePreview`'s (`rule`, a rule as `savePayeeRule` takes it; `ruleIds`, the rules to
/// run, all when absent). The key covers the request, the rules after the edit and every
/// changed line before and after, so a changed budget gives another key.
fn plan(b: &Budget, p: &Value) -> Result<(Vec<Changed>, String), String> {
    let mut copy = b.clone();
    if let Some(rule) = p.get("rule").filter(|r| !r.is_null()) {
        save_rule(&mut copy, rule)?;
    }
    let ids = rule_ids(p);
    let only: Option<HashSet<&str>> = ids.as_ref().map(|ids| ids.iter().map(String::as_str).collect());
    let changes = reapply(&mut copy, only.as_ref());
    let line = |t: &Transaction| {
        let s = t.splits.first();
        json!([t.payee, s.and_then(|s| s.category_id.as_deref()), s.and_then(child_of)])
    };
    let lines: Vec<Value> = changes
        .iter()
        .filter_map(|c| {
            let before = b.transactions.iter().find(|t| t.id == c.id)?;
            let after = copy.transactions.iter().find(|t| t.id == c.id)?;
            Some(json!([c.id, line(before), line(after)]))
        })
        .collect();
    // Only what the request asks: a confirmation sends its own fields along, and an absent
    // field reads as null.
    let mut request = Map::new();
    for key in ["rule", "ruleIds"] {
        if let Some(value) = p.get(key).filter(|v| !v.is_null()) {
            request.insert(key.into(), value.clone());
        }
    }
    let body = json!({"request": request, "rules": copy.extra.get("payeeRules"), "lines": lines});
    let key = format!("{:x}", Sha256::digest(crate::edit_review::canonical(&body).as_bytes()));
    Ok((changes, key))
}

/// `payeeRulePreview`: how many transactions, and which, a rule edit and running the rules
/// again would change, with the key a confirmed apply sends back.
pub fn preview(b: &Budget, p: &Value) -> Result<Value, String> {
    let (changes, key) = plan(b, p)?;
    Ok(json!({
        "count": changes.len(),
        "renamed": changes.iter().filter(|c| c.renamed).count(),
        "filled": changes.iter().filter(|c| c.filled).count(),
        "transactionIds": changes.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        "previewKey": key,
    }))
}

/// Refuses an apply whose confirmed preview no longer describes what it would do.
fn check_key(b: &Budget, request: &Value, confirmed: Option<&str>) -> Result<(), String> {
    let Some(confirmed) = confirmed else { return Ok(()) };
    let (_, key) = plan(b, request)?;
    if key != confirmed {
        return Err(format!(
            "{} {}",
            crate::edit_review::STALE_PREVIEW,
            t!("The transactions these rules would change have changed. Check the new count and try again.")
        ));
    }
    Ok(())
}

/// `reapplyPayeeRules` (`ruleIds`, `confirmedPreviewKey` from `payeeRulePreview` with the same
/// `ruleIds`). Returns what changed.
pub fn reapply_action(b: &mut Budget, action: &Value) -> Result<Vec<Changed>, String> {
    check_key(b, &json!({"ruleIds": action.get("ruleIds")}), action["confirmedPreviewKey"].as_str())?;
    let ids = rule_ids(action);
    let only: Option<HashSet<&str>> = ids.as_ref().map(|ids| ids.iter().map(String::as_str).collect());
    Ok(reapply(b, only.as_ref()))
}

/// The pair after an update that may name either field: a new category without a child of its
/// own drops the old child (a whole-record echo that sends the old child back counts as not
/// naming one); a cleared category clears both.
fn updated_pair(stored: &Map<String, Value>, given: &Value) -> Result<(Option<String>, Option<String>), String> {
    let old_parent = stored.get("categoryId").and_then(Value::as_str).filter(|s| !s.is_empty());
    let old_child = stored.get(REFERENCE).and_then(Value::as_str).filter(|s| !s.is_empty());
    let parent = match Choice::read(given, "categoryId")? {
        Choice::Set(id) => Some(id),
        Choice::Clear => None,
        Choice::Unchanged => old_parent.map(str::to_owned),
    };
    let moved = parent.as_deref() != old_parent;
    let child = match Choice::read(given, REFERENCE)? {
        Choice::Set(id) if moved && Some(id.as_str()) == old_child => None,
        Choice::Unchanged if moved => None,
        choice => choice.apply(old_child),
    };
    Ok((parent, child))
}

/// Checks a new or changed child: an active child of exactly `parent`. An unchanged pair keeps
/// a child that has since been archived (the record then shows as needing an update).
fn check_child(b: &Budget, stored: &Map<String, Value>, parent: Option<&str>, child: Option<&str>) -> Result<(), String> {
    let Some(child) = child else { return Ok(()) };
    let unchanged = stored.get("categoryId").and_then(Value::as_str) == parent && stored.get(REFERENCE).and_then(Value::as_str) == Some(child);
    if unchanged {
        return Ok(());
    }
    let index = Index::new(b);
    let lines = Lines::new(b);
    match parent {
        Some(parent) if parent != UNASSIGNED && lines.ordinary(parent) && active_child(&index, parent, Some(child), || true).0.is_some() => Ok(()),
        _ => Err(t!("Choose an active subcategory of this category, or no subcategory.")),
    }
}

fn write_pair(record: &mut Map<String, Value>, parent: Option<String>, child: Option<String>) {
    record.insert("categoryId".into(), parent.map_or(Value::Null, Value::String));
    match child {
        Some(child) => record.insert(REFERENCE.into(), json!(child)),
        None => record.remove(REFERENCE),
    };
}

/// Adds or updates a payee rule (`savePayeeRule`'s `rule`) by its `id`, keeping fields it
/// doesn't name and its place in the list. `match` is required and must not be another rule's
/// text (an edit that keeps its own text is allowed, as older budgets may hold duplicates); a
/// rule renames, sets a category, or both. Returns the rule's ID.
pub fn save_rule(b: &mut Budget, given: &Value) -> Result<String, String> {
    let fields = given.as_object().ok_or_else(|| t!("Invalid payee rule."))?;
    let id = text(given, "id").ok_or_else(|| t!("Every payee rule needs an ID."))?.to_owned();
    let rules = b.extra.get("payeeRules").and_then(Value::as_array).cloned().unwrap_or_default();
    let at = rules.iter().position(|r| r["id"] == id.as_str());
    let mut record = at.and_then(|i| rules[i].as_object().cloned()).unwrap_or_default();
    let before = record.get("match").and_then(Value::as_str).map(normalize_payee);
    let (parent, child) = updated_pair(&record, given)?;
    for (key, value) in fields {
        if !PAIR.contains(&key.as_str()) {
            record.insert(key.clone(), value.clone());
        }
    }
    let text_of = |key: &str| record.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
    let (matched, payee) = (text_of("match"), text_of("payee"));
    if normalize_payee(&matched).is_empty() || matched.len() > MAX_TEXT {
        return Err(t!("Enter the text to look for in the bank's payee."));
    }
    if payee.len() > MAX_TEXT {
        return Err(t!("Enter a payee name (up to 200 characters)."));
    }
    if let Some(parent) = parent.as_deref() {
        if !b.categories.iter().any(|c| c.id == parent && c.payment_account().is_none()) {
            return Err(t!("Choose an ordinary category for this rule."));
        }
    }
    check_child(b, &record, parent.as_deref(), child.as_deref())?;
    if payee.is_empty() && parent.is_none() {
        return Err(t!("Choose a new name, a category, or both."));
    }
    let normalized = normalize_payee(&matched);
    if before.as_deref() != Some(normalized.as_str())
        && rules.iter().any(|r| r["id"] != id.as_str() && r["match"].as_str().is_some_and(|m| normalize_payee(m) == normalized))
    {
        return Err(t!("“{text}” is already a rule. Change that one instead.", text = matched));
    }
    record.insert("id".into(), json!(id));
    record.insert("match".into(), json!(matched));
    record.insert("payee".into(), json!(payee));
    write_pair(&mut record, parent, child);
    let list = b.extra.entry("payeeRules").or_insert(json!([])).as_array_mut().ok_or_else(|| t!("Invalid payee rule."))?;
    match at {
        Some(i) => list[i] = Value::Object(record),
        None => list.push(Value::Object(record)),
    }
    Ok(id)
}

/// `savePayeeRule`: `rule`, and with `apply` it runs that rule again over earlier transactions
/// in the same step (one undo). `confirmedPreviewKey` is the key of `payeeRulePreview` with the
/// same `rule` and `ruleIds: [rule.id]`.
pub fn save_rule_action(b: &mut Budget, action: &Value) -> Result<Vec<Changed>, String> {
    let rule = action.get("rule").ok_or_else(|| t!("Invalid payee rule."))?;
    let apply = action["apply"] == json!(true);
    if apply {
        let id = text(rule, "id").unwrap_or_default();
        check_key(b, &json!({"rule": rule, "ruleIds": [id]}), action["confirmedPreviewKey"].as_str())?;
    }
    let id = save_rule(b, rule)?;
    Ok(if apply { reapply(b, Some(&HashSet::from([id.as_str()]))) } else { Vec::new() })
}

/// `deletePayeeRule`: `id`.
pub fn delete_rule(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["id"].as_str().ok_or_else(|| t!("Payee rule not found."))?;
    let rules = b.extra.get_mut("payeeRules").and_then(Value::as_array_mut).ok_or_else(|| t!("Payee rule not found."))?;
    let at = rules.iter().position(|r| r["id"] == id).ok_or_else(|| t!("Payee rule not found."))?;
    rules.remove(at);
    Ok(())
}

/// `savePayee`'s record: adds or updates a saved payee by `id`, keeping fields it doesn't name.
/// Its default is a pair as for rules; Unassigned (`__rta`) has no child. Returns the name it
/// had (or `from`) and the new one, for the rename that follows.
pub fn save_payee(b: &mut Budget, action: &Value) -> Result<(String, String), String> {
    let given = &action["record"];
    let fields = given.as_object().ok_or_else(|| t!("Invalid payee."))?;
    let id = text(given, "id").ok_or_else(|| t!("Every payee needs an ID."))?.to_owned();
    let name = given.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
    if name.is_empty() || name.len() > MAX_TEXT {
        return Err(t!("Enter a payee name (up to 200 characters)."));
    }
    let payees = b.extra.get("payees").and_then(Value::as_array).cloned().unwrap_or_default();
    let at = payees.iter().position(|p| p["id"] == id.as_str());
    let mut record = at.and_then(|i| payees[i].as_object().cloned()).unwrap_or_default();
    let (parent, child) = updated_pair(&record, given)?;
    if let Some(parent) = parent.as_deref() {
        if parent != UNASSIGNED && !b.categories.iter().any(|c| c.id == parent && c.payment_account().is_none()) {
            return Err(t!("Choose an ordinary category or Ready to assign."));
        }
    }
    check_child(b, &record, parent.as_deref(), child.as_deref())?;
    let from = at.and_then(|i| payees[i]["name"].as_str()).or_else(|| action["from"].as_str()).unwrap_or(&name).to_owned();
    for (key, value) in fields {
        if !PAIR.contains(&key.as_str()) {
            record.insert(key.clone(), value.clone());
        }
    }
    record.insert("name".into(), json!(from));
    write_pair(&mut record, parent, child);
    let list = b.extra.entry("payees").or_insert(json!([])).as_array_mut().ok_or_else(|| t!("Invalid saved payees."))?;
    match at {
        Some(i) => list[i] = Value::Object(record),
        None => list.push(Value::Object(record)),
    }
    Ok((from, name))
}

// Contracts for 04 (bank, SMS and statement imports).

/// The evidence a bank text gives: its normalized form (what rules match), its bank key (what
/// `BankNames` and `KnownPayees` match) and the winning rule, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub normalized: String,
    pub bank_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
}
pub fn evidence(b: &Budget, text: &str) -> Evidence {
    Evidence {
        normalized: normalize_payee(text),
        bank_key: bank_key(text),
        rule_id: payee_rule(b, text).and_then(|r| text_field(r, "id")),
    }
}
fn text_field(record: &Value, key: &str) -> Option<String> {
    text(record, key).map(str::to_owned)
}

/// The winning rule for a bank text and the pair it gives a line in `account`: `None` without a
/// rule or when the rule sets no category that holds. Only a configured pair: never a learned
/// one.
pub fn rule_pair(b: &Budget, text: &str, account: &str) -> Option<(String, Pair)> {
    let rule = payee_rule(b, text)?;
    let (index, lines) = (Index::new(b), Lines::new(b));
    let pair = configured(b, &index, &lines, rule, account, None)?;
    Some((text_field(rule, "id").unwrap_or_default(), pair))
}

/// The child a refund line in `account` under `parent` may take from the expenses it may refund
/// (`candidates`): only when every candidate is under `parent` with the same active child and
/// the refund's line can carry it. Otherwise `None`, the parent's own: a refund never invents
/// detail.
pub fn refund_child(b: &Budget, account: &str, parent: &str, candidates: &[(&Transaction, &Split)]) -> Option<String> {
    let (index, lines) = (Index::new(b), Lines::new(b));
    let mut agreed: Option<&str> = None;
    for (t, s) in candidates {
        if s.category_id.as_deref() != Some(parent) {
            return None;
        }
        let (child, _) = active_child(&index, parent, child_of(s), || lines.eligible(t, s));
        let child = child?;
        if agreed.is_some_and(|a| a != child) {
            return None;
        }
        agreed = Some(child);
    }
    let child = agreed?;
    lines.eligible_at(account, None, Some(parent)).then(|| child.to_owned())
}

// Contract for 09 (shortcuts and widgets).

/// "The usual" child for `payee` under exactly `parent` on a line in `account`: the winning
/// rule's configured pair for the payee's name, or else the saved default, when its category is
/// `parent` and its child is active. Never one learned from history. Check it again when the
/// shortcut is used: it holds only while this still returns the same child.
pub fn usual_child(b: &Budget, payee: &str, parent: &str, account: &str) -> Option<String> {
    let (index, lines) = (Index::new(b), Lines::new(b));
    let rule = payee_rule(b, payee).filter(|r| text(r, "categoryId").is_some());
    let record = match rule {
        Some(rule) => rule,
        None => saved_default(b, payee)?,
    };
    let pair = configured(b, &index, &lines, record, account, None)?;
    if pair.category_id != parent {
        return None;
    }
    pair.subcategory_id
}

// Contracts for 01 (sync merge of PAYEE and PAYEE_RULE records; plan 5.1 item 5).

/// How sync settles a payee's or payee rule's pair when two devices changed the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairMerge {
    /// Both sides hold the same pair.
    Same,
    /// Take this device's whole pair.
    Local,
    /// Take the other device's whole pair.
    Cloud,
    /// The sides chose different categories: one reviewed choice between the two whole pairs.
    Review,
}
/// Settles the pair of `local` and `cloud` (with their common `base`, when known): a pair only
/// one side changed is taken from that side; both sides changing within the same category is
/// automatic, this device's pair winning; different categories need review. Fields are never
/// combined from opposite sides: apply the result with [`take_pair`].
pub fn merge_pair(base: Option<&Value>, local: &Value, cloud: &Value) -> PairMerge {
    fn pair(v: &Value) -> (Option<&str>, Option<&str>) {
        (text(v, "categoryId"), text(v, REFERENCE))
    }
    let (l, c) = (pair(local), pair(cloud));
    if l == c {
        return PairMerge::Same;
    }
    if let Some(base) = base.map(pair) {
        if l == base {
            return PairMerge::Cloud;
        }
        if c == base {
            return PairMerge::Local;
        }
    }
    if l.0 == c.0 {
        PairMerge::Local
    } else {
        PairMerge::Review
    }
}
/// Copies `from`'s whole pair onto `into`: both fields, a missing child removed.
pub fn take_pair(into: &mut Value, from: &Value) {
    let Some(record) = into.as_object_mut() else { return };
    record.insert("categoryId".into(), from.get("categoryId").cloned().unwrap_or(Value::Null));
    match from.get(REFERENCE).filter(|c| !c.is_null()) {
        Some(child) => record.insert(REFERENCE.into(), child.clone()),
        None => record.remove(REFERENCE),
    };
}
/// Of saved payees with one name, the one whose whole default survives a merge or a dedupe: the
/// first with a category, else the first.
pub fn surviving(payees: &[Value], name: &str) -> Option<usize> {
    payees
        .iter()
        .position(|p| p["name"] == name && text(p, "categoryId").is_some())
        .or_else(|| payees.iter().position(|p| p["name"] == name))
}

#[cfg(test)]
mod tests;
