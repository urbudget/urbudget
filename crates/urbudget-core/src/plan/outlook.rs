//! What the months ahead come to, for a screen that says it in one look: the phones' planner shows
//! a sentence, what each month leaves, and only what's different from month to month. Which month
//! runs short, what counts as different and what a usual month is are decided here, once, so both
//! phones say the same; they only put it into words.
//!
//! What's different in a month, at most one thing a category, the first that applies: it runs
//! short; it's snoozed; its target is another from then on; a bill it doesn't have every month
//! falls due; its target is another for some months only; or it has nothing left to save for. With
//! them the income, when it changes. A bill is one a category doesn't have every month when
//! neither the month before nor the one after has any dated money out for it.
use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::edits::{Entry, Snoozed};
use super::{ExpectedKind, Plan, PlanMonth};
use crate::domain::{Budget, Category, CategorySummary};
use crate::target_changes;

/// How a month, or all of them together, stands.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// Nothing is planned: no target asks for anything.
    Nothing,
    /// A category runs short.
    Short,
    /// More is planned by then than there is and is coming in.
    RunsOut,
    /// More is planned than comes in that month, and what earlier months left covers it.
    Over,
    /// The budget expects no income, so what's left can't be said.
    NoIncome,
    /// Everything planned is covered.
    Covered,
}

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NoteKind {
    /// Below zero by `amount`: the first month it is.
    Short,
    /// Asks for nothing that month; `amount` is what it would ask.
    Snoozed,
    /// Its target (or the income) is `amount` from then on.
    Onward,
    /// `amount` falls due, a thing it doesn't have every month.
    Due,
    /// It asks for `amount` more (less, below zero) than usual, for some months only.
    Once,
    /// It asks for nothing more from then on: `amount` less than the month before.
    Done,
}

/// One thing that's different in a month.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub kind: NoteKind,
    /// None for the income.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    pub amount: i64,
    /// What it was before (`Onward`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<i64>,
    /// The months it runs over, where that's more than this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    /// It started in an earlier month shown, which has told it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub told: bool,
    /// The day it falls due (`Due`), and who to, when it's one scheduled or entered payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub payee: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutlookMonth {
    pub month: String,
    pub verdict: Verdict,
    /// What its categories are given: what their targets still ask for.
    pub planned: i64,
    pub income: Option<i64>,
    /// The income less what's planned.
    pub left: Option<i64>,
    pub notes: Vec<Note>,
}

/// The first category to run short, and the bill that takes it there.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Short {
    pub category_id: String,
    pub month: String,
    pub amount: i64,
    /// Covers it: this much more a month from `from` through `month`. Zero where nothing uniform does.
    pub from: String,
    pub per_month: i64,
    /// The largest dated payment that month, when it's as large as the gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bill: Option<Bill>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Bill {
    pub date: String,
    pub amount: i64,
}

/// A month like most of the others, with its own figures, so they add up.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct UsualMonth {
    pub planned: i64,
    pub income: Option<i64>,
    pub left: Option<i64>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Outlook {
    pub verdict: Verdict,
    /// The month the money runs out, or the first category runs short.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    /// Every shortfall's month and what covers it, the earliest first.
    pub shorts: Vec<Short>,
    pub usual: UsualMonth,
    pub months: Vec<OutlookMonth>,
}

