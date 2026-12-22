//! The accounting invariant of plan section 11 (Requests 35 and 36): subcategory definitions and
//! child choices never change a figure. `strip` removes every definition and child choice, as an
//! older app keeps a budget; `label` adds synthetic ones, valid, archived, crossed, unknown and
//! malformed alike; `figures` fingerprints what a person reads off a budget. Two budgets whose posted
//! ledgers are identical and which differ only in that metadata give the same fingerprints.
//!
//! Shared by the core fixture tests (`invariant/tests.rs`) and the desktop's generated budgets
//! (`desktop/src-tauri/tests/performance.rs`).
use crate::calendar::CalculationContext;
use crate::domain::Budget;
use crate::subcategories::{KEY, REFERENCE};
use crate::{engine, loan_reads, occurrences, quick_assign, reports};
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// The ID prefix of the definitions `label` adds.
pub const SYNTHETIC: &str = "sc-inv-";

/// Whether the budget carries any definition or child choice.
pub fn has_labels(b: &Budget) -> bool {
    let defined = b.extra.get(KEY).and_then(Value::as_array).is_some_and(|l| !l.is_empty());
    let on_lines = b.transactions.iter().any(|t| t.splits.iter().any(|s| s.extra.contains_key(REFERENCE)));
    let on_records = ["payees", "payeeRules"].iter().any(|key| {
        b.extra.get(*key).and_then(Value::as_array).into_iter().flatten().any(|r| r.get(REFERENCE).is_some())
    });
    let on_templates = templates(b).any(|s| s.get(REFERENCE).is_some());
    defined || on_lines || on_records || on_templates
}

fn templates(b: &Budget) -> impl Iterator<Item = &Value> {
    b.extra.get("schedules").and_then(Value::as_array).into_iter().flatten()
        .filter_map(|s| s.get("transaction").and_then(|t| t.get("splits")).and_then(Value::as_array))
        .flatten()
}

fn templates_mut(b: &mut Budget) -> impl Iterator<Item = &mut Map<String, Value>> {
    b.extra.get_mut("schedules").and_then(Value::as_array_mut).into_iter().flatten()
        .filter_map(|s| s.get_mut("transaction").and_then(|t| t.get_mut("splits")).and_then(Value::as_array_mut))
        .flatten()
        .filter_map(Value::as_object_mut)
}

fn records_mut<'a>(b: &'a mut Budget, key: &str) -> impl Iterator<Item = &'a mut Map<String, Value>> {
    b.extra.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut)
}

/// The budget with only its definition and child metadata removed: the definitions list, and
/// `subcategoryId` on transaction lines, payee defaults, payee rules and schedule template lines.
/// Every other field, the posted ledger included, is left exactly as it was.
pub fn strip(b: &Budget) -> Budget {
    let mut b = b.clone();
    b.extra.remove(KEY);
    for t in &mut b.transactions {
        for s in &mut t.splits {
            s.extra.remove(REFERENCE);
        }
    }
    for key in ["payees", "payeeRules"] {
        for r in records_mut(&mut b, key) {
            r.remove(REFERENCE);
        }
    }
    for s in templates_mut(&mut b) {
        s.remove(REFERENCE);
    }
    b
}

/// Ordinary categories in saved order: every category but a card's payment category (hidden
/// ones count, they still hold history).
fn parents(b: &Budget) -> Vec<String> {
    b.categories.iter().filter(|c| c.payment_account().is_none()).map(|c| c.id.clone()).collect()
}

