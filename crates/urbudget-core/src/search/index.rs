//! The open budget's search index (plan section 5, "Open budget"; section 6, "Fields").
//!
//! Built once per prepared revision from a copy of the budget, on a worker, and never per
//! keystroke. It keeps the copy (answers read it, at the same revision as the rows) and, beside
//! it, only folded text of **allowlisted display fields** with references to their records:
//!
//! - transactions: the matcher's prepared index ([`RegisterIndex`]: payee, memo, accounts,
//!   categories, amounts, dates, clearing, flag and approval on each side and line), the same one
//!   every register and **See all** query, so global search's Transactions group and the register
//!   it opens agree on every receipt and line;
//! - categories with group and subcategory names (hidden and archived ones too, marked inactive);
//! - accounts with their notes, category notes, saved payee names, custom flag names;
//! - schedule templates (paused ones too), and holdings' visible name and symbol.
//!
//! Nothing else in `extra` is read: never `source`, `sourceExport`, `bankImportIds`, raw bank or
//! SMS data, assistant data, holdings' `conid`, `isin`, `figi` or `exchange`.
//!
//! Repeated names (a payee on many records, a category's group) share one folded string.
//! Calculations are not here: `engine::Caches` keeps them by calculation context.
use super::contract::BudgetIdentity;
use super::matcher::RegisterIndex;
use super::normalize::discovery as fold;
use crate::domain::{AccountKind, Budget, Transaction};
use crate::patch::Patch;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Folded strings shared across records.
#[derive(Default)]
struct Shared(HashMap<String, Arc<str>>);
impl Shared {
    fn get(&mut self, raw: &str) -> Arc<str> {
        if let Some(s) = self.0.get(raw) {
            return s.clone();
        }
        let folded: Arc<str> = fold(raw).into();
        self.0.insert(raw.to_owned(), folded.clone());
        folded
    }
}

#[derive(Clone, Debug)]
pub struct AccountEntry {
    pub id: String,
    pub name: String,
    pub folded: Arc<str>,
    pub kind: AccountKind,
    pub archived: bool,
    pub note: Option<Box<str>>,
}

#[derive(Clone, Debug)]
pub struct CategoryEntry {
    pub id: String,
    pub name: String,
    pub group: String,
    pub folded: Arc<str>,
    pub hidden: bool,
    /// A card's payment category: the card's account id.
    pub payment_account: Option<String>,
    pub note: Option<Box<str>>,
    /// 1 unless another category in the same group has the same name.
    pub ordinal: u32,
}

#[derive(Clone, Debug)]
pub struct GroupEntry {
    pub name: String,
    pub folded: Arc<str>,
}

#[derive(Clone, Debug)]
pub struct ChildEntry {
    pub id: String,
    pub category_id: String,
    pub name: String,
    pub folded: Arc<str>,
    pub archived: bool,
    /// Its place among the parent's children with the same name, in ID order; 0 when the name
    /// is its own.
    pub ordinal: u32,
}

#[derive(Clone, Debug)]
pub struct PayeeEntry {
    /// The exact stored spelling: Payee is.
    pub name: String,
    pub folded: Arc<str>,
    /// Saved transactions naming it on the receipt or a split.
    pub count: u32,
    pub last_date: String,
}

#[derive(Clone, Debug)]
pub struct ScheduleEntry {
    pub id: String,
    pub payee: String,
    pub folded: Arc<str>,
    pub account_id: String,
    pub amount: i64,
    pub frequency: String,
    pub next_date: Option<String>,
    pub paused: bool,
    pub category_id: Option<String>,
    /// The account a scheduled transfer moves to (what names one without a payee).
    pub transfer_account_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct HoldingEntry {
    pub account_id: String,
    pub symbol: String,
    pub name: String,
    pub folded: Arc<str>,
    pub value: i64,
    pub as_of: String,
}

/// What a build kept, for the memory check (S15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub transactions: usize,
    pub lines: usize,
    pub shared_strings: usize,
}

