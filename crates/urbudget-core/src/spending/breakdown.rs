//! A parent category's spending by subcategory (Request 35, plan section 4): the rows, their
//! contributing lines and the CSV, from one pass of the spending visitor over one revision.
//!
//! - The request is the report's filter plus the parent (`parentCategoryId`). The parent narrows
//!   the filter's categories: a filter that leaves the parent out gives no rows, never every
//!   category's.
//! - A line counts under the child it resolves to (`subcategories::Index::line_child`, archived
//!   children included) and otherwise under **No subcategory** (`subcategoryId: null`): a plain
//!   line, or a reference that doesn't hold here.
//! - Lines that net to zero are left out before anything is added up, as `reports::details` does;
//!   a row with activity that nets to zero, and a refund-only row, stay.
//! - A selector (`LineSelector`) narrows the lines and adds the selection's subtotal; the parent's
//!   total and every row stay, so All transactions is always one step away.
use super::{visit, Line};
use crate::domain::Budget;
use crate::ledger;
use crate::reports::Filter;
use crate::subcategories::{name_key, Definition, Detail, Index, Lines};
use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Which of a category's lines: all of them, its plain lines, or one child's. The same shape as
/// `subcategories::Selector` (`detail` defaults to `all`), read strictly: unknown fields, null
/// and blank IDs are refused.
///
/// Requests can give it as `selector`, or as `subcategory` in the short form saved views and the
/// assistant use, for the request's own category: `{"mode":"none"}` for the plain lines,
/// `{"mode":"id","id":"sc-coffee"}` for one child. Absent means every line.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineSelector {
    pub category_id: String,
    #[serde(default)]
    pub detail: Detail,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
}
impl LineSelector {
    /// Reads `p.selector`, or `p.subcategory` for `parent`: absent is no selector; anything else
    /// must be a valid selector (null, both at once, and unknown modes or fields are refused).
    pub fn read(p: &Value, parent: &str) -> Result<Option<Self>, String> {
        let invalid = |why: &str| format!("Invalid subcategory choice: {why}");
        match (p.get("selector"), p.get("subcategory")) {
            (None, None) => Ok(None),
            (Some(_), Some(_)) => Err(invalid("give selector or subcategory, not both")),
            (Some(v), None) => serde_json::from_value(v.clone()).map(Some).map_err(|error| invalid(&error.to_string())),
            (None, Some(v)) => Self::short(parent, v).map(Some),
        }
    }
    /// The short form: `{"mode":"none"}` or `{"mode":"id","id":…}`, for `parent`.
    pub fn short(parent: &str, v: &Value) -> Result<Self, String> {
        let invalid = || "Invalid subcategory choice: use {\"mode\":\"none\"} or {\"mode\":\"id\",\"id\":\"…\"}".to_owned();
        let o = v.as_object().ok_or_else(invalid)?;
        let (detail, id) = match (o.get("mode").and_then(Value::as_str), o.len()) {
            (Some("none"), 1) => (Detail::Plain, None),
            (Some("id"), 2) => (Detail::Child, Some(o.get("id").and_then(Value::as_str).ok_or_else(invalid)?.to_owned())),
            _ => return Err(invalid()),
        };
        Ok(Self { category_id: parent.to_owned(), detail, subcategory_id: id })
    }
    /// Refuses a selector that isn't for `parent`, an ID with `all` or `plain`, and a child that
    /// isn't one of `parent`'s definitions (archived ones are fine, for history). An unknown,
    /// ambiguous or other category's ID never widens a query: it is an error.
    pub fn check(&self, index: &Index, parent: &str) -> Result<(), String> {
        let wrong = || t!("Choose one of this category's subcategories.");
        if self.category_id != parent {
            return Err(wrong());
        }
        match (self.detail, self.subcategory_id.as_deref()) {
            (Detail::All | Detail::Plain, None) => Ok(()),
            (Detail::Child, Some(id)) if !id.trim().is_empty() && index.get(id).is_some_and(|d| d.category_id == parent) => Ok(()),
            _ => Err(wrong()),
        }
    }
    /// Whether a line under the selector's category, resolved to `child`, is selected.
    pub fn takes(&self, child: Option<&str>) -> bool {
        match self.detail {
            Detail::All => true,
            Detail::Plain => child.is_none(),
            Detail::Child => child.is_some() && child == self.subcategory_id.as_deref(),
        }
    }
}