/// The outlook of `plan`'s later months. `b` is the budget the plan is of, with any edits in it.
pub fn outlook(b: &Budget, plan: &Plan, changes: &BTreeMap<String, Vec<Entry>>, snoozes: &BTreeMap<String, Vec<Snoozed>>, income_changes: &[Entry]) -> Outlook {
    let ahead: Vec<&PlanMonth> = plan.months.iter().filter(|m| m.planned).collect();
    let categories: HashMap<&str, &Category> = b.categories.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut shorts: Vec<Short> = plan.shortfalls.iter()
        .filter_map(|s| ahead.iter().find(|m| m.month == s.month).map(|m| Short {
            category_id: s.category_id.clone(), month: s.month.clone(), amount: s.amount, from: s.from.clone(), per_month: s.per_month,
            bill: dated(m, &s.category_id).filter(|e| e.kind != ExpectedKind::Purchase && e.amount >= s.amount).max_by_key(|e| e.amount)
                .map(|e| Bill { date: e.date.clone(), amount: e.amount }),
        })).collect();
    shorts.sort_by(|a, b| a.month.cmp(&b.month).then(b.amount.cmp(&a.amount)));

    let mut months: Vec<OutlookMonth> = vec![];
    for (i, m) in ahead.iter().enumerate() {
        let planned = m.categories.iter().map(|r| r.assigned).sum();
        let left = m.income.map(|income| income - planned);
        let mut notes: Vec<Note> = m.categories.iter().filter_map(|row| {
            let c = categories.get(row.id.as_str())?;
            if let Some(s) = shorts.iter().find(|s| s.category_id == row.id && s.month == m.month) { return Some(note(NoteKind::Short, row, s.amount)); }
            different(c, row, i, &ahead, changes.get(&row.id), snoozes.get(&row.id))
        }).collect();
        notes.extend(income_note(m, i == 0, income_changes, plan.expected_income));
        // What needs doing first, then the largest.
        notes.sort_by_key(|n| (n.kind != NoteKind::Short, std::cmp::Reverse(n.amount.abs())));
        let verdict = if notes.iter().any(|n| n.kind == NoteKind::Short) { Verdict::Short }
            else if planned == 0 && notes.is_empty() && left.is_none() { Verdict::Nothing }
            else if m.unassigned.is_some_and(|u| u < 0) { Verdict::RunsOut }
            else if left.is_some_and(|left| left < 0) { Verdict::Over }
            else if left.is_none() { Verdict::NoIncome }
            else { Verdict::Covered };
        months.push(OutlookMonth { month: m.month.clone(), verdict, planned, income: m.income, left, notes });
    }

    let short = shorts.first().map(|s| s.month.clone());
    let out = ahead.iter().find(|m| m.unassigned.is_some_and(|u| u < 0)).map(|m| m.month.clone());
    let (verdict, month) = match (short, out) {
        (Some(short), out) if out.as_ref().is_none_or(|out| short <= *out) => (Verdict::Short, Some(short)),
        (_, Some(out)) => (Verdict::RunsOut, Some(out)),
        _ if months.iter().all(|m| m.planned == 0 && m.notes.is_empty()) => (Verdict::Nothing, None),
        _ if months.iter().any(|m| m.left.is_none()) => (Verdict::NoIncome, None),
        _ => (Verdict::Covered, None),
    };
    Outlook { verdict, month, shorts, usual: usual(&months), months }
}

fn note(kind: NoteKind, row: &CategorySummary, amount: i64) -> Note {
    Note { kind, category_id: Some(row.id.clone()), amount, was: None, through: None, told: false, date: None, payee: String::new() }
}

/// Dated money out of a category in a month: everything expected but its everyday spending.
fn dated<'a>(m: &'a PlanMonth, category: &'a str) -> impl Iterator<Item = &'a super::Expected> {
    m.expected.iter().filter(move |e| e.category_id == category && e.kind != ExpectedKind::Everyday && e.amount > 0)
}

/// What `version` asks for in `month`: a weekly target's weeks in it, or its amount.
fn asks(version: &Category, month: &str) -> i64 {
    match crate::forecast_treatment::shape(version) {
        Some(crate::forecast_treatment::Shape::Weekly) => version.target.saturating_mul(crate::targets::weeks_in(version, month)),
        _ => version.target,
    }
}

/// The run of months an entry covers, and whether an earlier month shown has told it.
fn run(from: &str, through: &str, month: &str, first: &str) -> (Option<String>, bool) {
    ((through > from).then(|| through.to_owned()), from < month && month != first)
}