/// The prepared index of one budget revision.
pub struct BudgetIndex {
    pub identity: BudgetIdentity,
    pub budget: Arc<Budget>,
    pub accounts: Vec<AccountEntry>,
    pub categories: Vec<CategoryEntry>,
    pub groups: Vec<GroupEntry>,
    /// The children a person can pick (`subcategories`, as the Budget page offers them): not an
    /// ID two definitions share, nor a child of a category that no longer exists.
    pub children: Vec<ChildEntry>,
    /// The subcategory definitions, to resolve the child a line counts under
    /// (`subcategories::Index::line_child`).
    pub definitions: crate::subcategories::Index,
    pub payees: Vec<PayeeEntry>,
    /// Transaction membership and matched lines: the matcher's index of this revision, in the
    /// copy's order (its receipt `i` is `budget.transactions[i]`).
    pub register: RegisterIndex,
    pub schedules: Vec<ScheduleEntry>,
    /// The schedules couldn't be read: the Bills group is partial.
    pub schedules_incomplete: bool,
    pub holdings: Vec<HoldingEntry>,
    pub flag_names: Vec<(String, String)>,
    pub moves: Vec<super::moves::MoneyMove>,
    pub by_id: HashMap<String, u32>,
    /// The budget's `dateFormat`.
    pub date_format: String,
    pub stats: Stats,
}

fn note(extra: &serde_json::Map<String, Value>) -> Option<Box<str>> {
    extra.get("note").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).map(|n| fold(n).into())
}

impl BudgetIndex {
    /// Indexes `budget` (a copy the caller no longer changes) for `identity`.
    pub fn build(budget: Arc<Budget>, identity: BudgetIdentity) -> Self {
        let mut shared = Shared::default();
        let b = &*budget;
        let accounts: Vec<AccountEntry> = b
            .accounts
            .iter()
            .map(|a| AccountEntry { id: a.id.clone(), name: a.name.clone(), folded: shared.get(&a.name), kind: a.kind, archived: a.archived, note: note(&a.extra) })
            .collect();
        let mut categories: Vec<CategoryEntry> = b
            .categories
            .iter()
            .map(|c| CategoryEntry {
                id: c.id.clone(),
                name: c.name.clone(),
                group: c.group.clone(),
                folded: shared.get(&c.name),
                hidden: c.extra.get("hidden").and_then(Value::as_bool).unwrap_or(false),
                payment_account: c.payment_account().map(str::to_owned),
                note: note(&c.extra),
                ordinal: 1,
            })
            .collect();
        // Duplicate names within a group are told apart by a stable ordinal (id order).
        let mut same: BTreeMap<(String, Arc<str>), Vec<usize>> = BTreeMap::new();
        for (i, c) in categories.iter().enumerate() {
            same.entry((c.group.clone(), c.folded.clone())).or_default().push(i);
        }
        for list in same.values().filter(|l| l.len() > 1) {
            let mut ids: Vec<(String, usize)> = list.iter().map(|&i| (categories[i].id.clone(), i)).collect();
            ids.sort();
            for (n, (_, i)) in ids.into_iter().enumerate() {
                categories[i].ordinal = n as u32 + 1;
            }
        }
        let mut groups: Vec<GroupEntry> = vec![];
        for c in &b.categories {
            if !groups.iter().any(|g| g.name == c.group) {
                groups.push(GroupEntry { name: c.group.clone(), folded: shared.get(&c.group) });
            }
        }
        let definitions = crate::subcategories::Index::new(b);
        let children: Vec<ChildEntry> = definitions
            .list()
            .iter()
            .filter(|d| definitions.get(&d.id).is_some() && b.categories.iter().any(|c| c.id == d.category_id))
            .map(|d| ChildEntry {
                id: d.id.clone(),
                category_id: d.category_id.clone(),
                name: d.name.clone(),
                folded: shared.get(&d.name),
                archived: d.archived,
                ordinal: {
                    let key = crate::subcategories::name_key(&d.name);
                    let shared = definitions.children(&d.category_id).any(|o| o.id != d.id && crate::subcategories::name_key(&o.name) == key);
                    if shared { definitions.ordinal(d) as u32 } else { 0 }
                },
            })
            .collect();
        let (schedules, schedules_incomplete) = match crate::schedules::read(b) {
            Ok(list) => (
                list.into_iter()
                    .map(|s| ScheduleEntry {
                        folded: shared.get(&s.transaction.payee),
                        payee: s.transaction.payee.clone(),
                        account_id: s.transaction.account_id.clone(),
                        amount: s.transaction.amount,
                        category_id: s.transaction.splits.iter().find_map(|p| p.category_id.clone()),
                        transfer_account_id: s.transaction.transfer_account_id.clone(),
                        frequency: s.frequency,
                        next_date: s.next_date,
                        paused: s.paused,
                        id: s.id,
                    })
                    .collect(),
                false,
            ),
            Err(_) => (vec![], true),
        };
        let holdings: Vec<HoldingEntry> = crate::investments::read(b)
            .into_iter()
            .flat_map(|h| {
                let (account, as_of) = (h.account_id.clone(), h.as_of.clone());
                h.positions.into_iter().map(move |p| (account.clone(), as_of.clone(), p))
            })
            .map(|(account_id, as_of, p)| HoldingEntry {
                folded: shared.get(&format!("{} {}", p.symbol, p.name)),
                account_id,
                symbol: p.symbol,
                name: p.name,
                value: p.value,
                as_of,
            })
            .collect();
        let flag_names = b
            .extra
            .get("flagNames")
            .and_then(Value::as_object)
            .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
            .unwrap_or_default();
        let date_format = b.extra.get("dateFormat").and_then(Value::as_str).unwrap_or("iso").to_owned();
        let mut index = BudgetIndex {
            identity,
            moves: super::moves::read(b),
            accounts,
            categories,
            groups,
            children,
            definitions,
            payees: vec![],
            register: RegisterIndex::prepare(b),
            schedules,
            schedules_incomplete,
            holdings,
            flag_names,
            by_id: positions(b),
            date_format,
            stats: Stats::default(),
            budget: budget.clone(),
        };
        index.payees = payees(&budget, &mut shared);
        index.stats = index.measure(shared.0.len());
        index
    }

