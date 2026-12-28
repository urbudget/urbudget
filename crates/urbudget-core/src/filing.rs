//! Local, per-budget spending evidence. Build once for a review, never from rows
//! being reviewed. Only the resulting category pair is part of a ledger edit.
use crate::{domain::*, ledger, subcategories, workflows};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub category_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    pub automatic: bool,
    pub matches: usize,
    pub total: usize,
    pub price: bool,
    pub account: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// Only a specific merchant may receive a bulk edit. Never group by a processor.
    #[serde(default)]
    pub group: Option<String>,
    pub suggestion: Option<Suggestion>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub source: String,
    pub category_id: Option<String>,
    pub subcategory_id: Option<String>,
}

/// Generic payment rails carry purchases at unrelated merchants.
pub fn processor(raw: &str) -> bool {
    matches!(workflows::bank_key(raw).as_str(), "paypal" | "apple pay" | "google pay" | "square" | "stripe")
}

// Never match an arbitrary number or a processor name on its own. Preserve
// word boundaries (Uber Eats and Uber are distinct merchants).
fn key(raw: &str) -> Option<String> {
    let name = workflows::bank_key(raw);
    if name.chars().filter(|c| c.is_alphabetic()).count() < 3
        || matches!(
            name.as_str(),
            "pos"
                | "visa"
                | "mastercard"
                | "purchase"
                | "payment"
                | "debit"
                | "card payment"
                | "card purchase"
                | "online purchase"
                | "transfer"
                | "paypal"
                | "apple pay"
                | "google pay"
                | "square"
                | "stripe"
                | "atm"
                | "unknown"
        )
    {
        return None;
    }
    Some(name)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Event<'a> {
    day: &'a str,
    account: &'a str,
    parent: &'a str,
    child: Option<&'a str>,
    amount: u64,
}
const WINDOW: usize = 32;

/// One index for one immutable budget revision. Each key retains at most
/// WINDOW borrowed observations. Insertion supports out-of-order imports.
pub struct History<'a> {
    merchants: HashMap<String, Vec<Event<'a>>>,
    accounts: HashSet<&'a str>,
    categories: HashSet<&'a str>,
    children: subcategories::Index,
}

impl<'a> History<'a> {
    pub fn empty(b: &'a Budget) -> Self {
        Self {
            merchants: HashMap::new(),
            accounts: b.accounts.iter().filter(|a| a.in_cash_forecast()).map(|a| a.id.as_str()).collect(),
            categories: b
                .categories
                .iter()
                .filter(|c| c.eligible_for_attention() && c.payment_account().is_none())
                .map(|c| c.id.as_str())
                .collect(),
            children: subcategories::Index::new(b),
        }
    }

    pub fn new(b: &'a Budget) -> Self {
        let mut index = Self::empty(b);
        let today = crate::calendar::local_today();
        for t in &b.transactions {
            if t.date <= today {
                index.observe(t);
            }
        }
        index
    }

    pub fn valid(&self, parent: &str, child: Option<&str>) -> bool {
        self.categories.contains(parent)
            && child.is_none_or(|id| self.children.get(id).is_some_and(|c| !c.archived && c.category_id == parent))
    }

    pub fn spending(&self, t: &Transaction) -> bool {
        matches!(t.splits.as_slice(), [s] if s.amount == t.amount && ledger::transfer(s).is_none()
            && !ledger::explicitly_unassigned(t,s))
            && t.amount < 0
            && t.transfer_account_id.is_none()
            && self.accounts.contains(t.account_id.as_str())
            && !ledger::starting_balance(t)
    }

