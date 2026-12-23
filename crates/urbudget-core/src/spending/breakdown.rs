//! A parent category's spending by subcategory (Request 35, plan section 4), each from one pass of
//! the spending visitor over one revision: its rows for a report's filter ([`breakdown`]) and as a
//! CSV by month ([`csv`]), and every category's rows for a budget month ([`activity`]). The lines
//! behind a row are `reports::details_of`'s, with the same selector. The Spending report carries
//! its own rows (`reports::figures::Subcategories`), from the report's pass.
//!
//! - The request is the report's filter plus the parent (`parentCategoryId`). The parent narrows
//!   the filter's categories: a filter that leaves the parent out gives no rows, never every
//!   category's.
//! - A line counts under the child it resolves to (`subcategories::Index::line_child`, archived
//!   children included) and otherwise under **No subcategory** (`subcategoryId: null`): a plain
//!   line, or a reference that doesn't hold here.
//! - Lines of zero are left out before anything is added up, as `reports::details` does; a row
//!   with activity that nets to zero, and a refund-only row, stay.
//! - A selector (`LineSelector`) adds the selection's subtotal; the parent's total and every row
//!   stay, so All transactions is always one step away.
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
    /// The categories with subcategories, archived ones included: the ones with rows to show.
    pub fn parents(&self) -> HashSet<&str> {
        self.index.list().iter().map(|d| d.category_id.as_str()).collect()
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

/// Which bucket of a parent a row is, as apps name it: a child, or No subcategory
/// (`subcategoryId: null`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bucket {
    pub subcategory_id: Option<String>,
    /// The child's name as saved; left out for No subcategory, whose name each app gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub archived: bool,
    /// Its place among same-named children of the parent, in ID order, when the name is shared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<usize>,
}
impl Bucket {
    pub fn of(index: &Index, child: Option<&Definition>) -> Self {
        let Some(d) = child else { return Self::default() };
        let shared = index.children(&d.category_id).filter(|o| name_key(&o.name) == name_key(&d.name)).count() > 1;
        Self {
            subcategory_id: Some(d.id.clone()),
            name: Some(d.name.clone()),
            archived: d.archived,
            ordinal: shared.then(|| index.ordinal(d)),
        }
    }
}

/// One bucket of the parent and what was spent in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    #[serde(flatten)]
    pub bucket: Bucket,
    /// Spending is positive, refunds negative: the row can be zero or below.
    pub amount: i64,
    /// Distinct saved transactions with a line in the row. One transaction can be in several rows.
    pub transaction_count: usize,
    pub line_count: usize,
}
fn is_false(v: &bool) -> bool {
    !*v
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Selected>,
}

/// `subcategoryActivity`: a budget month's rows for every category with subcategories.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub month: String,
    pub categories: BTreeMap<String, CategoryActivity>,
}

/// A category's spending by subcategory in a budget month, beside its Activity as Budget shows it:
/// every eligible account and no report's exclusions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryActivity {
    /// The category's spending: every row added up. In `Breakdown::rows`' order.
    pub total: i64,
    pub rows: Vec<Row>,
    /// The category's budget Activity (spending negative).
    pub activity: i64,
    /// What Activity counts that Spending leaves out (money moved to or from investments), signed
    /// as Activity: `activity + total`. Zero when there's none.
    pub excluded: i64,
    /// The category's own row beside its subcategories, as spending (positive spent): its Activity
    /// less what the subcategories spent, so the rows add up to the Activity. It is No
    /// subcategory's row less `excluded`.
    pub own: i64,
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
pub(crate) fn positions(index: &Index, parent: &str) -> HashMap<String, usize> {
    index.children(parent).enumerate().map(|(i, d)| (d.id.clone(), i)).collect()
}

