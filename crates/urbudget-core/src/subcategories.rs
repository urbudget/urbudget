//! Subcategories: optional detail under an ordinary spending category (Request 35, plan section 3).
//!
//! The budget keeps its definitions, in order, in `extra["subcategories"]`:
//! `{ "id": "sc-…", "categoryId": "food", "name": "Coffee", "archived": true }`, `archived` only
//! when true. A line names its choice in `Split.extra["subcategoryId"]`; a saved payee and a payee
//! rule beside their `categoryId`; a schedule on its template's lines. Money never moves by
//! subcategory: assignments, targets, Available, overspending and every total stay the parent's.
//!
//! - Reading is tolerant ([`Index`], [`Resolution`]): a missing list is empty, a missing or null
//!   reference is no detail, and a reference that doesn't resolve (an unknown or ambiguous ID,
//!   another category's child, a line that can't carry one) counts as the parent's own spending,
//!   with the field kept as it is. Nothing is rewritten on load.
//! - Writing is checked against what was there before ([`Before`], [`validate_write`],
//!   [`settle`]): a new choice must be an active child of the line's category on a line that can
//!   carry one, while unchanged, historical and authorized copies of older choices survive.
use crate::domain::{valid_id, valid_text, Budget, Split, Transaction};
use crate::patch::Patch;
use crate::t;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Map, Value};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

/// The budget extra holding the definitions.
pub const KEY: &str = "subcategories";
/// The field naming a choice: on a line, a saved payee, a payee rule or a template's line.
pub const REFERENCE: &str = "subcategoryId";
/// What every ID allocated for a new definition starts with. Older IDs are read as they are.
pub const ID_PREFIX: &str = "sc-";
pub const MAX_DEFINITIONS: usize = 5_000;
pub const MAX_ID_BYTES: usize = 100;
pub const MAX_NAME_BYTES: usize = 200;
/// Values the apps use in place of a category or a choice. No definition may take one, and no ID
/// starting with `__` either.
pub const RESERVED: &[&str] = &[
    "__rta", crate::ledger::UNCATEGORIZED_CATEGORY, "__none", "__any", "__other", "__new", "__line",
    "__net", "__networth", "__average", "__opening", "__income", "__spending", "__rest", "__rate",
    "__surplus", "__totalSpending", "__totalIncome", "__no_account", "__market", "__markets",
];

/// One subcategory. Unknown fields are kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    #[serde(default, flatten)]
    pub extra: Map<String, Value>,
    pub id: String,
    pub category_id: String,
    pub name: String,
    #[serde(default, deserialize_with = "null_as_false", skip_serializing_if = "is_false")]
    pub archived: bool,
}
fn null_as_false<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(d)?.unwrap_or(false))
}
fn is_false(value: &bool) -> bool {
    !*value
}

/// The definitions as stored, skipping any entry that isn't one (`domain::validate` refuses those).
pub fn definitions(b: &Budget) -> Vec<Definition> {
    parse(b.extra.get(KEY))
}
fn parse(list: Option<&Value>) -> Vec<Definition> {
    list.and_then(Value::as_array).into_iter().flatten()
        .filter_map(|d| Definition::deserialize(d).ok())
        .collect()
}

/// How names compare within a category: runs of Unicode white space as one space, no space at
/// either end, Unicode lowercase. Display keeps the name as typed. Clients use the same rule
/// (`shared/fixtures/subcategories-expected.json` lists examples).
pub fn name_key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The reference on a line, when it's a string.
pub fn child_of(s: &Split) -> Option<&str> {
    s.extra.get(REFERENCE).and_then(Value::as_str)
}

/// Sets a line's category and subcategory together: the pair beside `ledger::set_category`,
/// which it uses. `None` for the child leaves the parent's own spending.
pub fn set_pair(s: &mut Split, category: Option<String>, child: Option<String>) {
    crate::ledger::set_category(s, category);
    set_child(s, child);
}
/// Sets or clears only the child, touching the line only if it changes.
pub fn set_child(s: &mut Split, child: Option<String>) {
    match child {
        Some(id) if child_of(s) != Some(id.as_str()) => {
            s.extra.insert(REFERENCE.into(), json!(id));
        }
        None if s.extra.contains_key(REFERENCE) => {
            s.extra.remove(REFERENCE);
        }
        _ => {}
    }
}

/// Restates a line's parent, as an edit that names only a category writes it (an assistant
/// proposal, a quick change): a child of the same parent stays, and any other parent drops it.
pub fn restate(s: &mut Split, category: Option<String>) {
    if s.category_id != category {
        set_child(s, None);
    }
    crate::ledger::set_category(s, category);
}
/// The same for a stored line (a schedule template's), called before its `categoryId` is set.
pub fn restate_json(split: &mut Value, category: Option<&str>) {
    if split.get("categoryId").and_then(Value::as_str) != category {
        if let Some(line) = split.as_object_mut() {
            line.remove(REFERENCE);
        }
    }
}
/// Takes every child off a stored transaction's lines: for records only the person may label,
/// such as a schedule an assistant proposes (plan section 3.7: proposals stay parent-only).
pub fn strip_json(transaction: &mut Value) {
    for split in transaction.get_mut("splits").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(line) = split.as_object_mut() {
            line.remove(REFERENCE);
        }
    }
}