/// A copy with synthetic metadata added and none removed: per ordinary category three active
/// children (two sharing a name) and one archived, then on transaction lines, payee defaults,
/// payee rules and schedule template lines a mix of valid, archived, other-parent, unknown and
/// malformed choices, so the resolver meets every case. Lines that already name a child keep
/// it. The posted ledger and every other field stay as they were.
pub fn label(b: &Budget) -> Budget {
    let mut out = b.clone();
    let mut list: Vec<Value> = out.extra.get(KEY).and_then(Value::as_array).cloned().unwrap_or_default();
    let room = crate::subcategories::MAX_DEFINITIONS.saturating_sub(list.len()) / 4;
    let parents: Vec<String> = parents(b).into_iter().take(room).collect();
    let id = |i: usize, which: &str| format!("{SYNTHETIC}{i}-{which}");
    let at: BTreeMap<&str, usize> = parents.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();
    // Labeling a labeled budget again adds no second definition with the same ID.
    let known: BTreeSet<String> = list.iter().filter_map(|d| d["id"].as_str().map(str::to_owned)).collect();
    for (i, parent) in parents.iter().enumerate() {
        // "d" shares "a"'s name up to case: two children of one parent with the same name.
        for (which, name, archived) in [("a", "Detail A", false), ("b", "Detail B", false), ("d", "detail a", false), ("z", "Old detail", true)] {
            if known.contains(&id(i, which)) {
                continue;
            }
            let mut d = json!({"id": id(i, which), "categoryId": parent, "name": name});
            if archived {
                d["archived"] = json!(true);
            }
            list.push(d);
        }
    }
    if list.is_empty() {
        return out;
    }
    out.extra.insert(KEY.into(), Value::Array(list));
    let pick = |n: usize, category: Option<&str>| -> Option<String> {
        let own = category.and_then(|c| at.get(c)).copied();
        match (n % 8, own) {
            (0 | 1, Some(i)) => Some(id(i, "a")),
            (2, Some(i)) => Some(id(i, "d")),
            (3, Some(i)) => Some(id(i, "b")),
            (4, Some(i)) => Some(id(i, "z")),
            // Another parent's child: unavailable here, so it counts as the parent's own.
            (5, Some(i)) if parents.len() > 1 => Some(id((i + 1) % parents.len(), "a")),
            // References that resolve to nothing: an unknown child and, malformed, a category's
            // own ID where a child's belongs.
            (6, _) if n % 16 == 6 => Some(format!("{SYNTHETIC}unknown")),
            (6, _) => category.map(str::to_owned).or_else(|| Some(format!("{SYNTHETIC}unknown"))),
            // A child on a line with no ordinary category (income, a transfer, Uncategorized).
            (7, None) => Some(id(0, "a")).filter(|_| !parents.is_empty()),
            _ => None,
        }
    };
    let mut n = 0usize;
    for t in &mut out.transactions {
        for s in &mut t.splits {
            n += 1;
            if s.extra.contains_key(REFERENCE) {
                continue;
            }
            if let Some(child) = pick(n, s.category_id.as_deref()) {
                s.extra.insert(REFERENCE.into(), json!(child));
            }
        }
    }
    for key in ["payees", "payeeRules"] {
        for r in records_mut(&mut out, key) {
            n += 1;
            if r.contains_key(REFERENCE) {
                continue;
            }
            let category = r.get("categoryId").and_then(Value::as_str).map(str::to_owned);
            if let Some(child) = category.and_then(|c| pick(n, Some(&c))) {
                r.insert(REFERENCE.into(), json!(child));
            }
        }
    }
    for s in templates_mut(&mut out) {
        n += 1;
        if s.contains_key(REFERENCE) {
            continue;
        }
        let category = s.get("categoryId").and_then(Value::as_str).map(str::to_owned);
        if let Some(child) = pick(n, category.as_deref()) {
            s.insert(REFERENCE.into(), json!(child));
        }
    }
    out
}

/// What is compared, the same for both budgets: identical dates, filters and ordering.
pub struct Scope {
    /// The calculation month every summary is referred to.
    pub as_of: String,
    /// Months whose summary is compared one by one (the history covers the rest).
    pub months: Vec<String>,
    /// The local day for the Forecast, occurrences and loan reads, and the Forecast's end.
    pub today: String,
    pub through: String,
    pub filters: Vec<reports::Filter>,
    /// Category and payee detail rows compared, without the child each row names.
    pub categories: Vec<String>,
    pub payees: Vec<String>,
    pub loans: Vec<String>,
}

fn month_after(month: &str) -> String {
    crate::calendar::shift_month(month, 1).unwrap_or_default()
}

