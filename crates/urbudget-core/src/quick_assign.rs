//! Quick assign's Underfunded for a selection, with or without **Only use available money** (F08).
//!
//! Whole-budget Underfunded never assigns more than can be assigned safely: Unassigned less what
//! later months' assignments still need (`engine::assignment_capacity`). A selection gives each
//! category its full shortfall unless the person limits it to that same capacity. Both run
//! `workflows::underfunded_plan` through the `autoAssign` action; this works out the figures the
//! preview shows and checks, at commit, that the action still does what was shown.
use crate::domain::Budget;
use crate::{engine, t, workflows};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Selected Underfunded in figures, before it's applied.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnderfundedPreview {
    pub month: String,
    /// The calendar month the calculation is referred to; the action must be applied in it.
    pub as_of_month: String,
    /// The device's day when that month is this one: applying on another day asks for a fresh
    /// preview (`expectedAsOfDate`), since a loan's minimum can fall due overnight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of_date: Option<String>,
    pub limit_to_available: bool,
    /// The categories it changes, as the `autoAssign` action would.
    pub changes: Vec<workflows::AssignChange>,
    /// Assigned now: what it adds to (or takes from) the categories' Assigned.
    pub assigned: i64,
    /// What the selected categories still needed before, and still need after.
    pub needed_before: i64,
    pub remaining_need: i64,
    /// Unassigned as Budget shows it, before and after. Negative after when it assigns more
    /// than there is.
    pub unassigned_before: i64,
    pub unassigned_after: i64,
    pub future_ready_to_assign: i64,
    pub future_shortfalls: Vec<crate::domain::FutureShortfall>,
    /// What can be assigned safely before: Unassigned less what later months' assignments need.
    pub capacity: i64,
    /// What of Unassigned stays for later months' assignments: Unassigned less `capacity`.
    pub protected: i64,
}

/// Selected Underfunded's preview for `categories` in `month`. `as_of` refers the calculation to
/// a calendar month, as a client's request does.
pub fn underfunded_preview(b: &Budget, month: &str, categories: &[String], limit: bool, as_of: Option<&str>)
    -> Result<UnderfundedPreview, String> {
    if categories.is_empty() {
        return Err(t!("Select at least one category."));
    }
    let mut base = b.clone();
    if let Some(as_of) = as_of {
        if !crate::domain::valid_month(as_of) {
            return Err(t!("Invalid calculation reference month."));
        }
        base.extra.insert("calculationAsOfMonth".into(), json!(as_of));
    }
    let as_of_month = engine::calculation_month(&base);
    // In this month, today's day, as the client's calculation and the apply use (funding.rs).
    let today = crate::calendar::local_today();
    let as_of_date = today.starts_with(&as_of_month).then_some(today);
    if let Some(day) = &as_of_date {
        base.extra.entry("calculationAsOfDate").or_insert_with(|| json!(day));
    }
    let before = engine::calculate(&base, month)?;
    let capacity = engine::assignment_capacity(&base, month, &before);
    let after_budget = workflows::apply(base.clone(), &json!({
        "type": "autoAssign", "month": month, "mode": "underfunded", "categories": categories,
        "limitToAvailable": limit,
    }))?;
    let after = engine::calculate(&after_budget, month)?;
    let selected: HashSet<&str> = categories.iter().map(String::as_str).collect();
    let assigned_in = |b: &Budget| -> HashMap<String, i64> {
        b.assignments.iter().filter(|a| a.month == month).map(|a| (a.category_id.clone(), a.amount)).collect()
    };
    let (was, now) = (assigned_in(&base), assigned_in(&after_budget));
    let mut changes = vec![];
    for c in base.categories.iter().filter(|c| selected.contains(c.id.as_str())) {
        let (from, to) = (was.get(&c.id).copied().unwrap_or(0), now.get(&c.id).copied().unwrap_or(0));
        if from != to {
            changes.push(workflows::AssignChange { id: c.id.clone(), before: from, after: to });
        }
    }
    // What the selection still needs: what Underfunded without the limit would add. Rows' own
    // Needed can't be summed: a card purchase a spending category covers is the card payment
    // category's need too, until the spending category is funded (`workflows::underfunded_plan`).
    let still_needed = |b: &Budget| -> Result<i64, String> {
        let full = workflows::apply(b.clone(), &json!({
            "type": "autoAssign", "month": month, "mode": "underfunded", "categories": categories,
            "limitToAvailable": false,
        }))?;
        let (was, now) = (assigned_in(b), assigned_in(&full));
        Ok(selected.iter().map(|id| (now.get(*id).copied().unwrap_or(0) - was.get(*id).copied().unwrap_or(0)).max(0)).sum())
    };
    let added: i64 = changes.iter().map(|c| (c.after - c.before).max(0)).sum();
    let needed_before = if limit { still_needed(&base)? } else { added };
    let remaining_need = still_needed(&after_budget)?;
    Ok(UnderfundedPreview {
        month: month.into(),
        as_of_date: engine::calculation_day(&base, &as_of_month),
        as_of_month,
        limit_to_available: limit,
        assigned: changes.iter().map(|c| c.after - c.before).sum(),
        changes,
        needed_before,
        remaining_need,
        unassigned_before: before.ready_to_assign,
        unassigned_after: after.ready_to_assign,
        future_ready_to_assign: after.future_ready_to_assign,
        future_shortfalls: after.future_shortfalls,
        capacity,
        protected: (before.ready_to_assign - capacity).max(0),
    })
}

