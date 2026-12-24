//! What a planner changes, before it's saved: each [`Edit`] is one thing a person asked of the plan
//! ("1,650 from March", "200 more in June only", "take that change away"), and [`steps`] turns them
//! into the ordinary workflow actions that save them. The phones' planner sends its edits to
//! `budget_plan`, shows the plan with them in it, and saves the `steps` that come back as one
//! step with one Undo, so trying a change and saving it are the same work, done here.
//!
//! The rules are the desktop planner's (`desktop/src/plan/model.ts`, `raise`, `setTarget`,
//! `changeEntries`; `shared/fixtures/plan-edits.json` holds both to the same answers): an edit keeps
//! the target's kind and timing and changes only its amount; one for some months only puts the
//! target back the month after, unless a change starts then anyway; and a change and the one that
//! puts the target back are one entry, listed and removed together.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{plan_with, Plan, Spending};
use crate::domain::{valid_month, Budget, Category};
use crate::t;
use crate::target_changes::form::{Fields, Form};
use crate::target_changes::{self, TargetChange};

/// One thing asked of the plan. `through` null: from then on.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "type", deny_unknown_fields)]
pub enum Edit {
    /// The target is `amount` from `from` through `through`, and back to what it was after.
    Target { category_id: String, from: String, #[serde(default)] through: Option<String>, amount: i64 },
    /// The target asks for `extra` more each month from `from` through `through`; `saves_for`, what
    /// the raise saves up for, spent in `through`.
    Raise { category_id: String, from: String, #[serde(default)] through: Option<String>, extra: i64, #[serde(default)] saves_for: Option<i64> },
    /// Takes away the change that starts in `from`, with the one that puts the target back.
    Remove { category_id: String, from: String },
    /// Snoozes the target in each month from `from` through `through` (this month or later ones), or
    /// ends their snoozes (`on` false): the Budget page's Snooze, a month at a time (snooze.rs).
    Snooze { category_id: String, from: String, through: String, on: bool },
    /// How the Forecast counts the target ("automatic" for no choice).
    Treatment { category_id: String, treatment: String },
    /// The income expected in `month`, `only` then or from then on; the current month's is the
    /// budget's own figure. A null `amount` takes that month's change away.
    Income { month: String, #[serde(default)] amount: Option<i64>, #[serde(default)] only: bool },
}

/// A change ahead as a person made it: one from a month on (`through` null), or one for some months
/// only, with the change after it that puts the target back (`froms`, the months both start).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub from: String,
    pub through: Option<String>,
    pub froms: Vec<String>,
    pub amount: i64,
    /// The target in words, without its amount (`target_changes/form/editor.rs`); none for income.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Value>,
    /// Not saved yet: made, changed or (`removed`) taken away by the edits.
    pub pending: bool,
    pub removed: bool,
    /// The saved budget has a change in one of its months, so taking it away takes an edit.
    pub saved: bool,
}

/// Months in a row a target is snoozed in, this month's included, as the planner lists them beside
/// the changes ahead.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snoozed {
    pub from: String,
    pub through: String,
    /// Not saved yet: snoozed, or (`removed`) woken, by the edits.
    pub pending: bool,
    pub removed: bool,
}

/// The plan with the edits in it, the actions that save them, and each category's changes ahead.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditedPlan {
    #[serde(flatten)]
    pub plan: Plan,
    /// Ready for `edit_budget` and `query_budget`: `{method: "workflow", params: {action}}`.
    pub steps: Vec<Value>,
    pub changes: BTreeMap<String, Vec<Entry>>,
    pub snoozes: BTreeMap<String, Vec<Snoozed>>,
    pub income_changes: Vec<Entry>,
    /// The later months in one look (`outlook.rs`).
    pub outlook: super::outlook::Outlook,
}

