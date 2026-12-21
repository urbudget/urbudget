//! Loan merge units that span records (`loan-records.md#merge`, plan section 5.5).
//!
//! - **Funding membership.** A category's `LOAN` goal and target, and every loan whose payoff plan
//!   funds from it on any side, are one decision. Categories a loan moved between are one
//!   connected decision, so two answers can never claim the same link. When both sides changed
//!   it differently the person chooses `local` or `cloud` once, before any record merges: the
//!   other side's link fields go back to the base (a loan new there keeps its terms with funding
//!   off), so the per-record merge then takes the chosen side's exact set. Never a union.
//! - **Coverage.** Two devices each recording one scheduled occurrence in full (a bank match of
//!   all of it against the automatic entry, or two entries each taking it whole) are one reviewed
//!   choice: the same money twice. Only entries new on the losing side are discarded. A part
//!   payment raced against a full posting, and distinct partial payments, are real payments: all
//!   stay without a question, even beyond the occurrence (X13), and the loan's repair list shows
//!   the competing coverage. Never deduplicated merely by period.
//! - **Charges.** The period charge both devices generated when each credited the period first
//!   is one charge (its ID is the loan's, due date's and component's), dated by the earlier
//!   payment, on every device alike.
use super::{fingerprint, present, Conflict, Cx, Side};
use crate::domain::Budget;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Whether a transaction, as stored, carries loan evidence on itself or a line.
pub(super) fn loan_evidence(t: &Map<String, Value>) -> bool {
    let has = |m: &Map<String, Value>| {
        ["loanAllocations", "loanCharge"].iter().any(|k| m.get(*k).is_some_and(|v| !v.is_null()))
    };
    has(t)
        || t.get("loanInterest") == Some(&Value::Bool(true))
        || t.get("splits").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).any(has)
}

fn loans(b: &Budget) -> impl Iterator<Item = &Map<String, Value>> {
    b.extra.get("loans").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}
fn account(loan: &Map<String, Value>) -> Option<&str> {
    loan.get("accountId").and_then(Value::as_str)
}
/// The category a loan's plan funds from, when it does.
fn funded_from(loan: &Map<String, Value>) -> Option<&str> {
    let plan = loan.get("payoffPlan")?;
    (plan.get("fundFromCategory") == Some(&Value::Bool(true))).then(|| loan.get("categoryId").and_then(Value::as_str))?
}
/// A category's `LOAN` goal members.
fn goal_members(c: &crate::domain::Category) -> Option<Vec<&str>> {
    let goal = c.extra.get("goal").filter(|g| g["goal_type"] == crate::loan_records::keys::GOAL_TYPE_LOAN)?;
    Some(goal.get("loanAccountIds").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect())
}

/// One side's facts for a connected set of categories and loans: what the choice is between.
fn facts(b: &Budget, categories: &BTreeSet<String>, loan_ids: &BTreeSet<String>) -> Value {
    let cats: Map<String, Value> = categories
        .iter()
        .map(|id| {
            let c = b.categories.iter().find(|c| &c.id == id);
            (id.clone(), c.map_or(Value::Null, |c| json!({"goal": c.extra.get("goal"), "target": c.target})))
        })
        .collect();
    let links: Map<String, Value> = loan_ids
        .iter()
        .map(|id| {
            let loan = loans(b).find(|l| account(l) == Some(id));
            (
                id.clone(),
                loan.map_or(Value::Null, |l| {
                    json!({"categoryId": l.get("categoryId"), "funded": funded_from(l).is_some(), "planned": l.get("payoffPlan").is_some_and(|p| !p.is_null())})
                }),
            )
        })
        .collect();
    json!({"categories": cats, "loans": links})
}

