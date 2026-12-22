//! What a target editor shows around its fields (`targetFields`): the months its Starts and a new
//! change's From can take, the From a new change opens on, why a From can't be picked, the target
//! in words, and the changes ahead.
use super::{due_of, kind_of};
use crate::domain::{Budget, Category};
use crate::guide::Phrase;
use crate::t;
use crate::target_changes::{base_start, changes};
use serde_json::{json, Map, Value};

/// The month `by` months after `month` (before, when negative); `month` itself when it doesn't read.
fn shifted(month: &str, by: i32) -> String {
    crate::calendar::shift_month(month, by).unwrap_or_else(|| month.to_owned())
}

/// `targetFields`' additions for the editor opened on `month` (the month shown) for `c` (none for a
/// new category's), the version it edits having `goal`:
/// - `startLimits {latest?}`: the target's own Starts goes up to the month before its first change.
///   A start on or after a change would leave that change out without a word (target_changes.rs
///   `changes` reads only those after the start), so it's removed under Changes ahead instead.
/// - `fromLimits {earliest, taken}` and `defaultFrom`: a new change starts after the month shown,
///   the budget's current month and the target's start, whichever is last (`setTargetChange` refuses
///   the current month or earlier and the start or earlier itself), and not in a month that has one
///   already, which saving would replace. `defaultFrom` is the first such month.
/// - `fromRefusal`, for a new change's `from`: why the editor doesn't send it. A month not after the
///   one shown, or one with a change already. What only `setTargetChange` refuses, it says at save.
/// - `kindWords` and `words` (the kind with how often), `ahead` (the changes after `month`).
pub(super) fn extras(b: &Budget, c: Option<&Category>, month: &str, from: Option<&str>, new_change: bool, goal: Option<&Map<String, Value>>) -> Map<String, Value> {
    let list = c.map(changes).unwrap_or_default();
    let taken: Vec<&str> = list.iter().map(|change| change.from.as_str()).collect();
    let current = crate::engine::calculation_month(b);
    let start = c.and_then(base_start);
    let floor = [Some(month), Some(current.as_str()), start.as_deref()].into_iter().flatten().max().unwrap_or(month);
    let earliest = shifted(floor, 1);
    let mut default_from = earliest.clone();
    while taken.contains(&default_from.as_str()) {
        default_from = shifted(&default_from, 1);
    }
    let start_limits = match list.first() {
        Some(first) => json!({ "latest": shifted(&first.from, -1) }),
        None => json!({}),
    };
    let mut out = Map::new();
    out.insert("startLimits".into(), start_limits);
    out.insert("fromLimits".into(), json!({ "earliest": earliest, "taken": taken }));
    out.insert("defaultFrom".into(), json!(default_from));
    if let Some(from) = from.filter(|_| new_change) {
        let refusal = if from <= month {
            Some(Phrase::new(t!("Choose a month after {month}.", month = "{month}")).months(vec![month.to_owned()]))
        } else if taken.contains(&from) {
            Some(Phrase::new(t!("There's already a change from {month}.", month = "{month}")).months(vec![from.to_owned()]))
        } else {
            None
        };
        if let Some(refusal) = refusal {
            out.insert("fromRefusal".into(), json!(refusal));
        }
    }
    out.insert("kindWords".into(), json!(kind_words(goal)));
    out.insert("words".into(), json!(words(goal)));
    let ahead: Vec<Value> = list.iter().filter(|change| change.from.as_str() > month).map(|change| {
        let goal = change.goal.as_ref().and_then(Value::as_object);
        json!({ "from": change.from, "amount": change.target, "words": words(goal) })
    }).collect();
    out.insert("ahead".into(), Value::Array(ahead));
    out
}

/// Whether a NEED goal refills up to its amount rather than setting it aside: only when it says so.
fn refills(goal: &Map<String, Value>) -> bool {
    goal.get("goal_needs_whole_amount") == Some(&Value::Bool(false))
}

/// A target's kind in a word or two: "Set aside" (also a plain amount each month, and a kind this
/// version doesn't name), "Refill up to", "Balance target", "Loan payment target", or "Monthly
/// funding" for a Monthly savings builder (a goal without a kind is one).
pub fn kind_words(goal: Option<&Map<String, Value>>) -> String {
    let Some(goal) = goal else { return t!("Set aside") };
    match kind_of(goal) {
        "NEED" if refills(goal) => t!("Refill up to"),
        "TB" | "TBD" => t!("Balance target"),
        "DEBT" => t!("Loan payment target"),
        "MF" => t!("Monthly funding"),
        _ => t!("Set aside"),
    }
}

/// A target's kind and how often, as one sentence: "Set aside every 3 weeks", "Refill up to each
/// month", "Balance target by {date}" (the due date in `dates`, in the app's deadline format). How
/// often counts 1 when it's blank or 0, and a monthly need once by a date without one is each month.
pub fn words(goal: Option<&Map<String, Value>>) -> Phrase {
    let Some(goal) = goal else { return Phrase::new(t!("Set aside")) };
    let due = due_of(goal);
    let dated = |text: String| Phrase::new(text).dates(due.clone().into_iter().collect());
    match kind_of(goal) {
        "NEED" => {}
        "TBD" if due.is_some() => return dated(t!("Balance target by {date}", date = "{date}")),
        _ => return Phrase::new(kind_words(Some(goal))),
    }
    let every = goal.get("goal_cadence_frequency").and_then(Value::as_i64).filter(|n| *n > 0).unwrap_or(1);
    let cadence = goal.get("goal_cadence").and_then(Value::as_i64).unwrap_or(1);
    let refill = refills(goal);
    let months = |count: i64| match (refill, count > 1) {
        (false, true) => t!("Set aside every {count|# month|# months}", count),
        (true, true) => t!("Refill up to every {count|# month|# months}", count),
        (false, false) => t!("Set aside each month"),
        (true, false) => t!("Refill up to each month"),
    };
    let text = match (cadence, refill) {
        (0, false) if due.is_some() => return dated(t!("Set aside once, by {date}", date = "{date}")),
        (0, true) if due.is_some() => return dated(t!("Refill up to once, by {date}", date = "{date}")),
        (0, _) => months(1),
        (1, _) => months(every),
        (2, false) if every > 1 => t!("Set aside every {count|# week|# weeks}", count = every),
        (2, true) if every > 1 => t!("Refill up to every {count|# week|# weeks}", count = every),
        (2, false) => t!("Set aside each week"),
        (2, true) => t!("Refill up to each week"),
        (13, false) if every > 1 => t!("Set aside every {count|# year|# years}", count = every),
        (13, true) if every > 1 => t!("Refill up to every {count|# year|# years}", count = every),
        (13, false) => t!("Set aside each year"),
        (13, true) => t!("Refill up to each year"),
        (14, false) => t!("Set aside every two years"),
        (14, true) => t!("Refill up to every two years"),
        (other, _) => months(other - 1),
    };
    Phrase::new(text)
}