impl Scope {
    /// From the budget's own dates: its first to its last month, and the month after.
    pub fn of(b: &Budget) -> Self {
        let mut months: BTreeSet<String> = b.transactions.iter().filter_map(|t| t.date.get(..7)).map(str::to_owned).collect();
        months.extend(b.assignments.iter().map(|a| a.month.clone()));
        let as_of = b.extra.get("calculationAsOfMonth").and_then(Value::as_str).map(str::to_owned)
            .or_else(|| months.iter().next_back().cloned())
            .unwrap_or_else(|| "2026-10".into());
        months.insert(as_of.clone());
        let first = months.iter().next().cloned().unwrap();
        let last = months.iter().next_back().cloned().unwrap();
        months.insert(month_after(&last));
        // Long histories: the ends and the as-of month one by one; `calculate_history` has every month.
        let all: Vec<String> = months.into_iter().collect();
        let months = if all.len() <= 24 {
            all.clone()
        } else {
            let mut some: BTreeSet<String> = all[..2].iter().chain(&all[all.len() - 3..]).cloned().collect();
            some.insert(as_of.clone());
            some.into_iter().collect()
        };
        let today = b.transactions.iter().map(|t| t.date.as_str()).filter(|d| d.len() == 10).max()
            .map(str::to_owned).unwrap_or_else(|| format!("{as_of}-15"));
        let through = format!("{}-28", month_after(&month_after(&month_after(&today[..7]))));
        // The categories with the most lines, for the detail rows.
        let mut lines: BTreeMap<&str, usize> = BTreeMap::new();
        let mut payees: BTreeMap<&str, usize> = BTreeMap::new();
        for t in &b.transactions {
            *payees.entry(t.payee.as_str()).or_default() += 1;
            for s in &t.splits {
                if let Some(c) = s.category_id.as_deref() {
                    *lines.entry(c).or_default() += 1;
                }
            }
        }
        let top = |m: BTreeMap<&str, usize>, n: usize| {
            let mut v: Vec<(&str, usize)> = m.into_iter().filter(|(k, _)| !k.is_empty()).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            v.into_iter().take(n).map(|(k, _)| k.to_owned()).collect::<Vec<_>>()
        };
        let categories = top(lines, 3);
        let ordinary = parents(b);
        let on_budget: Vec<String> = b.accounts.iter().filter(|a| a.on_budget()).map(|a| a.id.clone()).collect();
        let all_filter = reports::Filter { from: first.clone(), to: last.clone(), account_ids: vec![], category_ids: vec![] };
        let mut filters = vec![all_filter];
        if let Some(account) = on_budget.first() {
            filters.push(reports::Filter { from: first.clone(), to: last.clone(), account_ids: vec![account.clone()],
                category_ids: ordinary.iter().take(3).cloned().chain(["__uncategorized".to_owned()]).collect() });
        }
        if let Some(c) = categories.first() {
            filters.push(reports::Filter { from: last.clone(), to: last.clone(), account_ids: vec![], category_ids: vec![c.clone()] });
        }
        let loans = b.extra.get("loans").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|l| l["accountId"].as_str().map(str::to_owned)).collect();
        Scope { as_of, months, today, through, filters, categories, payees: top(payees, 2), loans }
    }
}

fn digest<T: Serialize>(value: &Result<T, String>) -> String {
    let bytes = match value {
        Ok(v) => serde_json::to_vec(&json!({"ok": v})),
        Err(e) => serde_json::to_vec(&json!({"error": e})),
    }
    .unwrap();
    format!("{:x}", Sha256::digest(bytes))
}

/// Detail rows without the child each names: the breakdown is optional and excluded.
fn without_children(rows: Result<Vec<reports::Contribution>, String>) -> Result<Value, String> {
    let mut rows = serde_json::to_value(rows?).map_err(|e| e.to_string())?;
    for row in rows.as_array_mut().into_iter().flatten() {
        if let Some(r) = row.as_object_mut() {
            r.remove(REFERENCE);
        }
    }
    Ok(rows)
}