/// The budget a preview calculates on: referred to `as_of` (a calendar month) when given, and to
/// `as_of_date`, or else the device's day when it falls in that month (funding.rs day rules), as
/// the apply that follows will be.
fn referred(b: &Budget, as_of: Option<&str>, as_of_date: Option<&str>) -> Result<Budget, String> {
    let mut base = b.clone();
    if let Some(as_of) = as_of {
        if !crate::domain::valid_month(as_of) {
            return Err(t!("Invalid calculation reference month."));
        }
        base.extra.insert("calculationAsOfMonth".into(), json!(as_of));
    }
    let as_of_month = engine::calculation_month(&base);
    let day = as_of_date.map(str::to_owned).unwrap_or_else(crate::calendar::local_today);
    if crate::domain::valid_date(&day) && day.starts_with(&as_of_month) {
        base.extra.insert("calculationAsOfDate".into(), json!(day));
    }
    Ok(base)
}

/// One category's change in a Quick assign preview: Assigned and Available, before and after.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CategoryChange {
    pub id: String,
    pub before: i64,
    pub after: i64,
    pub available_before: i64,
    pub available_after: i64,
}

/// `autoAssignPreview`: one Quick assign option (`mode`, any of `workflows::QUICK_ASSIGN`) on
/// `categories` in figures, as the `autoAssign` action with the same parameters would do it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoAssignPreview {
    pub month: String,
    pub mode: String,
    pub as_of_month: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_of_date: Option<String>,
    pub limit_to_available: bool,
    /// Every category whose Assigned it changes, in the budget's category order; `before`/`after`
    /// with `id` are the `expectedChanges` a confirmed `autoAssign` sends.
    pub changes: Vec<CategoryChange>,
    /// What it adds to the month's Assigned in all (`Σ after − before`), and how many categories
    /// it changes: an option can change categories while netting to nothing.
    pub net: i64,
    pub count: usize,
    /// The increases added up ("Assigns"), and the decreases as a positive amount ("Returns").
    pub assigns: i64,
    pub returns: i64,
    /// Unassigned as Budget shows it, before and after (negative after when it over-assigns).
    pub unassigned_before: i64,
    pub unassigned_after: i64,
    /// What a confirmation checks (`expectedFunding`): the month's held-back Ready to Assign after,
    /// its future shortfalls after, and what could be assigned safely before.
    pub future_ready_to_assign: i64,
    pub future_shortfalls: Vec<crate::domain::FutureShortfall>,
    pub capacity: i64,
    /// Categories overspent (Available below zero) after it, hidden ones too.
    pub overspent_after: usize,
}

