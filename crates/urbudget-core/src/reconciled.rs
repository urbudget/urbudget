//! F05, confirm changes to reconciled entries (Request 50). An account can ask before an edit
//! changes what was already reconciled in it. The setting is `Account.extra.confirmReconciledChanges`
//! (absent means off) and needs budget schema 3, because an older app would save such a change
//! without asking.
//!
//! The impact of an edit compares the effective postings of every transaction it touches, before
//! and after, as the ledger expands them: a transfer's incoming side and each leg of a split
//! transfer are postings of their own. A posting is keyed by its saved transaction, its leg and
//! its side, so a change of account shows as one change. It needs approval when it was reconciled
//! on either version, an account it is in is protected before or after the edit, and its amount
//! (and so its direction), date, account, status or existence changes. Payee, memo, flag, category
//! and subcategory never ask. A new ordinary reconciliation has its own confirmation and doesn't.
use crate::domain::{Account, Budget, Cleared, Transaction};
use crate::patch::Patch;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The account setting, in `Account.extra`.
pub const SETTING: &str = "confirmReconciledChanges";

/// Whether `account` asks before its reconciled entries change.
pub fn protected(account: &Account) -> bool {
    account.extra.get(SETTING) == Some(&Value::Bool(true))
}

/// Turns the setting on or off. Off removes it: absent is the default.
pub fn set(account: &mut Account, on: bool) {
    if on {
        account.extra.insert(SETTING.into(), Value::Bool(true));
    } else {
        account.extra.remove(SETTING);
    }
}

/// The workflow action `{"type":"setReconciledProtection","accountId":…,"enabled":true|false}`.
/// `false` is the explicit reset to the default: the setting is removed, never stored as off.
/// Turning it on adopts budget schema 3, which the edit's review asks for.
pub fn apply_action(budget: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["accountId"].as_str().ok_or_else(|| crate::t!("Account not found."))?;
    let on = action["enabled"].as_bool().ok_or_else(|| "Missing enabled".to_owned())?;
    let account = budget.accounts.iter_mut().find(|a| a.id == id).ok_or_else(|| crate::t!("Account not found."))?;
    set(account, on);
    Ok(())
}

/// Which side of its transaction a posting is: the account the transaction is in, or the
/// account a transfer (or a split transfer's leg) reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Source,
    Destination,
}

/// One effective posting, as an account's register and balance see it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Posting {
    pub account_id: String,
    pub amount: i64,
    pub date: String,
    pub status: Cleared,
}

/// A posting an edit changes, with what it was and what it would be. `None` is no posting.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub transaction_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg: Option<String>,
    pub side: Side,
    pub payee: String,
    pub before: Option<Posting>,
    pub after: Option<Posting>,
}

/// A protected account the edit reaches: how many of its reconciled postings change, and its
/// balance and cleared balance (reconciled included) before and after the whole edit.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountImpact {
    pub account_id: String,
    pub name: String,
    pub changes: usize,
    pub balance_before: i64,
    pub balance_after: i64,
    pub cleared_before: i64,
    pub cleared_after: i64,
}

/// What an edit would change of protected reconciled entries.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Impact {
    /// Transactions with a change that asks.
    pub transactions: usize,
    pub changes: Vec<Change>,
    pub accounts: Vec<AccountImpact>,
}

type Key = (Option<String>, Side);

/// A split's leg, by its stable `legId` when it has one, else its position.
fn leg(s: &crate::domain::Split, i: usize) -> String {
    s.extra.get("legId").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| format!("#{i}"))
}

