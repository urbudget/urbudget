//! Snoozing a target for a month: the target asks for nothing in that month, and goes on as it was
//! in the next. Its amount and timing aren't touched, so nothing has to be put back; scheduled
//! payments and overspending still show, and a loan's plan drops only its optional extra
//! (funding.rs).
//!
//! It is one thing everywhere: the `snoozeTarget` workflow action ([`set`]) from the Budget page's
//! Snooze button and the planner's months alike, this month or a later one, and a month's row says
//! which button to draw ([`Snooze`]). [`crate::targets::snoozed_in`] is the one read.
//!
//! Where it's kept:
//! - This month's: the goal's `goal_snoozed_at`, as YNAB and every released UrBudget keep it, so
//!   an older app sees it and can end it.
//! - Any other month's, and this month's for a plain amount with no goal: the category's
//!   `targetSnoozes`, `{ "YYYY-MM": true }`. A month a key, so two devices that snooze different
//!   months both keep theirs. Advisory, like `targetChanges`: no schema raise; an older app keeps
//!   it and doesn't read it.
use crate::domain::{valid_month, Budget, Category};
use crate::t;
use crate::target_changes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The category field other months' snoozes are kept in.
pub const KEY: &str = "targetSnoozes";

/// What a month's row offers (`CategorySummary.snooze`, absent for neither): this month or a later
/// one, with a target of its own that asks for something, or a loan plan's optional extra.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Snooze {
    /// It can be snoozed.
    Can,
    /// It is snoozed, and the snooze can be ended.
    On,
}

/// Whether `targetSnoozes` has `month`.
pub(crate) fn listed(c: &Category, month: &str) -> bool {
    c.extra.get(KEY).and_then(|months| months.get(month)) == Some(&Value::Bool(true))
}

/// The months from `from` on that `c` is snoozed in, in order.
pub fn months(c: &Category, from: &str) -> Vec<String> {
    let mut out: Vec<String> = c.extra.get(KEY).and_then(Value::as_object).into_iter().flatten()
        .filter(|(month, on)| valid_month(month) && **on == Value::Bool(true)).map(|(month, _)| month.clone())
        .collect();
    if let Some(month) = stamped(target_changes::for_month(c, from).extra.get("goal")) { out.push(month); }
    out.retain(|month| month.as_str() >= from);
    out.sort();
    out.dedup();
    out
}

/// The first month after `month` that `c` isn't snoozed in.
pub(crate) fn until(c: &Category, month: &str) -> String {
    let next = |month: &str| crate::calendar::shift_month(month, 1).unwrap_or_default();
    let mut at = next(month);
    while crate::targets::snoozed_in(&target_changes::for_month(c, &at), &at) { at = next(&at); }
    at
}

/// The month of a goal's own `goal_snoozed_at`, whatever form it has.
fn stamped(goal: Option<&Value>) -> Option<String> {
    goal?.get("goal_snoozed_at")?.as_str()?.get(..7).filter(|month| valid_month(month)).map(str::to_owned)
}

/// The stored goal in force in `month`: the category's own, or its change's.
fn goal_in<'a>(c: &'a mut Category, month: &str) -> Option<&'a mut Map<String, Value>> {
    match target_changes::in_effect(c, month) {
        Some(change) => target_changes::stored_change(c, &change.from)?.get_mut("goal")?.as_object_mut(),
        None => c.extra.get_mut("goal")?.as_object_mut(),
    }
}

fn list(c: &mut Category, month: String) {
    let months = c.extra.entry(KEY).or_insert_with(|| json!({}));
    if !months.is_object() { *months = json!({}); }
    months[month] = json!(true);
}

/// Snoozes a category's target for a month, or ends that (the `snoozeTarget` workflow action):
/// `{ categoryId, month, snoozed }`. The month is this one or a later one: an earlier one is
/// history. Snoozing what's snoozed already, or ending a snooze that's gone, changes nothing.
pub fn set(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["categoryId"].as_str().ok_or_else(|| t!("Category not found."))?;
    let current = crate::engine::calculation_month(b);
    let month = action["month"].as_str().filter(|m| valid_month(m) && *m >= current.as_str()).ok_or_else(|| t!("Choose a valid month."))?;
    let on = action["snoozed"].as_bool().ok_or_else(|| t!("Unknown operation"))?;
    let c = b.categories.iter_mut().find(|c| c.id == id).ok_or_else(|| t!("Category not found."))?;
    if !on {
        end(c, month);
        return Ok(());
    }
    if c.payment_account().is_some() {
        return Err(t!("{name} pays a credit card: its target is set from the card.", name = c.name));
    }
    if !crate::funding::is_linked(c) && target_changes::for_month(c, month).target <= 0 {
        return Err(t!("This category has no target to snooze."));
    }
    if crate::targets::snoozed_in(&target_changes::for_month(c, month), month) { return Ok(()); }
    if month == current {
        if let Some(goal) = goal_in(c, month) {
            let earlier = goal.insert("goal_snoozed_at".into(), json!(format!("{month}-01")));
            // The goal has room for one: an earlier month stays snoozed as it was.
            if let Some(earlier) = stamped(Some(&json!({ "goal_snoozed_at": earlier }))) { list(c, earlier); }
            return Ok(());
        }
    }
    list(c, month.to_owned());
    Ok(())
}

/// Ends `month`'s snooze, wherever it's kept.
fn end(c: &mut Category, month: &str) {
    // The empty list stays: removing it whole would take a month another device just snoozed.
    if let Some(months) = c.extra.get_mut(KEY).and_then(Value::as_object_mut) { months.remove(month); }
    if let Some(goal) = goal_in(c, month).filter(|goal| goal.get("goal_snoozed_at").and_then(Value::as_str).is_some_and(|at| at.starts_with(month))) {
        goal.insert("goal_snoozed_at".into(), Value::Null);
    }
}

/// `c`, the version in force in `month`, as it would be if that month weren't snoozed.
pub(crate) fn awake(c: &Category, month: &str) -> Category {
    let mut out = c.clone();
    out.extra.remove(target_changes::KEY);
    end(&mut out, month);
    out
}

#[cfg(test)]
mod tests;