/// `autoAssignPreview` for `{month, mode, categories, limitToAvailable, asOfMonth?, asOfDate?}`.
pub fn auto_assign_preview(b: &Budget, p: &Value) -> Result<AutoAssignPreview, String> {
    let read = |key: &str| p.get(key).filter(|v| !v.is_null());
    let text = |key: &str| read(key).and_then(Value::as_str);
    let month = text("month").ok_or_else(|| t!("Invalid month"))?;
    let mode = text("mode").filter(|m| workflows::QUICK_ASSIGN.contains(m)).ok_or_else(|| t!("Unknown quick-assign option."))?;
    let categories: Vec<String> = read("categories").and_then(Value::as_array).ok_or_else(|| t!("Select categories"))?
        .iter().filter_map(Value::as_str).map(str::to_owned).collect();
    if categories.is_empty() {
        return Err(t!("Select at least one category."));
    }
    let limit = read("limitToAvailable").and_then(Value::as_bool).unwrap_or(false);
    let base = referred(b, text("asOfMonth"), text("asOfDate"))?;
    let as_of_month = engine::calculation_month(&base);
    let before = engine::calculate(&base, month)?;
    let capacity = engine::assignment_capacity(&base, month, &before);
    let changed = workflows::apply(base.clone(), &json!({
        "type": "autoAssign", "month": month, "mode": mode, "categories": categories, "limitToAvailable": limit,
    }))?;
    let after = engine::calculate(&changed, month)?;
    let was: HashMap<&str, &crate::domain::CategorySummary> = before.categories.iter().map(|c| (c.id.as_str(), c)).collect();
    let changes: Vec<CategoryChange> = after.categories.iter().filter_map(|now| {
        let then = was.get(now.id.as_str());
        let (assigned, available) = then.map_or((0, 0), |c| (c.assigned, c.available));
        (now.assigned != assigned).then(|| CategoryChange { id: now.id.clone(), before: assigned, after: now.assigned,
            available_before: available, available_after: now.available })
    }).collect();
    Ok(AutoAssignPreview {
        month: month.into(),
        mode: mode.into(),
        as_of_date: engine::calculation_day(&base, &as_of_month),
        as_of_month,
        limit_to_available: limit,
        net: changes.iter().map(|c| c.after - c.before).sum(),
        count: changes.len(),
        assigns: changes.iter().map(|c| (c.after - c.before).max(0)).sum(),
        returns: changes.iter().map(|c| (c.before - c.after).max(0)).sum(),
        changes,
        unassigned_before: before.ready_to_assign,
        unassigned_after: after.ready_to_assign,
        future_ready_to_assign: after.future_ready_to_assign,
        future_shortfalls: after.future_shortfalls,
        capacity,
        overspent_after: after.categories.iter().filter(|c| c.available < 0).count(),
    })
}

/// One option's effect in `autoAssignOptions`.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptionEffect {
    /// What it adds to the month's Assigned in all, and how many categories it changes.
    pub net: i64,
    pub count: usize,
    pub assigns: i64,
    pub returns: i64,
}

/// `autoAssignOptions`: every Quick assign option's effect on `categories` in `month`, by mode;
/// null for an option that can't run (its `autoAssignPreview` says why). One history serves them all.
pub fn auto_assign_options(b: &Budget, p: &Value) -> Result<BTreeMap<String, Option<OptionEffect>>, String> {
    let read = |key: &str| p.get(key).filter(|v| !v.is_null());
    let text = |key: &str| read(key).and_then(Value::as_str);
    let month = text("month").ok_or_else(|| t!("Invalid month"))?;
    let categories: Vec<String> = read("categories").and_then(Value::as_array).ok_or_else(|| t!("Select categories"))?
        .iter().filter_map(Value::as_str).map(str::to_owned).collect();
    let limit = read("limitToAvailable").and_then(Value::as_bool).unwrap_or(false);
    let base = referred(b, text("asOfMonth"), text("asOfDate"))?;
    Ok(workflows::auto_assign_preview(&base, month, &categories, limit)?.into_iter().map(|(mode, changes)| {
        let effect = changes.map(|changes| OptionEffect {
            net: changes.iter().map(|c| c.after - c.before).sum(),
            count: changes.len(),
            assigns: changes.iter().map(|c| (c.after - c.before).max(0)).sum(),
            returns: changes.iter().map(|c| (c.before - c.after).max(0)).sum(),
        });
        (mode, effect)
    }).collect())
}