/// `t`'s postings, as `ledger::transactions` expands it: one per side, or one per leg of a split
/// transfer on each side. A missing incoming status counts as cleared, as the engine counts it.
fn postings(t: &Transaction) -> Vec<(Key, Posting)> {
    let posting = |account: &str, amount: i64, status: Cleared| Posting {
        account_id: account.to_owned(),
        amount,
        date: t.date.clone(),
        status,
    };
    if !t.splits.iter().any(|s| crate::ledger::transfer(s).is_some()) {
        let mut out = vec![((None, Side::Source), posting(&t.account_id, t.amount, t.status))];
        if let Some(peer) = &t.transfer_account_id {
            out.push(((None, Side::Destination), posting(peer, -t.amount, t.transfer_status.unwrap_or(Cleared::Cleared))));
        }
        return out;
    }
    let mut out = Vec::with_capacity(t.splits.len() * 2);
    for (i, s) in t.splits.iter().enumerate() {
        let leg = leg(s, i);
        out.push(((Some(leg.clone()), Side::Source), posting(&t.account_id, s.amount, t.status)));
        if let Some(peer) = crate::ledger::transfer(s) {
            out.push(((Some(leg), Side::Destination), posting(peer, -s.amount, crate::ledger::status(s))));
        }
    }
    out
}

/// The adjustment `domain::reconcile` adds: part of an ordinary reconciliation.
fn reconciliation_adjustment(t: &Transaction) -> bool {
    t.payee == "Reconciliation adjustment"
        && t.transfer_account_id.is_none()
        && t.splits.len() == 1
        && t.splits[0].extra.get("unassigned") == Some(&Value::Bool(true))
}

/// Whether a change of a posting needs approval, given the accounts protected before or after.
fn asks(before: Option<&Posting>, after: Option<&Posting>, guarded: &HashSet<&str>, new_adjustment: bool) -> bool {
    if before == after {
        return false;
    }
    let reconciled = |p: Option<&Posting>| p.is_some_and(|p| p.status == Cleared::Reconciled);
    if !reconciled(before) && !reconciled(after) {
        return false;
    }
    let in_guarded = |p: Option<&Posting>| p.is_some_and(|p| guarded.contains(p.account_id.as_str()));
    if !in_guarded(before) && !in_guarded(after) {
        return false;
    }
    match (before, after) {
        // Reconciling: a cleared posting becomes reconciled and nothing else about it changes.
        (Some(b), Some(a)) => !(b.status == Cleared::Cleared
            && a.status == Cleared::Reconciled
            && b.account_id == a.account_id
            && b.amount == a.amount
            && b.date == a.date),
        (None, Some(_)) => !new_adjustment,
        _ => true,
    }
}

/// The policy of each account after `patch`, from the policy before.
fn policies<'a>(before: &'a Budget, patch: &'a Patch) -> (HashSet<&'a str>, HashSet<&'a str>) {
    let was: HashSet<&str> = before.accounts.iter().filter(|a| protected(a)).map(|a| a.id.as_str()).collect();
    let mut is = was.clone();
    if let Some(c) = &patch.accounts {
        for a in &c.upsert {
            if protected(a) {
                is.insert(a.id.as_str());
            } else {
                is.remove(a.id.as_str());
            }
        }
        for id in &c.delete {
            is.remove(id.as_str());
        }
    }
    (was, is)
}