/// What a partial update says about a choice: nothing (keep it), null (clear it) or an ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Unchanged,
    Clear,
    Set(String),
}
impl Choice {
    pub fn read(record: &Value, key: &str) -> Result<Self, String> {
        match record.get(key) {
            None => Ok(Self::Unchanged),
            Some(Value::Null) => Ok(Self::Clear),
            Some(Value::String(id)) if !id.is_empty() && id.len() <= MAX_ID_BYTES => Ok(Self::Set(id.clone())),
            Some(_) => Err(t!("Invalid subcategory data.")),
        }
    }
    /// The choice after the update, from the one before it.
    pub fn apply(self, current: Option<&str>) -> Option<String> {
        match self {
            Self::Unchanged => current.map(str::to_owned),
            Self::Clear => None,
            Self::Set(id) => Some(id),
        }
    }
}

/// How a stored choice reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolution<'a> {
    /// No detail: the parent's own spending ("No subcategory").
    Plain,
    /// A child of the line's category on a line that can carry one, archived or not.
    Valid(&'a Definition),
    /// A reference that doesn't hold here. It counts as the parent's own spending.
    Unavailable(Unavailable),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// No definition has the ID.
    Unknown,
    /// More than one definition has it (independent offline additions).
    Ambiguous,
    /// The child belongs to another category than the line's.
    OtherParent,
    /// The line can't carry detail (see [`Lines`]).
    Ineligible,
}

/// The definitions indexed by ID and by parent, once per revision.
#[derive(Clone, Debug, Default)]
pub struct Index {
    list: Vec<Definition>,
    /// `None` when more than one definition has the ID.
    by_id: HashMap<String, Option<usize>>,
    by_parent: HashMap<String, Vec<usize>>,
}
impl Index {
    pub fn new(b: &Budget) -> Self {
        Self::from_list(definitions(b))
    }
    pub fn from_list(list: Vec<Definition>) -> Self {
        let mut by_id: HashMap<String, Option<usize>> = HashMap::with_capacity(list.len());
        let mut by_parent: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, d) in list.iter().enumerate() {
            by_id.entry(d.id.clone()).and_modify(|slot| *slot = None).or_insert(Some(i));
            by_parent.entry(d.category_id.clone()).or_default().push(i);
        }
        Self { list, by_id, by_parent }
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub fn len(&self) -> usize {
        self.list.len()
    }
    /// Every definition, in stored order.
    pub fn list(&self) -> &[Definition] {
        &self.list
    }
    /// The definition with this ID, unless none or several have it.
    pub fn get(&self, id: &str) -> Option<&Definition> {
        self.by_id.get(id).copied().flatten().map(|i| &self.list[i])
    }
    /// Whether any definition has this ID.
    pub fn used(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }
    /// A category's children in stored order, archived ones included.
    pub fn children<'a>(&'a self, category: &str) -> impl Iterator<Item = &'a Definition> + 'a {
        self.by_parent.get(category).into_iter().flatten().map(|i| &self.list[*i])
    }
    /// The child of `category` with this name as names compare ([`name_key`]), the first by ID.
    pub fn named(&self, category: &str, name: &str) -> Option<&Definition> {
        let key = name_key(name);
        self.children(category).filter(|d| name_key(&d.name) == key).min_by(|a, b| a.id.cmp(&b.id))
    }
    /// 1 for a name its category has once; for a name it has more than once (independent offline
    /// additions), its place among them in ID order, to show beside the name until one is renamed.
    pub fn ordinal(&self, d: &Definition) -> usize {
        let key = name_key(&d.name);
        let mut same: Vec<&str> = self.children(&d.category_id)
            .filter(|o| name_key(&o.name) == key).map(|o| o.id.as_str()).collect();
        same.sort_unstable();
        same.iter().position(|id| *id == d.id).map_or(1, |p| p + 1)
    }
    /// How `child` reads on a line of `category`. `eligible` says whether the line can carry
    /// detail; it runs only for a child of that category.
    pub fn resolve(&self, category: Option<&str>, child: Option<&str>, eligible: impl FnOnce() -> bool) -> Resolution<'_> {
        let Some(child) = child else { return Resolution::Plain };
        let d = match self.by_id.get(child) {
            None => return Resolution::Unavailable(Unavailable::Unknown),
            Some(None) => return Resolution::Unavailable(Unavailable::Ambiguous),
            Some(Some(i)) => &self.list[*i],
        };
        if category != Some(d.category_id.as_str()) {
            Resolution::Unavailable(Unavailable::OtherParent)
        } else if !eligible() {
            Resolution::Unavailable(Unavailable::Ineligible)
        } else {
            Resolution::Valid(d)
        }
    }
    /// How a transaction's line reads.
    pub fn line(&self, lines: &Lines, t: &Transaction, s: &Split) -> Resolution<'_> {
        self.resolve(s.category_id.as_deref(), child_of(s), || lines.eligible(t, s))
    }
    /// The child a line counts under, if any: the valid one, archived or not.
    pub fn line_child(&self, lines: &Lines, t: &Transaction, s: &Split) -> Option<&Definition> {
        match self.line(lines, t, s) {
            Resolution::Valid(d) => Some(d),
            _ => None,
        }
    }
    /// How a saved payee's or payee rule's default reads (`{categoryId, subcategoryId}`).
    pub fn default(&self, lines: &Lines, record: &Value) -> Resolution<'_> {
        let category = record.get("categoryId").and_then(Value::as_str);
        self.resolve(category, record.get(REFERENCE).and_then(Value::as_str), || category.is_some_and(|c| lines.ordinary(c)))
    }
}

