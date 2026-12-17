//! What an account is for, worked out once: its type, its navigation section, whether its money is
//! in the budget, whether it counts in net worth, whether it can pay a card or receive a card
//! payment, whether a purchase can start in it and whether it can have loan details. The stored
//! model stays as it is (17 types, three kinds, an archived flag and one account order); every
//! client shows these the same way and tests its own copy against `shared/fixtures/accounts.json`.
//!
//! Also here: the signed opening balance of a new account (`signed_opening`), creating an account
//! with its payment category (`create`), editing one with its payment category by id (`update`),
//! moving an account within its section (`move_within_section`), the account an ordinary purchase
//! starts in (`purchase_account`), paying a card (`card_payment`) and keeping an imported
//! account's type through a fresh start (`preserve_imported_types`).
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Map, Value};

use crate::budgets::new_id;
use crate::domain::{self, valid_date, valid_money, Account, AccountKind, Budget, Category, Cleared, Transaction};
use crate::setup::CARD_PAYMENTS;
use crate::t;

/// The 17 types the apps offer, by the key they keep in `accountType`, each with the kind it
/// makes an account (desktop/src/accounts.ts).
pub const TYPES: [(&str, AccountKind); 17] = [
    ("checking", AccountKind::Cash),
    ("savings", AccountKind::Cash),
    ("cash", AccountKind::Cash),
    ("creditCard", AccountKind::Credit),
    ("lineOfCredit", AccountKind::Credit),
    ("investment", AccountKind::Tracking),
    ("retirement", AccountKind::Tracking),
    ("property", AccountKind::Tracking),
    ("vehicle", AccountKind::Tracking),
    ("receivable", AccountKind::Tracking),
    ("otherAsset", AccountKind::Tracking),
    ("mortgage", AccountKind::Tracking),
    ("autoLoan", AccountKind::Tracking),
    ("studentLoan", AccountKind::Tracking),
    ("personalLoan", AccountKind::Tracking),
    ("medicalDebt", AccountKind::Tracking),
    ("otherDebt", AccountKind::Tracking),
];
const LIABILITIES: [&str; 8] = ["creditCard", "lineOfCredit", "mortgage", "autoLoan", "studentLoan", "personalLoan", "medicalDebt", "otherDebt"];

/// The type's own key, when it is one of the 17.
fn known(type_: &str) -> Option<&'static str> {
    TYPES.iter().find(|(key, _)| *key == type_).map(|(key, _)| *key)
}
/// The kind a type makes an account, for one of the 17.
pub fn kind_for_type(type_: &str) -> Option<AccountKind> {
    TYPES.iter().find(|(key, _)| *key == type_).map(|(_, kind)| *kind)
}
/// Money owed: cards, lines of credit and loans.
pub fn is_liability(type_: &str) -> bool {
    LIABILITIES.contains(&type_)
}
/// Debts tracked outside the budget (mortgages, loans): the types that can have loan details.
/// A card or a line of credit is a liability but never a loan, whatever its kind.
pub fn is_loan_type(type_: &str) -> bool {
    is_liability(type_) && kind_for_type(type_) == Some(AccountKind::Tracking)
}

/// The type an import gave the account (`source.type`, YNAB's account type), as one of the 17:
/// YNAB's `otherLiability` is Other debt.
pub fn imported_type(a: &Account) -> Option<&'static str> {
    let imported = a.extra.get("source")?.get("type")?.as_str()?;
    if imported == "otherLiability" { Some("otherDebt") } else { known(imported) }
}
/// The type chosen for the account, when it is one of the 17.
pub fn chosen_type(a: &Account) -> Option<&'static str> {
    a.extra.get("accountType").and_then(Value::as_str).and_then(known)
}
/// The account's type: the one chosen, else the imported one, else a guess from its kind (a
/// tracking account by the sign of `balance`, its balance now).
pub fn account_type(a: &Account, balance: i64) -> &'static str {
    chosen_type(a).or_else(|| imported_type(a)).unwrap_or(match a.kind {
        AccountKind::Credit => "creditCard",
        AccountKind::Cash => "checking",
        AccountKind::Tracking if balance < 0 => "otherDebt",
        AccountKind::Tracking => "otherAsset",
    })
}