/// What `patch` would change of reconciled entries in protected accounts of `before`, or `None`
/// when it changes none. Reads only the transactions the patch touches, except for the balances
/// of an account it reaches.
pub fn impact(before: &Budget, patch: &Patch) -> Option<Impact> {
    let (was, is) = policies(before, patch);
    if was.is_empty() && is.is_empty() {
        return None;
    }
    let guarded: HashSet<&str> = was.union(&is).copied().collect();
    let touched = patch.transactions.as_ref()?;
    let upserts: HashMap<&str, &Transaction> = touched.upsert.iter().map(|t| (t.id.as_str(), t)).collect();
    let ids: BTreeSet<&str> = upserts.keys().copied().chain(touched.delete.iter().map(String::as_str)).collect();
    if ids.is_empty() {
        return None;
    }
    let old: HashMap<&str, &Transaction> = before.transactions.iter()
        .filter(|t| ids.contains(t.id.as_str()))
        .map(|t| (t.id.as_str(), t))
        .collect();
    let mut changes = vec![];
    let mut transactions = 0;
    // Every posting of a touched transaction, on both versions, for the balances below.
    let mut moved: Vec<(Option<Posting>, Option<Posting>)> = vec![];
    for id in &ids {
        let b = old.get(id).copied();
        let a = upserts.get(id).copied();
        let mut before_postings: BTreeMap<Key, Posting> = b.map(postings).unwrap_or_default().into_iter().collect();
        let after_postings: BTreeMap<Key, Posting> = a.map(postings).unwrap_or_default().into_iter().collect();
        let new_adjustment = b.is_none() && a.is_some_and(reconciliation_adjustment);
        let mut asked = false;
        let keys: BTreeSet<Key> = before_postings.keys().chain(after_postings.keys()).cloned().collect();
        for key in keys {
            let was = before_postings.remove(&key);
            let will = after_postings.get(&key).cloned();
            if asks(was.as_ref(), will.as_ref(), &guarded, new_adjustment) {
                asked = true;
                changes.push(Change {
                    transaction_id: (*id).to_owned(),
                    leg: key.0.clone(),
                    side: key.1,
                    payee: a.or(b).map(|t| t.payee.clone()).unwrap_or_default(),
                    before: was.clone(),
                    after: will.clone(),
                });
            }
            moved.push((was, will));
        }
        transactions += usize::from(asked);
    }
    if changes.is_empty() {
        return None;
    }
    let reached: BTreeSet<&str> = changes.iter()
        .flat_map(|c| [c.before.as_ref(), c.after.as_ref()])
        .flatten()
        .map(|p| p.account_id.as_str())
        .filter(|a| guarded.contains(a))
        .collect();
    let opening_after: HashMap<&str, i64> = patch.accounts.iter()
        .flat_map(|c| &c.upsert)
        .map(|a| (a.id.as_str(), a.opening_balance))
        .collect();
    let mut accounts = vec![];
    for account in reached {
        let record = before.accounts.iter().find(|a| a.id == account);
        let name = patch.accounts.iter().flat_map(|c| &c.upsert).find(|a| a.id == account)
            .or(record).map(|a| a.name.clone()).unwrap_or_default();
        let opening = record.map_or(0, |a| a.opening_balance);
        let counts = |p: &Posting| (p.amount, if p.status == Cleared::Uncleared { 0 } else { p.amount });
        let (mut balance, mut cleared) = (opening, opening);
        for t in &before.transactions {
            for (_, p) in postings(t).iter().filter(|(_, p)| p.account_id == account) {
                let (all, settled) = counts(p);
                balance += all;
                cleared += settled;
            }
        }
        let shift = opening_after.get(account).map_or(0, |o| o - opening);
        let (mut balance_after, mut cleared_after) = (balance + shift, cleared + shift);
        for (was, will) in &moved {
            for (p, sign) in [(was, -1), (will, 1)] {
                if let Some(p) = p.as_ref().filter(|p| p.account_id == account) {
                    let (all, settled) = counts(p);
                    balance_after += sign * all;
                    cleared_after += sign * settled;
                }
            }
        }
        accounts.push(AccountImpact {
            account_id: account.to_owned(),
            name,
            changes: changes.iter()
                .filter(|c| [c.before.as_ref(), c.after.as_ref()].into_iter().flatten().any(|p| p.account_id == account))
                .count(),
            balance_before: balance,
            balance_after,
            cleared_before: cleared,
            cleared_after,
        });
    }
    Some(Impact { transactions, changes, accounts })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tests::sample;
    use crate::domain::{AccountKind, Split};
    use serde_json::json;

    /// 300 SAR opening cash with a reconciled 90 outflow, the plan's own example.
    pub(super) fn cash() -> Budget {
        let mut b = sample();
        b.accounts = vec![
            Account { extra: Default::default(), id: "cash".into(), name: "Cash".into(), kind: AccountKind::Cash, opening_balance: 30_000, archived: false },
            Account { extra: Default::default(), id: "card".into(), name: "Card".into(), kind: AccountKind::Credit, opening_balance: 0, archived: false },
        ];
        b.transactions = vec![Transaction {
            extra: Default::default(),
            id: "groceries".into(),
            date: "2026-11-02".into(),
            account_id: "cash".into(),
            payee: "Market".into(),
            memo: String::new(),
            amount: -9_000,
            status: Cleared::Reconciled,
            splits: vec![Split { extra: Default::default(), category_id: Some(b.categories[0].id.clone()), amount: -9_000 }],
            transfer_account_id: None,
            transfer_status: None,
        }];
        b
    }
    pub(super) fn protect(b: &mut Budget, id: &str) {
        set(b.accounts.iter_mut().find(|a| a.id == id).unwrap(), true);
    }
    fn of(before: &Budget, after: &Budget) -> Option<Impact> {
        impact(before, &Patch::diff(before, after))
    }

    #[test]
    fn editing_a_protected_reconciled_amount_reports_the_balances() {
        let mut before = cash();
        protect(&mut before, "cash");
        let mut after = before.clone();
        after.transactions[0].amount = -11_200;
        after.transactions[0].splits[0].amount = -11_200;
        let impact = of(&before, &after).expect("asks");
        assert_eq!(impact.transactions, 1);
        assert_eq!(impact.changes[0].before.as_ref().unwrap().amount, -9_000);
        assert_eq!(impact.changes[0].after.as_ref().unwrap().amount, -11_200);
        let cash = &impact.accounts[0];
        assert_eq!((cash.balance_before, cash.balance_after), (21_000, 18_800), "210 becomes 188");
        assert_eq!((cash.cleared_before, cash.cleared_after), (21_000, 18_800));

        let mut deleted = before.clone();
        deleted.transactions.clear();
        let impact = of(&before, &deleted).expect("a delete asks");
        assert_eq!(impact.changes[0].after, None);
        assert_eq!(impact.accounts[0].balance_after, 30_000, "deleting restores 300");
        // Undoing the delete restores a reconciled row: that asks too.
        assert!(of(&deleted, &before).is_some());
    }

    #[test]
    fn labels_and_unprotected_accounts_never_ask() {
        let before = cash();
        let mut after = before.clone();
        after.transactions[0].amount = -11_200;
        after.transactions[0].splits[0].amount = -11_200;
        assert_eq!(of(&before, &after), None, "nothing is protected");

        let mut before = cash();
        protect(&mut before, "card");
        assert_eq!(of(&before, &after.clone()), None, "only another account is protected");

        let mut before = cash();
        protect(&mut before, "cash");
        let mut labelled = before.clone();
        let t = &mut labelled.transactions[0];
        t.payee = "Corner market".into();
        t.memo = "weekly".into();
        t.extra.insert("flag".into(), json!("red"));
        t.splits[0].category_id = Some(before.categories[1].id.clone());
        t.splits[0].extra.insert("subcategoryId".into(), json!("sc-veg"));
        t.extra.insert("bankImportIds".into(), json!(["bank:1"]));
        assert_eq!(of(&before, &labelled), None);
    }

    #[test]
    fn a_status_change_asks_but_an_ordinary_reconciliation_does_not() {
        let mut before = cash();
        protect(&mut before, "cash");
        let mut unreconciled = before.clone();
        unreconciled.transactions[0].status = Cleared::Cleared;
        assert!(of(&before, &unreconciled).is_some(), "reconciled to cleared asks");
        // The other way, by itself, is reconciling.
        assert_eq!(of(&unreconciled, &before), None);
        // A reconciliation's adjustment is new and reconciled, and part of it.
        let reconciled = crate::domain::reconcile(unreconciled.clone(), "cash", 20_000, "2026-11-30", "adjust").unwrap();
        assert!(reconciled.transactions.iter().any(|t| t.id == "adjust" && t.status == Cleared::Reconciled));
        assert_eq!(of(&unreconciled, &reconciled), None);
        // A new reconciled entry that is no adjustment asks.
        let mut added = before.clone();
        let mut copy = added.transactions[0].clone();
        copy.id = "restored".into();
        added.transactions.push(copy);
        assert!(of(&before, &added).is_some());
    }

    #[test]
    fn protection_before_or_after_counts_so_turning_it_off_cannot_bypass_it() {
        let mut before = cash();
        protect(&mut before, "cash");
        let mut after = before.clone();
        set(&mut after.accounts[0], false);
        after.transactions[0].date = "2026-11-03".into();
        assert!(of(&before, &after).is_some(), "turned off in the same edit");
        let mut on = cash();
        protect(&mut on, "cash");
        on.transactions[0].date = "2026-11-03".into();
        assert!(of(&cash(), &on).is_some(), "turned on in the same edit");
        // Turning it on or off alone changes no posting.
        assert_eq!(of(&cash(), &{ let mut b = cash(); protect(&mut b, "cash"); b }), None);
    }

    #[test]
    fn the_workflow_action_turns_it_on_and_resets_it() {
        let b = cash();
        let on = crate::workflows::apply(b.clone(), &json!({"type":"setReconciledProtection","accountId":"cash","enabled":true})).unwrap();
        assert!(protected(&on.accounts[0]));
        assert_eq!(crate::format::required(&on).schema, 3);
        let off = crate::workflows::apply(on, &json!({"type":"setReconciledProtection","accountId":"cash","enabled":false})).unwrap();
        assert!(!off.accounts[0].extra.contains_key(SETTING), "reset removes it");
        assert_eq!(off.accounts, b.accounts);
        assert!(crate::workflows::apply(b.clone(), &json!({"type":"setReconciledProtection","accountId":"missing","enabled":true})).is_err());
        assert!(crate::workflows::apply(b, &json!({"type":"setReconciledProtection","accountId":"cash"})).is_err());
    }

    #[test]
    fn a_transfer_asks_for_its_protected_reconciled_incoming_side_only() {
        let mut before = cash();
        protect(&mut before, "card");
        let t = &mut before.transactions[0];
        t.status = Cleared::Uncleared;
        t.transfer_account_id = Some("card".into());
        t.transfer_status = Some(Cleared::Reconciled);
        t.splits.clear();
        let mut after = before.clone();
        after.transactions[0].amount = -5_000;
        let impact = of(&before, &after).expect("the card side is reconciled and protected");
        assert_eq!(impact.changes.len(), 1);
        assert_eq!(impact.changes[0].side, Side::Destination);
        assert_eq!(impact.changes[0].before.as_ref().unwrap().amount, 9_000);
        assert_eq!(impact.accounts[0].account_id, "card");
        assert_eq!((impact.accounts[0].balance_before, impact.accounts[0].balance_after), (9_000, 5_000));
        // The source side alone being reconciled, in an unprotected account, doesn't ask.
        let mut source = before.clone();
        source.transactions[0].status = Cleared::Reconciled;
        source.transactions[0].transfer_status = Some(Cleared::Uncleared);
        let mut edited = source.clone();
        edited.transactions[0].amount = -5_000;
        assert_eq!(of(&source, &edited), None);
    }

    #[test]
    fn a_split_transfer_leg_is_its_own_posting() {
        let mut before = cash();
        protect(&mut before, "card");
        let category = before.categories[0].id.clone();
        let t = &mut before.transactions[0];
        t.amount = -9_000;
        t.splits = vec![
            Split { extra: Default::default(), category_id: Some(category), amount: -4_000 },
            Split { extra: serde_json::Map::from_iter([("transferAccountId".into(), json!("card")), ("transferStatus".into(), json!("reconciled")), ("legId".into(), json!("lg-pay"))]).into(), category_id: None, amount: -5_000 },
        ];
        let mut after = before.clone();
        after.transactions[0].splits[0].amount = -3_000;
        after.transactions[0].amount = -8_000;
        assert_eq!(of(&before, &after), None, "the category leg and the cash side are unprotected");
        let mut paid = before.clone();
        paid.transactions[0].splits[1].amount = -6_000;
        paid.transactions[0].amount = -10_000;
        let impact = of(&before, &paid).expect("the reconciled card leg changes");
        assert_eq!(impact.changes.len(), 1);
        assert_eq!(impact.changes[0].leg.as_deref(), Some("lg-pay"));
        assert_eq!(impact.changes[0].side, Side::Destination);
    }

    /// Brief 04's open question, settled from the plan (section 5, F05: compare effective
    /// postings after transfer conversion; ask when a posting reconciled on either version
    /// changes amount, date, account, direction, status or existence). Turning a reconciled
    /// entry into a transfer side keeps its own posting and adds an incoming side, so it asks
    /// only when that changes a reconciled posting in a protected account: the incoming side
    /// created reconciled there, the other side's own reconciled entry merged away, or the
    /// entry's own amount, date or status changed with it.
    #[test]
    fn a_reconciled_entry_turned_into_a_transfer_side_asks_only_when_a_reconciled_posting_changes() {
        let convert = |b: &mut Budget, incoming: Cleared| {
            let t = &mut b.transactions[0];
            t.splits[0].category_id = None;
            t.transfer_account_id = Some("card".into());
            t.transfer_status = Some(incoming);
        };
        let mut before = cash();
        protect(&mut before, "cash");
        protect(&mut before, "card");
        // Its posting in Cash is unchanged and the new Card side isn't reconciled: nothing asks.
        let mut joined = before.clone();
        convert(&mut joined, Cleared::Cleared);
        assert_eq!(of(&before, &joined), None);
        // The Card side created already reconciled, in a protected account: asks for that side.
        let mut reconciled = before.clone();
        convert(&mut reconciled, Cleared::Reconciled);
        let impact = of(&before, &reconciled).expect("a reconciled posting appears in Card");
        assert_eq!((impact.changes.len(), impact.changes[0].side, impact.changes[0].before.as_ref()), (1, Side::Destination, None));
        // Card unprotected: the same conversion doesn't ask.
        let mut open = cash();
        protect(&mut open, "cash");
        let mut opened = open.clone();
        convert(&mut opened, Cleared::Reconciled);
        assert_eq!(of(&open, &opened), None);
        // Card's own reconciled entry merged into the transfer (deleted): its existence changes.
        let mut pair = before.clone();
        let mut card = pair.transactions[0].clone();
        (card.id, card.account_id, card.amount, card.splits[0].amount, card.splits[0].category_id) =
            ("card-in".into(), "card".into(), 9_000, 9_000, None);
        pair.transactions.push(card);
        let mut merged = pair.clone();
        merged.transactions.retain(|t| t.id != "card-in");
        convert(&mut merged, Cleared::Reconciled);
        let impact = of(&pair, &merged).expect("Card's reconciled entry goes");
        assert!(impact.changes.iter().any(|c| c.transaction_id == "card-in" && c.after.is_none()));
        // The entry's own date moved with the conversion: asks for its Cash side.
        let mut moved = before.clone();
        convert(&mut moved, Cleared::Cleared);
        moved.transactions[0].date = "2026-11-03".into();
        let impact = of(&before, &moved).expect("the reconciled Cash posting changes");
        assert!(impact.changes.iter().all(|c| c.side == Side::Source));
    }
}

