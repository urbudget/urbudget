//! The one transaction matcher (plan section 5, "Use one matcher"): global search, every
//! register, saved views and **See all** decide which receipts match, and which of their lines,
//! here.
//!
//! [`RegisterIndex`] is prepared once per budget revision from a copy of the budget, then holds
//! only what matching reads: per receipt and per account side, folded text, amounts in hundredths,
//! clearing, flags and each line's category, subcategory, payee and memo. A query per keystroke
//! ([`RegisterIndex::query`]) walks it without touching or copying the budget, and gives
//! [`Matches`]: a bitset over the index's receipts, the matched lines of receipts that matched on
//! some lines only, and counts, all before any paging.
//!
//! **Sides.** A receipt is read from one account's side: its own account's (and "" for all
//! accounts), or the account a transfer reaches. A whole transfer's receiving side has the
//! receipt's `transferStatus` and its `transferSource` memo and flag. Split legs reaching an
//! account form that account's side, one line per leg, and each leg keeps its own memo (else the
//! receipt's), flag and clearing: a leg must match them on its own. The side's amount is its net
//! (a movement of 20 and 30 into Savings is 50 there).
//!
//! **An account named on All accounts.** All accounts reads each receipt on its own side, so a
//! receiving leg's memo, flag and clearing don't match there. A query that names an account (an
//! account chip, or `account:` typed) also reads a receipt on that account's side when its own
//! side doesn't match: `account:Savings Reserve` finds the movement by its 30 leg's memo, with
//! that leg as its matched line, as the Savings register does (check S02).
//!
//! **Lines.** Fields shared by a receipt (its payee, memo, date, account, receipt amount, flag,
//! clearing, approval) count for every line; a line's own payee, memo, category, subcategory,
//! amount and transfer account must hold on one line together. A receipt matches when some line
//! satisfies every term, and those lines are its matched lines.
//!
//! **Money back.** A receipt also has two derived terms, the words its row's money-back label
//! shows (`reimburse::marks`): "Reimbursed" on spending that has had money back, in full or in
//! part, and "Reimbursement" on money in that pays something back. A typed word or phrase matches
//! them as it matches a field (folded, anywhere in the word, any one of several words), on every
//! side of the receipt, like its payee. They are read in the engine's language when the query
//! runs, and in English too, as the field shortcuts are English in every language.
use super::normalize::{fold, NumberFormat};
use super::query::{AmountOp, AmountScope, Kind, Literal, ResolvedQuery, StatusValue, SubcategorySelector, Term};
use crate::domain::{Budget, Cleared, Split, Transaction};
use crate::{ledger, reimburse, subcategories, t};
use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Unassigned, where a category id would go.
pub const UNASSIGNED: &str = "__rta";

/// A prepared, immutable index of one budget revision's receipts and schedule templates.
#[derive(PartialEq)]
pub struct RegisterIndex {
    ids: Vec<String>,
    entries: Vec<Entry>,
    schedule_ids: Vec<String>,
    schedules: Vec<Entry>,
    accounts: Vec<Name>,
    account_at: HashMap<String, u32>,
    categories: Vec<Name>,
    category_at: HashMap<String, u32>,
    children: Vec<Name>,
    child_at: HashMap<String, u32>,
    format: NumberFormat,
}

#[derive(Clone, PartialEq)]
struct Name {
    folded: Box<str>,
}

#[derive(Clone, PartialEq)]
struct Entry {
    date: Box<str>,
    approved: bool,
    /// More than one line as saved.
    split: bool,
    /// Spending that has had money back, in full or in part: its row says "Reimbursed".
    reimbursed: bool,
    /// Money in that pays something back: its row says "Reimbursement".
    reimbursement: bool,
    sides: Vec<Side>,
}

#[derive(Clone, PartialEq)]
struct Side {
    account: u32,
    /// Split legs reaching this account: memo, flag and clearing are each leg's.
    per_leg: bool,
    /// Net, signed, on this side.
    amount: i64,
    status: Cleared,
    flag: Option<Box<str>>,
    payee: Box<str>,
    payee_folded: Box<str>,
    memo_folded: Box<str>,
    /// Payee, memo (unless per leg), date, accounts and the plain amount, folded, a line each.
    text: Box<str>,
    /// The accounts a receipt-level account chip matches: this side's own and a whole transfer's other.
    accounts: Vec<u32>,
    lines: Vec<Line>,
}

#[derive(Clone, PartialEq)]
struct Line {
    /// The split's position in the saved receipt (`spending::Line::line_key` uses the same).
    ordinal: u32,
    amount: i64,
    category: Option<u32>,
    child: Option<u32>,
    unassigned: bool,
    needs_category: bool,
    peer: Option<u32>,
    transfer: bool,
    payee: Option<Box<str>>,
    payee_folded: Box<str>,
    memo_folded: Box<str>,
    /// Own payee, memo, category, subcategory, transfer account and plain amount, folded.
    text: Box<str>,
    status: Option<Cleared>,
    flag: Option<Box<str>>,
}

/// What a query matched: receipts by their place in the index, with their matched lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matches {
    /// Matching receipts.
    pub count: usize,
    /// Matched legs on sides where split legs reach the register's account: the desktop
    /// register's own rows for them.
    pub receiving_rows: usize,
    members: Vec<u64>,
    /// Receipts that matched on some of their lines only: index and the lines' ordinals.
    pub partial: Vec<(u32, Vec<u32>)>,
    pub schedule_count: usize,
    schedule_members: Vec<u64>,
    pub schedule_partial: Vec<(u32, Vec<u32>)>,
}

impl Matches {
    pub fn contains(&self, index: usize) -> bool {
        self.members.get(index / 64).is_some_and(|w| w & (1 << (index % 64)) != 0)
    }
    /// The matching receipts' places in the index, in its order.
    pub fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        bits(&self.members)
    }
    pub fn schedule_indices(&self) -> impl Iterator<Item = usize> + '_ {
        bits(&self.schedule_members)
    }
    /// The bitset, LSB first in each byte, as base64: bit `i` is the index's receipt `i`.
    pub fn members_base64(&self, len: usize) -> String {
        encode(&self.members, len)
    }
    pub fn schedule_members_base64(&self, len: usize) -> String {
        encode(&self.schedule_members, len)
    }
}
fn bits(words: &[u64]) -> impl Iterator<Item = usize> + '_ {
    words.iter().enumerate().flat_map(|(w, word)| {
        let mut word = *word;
        std::iter::from_fn(move || {
            if word == 0 {
                return None;
            }
            let bit = word.trailing_zeros() as usize;
            word &= word - 1;
            Some(w * 64 + bit)
        })
    })
}
fn encode(words: &[u64], len: usize) -> String {
    let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    bytes.truncate(len.div_ceil(8));
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// A matched receipt's line keys (`{transaction id}:{ordinal}`, as `spending::Line::line_key`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub id: String,
    /// The account whose side matched ("" for all accounts: the receipt's own).
    pub account: String,
    pub lines: Vec<String>,
}