/// Which lines can carry detail (plan section 3.1): a category-backed expense or refund with a
/// budget side. A transfer across the budget's boundary counts on the side Spending counts. Not
/// transfers within one side, transfers to or from investment accounts (`reports.rs` keeps
/// those out of spending), tracking-only entries, card payments (payment categories), starting
/// balances (they have no category), Unassigned, or placeholders such as an imported
/// Uncategorized (`workflows::placeholder`).
pub struct Lines<'a> {
    b: &'a Budget,
    accounts: OnceCell<HashMap<&'a str, bool>>,
    ordinary: OnceCell<HashSet<&'a str>>,
    invested: OnceCell<HashSet<&'a str>>,
}
impl<'a> Lines<'a> {
    pub fn new(b: &'a Budget) -> Self {
        Self { b, accounts: OnceCell::new(), ordinary: OnceCell::new(), invested: OnceCell::new() }
    }
    /// Whether a category can have children: it exists, isn't a card's payment category and
    /// isn't a placeholder.
    pub fn ordinary(&self, category: &str) -> bool {
        self.ordinary.get_or_init(|| self.b.categories.iter()
            .filter(|c| c.payment_account().is_none() && !placeholder(c))
            .map(|c| c.id.as_str()).collect())
            .contains(category)
    }
    fn on_budget(&self, account: &str) -> Option<bool> {
        self.accounts.get_or_init(|| self.b.accounts.iter().map(|a| (a.id.as_str(), a.on_budget())).collect())
            .get(account).copied()
    }
    /// Whether a line of `category` in `account`, moving money to `peer` if it's a transfer, can
    /// carry detail.
    pub fn eligible_at(&self, account: &str, peer: Option<&str>, category: Option<&str>) -> bool {
        if !category.is_some_and(|c| self.ordinary(c)) {
            return false;
        }
        let Some(here) = self.on_budget(account) else { return false };
        match peer {
            None => here,
            Some(peer) => match self.on_budget(peer) {
                Some(there) if there != here => {
                    let outside = if here { peer } else { account };
                    !self.invested.get_or_init(|| crate::investments::invested_accounts(self.b)).contains(outside)
                }
                _ => false,
            },
        }
    }
    pub fn eligible(&self, t: &Transaction, s: &Split) -> bool {
        self.eligible_at(&t.account_id, crate::ledger::transfer(s).or(t.transfer_account_id.as_deref()), s.category_id.as_deref())
    }
    /// The same for a schedule template's line, as stored JSON.
    fn eligible_json(&self, transaction: &Value, split: &Value) -> bool {
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        let peer = text(split, "transferAccountId").or_else(|| text(transaction, "transferAccountId"));
        self.eligible_at(
            transaction.get("accountId").and_then(Value::as_str).unwrap_or_default(),
            peer.as_deref(),
            split.get("categoryId").and_then(Value::as_str),
        )
    }
}
/// `workflows::placeholder` for one category.
fn placeholder(c: &crate::domain::Category) -> bool {
    c.id == "local-uncategorized" || c.name == "Uncategorized" || c.name == "Uncategorized Transactions"
}