/// F05 where edits are saved: every way the store saves an edit asks before a protected
/// reconciled entry changes and, refused, changes nothing (Request 50).
#[cfg(test)]
mod saving {
    use super::tests::{cash, protect};
    use super::*;
    use crate::commands::Step;
    use crate::edit_review::{Approval, Needs, CONFIRM_RECONCILED, STALE_PREVIEW};
    use crate::patch::Collection;
    use crate::store::Store;
    use serde_json::json;

    /// The example budget saved with Cash protected, and a cleared coffee beside the reconciled 90.
    fn opened(dir: &std::path::Path) -> (Store, String) {
        let mut store = Store::open_budget(&dir.join("budget.sqlite3"), "b").unwrap();
        let token = store.status().unwrap().token;
        let mut budget = cash();
        protect(&mut budget, "cash");
        let mut coffee = budget.transactions[0].clone();
        coffee.id = "coffee".into();
        coffee.amount = -1_500;
        coffee.splits[0].amount = -1_500;
        coffee.status = Cleared::Cleared;
        budget.transactions.push(coffee);
        let token = store.save(&budget, &token).unwrap().token;
        (store, token)
    }
    fn groceries(cents: i64) -> Transaction {
        let mut row = cash().transactions[0].clone();
        row.amount = cents;
        row.splits[0].amount = cents;
        row
    }
    fn upsert(row: Transaction) -> Patch {
        Patch { transactions: Some(Collection { upsert: vec![row], delete: vec![], order: None }), ..Patch::default() }
    }
    fn save(row: Transaction) -> Vec<Step> {
        vec![Step::Command { method: "saveTransaction".into(), params: json!({ "transaction": row }) }]
    }
    fn amount(store: &mut Store) -> Option<i64> {
        store.saved().unwrap().0.transactions.iter().find(|t| t.id == "groceries").map(|t| t.amount)
    }
    fn key(review: crate::edit_review::Review) -> Option<Approval> {
        assert_eq!(review.approvals, vec![Needs::Reconciled]);
        Some(Approval { preview_key: review.preview_key })
    }
    /// Refused as needing approval, with the saved budget as it was.
    fn refused<T: std::fmt::Debug>(store: &mut Store, token: &str, result: Result<T, String>) {
        let error = result.unwrap_err();
        assert!(error.starts_with(CONFIRM_RECONCILED), "{error}");
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(amount(store), Some(-9_000));
    }