/// The children lines resolve to, in one revision.
pub struct Children<'b> {
    pub index: Index,
    pub lines: Lines<'b>,
}
impl<'b> Children<'b> {
    pub fn new(b: &'b Budget) -> Self {
        Self { index: Index::new(b), lines: Lines::new(b) }
    }
    /// The child a visited line counts under, if any (archived included).
    pub fn of(&self, line: &Line) -> Option<&Definition> {
        if self.index.is_empty() {
            return None;
        }
        self.index.line_child(&self.lines, line.entry, line.split)
    }
}

/// `subcategoryBreakdown` and `subcategoryCsv`: the report's filter and the parent.
#[derive(Clone, Debug)]
pub struct Request {
    pub from: String,
    pub to: String,
    pub account_ids: Vec<String>,
    pub category_ids: Vec<String>,
    pub parent_category_id: String,
    pub selector: Option<LineSelector>,
}
/// `Request` as sent: the selector is read on its own (`LineSelector::read`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sent {
    from: String,
    to: String,
    #[serde(default)]
    account_ids: Vec<String>,
    #[serde(default)]
    category_ids: Vec<String>,
    parent_category_id: String,
    #[serde(default, rename = "selector")]
    _selector: Option<Value>,
    #[serde(default, rename = "subcategory")]
    _subcategory: Option<Value>,
}
impl Request {
    pub fn read(p: &Value) -> Result<Self, String> {
        let sent: Sent = serde_json::from_value(p.clone()).map_err(|error| format!("Invalid subcategory breakdown: {error}"))?;
        let Sent { from, to, account_ids, category_ids, parent_category_id, .. } = sent;
        let selector = LineSelector::read(p, &parent_category_id)?;
        Ok(Self { from, to, account_ids, category_ids, parent_category_id, selector })
    }
    fn filter(&self) -> Filter {
        Filter { from: self.from.clone(), to: self.to.clone(), account_ids: self.account_ids.clone(), category_ids: self.category_ids.clone() }
    }
}

/// One bucket of the parent: a child, or No subcategory (`subcategoryId: null`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub subcategory_id: Option<String>,
    /// The child's name as saved; left out for No subcategory, whose name each app gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub archived: bool,
    /// Its place among same-named children of the parent, in ID order, when the name is shared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<usize>,
    /// Spending is positive, refunds negative: the row can be zero or below.
    pub amount: i64,
    /// Distinct saved transactions with a line in the row. One transaction can be in several rows.
    pub transaction_count: usize,
    pub line_count: usize,
}
fn is_false(v: &bool) -> bool {
    !*v
}

/// One contributing line. `subcategoryId` is explicit: null for No subcategory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakdownLine {
    /// The original saved record to open, even for an expanded transfer leg.
    pub transaction_id: String,
    /// The saved record and the split's position in it, within this revision only.
    pub line_key: String,
    pub date: String,
    /// The budget side of the line, matching the filter's account choice.
    pub account_id: String,
    pub category_id: String,
    pub subcategory_id: Option<String>,
    pub payee: String,
    pub memo: String,
    pub amount: i64,
}

/// What the selector takes: its subtotal beside the parent's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Selected {
    pub detail: Detail,
    pub subcategory_id: Option<String>,
    pub amount: i64,
    pub transaction_count: usize,
    pub line_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Breakdown {
    pub parent_category_id: String,
    pub from: String,
    pub to: String,
    /// The parent's spending under the filter: every row added up.
    pub total: i64,
    /// Distinct saved transactions with a line under the parent, refunds included.
    pub transaction_count: usize,
    pub line_count: usize,
    /// By spending, most first, then in the children's saved order; No subcategory last.
    pub rows: Vec<Row>,
    /// The lines in the report's order (date, then entry): the selection's only, with a selector.
    pub lines: Vec<BreakdownLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
    /// Only for a request with no account or category filter: the parent's budget Activity over
    /// the months (spending negative), as Budget shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<i64>,
    /// With `activity`: what Activity counts that Spending leaves out (money moved to or from
    /// investments), signed as Activity: `activity + total`. Zero when there's none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded: Option<i64>,
    /// With `activity`: the parent's own row beside its subcategories on Budget, as spending
    /// (positive spent): its Activity less what the subcategories spent, `−activity − Σ` the
    /// subcategory rows. It is No subcategory's row less `excluded`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<i64>,
}