/// Which lines a report or a filter means under a category (for 08's reports and the
/// assistant): `{"categoryId":"food"}` or `"detail":"all"` for every line, `"plain"` for the
/// parent's own spending and `"child"` with `subcategoryId` for one child. A reference that
/// doesn't resolve counts as plain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selector {
    pub category_id: String,
    #[serde(default)]
    pub detail: Detail,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Detail {
    #[default]
    All,
    Plain,
    Child,
}
impl Selector {
    pub fn matches(&self, index: &Index, lines: &Lines, t: &Transaction, s: &Split) -> bool {
        if s.category_id.as_deref() != Some(self.category_id.as_str()) {
            return false;
        }
        let child = index.line_child(lines, t, s).map(|d| d.id.as_str());
        match self.detail {
            Detail::All => true,
            Detail::Plain => child.is_none(),
            Detail::Child => child.is_some() && child == self.subcategory_id.as_deref(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Structure, as `domain::validate` checks it on every load: shapes and bounds, never whether a
// reference resolves.

fn reference_ok(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(id)) => valid_id(id),
        Some(_) => false,
    }
}
/// A line's reference is absent, null or an ID of 1–100 bytes.
pub(crate) fn check_line(s: &Split) -> Result<(), String> {
    if reference_ok(s.extra.get(REFERENCE)) { Ok(()) } else { Err(t!("Invalid subcategory data.")) }
}
/// The definitions' shape and count, and the references of saved payees, payee rules and
/// schedule templates.
pub(crate) fn validate_lists(b: &Budget) -> Result<(), String> {
    let bad = || t!("Invalid subcategory data.");
    if let Some(list) = b.extra.get(KEY).filter(|v| !v.is_null()) {
        let list = list.as_array().ok_or_else(bad)?;
        if list.len() > MAX_DEFINITIONS {
            return Err(t!("A budget can have up to 5,000 subcategories."));
        }
        for d in list {
            let text = |key: &str, ok: fn(&str) -> bool| d.get(key).and_then(Value::as_str).is_some_and(ok);
            if !(text("id", valid_id) && text("categoryId", valid_id) && text("name", valid_text)
                && d.get("archived").is_none_or(|a| a.is_null() || a.is_boolean()))
            {
                return Err(bad());
            }
        }
    }
    for key in ["payees", "payeeRules"] {
        if b.extra.get(key).and_then(Value::as_array).into_iter().flatten().any(|r| !reference_ok(r.get(REFERENCE))) {
            return Err(bad());
        }
    }
    let templates = b.extra.get("schedules").and_then(Value::as_array).into_iter().flatten();
    if templates.flat_map(|s| s.pointer("/transaction/splits").and_then(Value::as_array).into_iter().flatten())
        .any(|split| !reference_ok(split.get(REFERENCE)))
    {
        return Err(bad());
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Definitions: the three actions, and the rules any write of the list must keep.

fn text<'a>(action: &'a Value, key: &str) -> Result<&'a str, String> {
    action.get(key).and_then(Value::as_str).ok_or_else(|| t!("Invalid subcategory data."))
}
/// A name as stored: trimmed, internal spacing kept, 1–200 bytes.
fn checked_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > MAX_NAME_BYTES {
        return Err(t!("Enter a subcategory name (up to 200 characters)."));
    }
    Ok(name)
}
/// No other child of `category`, archived ones included, has this name. `except`: the one being
/// renamed.
fn check_unique_name(index: &Index, category: &str, name: &str, except: Option<&str>) -> Result<(), String> {
    let key = name_key(name);
    let mut same = index.children(category).filter(|d| Some(d.id.as_str()) != except && name_key(&d.name) == key);
    match same.next() {
        None => Ok(()),
        Some(_) if index.children(category).any(|d| Some(d.id.as_str()) != except && !d.archived && name_key(&d.name) == key) => {
            Err(t!("This category already has a subcategory named {name}.", name))
        }
        Some(_) => Err(t!("An archived subcategory named {name} is already in this category. Restore it instead.", name)),
    }
}
/// A new definition's ID: `sc-` and an opaque, non-empty rest, at most 100 bytes, no reserved
/// value, and no category or other definition with it.
fn check_new_id(b: &Budget, index: &Index, id: &str) -> Result<(), String> {
    let shaped = id.len() > ID_PREFIX.len() && id.len() <= MAX_ID_BYTES && id.starts_with(ID_PREFIX)
        && !id.starts_with("__") && !RESERVED.contains(&id);
    if !shaped || b.categories.iter().any(|c| c.id == id) || index.by_id.get(id).is_some_and(Option::is_none) {
        return Err(t!("Invalid or duplicate subcategory ID."));
    }
    Ok(())
}
fn check_parent(lines: &Lines, category: &str) -> Result<(), String> {
    if lines.ordinary(category) { Ok(()) } else { Err(t!("Choose an ordinary spending category for this subcategory.")) }
}
/// The stored entry with this ID, for an action, when exactly one has it.
fn entry_mut<'a>(b: &'a mut Budget, index: &Index, id: &str) -> Result<&'a mut Map<String, Value>, String> {
    index.get(id).ok_or_else(|| t!("Subcategory not found."))?;
    b.extra.get_mut(KEY).and_then(Value::as_array_mut).into_iter().flatten()
        .filter_map(Value::as_object_mut)
        .find(|d| d.get("id").and_then(Value::as_str) == Some(id))
        .ok_or_else(|| t!("Subcategory not found."))
}