    fn measure(&self, shared_strings: usize) -> Stats {
        Stats { transactions: self.budget.transactions.len(), lines: self.budget.transactions.iter().map(|t| t.splits.len()).sum(), shared_strings }
    }

    /// The saved transaction at a position of the copy (and of [`Self::register`]).
    pub fn tx_at(&self, pos: usize) -> &Transaction {
        &self.budget.transactions[pos]
    }

    pub fn transaction(&self, id: &str) -> Option<&Transaction> {
        self.by_id.get(id).map(|&p| &self.budget.transactions[p as usize])
    }

    pub fn account(&self, id: &str) -> Option<&AccountEntry> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn category(&self, id: &str) -> Option<&CategoryEntry> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// The display path of a category, or of a child under it.
    pub fn path(&self, category: &str, child: Option<&str>) -> Vec<String> {
        let Some(c) = self.category(category) else { return vec![] };
        let mut path = vec![c.group.clone(), c.name.clone()];
        if let Some(d) = child.and_then(|id| self.children.iter().find(|d| d.id == id && d.category_id == category)) {
            path.push(d.name.clone());
        }
        path
    }

    /// The index of the budget with `patch` applied, reusing every unchanged transaction's
    /// matcher entry. A change to accounts, categories, subcategories, the currency, schedules or
    /// anything else names and amounts depend on rebuilds the whole index from the patched copy
    /// (still without reading the store).
    pub fn refreshed(&self, patch: Patch, identity: BudgetIdentity) -> Self {
        let names_changed = patch.accounts.is_some() || patch.categories.is_some() || patch.currency.is_some()
            || patch.extras.as_ref().is_some_and(|e| e.set.keys().chain(e.delete.iter()).any(|k| k != "moneyMoves" && k != "payees"));
        let changed: Vec<String> = patch.transactions.as_ref().map(|c| c.upsert.iter().map(|t| t.id.clone()).collect()).unwrap_or_default();
        let mut budget = (*self.budget).clone();
        patch.apply(&mut budget);
        let budget = Arc::new(budget);
        if names_changed || patch_touched_schedules(&self.budget, &budget) {
            return Self::build(budget, identity);
        }
        let mut shared = Shared::default();
        let changed: HashSet<&str> = changed.iter().map(String::as_str).collect();
        let mut index = BudgetIndex {
            identity,
            budget: budget.clone(),
            accounts: self.accounts.clone(),
            categories: self.categories.clone(),
            groups: self.groups.clone(),
            children: self.children.clone(),
            definitions: self.definitions.clone(),
            payees: vec![],
            register: self.register.refreshed(&budget, &changed),
            schedules: self.schedules.clone(),
            schedules_incomplete: self.schedules_incomplete,
            holdings: self.holdings.clone(),
            flag_names: self.flag_names.clone(),
            moves: super::moves::read(&budget),
            by_id: positions(&budget),
            date_format: self.date_format.clone(),
            stats: Stats::default(),
        };
        index.payees = payees(&budget, &mut shared);
        index.stats = index.measure(shared.0.len());
        index
    }
}

/// Each transaction's position in the copy, by id.
fn positions(b: &Budget) -> HashMap<String, u32> {
    b.transactions.iter().enumerate().map(|(i, t)| (t.id.clone(), i as u32)).collect()
}

fn patch_touched_schedules(before: &Budget, after: &Budget) -> bool {
    before.extra.get("schedules") != after.extra.get("schedules")
}