/// `saved`'s plan with `edits` made in turn, and what the planner shows of them.
pub fn edited(saved: &Budget, edits: &[Edit], today: &str, from: &str, to: &str, spending: Spending) -> Result<EditedPlan, String> {
    let (steps, budget) = steps(saved, edits, today.get(..7).unwrap_or_default())?;
    let plan = plan_with(&budget, today, from, to, spending)?;
    let current = plan.current_month.clone();
    let mut changes = BTreeMap::new();
    let mut snoozes = BTreeMap::new();
    for c in &budget.categories {
        let was = saved.categories.iter().find(|x| x.id == c.id);
        let entries = target_entries(c, was, &current);
        if !entries.is_empty() { changes.insert(c.id.clone(), entries); }
        let months = snoozed(c, was, &current)?;
        if !months.is_empty() { snoozes.insert(c.id.clone(), months); }
    }
    let income_changes = income_entries(&budget);
    let outlook = super::outlook::outlook(&budget, &plan, &changes, &snoozes, &income_changes);
    Ok(EditedPlan { plan, steps, changes, snoozes, income_changes, outlook })
}

/// The workflow actions that make `edits` on `saved`, in turn, and the budget they leave.
pub fn steps(saved: &Budget, edits: &[Edit], current: &str) -> Result<(Vec<Value>, Budget), String> {
    let mut budget = saved.clone();
    let mut out = vec![];
    for edit in edits {
        for action in actions(&budget, edit, current)? {
            budget = crate::workflows::apply(budget, &action)?;
            out.push(json!({"method": "workflow", "params": {"action": action}}));
        }
    }
    Ok((out, budget))
}

fn month(m: &str) -> Result<&str, String> {
    if valid_month(m) { Ok(m) } else { Err(t!("Choose a valid month.")) }
}

/// `m`, `by` months on.
fn shifted(m: &str, by: i32) -> Result<String, String> {
    let at = crate::calendar::parse_month(m)?;
    let months = chrono::Months::new(by.unsigned_abs());
    if by < 0 { at.checked_sub_months(months) } else { at.checked_add_months(months) }
        .map(crate::calendar::month_of).ok_or_else(|| t!("Choose a valid month."))
}

fn span(from: &str, through: Option<&str>) -> Result<(), String> {
    month(from)?;
    if through.map(month).transpose()?.is_some_and(|through| through < from) { return Err(t!("Choose a valid month.")); }
    Ok(())
}

fn actions(b: &Budget, edit: &Edit, current: &str) -> Result<Vec<Value>, String> {
    match edit {
        Edit::Target { category_id, from, through, amount } => {
            span(from, through.as_deref())?;
            let c = category(b, category_id)?;
            let mut changes = vec![(from.clone(), *amount)];
            if let Some(through) = through {
                changes.extend(inside(c, from, Some(through)).map(|x| (x.from, *amount)));
                changes.extend(put_back(c, through)?);
            }
            Ok(changes.into_iter().map(|(from, amount)| set(c, &from, amount, None)).collect())
        }
        Edit::Raise { category_id, from, through, extra, saves_for } => {
            span(from, through.as_deref())?;
            let c = category(b, category_id)?;
            let more = |target: i64| target.checked_add(*extra).ok_or_else(|| t!("Enter a positive amount."));
            let mut changes = vec![(from.clone(), more(target_in(c, from))?)];
            for x in inside(c, from, through.as_deref()) { changes.push((x.from, more(x.target)?)); }
            if let Some(through) = through { changes.extend(put_back(c, through)?); }
            let purchase = saves_for.map(|amount| json!({"amount": amount, "month": through.as_ref().unwrap_or(from)}));
            Ok(changes.into_iter().enumerate()
                .map(|(i, (from, amount))| set(c, &from, amount, purchase.as_ref().filter(|_| i == 0)))
                .collect())
        }
        Edit::Remove { category_id, from } => {
            let c = category(b, category_id)?;
            Ok(with(&entries(&target_changes::changes(c), current, |m| version(c, m)), month(from)?).into_iter()
                .map(|from| json!({"type": "removeTargetChange", "categoryId": category_id, "from": from}))
                .collect())
        }
        Edit::Snooze { category_id, from, through, on } => {
            span(from, Some(through))?;
            category(b, category_id)?;
            let mut out = vec![];
            let mut at = from.clone();
            while at <= *through && out.len() < super::MAX_MONTHS {
                out.push(json!({"type": "snoozeTarget", "categoryId": category_id, "month": at, "snoozed": on}));
                at = shifted(&at, 1)?;
            }
            Ok(out)
        }
        Edit::Treatment { category_id, treatment } => {
            category(b, category_id)?;
            Ok(vec![json!({"type": "setForecastTreatment", "categoryId": category_id, "treatment": treatment})])
        }
        Edit::Income { month: at, amount, only } => income(b, month(at)?, *amount, *only, current),
    }
}

