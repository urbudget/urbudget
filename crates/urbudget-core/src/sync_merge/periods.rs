//! Coverage of one loan due period (`loan-records.md#merge`, item 3), beyond what
//! [`funding::coverage`](super::funding) reviews for one scheduled occurrence.
//!
//! Two devices can each record something that fits a period on its own but not together: a
//! waiver (or an opening credit) on one and a payment on the other, two waivers, or payments
//! through two different schedules for one due date. Merged, the installment would be paid and
//! waived, or paid twice through two plans. That is one reviewed choice per loan and due date,
//! like the other loan coverage conflicts: only the claims new on the losing side go (its new
//! transactions and its new adjustments). Distinct payments that are not through two schedules
//! stay, even beyond the minimum (confirmed partial transfers are permitted), and so does
//! anything that still fits the minimum.
//!
//! A payment's claim is what it credits to the installment's required part in its own side's
//! timeline ([`loan_timeline`](crate::loan_timeline)): an explicit allocation, a linked schedule's
//! whole posting, or an unmarked payment applied by month. Extra principal is no claim.
use super::{fingerprint, Conflict, Cx, Side};
use crate::domain::{Budget, Transaction};
use crate::loan_records::{AdjustmentComponent, AdjustmentKind, LoanRecord, PayoffPlan};
use crate::t;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

/// One side's new claims on one due date.
#[derive(Default)]
struct Claims {
    /// (transaction ID, required credited, schedule it goes through)
    payments: Vec<(String, i64, Option<String>)>,
    /// (adjustment ID, kind, amount)
    adjustments: Vec<(String, AdjustmentKind, i64)>,
}

impl Claims {
    fn is_empty(&self) -> bool {
        self.payments.is_empty() && self.adjustments.is_empty()
    }
    fn total(&self) -> i64 {
        self.payments.iter().map(|p| p.1).chain(self.adjustments.iter().map(|a| a.2)).sum()
    }
    fn schedules(&self) -> HashSet<&str> {
        self.payments.iter().filter_map(|p| p.2.as_deref()).collect()
    }
}

fn touches(t: &Transaction, loan: &str) -> bool {
    t.account_id == loan
        || t.transfer_account_id.as_deref() == Some(loan)
        || t.splits.iter().any(|s| crate::ledger::transfer(s) == Some(loan))
}

/// `loans[]` entries with a payoff plan, as saved: account and minimum.
fn planned_loans(b: &Budget) -> Vec<(String, i64)> {
    b.extra.get("loans").and_then(Value::as_array).into_iter().flatten()
        .filter(|l| l.get("payoffPlan").is_some_and(Value::is_object))
        .filter_map(|l| Some((l.get("accountId")?.as_str()?.to_owned(), l.get("monthlyPayment")?.as_i64()?)))
        .collect()
}

/// The IDs of `loan`'s period adjustments, as saved.
fn adjustment_ids(b: &Budget, loan: &str) -> HashSet<String> {
    b.extra.get("loans").and_then(Value::as_array).into_iter().flatten()
        .filter(|l| l.get("accountId").and_then(Value::as_str) == Some(loan))
        .filter_map(|l| l.get("periodAdjustments")?.as_array())
        .flatten()
        .filter_map(|a| a.get("id")?.as_str().map(str::to_owned))
        .collect()
}

fn installment_adjustments(record: &LoanRecord) -> impl Iterator<Item = &crate::loan_records::Adjustment> {
    record.period_adjustments.iter().filter(|a| a.component == AdjustmentComponent::Installment)
}

fn record(b: &Budget, loan: &str) -> Option<(LoanRecord, PayoffPlan)> {
    let entry = crate::loan_records::loan_for(b, loan)?;
    let plan = entry.plan()?.clone();
    Some((entry.record?, plan))
}