/// Where an account is listed: Closed when archived, else by its stored kind.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    Cash,
    Credit,
    Tracking,
    Closed,
}
impl Section {
    /// The sections in the order every client lists them.
    pub const ORDER: [Section; 4] = [Section::Cash, Section::Credit, Section::Tracking, Section::Closed];
}
pub fn section(a: &Account) -> Section {
    match (a.archived, a.kind) {
        (true, _) => Section::Closed,
        (false, AccountKind::Cash) => Section::Cash,
        (false, AccountKind::Credit) => Section::Credit,
        (false, AccountKind::Tracking) => Section::Tracking,
    }
}

/// An open account whose money is in the budget: where an ordinary purchase can start.
pub fn purchase_eligible(a: &Account) -> bool {
    !a.archived && a.on_budget()
}
/// An account a card can be paid from: open, cash and in the budget.
pub fn payment_source(a: &Account) -> bool {
    purchase_eligible(a) && a.kind == AccountKind::Cash
}
/// A card the payment shortcut can pay: open, credit, in the budget and with its payment category.
pub fn card_destination(b: &Budget, a: &Account) -> bool {
    purchase_eligible(a) && a.kind == AccountKind::Credit
        && b.categories.iter().any(|c| c.payment_account() == Some(a.id.as_str()))
}
/// Whether the account has saved loan details (`loans`, one per account).
pub fn has_terms(b: &Budget, account: &str) -> bool {
    b.extra.get("loans").and_then(Value::as_array).is_some_and(|loans|
        loans.iter().any(|l| l.get("accountId").and_then(Value::as_str) == Some(account)))
}
/// Whether the account offers loan details: a tracked debt of a loan type, or any account with
/// details saved already (kept reachable to review them). An imported tracking card or line of
/// credit has none; a negative balance alone never makes a loan.
pub fn loan_capable(b: &Budget, a: &Account, balance: i64) -> bool {
    has_terms(b, &a.id) || (a.kind == AccountKind::Tracking && is_loan_type(account_type(a, balance)))
}

/// Every account's balance now: its opening balance and all its transactions, either side of a
/// transfer, dated ahead included (as the engine's account balances are).
pub fn balances(b: &Budget) -> Result<HashMap<String, i64>, String> {
    let mut sums: HashMap<&str, i128> = b.accounts.iter().map(|a| (a.id.as_str(), i128::from(a.opening_balance))).collect();
    for t in crate::ledger::transactions(b) {
        if let Some(n) = sums.get_mut(t.account_id.as_str()) { *n += i128::from(t.amount); }
        if let Some(n) = t.transfer_account_id.as_deref().and_then(|peer| sums.get_mut(peer)) { *n -= i128::from(t.amount); }
    }
    sums.into_iter().map(|(id, n)| i64::try_from(n).map(|n| (id.to_owned(), n))
        .map_err(|_| t!("Calculated budget totals exceed the safe numeric range."))).collect()
}

/// One account as the clients show and use it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub account_type: &'static str,
    pub kind: AccountKind,
    pub section: Section,
    pub archived: bool,
    pub on_budget: bool,
    pub in_net_worth: bool,
    pub payment_source: bool,
    pub card_destination: bool,
    pub purchase_eligible: bool,
    pub loan_capable: bool,
    pub balance: i64,
}
/// A navigation section, its accounts in their saved order and its total: the balances counted in
/// net worth (an account left out of net worth still shows, without adding to it).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SectionView {
    pub section: Section,
    pub total: i64,
    pub account_ids: Vec<String>,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// In the saved order.
    pub accounts: Vec<AccountView>,
    /// Cash, Credit, Tracking, Closed; one without accounts is left out.
    pub sections: Vec<SectionView>,
    /// The sections' totals together: net worth.
    pub included_total: i64,
    /// Where an unscoped ordinary purchase starts (`purchase_account`).
    pub purchase_default: Option<String>,
}