/// `createSubcategory`: `{id, categoryId, name}`. The app allocates the ID once (`sc-` and an
/// opaque ID, `budgets::new_id`) and sends the same one on a retry: a retry with the same parent
/// and name changes nothing, anything else under that ID is refused.
pub fn create(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = text(action, "id")?;
    let category = text(action, "categoryId")?;
    let name = checked_name(text(action, "name")?)?;
    let index = Index::new(b);
    if let Some(found) = index.list.iter().find(|d| d.id == id) {
        if found.category_id == category && found.name == name && index.get(id).is_some() {
            return Ok(());
        }
        return Err(t!("Invalid or duplicate subcategory ID."));
    }
    check_new_id(b, &index, id)?;
    check_parent(&Lines::new(b), category)?;
    check_unique_name(&index, category, name, None)?;
    if index.len() >= MAX_DEFINITIONS {
        return Err(t!("A budget can have up to 5,000 subcategories."));
    }
    let entry = json!({"id": id, "categoryId": category, "name": name});
    let list = b.extra.entry(KEY).or_insert(json!([]));
    if list.is_null() {
        *list = json!([]);
    }
    list.as_array_mut().ok_or_else(|| t!("Invalid subcategory data."))?.push(entry);
    Ok(())
}
/// `renameSubcategory`: `{id, name}`. The parent never changes.
pub fn rename(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = text(action, "id")?;
    let name = checked_name(text(action, "name")?)?;
    let index = Index::new(b);
    let d = index.get(id).ok_or_else(|| t!("Subcategory not found."))?;
    if d.name == name {
        return Ok(());
    }
    check_unique_name(&index, &d.category_id, name, Some(id))?;
    entry_mut(b, &index, id)?.insert("name".into(), json!(name));
    Ok(())
}
/// `setSubcategoryArchived`: `{id, archived}`. Archiving keeps every line's choice; an archived
/// child just can't be picked again until it's restored. Nothing is ever deleted here.
pub fn set_archived(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = text(action, "id")?;
    let archived = action.get("archived").and_then(Value::as_bool).ok_or_else(|| t!("Invalid subcategory data."))?;
    let index = Index::new(b);
    let entry = entry_mut(b, &index, id)?;
    let now = entry.get("archived").and_then(Value::as_bool).unwrap_or(false);
    if archived && !now {
        entry.insert("archived".into(), json!(true));
    } else if !archived && now {
        entry.remove("archived");
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Writes (plan section 3.2): what a change may do to choices, compared with what was there.

/// What a write may have changed, for capture and for the checks: transactions by ID (`None`:
/// all), budget extras by key (`None`: all), and whether categories were added.
#[derive(Clone, Debug)]
pub struct Touched {
    transactions: Option<HashSet<String>>,
    extras: Option<HashSet<String>>,
    categories: bool,
}
impl Touched {
    /// Anything: an action or a command, which may change any record.
    pub fn all() -> Self {
        Self { transactions: None, extras: None, categories: true }
    }
    /// One transaction an app saved, and the expenses its lines pay back.
    pub fn transaction(t: &Transaction) -> Self {
        let mut ids: HashSet<String> = HashSet::from([t.id.clone()]);
        ids.extend(t.splits.iter().filter_map(crate::reimburse::link).map(str::to_owned));
        Self { transactions: Some(ids), extras: Some(HashSet::new()), categories: false }
    }
    /// What a patch changes. Deleted transactions are included for what they were: a schedule
    /// made from one carries its choice.
    pub fn patch(p: &Patch) -> Self {
        let mut ids = HashSet::new();
        if let Some(c) = &p.transactions {
            for t in &c.upsert {
                ids.insert(t.id.clone());
                ids.extend(t.splits.iter().filter_map(crate::reimburse::link).map(str::to_owned));
            }
            ids.extend(c.delete.iter().cloned());
        }
        let extras = p.extras.as_ref()
            .map(|e| e.set.keys().chain(e.delete.iter()).cloned().collect())
            .unwrap_or_default();
        Self {
            transactions: Some(ids),
            extras: Some(extras),
            categories: p.categories.as_ref().is_some_and(|c| !c.upsert.is_empty()),
        }
    }
    fn transaction_touched(&self, id: &str) -> bool {
        self.transactions.as_ref().is_none_or(|ids| ids.contains(id))
    }
    fn any_transaction(&self) -> bool {
        self.transactions.as_ref().is_none_or(|ids| !ids.is_empty())
    }
    fn extra(&self, key: &str) -> bool {
        self.extras.as_ref().is_none_or(|keys| keys.contains(key))
    }
}

#[derive(Clone, Debug)]
struct Pair {
    category: Option<String>,
    child: String,
    /// Whether it resolved then.
    valid: bool,
}
fn has(pairs: Option<&Vec<Pair>>, category: Option<&str>, child: &str) -> bool {
    pairs.is_some_and(|pairs| pairs.iter().any(|p| p.child == child && p.category.as_deref() == category))
}

/// The choices a write starts from, captured before it changes anything. Only records with a
/// reference are kept, so a budget without subcategories captures next to nothing.
#[derive(Debug, Default)]
pub struct Before {
    definitions: Option<Value>,
    /// Category IDs, when the budget has definitions a new category could collide with.
    categories: Option<HashSet<String>>,
    lines: HashMap<String, Vec<Pair>>,
    /// Template lines by schedule ID.
    templates: HashMap<String, Vec<Pair>>,
    payees: HashMap<String, Vec<Pair>>,
    rules: HashMap<String, Vec<Pair>>,
}
/// A saved payee's or rule's key: its ID, or its place when it has none.
fn record_key(record: &Value, i: usize) -> String {
    record.get("id").and_then(Value::as_str).map_or_else(|| format!("#{i}"), str::to_owned)
}
impl Before {
    pub fn capture(b: &Budget, touched: &Touched) -> Self {
        let mut before = Self {
            definitions: if touched.extra(KEY) { b.extra.get(KEY).cloned() } else { None },
            categories: (touched.categories && b.extra.get(KEY).and_then(Value::as_array).is_some_and(|l| !l.is_empty()))
                .then(|| b.categories.iter().map(|c| c.id.clone()).collect()),
            ..Self::default()
        };
        let index = OnceCell::new();
        let lines = Lines::new(b);
        let pair = |category: Option<&str>, child: &str, eligible: &dyn Fn() -> bool| Pair {
            category: category.map(str::to_owned),
            child: child.to_owned(),
            valid: matches!(index.get_or_init(|| Index::new(b)).resolve(category, Some(child), eligible), Resolution::Valid(_)),
        };
        if touched.any_transaction() {
            for t in b.transactions.iter().filter(|t| touched.transaction_touched(&t.id)) {
                let pairs: Vec<Pair> = t.splits.iter()
                    .filter_map(|s| child_of(s).map(|child| pair(s.category_id.as_deref(), child, &|| lines.eligible(t, s))))
                    .collect();
                if !pairs.is_empty() {
                    before.lines.insert(t.id.clone(), pairs);
                }
            }
        }
        // Templates are few, and an occurrence posted by any write may copy one.
        for s in b.extra.get("schedules").and_then(Value::as_array).into_iter().flatten() {
            let (Some(id), Some(transaction)) = (s.get("id").and_then(Value::as_str), s.get("transaction")) else { continue };
            let pairs: Vec<Pair> = transaction.get("splits").and_then(Value::as_array).into_iter().flatten()
                .filter_map(|split| split.get(REFERENCE).and_then(Value::as_str).map(|child| {
                    pair(split.get("categoryId").and_then(Value::as_str), child, &|| lines.eligible_json(transaction, split))
                }))
                .collect();
            if !pairs.is_empty() {
                before.templates.insert(id.to_owned(), pairs);
            }
        }
        for (key, into) in [("payees", &mut before.payees), ("payeeRules", &mut before.rules)] {
            if !touched.extra(key) {
                continue;
            }
            for (i, record) in b.extra.get(key).and_then(Value::as_array).into_iter().flatten().enumerate() {
                let Some(child) = record.get(REFERENCE).and_then(Value::as_str) else { continue };
                let category = record.get("categoryId").and_then(Value::as_str);
                into.insert(record_key(record, i), vec![pair(category, child, &|| category.is_some_and(|c| lines.ordinary(c)))]);
            }
        }
        before
    }
}

/// How a write's result is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A deliberate save the engine finishes and returns (an action, a command, a patch step):
    /// a child carried into a category or line where it no longer holds is cleared.
    Save,
    /// A result stored as sent (an app's whole budget, a finished edit): the same refusals, and a
    /// carried child left as it is, since it reads as the parent's own spending anyway.
    Check,
    /// The desktop window's draft, which also carries its undo and redo: as `Check`, and an
    /// archived choice coming back is history, not a new pick (the window's pickers offer none).
    Draft,
}

#[derive(Clone, Copy, Debug)]
enum Clear {
    Line(usize, usize),
    Template(usize, usize),
    Payee(usize),
    Rule(usize),
}

/// One choice in a changed record. `Ok(true)` keeps it, `Ok(false)` clears it (in `Mode::Save`).
fn decide(old: Option<&Vec<Pair>>, category: Option<&str>, child: &str, now: Resolution, authorized: bool, mode: Mode) -> Result<bool, String> {
    let valid = matches!(now, Resolution::Valid(_));
    let old = old.map(Vec::as_slice).unwrap_or_default();
    if let Some(p) = old.iter().find(|p| p.child == child && p.category.as_deref() == category) {
        // Unchanged: kept while it resolves, and stale data left as it was. One that held until
        // this write (the line left the budget's spending) goes.
        return Ok(valid || !p.valid);
    }
    if old.iter().any(|p| p.child == child) {
        // Carried to another category or line of the record: kept only where it still holds.
        return Ok(valid);
    }
    match now {
        Resolution::Valid(d) if !d.archived || authorized || mode == Mode::Draft => Ok(true),
        // A copy of history that no longer holds (an occurrence of a stale template) drops it.
        _ if authorized => Ok(false),
        Resolution::Valid(_) => Err(t!("This subcategory is archived. Restore it or choose another.")),
        Resolution::Unavailable(Unavailable::Ineligible) => Err(t!("Only spending from a budget account can have a subcategory.")),
        _ => Err(t!("This subcategory isn't available here. Choose another or clear it.")),
    }
}

/// The definitions' rules for a write that changed the list: new ones as [`create`] checks them,
/// no parent changes, renames without duplicates, and removal only of unused ones (the undo of a
/// create). Returns the removed IDs.
fn check_definitions(before: &[Definition], index: &Index, b: &Budget, lines: &Lines) -> Result<HashSet<String>, String> {
    if index.len() > MAX_DEFINITIONS {
        return Err(t!("A budget can have up to 5,000 subcategories."));
    }
    let mut old: HashMap<&str, &Definition> = HashMap::new();
    for d in before {
        old.entry(d.id.as_str()).or_insert(d);
    }
    for d in &index.list {
        match old.get(d.id.as_str()) {
            Some(was) if *was == d => {}
            Some(was) => {
                if was.category_id != d.category_id {
                    return Err(t!("A subcategory stays in the category it was created in."));
                }
                if index.get(&d.id).is_none() {
                    return Err(t!("Invalid or duplicate subcategory ID."));
                }
                if was.name != d.name {
                    checked_name(&d.name)?;
                    check_unique_name(index, &d.category_id, &d.name, Some(&d.id))?;
                }
            }
            None => {
                check_new_id(b, index, &d.id)?;
                check_parent(lines, &d.category_id)?;
                checked_name(&d.name)?;
                check_unique_name(index, &d.category_id, &d.name, Some(&d.id))?;
            }
        }
    }
    Ok(old.into_keys().filter(|id| !index.used(id)).map(str::to_owned).collect())
}
/// Whether anything in `b` names one of `ids`.
fn references_any(b: &Budget, ids: &HashSet<String>) -> bool {
    let named = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|id| ids.contains(id));
    b.transactions.iter().flat_map(|t| &t.splits).any(|s| named(s.extra.get(REFERENCE)))
        || ["payees", "payeeRules"].iter().any(|key| b.extra.get(*key).and_then(Value::as_array).into_iter().flatten()
            .any(|r| named(r.get(REFERENCE))))
        || b.extra.get("schedules").and_then(Value::as_array).into_iter().flatten()
            .flat_map(|s| s.pointer("/transaction/splits").and_then(Value::as_array).into_iter().flatten())
            .any(|split| named(split.get(REFERENCE)))
}

