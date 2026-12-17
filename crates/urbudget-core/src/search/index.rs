//! The open budget's search index (plan section 5, "Open budget"; section 6, "Fields").
//!
//! Built once per prepared revision from a copy of the budget, on a worker, and never per
//! keystroke. It keeps the copy (answers read it, at the same revision as the rows) and, beside
//! it, only folded text of **allowlisted display fields** with references to their records:
//!
//! - transactions: payee (receipt and split), memo (receipt, split and transfer leg), the
//!   account's name, and `importedPayee` for clients that show bank names; amounts, dates,
//!   status, flag and approval are read from the record itself;
//! - categories with group and subcategory names (hidden and archived ones too, marked inactive);
//! - accounts with their notes, category notes, saved payee names, custom flag names;
//! - schedule templates (paused ones too), and holdings' visible name and symbol.
//!
//! Nothing else in `extra` is read: never `source`, `sourceExport`, `bankImportIds`, raw bank or
//! SMS data, assistant data, holdings' `conid`, `isin`, `figi` or `exchange`.
//!
//! Repeated names (a payee on thousands of receipts, a category on every line) share one folded
//! string. Calculations are not here: `engine::Caches` keeps them by calculation context.
use super::contract::BudgetIdentity;
use super::text::fold;
use crate::domain::{AccountKind, Budget, Transaction};
use crate::patch::Patch;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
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

/// One split's folded text.
#[derive(Clone, Debug)]
pub struct LineText {
    /// The split's position in the saved record (`spending::Line::ordinal`).
    pub ordinal: u32,
    /// "group category child", folded.
    pub category: Option<Arc<str>>,
    pub payee: Option<Arc<str>>,
    pub memo: Option<Box<str>>,
    /// A transfer leg: the receiving side's memo and the peer account's name.
    pub leg_memo: Option<Box<str>>,
    pub peer: Option<Arc<str>>,
}

/// One saved transaction's folded text, by its position in the copy.
#[derive(Clone, Debug)]
pub struct TxEntry {
    pub pos: u32,
    pub payee: Arc<str>,
    pub memo: Box<str>,
    pub account: Arc<str>,
    pub imported: Option<Arc<str>>,
    pub lines: Box<[LineText]>,
}

/// What a build kept, for the memory check (S15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub transactions: usize,
    pub lines: usize,
    pub shared_strings: usize,
    /// Approximate bytes of folded text and entries (not the budget copy).
    pub text_bytes: usize,
}

