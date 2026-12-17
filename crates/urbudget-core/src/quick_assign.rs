//! Quick assign's Underfunded for a selection, with or without **Only use available money** (F08).
//!
//! Whole-budget Underfunded never assigns more than can be assigned safely: Unassigned less what
//! later months' assignments still need (`engine::assignment_capacity`). A selection gives each
//! category its full shortfall unless the person limits it to that same capacity. Both run
//! `workflows::underfunded_plan` through the `autoAssign` action; this works out the figures the
//! preview shows and checks, at commit, that the action still does what was shown.
use crate::domain::{Budget, CategorySummary};
use crate::{engine, t, workflows};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a category still asks of Underfunded: its target's need, or its overspending.
fn need(r: &CategorySummary) -> i64 {
    r.needed.max(-r.available).max(0)
}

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
    let total = |s: &crate::domain::Summary| -> i64 {
        s.categories.iter().filter(|r| selected.contains(r.id.as_str())).map(need).sum()
    };
    Ok(UnderfundedPreview {
        month: month.into(),
        as_of_date: engine::calculation_day(&base, &as_of_month),
        as_of_month,
        limit_to_available: limit,
        assigned: changes.iter().map(|c| c.after - c.before).sum(),
        changes,
        needed_before: total(&before),
        remaining_need: total(&after),
        unassigned_before: before.ready_to_assign,
        unassigned_after: after.ready_to_assign,
        capacity,
        protected: (before.ready_to_assign - capacity).max(0),
    })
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
/// exist, and, with `expectedChanges` (`[{ id, after }]`, the preview's changes), only as shown:
/// a sync or another edit since may have changed what can be assigned or what's needed.
pub(crate) fn check_commit(b: &Budget, month: &str, action: &Value, selected: &HashSet<&str>, plan: &[(String, i64)])
    -> Result<(), String> {
    if action.get("expectedAsOfMonth").is_some() && selected.iter().any(|id| !b.categories.iter().any(|c| c.id == *id)) {
        return Err(t!("Some selected categories no longer exist. Refresh the Quick assign preview before applying it."));
    }
    let Some(expected) = action.get("expectedChanges").filter(|v| !v.is_null()) else { return Ok(()) };
    let expected: BTreeMap<&str, i64> = expected.as_array().into_iter().flatten()
        .filter_map(|c| Some((c["id"].as_str()?, c["after"].as_i64()?))).collect();
    let before: HashMap<&str, i64> = b.assignments.iter().filter(|a| a.month == month)
        .map(|a| (a.category_id.as_str(), a.amount)).collect();
    let planned: BTreeMap<&str, i64> = plan.iter()
        .filter(|(id, after)| before.get(id.as_str()).copied().unwrap_or(0) != *after)
        .map(|(id, after)| (id.as_str(), *after)).collect();
    if planned != expected {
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
            action["expectedChanges"] = json!(p.changes.iter().map(|c| json!({"id":c.id,"after":c.after})).collect::<Vec<_>>());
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