/// The categories and loans that form one funding decision, from every side's links and goals.
fn components(sides: &[&Budget]) -> Vec<(BTreeSet<String>, BTreeSet<String>)> {
    // Nodes: "c:<category>" and "l:<loan>"; edges from funding links and goal members.
    let mut edges: Vec<(String, String)> = vec![];
    for b in sides {
        for l in loans(b) {
            if let (Some(id), Some(c)) = (account(l), funded_from(l)) {
                edges.push((format!("c:{c}"), format!("l:{id}")));
            }
        }
        for c in &b.categories {
            for m in goal_members(c).unwrap_or_default() {
                edges.push((format!("c:{}", c.id), format!("l:{m}")));
            }
            if goal_members(c).is_some() {
                edges.push((format!("c:{}", c.id), format!("c:{}", c.id)));
            }
        }
    }
    let mut parent: BTreeMap<String, String> = BTreeMap::new();
    fn find(parent: &mut BTreeMap<String, String>, x: &str) -> String {
        let p = parent.entry(x.to_owned()).or_insert_with(|| x.to_owned()).clone();
        if p == x {
            return p;
        }
        let root = find(parent, &p);
        parent.insert(x.to_owned(), root.clone());
        root
    }
    for (a, b) in &edges {
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        if ra != rb {
            let (keep, merged) = if ra < rb { (ra, rb) } else { (rb, ra) };
            parent.insert(merged, keep);
        }
    }
    let nodes: Vec<String> = parent.keys().cloned().collect();
    let mut groups: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for n in nodes {
        let root = find(&mut parent, &n);
        let entry = groups.entry(root).or_default();
        if let Some(c) = n.strip_prefix("c:") {
            entry.0.insert(c.to_owned());
        } else if let Some(l) = n.strip_prefix("l:") {
            entry.1.insert(l.to_owned());
        }
    }
    groups.into_values().filter(|(c, _)| !c.is_empty()).collect()
}

