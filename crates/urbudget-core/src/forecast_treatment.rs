//! How the Forecast treats a target (F11, B06): whether a target counts as everyday spending in
//! the whole budget's estimate (`ahead.rs`) or as money set aside.
//!
//! A positive ordinary target can be recast where the estimate spreads it over the month: a plain
//! target with no goal, a monthly need with no due day, and a weekly need, already averaged to a
//! month (`target * 52 / 12 / frequency`). Dated bills, balances, savings builders, debt and loan
//! payments, payment categories and zero targets keep their own paths.
//!
//! The choice is the category's optional `forecastTreatment`: `everyday` or `setAside`. Absent
//! means Automatic, which keeps the savings-group heuristic for plain targets and counts needs as
//! spending. It is advisory, so an older app simply reads Automatic, and saving it never raises
//! the budget's schema. It changes only through `set` (the `setForecastTreatment` workflow
//! action), which checks the value, removes the key on reset and keeps the category's other fields.
//!
//! A repeating schedule in the category already says what it costs and when, so its target adds
//! nothing; nor does the target of a category a planned loan pays from, whose payments the
//! Forecast counts from the plan (plan 8.6: no target may duplicate a planned outflow), nor a
//! hidden category's. A saved choice then waits (dormant) and can be reset,
//! but a new one isn't taken. A one-off schedule in the category is part of what the target plans
//! for, so its monthly share comes off the target's once. Typed everyday spending and three full
//! months of history supersede targets without erasing the choice.
use crate::domain::{Budget, Category};
use crate::t;
use chrono::{Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// The category field the choice is kept in.
pub const KEY: &str = "forecastTreatment";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Treatment {
    /// Counted in the everyday spending the forecast takes off each day.
    Everyday,
    /// Money set aside: left out of everyday spending.
    SetAside,
}

impl Treatment {
    pub fn code(self) -> &'static str {
        match self {
            Treatment::Everyday => "everyday",
            Treatment::SetAside => "setAside",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "everyday" => Some(Treatment::Everyday),
            "setAside" => Some(Treatment::SetAside),
            _ => None,
        }
    }
}

/// The saved choice, or None for Automatic (absent, or a value this version doesn't know).
pub fn saved(c: &Category) -> Option<Treatment> {
    c.extra.get(KEY).and_then(Value::as_str).and_then(Treatment::parse)
}

/// What a sync conflict shows for a stored value: the choice's name, absent as Automatic.
pub fn label(value: Option<&Value>) -> String {
    match value.and_then(Value::as_str).and_then(Treatment::parse) {
        Some(Treatment::Everyday) => t!("Everyday spending"),
        Some(Treatment::SetAside) => t!("Money set aside"),
        None => t!("Automatic"),
    }
}

/// The kinds of target the estimate spreads over the month, and so the ones a choice applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// A target with no goal object, as the setup walkthrough sets.
    Plain,
    /// A monthly need with cadence 1, frequency 1 and no due day.
    Monthly,
    /// A weekly need (cadence 2), any interval and weekday.
    Weekly,
}

fn frequency(goal: &Value) -> i64 {
    goal["goal_cadence_frequency"].as_i64().unwrap_or(1).clamp(1, 100)
}

/// Whether the category's target can be recast at all, by its structure alone: a positive
/// ordinary target of one of the spread shapes. None for everything else.
pub fn shape(c: &Category) -> Option<Shape> {
    if c.target <= 0 || c.payment_account().is_some() {
        return None;
    }
    let Some(goal) = c.extra.get("goal").filter(|g| g.is_object()) else {
        return Some(Shape::Plain);
    };
    // Savings builders, balances, debt and loan payments stay on their own paths.
    if goal["goal_type"].as_str().unwrap_or("MF") != "NEED" {
        return None;
    }
    let cadence = goal["goal_cadence"].as_i64().unwrap_or(1);
    if cadence == 2 {
        return Some(Shape::Weekly);
    }
    // A due day, a later date or a longer cadence makes it a bill on its dates.
    (cadence == 1 && frequency(goal) == 1 && goal["goal_day"].is_null()).then_some(Shape::Monthly)
}

/// What the target asks for in a month: weekly ones averaged over the year.
pub fn monthly(c: &Category, shape: Shape) -> Result<i64, String> {
    match shape {
        Shape::Plain | Shape::Monthly => Ok(c.target),
        Shape::Weekly => {
            let goal = c.extra.get("goal").cloned().unwrap_or(Value::Null);
            c.target
                .checked_mul(52)
                .map(|n| n / 12 / frequency(&goal))
                .ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))
        }
    }
}