/// A confirmed preview's day (`expectedAsOfDate`): refused once the device's day has moved on,
/// since a loan's minimum can fall due overnight (funding.rs); otherwise the action's
/// calculations use that day. Returns what `calculationAsOfDate` was, for `restore_day`.
pub(crate) fn accept_day(b: &mut Budget, action: &Value) -> Result<Option<Option<Value>>, String> {
    let Some(day) = action.get("expectedAsOfDate").and_then(Value::as_str) else { return Ok(None) };
    let changed = || t!("The date changed. Refresh the preview before applying it.");
    let context = crate::calendar::CalculationContext::new(&engine::calculation_month(b), day).map_err(|_| changed())?;
    if context.as_of_month != engine::calculation_month(b) {
        return Err(changed());
    }
    crate::calendar::ensure_current(&context, &crate::calendar::local_today())?;
    Ok(Some(b.extra.insert("calculationAsOfDate".into(), json!(day))))
}

/// Puts back what `accept_day` replaced.
pub(crate) fn restore_day(b: &mut Budget, original: Option<Option<Value>>) {
    match original {
        Some(Some(value)) => { b.extra.insert("calculationAsOfDate".into(), value); }
        Some(None) => { b.extra.remove("calculationAsOfDate"); }
        None => {}
    }
}

/// At commit, a confirmed preview (`expectedAsOfMonth`) applies only to categories that still
/// exist, and, with `expectedChanges` (`[{ id, before, after }]` and `expectedUnassignedAfter`), only as shown:
/// a sync or another edit since may have changed what can be assigned or what's needed.
pub(crate) fn check_commit(b: &Budget, month: &str, action: &Value, selected: &HashSet<&str>, plan: &[(String, i64)])
    -> Result<(), String> {
    if action.get("expectedAsOfMonth").is_some() && selected.iter().any(|id| !b.categories.iter().any(|c| c.id == *id)) {
        return Err(t!("Some selected categories no longer exist. Refresh the Quick assign preview before applying it."));
    }
    let Some(expected) = action.get("expectedChanges").filter(|v| !v.is_null()) else { return Ok(()) };
    // A confirmation without its original amounts or cash result cannot establish
    // what was approved. Unguarded calculations above are still used for previews.
    let stale = || t!("The budget changed. Refresh the Quick assign preview before applying it.");
    if let Some(expected) = action.pointer("/expectedFunding/capacity") {
        let before = engine::calculate(b, month)?;
        if expected.as_i64() != Some(engine::assignment_capacity(b, month, &before)) {
            return Err(stale());
        }
    }
    let changes = expected.as_array().ok_or_else(stale)?;
    action["expectedUnassignedAfter"].as_i64().ok_or_else(stale)?;
    let before: HashMap<&str, i64> = b.assignments.iter().filter(|a| a.month == month)
        .map(|a| (a.category_id.as_str(), a.amount)).collect();
    let mut expected = BTreeMap::new();
    for change in changes {
        let id = change["id"].as_str().ok_or_else(stale)?;
        let after = change["after"].as_i64().ok_or_else(stale)?;
        if change["before"].as_i64() != Some(before.get(id).copied().unwrap_or(0))
            || expected.insert(id, after).is_some() {
            return Err(stale());
        }
    }
    let planned: BTreeMap<&str, i64> = plan.iter()
        .filter(|(id, after)| before.get(id.as_str()).copied().unwrap_or(0) != *after)
        .map(|(id, after)| (id.as_str(), *after)).collect();
    if planned != expected {
        return Err(t!("The budget changed. Refresh the Quick assign preview before applying it."));
    }
    Ok(())
}