/// `category`'s budget Activity over `from`..=`to` ("YYYY-MM").
fn activity_over(b: &Budget, category: &str, from: &str, to: &str) -> Result<i64, String> {
    let of = |s: &crate::domain::Summary| s.categories.iter().find(|c| c.id == category).map_or(0, |c| c.activity);
    if from == to {
        return Ok(of(&crate::engine::calculate(b, to)?));
    }
    Ok(crate::engine::calculate_history(b, to)?.iter().filter(|(m, _)| m.as_str() >= from).map(|(_, s)| of(s)).sum())
}

/// Checks the parent and the selector; the parent must be one of the budget's categories.
fn checked<'b>(b: &'b Budget, request: &Request) -> Result<Children<'b>, String> {
    if !b.categories.iter().any(|c| c.id == request.parent_category_id) {
        return Err(t!("Choose a category for the report detail."));
    }
    let children = Children::new(b);
    if let Some(selector) = &request.selector {
        selector.check(&children.index, &request.parent_category_id)?;
    }
    Ok(children)
}

#[derive(Default)]
struct Tally {
    amount: i64,
    transactions: HashSet<String>,
    lines: usize,
}
impl Tally {
    fn add(&mut self, line: &Line) {
        self.amount += line.amount;
        self.transactions.insert(line.saved_id.to_owned());
        self.lines += 1;
    }
}

/// The parent's contributing lines under the filter, with the child each resolves to: the one
/// pass every other answer here is built from. Zero lines are left out.
fn each_line(b: &Budget, request: &Request, children: &Children, mut each: impl FnMut(&Line, Option<&Definition>)) -> Result<(), String> {
    let filter = request.filter();
    // A filter that leaves the parent out has nothing of it to show (and an empty filter is every category).
    let excluded = !filter.category_ids.is_empty() && !filter.category_ids.contains(&request.parent_category_id);
    visit(b, &filter, |line| {
        if !excluded && line.amount != 0 && line.category_id == request.parent_category_id {
            each(line, children.of(line));
        }
    })
}

/// The children's saved positions under the parent, to order rows that spent alike.
fn positions(index: &Index, parent: &str) -> HashMap<String, usize> {
    index.children(parent).enumerate().map(|(i, d)| (d.id.clone(), i)).collect()
}

fn row_of(index: &Index, child: Option<&Definition>, tally: &Tally) -> Row {
    let ordinal = child.filter(|d| index.children(&d.category_id).filter(|o| name_key(&o.name) == name_key(&d.name)).count() > 1)
        .map(|d| index.ordinal(d));
    Row {
        subcategory_id: child.map(|d| d.id.clone()),
        name: child.map(|d| d.name.clone()),
        archived: child.is_some_and(|d| d.archived),
        ordinal,
        amount: tally.amount,
        transaction_count: tally.transactions.len(),
        line_count: tally.lines,
    }
}

