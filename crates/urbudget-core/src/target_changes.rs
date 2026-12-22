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
use serde_json::{json, Value};
use std::borrow::Cow;

/// The target editors' form and the goal it saves (`setTarget`, `setTargetChange` and the
/// `forecastTreatment` read).
pub mod form;

/// The category field the changes are kept in.
pub const KEY: &str = "targetChanges";
/// A change's field for what it saves up for: `{amount, month}` (`set`).
pub const PURCHASE: &str = "purchase";

/// What a category's changes save up for: (month, amount), in the order stored.
pub fn purchases(c: &Category) -> Vec<(String, i64)> {
    if !ordinary(c) { return vec![]; }
    c.extra.get(KEY).and_then(Value::as_array).into_iter().flatten()
        .filter(|e| parse(e).is_some())
        .filter_map(|e| {
            let p = e.get(PURCHASE)?;
            Some((p.get("month")?.as_str().filter(|m| valid_month(m))?.to_owned(), p.get("amount")?.as_i64().filter(|n| (1..=MAX_AMOUNT).contains(n))?))
        })
        .collect()
}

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

/// The base and its optional forecast choice are a single budget operation.
/// An omitted goal means an amount-only edit. Explicit null means a plain amount.
/// Only removal (or replacing a previously removed target) clears future versions.
pub(crate) fn set_base(b: &mut Budget, action: &Value, remove: bool) -> Result<(), String> {
    let id = action["categoryId"].as_str().ok_or_else(|| t!("Category not found."))?;
    let loan_payment = match action.get("loanPayment").filter(|v| !v.is_null()) {
        Some(request) if !remove => Some(loan_payment(b, request)?),
        _ => None,
    };
    let c = b.categories.iter_mut().find(|c| c.id == id).ok_or_else(|| t!("Category not found."))?;
    if crate::funding::is_linked(c) {
        return Err(t!("A loan's payoff plan sets this target. Change the plan instead."));
    }
    if c.payment_account().is_some() {
        return Err(t!("{name} pays a credit card: its target is set from the card.", name = c.name));
    }
    if remove {
        c.target = 0;
        for key in ["goal", KEY, crate::forecast_treatment::KEY, crate::snooze::KEY] { c.extra.remove(key); }
        return Ok(());
    }
    // A target editor's `form` in place of `target` and `goal` (form.rs builds the goal), or a
    // loan's payment.
    let expanded = match loan_payment {
        Some((payment, month)) => Some(payment_target(c, payment, &month)),
        None => form::expand(c, action, false)?,
    };
    let action = expanded.as_ref().unwrap_or(action);
    let amount = action["target"].as_i64().filter(|n| (1..=MAX_AMOUNT).contains(n))
        .ok_or_else(|| t!("Enter a positive amount."))?;
    let fresh = !ordinary(c);
    let old = c.extra.get("goal");
    let mut next = action.get("goal").or(old).cloned().unwrap_or(Value::Null);
    let revised = old != Some(&next);
    if let Some(fields) = next.as_object_mut() {
        if let Some(existing) = old.and_then(Value::as_object) {
            for (key, value) in existing {
                // Timing and snooze fields can be deliberately removed. Keep opaque provider metadata.
                if !matches!(key.as_str(), "goal_type" | "goal_creation_month" | "goal_target_date" |
                    "goal_target_month" | "goal_day" | "goal_cadence" | "goal_cadence_frequency" |
                    "goal_needs_whole_amount" | "goal_snoozed_at" | "goal_target") {
                    fields.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
        }
        if fresh || c.target != amount || revised {
            fields.insert("goal_target".into(), json!(amount * 10));
        }
    }
    if fresh {
        for key in [KEY, crate::snooze::KEY] { c.extra.remove(key); }
    }
    c.target = amount;
    if next.is_null() {
        if c.extra.get("goal").is_some_and(|old| !old.is_null()) { c.extra.remove("goal"); }
    } else {
        let changed = c.extra.get("goal") != Some(&next);
        c.extra.insert("goal".into(), next);
        crate::targets::validate_goal(c)?;
        if let Some(goal) = crate::targets::Goal::read(c) {
            if goal.kind() == "LOAN" {
                return Err(t!("A loan's payoff plan sets this target. Change the plan instead."));
            }
            if changed && (goal.kind() == "TBD" || (goal.kind() == "NEED" && goal.cadence() == 0)) {
                if let (Some(start), Some(due)) = (base_start(c), goal.due().and_then(|d| d.get(..7))) {
                    if due < start.as_str() { return Err(t!("A change due once can't be due before the month it starts.")); }
                }
            }
        }
    }
    if action.get("treatment").is_some() {
        crate::forecast_treatment::set(b, action)?;
    } else if crate::forecast_treatment::saved(c).is_some() && crate::forecast_treatment::shape(c).is_none() {
        c.extra.remove(crate::forecast_treatment::KEY);
    }
    Ok(())
}

/// `loanPayment {accountId, month}`: the loan's saved monthly payment, and the month shown.
fn loan_payment(b: &Budget, request: &Value) -> Result<(i64, String), String> {
    let month = request["month"].as_str().filter(|m| valid_month(m)).ok_or_else(|| t!("Choose a valid month."))?;
    let account = request["accountId"].as_str().unwrap_or_default();
    let payment = crate::loan_reads::saved_payment(b, account).filter(|n| *n <= MAX_AMOUNT)
        .ok_or_else(|| t!("Enter the loan's monthly payment as a positive amount."))?;
    Ok((payment, month.to_owned()))
}

/// "Use this payment as the target": a monthly debt payment target of a loan's `payment`, as the
/// target editor saves one. A debt payment target keeps its goal with the new amount. Another
/// target becomes one from the same start (its goal's creation month; none for a plain amount),
/// keeping its changes from later months. A category without one starts in `month`, the month
/// shown, and `set_base` drops the changes an older app left when it removed its target.
fn payment_target(c: &Category, payment: i64, month: &str) -> Value {
    let existing = c.extra.get("goal").filter(|g| g.is_object());
    let mut goal = match existing {
        Some(g) if g["goal_type"] == "DEBT" => g.clone(),
        _ if ordinary(c) => match existing.and_then(|g| g["goal_creation_month"].as_str()).filter(|m| !m.is_empty()) {
            Some(start) => json!({"goal_creation_month": start}),
            None => json!({}),
        },
        _ => json!({"goal_creation_month": format!("{month}-01")}),
    };
    goal["goal_type"] = json!("DEBT");
    goal["goal_needs_whole_amount"] = Value::Null;
    goal["goal_target"] = json!(payment * 10);
    json!({"categoryId": c.id, "target": payment, "goal": goal})
}

/// The month the base target starts (its goal's creation month), when it says one.
pub fn base_start(c: &Category) -> Option<String> {
    let created = c.extra.get("goal")?.get("goal_creation_month")?.as_str()?;
    created.get(..7).filter(|m| valid_month(m)).map(str::to_owned)
}

/// The goal a change keeps: an object of a known kind whose fields the calculator can read, with
/// its creation month set to `from`. `Err` names what's wrong with it.
fn checked_goal(goal: &Value, from: &str) -> Result<Option<Value>, &'static str> {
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
    crate::targets::check_goal(&goal).map_err(|_| "goal")?;
    Ok(Some(Value::Object(goal)))
}

/// A stored entry, or None when it is malformed.
fn parse(entry: &Value) -> Option<TargetChange> {
    let from = entry.get("from")?.as_str().filter(|m| valid_month(m))?;
    let target = entry.get("target")?.as_i64().filter(|n| (0..=MAX_AMOUNT).contains(n))?;
    let goal = checked_goal(entry.get("goal").unwrap_or(&Value::Null), from).ok()?;
    Some(TargetChange { from: from.to_owned(), target, goal })
}

/// The changes that apply, sorted by month: none when the category has no ordinary target. A
/// malformed entry, and one not after the base's start month, is skipped as if it weren't there; of two valid entries for one month, the
/// first stored is the one read.
pub fn changes(c: &Category) -> Vec<TargetChange> {
    let Some(list) = c.extra.get(KEY).and_then(Value::as_array) else { return vec![] };
    if !ordinary(c) {
        return vec![];
    }
    // A change applies only after its base starts, as `set` requires when adding one. Moving the
    // base's start month past a change (Request 58) leaves that change out rather than letting
    // it start before the base and then stand in for it.
    let start = base_start(c);
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<TargetChange> = list.iter()
        .filter_map(parse)
        .filter(|change| start.as_deref().is_none_or(|start| change.from.as_str() > start))
        .filter(|change| seen.insert(change.from.clone()))
        .collect();
    out.sort_by(|a, b| a.from.cmp(&b.from));
    out
}

/// The entry a change from `from` is read from, to write in it (a snooze: snooze.rs).
pub(crate) fn stored_change<'a>(c: &'a mut Category, from: &str) -> Option<&'a mut Value> {
    c.extra.get_mut(KEY)?.as_array_mut()?.iter_mut().find(|e| parse(e).is_some_and(|change| change.from == from))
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

    pub fn editor_versions(&self) -> Option<Vec<TargetChange>> {
        self.base.as_ref().map(|_| self.changes.iter().map(|(change, _)| change.clone()).collect())
    }

    /// The category in month, and the change it comes from when one does.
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
/// `{ categoryId, from, target, goal }`, or `{ categoryId, form }` with a target editor's form
/// (form.rs) for the last three. A new month must come after the budget's current month
/// and after the month the base starts; one already listed can always be replaced, which is how
/// the change in effect is edited once its month has come. Refused for a category without an
/// ordinary target or with a linked loan goal. The engine sets the goal's creation month and keeps
/// the list sorted; fields of a replaced entry this version doesn't know are kept.
pub fn set(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["categoryId"].as_str().ok_or_else(|| t!("Category not found."))?;
    let index = b.categories.iter().position(|c| c.id == id).ok_or_else(|| t!("Category not found."))?;
    // A target editor's `form` in place of `from`, `target` and `goal` (form.rs builds the goal).
    let expanded = form::expand(&b.categories[index], action, true)?;
    let action = expanded.as_ref().unwrap_or(action);
    let from = action["from"].as_str().filter(|m| valid_month(m)).ok_or_else(|| t!("Choose a valid month."))?;
    // 0 skips the months it covers (the planner's "Skip this month"): the target asks nothing then.
    let target = action["target"].as_i64().filter(|n| (0..=MAX_AMOUNT).contains(n))
        .ok_or_else(|| t!("Enter a positive amount."))?;
    let c = &b.categories[index];
    if crate::funding::is_linked(c) {
        return Err(t!("A loan's plan sets this target, so it can't change from a later month."));
    }
    if !ordinary(c) {
        return Err(t!("This category has no target to change from a later month."));
    }
    let goal = checked_goal(&action["goal"], from)
        .map_err(|field| t!("Category “{name}” ({id}) has invalid target field {field}.", name = c.name, id = c.id, field))?;
    // A goal due once (a balance by a date, or once by a date) that falls due before its own
    // month would never ask for anything: one copied from the base target often does.
    if let Some(g) = goal.as_ref() {
        let once = g["goal_type"] == "TBD" || (g["goal_type"] == "NEED" && g["goal_cadence"].as_i64() == Some(0));
        let due = g["goal_target_date"].as_str().or(g["goal_target_month"].as_str()).and_then(|d| d.get(..7));
        if once && due.is_some_and(|due| due < from) {
            return Err(t!("A change due once can't be due before the month it starts."));
        }
    }
    let mut list = c.extra.get(KEY).and_then(Value::as_array).cloned().unwrap_or_default();
    // Only an entry the calculator reads is one to edit: a malformed one at a past month is no
    // way around the checks below, and its fields aren't carried over.
    let existing = list.iter().find(|e| parse(e).is_some_and(|change| change.from == from))
        .and_then(Value::as_object).cloned();
    if existing.is_none() && from <= crate::engine::calculation_month(b).as_str() {
        return Err(t!("A change can only start after this month."));
    }
    // Not even an existing one: from the target's own start or earlier, no month reads it (changes()).
    if base_start(c).is_some_and(|start| from <= start.as_str()) {
        return Err(t!("A change can only start after the month its target starts."));
    }
    let mut entry = existing.unwrap_or_default();
    entry.insert("from".into(), json!(from));
    entry.insert("target".into(), json!(target));
    match goal {
        Some(mut goal) => {
            goal["goal_target"] = json!(target * 10);
            entry.insert("goal".into(), goal)
        },
        None => entry.remove("goal"),
    };
    // What the raise saves up for (the planner's "Save up for something"): `{amount, month}`, the
    // plan spending it in that month (plan.rs). Kept when an edit doesn't say; null takes it away.
    match action.get("purchase") {
        None => {}
        Some(Value::Null) => { entry.remove(PURCHASE); }
        Some(p) => {
            let amount = p["amount"].as_i64().filter(|n| (1..=MAX_AMOUNT).contains(n)).ok_or_else(|| t!("Enter a positive amount."))?;
            let month = p["month"].as_str().filter(|m| valid_month(m) && *m >= from).ok_or_else(|| t!("Choose a valid month."))?;
            entry.insert(PURCHASE.into(), json!({"amount": amount, "month": month}));
        }
    }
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