    pub fn label<'t>(&self, t: &'t Transaction) -> Option<&'t str> {
        if !self.spending(t) || t.extra.get("approved") == Some(&Value::Bool(false)) {
            return None;
        }
        t.splits[0].category_id.as_deref().filter(|id| self.categories.contains(id))
    }

    pub fn observe(&mut self, t: &'a Transaction) {
        let Some(parent) = self.label(t) else { return };
        let child = subcategories::child_of(&t.splits[0]).filter(|id| self.valid(parent, Some(id)));
        let event = Event { day: &t.date, account: &t.account_id, amount: t.amount.unsigned_abs(), parent, child };
        let payee = key(&t.payee);
        let raw = t.extra.get("importedPayee").and_then(Value::as_str).and_then(key).filter(|s| Some(s) != payee.as_ref());
        for name in payee.into_iter().chain(raw) {
            let list = self.merchants.entry(name).or_default();
            let pos = list.partition_point(|e| e > &event);
            if pos < WINDOW {
                if list.len() == WINDOW {
                    list.pop();
                }
                list.insert(pos, event);
            }
        }
    }

    pub fn suggest(&self, account: &str, bank: &str, payee: &str, amount: i64) -> Option<Suggestion> {
        if amount >= 0 || !self.accounts.contains(account) {
            return None;
        }
        self.lookup(Some(account), bank, payee, amount.unsigned_abs())
    }

    pub(crate) fn lookup(&self, account: Option<&str>, bank: &str, payee: &str, amount: u64) -> Option<Suggestion> {
        let raw = key(bank);
        let name = key(payee);
        let get = |k: &Option<String>| k.as_ref().and_then(|k| self.merchants.get(k));
        let entries = get(&raw).or_else(|| get(&name))?;
        let mut answer = predict(entries, account, amount)?;
        if name != raw && get(&raw).is_some() {
            if let Some(other) = get(&name).and_then(|e| predict(e, account, amount)) {
                if !other.automatic || answer.category_id != other.category_id {
                    answer.automatic = false;
                }
                if answer.subcategory_id != other.subcategory_id {
                    answer.subcategory_id = None;
                }
            }
        }
        Some(answer)
    }
}

fn predict(entries: &[Event<'_>], account: Option<&str>, amount: u64) -> Option<Suggestion> {
    let mut rows = entries.to_vec();
    let first = *rows.first()?;
    let mixed = rows.iter().any(|e| e.parent != first.parent);
    // An account-specific pattern needs independent observations. A fixed
    // price must recur across days and distinguish a single category.
    let local = mixed
        && account.is_some_and(|id| rows.iter().filter(|e| e.account == id).count() >= 3)
        && rows.iter().any(|e| Some(e.account) != account);
    if local {
        rows.retain(|e| Some(e.account) == account);
    }
    let same = |r: &Event| r.amount.abs_diff(amount) <= amount / 50;
    let mut price = false;
    if rows.iter().any(|e| e.parent != rows[0].parent) {
        let near: Vec<_> = rows.iter().copied().filter(same).collect();
        if near.len() >= 2 && near.iter().all(|e| e.parent == near[0].parent) && near.iter().any(|e| e.day != near[0].day) {
            rows = near;
            price = true;
        }
    }
    let total = rows.len();
    let mut tally = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        let entry = tally.entry(r.parent).or_insert((0, 0, i));
        entry.0 += if i < 3 { 4 } else { 1 };
        entry.1 += 1;
    }
    let (parent, (_, matches, _)) = tally.into_iter().max_by_key(|(_, (weight, _, i))| (*weight, std::cmp::Reverse(*i)))?;
    let days = rows.iter().filter(|e| e.parent == parent).map(|e| e.day).collect::<HashSet<_>>().len();
    // A subscription merchant can also sell big-ticket items. Require
    // confirmation when a purchase falls far outside even its observed range.
    let in_range = rows.iter().any(|e| amount <= e.amount.saturating_mul(3)) && rows.iter().any(|e| e.amount <= amount.saturating_mul(3));
    let automatic = days >= 4 && matches == total && in_range;
    let child = rows[0].child.filter(|c| automatic && rows.iter().all(|e| e.child == Some(*c)));
    Some(Suggestion {
        category_id: parent.into(),
        subcategory_id: child.map(str::to_owned),
        automatic,
        matches,
        total,
        price,
        account: local,
    })
}

impl History<'_> {
    pub(crate) fn review(&self, r: &crate::bank_import::Row, account: &str, payee: &str, classified: bool) -> Option<Review> {
        if r.duplicate
            || r.possible_duplicate
            || r.statement_charge.is_some()
            || r.schedule_link.is_some()
            || r.refund_of.is_some()
            || r.transfer_account_id.is_some()
            || r.amount >= 0
            || !self.accounts.contains(account)
        {
            return None;
        }
        let group = key(&r.payee).map(|_| r.payee.clone());
        let suggestion = if classified {
            None
        } else if processor(&r.payee) && payee == r.payee {
            // A processor may serve unrelated merchants. Only consider a complete
            // descriptor matching history, never a substring or the processor itself.
            let merchant = r.memo.lines().next().unwrap_or_default().trim();
            self.suggest(account, merchant, merchant, r.amount).map(|s| Suggestion {
                automatic: false, subcategory_id: None, ..s
            })
        } else {
            self.suggest(account, &r.payee, payee, r.amount)
        };
        Some(Review { group, suggestion })
    }
}

