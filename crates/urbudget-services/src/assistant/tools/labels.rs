//! The four read tools' subcategory scopes (plan section 3.7, Request 35): only on an explicit,
//! valid parent, through the same breakdown, selector and identifiers as the reports and the
//! scoped CSV. Without a scope each tool answers as before.
//!
//! - A scope names one category (`categoryId` or `parentCategoryId`). A subcategory's ID there,
//!   an unknown ID, a selector for another parent, or a selector without a parent is an error:
//!   nothing is ever widened or guessed.
//! - Only the named parent's children are named; plain spending is `subcategoryId: null`, never
//!   uncategorized. No line memos.
use super::{arg, money, month_label, read, Context, Names, Outcome};
use crate::domain::{Category, Split, Transaction};
use crate::{ledger, t};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use urbudget_core::spending::{self, LineSelector};
use urbudget_core::subcategories::{Definition, Index, Lines, Resolution};

/// The category `key` names. A subcategory's ID is refused as such, without naming it.
pub(super) fn parent_arg<'b>(names: &Names<'b>, args: &Value, key: &str) -> Result<&'b Category, String> {
    let id = match args.get(key) {
        Some(Value::String(id)) if !id.trim().is_empty() => id.trim(),
        _ => return Err(format!("{key} must be a category's id.")),
    };
    if let Some(c) = names.categories.get(id) {
        return Ok(c);
    }
    if Index::new(names.budget).used(id) {
        return Err(format!("{id} is a subcategory's id. {key} takes a category's id; use get_setup to find it."));
    }
    Err(format!("No category has the id {id}. Use get_setup to find ids."))
}

/// A selector for `parent` from the short form, checked against its definitions.
fn selector_arg(index: &Index, parent: &str, v: &Value) -> Result<LineSelector, String> {
    let selector = LineSelector::short(parent, v)?;
    selector.check(index, parent).map_err(|_| match &selector.subcategory_id {
        Some(id) => format!("{id} is not one of this category's subcategories. Use get_setup with parentCategoryId to find them."),
        None => "Invalid subcategory choice.".to_owned(),
    })?;
    Ok(selector)
}

/// One child as the tools name it, with its place among same-named siblings when it shares a name.
fn child_row(index: &Index, d: &Definition) -> Value {
    let mut row = json!({ "id": d.id, "name": d.name });
    if d.archived {
        row["archived"] = json!(true);
    }
    if index.children(&d.category_id).filter(|o| o.id != d.id && urbudget_core::subcategories::name_key(&o.name) == urbudget_core::subcategories::name_key(&d.name)).count() > 0 {
        row["ordinal"] = json!(index.ordinal(d));
    }
    row
}

/// `get_setup` with `parentCategoryId`: that category and its children, nothing else.
pub(super) fn setup(args: &Value, ctx: &Context) -> Result<Outcome, String> {
    if let Some(key) = args.as_object().and_then(|o| o.keys().find(|k| *k != "parentCategoryId")) {
        return Err(format!("get_setup with parentCategoryId takes nothing else, not {key}."));
    }
    let b = ctx.budget;
    let names = Names::new(b);
    let parent = parent_arg(&names, args, "parentCategoryId")?;
    let index = Index::new(b);
    let mut category = json!({ "id": parent.id, "name": parent.name, "group": parent.group });
    if super::hidden(parent) {
        category["hidden"] = json!(true);
    }
    let output = json!({
        "category": category,
        "canHaveSubcategories": Lines::new(b).ordinary(&parent.id),
        "subcategories": index.children(&parent.id).map(|d| child_row(&index, d)).collect::<Vec<_>>(),
    });
    read(output, t!("Looked at the subcategories of {category}", category = names.category_shown(Some(&parent.id))))
}

