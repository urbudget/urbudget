//! What a budget row says beyond its figures, worked out once for every app: its target in words
//! (`CategorySummary::target_line`) and the month's money moves that changed it. The apps fill in
//! the amount and the date in their own formats.
use std::collections::HashMap;

use serde_json::Value;

use crate::domain::{AvailableIndicator, Budget, CategoryStatus, CategorySummary, TargetLine, TargetLineKind};
use crate::i18n::{self, Language};
use crate::t;

/// The row's target in words, from its finished figures: what's still needed this month and by
/// when, an undated balance's rest, what it holds beyond its target, or how a funded target
/// stands. None for overspending (its own words come from `status`) and for a row whose target
/// has nothing to say. `day` is the calculation day: a linked loan's earliest open installment
/// before it is past due.
pub(crate) fn target_line(row: &CategorySummary, day: &str) -> Option<TargetLine> {
    let line = |kind, text: String, amount: Option<i64>, date: Option<&str>| {
        Some(TargetLine { kind, text, amount, date: date.map(str::to_owned) })
    };
    match row.status {
        CategoryStatus::Underfunded => {
            // A snoozed target asks for nothing, so what's needed then is the month's scheduled
            // spending, which has no deadline of the target's.
            let due = row.target_due.as_ref().filter(|_| row.available_indicator != AvailableIndicator::Scheduled);
            let more = row.available > 0 || row.target_funding_funded > 0;
            let amount = Some(row.still_needed);
            let Some(due) = due else {
                let text = if more { t!("{amount} more needed this month", amount = "{amount}") } else { t!("{amount} needed this month", amount = "{amount}") };
                return line(TargetLineKind::Needed, text, amount, None);
            };
            // A loan's linked target is due at its earliest unpaid installment, a missed one too:
            // once that day has gone by, it's past due rather than a deadline ahead.
            if row.effective_target.as_ref().is_some_and(|e| e.overdue) && due.date.as_str() < day {
                let text = if more {
                    t!("{amount} more needed, past due since {date}", amount = "{amount}", date = "{date}")
                } else {
                    t!("{amount} needed, past due since {date}", amount = "{amount}", date = "{date}")
                };
                return line(TargetLineKind::Needed, text, amount, Some(&due.date));
            }
            if due.monthly {
                let day = ordinal(due.date.get(8..10).and_then(|d| d.parse().ok()).unwrap_or(1));
                let text = if more { t!("{amount} more needed by the {day}", amount = "{amount}", day) } else { t!("{amount} needed by the {day}", amount = "{amount}", day) };
                return line(TargetLineKind::Needed, text, amount, None);
            }
            let text = if more { t!("{amount} more needed by {date}", amount = "{amount}", date = "{date}") } else { t!("{amount} needed by {date}", amount = "{amount}", date = "{date}") };
            return line(TargetLineKind::Needed, text, amount, Some(&due.date));
        }
        CategoryStatus::Negative | CategoryStatus::Credit => return None,
        CategoryStatus::Positive | CategoryStatus::Zero => {}
    }
    if row.eventually > 0 {
        let text = if row.available > 0 { t!("{amount} more needed eventually", amount = "{amount}") } else { t!("{amount} needed eventually", amount = "{amount}") };
        return line(TargetLineKind::Eventually, text, Some(row.eventually), None);
    }
    if !row.has_target {
        return None;
    }
    // What Reduce overfunding would return, said even while the target is snoozed, so the row and
    // the Overfunded view always agree (Request 69).
    if row.removable_surplus > 0 {
        return line(TargetLineKind::MoreThanNeeded, t!("{amount} more than needed", amount = "{amount}"), Some(row.removable_surplus), None);
    }
    if row.snoozed {
        return None;
    }
    let progress = row.target_progress?;
    if progress < 100 {
        line(TargetLineKind::OnTrack, t!("On track"), None, None)
    } else if row.available > 0 {
        line(TargetLineKind::Funded, t!("Funded"), None, None)
    } else if row.activity < 0 {
        line(TargetLineKind::FullySpent, t!("Fully spent"), None, None)
    } else {
        None
    }
}

/// A day of the month in "needed by the {day}": "31st" in English, the number alone elsewhere.
fn ordinal(day: u32) -> String {
    if i18n::language() != Language::English {
        return day.to_string();
    }
    let suffix = match (day % 100, day % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

/// For each month and category, how many of the month's money moves changed its Assigned, and
/// whether one of them moved money between it and another category (a move between two, or a merge).
pub(crate) fn moves_by_month(b: &Budget) -> HashMap<String, HashMap<String, (u32, bool)>> {
    let mut stats: HashMap<String, HashMap<String, (u32, bool)>> = HashMap::new();
    let moves = b.extra.get("moneyMoves").and_then(Value::as_array).into_iter().flatten();
    for m in moves {
        let Some(month) = m["month"].as_str() else { continue };
        let changes = m["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
        let between = m["kind"] == "merge" || (m["kind"] == "move" && changes.len() > 1);
        for change in changes.iter().filter(|c| c["amount"].as_i64().is_some_and(|n| n != 0)) {
            let Some(id) = change["categoryId"].as_str() else { continue };
            let entry = stats.entry(month.to_owned()).or_default().entry(id.to_owned()).or_default();
            entry.0 += 1;
            entry.1 |= between;
        }
    }
    stats
}

#[cfg(test)]
mod tests;