/// The figures a person reads off the budget, each by name with the SHA-256 of its JSON (or of
/// its refusal): every month's summary (Ready to Assign, cash and credit overspending, card
/// payment reserves, target progress, upcoming obligations, account balances), the whole history,
/// the ordinary `Report` under each filter (less its rows by subcategory), category and payee detail rows, the Forecast,
/// occurrences, Quick assign's preview and each loan's read (without its preview key, which binds
/// the saved input itself, labels included, and is no figure).
pub fn figures(b: &Budget, scope: &Scope) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for month in &scope.months {
        out.insert(format!("summary/{month}"), digest(&engine::calculate_at(b, month, &scope.as_of)));
    }
    out.insert("history".into(), digest(&engine::calculate_history(b, &scope.as_of)));
    for (i, filter) in scope.filters.iter().enumerate() {
        out.insert(format!("report/{i}"), digest(&reports::calculate(b, filter).map(|mut report| {
            // Its rows by subcategory are the breakdown, optional and excluded as the detail rows' children are.
            report.figures.subcategories.clear();
            report
        })));
    }
    if let Some(all) = scope.filters.first() {
        for c in &scope.categories {
            out.insert(format!("details/category/{c}"), digest(&without_children(reports::details(b, all, "category", c))));
        }
        for p in &scope.payees {
            out.insert(format!("details/payee/{p}"), digest(&without_children(reports::details(b, all, "payee", p))));
        }
    }
    out.insert("forecast".into(), digest(&reports::forecast(b, &scope.today, &scope.through)));
    let context = CalculationContext::new(&scope.as_of, &scope.today);
    out.insert("occurrences".into(), digest(&context.and_then(|c| occurrences::read(b, &c, &scope.through))));
    let ordinary = parents(b);
    if !ordinary.is_empty() {
        out.insert("quickAssign".into(), digest(&quick_assign::underfunded_preview(b, &scope.as_of, &ordinary, true, Some(&scope.as_of))));
    }
    for loan in &scope.loans {
        let read = loan_reads::summary(b, &json!({"accountId": loan, "asOfDate": scope.today})).map(|mut r| {
            r.preview_key.clear();
            r
        });
        out.insert(format!("loan/{loan}"), digest(&read));
    }
    out
}

/// Panics naming every figure that differs between two budgets.
pub fn assert_same_figures(name: &str, a: &Budget, b: &Budget, scope: &Scope) {
    let (x, y) = (figures(a, scope), figures(b, scope));
    let differ: Vec<&String> = x.keys().chain(y.keys()).collect::<BTreeSet<_>>().into_iter().filter(|k| x.get(*k) != y.get(*k)).collect();
    assert!(differ.is_empty(), "{name}: definition or child metadata changed {differ:?}");
}

/// As `assert_same_figures`, without the line-level detail rows. For reimbursements the plan
/// compares grouped category allocations and financial outcomes, since splitting a deposit by
/// child changes its line count (plan section 11, "Accounting invariant").
pub fn assert_same_outcomes(name: &str, a: &Budget, b: &Budget, scope: &Scope) {
    let outcomes = |b: &Budget| figures(b, scope).into_iter().filter(|(k, _)| !k.starts_with("details/")).collect::<BTreeMap<_, _>>();
    let (x, y) = (outcomes(a), outcomes(b));
    let differ: Vec<&String> = x.keys().chain(y.keys()).collect::<BTreeSet<_>>().into_iter().filter(|k| x.get(*k) != y.get(*k)).collect();
    assert!(differ.is_empty(), "{name}: definition or child metadata changed {differ:?}");
}

/// The accounting invariant for one budget: stripped, as given and with synthetic labels added,
/// the figures are the same. Returns the figures, for a caller that also pins them.
pub fn check(name: &str, b: &Budget) -> BTreeMap<String, String> {
    let scope = Scope::of(b);
    let plain = strip(b);
    crate::domain::validate(&plain).unwrap_or_else(|e| panic!("{name}: stripped budget invalid: {e}"));
    let labeled = label(b);
    crate::domain::validate(&labeled).unwrap_or_else(|e| panic!("{name}: labeled budget invalid: {e}"));
    let reference = figures(&plain, &scope);
    for (which, other) in [("as given", b), ("labeled", &labeled)] {
        let got = figures(other, &scope);
        let differ: Vec<&String> = reference.keys().filter(|k| reference.get(*k) != got.get(*k)).collect();
        assert!(differ.is_empty(), "{name} ({which}): definition or child metadata changed {differ:?}");
    }
    reference
}

/// The category allocations of the given transactions, summed by category: what a reimbursement
/// gives back to each envelope, however many lines it takes.
pub fn allocations(b: &Budget, ids: &[&str]) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    for t in b.transactions.iter().filter(|t| ids.contains(&t.id.as_str())) {
        for s in &t.splits {
            *out.entry(s.category_id.clone().unwrap_or_default()).or_default() += s.amount;
        }
    }
    out
}

#[cfg(test)]
mod tests;