/// The accounts as every client lists and uses them (the `accountView` read).
pub fn view(b: &Budget) -> Result<View, String> {
    let balances = balances(b)?;
    let accounts: Vec<AccountView> = b.accounts.iter().map(|a| {
        let balance = balances.get(&a.id).copied().unwrap_or(a.opening_balance);
        AccountView {
            id: a.id.clone(),
            account_type: account_type(a, balance),
            kind: a.kind,
            section: section(a),
            archived: a.archived,
            on_budget: a.on_budget(),
            in_net_worth: a.in_net_worth(),
            payment_source: payment_source(a),
            card_destination: card_destination(b, a),
            purchase_eligible: purchase_eligible(a),
            loan_capable: loan_capable(b, a, balance),
            balance,
        }
    }).collect();
    let mut sections = vec![];
    let mut included: i128 = 0;
    for s in Section::ORDER {
        let rows: Vec<&AccountView> = accounts.iter().filter(|a| a.section == s).collect();
        if rows.is_empty() { continue; }
        let total: i128 = rows.iter().filter(|a| a.in_net_worth).map(|a| i128::from(a.balance)).sum();
        included += total;
        sections.push(SectionView {
            section: s,
            total: i64::try_from(total).map_err(|_| t!("Calculated budget totals exceed the safe numeric range."))?,
            account_ids: rows.iter().map(|a| a.id.clone()).collect(),
        });
    }
    Ok(View {
        accounts,
        sections,
        included_total: i64::try_from(included).map_err(|_| t!("Calculated budget totals exceed the safe numeric range."))?,
        purchase_default: purchase_account(b, &PurchaseContext::default()),
    })
}

/// What a new account's balance means.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BalanceMode {
    /// Money owed: stored below zero, whichever sign it was typed with.
    Owed,
    /// A positive balance (a card's credit): stored above zero.
    Positive,
    /// As typed, sign and all: an existing balance, an import or a caller that signs it itself.
    Signed,
}

/// A new account's opening balance in signed ledger units, from what was entered and what it
/// means. Converted once, here: an entered `-300` owed stays `-300`, never `+300`. Zero stays zero.
/// Without a mode, `legacy` decides: the setup walkthrough's old answers gave a card's debt as a
/// plain number (so it's negated), and anything else is taken as signed.
pub fn signed_opening(entered: i64, mode: Option<BalanceMode>, legacy_negates: bool) -> Result<i64, String> {
    let invalid = || t!("Account data is invalid or duplicated.");
    let value = match mode {
        Some(BalanceMode::Owed) => entered.checked_abs().and_then(i64::checked_neg).ok_or_else(invalid)?,
        Some(BalanceMode::Positive) => entered.checked_abs().ok_or_else(invalid)?,
        Some(BalanceMode::Signed) => entered,
        None if legacy_negates => entered.checked_neg().ok_or_else(invalid)?,
        None => entered,
    };
    if !valid_money(value) { return Err(invalid()); }
    Ok(value)
}

/// A new account, as the account forms send it (`accountCreate`).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAccount {
    pub id: String,
    pub name: String,
    pub account_type: String,
    /// What was entered, in cents. With `balanceMode` `owed` or `positive`, its size; with
    /// `signed` (or none), as signed.
    #[serde(default)]
    pub balance: i64,
    #[serde(default)]
    pub balance_mode: Option<BalanceMode>,
    #[serde(default)]
    pub note: Option<String>,
    /// Only a tracking account can be left out of net worth.
    #[serde(default)]
    pub net_worth: Option<bool>,
    #[serde(default)]
    pub credit_limit: Option<i64>,
    /// A card's payment category's id; a new one when left out.
    #[serde(default)]
    pub payment_category_id: Option<String>,
}