/// Separate preview evidence from the user's decision. Older callers and rules-only
/// imports have no decision. A history prefill must still agree at save time.
pub(crate) fn validate_choices(
    b: &Budget,
    account: &str,
    choices: &[crate::bank_import::Choice],
    imported: &HashSet<String>,
) -> Result<(), String> {
    if choices.iter().all(|c| c.row.reviewed_filing.is_none()) {
        return Ok(());
    }
    let history = History::new(b);
    let stale = || crate::t!("The budget or this change is different from what you reviewed. Review it again.");
    for c in choices {
        let r = &c.row;
        let Some(pick) = &r.reviewed_filing else { continue };
        if c.action == "skip" || imported.contains(r.import_id.as_ref().unwrap_or(&r.id)) {
            continue;
        }
        if c.action != "new" || r.transfer_account_id.is_some() || r.import_id.is_some() {
            return Err(stale());
        }
        let t = crate::bank_import::new_transaction(b, account, r);
        if !history.spending(&t) {
            return Err(stale());
        }
        let review = history.review(r, account, &t.payee, t.splits[0].category_id.is_some()).ok_or_else(stale)?;
        if pick.source == "history" {
            let Some(s) = review.suggestion else { return Err(stale()) };
            if !s.automatic || pick.category_id.as_ref() != Some(&s.category_id) || pick.subcategory_id != s.subcategory_id {
                return Err(stale());
            }
        } else if pick.source != "manual"
            || match &pick.category_id {
                Some(id) => !history.valid(id, pick.subcategory_id.as_deref()),
                None => pick.subcategory_id.is_some(),
            }
        {
            return Err(stale());
        }
    }
    Ok(())
}

fn needs(b: &Budget, index: &History, t: &Transaction, today: &str) -> bool {
    t.date.as_str() <= today && index.spending(t) && ledger::needs_category(b, t, &t.splits[0])
}

/// A bounded, re-openable review of existing spending. The UI can submit a
/// selection using the ordinary bulk category edit, or explicitly ask for help.
pub fn pending(b: &Budget) -> Value {
    let index = History::new(b);
    let today = crate::calendar::local_today();
    let mut rows: Vec<_> = b.transactions.iter().filter(|t| needs(b, &index, t, &today)).collect();
    rows.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
    let total = rows.len();
    let items: Vec<_> = rows
        .into_iter()
        .take(200)
        .map(|t| {
            let raw = t.extra.get("importedPayee").and_then(Value::as_str).unwrap_or(&t.payee);
            let mut copy = t.clone();
            copy.splits[0].category_id = None;
            crate::payee_rules::apply_new(b, &mut copy);
            let rule = copy.splits[0].category_id.as_ref().filter(|id| index.valid(id, None));
            let suggestion = if rule.is_none() { index.suggest(&t.account_id, raw, &t.payee, t.amount) } else { None };
            // As in an import: one choice never reaches every purchase paid through a processor.
            let group = key(&t.payee).map(|_| &t.payee);
            serde_json::json!({"id":t.id,"payee":t.payee,"group":group,"date":t.date,"amount":t.amount,
            "categoryId":rule,"subcategoryId":subcategories::child_of(&copy.splits[0]),"suggestion":suggestion})
        })
        .collect();
    serde_json::json!({"total":total,"items":items})
}