fn review(before: &Before, after: &Budget, touched: &Touched, mode: Mode) -> Result<Vec<Clear>, String> {
    let index = Index::new(after);
    let lines = Lines::new(after);
    let mut clears = vec![];
    let mut removed = HashSet::new();
    if touched.extra(KEY) && after.extra.get(KEY) != before.definitions.as_ref() {
        removed = check_definitions(&parse(before.definitions.as_ref()), &index, after, &lines)?;
    }
    if let Some(old) = before.categories.as_ref().filter(|_| !index.is_empty()) {
        if after.categories.iter().any(|c| !old.contains(&c.id) && index.used(&c.id)) {
            return Err(t!("Category data is invalid or duplicated."));
        }
    }
    if touched.any_transaction() {
        for (ti, t) in after.transactions.iter().enumerate() {
            if !touched.transaction_touched(&t.id) || !t.splits.iter().any(|s| child_of(s).is_some()) {
                continue;
            }
            let old = before.lines.get(&t.id);
            let template = t.extra.get("scheduleId").and_then(Value::as_str).and_then(|id| before.templates.get(id));
            for (si, s) in t.splits.iter().enumerate() {
                let Some(child) = child_of(s) else { continue };
                let category = s.category_id.as_deref();
                // An occurrence of its template, or money back for the expense it repays.
                let authorized = has(template, category, child)
                    || crate::reimburse::link(s).is_some_and(|e| has(before.lines.get(e), category, child));
                if !decide(old, category, child, index.line(&lines, t, s), authorized, mode)? {
                    clears.push(Clear::Line(ti, si));
                }
            }
        }
    }
    if touched.extra("schedules") {
        for (i, s) in after.extra.get("schedules").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let (Some(id), Some(transaction)) = (s.get("id").and_then(Value::as_str), s.get("transaction")) else { continue };
            let old = before.templates.get(id);
            // A transaction moved ahead into a schedule keeps what it had.
            let moved = transaction.get("id").and_then(Value::as_str).and_then(|id| before.lines.get(id));
            for (j, split) in transaction.get("splits").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let Some(child) = split.get(REFERENCE).and_then(Value::as_str) else { continue };
                let category = split.get("categoryId").and_then(Value::as_str);
                let now = index.resolve(category, Some(child), || lines.eligible_json(transaction, split));
                if !decide(old, category, child, now, has(moved, category, child), mode)? {
                    clears.push(Clear::Template(i, j));
                }
            }
        }
    }
    for (key, old, clear) in [("payees", &before.payees, Clear::Payee as fn(usize) -> Clear), ("payeeRules", &before.rules, Clear::Rule)] {
        if !touched.extra(key) {
            continue;
        }
        for (i, record) in after.extra.get(key).and_then(Value::as_array).into_iter().flatten().enumerate() {
            let Some(child) = record.get(REFERENCE).and_then(Value::as_str) else { continue };
            let category = record.get("categoryId").and_then(Value::as_str);
            if !decide(old.get(&record_key(record, i)), category, child, index.default(&lines, record), false, mode)? {
                clears.push(clear(i));
            }
        }
    }
    if !removed.is_empty() && references_any(after, &removed) {
        return Err(t!("A subcategory in use can't be deleted. Archive it instead."));
    }
    Ok(clears)
}