/// A parent's buckets as they fill, one per child with lines and one for its plain lines.
#[derive(Default)]
struct Buckets(BTreeMap<Option<String>, (Option<Definition>, Tally)>);
impl Buckets {
    fn add(&mut self, line: &Line, child: Option<&Definition>) {
        self.0.entry(child.map(|d| d.id.clone())).or_insert_with(|| (child.cloned(), Tally::default())).1.add(line);
    }
    /// By spending, most first, then in the children's saved order; No subcategory last.
    fn rows(&self, index: &Index, parent: &str) -> Vec<Row> {
        let order = positions(index, parent);
        let mut rows: Vec<Row> = self.0.values().map(|(child, tally)| Row {
            bucket: Bucket::of(index, child.as_ref()),
            amount: tally.amount,
            transaction_count: tally.transactions.len(),
            line_count: tally.lines,
        }).collect();
        rows.sort_by_key(|r| rank(&order, r.bucket.subcategory_id.as_deref(), r.amount));
        rows
    }
}

/// Where a bucket goes among its parent's: No subcategory last, else by spending, most first, and
/// alike in the children's saved order.
pub(crate) fn rank(order: &HashMap<String, usize>, child: Option<&str>, amount: i64) -> (bool, std::cmp::Reverse<i64>, usize) {
    (child.is_none(), std::cmp::Reverse(amount), child.map_or(usize::MAX, |id| order.get(id).copied().unwrap_or(usize::MAX - 1)))
}

/// `subcategoryBreakdown`: a parent's rows from one revision and one pass.
pub fn breakdown(b: &Budget, request: &Request) -> Result<Breakdown, String> {
    let children = checked(b, request)?;
    let mut buckets = Buckets::default();
    let (mut whole, mut chosen) = (Tally::default(), Tally::default());
    each_line(b, request, &children, |line, child| {
        buckets.add(line, child);
        whole.add(line);
        if request.selector.as_ref().is_some_and(|s| s.takes(child.map(|d| d.id.as_str()))) {
            chosen.add(line);
        }
    })?;
    Ok(Breakdown {
        rows: buckets.rows(&children.index, &request.parent_category_id),
        parent_category_id: request.parent_category_id.clone(),
        from: request.from.clone(),
        to: request.to.clone(),
        total: whole.amount,
        transaction_count: whole.transactions.len(),
        line_count: whole.lines,
        selected: request.selector.as_ref().map(|s| Selected {
            detail: s.detail,
            subcategory_id: s.subcategory_id.clone(),
            amount: chosen.amount,
            transaction_count: chosen.transactions.len(),
            line_count: chosen.lines,
        }),
    })
}

/// `subcategoryActivity`: the rows under every category with subcategories in a budget month, from
/// one pass and one month's calculation, however many categories have them. A budget without
/// subcategories works nothing out.
pub fn activity(b: &Budget, month: &str) -> Result<Activity, String> {
    if !crate::domain::valid_month(month) {
        return Err(t!("Choose valid months."));
    }
    let children = Children::new(b);
    let parents: HashSet<&str> = children.parents().into_iter().filter(|id| b.categories.iter().any(|c| c.id == *id)).collect();
    let mut categories = BTreeMap::new();
    if !parents.is_empty() {
        let mut buckets: HashMap<String, Buckets> = HashMap::new();
        let filter = Filter { from: month.to_owned(), to: month.to_owned(), account_ids: vec![], category_ids: vec![] };
        visit(b, &filter, |line| {
            if line.amount != 0 && parents.contains(line.category_id) {
                buckets.entry(line.category_id.to_owned()).or_default().add(line, children.of(line));
            }
        })?;
        let summary = crate::engine::calculate(b, month)?;
        for parent in parents {
            let rows = buckets.get(parent).map(|b| b.rows(&children.index, parent)).unwrap_or_default();
            let total: i64 = rows.iter().map(|r| r.amount).sum();
            let labelled: i64 = rows.iter().filter(|r| r.bucket.subcategory_id.is_some()).map(|r| r.amount).sum();
            let activity = summary.categories.iter().find(|c| c.id == parent).map_or(0, |c| c.activity);
            categories.insert(parent.to_owned(), CategoryActivity { total, rows, activity, excluded: activity + total, own: -activity - labelled });
        }
    }
    Ok(Activity { month: month.to_owned(), categories })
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
