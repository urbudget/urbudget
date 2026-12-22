//! Final financial checks. Apply the same account postings and funding rules at
//! command, local save and merge boundaries. Only the merge has two approvals to
//! compare. A local edit can intentionally change history or accept a shortfall.
use crate::{
    domain::{self, Budget},
    loan_records,
};
#[cfg(any(test, feature = "test-support"))]
use crate::engine;
#[cfg(any(test, feature = "test-support"))]
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
#[cfg(any(test, feature = "test-support"))]
use std::collections::BTreeMap;
#[cfg(any(test, feature = "test-support"))]
use {crate::t, std::collections::{BTreeSet, HashSet}};

pub(crate) fn operation_id(value: &Value) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(value).expect("JSON value"))
    )
}

/// The checks every local write ends with: the budget is valid and, when the caller knows the
/// loans before the edit, the edit keeps their records consistent.
pub(crate) fn local(b: &Budget, loans: Option<&loan_records::Baseline>) -> Result<(), String> {
    domain::validate(b)?;
    if let Some(loans) = loans {
        loans.check(b)?;
    }
    Ok(())
}

pub(crate) fn edit(before: &Budget, after: &Budget) -> Result<(), String> {
    local(after, Some(&loan_records::Baseline::of(before)))
}

/// A whole selected version already embodies one device's explicit decisions.
/// In a combination check both versions, including unchanged legacy markers.
/// The caller must finish all conflict-driven edits before entering here.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn merged(
    base: Option<&Budget>,
    sides: [&Budget; 2],
    after: &Budget,
) -> Result<(), String> {
    domain::validate(after)?;
    loan_records::validate_merge(sides, after)?;
    if sides.iter().any(|&s| base == Some(s)) {
        return Ok(());
    }
    // A pre-existing inert link is legitimate. A newly linked repayment
    // cannot silently become free income because another device deleted
    // the underlying purchase while this device was offline.
    let prior = base.map(crate::reimburse::marks).unwrap_or_default();
    let active = crate::reimburse::marks(after);
    // A competing explicit classification of an existing deposit can
    // supersede a new link. Only surviving links can become inert.
    let present: HashSet<_> = after.transactions.iter()
        .filter(|t| t.splits.iter().any(|s| crate::reimburse::link(s).is_some()))
        .map(|t| t.id.as_str()).collect();
    for original in sides {
        if crate::reimburse::marks(original)
            .reimbursement
            .iter()
            .any(|id| {
                !prior.reimbursement.contains(id)
                    && present.contains(id)
                    && !active.reimbursement.contains(id)
            })
        {
            return Err(t!("That isn't a reimbursement for this transaction."));
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
fn moves(b: &Budget) -> impl Iterator<Item = &Value> {
    b.extra
        .get("moneyMoves")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

#[cfg(any(test, feature = "test-support"))]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssignmentApproval {
    version: u64,
    limit_to_available: bool,
    as_of_month: String,
}

#[cfg(any(test, feature = "test-support"))]
fn references(base: Option<&Budget>, combined: &Budget) -> BTreeSet<String> {
    // A confirmation made just before month rollover still protects the month
    // approved on that device. Legacy and manual plans get the same cash check.
    let known: HashSet<_> = base
        .into_iter()
        .flat_map(moves)
        .filter_map(|r| r["operationId"].as_str())
        .collect();
    let mut months = BTreeSet::from([engine::calculation_month(combined)]);
    for row in moves(combined) {
        if row["operationId"]
            .as_str()
            .is_some_and(|id| known.contains(id))
        {
            continue;
        }
        // Legacy or unrecognized receipts remain opaque. They still get the current cash check.
        let Ok(approval) = AssignmentApproval::deserialize(&row["approval"]) else {
            continue;
        };
        if approval.version == 1
            && approval.limit_to_available
            && domain::valid_month(&approval.as_of_month)
        {
            months.insert(approval.as_of_month);
        }
    }
    months
}

// At every commitment date use the signed balance, including a shortage
// hidden by the display's zero floor. Carry balances across missing months.
#[cfg(any(test, feature = "test-support"))]
fn balances<'a>(b: &'a Budget, month: &'a str) -> Result<BTreeMap<&'a str, i64>, String> {
    let s = engine::calculate_at(b, month, month)?;
    let current = s.future_ready_to_assign + s.future_assigned;
    let mut out = engine::future_assignments(b, month);
    for assigned in out.values_mut() {
        *assigned = current - *assigned;
    }
    out.insert(month, current);
    Ok(out)
}

/// A passive projection of the saved plan. A recipient can skip both
/// intermediate versions or hydrate this snapshot for the very first time.
/// Use current cash (including future commitments) so correcting the budget
/// removes the note without a dismissal or another sync write.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn limited_shortfalls(b: &Budget) -> Result<Vec<String>, String> {
    let mut first = None;
    for row in moves(b) {
        let Some(id) = row["operationId"].as_str().filter(|id| !id.is_empty()) else { continue };
        let Ok(a) = AssignmentApproval::deserialize(&row["approval"]) else { continue };
        if a.version != 1 || !a.limit_to_available || !domain::valid_month(&a.as_of_month) {
            continue;
        }
        if *first.get_or_insert(id) == id {
            continue;
        }
        let month = engine::calculation_month(b);
        let mut previous = 0;
        let mut months = Vec::new();
        for (date, cash) in balances(b, &month)? {
            if cash < previous {
                months.push(date.to_owned());
            }
            previous = cash.min(0);
        }
        return Ok(months);
    }
    Ok(vec![])
}

/// Each new or worsened deficit that requires an explicit decision. Repeated
/// months with the same running deficit need only one acknowledgement.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn new_shortfalls(
    base: Option<&Budget>,
    [left, right]: [&Budget; 2],
    after: &Budget,
) -> Result<BTreeMap<String, i64>, String> {
    let mut gaps = BTreeMap::<String, i64>::new();
    // When the writer of the first approval later downloads the combined version,
    // one input already equals the output. Check only newly received cash-limited
    // approvals against this device's earlier plan. Ordinary downloads stay quiet.
    let peer = if base == Some(left) && right == after { Some(left) }
        else if base == Some(right) && left == after { Some(right) }
        else { None };
    if let Some(prior) = peer {
        let old: HashSet<_> = moves(prior).filter_map(|m|m["operationId"].as_str()).collect();
        let limited = |m: &Value| m["approval"]["version"] == 1 && m["approval"]["limitToAvailable"] == true;
        if !moves(prior).any(limited) || !moves(after).any(|m| limited(m) &&
            m["operationId"].as_str().is_some_and(|id| !old.contains(id))) {
            return Ok(gaps);
        }
    } else if base == Some(left) || base == Some(right) || left == after || right == after {
        return Ok(gaps);
    }
    for reference in references(base, after) {
        let combined = balances(after, &reference)?;
        if combined.values().all(|n| *n >= 0) {
            continue;
        }
        let prior = balances(peer.unwrap_or(left), &reference)?;
        let other = if peer.is_some() { prior.clone() } else { balances(right, &reference)? };
        let plans = [prior, other, combined];
        let dates: BTreeSet<_> = plans.iter().flat_map(|v| v.keys().copied()).collect();
        let mut previous = 0;
        for month in dates {
            let [l, r, both] = plans
                .each_ref()
                .map(|v| *v.range(..=month).next_back().expect("initial balance").1);
            let deficit = if both < l.min(r).min(0) { -both } else { 0 };
            if deficit > previous {
                let gap = gaps.entry(month.into()).or_default();
                *gap = (*gap).max(deficit);
            }
            previous = deficit;
        }
    }
    Ok(gaps)
}
