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
use std::collections::{BTreeMap, HashMap, HashSet};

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

fn pays_loan(p: &Transaction, loan: &str) -> bool {
    p.transfer_account_id.as_deref().is_some_and(|peer|
        (p.account_id == loan && p.amount > 0) || (peer == loan && p.amount < 0))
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

/// Reject only the new claim. An existing bank transaction goes back to its
/// original payment details, never into the list of deleted transactions.
#[derive(Default)]
struct ClaimsToUndo {
    payments: Vec<String>,
    adjustments: Vec<(String, String)>,
}

pub(super) struct Decision {
    conflict: Conflict,
    sides: [ClaimsToUndo; 2],
}

impl Decision {
    pub(super) fn payments(conflict: Conflict, local: Vec<String>, remote: Vec<String>) -> Self {
        Self { conflict, sides: [local, remote].map(|payments| ClaimsToUndo { payments, ..Default::default() }) }
    }
}

/// Only payment evidence matters here. Independent memo, payee and status edits
/// do not make an old payment a new claim.
fn same_claim(a: &Transaction, b: &Transaction) -> bool {
    a.amount == b.amount && a.account_id == b.account_id && a.date == b.date &&
        a.transfer_account_id == b.transfer_account_id &&
        ["loanAllocations", "scheduleId", "scheduledDate"].iter().all(|k| a.extra.get(*k) == b.extra.get(*k)) &&
        a.splits.len() == b.splits.len() && a.splits.iter().zip(&b.splits).all(|(x, y)|
            x.amount == y.amount && crate::ledger::transfer(x) == crate::ledger::transfer(y) &&
            x.extra.get("loanAllocations") == y.extra.get("loanAllocations"))
}

fn index(b: &Budget) -> HashMap<&str, &Transaction> {
    b.transactions.iter().map(|t| (t.id.as_str(), t)).collect()
}

fn note_edits(cx: &mut Cx, old: &HashMap<&str, &Transaction>, local: &Budget, remote: &Budget, merged: &Budget) {
    if old.is_empty() { return }
    let mut sides = None;
    for t in &merged.transactions {
        let id = t.id.as_str();
        let Some(original) = old.get(id) else { continue };
        if same_claim(t, original) { continue }
        let (left, right) = sides.get_or_insert_with(|| (index(local), index(remote)));
        // A kept edit still contributes its claim when the other side deleted the row.
        match (left.get(id).is_some_and(|l| same_claim(t, l)), right.get(id).is_some_and(|r| same_claim(t, r))) {
            (true, false) => { cx.added.insert(t.id.clone(), Side::Local); }
            (false, true) => { cx.added.insert(t.id.clone(), Side::Remote); }
            _ => {}
        }
    }
}

/// Each loan due period both sides claimed beyond its minimum, through a waiver or opening credit
/// or through two schedules: one choice. Runs on the merged budget after occurrence coverage.
pub(super) fn coverage(cx: &mut Cx, base: Option<&Budget>, local: &Budget, remote: &Budget, merged: &mut Budget) {
    let planned = planned_loans(merged);
    if planned.is_empty() && !merged.transactions.iter().any(|t| t.extra.contains_key("scheduleId")
        || t.extra.contains_key("loanAllocations") || t.splits.iter().any(|s| s.extra.contains_key("loanAllocations"))) {
        return;
    }
    let old = base.map(index).unwrap_or_default();
    note_edits(cx, &old, local, remote, merged);
    let mut decisions = Vec::new();
    super::funding::coverage(cx, merged, &mut decisions);

    // The merge's new transactions on each side, as kept (Cx::added), with the loans they touch.
    let added: Vec<(&Transaction, Side)> = if cx.added.is_empty() {
        vec![]
    } else {
        merged.transactions.iter().filter_map(|t| cx.added.get(t.id.as_str()).map(|s| (t, *s))).collect()
    };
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
        let prior = base.map(|b| credits(b, &loan)).unwrap_or_default();
        let kept: HashSet<_> = merged.transactions.iter().map(|t| t.id.as_str()).collect();
        // Due date → (this side's new claims, the other's, what the common base already claims).
        let mut periods: BTreeMap<String, (Claims, Claims, i64)> = BTreeMap::new();
        // Count unchanged credits from the common ancestor, once in either merge direction.
        for (id, dues) in &prior {
            if kept.contains(id.as_str()) && !cx.added.contains_key(id) {
                for (due, amount) in dues { periods.entry(due.clone()).or_default().2 += amount; }
            }
        }
        for (side_budget, side, is_local) in [(local, Side::Local, true), (remote, Side::Remote, false)] {
            let Some((record, _)) = record(side_budget, &loan) else { continue };
            let found = credits(side_budget, &loan);
            let by_id: BTreeMap<&str, &Transaction> = side_budget.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
            for (id, dues) in &found {
                for (due, required) in dues {
                    let entry = periods.entry(due.clone()).or_default();
                    if cx.added.get(id) == Some(&side) {
                        let schedule = by_id.get(id.as_str()).and_then(|t| schedule_of(t, &loan, due));
                        let claims = if is_local { &mut entry.0 } else { &mut entry.1 };
                        claims.payments.push((id.clone(), *required, schedule));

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
            decisions.push(Decision { conflict, sides: [here, there].map(|claims| ClaimsToUndo {
                payments: claims.payments.into_iter().map(|p| p.0).collect(),
                adjustments: claims.adjustments.into_iter().map(|a| (loan.clone(), a.0)).collect(),
            }) });
        }
    }
    resolve(cx, decisions, &old, [local, remote], merged);
}

/// A single bank transfer may cover several periods or schedules. All reviews
/// sharing that transfer form one choice, with all affected dates fingerprinted.
fn resolve(cx: &mut Cx, decisions: Vec<Decision>, old: &HashMap<&str, &Transaction>, sides: [&Budget; 2], merged: &mut Budget) {
    if decisions.is_empty() { return }
    let mut parent: Vec<usize> = (0..decisions.len()).collect();
    fn root(parent: &mut [usize], mut n: usize) -> usize {
        while parent[n] != n {
            parent[n] = parent[parent[n]];
            n = parent[n];
        }
        n
    }
    let mut seen = HashMap::new();
    for (n, decision) in decisions.iter().enumerate() {
        for id in decision.sides.iter().flat_map(|c| &c.payments) {
            if let Some(other) = seen.insert(id, n) {
                let a = root(&mut parent, other);
                let b = root(&mut parent, n);
                parent[b] = a;
            }
        }
    }
    let mut groups = BTreeMap::<usize, Vec<&Decision>>::new();
    for (n, d) in decisions.iter().enumerate() {
        groups.entry(root(&mut parent, n)).or_default().push(d);
    }
    let mut rejected = HashSet::new();
    let mut dropped = HashMap::<&str, HashSet<&str>>::new();
    for group in groups.values() {
        let mut conflict = group[0].conflict.clone();
        if group.len() > 1 {
            let mut keys = vec![];
            let mut shown = [HashSet::new(), HashSet::new()];
            let mut rows = [vec![], vec![]];
            for d in group {
                keys.push(&d.conflict.fingerprint);
                for (side, display) in [&d.conflict.local, &d.conflict.remote].into_iter().enumerate() {
                    for (n, row) in display["entries"].as_array().into_iter().flatten().enumerate() {
                        if d.sides[side].payments.get(n).is_none_or(|id| shown[side].insert(id)) {
                            rows[side].push(row.clone());
                        }
                    }
                }
            }
            conflict.local["entries"] = json!(rows[0]);
            conflict.remote["entries"] = json!(rows[1]);
            conflict.fingerprint = fingerprint(&conflict.key, &json!(keys));
        }
        let loser = usize::from(cx.pick(conflict) == Side::Local);
        for d in group {
            rejected.extend(d.sides[loser].payments.iter().cloned());
            for (loan, id) in &d.sides[loser].adjustments {
                dropped.entry(loan).or_default().insert(id);
            }
        }
    }
    // Identify generated charges belonging to rejected transfers before removing them.
    let mut affected = HashSet::new();
    let mut legacy = HashSet::new();
    // Read each payment in its original timeline. A waiver already present in the
    // tentative merge could otherwise hide the very credit whose charge must go.
    for side in sides {
        for (loan, _) in planned_loans(side) {
            if !side.transactions.iter().any(|t| rejected.contains(&t.id) && touches(t, &loan)) { continue }
            let Some((record, plan)) = record(side, &loan) else { continue };
            let horizon = side.transactions.iter().filter(|t| touches(t, &loan)).map(|t| t.date.as_str())
                .chain(record.period_adjustments.iter().map(|a| a.due_date.as_str()))
                .chain([plan.first_due_date.as_str()]).max().unwrap_or_default();
            // An early payment before the plan began can also trigger calendar-month
            // interest. Track only the generated charge accompanying that transfer.
            for p in crate::ledger::transactions(side).into_iter().filter(|p| rejected.contains(crate::ledger::saved_id(p))) {
                if let Some(month) = p.date.get(..7).filter(|_| pays_loan(&p, &loan)) {
                    legacy.insert((loan.clone(), month.to_owned()));
                }
            }
            if let Ok(t) = crate::loan_timeline::build(side, &record, &plan, horizon) {
                for i in t.installments {
                    if i.first_credit.as_ref().is_some_and(|id| rejected.contains(id)) {
                        affected.insert((loan.clone(), i.due_date));
                    }
                }
            }
        }
    }
    merged.transactions.retain_mut(|t| {
        if !rejected.contains(&t.id) { return true }
        let Some(base) = old.get(t.id.as_str()) else { return false };
        // Keep unrelated edits, e.g. a note added on the other device.
        t.account_id.clone_from(&base.account_id);
        t.transfer_account_id.clone_from(&base.transfer_account_id);
        t.transfer_status = base.transfer_status;
        t.date.clone_from(&base.date);
        t.amount = base.amount;
        t.splits.clone_from(&base.splits);
        for key in ["loanAllocations", "loanCharge", "loanInterest", "scheduleId", "scheduledDate"] {
            if let Some(v) = base.extra.get(key) { t.extra.insert(key.into(), v.clone()); }
            else { t.extra.remove(key); }
        }
        true
    });
    for (loan, ids) in dropped {
        let entry = merged.extra.get_mut("loans").and_then(Value::as_array_mut).into_iter().flatten()
            .find(|l| l.get("accountId").and_then(Value::as_str) == Some(loan));
        if let Some(list) = entry.and_then(|l| l.get_mut("periodAdjustments")).and_then(Value::as_array_mut) {
            list.retain(|a| a.get("id").and_then(Value::as_str).is_none_or(|id| !ids.contains(id)));
        }
    }
    if !legacy.is_empty() {
        // Keep the charge if a restored or unrelated payment still needs it.
        for p in crate::ledger::transactions(merged) {
            if let Some(peer) = p.transfer_account_id.as_ref() {
                let loan = if p.amount > 0 { &p.account_id } else { peer };
                if let Some(month) = p.date.get(..7).filter(|_| pays_loan(&p, loan)) {
                    legacy.remove(&(loan.clone(), month.to_owned()));
                }
            }
        }
        merged.transactions.retain(|t| old.contains_key(t.id.as_str())
            || t.extra.get("loanInterest") != Some(&Value::Bool(true))
            || crate::loan_charges::ynab_interest(t)
            || crate::loan_charges::legacy_month(t).is_none_or(|m| !legacy.contains(&(t.account_id.clone(), m.to_owned()))));
    }
    if !affected.is_empty() {
        let horizon = merged.transactions.iter().map(|t| t.date.as_str())
            .chain(affected.iter().map(|(_, due)| due.as_str())).max().unwrap_or_default();
        let mut orphaned = HashSet::new();
        for loan in affected.iter().map(|(loan, _)| loan).collect::<HashSet<_>>() {
            if let Ok(t) = crate::loan_timeline::for_loan(merged, loan, horizon) {
                for i in t.installments {
                    if i.first_credit.is_none() && affected.contains(&(loan.clone(), i.due_date.clone())) {
                        orphaned.insert((loan.clone(), i.due_date));
                    }
                }
            }
        }
        merged.transactions.retain(|t| old.contains_key(t.id.as_str()) ||
            crate::loan_records::header_charge(t).is_none_or(|c| c.source != crate::loan_records::ChargeSource::Generated ||
                !orphaned.contains(&(c.loan_account_id, c.due_date))));
    }
}