/// Every payee spelling on receipts, splits and the saved payee list, with how many saved
/// transactions name it. Similar spellings stay separate rows (Payee is uses the exact one).
fn payees(b: &Budget, shared: &mut Shared) -> Vec<PayeeEntry> {
    let mut found: HashMap<&str, (u32, &str)> = HashMap::new();
    for t in &b.transactions {
        let mut names: Vec<&str> = vec![t.payee.as_str()];
        for s in &t.splits {
            if let Some(p) = s.extra.get("payee").and_then(Value::as_str).filter(|p| !p.is_empty()) {
                if !names.contains(&p) {
                    names.push(p);
                }
            }
        }
        for name in names.into_iter().filter(|n| !n.trim().is_empty()) {
            let e = found.entry(name).or_insert((0, ""));
            e.0 += 1;
            if t.date.as_str() > e.1 {
                e.1 = &t.date;
            }
        }
    }
    for p in b.extra.get("payees").and_then(Value::as_array).into_iter().flatten() {
        if p.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(name) = p.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty() && !n.starts_with("Transfer : ")) {
            found.entry(name).or_insert((0, ""));
        }
    }
    let mut list: Vec<PayeeEntry> = found
        .into_iter()
        .map(|(name, (count, last))| PayeeEntry { folded: shared.get(name), name: name.to_owned(), count, last_date: last.to_owned() })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::query::{Query, ResolvedQuery};
    use crate::search::tests::sample;

    /// The receipts the index's matcher finds for `text` on `account`'s register ("" for all).
    fn ids(index: &BudgetIndex, account: &str, text: &str) -> Vec<String> {
        let q = ResolvedQuery::resolve(&Query { text: text.into(), ..Default::default() }, account, "2026-12-17", index.register.format()).unwrap();
        index.register.hits(&q, &index.register.query(&q)).into_iter().map(|h| h.id).collect()
    }

    #[test]
    fn only_allowlisted_fields_are_indexed() {
        let mut b = sample();
        // Private and raw fields beside the visible ones.
        b.transactions[0].extra.insert("source".into(), serde_json::json!({"memo": "secret-source"}));
        b.transactions[0].extra.insert("bankImportIds".into(), serde_json::json!(["secret-import"]));
        b.transactions[0].extra.insert("importedPayee".into(), serde_json::json!("secret-bank"));
        b.extra.insert("sourceExport".into(), serde_json::json!("secret-export"));
        let index = BudgetIndex::build(Arc::new(b), BudgetIdentity::default());
        for account in ["", "checking", "savings"] {
            assert!(ids(&index, account, "secret").is_empty(), "{account}");
        }
        // Each receiving leg's memo, on the account it reaches.
        assert_eq!((ids(&index, "savings", "reserve"), ids(&index, "savings", "vault")), (vec!["legs".to_owned()], vec!["legs".to_owned()]));
        assert_eq!((index.stats.transactions, index.register.len()), (5, 5));
        // Payees: exact spellings with counts, the split's own payee included.
        let names: Vec<(&str, u32)> = index.payees.iter().map(|p| (p.name.as_str(), p.count)).collect();
        assert!(names.contains(&("Maple Market", 2)) && names.contains(&("Maple Market Express", 1)) && names.contains(&("Elm counter", 1)), "{names:?}");
    }

    #[test]
    fn a_transaction_patch_reindexes_only_what_changed() {
        let b = sample();
        let index = BudgetIndex::build(Arc::new(b.clone()), BudgetIdentity::default());
        let mut after = b.clone();
        after.transactions[1].memo = "Weekly shop".into();
        after.transactions.retain(|t| t.id != "other");
        let patch = Patch::diff(&b, &after);
        let next = index.refreshed(patch, BudgetIdentity { id: "x".into(), token: "t2".into(), draft_generation: 0 });
        assert_eq!(next.register.len(), 4);
        assert!(next.transaction("other").is_none());
        assert_eq!(ids(&next, "", "weekly"), vec!["small".to_owned()]);
        assert!(ids(&next, "", "express").is_empty());
        assert_eq!(next.identity.token, "t2");
        // The matcher's receipts are the copy's, in its order.
        let order: Vec<&str> = after.transactions.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(next.register.ids().iter().map(String::as_str).collect::<Vec<_>>(), order);
        for (pos, id) in order.iter().enumerate() {
            assert_eq!((next.tx_at(pos).id.as_str(), next.by_id[*id] as usize), (*id, pos));
        }
        assert!(!next.payees.iter().any(|p| p.name == "Maple Market Express"));
    }
}