/// Adds an account and, for a credit account, its payment category named after it, as one change.
pub fn create(mut b: Budget, new: NewAccount) -> Result<Budget, String> {
    let kind = kind_for_type(&new.account_type).ok_or_else(|| t!("Choose an account type."))?;
    let name = new.name.trim();
    if name.is_empty() || b.accounts.iter().any(|a| a.id == new.id) {
        return Err(t!("Account data is invalid or duplicated."));
    }
    let opening = signed_opening(new.balance, new.balance_mode, false)?;
    let mut extra = Map::from_iter([
        ("accountType".to_owned(), json!(known(&new.account_type))),
        ("onBudget".to_owned(), json!(kind != AccountKind::Tracking)),
        ("netWorth".to_owned(), json!(kind != AccountKind::Tracking || new.net_worth.unwrap_or(true))),
    ]);
    if let Some(note) = new.note.filter(|n| !n.is_empty()) {
        extra.insert("note".into(), json!(note));
    }
    if kind == AccountKind::Credit {
        if let Some(limit) = new.credit_limit {
            if limit <= 0 || !valid_money(limit) { return Err(t!("Account data is invalid or duplicated.")); }
            extra.insert("creditLimit".into(), json!(limit));
        }
    }
    b.accounts.push(Account { extra, id: new.id.clone(), name: name.to_owned(), kind, opening_balance: opening, archived: false });
    if kind == AccountKind::Credit && !b.categories.iter().any(|c| c.payment_account() == Some(new.id.as_str())) {
        b.categories.push(Category {
            extra: Map::from_iter([("paymentAccountId".to_owned(), json!(new.id))]),
            id: new.payment_category_id.unwrap_or_else(new_id),
            name: name.to_owned(),
            group: CARD_PAYMENTS.to_owned(),
            target: 0,
        });
    }
    domain::validate(&b)?;
    Ok(b)
}

/// A field given as `null` is `Some(None)`; one left out stays `None`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// An edit to an account, as the account forms, the close and reopen actions and a type change
/// send it (`accountUpdate`). Fields left out stay as they are, and so does everything the edit
/// doesn't name: its kind, whether it's in the budget, and keys other apps keep.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountUpdate {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    /// Another type of the same kind.
    #[serde(default)]
    pub account_type: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub net_worth: Option<bool>,
    /// Closed (true) or reopened (false).
    #[serde(default)]
    pub archived: Option<bool>,
    /// A signed balance edit, kept as given.
    #[serde(default)]
    pub opening_balance: Option<i64>,
    /// A card's limit; `null` takes it away.
    #[serde(default, deserialize_with = "present")]
    pub credit_limit: Option<Option<i64>>,
}

/// What an account edit touches beyond the account, for the review before it's saved. Brief 05
/// adds what it does to a loan's plan and schedules (`lifecycle_impact`).
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Impact {
    /// The card's payment category, renamed with it: its id and the name it gets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_category: Option<(String, String)>,
    /// A payment category made for a card that had none.
    pub payment_category_added: bool,
    /// Whether loan details are offered before and after (a tracking type change rechecks it).
    pub loan_capable_before: bool,
    pub loan_capable_after: bool,
    /// The account has saved loan details: kept as they are.
    pub loan_terms: bool,
    /// Schedules that move money in or out of the account. An ordinary one is not paused or
    /// resumed by this edit; a loan plan's linked one is, as `loans` says.
    pub schedules: Vec<String>,
    /// The loan plans the account is the loan or the payment source of, and what closing or
    /// reopening it does to each (brief 05, `loan_writes::account_effects`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loans: Vec<crate::loan_writes::LoanEffect>,
}