/// `subcategoryBreakdown`: a parent's rows and contributing lines from one revision and one pass.
pub fn breakdown(b: &Budget, request: &Request) -> Result<Breakdown, String> {
    let children = checked(b, request)?;
    let mut rows: BTreeMap<Option<String>, (Option<Definition>, Tally)> = BTreeMap::new();
    let (mut whole, mut chosen) = (Tally::default(), Tally::default());
    let mut lines = vec![];
    each_line(b, request, &children, |line, child| {
        let key = child.map(|d| d.id.clone());
        rows.entry(key.clone()).or_insert_with(|| (child.cloned(), Tally::default())).1.add(line);
        whole.add(line);
        if request.selector.as_ref().is_none_or(|s| s.takes(key.as_deref())) {
            chosen.add(line);
            lines.push(BreakdownLine {
                transaction_id: line.saved_id.into(),
                line_key: line.line_key(),
                date: line.entry.date.clone(),
                account_id: line.account_id.into(),
                category_id: line.category_id.into(),
                subcategory_id: key,
                payee: line.payee().into(),
                memo: line.memo().into(),
                amount: line.amount,
            });
        }
    })?;
    let order = positions(&children.index, &request.parent_category_id);
    let mut rows: Vec<Row> = rows.values().map(|(child, tally)| row_of(&children.index, child.as_ref(), tally)).collect();
    rows.sort_by(|a, b| {
        let place = |r: &Row| r.subcategory_id.as_ref().map_or(usize::MAX, |id| order.get(id).copied().unwrap_or(usize::MAX - 1));
        a.subcategory_id.is_none().cmp(&b.subcategory_id.is_none())
            .then(b.amount.cmp(&a.amount))
            .then(place(a).cmp(&place(b)))
    });
    let selected = request.selector.as_ref().map(|s| Selected {
        detail: s.detail,
        subcategory_id: s.subcategory_id.clone(),
        amount: chosen.amount,
        transaction_count: chosen.transactions.len(),
        line_count: chosen.lines,
    });
    let activity = (request.account_ids.is_empty() && request.category_ids.is_empty()
        && crate::domain::valid_month(&request.from) && crate::domain::valid_month(&request.to) && request.from <= request.to)
        .then(|| activity_over(b, &request.parent_category_id, &request.from, &request.to)).transpose()?;
    let children_spent: i64 = rows.iter().filter(|r| r.subcategory_id.is_some()).map(|r| r.amount).sum();
    Ok(Breakdown {
        activity,
        excluded: activity.map(|a| a + whole.amount),
        own: activity.map(|a| -a - children_spent),
        parent_category_id: request.parent_category_id.clone(),
        from: request.from.clone(),
        to: request.to.clone(),
        total: whole.amount,
        transaction_count: whole.transactions.len(),
        line_count: whole.lines,
        rows,
        lines,
        selected,
    })
}

/// Text a spreadsheet would read as a formula starts with an apostrophe instead.
pub fn protect(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

/// `subcategoryCsv`: `Month,CategoryId,Category,SubcategoryId,Subcategory,Amount`, one row per
/// month and bucket with lines (net zero included), the selector's buckets only. Blank child
/// fields are No subcategory. No subtotal rows. Within a month, the children's saved order, then
/// No subcategory.
pub fn csv(b: &Budget, request: &Request) -> Result<String, String> {
    let children = checked(b, request)?;
    let mut months: BTreeMap<String, BTreeMap<(usize, Option<String>), (Option<Definition>, Tally)>> = BTreeMap::new();
    let order = positions(&children.index, &request.parent_category_id);
    each_line(b, request, &children, |line, child| {
        let key = child.map(|d| d.id.clone());
        if request.selector.as_ref().is_some_and(|s| !s.takes(key.as_deref())) {
            return;
        }
        let place = key.as_ref().map_or(usize::MAX, |id| order.get(id).copied().unwrap_or(usize::MAX - 1));
        months.entry(line.entry.date[..7].to_owned()).or_default()
            .entry((place, key)).or_insert_with(|| (child.cloned(), Tally::default())).1.add(line);
    })?;
    let parent = b.categories.iter().find(|c| c.id == request.parent_category_id).map(|c| c.name.as_str()).unwrap_or_default();
    let mut w = ::csv::Writer::from_writer(vec![]);
    let failed = |e: ::csv::Error| e.to_string();
    w.write_record(["Month", "CategoryId", "Category", "SubcategoryId", "Subcategory", "Amount"]).map_err(failed)?;
    for (month, buckets) in &months {
        for ((_, id), (child, tally)) in buckets {
            let name = child.as_ref().map(|d| d.name.as_str()).unwrap_or_default();
            w.write_record([
                month.as_str(),
                &protect(&request.parent_category_id),
                &protect(parent),
                &protect(id.as_deref().unwrap_or_default()),
                &protect(name),
                &crate::domain::decimal(tally.amount),
            ]).map_err(failed)?;
        }
    }
    String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// The lines `reports::details` gives for a category with a selector (`reportDetails` with
/// `selector`), checked as the breakdown checks it.
pub(crate) fn check_detail<'b>(b: &'b Budget, dimension: &str, key: &str, selector: &LineSelector) -> Result<Children<'b>, String> {
    if dimension != "category" {
        return Err(t!("Only a category's detail can be narrowed to a subcategory."));
    }
    if key == ledger::UNCATEGORIZED_CATEGORY || !b.categories.iter().any(|c| c.id == key) {
        return Err(t!("Choose one of this category's subcategories."));
    }
    let children = Children::new(b);
    selector.check(&children.index, key)?;
    Ok(children)
}

#[cfg(test)]
mod tests;