/// What Automatic makes of the target, and why: a plain target in a group named for saving is
/// money set aside ("savingsGroup"), any other plain one spending ("spendingGroup"), and a need
/// is spending ("need").
pub fn automatic(c: &Category, shape: Shape) -> (Treatment, &'static str) {
    match shape {
        Shape::Plain if crate::ahead::savings(&c.group) => (Treatment::SetAside, "savingsGroup"),
        Shape::Plain => (Treatment::Everyday, "spendingGroup"),
        Shape::Monthly | Shape::Weekly => (Treatment::Everyday, "need"),
    }
}

/// One eligible category's part in the everyday estimate.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contribution {
    pub category_id: String,
    pub shape: Shape,
    /// What the target asks for in a month.
    pub monthly: i64,
    pub automatic: Treatment,
    pub automatic_reason: &'static str,
    pub saved: Option<Treatment>,
    /// The saved choice, or else Automatic's.
    pub effective: Treatment,
    /// The monthly share of the category's one-off scheduled spending, which the target covers.
    pub one_off: i64,
    /// Why the target adds nothing whatever the choice: "schedule" (a repeating schedule in the
    /// category), "loan" (a planned loan pays from it) or "hidden".
    pub suppressed: Option<&'static str>,
    /// What it adds to everyday spending a month.
    pub amount: i64,
}

impl Contribution {
    /// What it would add with `choice` (None for Automatic) in place of the saved one.
    pub fn amount_with(&self, choice: Option<Treatment>) -> i64 {
        let effective = choice.unwrap_or(self.automatic);
        if self.suppressed.is_some() || effective == Treatment::SetAside {
            0
        } else {
            (self.monthly - self.one_off).max(0)
        }
    }
}

/// What the forecast knows of a budget's schedules and planned outflows that the targets need:
/// the categories a repeating active schedule covers, the ids of one-off schedules, and the
/// planned loans (their categories' targets add nothing).
pub(crate) struct Schedules {
    pub repeating: HashSet<String>,
    pub one_off: HashSet<String>,
    pub planned: crate::funding::PlannedLoans,
}

impl Schedules {
    /// Why a category's target adds nothing to the Forecast whatever its kind: a repeating
    /// schedule or a planned loan already counts what the category pays.
    pub(crate) fn covers(&self, category: &str) -> Option<&'static str> {
        if self.repeating.contains(category) {
            Some("schedule")
        } else if self.planned.categories.contains(category) {
            Some("loan")
        } else {
            None
        }
    }
}

pub(crate) fn schedules(b: &Budget) -> Result<Schedules, String> {
    let mut out = Schedules { repeating: HashSet::new(), one_off: HashSet::new(), planned: crate::funding::planned_loans(b) };
    let on_budget = |id: &str| b.accounts.iter().any(|a| a.id == id && a.on_budget());
    for s in crate::schedules::read(b)?.into_iter().filter(|s| !s.paused && s.next_date.is_some()) {
        if s.frequency == "never" {
            out.one_off.insert(s.id);
        } else {
            // Only money the schedule takes out of the budget pays for a category: not a refund
            // coming in, nor a move between tracking accounts (as upcoming reads it, schedules.rs).
            let t = &s.transaction;
            let from_budget = on_budget(&t.account_id);
            let peer = t.transfer_account_id.as_deref().is_some_and(on_budget);
            let out_of_budget = |amount: i64| if from_budget { amount < 0 } else { peer && amount > 0 };
            out.repeating.extend(s.transaction.splits.into_iter().filter(|p| out_of_budget(p.amount)).filter_map(|p| p.category_id));
        }
    }
    Ok(out)
}

/// The category's part in the estimate, or None for a target no choice applies to. `one_off` is
/// the monthly share of its one-off scheduled spending.
pub(crate) fn contribution(c: &Category, schedules: &Schedules, one_off: &HashMap<String, i64>)
    -> Result<Option<Contribution>, String> {
    let Some(shape) = shape(c) else { return Ok(None) };
    let (automatic, automatic_reason) = automatic(c, shape);
    let saved = saved(c);
    let hidden = c.hidden();
    let suppressed = schedules.covers(&c.id).or(hidden.then_some("hidden"));
    let mut out = Contribution {
        category_id: c.id.clone(),
        shape,
        monthly: monthly(c, shape)?,
        automatic,
        automatic_reason,
        saved,
        effective: saved.unwrap_or(automatic),
        one_off: one_off.get(&c.id).copied().unwrap_or(0).max(0),
        suppressed,
        amount: 0,
    };
    out.amount = out.amount_with(saved);
    Ok(Some(out))
}