/// How one side reads a funding decision: each category with the loans it funds.
fn shown(cx: &Cx, b: &Budget, side: Side, categories: &BTreeSet<String>) -> Value {
    let rows: Vec<Value> = categories
        .iter()
        .filter_map(|id| b.categories.iter().find(|c| &c.id == id))
        .map(|c| {
            let mut members: Vec<&str> = goal_members(c).unwrap_or_default();
            if members.is_empty() {
                members = loans(b).filter(|l| funded_from(l) == Some(c.id.as_str())).filter_map(account).collect();
            }
            json!({
                "name": cx.names.path(side, &c.id, None),
                "loans": members.iter().map(|id| cx.names.account(id)).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"type": "loanFunding", "categories": rows})
}

/// Puts `losing`'s facts for one decision back to `base` (or, without one, to `chosen`'s), so the
/// record merge takes the chosen side's exact membership.
fn align(losing: &mut Budget, base: Option<&Budget>, chosen: &Budget, categories: &BTreeSet<String>, loan_ids: &BTreeSet<String>) {
    let reference = base.unwrap_or(chosen);
    for id in categories {
        let Some(c) = losing.categories.iter_mut().find(|c| &c.id == id) else { continue };
        match reference.categories.iter().find(|r| &r.id == id) {
            Some(r) => {
                // The target is one unit with its changes from later months (target_changes.rs).
                for key in ["goal", crate::target_changes::KEY] {
                    match r.extra.get(key) {
                        Some(value) => c.extra.insert(key.into(), value.clone()),
                        None => c.extra.remove(key),
                    };
                }
                c.target = r.target;
            }
            // Only the losing side has this category: it keeps no funding goal.
            None => {
                if goal_members(c).is_some() {
                    c.extra.remove("goal");
                }
            }
        }
    }
    let Some(list) = losing.extra.get_mut("loans").and_then(Value::as_array_mut) else { return };
    for loan in list.iter_mut().filter_map(Value::as_object_mut) {
        let Some(id) = account(loan).map(str::to_owned).filter(|id| loan_ids.contains(id)) else { continue };
        let was = loans(reference).find(|l| account(l) == Some(id.as_str()));
        match was {
            Some(was) => {
                match was.get("categoryId") {
                    Some(c) => loan.insert("categoryId".into(), c.clone()),
                    None => loan.remove("categoryId"),
                };
                let funded = funded_from(was).is_some();
                if let Some(plan) = loan.get_mut("payoffPlan").and_then(Value::as_object_mut) {
                    plan.insert("fundFromCategory".into(), Value::Bool(funded));
                }
            }
            // A loan new on the losing side keeps its terms with funding off.
            None => {
                if let Some(plan) = loan.get_mut("payoffPlan").and_then(Value::as_object_mut) {
                    plan.insert("fundFromCategory".into(), Value::Bool(false));
                }
            }
        }
    }
}

/// Resolves every funding decision both sides changed differently, before records merge.
/// Returns the two versions to merge, with each losing side's links aligned.
pub(super) fn membership(cx: &mut Cx, base: Option<&Budget>, local: &Budget, remote: &Budget) -> Option<(Budget, Budget)> {
    let sides: Vec<&Budget> = [base, Some(local), Some(remote)].into_iter().flatten().collect();
    let mut adjusted: Option<(Budget, Budget)> = None;
    for (categories, loan_ids) in components(&sides) {
        let (bf, lf, rf) = (base.map(|b| facts(b, &categories, &loan_ids)), facts(local, &categories, &loan_ids), facts(remote, &categories, &loan_ids));
        if super::three(bf.as_ref(), Some(&lf), Some(&rf)).is_some() {
            continue;
        }
        let key = format!("funding/{}", categories.iter().cloned().collect::<Vec<_>>().join("+"));
        let names: Vec<String> = categories.iter().map(|id| cx.names.category(id)).collect();
        let conflict = Conflict {
            fingerprint: fingerprint(&key, &json!([present(bf.as_ref()), lf, rf])),
            key,
            kind: "loan",
            label: names.join(", "),
            about: json!({"categories": names}),
            field: Some("funding".into()),
            local: shown(cx, local, Side::Local, &categories),
            remote: shown(cx, remote, Side::Remote, &categories),
        };
        let side = cx.pick(conflict);
        let (l, r) = adjusted.get_or_insert_with(|| (local.clone(), remote.clone()));
        if side == Side::Remote {
            align(l, base, remote, &categories, &loan_ids);
        } else {
            align(r, base, local, &categories, &loan_ids);
        }
    }
    adjusted
}

/// What a transaction claims of scheduled occurrences: `(scheduleId, date) → amount`, `None` for
/// the whole occurrence (an entered one).
fn claims(t: &crate::domain::Transaction) -> BTreeMap<(String, String), Option<i64>> {
    let mut out = BTreeMap::new();
    let text = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_str).map(str::to_owned);
    let header = |k: &str| t.extra.get(k).and_then(Value::as_str).map(str::to_owned);
    if let (Some(s), Some(d)) = (header("scheduleId"), header("scheduledDate")) {
        out.insert((s, d), None);
    }
    let mut add = |allocations: Option<&Value>| {
        for a in allocations.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
            if let (Some(s), Some(d), Some(n)) = (text(a, "scheduleId"), text(a, "scheduledDate"), a.get("scheduledAmount").and_then(Value::as_i64)) {
                let slot: &mut Option<i64> = out.entry((s, d)).or_insert(Some(0));
                if let Some(total) = slot {
                    *total = total.saturating_add(n);
                }
            }
        }
    };
    add(t.extra.get("loanAllocations"));
    for s in &t.splits {
        add(s.extra.get("loanAllocations"));
    }
    out
}