/// `get_report` with `parentCategoryId`: the shared breakdown's parent total and signed rows,
/// with the selection's subtotal when `subcategory` is given. No lines, payees or memos.
pub(super) fn report(args: &Value, ctx: &Context) -> Result<Outcome, String> {
    let b = ctx.budget;
    let names = Names::new(b);
    if args.get("parentCategoryId").is_none() {
        return Err("subcategory needs parentCategoryId.".into());
    }
    let parent = parent_arg(&names, args, "parentCategoryId")?;
    let (Some(from), Some(to)) = (arg(args, "from"), arg(args, "to")) else {
        return Err("Spending by subcategory needs from and to.".into());
    };
    for key in ["from", "to"] {
        super::month_arg(args, key, "")?;
    }
    let ids = |key: &str| -> Result<Vec<String>, String> {
        match args.get(key) {
            None | Some(Value::Null) => Ok(vec![]),
            Some(Value::Array(list)) => list.iter().map(|v| v.as_str().map(str::to_owned).ok_or(format!("{key} must be a list of ids."))).collect(),
            Some(_) => Err(format!("{key} must be a list of ids.")),
        }
    };
    let (account_ids, category_ids) = (ids("accountIds")?, ids("categoryIds")?);
    let index = Index::new(b);
    if let Some(id) = category_ids.iter().find(|id| !names.categories.contains_key(id.as_str()) && index.used(id)) {
        return Err(format!("{id} is a subcategory's id. categoryIds takes categories; give subcategory instead."));
    }
    let mut request = json!({
        "from": from, "to": to, "accountIds": account_ids, "categoryIds": category_ids, "parentCategoryId": parent.id,
    });
    if let Some(v) = args.get("subcategory") {
        request["selector"] = serde_json::to_value(selector_arg(&index, &parent.id, v)?).map_err(|e| e.to_string())?;
    }
    let breakdown = spending::breakdown(b, &spending::Request::read(&request)?)?;
    let name = |id: Option<&str>| id.and_then(|id| index.get(id)).map(|d| d.name.clone());
    let output = json!({
        "from": from,
        "to": to,
        "parentCategoryId": parent.id,
        "category": parent.name,
        "spent": money(breakdown.total),
        "transactions": breakdown.transaction_count,
        "lines": breakdown.line_count,
        "subcategories": breakdown.rows.iter().map(|r| {
            let mut row = json!({
                "subcategoryId": r.bucket.subcategory_id,
                "subcategory": r.bucket.name,
                "spent": money(r.amount),
                "transactions": r.transaction_count,
                "lines": r.line_count,
            });
            if r.bucket.archived {
                row["archived"] = json!(true);
            }
            if let Some(n) = r.bucket.ordinal {
                row["ordinal"] = json!(n);
            }
            row
        }).collect::<Vec<_>>(),
        "selected": breakdown.selected.as_ref().map(|s| json!({
            "subcategoryId": s.subcategory_id,
            "subcategory": name(s.subcategory_id.as_deref()),
            "spent": money(s.amount),
            "transactions": s.transaction_count,
            "lines": s.line_count,
        })),
    });
    let range = if from == to { month_label(from) } else { t!("{from} to {to}", from = month_label(from), to = month_label(to)) };
    read(output, t!("Ran a spending report for {categories}: {range}", categories = names.category_shown(Some(&parent.id)), range))
}

/// `find_transactions` with `categoryId` and `includeSubcategories` or `subcategory`: which
/// lines of the parent each transaction has, on the account side asked for.
pub(super) struct Scope<'b> {
    parent: String,
    selector: LineSelector,
    index: Index,
    lines: Lines<'b>,
    account: Option<String>,
}
impl<'b> Scope<'b> {
    /// None without an opt-in. `includeSubcategories` must be `true` when given.
    pub(super) fn of(names: &Names<'b>, args: &Value) -> Result<Option<Self>, String> {
        let include = match args.get("includeSubcategories") {
            None | Some(Value::Bool(false)) => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return Err("includeSubcategories must be true or false.".into()),
        };
        let choice = args.get("subcategory");
        if !include && choice.is_none() {
            return Ok(None);
        }
        if args.get("categoryId").is_none() {
            return Err("includeSubcategories and subcategory need categoryId.".into());
        }
        let parent = parent_arg(names, args, "categoryId")?;
        let index = Index::new(names.budget);
        let selector = match choice {
            Some(v) => selector_arg(&index, &parent.id, v)?,
            None => LineSelector { category_id: parent.id.clone(), detail: Default::default(), subcategory_id: None },
        };
        Ok(Some(Self { parent: parent.id.clone(), selector, index, lines: Lines::new(names.budget), account: arg(args, "accountId").map(str::to_owned) }))
    }
    /// The budget side of a line, as Spending counts it: a categorized transfer across the
    /// budget's edge counts in the account inside it.
    fn side<'t>(names: &Names, t: &'t Transaction, s: &'t Split) -> &'t str {
        match ledger::transfer(s).or(t.transfer_account_id.as_deref()) {
            Some(peer) if !names.on_budget(&t.account_id) && names.on_budget(peer) => peer,
            _ => &t.account_id,
        }
    }
    /// The transaction's lines in scope: under the parent, chosen by the selector, on the asked
    /// account's side. Each with its position and the child it resolves to.
    pub(super) fn matched<'t>(&'t self, names: &Names, t: &'t Transaction) -> Vec<(usize, &'t Split, Option<&'t Definition>)> {
        t.splits.iter().enumerate().filter_map(|(i, s)| {
            if s.category_id.as_deref() != Some(self.parent.as_str()) {
                return None;
            }
            if self.account.as_deref().is_some_and(|a| Self::side(names, t, s) != a) {
                return None;
            }
            let child = self.index.line_child(&self.lines, t, s);
            self.selector.takes(child.map(|d| d.id.as_str())).then_some((i, s, child))
        }).collect()
    }
    /// `Names::row` with the matched lines in place of the whole split list: no sibling lines,
    /// no other categories' paths, no line memos.
    pub(super) fn row(&self, names: &Names, t: &Transaction, share_memos: bool) -> Value {
        let mut row = names.row(t, share_memos);
        if let Some(o) = row.as_object_mut() {
            o.remove("splits");
        }
        row["lines"] = self.matched(names, t).into_iter().map(|(i, s, child)| json!({
            "lineKey": format!("{}:{i}", t.id),
            "subcategoryId": child.map(|d| d.id.as_str()),
            "subcategory": child.map(|d| d.name.as_str()),
            "amount": money(s.amount),
        })).collect();
        row
    }
    /// Every matched line's count and signed sum, over all the transactions found.
    pub(super) fn totals(&self, names: &Names, found: &[&Transaction]) -> (usize, i64) {
        found.iter().flat_map(|t| self.matched(names, t)).fold((0, 0), |(n, sum), (_, s, _)| (n + 1, sum + s.amount))
    }
    pub(super) fn label(&self, names: &Names) -> String {
        match self.selector.subcategory_id.as_deref().and_then(|id| self.index.get(id)) {
            Some(d) => format!("{} › {}", names.category_shown(Some(&self.parent)), d.name),
            None => names.category_shown(Some(&self.parent)),
        }
    }
}