/// The account and its payment category as `update` leaves them, and what else that touches.
/// Applies nothing.
pub fn update_impact(b: &Budget, change: &AccountUpdate) -> Result<Impact, String> {
    let after = update(b.clone(), change.clone())?;
    let balances = balances(b)?;
    let before_account = b.accounts.iter().find(|a| a.id == change.id).ok_or_else(|| t!("Account not found."))?;
    let after_account = after.accounts.iter().find(|a| a.id == change.id).ok_or_else(|| t!("Account not found."))?;
    let balance = balances.get(&change.id).copied().unwrap_or(before_account.opening_balance);
    let renamed = after.categories.iter().find(|c| c.payment_account() == Some(change.id.as_str()))
        .filter(|c| b.categories.iter().any(|old| old.id == c.id && old.name != c.name))
        .map(|c| (c.id.clone(), c.name.clone()));
    let added = after.categories.len() > b.categories.len();
    Ok(Impact {
        payment_category: renamed,
        payment_category_added: added,
        loan_capable_before: loan_capable(b, before_account, balance),
        loan_capable_after: loan_capable(&after, after_account, balance + after_account.opening_balance - before_account.opening_balance),
        loan_terms: has_terms(b, &change.id),
        schedules: lifecycle_impact(b, &change.id)?,
        loans: crate::loan_writes::account_effects(b, &change.id, before_account.archived, after_account.archived),
    })
}

/// The hook brief 05 completes for an account's close, reopen, type change or source removal:
/// today, the schedules that move money in or out of the account, which the edit leaves alone
/// (a manual pause stays a pause on reopening).
pub fn lifecycle_impact(b: &Budget, account: &str) -> Result<Vec<String>, String> {
    Ok(crate::schedules::read(b)?.into_iter().filter(|s| {
        let t = &s.transaction;
        t.account_id == account || t.transfer_account_id.as_deref() == Some(account)
            || t.splits.iter().any(|split| crate::ledger::transfer(split) == Some(account))
    }).map(|s| s.id).collect())
}

/// Edits an account in one change: a new name renames its payment category too (found by
/// `paymentAccountId`, never by name), a cleared limit is taken away, and a type stays within the
/// account's kind. Its kind, whether it's in the budget and keys this doesn't name stay.
pub fn update(b: Budget, change: AccountUpdate) -> Result<Budget, String> {
    // A type moving into or out of the invested set changes which transfers can carry a child:
    // drop the ones that no longer hold, on the desktop as on the phones (plan 3.6).
    let touched = crate::subcategories::Touched::all();
    let before = crate::subcategories::Before::capture(&b, &touched);
    let mut b = update_account(b, change)?;
    crate::subcategories::settle(&before, &mut b, &touched)?;
    domain::validate(&b)?;
    Ok(b)
}

fn update_account(mut b: Budget, change: AccountUpdate) -> Result<Budget, String> {
    let index = b.accounts.iter().position(|a| a.id == change.id).ok_or_else(|| t!("Account not found."))?;
    let account = &mut b.accounts[index];
    let old_name = account.name.clone();
    let was_closed = account.archived;
    if let Some(name) = &change.name {
        let name = name.trim();
        if name.is_empty() { return Err(t!("Account data is invalid or duplicated.")); }
        account.name = name.to_owned();
    }
    if let Some(type_) = &change.account_type {
        // The type it has already (a tracked card's imported one included) can be sent back as it is.
        let unchanged = account.extra.get("accountType").and_then(Value::as_str) == Some(type_.as_str());
        if !unchanged {
            let kind = kind_for_type(type_).ok_or_else(|| t!("Choose an account type."))?;
            if kind != account.kind {
                return Err(t!("Create a new account to change how {name} affects your budget.", name = old_name));
            }
            account.extra.insert("accountType".into(), json!(type_));
        }
    }
    if let Some(note) = change.note {
        account.extra.insert("note".into(), json!(note));
    }
    if let Some(counted) = change.net_worth {
        // Only a tracking account can be left out of net worth.
        account.extra.insert("netWorth".into(), json!(account.kind != AccountKind::Tracking || counted));
    }
    if let Some(archived) = change.archived {
        account.archived = archived;
    }
    if let Some(opening) = change.opening_balance {
        if !valid_money(opening) { return Err(t!("Account data is invalid or duplicated.")); }
        account.opening_balance = opening;
    }
    if let Some(limit) = change.credit_limit {
        match limit {
            _ if account.kind != AccountKind::Credit => {}
            None => { account.extra.remove("creditLimit"); }
            Some(limit) if limit > 0 && valid_money(limit) => { account.extra.insert("creditLimit".into(), json!(limit)); }
            Some(_) => return Err(t!("Account data is invalid or duplicated.")),
        }
    }
    let (id, name, card) = (account.id.clone(), account.name.clone(), account.kind == AccountKind::Credit && account.on_budget());
    match b.categories.iter_mut().find(|c| c.payment_account() == Some(id.as_str())) {
        // Only a new name is passed on: an edit that leaves the name alone leaves the category's.
        Some(payment) if name != old_name => payment.name = name,
        Some(_) => {}
        None if card => b.categories.push(Category {
            extra: Map::from_iter([("paymentAccountId".to_owned(), json!(id))]),
            id: new_id(),
            name,
            group: CARD_PAYMENTS.to_owned(),
            target: 0,
        }),
        None => {}
    }
    // Closing pauses a loan plan's linked schedule; reopening leaves it paused for review.
    crate::loan_writes::apply_account_effects(&mut b, &id, was_closed)?;
    domain::validate(&b)?;
    Ok(b)
}

