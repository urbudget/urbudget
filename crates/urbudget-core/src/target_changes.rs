//! Target changes from a later month (Request 59, `docs/plans/2026-12-17-implementation/
//! target-changes.md`): a category's target can change from a month on without touching earlier
//! months. Rent is 1,500 a month until December and 1,650 from January: December keeps its 1,500.
//!
//! A category may carry `targetChanges`, `[{ from: "YYYY-MM", target, goal }]`, kept sorted by
//! `from` with one entry a month. `target` and `goal` mean what the category's own do (no `goal`
//! is a plain amount each month). A change's `goal.goal_creation_month` is always `{from}-01`, so a
//! dated or weekly target counts from that month as a new one would. The base (the category's own
//! `target` and `goal`) applies from its start until the first change; each change applies from
//! its month until the next.
//!
//! It is advisory, like F11's `forecastTreatment`: no schema raise, no upgrade, no sync migration.
//! An older app keeps the key on every edit (category extras round-trip) and reads the base in
//! later months. The whole list is ignored when the category has no ordinary target (no goal and
//! no amount, a linked loan goal, or a card payment category's), so removing the target on an older
//! app removes it everywhere. Malformed entries (a bad month, an amount out of range, a goal of a
//! kind this version doesn't know or `LOAN`) are ignored one by one, as if they weren't there; of
//! two valid entries for one month the first stored applies. A goal without `goal_type` reads as
//! Monthly savings builder, as a base goal without one does.
//!
//! Every read of a category's target for a month goes through [`for_month`], whose result is a
//! view for reading: never store it. The list changes only through [`set`] and [`remove`] (the
//! `setTargetChange` and `removeTargetChange` workflow actions), which keep the category's other
//! fields. Sync merges the key as the category's other extras.
use crate::domain::{valid_month, Budget, Category, MAX_AMOUNT};
use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::borrow::Cow;

/// The category field the changes are kept in.
pub const KEY: &str = "targetChanges";

/// The kinds of goal a change can have: those of an ordinary target. A linked loan goal (`LOAN`)
/// takes what it asks for from its plans, so it is never a change.
const KINDS: [&str; 5] = ["NEED", "MF", "TB", "TBD", "DEBT"];

/// One change as the engine reads it, and as a month row shows the one in effect
/// (`CategorySummary.targetChange`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetChange {
    /// The month it applies from, `YYYY-MM`.
    pub from: String,
    /// What the category's `target` would be.
    pub target: i64,
    /// What the category's `goal` would be, its creation month `{from}-01`. Absent for a plain
    /// amount each month.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Value>,
}

/// Whether the category has an ordinary target, the only kind a change applies to: an amount or
/// a goal, not a linked loan goal, and not a card payment category's.
pub fn ordinary(c: &Category) -> bool {
    if c.payment_account().is_some() || crate::funding::is_linked(c) {
        return false;
    }
    c.target != 0 || c.extra.get("goal").is_some_and(|g| !g.is_null())
}

/// The month the base target starts (its goal's creation month), when it says one.
pub fn base_start(c: &Category) -> Option<String> {
    let created = c.extra.get("goal")?.get("goal_creation_month")?.as_str()?;
    created.get(..7).filter(|m| valid_month(m)).map(str::to_owned)
}

/// The goal a change keeps: an object of a known kind whose fields the calculator can read, with
/// its creation month set to `from`. `Err` names what's wrong with it.
fn checked_goal(goal: &Value, from: &str, target: i64) -> Result<Option<Value>, &'static str> {
    let mut goal = match goal {
        Value::Null => return Ok(None),
        Value::Object(g) => g.clone(),
        _ => return Err("goal"),
    };
    // No kind reads as Monthly savings builder, as funding.rs reads a base goal without one.
    match goal.get("goal_type") {
        None | Some(Value::Null) => {}
        Some(kind) if kind.as_str().is_some_and(|k| KINDS.contains(&k)) => {}
        Some(_) => return Err("goal_type"),
    }
    goal.insert("goal_creation_month".into(), json!(format!("{from}-01")));
    let probe = Category {
        extra: Map::from_iter([("goal".to_owned(), Value::Object(goal.clone()))]),
        id: String::new(),
        name: String::new(),
        group: String::new(),
        target,
    };
    crate::targets::validate_goal(&probe).map_err(|_| "goal")?;
    Ok(Some(Value::Object(goal)))
}

/// A stored entry, or None when it is malformed.
fn parse(entry: &Value) -> Option<TargetChange> {
    let from = entry.get("from")?.as_str().filter(|m| valid_month(m))?;
    let target = entry.get("target")?.as_i64().filter(|n| (0..=MAX_AMOUNT).contains(n))?;
    let goal = checked_goal(entry.get("goal").unwrap_or(&Value::Null), from, target).ok()?;
    Some(TargetChange { from: from.to_owned(), target, goal })
}

/// The changes that apply, sorted by month: none when the category has no ordinary target. A
/// malformed entry is skipped as if it weren't there; of two valid entries for one month, the
/// first stored is the one read.
pub fn changes(c: &Category) -> Vec<TargetChange> {
    let Some(list) = c.extra.get(KEY).and_then(Value::as_array) else { return vec![] };
    if !ordinary(c) {
        return vec![];
    }
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<TargetChange> = list.iter()
        .filter_map(parse)
        .filter(|change| seen.insert(change.from.clone()))
        .collect();
    out.sort_by(|a, b| a.from.cmp(&b.from));
    out
}