/// The prepared index of one budget revision.
pub struct BudgetIndex {
    pub identity: BudgetIdentity,
    pub budget: Arc<Budget>,
    pub accounts: Vec<AccountEntry>,
    pub categories: Vec<CategoryEntry>,
    pub groups: Vec<GroupEntry>,
    pub children: Vec<ChildEntry>,
    pub payees: Vec<PayeeEntry>,
    pub transactions: Vec<TxEntry>,
    pub schedules: Vec<ScheduleEntry>,
    /// The schedules couldn't be read: the Bills group is partial.
    pub schedules_incomplete: bool,
    pub holdings: Vec<HoldingEntry>,
    pub flag_names: Vec<(String, String)>,
    pub moves: Vec<super::moves::MoneyMove>,
    pub by_id: HashMap<String, u32>,
    /// The budget's `dateFormat` and decimal separator.
    pub date_format: String,
    pub decimal: String,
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
            .map(|d| ChildEntry {
                id: d.id.clone(),
                category_id: d.category_id.clone(),
                name: d.name.clone(),
                folded: shared.get(&d.name),
                archived: d.archived,
                ordinal: definitions.ordinal(d) as u32,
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
        let decimal = b.extra.get("numberFormat").and_then(|n| n.get("decimal")).and_then(Value::as_str).unwrap_or(".").to_owned();
        let mut index = BudgetIndex {
            identity,
            moves: super::moves::read(b),
            accounts,
            categories,
            groups,
            children,
            payees: vec![],
            transactions: Vec::with_capacity(b.transactions.len()),
            schedules,
            schedules_incomplete,
            holdings,
            flag_names,
            by_id: HashMap::with_capacity(b.transactions.len()),
            date_format,
            decimal,
            stats: Stats::default(),
            budget: budget.clone(),
        };
        let names = index.line_names(&mut shared);
        for (pos, t) in budget.transactions.iter().enumerate() {
            let entry = index.entry(pos as u32, t, &names, &mut shared);
            index.by_id.insert(t.id.clone(), pos as u32);
            index.transactions.push(entry);
        }
        index.payees = payees(&budget, &mut shared);
        index.stats = index.measure(shared.0.len());
        index
    }

    /// Folded "group category child" for every category and child, and account names.
    fn line_names(&self, shared: &mut Shared) -> LineNames {
        let mut categories = HashMap::new();
        for c in &self.categories {
            categories.insert((c.id.clone(), None), shared.get(&format!("{} {}", c.group, c.name)));
        }
        for d in &self.children {
            if let Some(c) = self.categories.iter().find(|c| c.id == d.category_id) {
                categories.insert((c.id.clone(), Some(d.id.clone())), shared.get(&format!("{} {} {}", c.group, c.name, d.name)));
            }
        }
        let accounts = self.accounts.iter().map(|a| (a.id.clone(), a.folded.clone())).collect();
        LineNames { categories, accounts }
    }

    fn entry(&self, pos: u32, t: &Transaction, names: &LineNames, shared: &mut Shared) -> TxEntry {
        let lines = t
            .splits
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let text = |k: &str| s.extra.get(k).and_then(Value::as_str).filter(|v| !v.is_empty());
                let child = crate::subcategories::child_of(s).map(str::to_owned);
                let category = s.category_id.as_ref().and_then(|c| names.categories.get(&(c.clone(), child)).or_else(|| names.categories.get(&(c.clone(), None)))).cloned();
                let peer = crate::ledger::transfer(s).and_then(|p| names.accounts.get(p)).cloned();
                let leg_memo = s.extra.get("transferSource").and_then(|v| v.get("memo")).and_then(Value::as_str).filter(|m| !m.is_empty()).map(|m| fold(m).into());
                LineText {
                    ordinal: i as u32,
                    category,
                    payee: text("payee").map(|p| shared.get(p)),
                    memo: text("memo").map(|m| fold(m).into()),
                    leg_memo,
                    peer,
                }
            })
            .collect();
        TxEntry {
            pos,
            payee: shared.get(&t.payee),
            memo: fold(&t.memo).into(),
            account: names.accounts.get(&t.account_id).cloned().unwrap_or_else(|| "".into()),
            imported: t.extra.get("importedPayee").and_then(Value::as_str).filter(|p| !p.trim().is_empty()).map(|p| shared.get(p)),
            lines,
        }
    }

    fn measure(&self, shared_strings: usize) -> Stats {
        let lines: usize = self.transactions.iter().map(|t| t.lines.len()).sum();
        let text: usize = self
            .transactions
            .iter()
            .map(|t| {
                std::mem::size_of::<TxEntry>()
                    + t.memo.len()
                    + t.lines.iter().map(|l| std::mem::size_of::<LineText>() + l.memo.as_ref().map_or(0, |m| m.len()) + l.leg_memo.as_ref().map_or(0, |m| m.len())).sum::<usize>()
            })
            .sum();
        Stats { transactions: self.transactions.len(), lines, shared_strings, text_bytes: text + self.by_id.len() * 48 }
    }

    /// The saved transaction at an index position.
    pub fn tx(&self, entry: &TxEntry) -> &Transaction {
        &self.budget.transactions[entry.pos as usize]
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
    /// entry. A change to accounts, categories, subcategories or anything else names depend on
    /// rebuilds the whole index from the patched copy (still without reading the store).
    pub fn refreshed(&self, patch: Patch, identity: BudgetIdentity) -> Self {
        let names_changed = patch.accounts.is_some() || patch.categories.is_some()
            || patch.extras.as_ref().is_some_and(|e| e.set.keys().chain(e.delete.iter()).any(|k| k != "moneyMoves" && k != "payees"));
        let changed: Vec<String> = patch.transactions.as_ref().map(|c| c.upsert.iter().map(|t| t.id.clone()).collect()).unwrap_or_default();
        let mut budget = (*self.budget).clone();
        patch.apply(&mut budget);
        let budget = Arc::new(budget);
        if names_changed {
            return Self::build(budget, identity);
        }
        let mut shared = Shared::default();
        for t in &self.transactions {
            shared.0.entry(self.tx(t).payee.clone()).or_insert_with(|| t.payee.clone());
        }
        let mut index = BudgetIndex {
            identity,
            budget: budget.clone(),
            accounts: self.accounts.clone(),
            categories: self.categories.clone(),
            groups: self.groups.clone(),
            children: self.children.clone(),
            payees: vec![],
            transactions: Vec::with_capacity(budget.transactions.len()),
            schedules: self.schedules.clone(),
            schedules_incomplete: self.schedules_incomplete,
            holdings: self.holdings.clone(),
            flag_names: self.flag_names.clone(),
            moves: super::moves::read(&budget),
            by_id: HashMap::with_capacity(budget.transactions.len()),
            date_format: self.date_format.clone(),
            decimal: self.decimal.clone(),
            stats: Stats::default(),
        };
        // Schedules live in extras: reread them only when the patch touched extras.
        if patch_touched_schedules(&self.budget, &budget) {
            let rebuilt = Self::build(budget.clone(), index.identity.clone());
            index.schedules = rebuilt.schedules;
            index.schedules_incomplete = rebuilt.schedules_incomplete;
        }
        let names = index.line_names(&mut shared);
        for (pos, t) in budget.transactions.iter().enumerate() {
            let reused = (!changed.contains(&t.id)).then(|| self.by_id.get(&t.id)).flatten().map(|&old| {
                let mut e = self.transactions[old as usize].clone();
                e.pos = pos as u32;
                e
            });
            let entry = reused.unwrap_or_else(|| index.entry(pos as u32, t, &names, &mut shared));
            index.by_id.insert(t.id.clone(), pos as u32);
            index.transactions.push(entry);
        }
        index.payees = payees(&budget, &mut shared);
        index.stats = index.measure(shared.0.len());
        index
    }
}