/// The group a person saw is never silently extended to include a later import.
/// A concurrent manual category, transfer or deletion invalidates the whole group.
pub(crate) fn check_bulk(b: &Budget, ids: &HashSet<&str>, a: &Value) -> Result<(), String> {
    let index = History::empty(b);
    let today = crate::calendar::local_today();
    if ids.is_empty()
        || !a["value"].as_str().is_some_and(|id| index.valid(id, a["subcategoryId"].as_str()))
        || b.transactions.iter().filter(|t| ids.contains(t.id.as_str()) && needs(b, &index, t, &today)).count() != ids.len()
    {
        return Err(crate::t!("The budget or this change is different from what you reviewed. Review it again."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        bank_import::{self, BankTransaction, Choice},
        test_support::{purchase, sample},
    };
    use serde_json::json;

    fn budget() -> Budget {
        let mut b = sample();
        b.categories.push(Category {
            extra: Default::default(),
            id: "travel".into(),
            name: "Travel".into(),
            group: "Life".into(),
            target: 0,
        });
        for i in 1..=5 {
            let mut t = purchase();
            t.id = format!("past{i}");
            t.date = format!("2024-01-{i:02}");
            t.payee = "Panda".into();
            t.extra.insert("importedPayee".into(), json!(format!("PANDA STORE {i}")));
            b.transactions.push(t);
        }
        b
    }
    fn raw() -> BankTransaction {
        BankTransaction {
            fit: "simplefin:1:tx".into(),
            date: "2025-04-01".into(),
            payee: "Panda Store 9921".into(),
            memo: "".into(),
            amount: -4501,
            transfer_account_id: None,
        }
    }
    fn choice(b: &Budget, pick: Value) -> Choice {
        let mut row = bank_import::review(b, "card", vec![raw()]).unwrap().pop().unwrap();
        row.reviewed_filing = serde_json::from_value(pick).unwrap();
        Choice { row, action: "new".into(), match_id: None }
    }
    #[test]
    fn preview_and_replay_save_the_reviewed_pair_once_without_approval() {
        let b = budget();
        let pick = json!({"source":"history","categoryId":"food"});
        let c = choice(&b, pick.clone());
        assert!(c.row.filing.as_ref().unwrap().suggestion.as_ref().unwrap().automatic);
        assert_eq!(b.transactions.len(), 5);
        let step = json!({"accountId":"card","choices":[{"row":c.row,"action":"new"}]});
        let imported = bank_import::apply(b.clone(), "card", vec![c]).unwrap();
        let t = imported.transactions.iter().find(|t| t.payee == "Panda Store 9921").unwrap();
        assert_eq!(t.splits[0].category_id.as_deref(), Some("food"));
        assert_eq!(t.extra.get("approved"), Some(&json!(false)));
        assert!(!t.extra.contains_key("filing"));
        assert_eq!(imported.schema_version, b.schema_version);
        let reopened: Budget = serde_json::from_slice(&serde_json::to_vec(&imported).unwrap()).unwrap();
        let again = bank_import::apply(reopened, "card", serde_json::from_value(step["choices"].clone()).unwrap()).unwrap();
        assert_eq!(again, imported);
        assert_eq!(History::new(&again).suggest("card", "Panda", "Panda", -1).unwrap().total, 5);
        let mut legacy = bank_import::apply(b.clone(), "card", vec![choice(&b, Value::Null)]).unwrap();
        assert_eq!(pending(&legacy)["total"], 1);
        assert_eq!(pending(&legacy)["items"][0]["group"], pending(&legacy)["items"][0]["payee"]);
        // One choice reaches a merchant's other purchases, never everything paid through a processor.
        legacy.transactions.iter_mut().find(|t| t.payee == "Panda Store 9921").unwrap().payee = "PayPal".into();
        assert_eq!(pending(&legacy)["items"][0]["group"], Value::Null);
    }
    #[test]
    fn manual_correction_clear_and_stale_history_are_distinct() {
        let b = budget();
        let c = choice(&b, json!({"source":"history","categoryId":"food"}));
        let mut changed = b.clone();
        changed.transactions[4].splits[0].category_id = Some("travel".into());
        assert!(bank_import::apply(changed, "card", vec![c]).is_err());
        for bad in [
            json!({"source":"history","categoryId":"travel"}),
            json!({"source":"manual","categoryId":"payment"}),
            json!({"source":"manual","categoryId":"food","subcategoryId":"missing"}),
            json!({"source":"unknown","categoryId":"food"}),
        ] {
            assert!(bank_import::apply(b.clone(), "card", vec![choice(&b, bad)]).is_err());
        }
        let chosen = bank_import::apply(b.clone(), "card", vec![choice(&b, json!({"source":"manual","categoryId":"travel"}))]).unwrap();
        assert!(chosen.transactions.iter().any(|t| t.splits[0].category_id.as_deref() == Some("travel")));
        let mut rule = b.clone();
        rule.extra.insert("payeeRules".into(), json!([{"id":"rule","match":"Panda Store","payee":"Panda","categoryId":"travel"}]));
        let c = choice(&rule, json!({"source":"manual","categoryId":null}));
        assert!(c.row.filing.as_ref().unwrap().suggestion.is_none());
        let left = bank_import::apply(rule, "card", vec![c]).unwrap();
        let review = pending(&left);
        assert_eq!(review["total"], 1);
        let a = json!({"type":"bulk","operation":"category","onlyUncategorized":true,"value":"travel","ids":[review["items"][0]["id"]]});
        let saved = workflows::apply(left, &a).unwrap();
        assert_eq!(pending(&saved)["total"], 0);
        assert!(workflows::apply(saved, &a).is_err());
    }
    #[test]
    fn confidence_excludes_unapproved_transfers_splits_refunds_and_ambiguous_merchants() {
        let mut b = budget();
        b.transactions[0].extra.insert("approved".into(), json!(false));
        b.transactions[1].transfer_account_id = Some("cash".into());
        b.transactions[2].splits.push(purchase().splits[0].clone());
        b.transactions[3].amount = 5000;
        b.transactions[3].splits[0].amount = 5000;
        let index = History::new(&b);
        let s = index.suggest("card", "Panda 3", "Panda", -1).unwrap();
        assert!(!s.automatic);
        assert_eq!(s.total, 1);
        assert!(index.suggest("card", "Panda Eats", "Panda Eats", -1).is_none());
        assert!(index.suggest("card", "Panda", "Panda", 1).is_none());
        assert!(History::new(&sample()).suggest("card", "Panda", "Panda", -1).is_none());
    }
    #[test]
    fn outlier_and_same_day_duplicates_require_confirmation() {
        let mut b = budget();
        let check = |b: &Budget, amount| History::new(b).suggest("card", "Panda", "Panda", amount).unwrap().automatic;
        assert!(!check(&b, -18000));
        assert!(!check(&b, -100));
        assert!(check(&b, -4900));
        for t in &mut b.transactions {
            t.date = "2025-01-01".into();
        }
        assert!(!check(&b, -4900));
        b.categories.iter_mut().find(|c| c.id == "food").unwrap().extra.insert("hidden".into(), json!(true));
        assert!(History::new(&b).suggest("card", "Panda", "Panda", -4900).is_none());
    }
    #[test]
    fn unapproved_import_remembers_rename_without_recycling_suggestion() {
        let mut b = budget();
        for t in &mut b.transactions {
            t.extra.insert("approved".into(), json!(false));
        }
        let names = workflows::BankNames::new(&b);
        let (payee, category) = names.get("PANDA STORE").unwrap();
        assert_eq!(payee, "Panda");
        assert!(category.is_none());
        assert!(names.category("PANDA STORE", Some(-5000)).is_none());
        assert!(History::new(&b).suggest("card", "Panda", "Panda", -5000).is_none());
    }
    #[test]
    fn large_history_keeps_a_bounded_window_for_each_merchant() {
        let mut b = budget();
        b.transactions = (0..50000)
            .map(|i| {
                let mut t = purchase();
                t.date = format!("2024-01-{:02}", i % 27 + 1);
                t.payee = format!("Market {}{}", char::from(b'A' + (i / 20 % 20) as u8), char::from(b'A' + (i % 20) as u8));
                t.id = i.to_string();
                t
            })
            .collect();
        let now = std::time::Instant::now();
        let index = History::new(&b);
        let indexed = now.elapsed();
        assert_eq!(index.merchants.len(), 400);
        assert!(index.merchants.values().all(|list| list.len() == WINDOW));
        let lookups = std::time::Instant::now();
        for t in b.transactions.iter().take(1000) {
            assert!(index.suggest("card", &t.payee, &t.payee, -5010).unwrap().automatic);
        }
        eprintln!("50000 purchases indexed in {indexed:?}, 1000 decisions in {:?}", lookups.elapsed());
    }
    #[test]
    fn recurring_price_and_account_patterns_do_not_override_a_new_conflict() {
        let mut b = budget();
        for i in 1..=5 {
            let mut t = b.transactions[i - 1].clone();
            t.id = format!("other{i}");
            t.date = format!("2024-03-{i:02}");
            t.splits[0].category_id = Some("travel".into());
            t.amount = -1100;
            t.splits[0].amount = -1100;
            b.transactions.push(t);
        }
        let check = |b: &Budget, amount| History::new(b).suggest("card", "Panda", "Panda", amount).unwrap();
        let s = check(&b, -1110);
        assert!(s.price && s.automatic && s.category_id == "travel");
        assert!(!check(&b, -8000).automatic);
        for t in b.transactions.iter_mut().skip(5) {
            t.account_id = "cash".into();
        }
        let s = check(&b, -8000);
        assert!(s.account && s.automatic && s.category_id == "food");
        b.transactions[4].splits[0].category_id = Some("travel".into());
        assert!(!check(&b, -8000).automatic);
    }
}