/// The change in effect in `month` (`YYYY-MM`, or a date in it), or None when the base is.
pub fn in_effect(c: &Category, month: &str) -> Option<TargetChange> {
    if !c.extra.contains_key(KEY) {
        return None;
    }
    let month = month.get(..7)?;
    changes(c).into_iter().rev().find(|change| change.from.as_str() <= month)
}

/// The category as `change` makes it: its target and goal replaced, and no list of changes, so
/// reading it again for any month gives itself.
pub fn apply(c: &Category, change: &TargetChange) -> Category {
    let mut out = c.clone();
    out.extra.remove(KEY);
    out.target = change.target;
    match &change.goal {
        Some(goal) => out.extra.insert("goal".into(), goal.clone()),
        None => out.extra.remove("goal"),
    };
    out
}

/// The category with the target in effect in `month`: borrowed when that is the base, and
/// otherwise the change's version (see [`apply`]). A view for reading, never to be stored.
pub fn for_month<'a>(c: &'a Category, month: &str) -> Cow<'a, Category> {
    match in_effect(c, month) {
        Some(change) => Cow::Owned(apply(c, &change)),
        None => Cow::Borrowed(c),
    }
}

/// A category's versions worked out once, for a calculation that reads it in many months.
pub struct Versions {
    /// The base without its list (so reading it again is free), when it has one.
    base: Option<Category>,
    changes: Vec<(TargetChange, Category)>,
}

impl Versions {
    pub fn of(c: &Category) -> Self {
        if !c.extra.contains_key(KEY) {
            return Self { base: None, changes: vec![] };
        }
        let mut base = c.clone();
        base.extra.remove(KEY);
        let changes = changes(c).into_iter().map(|change| {
            let version = apply(c, &change);
            (change, version)
        }).collect();
        Self { base: Some(base), changes }
    }

    /// The category in `month`, and the change it comes from when one does.
    pub fn in_month<'a>(&'a self, c: &'a Category, month: &str) -> (&'a Category, Option<&'a TargetChange>) {
        match self.changes.iter().rev().find(|(change, _)| change.from.as_str() <= month) {
            Some((change, version)) => (version, Some(change)),
            None => (self.base.as_ref().unwrap_or(c), None),
        }
    }

    /// Every version, the base first.
    pub fn all<'a>(&'a self, c: &'a Category) -> impl Iterator<Item = &'a Category> {
        std::iter::once(self.base.as_ref().unwrap_or(c)).chain(self.changes.iter().map(|(_, v)| v))
    }
}

/// Adds the change at `from`, or replaces the one there (the `setTargetChange` workflow action):
/// `{ categoryId, from, target, goal }`. A new month must come after the budget's current month
/// and after the month the base starts; one already listed can always be replaced, which is how
/// the change in effect is edited once its month has come. Refused for a category without an
/// ordinary target or with a linked loan goal. The engine sets the goal's creation month and keeps
/// the list sorted; fields of a replaced entry this version doesn't know are kept.
pub fn set(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["categoryId"].as_str().ok_or_else(|| t!("Category not found."))?;
    let index = b.categories.iter().position(|c| c.id == id).ok_or_else(|| t!("Category not found."))?;
    let from = action["from"].as_str().filter(|m| valid_month(m)).ok_or_else(|| t!("Choose a valid month."))?;
    let target = action["target"].as_i64().filter(|n| (1..=MAX_AMOUNT).contains(n))
        .ok_or_else(|| t!("Enter a positive amount."))?;
    let c = &b.categories[index];
    if crate::funding::is_linked(c) {
        return Err(t!("A loan's plan sets this target, so it can't change from a later month."));
    }
    if !ordinary(c) {
        return Err(t!("This category has no target to change from a later month."));
    }
    let goal = checked_goal(&action["goal"], from, target)
        .map_err(|field| t!("Category “{name}” ({id}) has invalid target field {field}.", name = c.name, id = c.id, field))?;
    let mut list = c.extra.get(KEY).and_then(Value::as_array).cloned().unwrap_or_default();
    let existing = list.iter().find(|e| e["from"] == from).and_then(Value::as_object).cloned();
    if existing.is_none() {
        if from <= crate::engine::calculation_month(b).as_str() {
            return Err(t!("A change can only start after this month."));
        }
        if base_start(c).is_some_and(|start| from <= start.as_str()) {
            return Err(t!("A change can only start after the month its target starts."));
        }
    }
    let mut entry = existing.unwrap_or_default();
    entry.insert("from".into(), json!(from));
    entry.insert("target".into(), json!(target));
    match goal {
        Some(goal) => entry.insert("goal".into(), goal),
        None => entry.remove("goal"),
    };
    list.retain(|e| e["from"] != from);
    list.push(Value::Object(entry));
    list.sort_by(|a, b| a["from"].as_str().unwrap_or_default().cmp(b["from"].as_str().unwrap_or_default()));
    b.categories[index].extra.insert(KEY.into(), Value::Array(list));
    Ok(())
}

/// Removes the change at `from` (the `removeTargetChange` workflow action): `{ categoryId, from }`.
/// The base and the other changes stay; removing the last one deletes the key. A month that isn't
/// listed changes nothing, so a removal that already synced in is no error.
pub fn remove(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["categoryId"].as_str().ok_or_else(|| t!("Category not found."))?;
    let from = action["from"].as_str().filter(|m| valid_month(m)).ok_or_else(|| t!("Choose a valid month."))?;
    let c = b.categories.iter_mut().find(|c| c.id == id).ok_or_else(|| t!("Category not found."))?;
    let Some(list) = c.extra.get_mut(KEY).and_then(Value::as_array_mut) else { return Ok(()) };
    list.retain(|e| e["from"] != from);
    if list.is_empty() {
        c.extra.remove(KEY);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