/// Sets or resets a category's choice (the `setForecastTreatment` workflow action):
/// `{ categoryId, treatment }` with "everyday", "setAside", or "automatic" / null to reset.
/// A reset removes the key, and works whatever the target. A choice needs a target it can apply
/// to, one the forecast counts now; the same choice saved again is always fine.
pub fn set(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["categoryId"].as_str().ok_or_else(|| t!("Category not found."))?;
    let choice = match &action["treatment"] {
        Value::Null => None,
        Value::String(s) if s == "automatic" => None,
        Value::String(s) => Some(Treatment::parse(s).ok_or_else(|| t!("Choose Automatic, Everyday spending or Money set aside."))?),
        _ => return Err(t!("Choose Automatic, Everyday spending or Money set aside.")),
    };
    let index = b.categories.iter().position(|c| c.id == id).ok_or_else(|| t!("Category not found."))?;
    let Some(choice) = choice else {
        b.categories[index].extra.remove(KEY);
        return Ok(());
    };
    // The target the Forecast counts now: this month's, the base or a change (target_changes.rs).
    let version = crate::targets::for_month(&b.categories[index], &crate::engine::calculation_month(b));
    let c = &*version;
    if saved(c) != Some(choice) {
        if shape(c).is_none() {
            return Err(t!("This target can't change how the Forecast counts it."));
        }
        let hidden = c.hidden();
        if hidden || schedules(b)?.covers(id).is_some() {
            return Err(t!("The Forecast doesn't count this target right now. You can still reset its treatment to Automatic."));
        }
    }
    b.categories[index].extra.insert(KEY.into(), json!(choice.code()));
    Ok(())
}

/// After a sync merge: a choice that came together with a target it can't apply to (one side
/// changed the choice, the other the target, to a dated bill or a loan, say) goes with the old
/// target, as the target is merged as a unit. A version either side saved as it is stays as it is.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn after_merge(merged: &mut [Category], local: &[Category], remote: &[Category], notes: &mut Vec<String>) {
    for c in merged.iter_mut().filter(|c| c.extra.contains_key(KEY)) {
        // A choice can be dormant between target changes. Merge only the saved
        // versions so the same inputs agree across time zones and month ends.
        if shape(c).is_some() || crate::target_changes::changes(c).iter()
            .any(|change| shape(&crate::target_changes::apply(c, change)).is_some()) {
            continue;
        }
        let same = |side: &[Category]| side.iter().any(|s| s == &*c);
        if same(local) || same(remote) {
            continue;
        }
        c.extra.remove(KEY);
        notes.push(t!("Reset how the Forecast counts “{name}” to Automatic: its target changed on another device.", name = c.name));
    }
}

/// A target being edited, in place of the category's saved one.
#[derive(Clone, Debug, Deserialize)]
pub struct Draft {
    pub target: i64,
    #[serde(default)]
    pub goal: Option<Value>,
}

/// One choice and what it does to the suggested everyday spending.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    /// "automatic", "everyday" or "setAside".
    pub treatment: &'static str,
    /// What the target adds to everyday spending a month with it.
    pub contribution: i64,
    /// The whole budget's suggested everyday spending a month with it.
    pub suggested: i64,
    /// `suggested` less what's suggested now, with the saved target and choice.
    pub delta: i64,
}

/// What a target editor shows for a category's choice: whether one applies, what Automatic makes
/// of it and why, the saved and effective choice, why it counts for nothing now, and each
/// choice's effect on the suggestion.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Read {
    pub category_id: String,
    /// A choice applies to this target (the draft's, when there is one).
    pub eligible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    pub monthly: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic: Option<Treatment>,
    /// "savingsGroup", "spendingGroup" or "need".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic_reason: Option<&'static str>,
    /// The saved choice, as stored on the category.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved: Option<Treatment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective: Option<Treatment>,
    /// What the target adds to everyday spending a month now.
    pub contribution: i64,
    /// The monthly share of one-off scheduled spending taken off the target's.
    pub one_off: i64,
    /// Why the target adds nothing whatever the choice: "schedule", "loan" or "hidden". A saved
    /// choice then waits, dormant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppressed: Option<&'static str>,
    /// What sets everyday spending instead of the targets: "typed" or "history".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<&'static str>,
    /// A choice is saved that this target can't have: saving the target removes it.
    pub stale: bool,
    /// Offer the choices: the target is eligible and counted now.
    pub offer: bool,
    /// Automatic, Everyday spending and Money set aside, when offered.
    pub options: Vec<Choice>,
    /// Suggested everyday spending a month now, and what the forecast uses (typed or suggested).
    pub suggested: i64,
    pub everyday: i64,
    pub everyday_typed: bool,
    pub history_months: u32,
}