/// The account order with `id` moved next to `neighbour` (after it when `after`), changing only
/// the places its section's accounts hold: every other account keeps its place in the one saved
/// order. None when the move isn't one: another section, an unknown account, itself, or (with
/// `expected`) a section whose order has changed since the move began.
pub fn move_within_section(accounts: &[Account], id: &str, neighbour: &str, after: bool, expected: Option<&[String]>) -> Option<Vec<String>> {
    if id == neighbour { return None; }
    let moving = accounts.iter().find(|a| a.id == id)?;
    let next_to = accounts.iter().find(|a| a.id == neighbour)?;
    let home = section(moving);
    if section(next_to) != home { return None; }
    let slots: Vec<usize> = accounts.iter().enumerate().filter(|(_, a)| section(a) == home).map(|(i, _)| i).collect();
    let current: Vec<&str> = slots.iter().map(|&i| accounts[i].id.as_str()).collect();
    if expected.is_some_and(|shown| !shown.iter().map(String::as_str).eq(current.iter().copied())) { return None; }
    let mut order: Vec<&str> = current.iter().copied().filter(|a| *a != id).collect();
    let at = order.iter().position(|a| *a == neighbour)? + usize::from(after);
    order.insert(at, id);
    if order == current { return None; }
    let mut ids: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
    for (slot, account) in slots.into_iter().zip(order) { ids[slot] = account.to_owned(); }
    Some(ids)
}

/// What a new transaction already says about its account, strongest first.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseContext {
    /// The account of the transaction being edited: kept whatever it is.
    #[serde(default)]
    pub existing: Option<String>,
    /// A restored draft's account.
    #[serde(default)]
    pub draft: Option<String>,
    /// An explicit register, widget, import or payment the form was opened for.
    #[serde(default)]
    pub scope: Option<String>,
    /// The account the last transaction of a Save & add another run used.
    #[serde(default)]
    pub previous: Option<String>,
}

/// The account an ordinary purchase starts in (B05): the record's own, then a valid draft's, then
/// an explicit scope's, then the one Save & add another just used; with none of those, the first
/// open budget account in the order the sections show them, Cash then Credit, each in its saved
/// order. None when no account qualifies: the person chooses or adds one. Tracking, closed and
/// off-budget accounts are never chosen silently.
pub fn purchase_account(b: &Budget, context: &PurchaseContext) -> Option<String> {
    let open = |id: &Option<String>| id.as_ref().filter(|id| b.accounts.iter().any(|a| &a.id == *id && !a.archived)).cloned();
    if let Some(existing) = context.existing.as_ref().filter(|id| b.accounts.iter().any(|a| &a.id == *id)) {
        return Some(existing.clone());
    }
    open(&context.draft).or_else(|| open(&context.scope)).or_else(|| open(&context.previous)).or_else(|| {
        [AccountKind::Cash, AccountKind::Credit].into_iter()
            .find_map(|kind| b.accounts.iter().find(|a| a.kind == kind && purchase_eligible(a)))
            .map(|a| a.id.clone())
    })
}