impl RegisterIndex {
    /// Prepares the index of `b`. Reads the budget once; keeps none of it.
    pub fn prepare(b: &Budget) -> Self {
        let mut index = RegisterIndex {
            ids: Vec::with_capacity(b.transactions.len()),
            entries: Vec::with_capacity(b.transactions.len()),
            schedule_ids: vec![],
            schedules: vec![],
            accounts: vec![],
            account_at: HashMap::new(),
            categories: vec![],
            category_at: HashMap::new(),
            children: vec![],
            child_at: HashMap::new(),
            format: NumberFormat::of(b),
        };
        for a in &b.accounts {
            index.account_at.entry(a.id.clone()).or_insert_with(|| {
                index.accounts.push(Name { folded: fold(&a.name).into() });
                index.accounts.len() as u32 - 1
            });
        }
        for c in &b.categories {
            index.category_at.entry(c.id.clone()).or_insert_with(|| {
                index.categories.push(Name { folded: fold(&c.name).into() });
                index.categories.len() as u32 - 1
            });
        }
        let children = subcategories::Index::new(b);
        for d in children.list() {
            if children.get(&d.id).is_some() {
                index.child_at.entry(d.id.clone()).or_insert_with(|| {
                    index.children.push(Name { folded: fold(&d.name).into() });
                    index.children.len() as u32 - 1
                });
            }
        }
        let lines = subcategories::Lines::new(b);
        let on_budget: HashMap<&str, bool> = b.accounts.iter().map(|a| (a.id.as_str(), a.on_budget())).collect();
        let marks = reimburse::marks(b);
        let reader = Reader { b, index: &index, children: &children, lines: &lines, on_budget: &on_budget, marks: &marks };
        let mut entries = Vec::with_capacity(b.transactions.len());
        for t in &b.transactions {
            entries.push(reader.entry(t, &t.date, false));
        }
        let mut schedule_ids = vec![];
        let mut schedules = vec![];
        for s in crate::schedules::read(b).unwrap_or_default() {
            let Some(next) = s.next_date.as_deref() else { continue };
            schedule_ids.push(s.id.clone());
            schedules.push(reader.entry(&s.transaction, next, true));
        }
        index.ids = b.transactions.iter().map(|t| t.id.clone()).collect();
        index.entries = entries;
        index.schedule_ids = schedule_ids;
        index.schedules = schedules;
        index
    }

    /// The index of `b`, a later revision of the budget this index was prepared from in which
    /// only receipts changed: `changed` names those added or edited (deleted ones are simply no
    /// longer in `b`). Every other receipt's entry is reused, so a small edit costs a copy of the
    /// entries rather than reading every receipt again. Money back is read again for every receipt,
    /// as a link on one marks another. Prepare a new index instead when accounts, categories,
    /// subcategories, schedules, the number format or anything else in `extra` changed.
    pub fn refreshed(&self, b: &Budget, changed: &HashSet<&str>) -> Self {
        let at: HashMap<&str, usize> = self.ids.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
        let mut index = RegisterIndex {
            ids: b.transactions.iter().map(|t| t.id.clone()).collect(),
            entries: vec![],
            schedule_ids: self.schedule_ids.clone(),
            schedules: self.schedules.clone(),
            accounts: self.accounts.clone(),
            account_at: self.account_at.clone(),
            categories: self.categories.clone(),
            category_at: self.category_at.clone(),
            children: self.children.clone(),
            child_at: self.child_at.clone(),
            format: self.format,
        };
        let children = subcategories::Index::new(b);
        let lines = subcategories::Lines::new(b);
        let on_budget: HashMap<&str, bool> = b.accounts.iter().map(|a| (a.id.as_str(), a.on_budget())).collect();
        let marks = reimburse::marks(b);
        let reader = Reader { b, index: &index, children: &children, lines: &lines, on_budget: &on_budget, marks: &marks };
        let mut entries = Vec::with_capacity(b.transactions.len());
        for t in &b.transactions {
            let kept = (!changed.contains(t.id.as_str())).then(|| at.get(t.id.as_str())).flatten();
            let mut entry = match kept {
                Some(&i) => self.entries[i].clone(),
                None => reader.entry(t, &t.date, false),
            };
            entry.reimbursed = marks.reimbursed.contains(t.id.as_str());
            entry.reimbursement = marks.reimbursement.contains(t.id.as_str());
            entries.push(entry);
        }
        index.entries = entries;
        index
    }