/// The read the target editors make (`forecastTreatment`): the category's choice on `today`,
/// over the Forecast's default three months, for the saved target or a `draft` of it.
pub fn read(b: &Budget, category_id: &str, today: &str, draft: Option<&Draft>) -> Result<Read, String> {
    let stored_category = b.categories.iter().find(|c| c.id == category_id).ok_or_else(|| t!("Category not found."))?;
    let start = NaiveDate::parse_from_str(today, "%Y-%m-%d").map_err(|_| t!("Choose valid dates."))?;
    // Today's target: the base, or a change from a later month in effect (target_changes.rs).
    let version = crate::targets::for_month(stored_category, today);
    let saved_category = &*version;
    let through = start.checked_add_months(Months::new(3)).ok_or_else(|| t!("Choose valid dates."))?.to_string();
    let now = crate::reports::forecast(b, today, &through)?.ahead;
    // The draft in place of the saved target, when it's another target.
    let drafted = draft.map(|d| {
        // The draft stands for today's target from now on, so it carries no later changes.
        let mut c = saved_category.clone();
        c.extra.remove(crate::target_changes::KEY);
        c.target = d.target;
        match d.goal.as_ref().filter(|g| g.is_object()) {
            Some(goal) => { c.extra.insert("goal".into(), goal.clone()); }
            None => { c.extra.remove("goal"); }
        }
        c
    }).filter(|c| c.target != saved_category.target || c.extra.get("goal") != saved_category.extra.get("goal"));
    let draft_ahead = match &drafted {
        Some(c) => {
            let mut other = b.clone();
            if let Some(slot) = other.categories.iter_mut().find(|x| x.id == category_id) { *slot = c.clone(); }
            Some(crate::reports::forecast(&other, today, &through)?.ahead)
        }
        None => None,
    };
    let ahead = draft_ahead.as_ref().unwrap_or(&now);
    let category = drafted.as_ref().unwrap_or(saved_category);
    let entry = ahead.treatments.iter().find(|t| t.category_id == category_id);
    let stored = saved_category.extra.contains_key(KEY);
    let saved = saved(saved_category);
    let suppressed = entry.and_then(|e| e.suppressed);
    let offer = entry.is_some() && suppressed.is_none();
    let options = match entry.filter(|_| offer) {
        Some(e) => [None, Some(Treatment::Everyday), Some(Treatment::SetAside)].into_iter().map(|choice| {
            let contribution = e.amount_with(choice);
            let spending = ahead.target_spending.saturating_sub(e.amount).saturating_add(contribution);
            let (suggested, _) = crate::ahead::suggestion(ahead.history_months, ahead.from_history, spending);
            Choice { treatment: choice.map_or("automatic", Treatment::code), contribution, suggested, delta: suggested - now.suggested }
        }).collect(),
        None => vec![],
    };
    Ok(Read {
        category_id: category_id.into(),
        eligible: entry.is_some(),
        shape: entry.map(|e| e.shape),
        monthly: entry.map_or(0, |e| e.monthly),
        automatic: entry.map(|e| e.automatic),
        automatic_reason: entry.map(|e| e.automatic_reason),
        saved,
        effective: entry.map(|e| saved.unwrap_or(e.automatic)),
        contribution: entry.map_or(0, |e| e.amount_with(saved)),
        one_off: entry.map_or(0, |e| e.one_off),
        suppressed,
        superseded_by: if now.everyday_typed { Some("typed") } else if now.history_months >= 3 { Some("history") } else { None },
        stale: stored && (saved.is_none() || shape(category).is_none()),
        offer,
        options,
        suggested: now.suggested,
        everyday: now.everyday,
        everyday_typed: now.everyday_typed,
        history_months: now.history_months,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Transaction;
    use crate::reports::forecast;
    use crate::sync_merge::{merge, Choices};
    use crate::test_support::{purchase, sample};
    use crate::workflows::apply;

    const TODAY: &str = "2026-12-17";
    const THROUGH: &str = "2027-03-17";

    fn category(id: &str, group: &str, target: i64, goal: Option<Value>) -> Category {
        let extra = goal.map(|g| json!({ "goal": g }).as_object().unwrap().clone()).unwrap_or_default();
        Category { extra, id: id.into(), name: id.into(), group: group.into(), target }
    }
    /// A new budget whose plan is one plain monthly target of 500 SAR in Savings.
    fn plan() -> Budget {
        let mut b = sample();
        b.categories.retain(|c| c.payment_account().is_some());
        b.categories.push(category("plans", "Savings", 50_000, None));
        b.assignments.clear();
        b
    }
    fn spend(id: &str, date: &str, category: &str, amount: i64) -> Transaction {
        let mut t = purchase();
        t.id = id.into();
        t.date = date.into();
        t.account_id = "cash".into();
        t.amount = -amount;
        t.splits[0].category_id = Some(category.into());
        t.splits[0].amount = -amount;
        t
    }
    fn suggested(b: &Budget) -> i64 {
        forecast(b, TODAY, THROUGH).unwrap().ahead.suggested
    }
    fn choose(b: Budget, id: &str, treatment: Value) -> Result<Budget, String> {
        apply(b, &json!({"type":"setForecastTreatment","categoryId":id,"treatment":treatment}))
    }
    fn rename(b: Budget, from: &str, to: &str) -> Budget {
        apply(b, &json!({"type":"renameGroup","from":from,"to":to})).unwrap()
    }
    fn read_now(b: &Budget, id: &str) -> Read {
        read(b, id, TODAY, None).unwrap()
    }

    #[test]
    fn b06_automatic_follows_the_group_and_an_explicit_choice_survives_a_rename() {
        let b = plan();
        // Automatic: savings, until the group is renamed.
        assert_eq!(suggested(&b), 0);
        let r = read_now(&b, "plans");
        assert_eq!((r.eligible, r.automatic, r.automatic_reason, r.saved, r.contribution), (true, Some(Treatment::SetAside), Some("savingsGroup"), None, 0));
        let renamed = rename(b.clone(), "Savings", "Future plans");
        assert_eq!(suggested(&renamed), 50_000);
        assert_eq!(read_now(&renamed, "plans").automatic_reason, Some("spendingGroup"));
        // Explicit choices hold in either group, through a rename and back.
        for (treatment, expected) in [("everyday", 50_000), ("setAside", 0)] {
            let chosen = choose(b.clone(), "plans", json!(treatment)).unwrap();
            assert_eq!(suggested(&chosen), expected, "{treatment} in Savings");
            let moved = rename(chosen, "Savings", "Future plans");
            assert_eq!(moved.categories.iter().find(|c| c.id == "plans").unwrap().extra[KEY], json!(treatment));
            assert_eq!(suggested(&moved), expected, "{treatment} in Future plans");
            let back = rename(moved, "Future plans", "Savings");
            assert_eq!(suggested(&back), expected, "{treatment} back in Savings");
        }
        // Each choice's effect on the suggestion, before saving any.
        let r = read_now(&b, "plans");
        let deltas: Vec<_> = r.options.iter().map(|o| (o.treatment, o.suggested, o.delta)).collect();
        assert_eq!(deltas, vec![("automatic", 0, 0), ("everyday", 50_000, 50_000), ("setAside", 0, 0)]);
        // Reset returns Automatic and removes the key.
        let reset = choose(choose(renamed, "plans", json!("setAside")).unwrap(), "plans", json!("automatic")).unwrap();
        assert!(!reset.categories.iter().any(|c| c.extra.contains_key(KEY)));
        assert_eq!(suggested(&reset), 50_000);
    }

    #[test]
    fn history_supersedes_the_target_one_third_at_a_time() {
        let spending = |months: &[&str]| {
            let mut b = choose(plan(), "plans", json!("everyday")).unwrap();
            for (i, month) in months.iter().enumerate() {
                b.transactions.push(spend(&format!("s{i}"), &format!("{month}-01"), "plans", 9_000));
            }
            b
        };
        // Three full months of 90: history alone, whatever the choice.
        let three = spending(&["2026-09", "2026-10", "2026-11"]);
        for treatment in ["everyday", "setAside", "automatic"] {
            let b = choose(three.clone(), "plans", json!(treatment)).unwrap();
            assert_eq!(suggested(&b), 9_000, "{treatment}");
            let r = read_now(&b, "plans");
            assert_eq!(r.superseded_by, Some("history"));
            assert!(r.options.iter().all(|o| o.delta == 0 && o.suggested == 9_000));
        }
        // One or two full months blend with the 500 target: 363.33 and 226.66 in hundredths.
        let one = spending(&["2026-11"]);
        assert_eq!(suggested(&one), (9_000 + 50_000 * 2) / 3);
        assert_eq!(suggested(&one), 36_333);
        let two = spending(&["2026-10", "2026-11"]);
        assert_eq!(suggested(&two), 22_666);
        assert_eq!(read_now(&two, "plans").superseded_by, None);
        // Set aside: history alone, as there's no other target.
        for b in [one, two] {
            assert_eq!(suggested(&choose(b, "plans", json!("setAside")).unwrap()), 9_000);
        }
    }

    #[test]
    fn a_full_month_starts_at_its_first_day() {
        let mut b = plan();
        b.transactions.push(spend("first", "2026-10-01", "plans", 9_000));
        b.transactions.push(spend("next", "2026-11-05", "plans", 9_000));
        assert_eq!(forecast(&b, TODAY, THROUGH).unwrap().ahead.history_months, 2);
        b.transactions[0].date = "2026-10-02".into();
        assert_eq!(forecast(&b, TODAY, THROUGH).unwrap().ahead.history_months, 1);
    }

    #[test]
    fn saving_or_resetting_a_choice_keeps_the_schema_and_the_categorys_other_fields() {
        let mut b = plan();
        let version = b.schema_version;
        let c = b.categories.iter_mut().find(|c| c.id == "plans").unwrap();
        c.extra.insert("note".into(), json!("For the summer"));
        c.extra.insert("hiddenUntil".into(), json!("kept as it is"));
        let chosen = choose(b, "plans", json!("everyday")).unwrap();
        crate::domain::validate(&chosen).unwrap();
        let c = chosen.categories.iter().find(|c| c.id == "plans").unwrap();
        assert_eq!((c.extra["note"].clone(), c.extra["hiddenUntil"].clone(), c.extra[KEY].clone()), (json!("For the summer"), json!("kept as it is"), json!("everyday")));
        assert_eq!(chosen.schema_version, version);
        let reset = choose(chosen, "plans", Value::Null).unwrap();
        let c = reset.categories.iter().find(|c| c.id == "plans").unwrap();
        assert!(!c.extra.contains_key(KEY));
        assert_eq!(c.extra["note"], json!("For the summer"));
        assert_eq!(reset.schema_version, version);
        // Values are checked.
        for bad in [json!("spending"), json!(1), json!(true)] {
            assert!(choose(reset.clone(), "plans", bad.clone()).is_err(), "{bad}");
        }
        assert!(choose(reset.clone(), "missing", json!("everyday")).is_err());
        // It survives a round trip through the budget's JSON, as an older app keeps unknown fields.
        let round: Budget = serde_json::from_value(serde_json::to_value(choose(reset, "plans", json!("setAside")).unwrap()).unwrap()).unwrap();
        assert_eq!(saved(round.categories.iter().find(|c| c.id == "plans").unwrap()), Some(Treatment::SetAside));
    }

    #[test]
    fn a_typed_total_supersedes_the_targets_but_the_choice_still_shows_its_effect() {
        let b = apply(plan(), &json!({"type":"setForecast","everyday":70_000})).unwrap();
        let r = read_now(&b, "plans");
        assert_eq!((r.superseded_by, r.everyday, r.everyday_typed, r.suggested), (Some("typed"), 70_000, true, 0));
        assert_eq!(r.options.iter().find(|o| o.treatment == "everyday").unwrap().delta, 50_000);
        let chosen = choose(b, "plans", json!("everyday")).unwrap();
        let a = forecast(&chosen, TODAY, THROUGH).unwrap().ahead;
        assert_eq!((a.everyday, a.suggested), (70_000, 50_000));
    }

    #[test]
    fn a_repeating_schedule_suppresses_the_target_and_a_one_off_counts_once() {
        let schedule = |frequency: &str, amount: i64| crate::schedules::Schedule {
            extra: Default::default(), id: format!("{frequency} rent"), next_date: Some("2027-01-10".into()),
            anchor_date: "2027-01-10".into(), frequency: frequency.into(), paused: false,
            transaction: spend("s", "2027-01-10", "plans", amount),
        };
        let mut b = choose(rename(plan(), "Savings", "Future plans"), "plans", json!("setAside")).unwrap();
        b.extra.insert("schedules".into(), serde_json::to_value(vec![schedule("monthly", 40_000)]).unwrap());
        let r = read_now(&b, "plans");
        // Dormant: kept, explained, resettable, and no new choice offered.
        assert_eq!((r.suppressed, r.saved, r.offer, r.contribution, r.options.len()), (Some("schedule"), Some(Treatment::SetAside), false, 0, 0));
        assert_eq!(forecast(&b, TODAY, THROUGH).unwrap().ahead.target_spending, 0);
        assert!(choose(b.clone(), "plans", json!("everyday")).unwrap_err().contains("right now"));
        assert!(choose(b.clone(), "plans", json!("setAside")).is_ok(), "the same choice again");
        assert!(!choose(b.clone(), "plans", json!("automatic")).unwrap().categories.iter().any(|c| c.extra.contains_key(KEY)));
        // Paused, the schedule no longer covers it and the choice applies again.
        let mut paused = b.clone();
        paused.extra["schedules"][0]["paused"] = json!(true);
        assert_eq!(read_now(&paused, "plans").suppressed, None);
        // Nor does a monthly refund into the category: it pays for nothing.
        let mut refund = b.clone();
        refund.extra.insert("schedules".into(), serde_json::to_value(vec![schedule("monthly", -40_000)]).unwrap());
        assert_eq!(read_now(&refund, "plans").suppressed, None);
        // A one-off schedule is part of what the target plans for: 300 over the three months
        // comes off the 500 once, 100 a month, and the event itself stays.
        let mut once = rename(plan(), "Savings", "Future plans");
        once.extra.insert("schedules".into(), serde_json::to_value(vec![schedule("never", 30_000)]).unwrap());
        let f = forecast(&once, TODAY, THROUGH).unwrap();
        assert_eq!(f.ahead.target_spending, 40_000);
        assert_eq!(f.events.iter().filter(|e| e.schedule_id.is_some()).map(|e| e.amount).sum::<i64>(), -30_000);
        let r = read_now(&once, "plans");
        assert_eq!((r.one_off, r.contribution, r.suppressed), (10_000, 40_000, None));
    }

    #[test]
    fn monthly_and_weekly_needs_count_and_set_aside_leaves_out_just_that_one() {
        let mut b = plan();
        b.categories.retain(|c| c.id != "plans");
        b.categories.push(category("fund", "Savings", 50_000, Some(json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1}))));
        b.categories.push(category("fuel", "Savings", 12_000, Some(json!({"goal_type":"NEED","goal_cadence":2,"goal_cadence_frequency":2,"goal_day":4}))));
        let a = forecast(&b, TODAY, THROUGH).unwrap().ahead;
        // 120 every other week is 260 a month.
        assert_eq!((a.target_spending, a.suggested), (50_000 + 26_000, 76_000));
        let fuel = read_now(&b, "fuel");
        assert_eq!((fuel.shape, fuel.monthly, fuel.automatic_reason), (Some(Shape::Weekly), 26_000, Some("need")));
        let b = choose(b, "fuel", json!("setAside")).unwrap();
        assert_eq!(suggested(&b), 50_000);
        let b = choose(b, "fund", json!("setAside")).unwrap();
        assert_eq!(suggested(&b), 0);
    }

    #[test]
    fn dated_bills_balances_and_loans_keep_their_paths() {
        let mut b = plan();
        b.categories.extend([
            category("rent", "Bills", 150_000, Some(json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_day":15}))),
            category("cushion", "Savings", 80_000, Some(json!({"goal_type":"TB"}))),
            category("loan", "Debt", 45_000, Some(json!({"goal_type":"DEBT","goal_day":5}))),
            category("plan", "Debt", 45_000, Some(json!({"goal_type":"LOAN","goal_day":5}))),
            category("yearly", "Bills", 60_000, Some(json!({"goal_type":"NEED","goal_cadence":13,"goal_cadence_frequency":1,"goal_target_date":"2027-02-15"}))),
        ]);
        let before = forecast(&b, TODAY, THROUGH).unwrap();
        for id in ["rent", "cushion", "loan", "plan", "yearly", "payment"] {
            let r = read_now(&b, id);
            assert!(!r.eligible && !r.offer && r.options.is_empty(), "{id}");
            assert!(choose(b.clone(), id, json!("everyday")).unwrap_err().contains("can't change"), "{id}");
            assert!(choose(b.clone(), id, json!("automatic")).is_ok(), "{id} resets");
        }
        assert_eq!(before.ahead.planned.iter().filter(|e| e.category_id.as_deref() == Some("rent")).count(), 3);
        // A stored choice on a target that became a bill is stale: the editor removes it on save.
        let mut stale = b.clone();
        stale.categories.iter_mut().find(|c| c.id == "rent").unwrap().extra.insert(KEY.into(), json!("setAside"));
        let r = read_now(&stale, "rent");
        assert!(r.stale && !r.eligible);
        assert_eq!(forecast(&stale, TODAY, THROUGH).unwrap().ahead.planned.len(), before.ahead.planned.len());
        // A draft that turns the plain target into a day-15 bill previews the removal.
        let b = choose(rename(b, "Savings", "Future plans"), "plans", json!("everyday")).unwrap();
        let draft = Draft { target: 50_000, goal: Some(json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_day":15})) };
        let r = read(&b, "plans", TODAY, Some(&draft)).unwrap();
        assert!(r.stale && !r.eligible && r.options.is_empty());
        assert_eq!(r.suggested, 50_000, "now, with the saved target");
        // A draft that stays eligible previews against today's suggestion.
        let draft = Draft { target: 60_000, goal: None };
        let r = read(&b, "plans", TODAY, Some(&draft)).unwrap();
        assert_eq!(r.options.iter().map(|o| (o.treatment, o.delta)).collect::<Vec<_>>(),
            vec![("automatic", 10_000), ("everyday", 10_000), ("setAside", -50_000)]);
    }

    #[test]
    fn hidden_categories_and_scoped_forecasts_leave_the_choice_waiting() {
        let mut b = choose(plan(), "plans", json!("everyday")).unwrap();
        b.categories.iter_mut().find(|c| c.id == "plans").unwrap().extra.insert("hidden".into(), json!(true));
        let r = read_now(&b, "plans");
        assert_eq!((r.suppressed, r.saved, r.offer), (Some("hidden"), Some(Treatment::Everyday), false));
        assert_eq!(suggested(&b), 0);
        // A forecast of some accounts goes by their history alone.
        let b = choose(plan(), "plans", json!("everyday")).unwrap();
        let a = crate::reports::forecast_for_accounts(&b, TODAY, THROUGH, &["cash".into()]).unwrap().ahead;
        assert_eq!((a.whole_budget, a.target_spending), (false, 0));
    }

    fn plans(b: &Budget) -> &Category {
        b.categories.iter().find(|c| c.id == "plans").unwrap()
    }

    #[test]
    fn sync_merges_the_choice_apart_from_name_and_group() {
        let base = plan();
        let local = choose(base.clone(), "plans", json!("everyday")).unwrap();
        let remote = rename(base.clone(), "Savings", "Future plans");
        for (l, r) in [(&local, &remote), (&remote, &local)] {
            let merged = merge(Some(&base), l, r, &Choices::new()).unwrap();
            assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
            let c = plans(&merged.budget);
            assert_eq!((c.group.as_str(), saved(c)), ("Future plans", Some(Treatment::Everyday)));
        }
        // Different choices on each side are a conflict, named by the choices; a reset is a real change.
        let set_aside = choose(base.clone(), "plans", json!("setAside")).unwrap();
        let merged = merge(Some(&base), &local, &set_aside, &Choices::new()).unwrap();
        assert_eq!(merged.conflicts.len(), 1);
        let conflict = &merged.conflicts[0];
        assert_eq!((conflict.field.as_deref(), &conflict.local, &conflict.remote), (Some(KEY), &json!("Everyday spending"), &json!("Money set aside")));
        let reset = choose(local.clone(), "plans", json!("automatic")).unwrap();
        let merged = merge(Some(&local), &reset, &set_aside, &Choices::new()).unwrap();
        let conflict = &merged.conflicts[0];
        assert_eq!((&conflict.local, &conflict.remote), (&json!("Automatic"), &json!("Money set aside")));
        // The fingerprint tells an absent choice from any other.
        let other = merge(Some(&local), &choose(local.clone(), "plans", json!("setAside")).unwrap(), &set_aside, &Choices::new()).unwrap();
        assert!(other.conflicts.is_empty());
        let answered = merge(Some(&local), &reset, &set_aside, &[(conflict.key.clone(), "cloud".to_string())].into_iter().collect()).unwrap();
        assert_eq!(saved(plans(&answered.budget)), Some(Treatment::SetAside));
    }

    #[test]
    fn sync_drops_a_choice_that_comes_together_with_a_target_it_cant_have() {
        let base = rename(plan(), "Savings", "Future plans");
        let local = choose(base.clone(), "plans", json!("setAside")).unwrap();
        for goal in [json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_day":15}), json!({"goal_type":"LOAN"})] {
            let mut remote = base.clone();
            remote.categories.iter_mut().find(|c| c.id == "plans").unwrap().extra.insert("goal".into(), goal.clone());
            for (l, r) in [(&local, &remote), (&remote, &local)] {
                let merged = merge(Some(&base), l, r, &Choices::new()).unwrap();
                assert!(merged.conflicts.is_empty());
                let c = plans(&merged.budget);
                assert_eq!(c.extra["goal"], goal);
                assert!(!c.extra.contains_key(KEY), "{goal}");
                assert_eq!(merged.notes.len(), 1);
            }
        }
        // A dormant choice under a new schedule stays.
        let mut remote = base.clone();
        remote.extra.insert("schedules".into(), json!([{ "id":"s","nextDate":"2027-01-10","anchorDate":"2027-01-10","frequency":"monthly",
            "transaction": serde_json::to_value(spend("s", "2027-01-10", "plans", 40_000)).unwrap() }]));
        let merged = merge(Some(&base), &local, &remote, &Choices::new()).unwrap();
        assert_eq!(saved(plans(&merged.budget)), Some(Treatment::SetAside));
        assert!(merged.notes.is_empty());
    }
}