/// Keeps an imported account's type when a fresh start leaves its source data behind: a valid
/// type chosen already stays; otherwise the one the source record names (`source.type`, by the
/// accounts.ts mapping). Read from the source budget's full records, so the new budget's
/// capitalized balances can't change it. An account with no type evidence is left as it is: a
/// negative balance alone never makes it a debt, and no loan details are made.
pub fn preserve_imported_types(next: &mut Budget, source: &Budget) {
    let sources: HashMap<&str, &Account> = source.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    for a in &mut next.accounts {
        if chosen_type(a).is_some() { continue; }
        let original = sources.get(a.id.as_str()).copied();
        let found = original.and_then(chosen_type).or_else(|| original.and_then(imported_type)).or_else(|| imported_type(a));
        if let Some(type_) = found {
            a.extra.insert("accountType".into(), json!(type_));
        }
    }
}

/// Paying a card from a budget account (`cardPayment`): a transfer of `amount` from `from_id` to
/// `card_id` on `date`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPayment {
    /// The transfer's id, kept by the form so a retry saves one payment.
    pub id: String,
    pub card_id: String,
    pub from_id: String,
    /// What's paid, above zero.
    pub amount: i64,
    pub date: String,
    #[serde(default)]
    pub memo: String,
    /// The paying side's cleared status, as the form sets it (uncleared when left out). The card's
    /// side starts uncleared.
    #[serde(default)]
    pub status: Option<Cleared>,
    /// As `saveTransaction`'s: a payment dated after it waits as a scheduled transaction.
    #[serde(default)]
    pub through: Option<String>,
    /// The preview's `revision`: refused when the card, the account paid from or the payment
    /// category changed since.
    #[serde(default)]
    pub revision: Option<String>,
}

/// What the payment form offers for a card (`cardPaymentPreview`).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CardPaymentPreview {
    pub card_id: String,
    /// Whether the card can be paid here: open, in the budget and with its payment category.
    pub card_eligible: bool,
    /// The accounts it can be paid from, in the order Cash lists them.
    pub sources: Vec<String>,
    /// The one the form starts on: the one that paid the card last, else checking, then anything
    /// but savings, then the one with the most in it.
    pub default_source: Option<String>,
    /// What the card owes, and what its payment category has this month; neither below zero.
    pub owed: i64,
    pub aside: Option<i64>,
    /// Pass back to bind the payment to what was shown: the card, its payment category and the
    /// account paid from (`from` when given, else the one the form starts on).
    pub revision: String,
}

/// The card payment's eligible sources and figures. `month` is the month whose payment category
/// money is shown (this month when left out).
pub fn card_payment_preview(b: &Budget, card_id: &str, from: Option<&str>, month: Option<&str>) -> Result<CardPaymentPreview, String> {
    let card = b.accounts.iter().find(|a| a.id == card_id).ok_or_else(|| t!("Account not found."))?;
    let card_eligible = card_destination(b, card);
    let balances = balances(b)?;
    let sources: Vec<&Account> = if card_eligible { b.accounts.iter().filter(|a| payment_source(a) && a.id != card_id).collect() } else { vec![] };
    let category = b.categories.iter().find(|c| c.payment_account() == Some(card_id));
    let aside = match category {
        Some(c) => {
            let month = month.map(str::to_owned).unwrap_or_else(crate::engine::current_month);
            let summary = crate::engine::calculate(b, &month)?;
            Some(summary.categories.iter().find(|s| s.id == c.id).map_or(0, |s| s.available.max(0)))
        }
        None => None,
    };
    let balance_of = |a: &Account| balances.get(&a.id).copied().unwrap_or(a.opening_balance);
    let ids: HashSet<&str> = sources.iter().map(|a| a.id.as_str()).collect();
    let last = b.transactions.iter()
        .filter(|t| t.transfer_account_id.as_deref() == Some(card_id) && t.amount < 0 && ids.contains(t.account_id.as_str()))
        .max_by(|x, y| x.date.cmp(&y.date)).map(|t| t.account_id.clone());
    let rank = |a: &Account| match a.extra.get("accountType").and_then(Value::as_str) {
        Some("checking") => 0,
        Some("savings") => 2,
        _ if a.name.to_lowercase().contains("saving") => 2,
        _ => 1,
    };
    let usual = sources.iter().enumerate()
        .min_by_key(|(i, a)| (rank(a), -balance_of(a), *i)).map(|(_, a)| a.id.clone());
    let default_source = last.or(usual);
    Ok(CardPaymentPreview {
        card_id: card_id.to_owned(),
        card_eligible,
        revision: payment_revision(b, card_id, from.or(default_source.as_deref()).unwrap_or("")),
        default_source,
        owed: (-balance_of(card)).max(0),
        aside,
        sources: sources.iter().map(|a| a.id.clone()).collect(),
    })
}