/// Checks a write the engine stores as it is (`Mode::Check` or `Mode::Draft`): refuses new
/// choices that don't hold, archived new picks (except in a draft) and broken definitions.
pub fn validate_write(before: &Before, after: &Budget, touched: &Touched, mode: Mode) -> Result<(), String> {
    review(before, after, touched, mode).map(drop)
}
/// Finishes a deliberate save (`Mode::Save`): refuses what [`validate_write`] refuses and clears
/// children carried where they no longer hold. The result goes back to the app as its patch.
pub fn settle(before: &Before, after: &mut Budget, touched: &Touched) -> Result<(), String> {
    for clear in review(before, after, touched, Mode::Save)? {
        let json = |b: &mut Budget, key: &str, i: usize| b.extra.get_mut(key).and_then(|v| v.get_mut(i)).and_then(Value::as_object_mut)
            .map(|record| record.remove(REFERENCE));
        match clear {
            Clear::Line(t, s) => set_child(&mut after.transactions[t].splits[s], None),
            Clear::Template(i, j) => {
                if let Some(split) = after.extra.get_mut("schedules").and_then(|v| v.get_mut(i))
                    .and_then(|s| s.pointer_mut(&format!("/transaction/splits/{j}"))).and_then(Value::as_object_mut)
                {
                    split.remove(REFERENCE);
                }
            }
            Clear::Payee(i) => { json(after, "payees", i); }
            Clear::Rule(i) => { json(after, "payeeRules", i); }
        }
    }
    Ok(())
}
/// The store's check of a change against the saved budget, before the draft takes it. Returns at
/// once for a patch that touches no choice, definition or category.
pub fn check_patch(saved: &Budget, after: &Budget, patch: &Patch, mode: Mode) -> Result<(), String> {
    let relevant = patch.transactions.as_ref().is_some_and(|c| c.upsert.iter().any(|t| t.splits.iter().any(|s| child_of(s).is_some())))
        || patch.extras.as_ref().is_some_and(|e| [KEY, "schedules", "payees", "payeeRules"].iter()
            .any(|k| e.set.contains_key(*k) || e.delete.iter().any(|d| d == k)))
        || (patch.categories.as_ref().is_some_and(|c| !c.upsert.is_empty()) && after.extra.contains_key(KEY));
    if !relevant {
        return Ok(());
    }
    let touched = Touched::patch(patch);
    validate_write(&Before::capture(saved, &touched), after, &touched, mode)
}

/// Removes children a copy may not carry: archived ones and ones that don't hold. For new
/// independent records such as a duplicate.
pub fn keep_active(index: &Index, lines: &Lines, t: &mut Transaction) {
    let drop: Vec<usize> = t.splits.iter().enumerate()
        .filter(|(_, s)| child_of(s).is_some() && !matches!(index.line(lines, t, s), Resolution::Valid(d) if !d.archived))
        .map(|(i, _)| i).collect();
    for i in drop {
        set_child(&mut t.splits[i], None);
    }
}
/// Removes children an occurrence of a template may not carry: ones that don't hold. An archived
/// one recurs until the template changes.
pub fn keep_valid(index: &Index, lines: &Lines, t: &mut Transaction) {
    let drop: Vec<usize> = t.splits.iter().enumerate()
        .filter(|(_, s)| child_of(s).is_some() && !matches!(index.line(lines, t, s), Resolution::Valid(_)))
        .map(|(i, _)| i).collect();
    for i in drop {
        set_child(&mut t.splits[i], None);
    }
}

#[cfg(test)]
mod tests;