fn category<'a>(b: &'a Budget, id: &str) -> Result<&'a Category, String> {
    b.categories.iter().find(|c| c.id == id).ok_or_else(|| t!("Category not found."))
}

/// The amount and goal in force in `month`.
fn version(c: &Category, month: &str) -> (i64, Option<Value>) {
    let c = target_changes::for_month(c, month);
    (c.target, c.extra.get("goal").filter(|g| !g.is_null()).cloned())
}

fn target_in(c: &Category, month: &str) -> i64 { version(c, month).0 }

/// The changes that start after `from`, through `through` (every later one without it).
fn inside(c: &Category, from: &str, through: Option<&str>) -> impl Iterator<Item = TargetChange> {
    let (from, through) = (from.to_owned(), through.map(str::to_owned));
    target_changes::changes(c).into_iter().filter(move |x| x.from > from && through.as_ref().is_none_or(|t| x.from <= *t))
}

/// The change that puts the target back the month after `through`: none when one starts then.
fn put_back(c: &Category, through: &str) -> Result<Option<(String, i64)>, String> {
    let after = shifted(through, 1)?;
    if target_changes::changes(c).iter().any(|x| x.from == after) { return Ok(None); }
    let amount = target_in(c, &after);
    Ok(Some((after, amount)))
}

/// The action that makes the target `amount` from `from` on: the change there, or a new one
/// copying the target in force then, with only its amount changed (a target editor's form that
/// touched nothing else, so the goal is built as an editor's is). A plain amount each month is
/// said to stay one: after a skipped month (0, no goal) a form would read as a first target and
/// make one with a goal, which is no longer the target put back.
fn set(c: &Category, from: &str, amount: i64, purchase: Option<&Value>) -> Value {
    let mut action = match version(c, from).1.and_then(|g| g.as_object().cloned()) {
        None => json!({"type": "setTargetChange", "categoryId": c.id, "from": from, "target": amount, "goal": null}),
        Some(goal) => {
            let new_change = !target_changes::changes(c).iter().any(|x| x.from == from);
            let fields = Fields::opening(Some(&goal), from, Some(from));
            let form = Form { opened: Some(fields.clone()), fields, amount, month: from.into(), from: Some(from.into()), new_change };
            json!({"type": "setTargetChange", "categoryId": c.id, "form": form})
        }
    };
    if let Some(purchase) = purchase { action["purchase"] = purchase.clone(); }
    action
}

/// Changes from later months as they were made (see [`Entry`]): `(from, through, froms, amount)`.
/// `before` is the version in force in a month, for whether a change puts it back.
type Made = (String, Option<String>, Vec<String>, i64, Option<Value>);
fn entries(changes: &[TargetChange], current: &str, before: impl Fn(&str) -> (i64, Option<Value>)) -> Vec<Made> {
    let ahead: Vec<&TargetChange> = changes.iter().filter(|x| x.from.as_str() > current).collect();
    let mut out = vec![];
    let mut i = 0;
    while let Some(x) = ahead.get(i) {
        let was = shifted(&x.from, -1).map(|m| before(&m)).unwrap_or_default();
        let back = ahead.get(i + 1).filter(|n| n.target == was.0 && kind(n.goal.as_ref()) == kind(was.1.as_ref()) && n.target != x.target);
        let through = back.and_then(|n| shifted(&n.from, -1).ok());
        let froms = std::iter::once(x.from.clone()).chain(back.map(|n| n.from.clone())).collect();
        out.push((x.from.clone(), through, froms, x.target, x.goal.clone()));
        i += if back.is_some() { 2 } else { 1 };
    }
    out
}

/// A goal without its start and its amount, which every change has its own of.
fn kind(goal: Option<&Value>) -> Option<Value> {
    let mut goal = goal?.as_object()?.clone();
    goal.remove("goal_creation_month");
    goal.remove("goal_target");
    Some(Value::Object(goal))
}

/// The months whose changes go with the one that starts in `from`.
fn with(entries: &[Made], from: &str) -> Vec<String> {
    entries.iter().find(|e| e.2.iter().any(|m| m == from)).map_or_else(|| vec![from.to_owned()], |e| e.2.clone())
}