/// `payee_history` with `parentCategoryId`: per payee, its lines under the parent by child
/// (line occurrences, eligible lines only) and the child its saved default or rule gives there.
pub(super) struct PayeeScope<'b> {
    parent: &'b Category,
    index: Index,
    lines: Lines<'b>,
}
impl<'b> PayeeScope<'b> {
    pub(super) fn of(names: &Names<'b>, args: &Value) -> Result<Option<Self>, String> {
        if args.get("parentCategoryId").is_none() {
            return Ok(None);
        }
        let parent = parent_arg(names, args, "parentCategoryId")?;
        Ok(Some(Self { parent, index: Index::new(names.budget), lines: Lines::new(names.budget) }))
    }
    /// `{parentCategoryId, lines, counts: [{subcategoryId, subcategory, lines}], default?, rule?}`
    pub(super) fn history(&self, b: &crate::domain::Budget, payee: &str, list: &[&Transaction], rule: Option<&Value>) -> Value {
        let mut counts: BTreeMap<Option<&str>, usize> = BTreeMap::new();
        let mut total = 0;
        for t in list {
            for s in &t.splits {
                if s.category_id.as_deref() != Some(self.parent.id.as_str()) || !self.lines.eligible(t, s) {
                    continue;
                }
                total += 1;
                *counts.entry(self.index.line_child(&self.lines, t, s).map(|d| d.id.as_str())).or_default() += 1;
            }
        }
        let mut counts: Vec<(Option<&str>, usize)> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.is_none().cmp(&b.0.is_none())));
        let mut out = json!({
            "parentCategoryId": self.parent.id,
            "category": self.parent.name,
            "lines": total,
            "counts": counts.iter().map(|(id, n)| {
                let child = id.and_then(|id| self.index.get(id));
                let mut row = json!({ "subcategoryId": id, "subcategory": child.map(|d| d.name.as_str()), "lines": n });
                if child.is_some_and(|d| d.archived) {
                    row["archived"] = json!(true);
                }
                row
            }).collect::<Vec<_>>(),
        });
        // The saved pair for this parent only: a default or rule for another category says nothing here.
        let pair = |record: &Value| -> Option<Value> {
            (record.get("categoryId").and_then(Value::as_str) == Some(self.parent.id.as_str())).then(|| match self.index.default(&self.lines, record) {
                Resolution::Valid(d) => json!({ "subcategoryId": d.id, "subcategory": d.name }),
                _ => json!({ "subcategoryId": null, "subcategory": null }),
            })
        };
        let lower = payee.to_lowercase();
        let saved = b.extra.get("payees").and_then(Value::as_array)
            .and_then(|list| list.iter().find(|p| p.get("name").and_then(Value::as_str).is_some_and(|n| n.to_lowercase() == lower)));
        if let Some(default) = saved.and_then(pair) {
            out["default"] = default;
        }
        if let Some(rule) = rule.and_then(pair) {
            out["rule"] = rule;
        }
        out
    }
}

/// Why `loanSummary` has no estimate, for the model.
pub(super) fn unavailable(why: Option<urbudget_core::loan_timeline::Unavailable>) -> String {
    use urbudget_core::loan_timeline::Unavailable::*;
    match why {
        Some(PaidOff) => "This loan has no balance left.".into(),
        Some(NeedsRepair) => "This loan's saved details need repair before it can be projected. Ask the user to open the loan and repair them.".into(),
        Some(NewerVersion) => "This loan's details were saved by a newer version of UrBudget. Ask the user to update the app.".into(),
        Some(InvalidDate) => "Those dates don't fit this loan's payments.".into(),
        Some(NotAmortizing) => "At that monthly amount the payment doesn't cover the interest, so the loan would never be paid off.".into(),
        Some(Infeasible) => "No monthly amount pays this loan off by that date.".into(),
        Some(Incomplete) => "This loan's history is incomplete, so there's no estimate. Ask the user to review the loan.".into(),
        Some(NoPlan) | Some(NoLoan) | None => "This loan has no saved terms. Ask the user to add them in the account's loan details: Edit account, or Add loan details over its register.".into(),
    }
}

#[cfg(test)]
mod tests;