/// The schedule a payment claims `due` through: its allocation's for that due date, else the
/// whole posting's own.
fn schedule_of(t: &Transaction, loan: &str, due: &str) -> Option<String> {
    let allocations = crate::loan_records::header_allocations(t)
        .into_iter()
        .chain(t.splits.iter().flat_map(crate::loan_records::split_allocations));
    for a in allocations {
        if a.loan_account_id == loan && a.due_date.as_deref() == Some(due) {
            if let Some(id) = a.schedule_id {
                return Some(id);
            }
        }
    }
    t.extra.get("scheduleId").and_then(Value::as_str).map(str::to_owned)
}

/// Required credited to each due date, per transaction, in `b`'s own timeline of `loan`.
fn credits(b: &Budget, loan: &str) -> BTreeMap<String, BTreeMap<String, i64>> {
    let mut out: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    let Some((record, plan)) = record(b, loan) else { return out };
    // Far enough for every payment into the loan and every adjustment.
    let horizon = b.transactions.iter().filter(|t| touches(t, loan)).map(|t| t.date.as_str())
        .chain(record.period_adjustments.iter().map(|a| a.due_date.as_str()))
        .chain([plan.first_due_date.as_str()])
        .max()
        .unwrap_or_default()
        .to_owned();
    let Ok(timeline) = crate::loan_timeline::build(b, &record, &plan, &horizon) else { return out };
    for applied in timeline.applied {
        for (due, (required, _)) in applied.installments {
            if required > 0 {
                *out.entry(applied.transaction_id.clone()).or_default().entry(due).or_default() += required;
            }
        }
    }
    out
}