fn target_entries(c: &Category, was: Option<&Category>, current: &str) -> Vec<Entry> {
    let now = target_changes::changes(c);
    let saved = was.map(target_changes::changes).unwrap_or_default();
    let words = |goal: &Option<Value>| serde_json::to_value(target_changes::form::words(goal.as_ref().and_then(Value::as_object))).ok();
    let list = entries(&now, current, |m| version(c, m));
    let amount = |changes: &[TargetChange], m: &String| changes.iter().find(|x| x.from == *m).map(|x| x.target);
    let mut out: Vec<Entry> = list.iter().map(|(from, through, froms, target, goal)| Entry {
        from: from.clone(), through: through.clone(), froms: froms.clone(), amount: *target, words: words(goal),
        pending: froms.iter().any(|m| amount(&saved, m) != amount(&now, m)),
        removed: false,
        saved: froms.iter().any(|m| amount(&saved, m).is_some()),
    }).collect();
    // Saved ones the edits took away whole.
    let left: BTreeSet<&String> = list.iter().flat_map(|e| &e.2).collect();
    let gone = was.map(|was| entries(&saved, current, |m| version(was, m))).unwrap_or_default().into_iter()
        .filter(|e| e.2.iter().all(|m| !left.contains(m)));
    out.extend(gone.map(|(from, through, froms, target, goal)| Entry { from, through, froms, amount: target, words: words(&goal), pending: true, removed: true, saved: true }));
    out
}

/// The months `c` is snoozed in from `current` on, and those the edits woke, each run of months
/// that are alike together.
fn snoozed(c: &Category, was: Option<&Category>, current: &str) -> Result<Vec<Snoozed>, String> {
    let now: BTreeSet<String> = crate::snooze::months(c, current).into_iter().collect();
    let saved: BTreeSet<String> = was.map(|was| crate::snooze::months(was, current)).unwrap_or_default().into_iter().collect();
    let mut out: Vec<Snoozed> = vec![];
    for month in now.union(&saved) {
        let (removed, pending) = (!now.contains(month), now.contains(month) != saved.contains(month));
        match out.last_mut() {
            Some(last) if (last.removed, last.pending) == (removed, pending) && shifted(&last.through, 1)? == *month => last.through = month.clone(),
            _ => out.push(Snoozed { from: month.clone(), through: month.clone(), pending, removed }),
        }
    }
    Ok(out)
}

/// The income changes as they were made. The budget's own figure is what's expected before them.
fn income_made(b: &Budget) -> Vec<Made> {
    let mut changes = crate::ahead::income_changes(b);
    changes.sort();
    changes.dedup_by(|next, kept| next.0 == kept.0);
    let changes: Vec<TargetChange> = changes.into_iter().map(|(from, target)| TargetChange { from, target, goal: None }).collect();
    let figure = b.extra.get("expectedIncome").and_then(Value::as_i64);
    let before = |m: &str| changes.iter().rev().find(|x| x.from.as_str() <= m).map(|x| x.target).or(figure)
        // No figure is no amount to go back to: a change to 0 after it is a change of its own.
        .map_or((-1, None), |n| (n, None));
    entries(&changes, "", before)
}

fn income_entries(b: &Budget) -> Vec<Entry> {
    income_made(b).into_iter().map(|(from, through, froms, amount, _)| Entry { from, through, froms, amount, words: None, pending: false, removed: false, saved: true }).collect()
}

fn income(b: &Budget, month: &str, amount: Option<i64>, only: bool, current: &str) -> Result<Vec<Value>, String> {
    if month <= current { return Ok(vec![json!({"type": "setExpectedIncome", "amount": amount})]); }
    let made = income_made(b);
    let Some(amount) = amount else {
        return Ok(with(&made, month).into_iter().map(|from| json!({"type": "setExpectedIncome", "from": from, "amount": null})).collect());
    };
    let mut out = vec![json!({"type": "setExpectedIncome", "from": month, "amount": amount})];
    if only {
        let after = shifted(month, 1)?;
        if !made.iter().any(|e| e.2.contains(&after)) {
            out.push(json!({"type": "setExpectedIncome", "from": after, "amount": crate::ahead::expected_income_in(b, &after).unwrap_or(0)}));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