/// A fingerprint of what a card payment depends on: the card, the account paid from and the card's
/// payment category, as saved.
pub fn payment_revision(b: &Budget, card_id: &str, from: &str) -> String {
    let account = |id: &str| b.accounts.iter().find(|a| a.id == id).map(|a| serde_json::to_string(a).unwrap_or_default()).unwrap_or_default();
    let category = b.categories.iter().find(|c| c.payment_account() == Some(card_id))
        .map(|c| serde_json::to_string(c).unwrap_or_default()).unwrap_or_default();
    // FNV-1a: small, stable across platforms and runs.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in [account(card_id), account(from), category].join("\u{1f}").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Records a card payment: one transfer from an open budget cash account to an open budget card
/// with its payment category. As a transfer between two budget accounts it has no category line,
/// so it isn't spending or income: it uses up what the payment category holds and lowers what the
/// card owes. An account that doesn't qualify is refused, never swapped for another.
pub fn card_payment(b: Budget, payment: CardPayment) -> Result<Budget, String> {
    if !valid_date(&payment.date) { return Err(t!("Invalid date")); }
    if payment.amount <= 0 || !valid_money(payment.amount) { return Err(t!("Enter a positive amount.")); }
    let card = b.accounts.iter().find(|a| a.id == payment.card_id).ok_or_else(|| t!("Account not found."))?;
    if !card_destination(&b, card) {
        return Err(t!("{card} can't take a card payment here: it needs to be an open credit card in your budget, with its payment category.", card = card.name));
    }
    let from = b.accounts.iter().find(|a| a.id == payment.from_id).ok_or_else(|| t!("Account not found."))?;
    if !payment_source(from) || from.id == card.id {
        return Err(t!("Pay {card} from an open cash account in your budget. {account} isn't one.", card = card.name, account = from.name));
    }
    if payment.revision.as_deref().is_some_and(|r| r != payment_revision(&b, &payment.card_id, &payment.from_id)) {
        return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit."));
    }
    // A retry of a payment that already waits as a scheduled one: saved once.
    if crate::schedules::read(&b)?.iter().any(|s| s.transaction.id == payment.id) {
        return Ok(b);
    }
    let transaction = Transaction {
        extra: Map::from_iter([
            ("approved".to_owned(), json!(true)),
            ("transferSource".to_owned(), json!({"memo": payment.memo})),
        ]).into(),
        id: payment.id,
        date: payment.date,
        account_id: payment.from_id,
        payee: String::new(),
        memo: payment.memo,
        amount: -payment.amount,
        status: payment.status.unwrap_or(Cleared::Uncleared),
        splits: vec![],
        transfer_account_id: Some(payment.card_id),
        transfer_status: Some(Cleared::Uncleared),
    };
    let mut b = crate::workflows::upsert_transaction(b, transaction)?;
    if let Some(through) = payment.through {
        crate::schedules::schedule_future(&mut b, &through)?;
    }
    domain::validate(&b)?;
    Ok(b)
}

#[cfg(test)]
mod tests;