/// Each loan due period both sides claimed beyond its minimum, through a waiver or opening credit
/// or through two schedules: one choice. Runs on the merged budget after occurrence coverage.
pub(super) fn coverage(cx: &mut Cx, base: Option<&Budget>, local: &Budget, remote: &Budget, merged: &mut Budget) {
    // Cheap first: planned loans, read from the raw records. A budget without one costs nothing.
    let planned = planned_loans(merged);
    if planned.is_empty() {
        return;
    }
    // The merge's new transactions on each side, as kept (Cx::added), with the loans they touch.
    let added: Vec<(&Transaction, Side)> = if cx.added.is_empty() {
        vec![]
    } else {
        merged.transactions.iter().filter_map(|t| cx.added.get(t.id.as_str()).map(|s| (t, *s))).collect()
    };
    // Every ID, read only for a loan both sides added to: a race, rarely there.
    let mut sets: Option<[HashSet<&str>; 2]> = None;
    let mut discard: HashSet<String> = HashSet::new();
    let mut dropped: Vec<(String, HashSet<String>)> = vec![];
    for (loan, minimum) in planned {
        let (old_adj, left_adj, right_adj, kept_adj) =
            (base.map(|b| adjustment_ids(b, &loan)).unwrap_or_default(), adjustment_ids(local, &loan), adjustment_ids(remote, &loan), adjustment_ids(merged, &loan));
        let new_adjustment = |id: &str| kept_adj.contains(id) && !old_adj.contains(id) && left_adj.contains(id) != right_adj.contains(id);
        // Both sides must have added something for this loan before any timeline is read.
        let added_on = |side: Side, adj: &HashSet<String>| {
            added.iter().any(|(t, s)| *s == side && touches(t, &loan)) || adj.iter().any(|id| new_adjustment(id))
        };
        if !added_on(Side::Local, &left_adj) || !added_on(Side::Remote, &right_adj) {
            continue;
        }
        fn ids(b: &Budget) -> HashSet<&str> {
            b.transactions.iter().map(|t| t.id.as_str()).collect()
        }
        let [old, kept] = sets.get_or_insert_with(|| [base.map(ids).unwrap_or_default(), ids(merged)]);
        // A transaction only `side` has, and the merge kept.
        let new_on = |side: Side, id: &str| cx.added.get(id) == Some(&side) && kept.contains(id);
        // Due date → (this side's new claims, the other's, what the common base already claims).
        let mut periods: BTreeMap<String, (Claims, Claims, i64)> = BTreeMap::new();
        for (side_budget, side, is_local) in [(local, Side::Local, true), (remote, Side::Remote, false)] {
            let Some((record, _)) = record(side_budget, &loan) else { continue };
            let found = credits(side_budget, &loan);
            let by_id: BTreeMap<&str, &Transaction> = side_budget.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
            for (id, dues) in &found {
                for (due, required) in dues {
                    let entry = periods.entry(due.clone()).or_default();
                    if new_on(side, id) {
                        let schedule = by_id.get(id.as_str()).and_then(|t| schedule_of(t, &loan, due));
                        let claims = if is_local { &mut entry.0 } else { &mut entry.1 };
                        claims.payments.push((id.clone(), *required, schedule));
                    } else if is_local && old.contains(id.as_str()) && kept.contains(id.as_str()) {
                        entry.2 += required;
                    }
                }
            }
            for a in installment_adjustments(&record) {
                let entry = periods.entry(a.due_date.clone()).or_default();
                if new_adjustment(&a.id) {
                    let claims = if is_local { &mut entry.0 } else { &mut entry.1 };
                    claims.adjustments.push((a.id.clone(), a.kind, a.amount));
                } else if is_local && old_adj.contains(&a.id) && kept_adj.contains(&a.id) {
                    entry.2 += a.amount;
                }
            }
        }
        for (due, (here, there, settled)) in periods {
            if here.is_empty() || there.is_empty() || settled + here.total() + there.total() <= minimum {
                continue;
            }
            let adjusted = !here.adjustments.is_empty() || !there.adjustments.is_empty();
            let (mine, theirs) = (here.schedules(), there.schedules());
            let two_schedules = mine.iter().any(|s| theirs.iter().any(|o| o != s));
            if !adjusted && !two_schedules {
                continue;
            }
            let name = cx.names.account(&loan);
            let rows = |claims: &Claims, side: &Budget| {
                let by_id: BTreeMap<&str, &Transaction> = side.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
                let mut entries: Vec<Value> = claims.payments.iter().filter_map(|(id, _, _)| by_id.get(id.as_str())).map(|t| {
                    json!({"payee": t.payee, "date": t.date, "account": cx.names.account(&t.account_id), "amount": t.amount})
                }).collect();
                entries.extend(claims.adjustments.iter().map(|(_, kind, amount)| {
                    let what = match kind {
                        AdjustmentKind::Waiver => t!("Waived installment"),
                        AdjustmentKind::OpeningCredit => t!("Opening credit"),
                    };
                    json!({"payee": what, "date": due, "account": name, "amount": amount})
                }));
                json!({"type": "loanCoverage", "date": due, "entries": entries})
            };
            let key = format!("period/{loan}/{due}");
            let shown = |claims: &Claims| json!([
                claims.payments.iter().map(|p| json!([p.0, p.1, p.2])).collect::<Vec<_>>(),
                claims.adjustments.iter().map(|a| json!([a.0, a.1, a.2])).collect::<Vec<_>>(),
            ]);
            let conflict = Conflict {
                fingerprint: fingerprint(&key, &json!([shown(&here), shown(&there), settled, minimum])),
                key,
                kind: "loan",
                label: name.clone(),
                about: json!({"date": due}),
                field: Some("coverage".into()),
                local: rows(&here, local),
                remote: rows(&there, remote),
            };
            let rejected = if cx.pick(conflict) == Side::Remote { here } else { there };
            discard.extend(rejected.payments.into_iter().map(|p| p.0));
            dropped.push((loan.clone(), rejected.adjustments.into_iter().map(|a| a.0).collect()));
        }
    }
    merged.transactions.retain(|t| !discard.contains(&t.id));
    for (loan, ids) in dropped {
        let entry = merged.extra.get_mut("loans").and_then(Value::as_array_mut).into_iter().flatten()
            .find(|l| l.get("accountId").and_then(Value::as_str) == Some(loan.as_str()));
        if let Some(list) = entry.and_then(|l| l.get_mut("periodAdjustments")).and_then(Value::as_array_mut) {
            list.retain(|a| a.get("id").and_then(Value::as_str).is_none_or(|id| !ids.contains(id)));
        }
    }
}