    /// The receipts' ids, in the index's (the budget's saved) order.
    pub fn ids(&self) -> &[String] {
        &self.ids
    }
    /// The schedules' ids, for the templates indexed (those with a next date).
    pub fn schedule_ids(&self) -> &[String] {
        &self.schedule_ids
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn format(&self) -> &NumberFormat {
        &self.format
    }

    /// The receipts and schedule templates `q` matches on its account's side.
    pub fn query(&self, q: &ResolvedQuery) -> Matches {
        let compiled = Compiled::new(self, q);
        let mut out = Matches { members: vec![0; self.entries.len().div_ceil(64)], schedule_members: vec![0; self.schedules.len().div_ceil(64)], ..Default::default() };
        for (i, entry) in self.entries.iter().enumerate() {
            if let Some((side, lines)) = compiled.entry(entry) {
                out.members[i / 64] |= 1 << (i % 64);
                out.count += 1;
                // The register's own rows for legs: an account's register only.
                if side.per_leg && compiled.account.is_some() {
                    out.receiving_rows += lines.as_ref().map_or(side.lines.len(), Vec::len);
                }
                if let Some(lines) = lines {
                    out.partial.push((i as u32, lines));
                }
            }
        }
        for (i, entry) in self.schedules.iter().enumerate() {
            if let Some((_, lines)) = compiled.entry(entry) {
                out.schedule_members[i / 64] |= 1 << (i % 64);
                out.schedule_count += 1;
                if let Some(lines) = lines {
                    out.schedule_partial.push((i as u32, lines));
                }
            }
        }
        out
    }

    /// The matched receipts with their line keys, in the index's order.
    pub fn hits(&self, q: &ResolvedQuery, m: &Matches) -> Vec<Hit> {
        Self::collect(q, m.indices(), &m.partial, &self.entries, &self.ids, self.account_at.get(&q.account).copied())
    }

    fn collect(q: &ResolvedQuery, indices: impl Iterator<Item = usize>, partial: &[(u32, Vec<u32>)], entries: &[Entry], ids: &[String], scope: Option<u32>) -> Vec<Hit> {
        let partial: HashMap<u32, &Vec<u32>> = partial.iter().map(|(i, l)| (*i, l)).collect();
        indices.map(|i| {
            let entry = &entries[i];
            let side = if q.account.is_empty() { &entry.sides[0] } else { entry.sides.iter().find(|s| Some(s.account) == scope).unwrap_or(&entry.sides[0]) };
            let id = &ids[i];
            let lines = match partial.get(&(i as u32)) {
                Some(lines) => lines.iter().map(|o| format!("{id}:{o}")).collect(),
                None => side.lines.iter().map(|l| format!("{id}:{}", l.ordinal)).collect(),
            };
            Hit { id: id.clone(), account: q.account.clone(), lines }
        }).collect()
    }
}

/// Reads one receipt into its sides.
struct Reader<'a> {
    b: &'a Budget,
    index: &'a RegisterIndex,
    children: &'a subcategories::Index,
    lines: &'a subcategories::Lines<'a>,
    on_budget: &'a HashMap<&'a str, bool>,
    /// Money back: no schedule template has any (one dated ahead pays nothing back).
    marks: &'a reimburse::Marks<'a>,
}
impl Reader<'_> {
    fn account(&self, id: &str) -> u32 {
        self.index.account_at.get(id).copied().unwrap_or(u32::MAX)
    }
    fn account_name(&self, id: u32) -> &str {
        self.index.accounts.get(id as usize).map_or("", |a| &a.folded)
    }

    fn entry(&self, t: &Transaction, date: &str, template: bool) -> Entry {
        let own = self.account(&t.account_id);
        let plain = |cents: i64| self.index.format.plain(cents);
        let flag_of = |v: Option<&Value>| v.and_then(Value::as_str).filter(|f| !f.is_empty()).map(|f| f.to_lowercase().into_boxed_str());
        let receipt_flag = flag_of(t.extra.get("flag"));
        let approved = template.then_some(false).unwrap_or_else(|| t.extra.get("approved").and_then(Value::as_bool).unwrap_or(true));
        let status = if template { Cleared::Uncleared } else { t.status };
        let mut sides = vec![];

        // The receipt's own account.
        let peer = t.transfer_account_id.as_deref().map(|p| self.account(p));
        let mut accounts = vec![own];
        accounts.extend(peer);
        let lines: Vec<Line> = t.splits.iter().enumerate()
            .map(|(i, s)| self.line(t, s, i, 1, None, None, None))
            .collect();
        sides.push(self.side(t, own, false, t.amount, status, receipt_flag, &t.memo, date, accounts, lines, &plain));

        // A whole transfer's other account.
        if let Some(other) = peer {
            let memo = t.extra.get("transferSource").and_then(|s| s.get("memo")).and_then(Value::as_str).unwrap_or(&t.memo).to_owned();
            let flag = flag_of(t.extra.get("transferSource").and_then(|s| s.get("flag_color")));
            let status = if template { Cleared::Uncleared } else { t.transfer_status.unwrap_or(Cleared::Uncleared) };
            let lines = t.splits.iter().enumerate().map(|(i, s)| self.line(t, s, i, -1, None, None, None)).collect();
            sides.push(self.side(t, other, false, -t.amount, status, flag, &memo, date, vec![other, own], lines, &plain));
        }

        // Split legs, by the account each reaches.
        let mut reached: Vec<&str> = vec![];
        for s in &t.splits {
            if let Some(a) = ledger::transfer(s) {
                if !reached.contains(&a) && Some(a) != t.transfer_account_id.as_deref() {
                    reached.push(a);
                }
            }
        }
        for a in reached {
            let account = self.account(a);
            let legs: Vec<Line> = t.splits.iter().enumerate().filter(|(_, s)| ledger::transfer(s) == Some(a)).map(|(i, s)| {
                let from = s.extra.get("transferSource");
                let memo = from.and_then(|x| x.get("memo")).and_then(Value::as_str).unwrap_or(&t.memo).to_owned();
                let flag = flag_of(from.and_then(|x| x.get("flag_color")));
                let status = if template { Cleared::Uncleared } else { ledger::status(s) };
                self.line(t, s, i, -1, Some(memo), Some(status), flag)
            }).collect();
            let amount: i64 = legs.iter().map(|l| l.amount).sum();
            sides.push(self.side(t, account, true, amount, status, None, "", date, vec![account, own], legs, &plain));
        }
        let marked = |set: &std::collections::HashSet<&str>| !template && set.contains(t.id.as_str());
        Entry { date: date.into(), approved, split: t.splits.len() > 1, reimbursed: marked(&self.marks.reimbursed),
            reimbursement: marked(&self.marks.reimbursement), sides }
    }

    #[allow(clippy::too_many_arguments)]
    fn side(&self, t: &Transaction, account: u32, per_leg: bool, amount: i64, status: Cleared, flag: Option<Box<str>>, memo: &str,
        date: &str, accounts: Vec<u32>, lines: Vec<Line>, plain: &dyn Fn(i64) -> String) -> Side {
        let payee_folded = fold(&t.payee);
        let memo_folded = if per_leg { String::new() } else { fold(memo) };
        let names: Vec<&str> = accounts.iter().map(|a| self.account_name(*a)).collect();
        let text = format!("{payee_folded}\n{memo_folded}\n{date}\n{}\n{}", names.join("\n"), plain(amount));
        Side { account, per_leg, amount, status, flag, payee: t.payee.as_str().into(), payee_folded: payee_folded.into(),
            memo_folded: memo_folded.into(), text: text.into(), accounts, lines }
    }

    /// One line, signed for its side (`direction`); a receiving leg brings its own memo, clearing
    /// and flag.
    #[allow(clippy::too_many_arguments)]
    fn line(&self, t: &Transaction, s: &Split, ordinal: usize, direction: i64, leg_memo: Option<String>, status: Option<Cleared>,
        flag: Option<Box<str>>) -> Line {
        let category = s.category_id.as_deref().and_then(|c| self.index.category_at.get(c).copied());
        let child = self.children.line_child(self.lines, t, s).and_then(|d| self.index.child_at.get(&d.id).copied());
        let own_payee = s.extra.get("payee").and_then(Value::as_str).filter(|p| !p.is_empty());
        let memo = leg_memo.unwrap_or_else(|| s.extra.get("memo").and_then(Value::as_str).unwrap_or("").to_owned());
        let peer_id = ledger::transfer(s);
        let peer = if direction < 0 { Some(self.account(&t.account_id)) } else { peer_id.map(|p| self.account(p)) };
        let payee_folded = own_payee.map(fold).unwrap_or_default();
        let memo_folded = fold(&memo);
        let category_name = category.map_or("", |c| &*self.index.categories[c as usize].folded);
        let child_name = child.map_or("", |c| &*self.index.children[c as usize].folded);
        let peer_name = peer.filter(|_| peer_id.is_some() || direction < 0).map_or("", |p| self.account_name(p));
        let amount = s.amount * direction;
        let text = format!("{payee_folded}\n{memo_folded}\n{category_name}\n{child_name}\n{peer_name}\n{}", self.index.format.plain(amount));
        Line {
            ordinal: ordinal as u32,
            amount,
            category,
            child,
            unassigned: self.unassigned(t, s),
            needs_category: ledger::needs_category(self.b, t, s),
            peer: peer.filter(|_| peer_id.is_some()),
            transfer: peer_id.is_some() || t.transfer_account_id.is_some(),
            payee: own_payee.map(Into::into),
            payee_folded: payee_folded.into(),
            memo_folded: memo_folded.into(),
            text: text.into(),
            status,
            flag,
        }
    }

    /// Unassigned's line: money in with no category, or money out taken from it on purpose, seen
    /// from the budget's side (desktop `unassignedLine`).
    fn unassigned(&self, t: &Transaction, s: &Split) -> bool {
        if s.category_id.is_some() || ledger::transfer(s).is_some() || ledger::starting_balance(t) {
            return false;
        }
        let on = |id: &str| self.on_budget.get(id).copied().unwrap_or(false);
        let here = on(&t.account_id);
        let amount = match t.transfer_account_id.as_deref() {
            None if here => Some(s.amount),
            None => None,
            Some(other) if on(other) == here => None,
            Some(_) if here => Some(s.amount),
            Some(_) => Some(-s.amount),
        };
        match amount {
            None => s.extra.get("unassigned").and_then(Value::as_bool) == Some(true),
            Some(amount) => matches!(ledger::classify(t, s, amount), ledger::Flow::Income),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Matching.

enum Cond {
    Literal(Literal, Derived),
    PayeeContains(Box<str>),
    PayeeIs(Box<str>),
    Memo(Box<str>),
    Account(u32),
    AccountName(Box<str>),
    Category(u32, Option<SubcategorySelector>),
    Unassigned,
    CategoryName(Box<str>),
    Never,
    NeedsCategory,
    Status(StatusValue),
    Flag(Box<str>),
    Approval,
    Amount(AmountScope, AmountOp, i64),
    Split,
    Transfer,
    Direction(AmountScope, bool),
}

/// Which of a receipt's derived terms a typed word or phrase is part of.
#[derive(Clone, Copy, Default)]
struct Derived {
    reimbursed: bool,
    reimbursement: bool,
}
impl Derived {
    fn of(literal: &Literal, labels: &Labels) -> Self {
        let within = |words: &[String]| words.iter().any(|w| w.contains(literal.text.as_str()));
        Derived { reimbursed: within(&labels.reimbursed), reimbursement: within(&labels.reimbursement) }
    }
    fn holds(self, entry: &Entry) -> bool {
        (self.reimbursed && entry.reimbursed) || (self.reimbursement && entry.reimbursement)
    }
}

/// The money-back labels' words, folded: in the engine's language as the query runs (the same
/// text each platform's row shows, once translated alike) and in English. Spending paid back in
/// part shows "{amount} reimbursed", whose words some languages write differently from the
/// whole "Reimbursed" (another form of the word, or another word): both count.
struct Labels {
    reimbursed: Vec<String>,
    reimbursement: Vec<String>,
}
impl Labels {
    fn now() -> Self {
        let part = t!("{amount} reimbursed", amount = "");
        Self::of(&[&t!("Reimbursed"), &part], &[&t!("Reimbursement")])
    }
    /// The labels as one language writes them, with the English.
    fn of(reimbursed: &[&str], reimbursement: &[&str]) -> Self {
        let words = |own: &[&str], english: &str| {
            let mut out: Vec<String> = vec![];
            for text in own.iter().copied().chain([english]) {
                // Without the amount, a label such as "Возмещено: {amount}" leaves its colon.
                let folded = fold(text).trim().trim_end_matches([':', '：']).trim_end().to_owned();
                if !folded.is_empty() && !out.contains(&folded) {
                    out.push(folded);
                }
            }
            out
        };
        Labels { reimbursed: words(reimbursed, "Reimbursed"), reimbursement: words(reimbursement, "Reimbursement") }
    }
}

struct Compiled<'a> {
    index: &'a RegisterIndex,
    /// The register's account, None for all accounts; u32::MAX for one the budget doesn't have.
    account: Option<u32>,
    from: Option<&'a str>,
    to: Option<&'a str>,
    /// AND across groups, OR within one.
    groups: Vec<Vec<Cond>>,
    /// On All accounts, the group naming accounts (an account chip or `account:`): a receipt that
    /// doesn't match on its own side is also read on theirs.
    named: Option<usize>,
}

impl<'a> Compiled<'a> {
    fn new(index: &'a RegisterIndex, q: &'a ResolvedQuery) -> Self {
        let mut keyed: Vec<(String, Cond)> = vec![];
        for (n, term) in q.terms.iter().enumerate() {
            let (key, cond) = match term {
                Term::Text { .. } => continue,
                Term::Payee { value, exact: true } => ("payee".into(), Cond::PayeeIs(value.as_str().into())),
                Term::Payee { value, exact: false } => ("payee".into(), Cond::PayeeContains(fold(value).into())),
                Term::Memo { value } => ("memo".into(), Cond::Memo(fold(value).into())),
                Term::Account { id: Some(id), .. } => ("account".into(), index.account_at.get(id).map_or(Cond::Never, |a| Cond::Account(*a))),
                Term::Account { value, id: None } => ("account".into(), Cond::AccountName(fold(value).into())),
                Term::Category { id: Some(id), .. } if id == UNASSIGNED => ("category".into(), Cond::Unassigned),
                Term::Category { id: Some(id), subcategory, .. } => {
                    ("category".into(), index.category_at.get(id).map_or(Cond::Never, |c| Cond::Category(*c, subcategory.clone())))
                }
                // A child chosen without its category's id never matches (desktop `compile` had it so).
                Term::Category { id: None, subcategory: Some(_), .. } => ("category".into(), Cond::Never),
                Term::Category { value, id: None, .. } => ("category".into(), Cond::CategoryName(fold(value).into())),
                Term::Status { value } => ("status".into(), Cond::Status(*value)),
                Term::Flag { value } => ("flag".into(), Cond::Flag(value.to_lowercase().into())),
                Term::Approval { .. } => ("approval".into(), Cond::Approval),
                Term::Categorization { .. } => ("categorization".into(), Cond::NeedsCategory),
                Term::Amount { op, value, scope } => (format!("amount:{n}"), Cond::Amount(*scope, *op, *value)),
                Term::Kind { value: Kind::Split, .. } => ("split".into(), Cond::Split),
                Term::Kind { value: Kind::Transfer, .. } => ("transfer".into(), Cond::Transfer),
                Term::Kind { value: Kind::Inflow, scope } => ("direction".into(), Cond::Direction(*scope, true)),
                Term::Kind { value: Kind::Outflow, scope } => ("direction".into(), Cond::Direction(*scope, false)),
            };
            keyed.push((key, cond));
        }
        let mut groups: Vec<(String, Vec<Cond>)> = vec![];
        for (key, cond) in keyed {
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, list)) => list.push(cond),
                None => groups.push((key, vec![cond])),
            }
        }
        let mut groups: Vec<Vec<Cond>> = groups.into_iter().map(|(_, g)| g).collect();
        // Money back's words, in the language this query runs in.
        let labels = (!q.literals.is_empty()).then(Labels::now);
        for l in &q.literals {
            let derived = labels.as_ref().map_or(Derived::default(), |labels| Derived::of(l, labels));
            groups.push(vec![Cond::Literal(l.clone(), derived)]);
        }
        let account = (!q.account.is_empty()).then(|| index.account_at.get(&q.account).copied().unwrap_or(u32::MAX));
        let named = account.is_none().then(|| groups.iter().position(|g| g.iter().any(|c| matches!(c, Cond::Account(_) | Cond::AccountName(_))))).flatten();
        Compiled { index, account, from: q.from.as_deref(), to: q.to.as_deref(), groups, named }
    }

    /// Whether the query names this account (All accounts only).
    fn names(&self, account: u32) -> bool {
        self.named.is_some_and(|g| self.groups[g].iter().any(|c| match c {
            Cond::Account(a) => *a == account,
            Cond::AccountName(f) => self.index.accounts.get(account as usize).is_some_and(|n| n.folded.contains(&**f)),
            _ => false,
        }))
    }

    /// The side `entry` matches on, with its matched lines (None: all of them).
    fn entry<'e>(&self, entry: &'e Entry) -> Option<(&'e Side, Option<Vec<u32>>)> {
        if self.from.is_some_and(|f| &*entry.date < f) || self.to.is_some_and(|t| &*entry.date > t) {
            return None;
        }
        let side = match self.account {
            None => entry.sides.first()?,
            Some(a) => entry.sides.iter().find(|s| s.account == a)?,
        };
        let found = self.on_side(entry, side);
        if found.is_some() || self.named.is_none() {
            return found;
        }
        // All accounts with an account named: the receipt on that account's side. Its matched
        // lines are that side's (a whole match there is its lines, not every line of the receipt).
        let own = side.lines.len();
        entry.sides.iter().skip(1).filter(|s| self.names(s.account)).find_map(|s| {
            let (side, lines) = self.on_side(entry, s)?;
            let lines = lines.or_else(|| (side.lines.len() != own).then(|| side.lines.iter().map(|l| l.ordinal).collect()));
            Some((side, lines))
        })
    }

    /// The match on one side of `entry`, with its matched lines (None: all of them).
    fn on_side<'e>(&self, entry: &'e Entry, side: &'e Side) -> Option<(&'e Side, Option<Vec<u32>>)> {
        // Groups a line still has to meet: those the receipt's own fields don't settle.
        let mut open: Vec<&Vec<Cond>> = vec![];
        for group in &self.groups {
            if group.iter().any(|c| self.receipt(c, entry, side)) {
                continue;
            }
            if !group.iter().any(|c| self.on_lines(c, side)) {
                return None;
            }
            open.push(group);
        }
        if open.is_empty() {
            return Some((side, None));
        }
        if side.lines.is_empty() {
            // A receipt without lines (a whole transfer) has only its own fields.
            let pseudo = self.pseudo(side, entry);
            return open.iter().all(|g| g.iter().any(|c| self.line(c, side, &pseudo))).then_some((side, Some(vec![])));
        }
        let matched: Vec<u32> = side.lines.iter()
            .filter(|l| open.iter().all(|g| g.iter().any(|c| self.line(c, side, l))))
            .map(|l| l.ordinal)
            .collect();
        if matched.is_empty() {
            None
        } else if matched.len() == side.lines.len() {
            Some((side, None))
        } else {
            Some((side, Some(matched)))
        }
    }

    /// The line a receipt without lines is read as: its own amount, a transfer when it is one.
    fn pseudo(&self, side: &Side, _entry: &Entry) -> Line {
        Line { ordinal: 0, amount: side.amount, category: None, child: None, unassigned: false, needs_category: false, peer: None,
            transfer: side.accounts.len() > 1, payee: None, payee_folded: "".into(), memo_folded: "".into(), text: "".into(), status: None, flag: None }
    }

    /// Whether the receipt's own fields on this side meet a condition, for every line.
    fn receipt(&self, c: &Cond, entry: &Entry, side: &Side) -> bool {
        match c {
            Cond::Literal(l, derived) => side.text.contains(l.text.as_str()) || l.amount.is_some_and(|a| a == side.amount.abs()) || derived.holds(entry),
            Cond::PayeeContains(f) => side.payee_folded.contains(&**f),
            Cond::Memo(f) => !side.per_leg && side.memo_folded.contains(&**f),
            Cond::Account(a) => side.accounts.contains(a),
            Cond::AccountName(f) => side.accounts.iter().any(|a| self.index.accounts.get(*a as usize).is_some_and(|n| n.folded.contains(&**f))),
            Cond::Status(s) => !side.per_leg && status(*s, side.status),
            Cond::Flag(f) => !side.per_leg && flag(f, side.flag.as_deref()),
            Cond::Approval => !entry.approved,
            Cond::Amount(AmountScope::Receipt, op, v) => op.holds(side.amount.abs(), *v),
            Cond::Split => entry.split,
            Cond::Direction(AmountScope::Receipt, inflow) => if *inflow { side.amount > 0 } else { side.amount < 0 },
            _ => false,
        }
    }
    /// Whether a condition the receipt's fields don't meet could still hold on one of its lines.
    fn on_lines(&self, c: &Cond, side: &Side) -> bool {
        match c {
            Cond::Status(_) | Cond::Flag(_) => side.per_leg,
            Cond::Approval | Cond::Split | Cond::Never | Cond::Amount(AmountScope::Receipt, ..) | Cond::Direction(AmountScope::Receipt, _) => false,
            _ => true,
        }
    }
    /// Whether one line meets a condition with its own fields.
    fn line(&self, c: &Cond, side: &Side, l: &Line) -> bool {
        match c {
            Cond::Literal(lit, _) => l.text.contains(lit.text.as_str()) || lit.amount.is_some_and(|a| a == l.amount.abs()),
            Cond::PayeeContains(f) => l.payee_folded.contains(&**f),
            Cond::PayeeIs(p) => l.payee.as_deref().unwrap_or(&side.payee) == &**p,
            Cond::Memo(f) => l.memo_folded.contains(&**f),
            Cond::Account(a) => l.peer == Some(*a),
            Cond::AccountName(f) => l.peer.and_then(|a| self.index.accounts.get(a as usize)).is_some_and(|n| n.folded.contains(&**f)),
            Cond::Category(c, selector) => l.category == Some(*c) && match selector {
                None => true,
                Some(SubcategorySelector::None) => l.child.is_none(),
                Some(SubcategorySelector::Id { id }) => l.child.is_some() && l.child == self.index.child_at.get(id).copied(),
            },
            Cond::Unassigned => l.unassigned,
            Cond::CategoryName(f) => l.category.is_some_and(|c| self.index.categories[c as usize].folded.contains(&**f))
                || l.child.is_some_and(|c| self.index.children[c as usize].folded.contains(&**f)),
            // Any date, schedules too, as the desktop's chip always has: a count's own list adds
            // `dates` through its day and leaves schedules out (register-contract.md section 2).
            Cond::NeedsCategory => l.needs_category,
            Cond::Status(s) => l.status.is_some_and(|x| status(*s, x)),
            Cond::Flag(f) => side.per_leg && flag(f, l.flag.as_deref()),
            Cond::Amount(AmountScope::Split, op, v) => op.holds(l.amount.abs(), *v),
            Cond::Transfer => l.transfer,
            Cond::Direction(AmountScope::Split, inflow) => if *inflow { l.amount > 0 } else { l.amount < 0 },
            _ => false,
        }
    }
}