    #[test]
    fn approved_edits_reuse_the_reviewed_split_identities() {
        for linked in [false, true] {
            for (split, transfer) in [(false, false), (true, false), (true, true)] {
                let dir = tempfile::tempdir().unwrap();
                let (mut store, token) = opened(dir.path());
                if linked {
                    use crate::sync_storage::{Binding, RemoteIdentity};
                    let base = store.saved_light().unwrap().0.clone();
                    store.bind_sync(&Binding {
                        identity: RemoteIdentity { account_id:"a".into(), key_generation:"1".into(),
                            catalog_epoch:"epoch".into(), budget_id:"b".into(), incarnation:"one".into() },
                        acknowledged_local_revision:store.status().unwrap().revision,
                        remote_version:"1".into(), writers:Default::default(), base,
                    }).unwrap();
                }
                let mut row = groceries(-11_200);
                if split {
                    let mut second = row.splits[0].clone();
                    second.amount = -1_200;
                    row.splits[0].amount = -10_000;
                    if transfer {
                        second.category_id = None;
                        second.extra = serde_json::Map::from_iter([
                            ("transferAccountId".into(), json!("card")),
                            ("transferStatus".into(), json!("cleared")),
                        ]).into();
                    }
                    row.splits.push(second);
                }
                let steps = save(row);
                let review = store.preview_steps(&token, steps.clone(), None).unwrap();
                store.approved(key(review), |s| s.edit_steps(&token, steps, "2026-11", None, None)).unwrap();
                assert_eq!(amount(&mut store), Some(-11_200));
            }
        }
    }