/// Displayed Unassigned floors some deficits at zero. An older confirmation
/// cannot authorize a deficit it did not describe, even with identical allocations.
pub(crate) fn check_result(action: &Value, after: &crate::domain::Summary) -> Result<(), String> {
    let matches = if let Some(expected) = action.get("expectedFunding") {
        expected["futureReadyToAssign"].as_i64() == Some(after.future_ready_to_assign)
            && expected["futureShortfalls"] == json!(after.future_shortfalls)
    } else {
        after.future_shortfalls.is_empty()
    };
    if !matches || action["expectedUnassignedAfter"].as_i64() != Some(after.ready_to_assign) {
        return Err(t!("The budget changed. Refresh the Quick assign preview before applying it."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Assignment, Category};
    use crate::test_support::sample;

    const MONTH: &str = "2026-12";

    /// 300 in cash, nothing assigned, and a 500 monthly bill in December.
    fn budget() -> Budget {
        let mut b = sample();
        b.accounts[0].opening_balance = 30_000;
        b.accounts[1].opening_balance = 0;
        b.categories.retain(|c| c.payment_account().is_some());
        b.categories.push(Category {
            extra: json!({"goal":{"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_needs_whole_amount":true,
                "goal_creation_month":"2026-12-01"}}).as_object().unwrap().clone(),
            id: "rent".into(), name: "Rent".into(), group: "Bills".into(), target: 50_000,
        });
        b.assignments.clear();
        b.extra.insert("calculationAsOfMonth".into(), json!(MONTH));
        b
    }
    fn preview(b: &Budget, ids: &[&str], limit: bool) -> UnderfundedPreview {
        let ids: Vec<String> = ids.iter().map(|id| (*id).into()).collect();
        underfunded_preview(b, MONTH, &ids, limit, None).unwrap()
    }
    fn commit(b: &Budget, ids: &[&str], limit: bool, expected: Option<&UnderfundedPreview>) -> Result<Budget, String> {
        let mut action = json!({"type":"autoAssign","month":MONTH,"mode":"underfunded","categories":ids,"limitToAvailable":limit,"expectedAsOfMonth":MONTH});
        if let Some(p) = expected {
            action["expectedChanges"] = json!(p.changes);
            action["expectedUnassignedAfter"] = json!(p.unassigned_after);
            action["expectedFunding"] = json!({"capacity":p.capacity,
                "futureReadyToAssign":p.future_ready_to_assign,"futureShortfalls":p.future_shortfalls});
        }
        workflows::apply(b.clone(), &action)
    }
    fn assigned(b: &Budget, id: &str) -> i64 {
        b.assignments.iter().find(|a| a.month == MONTH && a.category_id == id).map_or(0, |a| a.amount)
    }

    #[test]
    fn only_available_money_assigns_what_there_is_and_leaves_the_rest_needed() {
        let b = budget();
        let limited = preview(&b, &["rent"], true);
        assert_eq!((limited.assigned, limited.needed_before, limited.remaining_need), (30_000, 50_000, 20_000));
        assert_eq!((limited.unassigned_before, limited.unassigned_after, limited.capacity, limited.protected), (30_000, 0, 30_000, 0));
        assert_eq!(assigned(&commit(&b, &["rent"], true, Some(&limited)).unwrap(), "rent"), 30_000);
        // Without the limit the selection gets its whole shortfall, and Unassigned goes negative.
        let unlimited = preview(&b, &["rent"], false);
        assert_eq!((unlimited.assigned, unlimited.remaining_need, unlimited.unassigned_after), (50_000, 0, -20_000));
        assert_eq!(assigned(&commit(&b, &["rent"], false, Some(&unlimited)).unwrap(), "rent"), 50_000);
        // The preview's changes are what the action does.
        assert_eq!(limited.changes.iter().map(|c| (c.id.as_str(), c.before, c.after)).collect::<Vec<_>>(), vec![("rent", 0, 30_000)]);
    }

    #[test]
    fn a_card_purchase_is_needed_once_with_its_payment_category_selected() {
        // 100.00 spent on the card from Food, which holds nothing: funding Food covers the card.
        let mut b = budget();
        b.categories.push(Category { extra: Default::default(), id: "food".into(), name: "Food".into(), group: "Everyday".into(), target: 0 });
        let mut t = crate::test_support::purchase();
        t.date = "2026-12-05".into();
        t.amount = -10_000;
        t.splits[0].amount = -10_000;
        b.transactions.push(t);
        let ids = ["food", "payment"];
        let full = preview(&b, &ids, false);
        assert_eq!((full.assigned, full.needed_before, full.remaining_need), (10_000, 10_000, 0));
        // 50.00 to give: half of it, and 50.00 more would do.
        b.accounts[0].opening_balance = 5_000;
        let limited = preview(&b, &ids, true);
        assert_eq!((limited.assigned, limited.needed_before, limited.remaining_need), (5_000, 10_000, 5_000));
    }

    #[test]
    fn a_preview_applies_only_from_the_amounts_it_was_shown_with() {
        // 200.00 assigned to the 500.00 rent; the preview adds 100.00 of the 100.00 left.
        let mut b = budget();
        b.assignments.push(Assignment { extra: Default::default(), month: MONTH.into(), category_id: "rent".into(), amount: 20_000 });
        let shown = preview(&b, &["rent"], true);
        assert_eq!(shown.changes.iter().map(|c| (c.before, c.after)).collect::<Vec<_>>(), vec![(20_000, 30_000)]);
        // The 200.00 removed meanwhile: the same 300.00 at the end would now add 300.00.
        let mut moved = b.clone();
        moved.assignments.clear();
        assert!(commit(&moved, &["rent"], true, Some(&shown)).unwrap_err().contains("Refresh"));
        assert_eq!(assigned(&commit(&b, &["rent"], true, Some(&shown)).unwrap(), "rent"), 30_000);
    }

    #[test]
    fn later_months_assignments_stay_protected() {
        let mut b = budget();
        b.assignments.extend([
            Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "rent".into(), amount: 20_000 },
            Assignment { extra: Default::default(), month: "2027-02".into(), category_id: "rent".into(), amount: -15_000 },
        ]);
        let p = preview(&b, &["rent"], true);
        // December shows 250 Unassigned, but January's 200 needs 200 of the 300 until February returns 150.
        assert_eq!((p.unassigned_before, p.capacity, p.protected), (25_000, 10_000, 15_000));
        assert_eq!((p.assigned, p.unassigned_after), (10_000, 15_000));
        // Unlimited, Unassigned goes below zero: Budget then shows the shortfall itself, which
        // later months' assignments don't add to.
        let unlimited = preview(&b, &["rent"], false);
        assert_eq!((unlimited.assigned, unlimited.unassigned_after), (50_000, -20_000));
    }

    #[test]
    fn a_payment_category_follows_the_same_limit() {
        let mut b = budget();
        b.accounts[1].opening_balance = -40_000;
        let id = b.categories.iter().find(|c| c.payment_account().is_some()).unwrap().id.clone();
        let limited = preview(&b, &[&id], true);
        let unlimited = preview(&b, &[&id], false);
        assert!(limited.assigned <= limited.capacity, "{limited:?}");
        assert!(unlimited.assigned >= limited.assigned, "{unlimited:?}");
        assert_eq!(assigned(&commit(&b, &[&id], true, Some(&limited)).unwrap(), &id), limited.changes.first().map_or(0, |c| c.after));
    }

    #[test]
    fn a_confirmed_preview_is_rechecked_at_commit() {
        let b = budget();
        let p = preview(&b, &["rent"], true);
        // More money arrived since the preview: the plan differs, so it's refused.
        let mut richer = b.clone();
        richer.accounts[0].opening_balance = 40_000;
        assert!(commit(&richer, &["rent"], true, Some(&p)).unwrap_err().contains("budget changed"));
        // A category deleted since then.
        assert!(commit(&b, &["rent", "gone"], true, None).unwrap_err().contains("no longer exist"));
        // Without the expectation, as older callers send it, the action runs as before.
        assert_eq!(assigned(&commit(&richer, &["rent"], true, None).unwrap(), "rent"), 40_000);
        // A new calendar month refuses the old preview.
        let mut action = json!({"type":"autoAssign","month":MONTH,"mode":"underfunded","categories":["rent"],"limitToAvailable":true,"expectedAsOfMonth":"2026-11"});
        assert!(workflows::apply(b.clone(), &action).unwrap_err().contains("calendar month changed"));
        action["expectedAsOfMonth"] = json!(MONTH);
        assert!(workflows::apply(b, &action).is_ok());
    }

    #[test]
    fn the_preview_reads_its_calendar_month_from_the_request() {
        let mut b = budget();
        b.extra.remove("calculationAsOfMonth");
        let p = underfunded_preview(&b, MONTH, &["rent".into()], true, Some(MONTH)).unwrap();
        assert_eq!((p.as_of_month.as_str(), p.limit_to_available), (MONTH, true));
        assert!(underfunded_preview(&b, MONTH, &["rent".into()], true, Some("2026-13")).is_err());
        assert!(underfunded_preview(&b, MONTH, &[], true, None).is_err());
    }
}