fn status(want: StatusValue, have: Cleared) -> bool {
    match want {
        StatusValue::Uncleared => have == Cleared::Uncleared,
        StatusValue::Cleared => have == Cleared::Cleared,
        StatusValue::Reconciled => have == Cleared::Reconciled,
        StatusValue::Unreconciled => have != Cleared::Reconciled,
    }
}
fn flag(want: &str, have: Option<&str>) -> bool {
    match want {
        "any" => have.is_some(),
        "none" => have.is_none(),
        color => have == Some(color),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::query::Query;
    use serde_json::json;

    const FIXTURE: &str = include_str!("../../../../shared/fixtures/search-register.json");

    fn fixture() -> Value {
        serde_json::from_str(FIXTURE).unwrap()
    }
    fn sample() -> Budget {
        serde_json::from_value(fixture()["budget"].clone()).unwrap()
    }
    fn run(b: &Budget, account: &str, query: Value) -> (Matches, Vec<Hit>, Vec<Hit>) {
        let index = RegisterIndex::prepare(b);
        let query: Query = serde_json::from_value(query).unwrap();
        let q = ResolvedQuery::resolve(&query, account, "2026-12-17", index.format()).unwrap();
        let m = index.query(&q);
        let hits = index.hits(&q, &m);
        let schedules = schedule_hits(&index, &q, &m);
        (m, hits, schedules)
    }
    /// The matched schedules' next occurrences, keyed by schedule id, in the index's order.
    fn schedule_hits(index: &RegisterIndex, q: &ResolvedQuery, m: &Matches) -> Vec<Hit> {
        RegisterIndex::collect(q, m.schedule_indices(), &m.schedule_partial, &index.schedules, &index.schedule_ids, index.account_at.get(&q.account).copied())
    }
    fn keys(hits: &[Hit]) -> Vec<(String, Vec<String>)> {
        hits.iter().map(|h| (h.id.clone(), h.lines.clone())).collect()
    }

    /// Every case of the shared fixture: the review README's ten register examples, section 4's
    /// rules (72.40 / 54.20 / 18.20, strict and inclusive bounds, payee is and contains) and the
    /// transfer legs (Savings · Reserve, Savings · blue · uncleared). The desktop's stand-in is
    /// checked against the same file.
    #[test]
    fn the_shared_register_cases() {
        let doc = fixture();
        let b = sample();
        let mut failures = vec![];
        for case in doc["cases"].as_array().unwrap() {
            let (m, hits, schedules) = run(&b, case["account"].as_str().unwrap(), case["query"].clone());
            let expect = &case["expect"];
            let want = |list: &Value| -> Vec<(String, Vec<String>)> {
                list.as_array().unwrap().iter().map(|h| (h["id"].as_str().unwrap().to_owned(),
                    h["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_owned()).collect())).collect()
            };
            let got = (m.count, m.receiving_rows, keys(&hits), keys(&schedules));
            let wanted = (expect["count"].as_u64().unwrap() as usize, expect["receivingRows"].as_u64().unwrap() as usize,
                want(&expect["hits"]), want(&expect["schedules"]));
            if got != wanted {
                failures.push(format!("{}: got {got:?}, want {wanted:?}", case["name"]));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn subcategory_selectors_choose_lines() {
        let mut b = sample();
        b.extra.insert("subcategories".into(), json!([{"id": "fruit", "categoryId": "food", "name": "Fruit"}]));
        let mixed = b.transactions.iter_mut().find(|t| t.id == "mixed").unwrap();
        subcategories::set_child(&mut mixed.splits[0], Some("fruit".into()));
        let food = |selector: Value| json!({"terms": [{"field": "category", "value": "Groceries", "id": "food", "subcategory": selector}]});
        let lines = |q: Value| run(&b, "", q).1.iter().flat_map(|h| h.lines.clone()).collect::<Vec<_>>();
        assert_eq!(lines(food(json!({"mode": "id", "id": "fruit"}))), ["mixed:0"]);
        assert_eq!(lines(food(json!({"mode": "none"}))), ["small:0", "credit:0"]);
        assert_eq!(lines(json!({"terms": [{"field": "category", "value": "Groceries", "id": "food"}]})), ["small:0", "mixed:0", "credit:0"]);
        // The child's name is searchable text, on its own line.
        assert_eq!(lines(json!({"text": "fruit"})), ["mixed:0"]);
        assert_eq!(lines(json!({"text": "category:fruit"})), ["mixed:0"]);
        assert!(lines(json!({"terms": [{"field": "category", "value": "Groceries", "subcategory": {"mode": "none"}}]})).is_empty());
    }

    #[test]
    fn a_whole_transfer_reads_its_own_side() {
        let mut b = sample();
        b.transactions.push(serde_json::from_value(json!({
            "id": "whole", "date": "2026-12-15", "accountId": "checking", "payee": "Transfer", "memo": "Sent",
            "amount": -1500, "status": "cleared", "flag": "orange", "transferAccountId": "savings", "transferStatus": "uncleared",
            "transferSource": {"memo": "Rainy day", "flag_color": "green"},
            "splits": [{"categoryId": null, "amount": -1500}]
        })).unwrap());
        let ids = |account: &str, q: Value| run(&b, account, q).1.iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids("savings", json!({"text": "rainy"})), ["whole"]);
        assert_eq!(ids("checking", json!({"text": "rainy"})), Vec::<String>::new());
        assert_eq!(ids("checking", json!({"text": "sent"})), ["whole"]);
        assert_eq!(ids("savings", json!({"text": "is:green is:uncleared is:inflow"})), ["whole"]);
        assert_eq!(ids("savings", json!({"text": "is:orange"})), Vec::<String>::new());
        assert_eq!(ids("checking", json!({"text": "is:orange is:cleared is:outflow 15"})), ["whole"]);
        // On all accounts a receipt is read from its own account.
        assert_eq!(ids("", json!({"text": "is:green"})), Vec::<String>::new());
        assert_eq!(ids("", json!({"text": "is:transfer savings"})), ["legs", "whole"]);
        // An account the budget doesn't have shows nothing.
        assert_eq!(run(&b, "gone", json!({})).0.count, 0);
    }

    /// The chip is `ledger::needs_category`'s line rule on any date, schedules included; through
    /// today it is the review's category count probe.
    #[test]
    fn needs_a_category_follows_the_ledger() {
        let chip = json!({"terms": [{"field": "categorization", "value": "needed"}]});
        let through_today = json!({"terms": [{"field": "categorization", "value": "needed"}], "dates": {"preset": "custom", "to": "2026-12-17"}});
        let count = |b: &Budget, q: &Value| run(b, "", q.clone()).0.count;
        let only_small = |date: &str| {
            let mut b = sample();
            b.transactions.retain(|t| t.id == "small");
            b.transactions[0].date = date.into();
            b.transactions[0].splits[0].category_id = None;
            b
        };
        assert_eq!(count(&sample(), &chip), 0, "original sample");
        let mut legs = sample();
        legs.transactions.retain(|t| t.id == "legs");
        assert_eq!(count(&legs, &chip), 0, "the two-leg move between budget accounts");
        assert_eq!(count(&only_small("2026-12-17"), &through_today), 1, "missing a category today");
        assert_eq!(count(&only_small("2026-12-18"), &through_today), 0, "missing a category tomorrow, through today");
        assert_eq!(count(&only_small("2026-12-18"), &chip), 1, "missing a category tomorrow, the plain chip");
        let mut chosen = only_small("2026-12-17");
        chosen.transactions[0].splits[0].extra.insert("unassigned".into(), json!(true));
        assert_eq!(count(&chosen, &chip), 0, "deliberately Unassigned");
        let mut placeholder = sample();
        placeholder.transactions.retain(|t| t.id == "small");
        placeholder.transactions[0].date = "2026-12-17".into();
        placeholder.categories.iter_mut().find(|c| c.id == "food").unwrap().name = "Uncategorized".into();
        assert_eq!(count(&placeholder, &chip), 1, "a placeholder named Uncategorized");
        // A schedule whose template has no category: the plain chip finds it; a count leaves it out.
        let mut scheduled = only_small("2026-12-17");
        scheduled.extra.get_mut("schedules").unwrap()[0]["transaction"]["splits"][0]["categoryId"] = Value::Null;
        assert_eq!(run(&scheduled, "", chip).0.schedule_count, 1);
    }

    /// A Needs-a-category count opens the register on the chip through its day, entered only
    /// (desktop `needsCategoryOn`): exactly the engine's one set, receipts and lines.
    #[test]
    fn a_count_opens_exactly_the_engines_set() {
        let path = format!("{}/../../shared/fixtures/needs-category.json", env!("CARGO_MANIFEST_DIR"));
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let day = fixture["asOfDate"].as_str().unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let b: Budget = serde_json::from_value(case["budget"].clone()).unwrap();
            let index = RegisterIndex::prepare(&b);
            let query: Query = serde_json::from_value(json!({"text": "", "terms": [{"field": "categorization", "value": "needed"}],
                "dates": {"preset": "custom", "to": day}})).unwrap();
            let q = ResolvedQuery::resolve(&query, "", day, index.format()).unwrap();
            let mut found: Vec<(String, Vec<String>)> = keys(&index.hits(&q, &index.query(&q)));
            let mut expected: Vec<(String, Vec<String>)> = case["read"]["transactions"].as_array().unwrap().iter().map(|t| (
                t["transactionId"].as_str().unwrap().to_owned(),
                t["lines"].as_array().unwrap().iter().map(|l| l["lineKey"].as_str().unwrap().to_owned()).collect(),
            )).collect();
            found.sort();
            expected.sort();
            assert_eq!(found, expected, "{}", case["name"]);
        }
    }

    /// Money back's words (Request 57) mark exactly the rows the registers label: links that
    /// count, from money in a budget account to spending that is here and can be paid back.
    #[test]
    fn money_back_marks_only_links_that_count() {
        let ids = |b: &Budget, account: &str, text: &str| run(b, account, json!({"text": text})).1.iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        let b = sample();
        assert_eq!(ids(&b, "", "reimbursed"), ["dinner", "hotel"]);
        assert_eq!(ids(&b, "", "reimbursement"), ["payback"]);
        // The expense gone: its deposit's link is inert, and nothing is marked.
        let mut gone = sample();
        gone.transactions.retain(|t| t.id != "dinner" && t.id != "hotel");
        assert!(ids(&gone, "", "reimb").is_empty());
        // Money in an account outside the budget pays nothing back.
        let mut tracking = sample();
        tracking.accounts.push(serde_json::from_value(json!({"id": "loan", "name": "Loan", "kind": "tracking", "openingBalance": 0, "archived": false})).unwrap());
        tracking.transactions.iter_mut().find(|t| t.id == "payback").unwrap().account_id = "loan".into();
        assert!(ids(&tracking, "", "reimb").is_empty());
        // A link to a move between accounts (nothing spent), or to the deposit itself, counts for nothing.
        let mut odd = sample();
        let payback = odd.transactions.iter_mut().find(|t| t.id == "payback").unwrap();
        payback.splits[0].extra.insert("reimburses".into(), json!("legs"));
        payback.splits[1].extra.insert("reimburses".into(), json!("payback"));
        assert!(ids(&odd, "", "reimb").is_empty());
        // A schedule's template never pays anything back, even with a link on a line.
        let mut scheduled = sample();
        let template = &mut scheduled.extra.get_mut("schedules").unwrap()[0]["transaction"];
        template["amount"] = json!(4500);
        template["splits"][0] = json!({"categoryId": "trip", "amount": 4500, "reimburses": "dinner"});
        assert_eq!(run(&scheduled, "", json!({"text": "reimbursement"})).0.schedule_count, 0);
        // Spending that also pays something back carries both words.
        let mut both = sample();
        let hotel = both.transactions.iter_mut().find(|t| t.id == "hotel").unwrap();
        hotel.amount = -11000;
        hotel.splits.push(serde_json::from_value(json!({"categoryId": "trip", "amount": 1000, "reimburses": "small"})).unwrap());
        assert_eq!(ids(&both, "", "reimbursement"), ["hotel", "payback"]);
        assert_eq!(ids(&both, "", "reimbursed"), ["small", "dinner", "hotel"]);
    }

    /// A receipt's words count on every side of it, like its payee: a split leg's account too.
    #[test]
    fn money_back_reads_on_a_legs_side() {
        let mut b = sample();
        let payback = b.transactions.iter_mut().find(|t| t.id == "payback").unwrap();
        payback.amount = 11000;
        payback.splits.push(serde_json::from_value(json!({"categoryId": null, "amount": -2000, "transferAccountId": "savings"})).unwrap());
        let (m, hits, _) = run(&b, "savings", json!({"text": "reimbursement"}));
        assert_eq!((m.count, m.receiving_rows), (1, 1));
        assert_eq!(keys(&hits), [("payback".to_string(), vec!["payback:2".to_string()])]);
    }

    /// The words in the engine's language and in English; a word matches as in a field.
    #[test]
    fn money_back_words_in_two_languages() {
        let labels = Labels::of(&["Erstattet", "\u{2068}\u{2069} erstattet"], &["Rückerstattung"]);
        assert_eq!(labels.reimbursed, ["erstattet", "reimbursed"], "the part label's word, once");
        let word = |text: &str| Literal { text: fold(text), phrase: false, amount: None };
        let derived = |text: &str| {
            let d = Derived::of(&word(text), &labels);
            (d.reimbursed, d.reimbursement)
        };
        assert_eq!(derived("erstattet"), (true, false));
        assert_eq!(derived("RUCKERSTATTUNG"), (false, true), "folded");
        assert_eq!(derived("erstatt"), (true, true), "within either word");
        assert_eq!(derived("Reimbursed"), (true, false), "English too");
        assert_eq!(derived("reimbursement"), (false, true));
        assert_eq!(derived("dinner"), (false, false));
        // A part label with another form of the word (Italian "Rimborsato", "{amount} rimborsati").
        let italian = Labels::of(&["Rimborsato", " rimborsati"], &["Rimborso"]);
        assert!(Derived::of(&word("rimborsati"), &italian).reimbursed);
        // English needs no second copy of its own words.
        let english = crate::i18n::with_language(crate::i18n::Language::English, Labels::now);
        assert_eq!((english.reimbursed, english.reimbursement), (vec!["reimbursed".to_owned()], vec!["reimbursement".to_owned()]));
    }

    /// An index refreshed after receipts changed answers every shared case as one prepared
    /// afresh from the same budget, money back included: deleting the deposit that pays two
    /// receipts back unmarks both, though neither changed.
    #[test]
    fn a_refreshed_index_answers_as_a_fresh_one() {
        let doc = fixture();
        let before = sample();
        let mut after = sample();
        after.transactions.retain(|t| t.id != "payback");
        after.transactions.iter_mut().find(|t| t.id == "small").unwrap().memo = "Weekly shop".into();
        let mut added = after.transactions.iter().find(|t| t.id == "mixed").unwrap().clone();
        added.id = "added".into();
        added.payee = "Cedar Grocer".into();
        after.transactions.insert(1, added);
        let changed: HashSet<&str> = ["small", "added"].into();
        let refreshed = RegisterIndex::prepare(&before).refreshed(&after, &changed);
        let fresh = RegisterIndex::prepare(&after);
        assert_eq!(refreshed.ids(), fresh.ids());
        let mut queries: Vec<(String, Value)> = doc["cases"].as_array().unwrap().iter()
            .map(|c| (c["account"].as_str().unwrap().to_owned(), c["query"].clone())).collect();
        queries.extend(["weekly", "cedar", "reimb", "maple"].map(|t| (String::new(), json!({"text": t}))));
        for (account, query) in queries {
            let query: Query = serde_json::from_value(query).unwrap();
            let q = ResolvedQuery::resolve(&query, &account, "2026-12-17", fresh.format()).unwrap();
            let (a, b) = (refreshed.query(&q), fresh.query(&q));
            assert_eq!((&a, refreshed.hits(&q, &a), schedule_hits(&refreshed, &q, &a)), (&b, fresh.hits(&q, &b), schedule_hits(&fresh, &q, &b)), "{account:?} {query:?}");
        }
        assert!(run(&after, "", json!({"text": "reimbursed"})).1.is_empty());
    }

    #[test]
    fn amounts_read_in_a_comma_budget() {
        let mut b = sample();
        b.extra.insert("numberFormat".into(), json!({"decimal": ",", "group": "."}));
        let ids = |q: Value| run(&b, "", q).1.iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(json!({"text": "72,40"})), ["mixed"]);
        assert_eq!(ids(json!({"text": "٧٢٫٤٠"})), ["mixed"]);
        assert_eq!(ids(json!({"text": ">54,20"})), ["mixed", "dinner", "hotel", "payback"]);
    }

    #[test]
    fn the_bitset_and_its_encoding() {
        let b = sample();
        let (m, _, _) = run(&b, "", json!({"text": "Market Maple"}));
        assert_eq!(m.indices().collect::<Vec<_>>(), [0, 1, 2]);
        assert!(m.contains(2) && !m.contains(3));
        // other, small and mixed: bits 0–2 of the first byte.
        assert_eq!(m.members_base64(RegisterIndex::prepare(&b).len()), "Bw==");
    }
}