fn patch_touched_schedules(before: &Budget, after: &Budget) -> bool {
    before.extra.get("schedules") != after.extra.get("schedules")
}

struct LineNames {
    categories: HashMap<(String, Option<String>), Arc<str>>,
    accounts: HashMap<String, Arc<str>>,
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
    use crate::search::tests::sample;

    #[test]
    fn only_allowlisted_fields_are_indexed() {
        let mut b = sample();
        // Private and raw fields beside the visible ones.
        b.transactions[0].extra.insert("source".into(), serde_json::json!({"memo": "secret-source"}));
        b.transactions[0].extra.insert("bankImportIds".into(), serde_json::json!(["secret-import"]));
        b.extra.insert("sourceExport".into(), serde_json::json!("secret-export"));
        let index = BudgetIndex::build(Arc::new(b), BudgetIdentity::default());
        let all: String = index
            .transactions
            .iter()
            .flat_map(|t| {
                let mut v = vec![t.payee.to_string(), t.memo.to_string(), t.account.to_string()];
                v.extend(t.lines.iter().flat_map(|l| [l.memo.as_deref().unwrap_or(""), l.leg_memo.as_deref().unwrap_or("")].map(str::to_owned)));
                v
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!all.contains("secret"), "{all}");
        assert!(all.contains("reserve") && all.contains("vault"), "transfer leg memos are searchable");
        assert_eq!(index.stats.transactions, 5);
        // "Maple Market" on two receipts shares one folded string.
        let maple: Vec<&TxEntry> = index.transactions.iter().filter(|t| &*t.payee == "maple market").collect();
        assert_eq!(maple.len(), 2);
        assert!(Arc::ptr_eq(&maple[0].payee, &maple[1].payee));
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
        assert_eq!(next.transactions.len(), 4);
        assert!(next.transaction("other").is_none());
        let small = &next.transactions[next.by_id["small"] as usize];
        assert_eq!(&*small.memo, "weekly shop");
        assert_eq!(next.identity.token, "t2");
        // Unchanged entries are carried over, positions renumbered.
        for t in &next.transactions {
            assert_eq!(next.tx(t).id, after.transactions[t.pos as usize].id);
        }
        assert_eq!(next.payees.iter().find(|p| p.name == "Maple Market Express"), None);
    }
}