/// Two sides' new entries claiming one scheduled occurrence beyond its amount: one choice.
pub(super) fn coverage(cx: &mut Cx, merged: &mut Budget) {
    // Only entries new on one side can claim an occurrence twice, so both sides must have added one.
    if !cx.added.values().any(|s| *s == Side::Local) || !cx.added.values().any(|s| *s == Side::Remote) {
        return;
    }
    let mut by_occurrence: BTreeMap<(String, String), Vec<(usize, Option<i64>)>> = BTreeMap::new();
    for (i, t) in merged.transactions.iter().enumerate() {
        if !cx.added.contains_key(t.id.as_str()) {
            continue;
        }
        for (occurrence, amount) in claims(t) {
            by_occurrence.entry(occurrence).or_default().push((i, amount));
        }
    }
    let schedules = crate::schedules::read(merged).unwrap_or_default();
    let mut discard: HashSet<String> = HashSet::new();
    for ((schedule, date), claimants) in by_occurrence {
        let (here, there): (Vec<&(usize, Option<i64>)>, Vec<&(usize, Option<i64>)>) = claimants.iter().partition(|(i, _)| cx.added.get(merged.transactions[*i].id.as_str()) == Some(&Side::Local));
        if here.is_empty() || there.is_empty() {
            continue;
        }
        // Each side recorded the whole occurrence: a posting of it, or an allocation of all of it.
        let capacity = schedules.iter().find(|s| s.id == schedule).map(|s| s.transaction.amount.abs());
        let full = |claim: &&(usize, Option<i64>)| claim.1.is_none_or(|amount| capacity.is_some_and(|cap| amount >= cap));
        if !here.iter().any(full) || !there.iter().any(full) {
            continue;
        }
        let rows = |side: &[&(usize, Option<i64>)]| {
            let entries: Vec<Value> = side
                .iter()
                .map(|(i, _)| {
                    let t = &merged.transactions[*i];
                    json!({"payee": t.payee, "date": t.date, "account": cx.names.account(&t.account_id), "amount": t.amount})
                })
                .collect();
            json!({"type": "loanCoverage", "date": date, "entries": entries})
        };
        let key = format!("coverage/{schedule}/{date}");
        let label = schedules
            .iter()
            .find(|s| s.id == schedule)
            .map(|s| s.transaction.payee.clone())
            .unwrap_or_else(|| merged.transactions[here[0].0].payee.clone());
        let conflict = Conflict {
            fingerprint: fingerprint(&key, &json!([
                here.iter().map(|(i, _)| &merged.transactions[*i]).collect::<Vec<_>>(),
                there.iter().map(|(i, _)| &merged.transactions[*i]).collect::<Vec<_>>()
            ])),
            key,
            kind: "loan",
            label,
            about: json!({"date": date}),
            field: Some("coverage".into()),
            local: rows(&here),
            remote: rows(&there),
        };
        let rejected = if cx.pick(conflict) == Side::Remote { here } else { there };
        discard.extend(rejected.iter().map(|(i, _)| merged.transactions[*i].id.clone()));
    }
    merged.transactions.retain(|t| !discard.contains(&t.id));
    cx.added.retain(|id, _| !discard.contains(id));
}

/// Whether `id`'s money unit, added on both sides, is one generated period charge that differs
/// only in its date: each device generated it when it credited the period first.
pub(super) fn same_generated_charge(id: &str, unit: &[String], lv: &[Option<Value>], rv: &[Option<Value>]) -> bool {
    if !id.starts_with(crate::loan_charges::CHARGE_PREFIX) {
        return false;
    }
    let at = |key: &str| unit.iter().position(|k| k == key);
    let (Some(date), Some(charge)) = (at("date"), at("loanCharge")) else { return false };
    let generated = |v: &[Option<Value>]| v[charge].as_ref().is_some_and(|c| c["source"] == "generated");
    generated(lv) && generated(rv) && (0..unit.len()).all(|i| i == date || lv[i] == rv[i])
}

/// Of two versions of one generated charge, the one dated earlier (this side's on the same day).
pub(super) fn earlier(unit: &[String], lv: Vec<Option<Value>>, rv: Vec<Option<Value>>) -> Vec<Option<Value>> {
    let date = unit.iter().position(|k| k == "date").expect("checked by same_generated_charge");
    let day = |v: &[Option<Value>]| v[date].as_ref().and_then(Value::as_str).unwrap_or_default().to_owned();
    if day(&rv) < day(&lv) { rv } else { lv }
}