fn different(c: &Category, row: &CategorySummary, i: usize, ahead: &[&PlanMonth], changes: Option<&Vec<Entry>>, snoozes: Option<&Vec<Snoozed>>) -> Option<Note> {
    let month = ahead[i].month.as_str();
    let first = ahead[0].month.as_str();
    if row.snoozed {
        let run = snoozes.into_iter().flatten().find(|s| !s.removed && s.from.as_str() <= month && month <= s.through.as_str())
            .map_or((None, false), |s| run(&s.from, &s.through, month, first));
        return Some(Note { through: run.0, told: run.1, ..note(NoteKind::Snoozed, row, asks(&target_changes::for_month(c, month), month)) });
    }
    let made = || changes.into_iter().flatten().filter(|e| !e.removed);
    let before = |from: &str| crate::calendar::parse_month(from).ok().and_then(|at| at.checked_sub_months(chrono::Months::new(1)))
        .map(|at| target_changes::for_month(c, &crate::calendar::month_of(at)).into_owned());
    if let Some(e) = made().find(|e| e.through.is_none() && e.from == month) {
        return Some(Note { was: before(&e.from).map(|v| v.target), ..note(NoteKind::Onward, row, e.amount) });
    }
    if let Some(due) = due(row, i, ahead) { return Some(due); }
    if let Some(e) = made().find(|e| e.from.as_str() <= month && e.through.as_ref().is_some_and(|t| month <= t.as_str())) {
        let (through, told) = run(&e.from, e.through.as_deref().unwrap_or(month), month, first);
        let now = target_changes::for_month(c, month);
        let was = before(&e.from)?;
        // A target that saves up by a date asks for a share of itself: only its own amount says anything.
        if !super::accumulates(&now) || !super::accumulates(&was) {
            return Some(Note { was: Some(was.target), through: Some(through.unwrap_or_else(|| month.to_owned())), told, ..note(NoteKind::Onward, row, now.target) });
        }
        let more = asks(&now, month) - asks(&was, month);
        return (more != 0).then(|| Note { through, told, ..note(NoteKind::Once, row, more) });
    }
    // The last of what it was saving for went in the month before. A card's payment category only follows its card.
    if c.payment_account().is_some() { return None; }
    let given = |m: &PlanMonth| m.categories.iter().find(|r| r.id == row.id).map_or(0, |r| r.assigned);
    let last = i.checked_sub(1).map(|p| given(ahead[p])).filter(|n| *n > 0)?;
    let asleep = |m: &PlanMonth| m.categories.iter().any(|r| r.id == row.id && r.snoozed);
    ahead[i..].iter().all(|m| given(m) == 0 && !asleep(m)).then(|| note(NoteKind::Done, row, -last))
}

/// Money due from a category that has none due in the months either side.
fn due(row: &CategorySummary, i: usize, ahead: &[&PlanMonth]) -> Option<Note> {
    let any = |at: Option<usize>| at.and_then(|at| ahead.get(at)).is_some_and(|m| dated(m, &row.id).next().is_some());
    let mut items = dated(ahead[i], &row.id);
    let first = items.next()?;
    if any(i.checked_sub(1)) || any(Some(i + 1)) { return None; }
    let rest: Vec<_> = items.collect();
    let amount = first.amount + rest.iter().map(|e| e.amount).sum::<i64>();
    Some(Note { date: Some(first.date.clone()), payee: if rest.is_empty() { first.payee.clone() } else { String::new() }, ..note(NoteKind::Due, row, amount) })
}

fn income_note(m: &PlanMonth, first: bool, changes: &[Entry], figure: Option<i64>) -> Option<Note> {
    let month = m.month.as_str();
    let before = |from: &str| changes.iter().rfind(|e| e.through.is_none() && e.from.as_str() < from).map(|e| e.amount).or(figure);
    let base = Note { kind: NoteKind::Onward, category_id: None, amount: 0, was: None, through: None, told: false, date: None, payee: String::new() };
    if let Some(e) = changes.iter().find(|e| e.through.is_none() && e.from == month) {
        return Some(Note { amount: e.amount, was: before(&e.from), ..base });
    }
    let e = changes.iter().find(|e| e.from.as_str() <= month && e.through.as_ref().is_some_and(|t| month <= t.as_str()))?;
    let (through, told) = run(&e.from, e.through.as_deref().unwrap_or(month), month, if first { month } else { "" });
    let more = e.amount - before(&e.from).unwrap_or(0);
    (more != 0).then(|| Note { kind: NoteKind::Once, amount: more, through, told, ..base })
}

/// The month most of the others are like by what's planned (the first of those alike), of those
/// whose income is the usual one.
fn usual(months: &[OutlookMonth]) -> UsualMonth {
    let steady: Vec<&OutlookMonth> = months.iter().filter(|m| !m.notes.iter().any(|n| n.category_id.is_none() && n.kind == NoteKind::Once)).collect();
    let shown = if steady.is_empty() { months.iter().collect() } else { steady };
    let alike = |m: &OutlookMonth| shown.iter().filter(|x| x.planned == m.planned).count();
    // `max_by_key` keeps the last of equals: from the end, that's the first month.
    shown.iter().rev().max_by_key(|m| alike(m))
        .map_or(UsualMonth { planned: 0, income: None, left: None }, |m| UsualMonth { planned: m.planned, income: m.income, left: m.left })
}

#[cfg(test)]
mod tests;