    #[test]
    fn an_edit_asks_once_reviewed_and_never_for_another_change() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, token) = opened(dir.path());
        let result = store.edit_steps(&token, save(groceries(-11_200)), "2026-11", None, None);
        refused(&mut store, &token, result);

        let review = store.preview_steps(&token, save(groceries(-11_200)), None).unwrap();
        let impact = review.reconciled.clone().unwrap();
        let cash = &impact.accounts[0];
        assert_eq!((cash.balance_before, cash.balance_after), (19_500, 17_300));
        assert_eq!((impact.changes[0].before.as_ref().unwrap().amount, impact.changes[0].after.as_ref().unwrap().amount), (-9_000, -11_200));
        let approval = key(review);
        // Reviewed at 112, saved at 113: the review is stale.
        let other = store.approved(approval.clone(), |s| s.edit_steps(&token, save(groceries(-11_300)), "2026-11", None, None)).unwrap_err();
        assert!(other.starts_with(STALE_PREVIEW), "{other}");
        assert_eq!(amount(&mut store), Some(-9_000));
        let (edit, _) = store.approved(approval.clone(), |s| s.edit_steps(&token, save(groceries(-11_200)), "2026-11", None, None)).unwrap();
        assert_eq!(amount(&mut store), Some(-11_200));
        // Spent: the same key on the next revision is stale.
        let again = store.approved(approval, |s| s.edit_steps(&edit.status.token, save(groceries(-9_000)), "2026-11", None, None)).unwrap_err();
        assert!(again.starts_with(STALE_PREVIEW), "{again}");

        // Its label alone never asks.
        let mut labels = groceries(-11_200);
        labels.payee = "Corner market".into();
        labels.memo = "Weekly shop".into();
        store.edit_steps(&edit.status.token, save(labels), "2026-11", None, None).unwrap();
    }

    #[test]
    fn patch_steps_whole_saves_and_patches_ask_too() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, token) = opened(dir.path());
        // A patch step, as the window sends one.
        let step = || vec![Step::Patch { patch: upsert(groceries(-11_200)) }];
        let result = store.edit_steps(&token, step(), "2026-11", None, None);
        refused(&mut store, &token, result);
        let review = store.preview_steps(&token, step(), None).unwrap();
        let token = store.approved(key(review), |s| s.edit_steps(&token, step(), "2026-11", None, None)).unwrap().0.status.token;
        assert_eq!(amount(&mut store), Some(-11_200));

        // A whole budget.
        let mut whole = store.saved().unwrap().0;
        whole.transactions[0] = groceries(-9_000);
        let result = store.edit_whole(&token, whole.clone());
        refused_at(&mut store, &token, result, -11_200);
        let review = store.preview_budget(&token, whole.clone()).unwrap();
        let token = store.approved(key(review), |s| s.edit_whole(&token, whole)).unwrap().status.token;
        assert_eq!(amount(&mut store), Some(-9_000));

        // A patch, here a delete: 300 less only the coffee.
        let delete = Patch { transactions: Some(Collection { upsert: vec![], delete: vec!["groceries".into()], order: None }), ..Patch::default() };
        let result = store.edit_patch(&token, delete.clone());
        refused(&mut store, &token, result);
        let review = store.preview_patch(&token, delete.clone()).unwrap();
        assert_eq!(review.reconciled.as_ref().unwrap().accounts[0].balance_after, 28_500);
        let edit = store.approved(key(review), |s| s.edit_patch(&token, delete)).unwrap();
        assert_eq!(amount(&mut store), None);
        // Undo brings back a reconciled entry: that asks as well.
        let result = store.edit_patch(&edit.status.token, edit.inverse.clone());
        let error = result.unwrap_err();
        assert!(error.starts_with(CONFIRM_RECONCILED), "{error}");
        assert_eq!(amount(&mut store), None);
    }
    fn refused_at<T: std::fmt::Debug>(store: &mut Store, token: &str, result: Result<T, String>, cents: i64) {
        let error = result.unwrap_err();
        assert!(error.starts_with(CONFIRM_RECONCILED), "{error}");
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(amount(store), Some(cents));
    }

    #[test]
    fn status_changes_ask_only_for_reconciled_entries() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, token) = opened(dir.path());
        let month = chrono::Utc::now().format("%Y-%m").to_string();
        let status = |id: &str, value: &str| vec![Step::Command { method: "workflow".into(), params: json!({"action": {"type": "bulk", "ids": [id], "operation": "status", "value": value}}) }];
        // The cleared coffee takes the one-row path, which reviews it too: no reconciled entry, no ask.
        store.load_light().unwrap();
        let (edit, _) = store.edit_steps(&token, status("coffee", "uncleared"), &month, Some(&month), None).unwrap();
        let token = edit.status.token;
        // Bulk status leaves reconciled entries as they are, so nothing asks.
        let (edit, _) = store.edit_steps(&token, status("groceries", "cleared"), &month, Some(&month), None).unwrap();
        assert!(edit.patch.is_empty());
        // Unreconciling the 90 itself changes a reconciled posting.
        let mut cleared = groceries(-9_000);
        cleared.status = Cleared::Cleared;
        let result = store.edit_steps(&token, save(cleared.clone()), &month, Some(&month), None);
        refused(&mut store, &token, result);
        let review = store.preview_steps(&token, save(cleared.clone()), Some(&month)).unwrap();
        let impact = review.reconciled.clone().unwrap();
        assert_eq!(impact.changes[0].after.as_ref().unwrap().status, Cleared::Cleared);
        // The review binds its day: approved for one, it isn't for another.
        let elsewhere = store.approved(key(review.clone()), |s| s.edit_steps(&token, save(cleared.clone()), &month, None, None)).unwrap_err();
        assert!(elsewhere.starts_with(STALE_PREVIEW), "{elsewhere}");
        store.approved(key(review), |s| s.edit_steps(&token, save(cleared), &month, Some(&month), None)).unwrap();
        assert_eq!(store.saved().unwrap().0.transactions[0].status, Cleared::Cleared);
    }
}
