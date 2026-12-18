//! A proposal is a change the assistant prepared on a copy of the budget, waiting for the user.
//! It keeps the change itself (so it can run again on the budget as it is when applied) and the
//! patch it made when proposed. Applying runs the change again: if the patch is the same, it is
//! applied; if the budget moved underneath it, the card is refreshed for another look instead.
use super::attachments::{Expected, ImportRow};
use super::tools::Names;
use super::workbook::WorkbookDoc;
use super::{money, new_id};
use crate::domain::*;
use crate::i18n::{comma, list_separator};
use crate::patch::Patch;
use crate::{bank_import, engine, investments, ledger, loans, t, workflows};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    /// None is Ready to Assign.
    pub from: Option<String>,
    pub to: Option<String>,
    pub amount: i64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub id: String,
    /// The signed total, from the transaction's recorded account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// The total when proposed: an amount changed meanwhile must not be overwritten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_amount: Option<i64>,
    /// Some(None) sets Ready to Assign.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payee: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleared: Option<bool>,
    #[serde(default)]
    pub approve: bool,
    /// Some(None) removes the flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<Option<String>>,
    #[serde(default)]
    pub unsure: bool,
    /// Another day, YYYY-MM-DD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Another account for it to be in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Its parts in place of the ones it has, as (category, amount, memo). They add up to its
    /// amount (the new one, when that changes too).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub splits: Option<Vec<(Option<String>, i64, String)>>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewTransaction {
    /// Chosen once, so applying later makes the same records the card showed.
    pub id: String,
    pub date: String,
    pub payee: String,
    pub memo: String,
    pub amount: i64,
    pub cleared: bool,
    /// (category, amount, memo); a None category is Ready to Assign.
    pub splits: Vec<(Option<String>, i64, String)>,
    /// The other account, when it's a transfer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<String>,
}

/// One change to the categories or their groups.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum CategoryOp {
    /// `id` is chosen when it's proposed, so a target in the same proposal can name it.
    Add { id: String, name: String, group: String },
    Rename { id: String, name: String },
    Move { id: String, group: String },
    Hide { id: String, hidden: bool },
    RenameGroup { from: String, to: String },
    /// A target: "setAside" or "refill" each month, a "balance" to keep, or a balance "byDate"
    /// (`by`). No `amount` removes it. `since` is the month it's set in, YYYY-MM.
    Target { id: String, amount: Option<i64>, kind: String, by: Option<String>, since: String },
    /// Deleted: its transactions, assigned money, schedules and rules go to `replacement`, or to
    /// Ready to Assign with none.
    Delete { id: String, replacement: Option<String> },
}

/// One change to the scheduled transactions.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ScheduleOp {
    /// A new schedule, whole, as the budget keeps them.
    Add { schedule: Value },
    #[serde(rename_all = "camelCase")]
    Change {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        amount: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        payee: Option<String>,
        /// Some(None) is Ready to Assign.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        category: Option<Option<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frequency: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_date: Option<String>,
    },
    Pause { id: String, paused: bool },
    /// Enters the one that's due next as a transaction.
    Enter { id: String },
    /// Passes over the one that's due next.
    Skip { id: String },
    /// Deleted: what it already entered stays.
    Delete { id: String },
}

/// One change to the accounts.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum AccountOp {
    /// A new account. Its id, and its payment category's when it's a card, are chosen when it's
    /// proposed, so applying later makes the records the card showed.
    #[serde(rename_all = "camelCase")]
    Add {
        id: String,
        payment_category: String,
        name: String,
        account_type: String,
        /// Its balance before any transaction, negative when owed.
        opening_balance: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credit_limit: Option<i64>,
        #[serde(default)]
        note: String,
    },
    Rename { id: String, name: String },
    /// Another type of the same kind: a checking account can become savings, never a card.
    #[serde(rename_all = "camelCase")]
    Type { id: String, account_type: String },
    Close { id: String, closed: bool },
    /// A card's credit limit; none removes it.
    Limit { id: String, limit: Option<i64> },
    /// The balance it started with.
    Opening { id: String, amount: i64 },
}

/// The account types the apps offer, each with the kind it makes an account (`accounts.ts`).
pub const ACCOUNT_TYPES: [(&str, AccountKind); 17] = [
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
/// The kind an account of this type is; none for a type the apps don't have.
pub fn kind_of(account_type: &str) -> Option<AccountKind> {
    ACCOUNT_TYPES.iter().find(|(key, _)| *key == account_type).map(|(_, kind)| *kind)
}
/// An account type as a card names it, in a card's small words.
pub fn type_label(account_type: &str) -> String {
    match account_type {
        "checking" => t!("checking account"),
        "savings" => t!("savings account"),
        "cash" => t!("cash account"),
        "creditCard" => t!("credit card"),
        "lineOfCredit" => t!("line of credit"),
        "investment" => t!("investment account"),
        "retirement" => t!("retirement account"),
        "property" => t!("property"),
        "vehicle" => t!("vehicle"),
        "receivable" => t!("money owed to you"),
        "otherAsset" => t!("other asset"),
        "mortgage" => t!("mortgage"),
        "autoLoan" => t!("auto loan"),
        "studentLoan" => t!("student loan"),
        "personalLoan" => t!("personal loan"),
        "medicalDebt" => t!("medical debt"),
        "otherDebt" => t!("other debt"),
        other => other.to_owned(),
    }
}
fn account_mut<'a>(b: &'a mut Budget, id: &str) -> Result<&'a mut Account, String> {
    b.accounts.iter_mut().find(|a| a.id == id).ok_or_else(|| t!("An account in this proposal is gone."))
}

/// How often a schedule repeats, as a card says it.
pub fn frequency_label(frequency: &str) -> String {
    match frequency {
        "never" => t!("once"),
        "daily" => t!("every day"),
        "weekly" => t!("every week"),
        "everyOtherWeek" => t!("every other week"),
        "twiceAMonth" => t!("twice a month"),
        "every4Weeks" => t!("every 4 weeks"),
        "monthly" => t!("every month"),
        "everyOtherMonth" => t!("every other month"),
        "every3Months" => t!("every 3 months"),
        "every4Months" => t!("every 4 months"),
        "twiceAYear" => t!("twice a year"),
        "yearly" => t!("every year"),
        "everyOtherYear" => t!("every other year"),
        other => other.to_owned(),
    }
}
pub const FREQUENCIES: [&str; 13] = [
    "never", "daily", "weekly", "everyOtherWeek", "twiceAMonth", "every4Weeks", "monthly", "everyOtherMonth", "every3Months", "every4Months", "twiceAYear", "yearly",
    "everyOtherYear",
];
/// A target's kind, as a card says it.
fn target_label(kind: &str) -> String {
    match kind {
        "refill" => t!("refill up to, each month"),
        "balance" => t!("a balance to keep"),
        "byDate" => t!("a balance by a date"),
        _ => t!("set aside each month"),
    }
}
pub const TARGETS: [&str; 4] = ["setAside", "refill", "balance", "byDate"];

/// A transfer between two accounts on the same side of the budget (both in it, or both
/// tracking) moves nothing in or out of the budget. It has no category and no parts, as the
/// app's own transfers don't; with a part, the register would read it as money out of Unassigned.
fn plain_transfer(b: &Budget, account: &str, other: &str) -> bool {
    let on = |id: &str| b.accounts.iter().find(|a| a.id == id).is_some_and(|a| a.on_budget());
    on(account) == on(other)
}
fn schedule_mut<'a>(b: &'a mut Budget, id: &str) -> Result<&'a mut Value, String> {
    b.extra
        .get_mut("schedules")
        .and_then(Value::as_array_mut)
        .and_then(|list| list.iter_mut().find(|s| s["id"] == id))
        .ok_or_else(|| t!("A schedule in this proposal was deleted."))
}
fn category_mut<'a>(b: &'a mut Budget, id: &str) -> Result<&'a mut Category, String> {
    b.categories.iter_mut().find(|c| c.id == id).ok_or_else(|| t!("A category in this proposal was deleted."))
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rename {
    pub from: String,
    pub to: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    #[serde(rename = "match")]
    pub matching: String,
    pub payee: String,
    pub category: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Change {
    Moves { month: String, moves: Vec<Move> },
    AutoAssign { month: String, method: String, categories: Vec<String> },
    Edits { edits: Vec<Edit>, rules: Vec<Rule> },
    #[serde(rename_all = "camelCase")]
    Add { account: String, transactions: Vec<NewTransaction>, from_file: bool },
    /// Payees renamed or merged, rules added, and rules removed by id (`removed`).
    Payees {
        renames: Vec<Rename>,
        rules: Vec<Rule>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        removed: Vec<String>,
    },
    /// Accounts: added, renamed, retyped, closed or opened again, and a card's limit.
    Accounts { ops: Vec<AccountOp> },
    /// Notes the assistant keeps for the budget (`notes`): ones to keep and ones to forget.
    Notes { add: Vec<String>, remove: Vec<String> },
    /// Categories and their groups: added, renamed, moved, hidden, and their targets.
    Categories { ops: Vec<CategoryOp> },
    /// Scheduled transactions: added, changed, paused, entered or skipped.
    Schedules { ops: Vec<ScheduleOp> },
    /// Transactions the user asked to delete.
    Delete { ids: Vec<String> },
    /// Money moved into or out of an investment account, as its broker listed it
    /// (`investments::pending`), brought into the budget.
    Deposits { account: String, picks: Vec<Pick> },
    /// What an investment account holds on a day, read from a file the user gave or told in
    /// words (`investments::record`).
    Holdings { account: String, snapshot: investments::Snapshot },
}

/// What to do with one row of an investment account's review.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    /// The row's id.
    pub row: String,
    /// The transaction already in the budget that is this money, by its id among the row's
    /// choices: it's matched, or joined to the account as a transfer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matching: Option<String>,
    /// The account the money came from or went to, for a row added as a transfer with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}
/// An investment account's review rows that are still to bring in, as the budget has them now.
fn waiting(b: &Budget, account: &str) -> Result<Vec<bank_import::Row>, String> {
    Ok(bank_import::review_near(b, account, investments::pending(b, account))?.into_iter().filter(|r| !r.duplicate).collect())
}

/// Where the notes the assistant keeps are, in the budget's extras: a list of sentences.
const NOTES: &str = "assistantNotes";
/// A note is a sentence; a budget keeps up to this many.
pub const NOTE_LENGTH: usize = 200;
pub const NOTE_COUNT: usize = 30;

/// The notes the user asked the assistant to keep for this budget, in the order they were kept.
pub fn notes(b: &Budget) -> Vec<String> {
    b.extra.get(NOTES).and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default()
}
fn keep_notes(b: &mut Budget, notes: Vec<String>) -> Result<(), String> {
    if notes.len() > NOTE_COUNT {
        return Err(t!("The assistant keeps up to {limit} notes. Remove one first.", limit = NOTE_COUNT));
    }
    if notes.is_empty() {
        b.extra.remove(NOTES);
    } else {
        b.extra.insert(NOTES.into(), json!(notes));
    }
    Ok(())
}
/// The change that makes the budget's notes exactly `wanted`: what the assistant's settings save.
pub fn notes_patch(current: &Budget, wanted: Vec<String>) -> Result<Patch, String> {
    let mut clean: Vec<String> = vec![];
    for note in wanted {
        let note: String = note.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NOTE_LENGTH).collect();
        if !note.is_empty() && !clean.contains(&note) {
            clean.push(note);
        }
    }
    let mut after = current.clone();
    keep_notes(&mut after, clean)?;
    Ok(Patch::diff(current, &after))
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    #[default]
    Proposed,
    Applied,
    /// Set aside by the user. A report, spreadsheet or converted file is removed the same way.
    Discarded,
    Undone,
    /// The budget changed and the change can't be made any more.
    Failed,
    /// The assistant made a newer proposal in its place (`replaced_by`).
    Replaced,
}

/// A converted statement, ready for the import review.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportFile {
    pub account: String,
    pub source: String,
    pub rows: Vec<ImportRow>,
}
impl ImportFile {
    /// The CSV the bank import reads: ISO dates and one signed amount column.
    pub fn csv(&self) -> Result<String, String> {
        let mut w = csv::Writer::from_writer(vec![]);
        // Preserve old files exactly when there are no explicit transfers.
        let transfers = self.rows.iter().any(|r| r.transfer_account_id.is_some());
        let mut headers = vec!["Date", "Payee", "Memo", "Amount"];
        if transfers { headers.push("TransferAccountId"); }
        w.write_record(headers).map_err(|e| e.to_string())?;
        for r in &self.rows {
            let amount = money(r.amount);
            let mut cells = vec![r.date.as_str(), r.payee.as_str(), r.memo.as_str(), amount.as_str()];
            if transfers { cells.push(r.transfer_account_id.as_deref().unwrap_or_default()); }
            w.write_record(cells).map_err(|e| e.to_string())?;
        }
        String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// A signed amount: the change for budget moves, the transaction amount otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// "warn" for a badge the user should look at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default)]
    pub indent: bool,
    /// The part of the change the row shows, for the user to leave out or change (see `Revision`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Left out: shown, not applied.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
    /// Given another category or amount by the user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// What the user can change on the row before applying.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<RowEdit>,
}

/// What can be changed on a card's row: the category it gives (`category_id`, None being Ready
/// to Assign), and its amount (the row's `amount`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RowEdit {
    #[serde(default)]
    pub category: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(default)]
    pub amount: bool,
}

/// The user's choices on a card: rows left out and rows given another category or amount, by key.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    #[serde(default)]
    pub skip: Vec<String>,
    #[serde(default)]
    pub set: Vec<RowSet>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RowSet {
    pub key: String,
    /// The category to give: Some(None) is Ready to Assign.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub category: Option<Option<String>>,
    /// The amount, signed as the row shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
}
/// A field that's there, even as null, is Some.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Ok(Some(Option::deserialize(d)?))
}
impl Revision {
    pub fn is_empty(&self) -> bool {
        self.skip.is_empty() && self.set.is_empty()
    }
    fn skips(&self, key: &str) -> bool {
        self.skip.iter().any(|k| k == key)
    }
    fn get(&self, key: &str) -> Option<&RowSet> {
        self.set.iter().find(|s| s.key == key)
    }
}

/// A card the user changed: the assistant's own version, and what the user chose on it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub original: Original,
    pub revision: Revision,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Original {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixes: Option<crate::bank_statement::Fixes>,
    pub card: Card,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Highlight {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub transactions: Vec<String>,
    /// A page of the app to open, by the key the apps tell the assistant where they are with
    /// (`prompt::PAGES`): what a `show` card leads to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// The account whose register to open, or whose row to mark on Accounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub kicker: String,
    pub rows: Vec<Row>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<Row>,
    #[serde(default)]
    pub stats: Vec<Stat>,
    /// A check that passed (true) or failed (false), with what it compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<(bool, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Rows left off the card.
    #[serde(default)]
    pub more: usize,
    #[serde(default)]
    pub highlight: Highlight,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub title: String,
    /// "budget", "transactions", "payees", "accounts", "categories", "schedules", "notes",
    /// "delete", "import", "report", "spreadsheet", "figures", "question", "show", "fix" or
    /// "bankTexts".
    pub kind: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportDoc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workbook: Option<WorkbookDoc>,
    /// Fixes for a bank file being imported: the import applies them, not the budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixes: Option<crate::bank_statement::Fixes>,
    /// The spreadsheet file last saved from this card, reused by Open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
    /// The patch the change made when proposed, without timestamps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<Value>,
    pub card: Card,
    /// What the model is told about the card.
    pub summary: Value,
    /// Why it couldn't be applied, when it can't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// What the user left out or changed on the card, when they did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    /// For a `bankTexts` card, what the phone does when it's applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_texts: Option<Value>,
    /// When it was applied, for the card to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_at: Option<String>,
    /// Made again on a budget that had changed since it was proposed: the card says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub updated: bool,
    /// The earlier proposal this one corrects, as the assistant named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    /// The newer proposal made in this one's place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
}

impl Proposal {
    /// A report, a spreadsheet or a converted file: something the assistant made, to open and
    /// save, not a change to apply.
    pub fn made(&self) -> bool {
        matches!(self.kind.as_str(), "report" | "spreadsheet" | "import" | "figures" | "show")
    }
    /// Waiting on the user, and a change to the budget: what's kept up to date with it.
    pub fn waiting_change(&self) -> bool {
        matches!(self.status, Status::Proposed | Status::Undone) && self.change.is_some()
    }
}

/// Rows the model is told about; the card shows them all.
const MAX_ROWS: usize = 12;

/// A report the assistant wrote, for the user to preview and save as a PDF.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReportDoc {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,
    /// Markdown: headings, paragraphs, lists and tables.
    pub body: String,
    pub created: String,
}

/// A report card: its sections as rows, ready to preview or save.
pub fn build_report(title: String, period: Option<String>, body: String) -> Proposal {
    let sections: Vec<String> = body
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix('#'))
        .map(|h| h.trim_start_matches('#').trim().trim_end_matches('#').trim().to_owned())
        .filter(|h| !h.is_empty())
        .collect();
    let tables = body.lines().filter(|l| l.trim_start().starts_with("|---") || l.trim_start().starts_with("| ---")).count();
    let mut rows: Vec<Row> = sections.iter().map(|s| Row { label: s.clone(), ..Row::default() }).collect();
    let more = rows.len().saturating_sub(MAX_ROWS);
    rows.truncate(MAX_ROWS);
    let words = body.split_whitespace().count();
    let mut stats = vec![];
    if let Some(p) = &period {
        stats.push(Stat { label: t!("Period"), text: Some(p.clone()), amount: None });
    }
    stats.push(Stat { label: t!("Length"), text: Some(t!("{n} words", n = words)), amount: None });
    if tables > 0 {
        stats.push(Stat { label: t!("Tables"), text: Some(tables.to_string()), amount: None });
    }
    let card = Card {
        kicker: t!("Report"),
        rows,
        stats,
        note: Some(t!("Preview it, then save it as a PDF from the print dialog.")),
        more,
        ..Card::default()
    };
    let summary = json!({ "title": title, "sections": sections, "words": words });
    Proposal {
        id: new_id("p"),
        title: title.clone(),
        kind: "report".into(),
        status: Status::Proposed,
        change: None,
        import: None,
        report: Some(ReportDoc { title, period, body, created: super::now() }),
        workbook: None,
        saved: None,
        expected: None,
        card,
        summary,
        problem: None,
        fixes: None,
        review: None,
        bank_texts: None,
        ..Proposal::default()
    }
}

impl Change {
    pub fn kind(&self) -> &'static str {
        match self {
            Change::Moves { .. } | Change::AutoAssign { .. } => "budget",
            Change::Edits { .. } | Change::Add { .. } => "transactions",
            Change::Payees { .. } => "payees",
            Change::Accounts { .. } => "accounts",
            Change::Notes { .. } => "notes",
            Change::Categories { .. } => "categories",
            Change::Schedules { .. } => "schedules",
            Change::Delete { .. } => "delete",
            Change::Deposits { .. } => "transactions",
            Change::Holdings { .. } => "transactions",
        }
    }
    /// The budget after the change, or why it can't be made.
    pub fn run(&self, mut b: Budget) -> Result<Budget, String> {
        match self {
            Change::Moves { month, moves } => {
                for m in moves {
                    let source = Names::new(&b).category_shown(m.from.as_deref());
                    b = workflows::apply(
                        b,
                        &json!({
                            "type": "moveMoney",
                            "month": month,
                            "from": m.from.as_deref().unwrap_or("__rta"),
                            "to": m.to.as_deref().unwrap_or("__rta"),
                            "amount": m.amount,
                        }),
                    )
                    .map_err(|e| t!("Moving {amount} from {source}: {problem}", amount = money(m.amount), source, problem = e))?;
                }
            }
            Change::AutoAssign { month, method, categories } => {
                b = workflows::apply(
                    b,
                    &json!({ "type": "autoAssign", "month": month, "mode": method, "categories": categories }),
                )?;
            }
            Change::Edits { edits, rules } => {
                let in_budget: HashSet<String> = b.accounts.iter().filter(|a| a.on_budget()).map(|a| a.id.clone()).collect();
                for e in edits {
                    let t = b
                        .transactions
                        .iter_mut()
                        .find(|t| t.id == e.id)
                        .ok_or_else(|| t!("A transaction in this proposal was deleted."))?;
                    // A reconciled transaction stays in the account and on the day its balance was
                    // checked against.
                    if t.status == Cleared::Reconciled && (e.date.is_some() || e.account.is_some()) {
                        return Err(t!("{payee} on {date} is reconciled, so its date and account stay as they are.", payee = t.payee, date = t.date));
                    }
                    if let Some(amount) = e.amount {
                        if amount == 0 {
                            return Err(t!("Enter an amount other than zero."));
                        }
                        if e.splits.is_none() && (t.splits.len() > 1 || t.splits.iter().any(|s| ledger::transfer(s).is_some())) {
                            return Err(t!("{payee} on {date} has split amounts. Edit its splits in the register so they add up to the new total.", payee = t.payee, date = t.date));
                        }
                        if e.previous_amount.is_some_and(|was| t.amount != was && t.amount != amount) {
                            return Err(t!("{payee} on {date} has a different amount now. Ask for a new proposal using its current amount.", payee = t.payee, date = t.date));
                        }
                        t.amount = amount;
                        // Whole transfers have no category within the budget, and one when
                        // crossing its edge. A normal transaction has its one category split.
                        if let Some(split) = t.splits.first_mut().filter(|_| e.splits.is_none()) {
                            split.amount = amount;
                        }
                    }
                    if let Some(parts) = &e.splits {
                        if t.transfer_account_id.is_some() {
                            return Err(t!("{payee} on {date} is a transfer, which has no categories to split.", payee = t.payee, date = t.date));
                        }
                        let total: i64 = parts.iter().map(|p| p.1).sum();
                        if parts.is_empty() || total != t.amount {
                            return Err(t!("The parts for {payee} on {date} add up to {total}, not {amount}.", payee = t.payee, date = t.date, total = money(total), amount = money(t.amount)));
                        }
                        t.splits = reparted(&t.splits, parts);
                        unassigned_rest(t);
                    }
                    if let Some(date) = &e.date {
                        t.date = date.clone();
                    }
                    if let Some(account) = &e.account {
                        if t.transfer_account_id.as_ref() == Some(account) {
                            return Err(t!("{payee} on {date} is already a transfer with that account.", payee = t.payee, date = t.date));
                        }
                        t.account_id = account.clone();
                        // Its shape follows its account, as the app's own editor leaves it. A
                        // transfer that now stays on one side of the budget has no parts; one that
                        // now crosses its edge has one, in Unassigned until it's given a category.
                        // What sits in a tracking account has no category.
                        let inside = in_budget.contains(account.as_str());
                        match &t.transfer_account_id {
                            Some(other) if inside == in_budget.contains(other.as_str()) => t.splits.clear(),
                            Some(_) if t.splits.is_empty() => {
                                t.splits.push(part(&None, t.amount, ""));
                                unassigned_rest(t);
                            }
                            Some(_) => {}
                            None if !inside => t.splits.iter_mut().for_each(|s| {
                                urbudget_core::subcategories::set_child(s, None);
                                s.category_id = None;
                                s.extra.remove("unassigned");
                            }),
                            None => {}
                        }
                    }
                    if let Some(category) = &e.category {
                        if t.transfer_account_id.is_some() || t.splits.len() != 1 || ledger::transfer(&t.splits[0]).is_some() {
                            return Err(t!("{payee} on {date} is now a split or a transfer.", payee = t.payee, date = t.date));
                        }
                        // A new parent drops the old one's subcategory; the same parent keeps it.
                        urbudget_core::subcategories::restate(&mut t.splits[0], category.clone());
                    }
                    if let Some(p) = &e.payee {
                        t.payee = p.clone();
                    }
                    if let Some(m) = &e.memo {
                        t.memo = m.clone();
                    }
                    if let Some(c) = e.cleared {
                        if t.status != Cleared::Reconciled {
                            t.status = if c { Cleared::Cleared } else { Cleared::Uncleared };
                        }
                    }
                    if e.approve {
                        t.extra.insert("approved".into(), json!(true));
                    }
                    if let Some(flag) = &e.flag {
                        t.extra.insert("flag".into(), json!(flag));
                    }
                }
                add_rules(&mut b, rules);
            }
            Change::Add { account, transactions, .. } => {
                let mut ids = HashSet::new();
                let now = stamp_now();
                for n in transactions {
                    let plain = n.transfer.as_ref().is_some_and(|other| plain_transfer(&b, account, other));
                    let mut t = Transaction {
                        extra: serde_json::Map::from_iter([
                            ("approved".to_string(), json!(true)),
                            ("createdAt".to_string(), json!(now)),
                        ])
                        .into(),
                        id: n.id.clone(),
                        date: n.date.clone(),
                        account_id: account.clone(),
                        payee: n.payee.clone(),
                        memo: n.memo.clone(),
                        amount: n.amount,
                        status: if n.cleared { Cleared::Cleared } else { Cleared::Uncleared },
                        splits: if plain { vec![] } else { n.splits.iter().map(|(category, amount, memo)| part(category, *amount, memo)).collect() },
                        transfer_account_id: n.transfer.clone(),
                        transfer_status: n.transfer.as_ref().map(|_| Cleared::Uncleared),
                    };
                    // A payee rule fills a part left without a category, as it does for one
                    // added in the app; what it doesn't fill is Ready to Assign's, as the card says.
                    workflows::apply_payee_rules(&b, &mut t);
                    unassigned_rest(&mut t);
                    ids.insert(t.id.clone());
                    b.transactions.push(t);
                }
                loans::apply_new_payments(&mut b, &ids)?;
            }
            Change::Payees { renames, rules, removed } => {
                for r in renames {
                    b = workflows::apply(b, &json!({ "type": "renamePayee", "from": r.from, "to": r.to }))?;
                }
                if !removed.is_empty() {
                    let list = b.extra.get_mut("payeeRules").and_then(Value::as_array_mut).ok_or_else(|| t!("A payee rule in this proposal is gone."))?;
                    for id in removed {
                        let at = list.iter().position(|r| r["id"] == json!(id)).ok_or_else(|| t!("A payee rule in this proposal is gone."))?;
                        list.remove(at);
                    }
                }
                add_rules(&mut b, rules);
            }
            Change::Accounts { ops } => {
                for op in ops {
                    match op {
                        AccountOp::Add { id, payment_category, name, account_type, opening_balance, credit_limit, note } => {
                            let kind = kind_of(account_type).ok_or_else(|| t!("Choose an account type."))?;
                            if b.accounts.iter().any(|a| !a.archived && a.name.to_lowercase() == name.to_lowercase()) {
                                return Err(t!("You already have an account named {name}.", name));
                            }
                            let card = kind == AccountKind::Credit;
                            let mut extra = serde_json::Map::from_iter([
                                ("accountType".to_owned(), json!(account_type)),
                                ("netWorth".to_owned(), json!(true)),
                                ("onBudget".to_owned(), json!(kind != AccountKind::Tracking)),
                            ]);
                            if !note.is_empty() {
                                extra.insert("note".into(), json!(note));
                            }
                            if let Some(limit) = credit_limit.filter(|limit| card && *limit > 0) {
                                extra.insert("creditLimit".into(), json!(limit));
                            }
                            b.accounts.push(Account { extra, id: id.clone(), name: name.clone(), kind, opening_balance: *opening_balance, archived: false });
                            // A card's payment category, named after the card, as the apps' own account form makes it.
                            if card {
                                b.categories.push(Category {
                                    extra: serde_json::Map::from_iter([("paymentAccountId".to_owned(), json!(id))]),
                                    id: payment_category.clone(),
                                    name: name.clone(),
                                    group: urbudget_core::setup::CARD_PAYMENTS.to_owned(),
                                    target: 0,
                                });
                            }
                        }
                        AccountOp::Rename { id, name } => {
                            account_mut(&mut b, id)?.name = name.clone();
                            // A card's payment category follows the card's name.
                            if let Some(payment) = b.categories.iter_mut().find(|c| c.payment_account() == Some(id.as_str())) {
                                payment.name = name.clone();
                            }
                        }
                        AccountOp::Type { id, account_type } => {
                            let a = account_mut(&mut b, id)?;
                            if kind_of(account_type) != Some(a.kind) {
                                return Err(t!("Create a new account to change how {name} affects your budget.", name = a.name));
                            }
                            a.extra.insert("accountType".into(), json!(account_type));
                        }
                        AccountOp::Close { id, closed } => account_mut(&mut b, id)?.archived = *closed,
                        AccountOp::Limit { id, limit } => {
                            let a = account_mut(&mut b, id)?;
                            if a.kind != AccountKind::Credit {
                                return Err(t!("{name} isn't a credit account, so it has no credit limit.", name = a.name));
                            }
                            match limit.filter(|limit| *limit > 0) {
                                Some(limit) => a.extra.insert("creditLimit".into(), json!(limit)),
                                None => a.extra.remove("creditLimit"),
                            };
                        }
                        AccountOp::Opening { id, amount } => account_mut(&mut b, id)?.opening_balance = *amount,
                    }
                }
            }
            Change::Categories { ops } => {
                for op in ops {
                    match op {
                        CategoryOp::Add { id, name, group } => {
                            if b.categories.iter().any(|c| c.group == *group && c.name.to_lowercase() == name.to_lowercase()) {
                                return Err(t!("{group} already has a category named {name}.", group, name));
                            }
                            b.categories.push(Category { extra: Default::default(), id: id.clone(), name: name.clone(), group: group.clone(), target: 0 });
                            b = workflows::apply(b, &json!({ "type": "organizeCategory", "id": id, "group": group }))?;
                        }
                        CategoryOp::Rename { id, name } => category_mut(&mut b, id)?.name = name.clone(),
                        CategoryOp::Move { id, group } => {
                            category_mut(&mut b, id)?;
                            b = workflows::apply(b, &json!({ "type": "organizeCategory", "id": id, "group": group }))?;
                        }
                        CategoryOp::Hide { id, hidden } => {
                            let c = category_mut(&mut b, id)?;
                            if *hidden {
                                c.extra.insert("hidden".into(), json!(true));
                            } else {
                                c.extra.remove("hidden");
                            }
                        }
                        CategoryOp::RenameGroup { from, to } => {
                            if !b.categories.iter().any(|c| c.group == *from) {
                                return Err(t!("A group in this proposal is gone."));
                            }
                            b = workflows::apply(b, &json!({ "type": "renameGroup", "from": from, "to": to }))?;
                        }
                        CategoryOp::Delete { id, replacement } => {
                            category_mut(&mut b, id)?;
                            b = workflows::apply(b, &json!({ "type": "deleteCategory", "id": id, "replacement": replacement.as_deref().unwrap_or("__rta") }))?;
                        }
                        CategoryOp::Target { id, amount, kind, by, since } => {
                            let c = category_mut(&mut b, id)?;
                            if c.payment_account().is_some() {
                                return Err(t!("{name} pays a credit card: its target is set from the card.", name = c.name));
                            }
                            match amount {
                                None => {
                                    // The whole target goes, with its changes from later months.
                                    c.target = 0;
                                    c.extra.remove("goal");
                                    c.extra.remove(urbudget_core::target_changes::KEY);
                                }
                                Some(amount) => {
                                    // A change from a later month in effect in `since` is the target
                                    // then, so that's the one set, as the apps' editors do on that month.
                                    let change = urbudget_core::target_changes::in_effect(c, since);
                                    // The goal as the apps' own target editor writes it: an amount in
                                    // thousandths, the month it was set, and how it's funded.
                                    let mut goal = match &change {
                                        Some(change) => change.goal.as_ref().and_then(Value::as_object).cloned().unwrap_or_default(),
                                        None => c.extra.get("goal").and_then(Value::as_object).cloned().unwrap_or_default(),
                                    };
                                    let (kind_of, whole) = match kind.as_str() {
                                        "refill" => ("NEED", json!(false)),
                                        "balance" => ("TB", Value::Null),
                                        "byDate" => ("TBD", Value::Null),
                                        _ => ("NEED", json!(true)),
                                    };
                                    goal.insert("goal_type".into(), json!(kind_of));
                                    goal.insert("goal_needs_whole_amount".into(), whole);
                                    goal.insert("goal_target".into(), json!(amount * 10));
                                    goal.entry("goal_creation_month").or_insert(json!(format!("{since}-01")));
                                    if kind_of == "NEED" {
                                        goal.insert("goal_cadence".into(), json!(1));
                                        goal.insert("goal_cadence_frequency".into(), json!(1));
                                    }
                                    match by.as_ref().filter(|_| kind_of == "TBD") {
                                        Some(date) => goal.insert("goal_target_date".into(), json!(date)),
                                        None => goal.remove("goal_target_date"),
                                    };
                                    goal.remove("goal_snoozed_at");
                                    match change {
                                        Some(change) => {
                                            b = workflows::apply(b, &json!({ "type": "setTargetChange", "categoryId": id, "from": change.from, "target": amount, "goal": goal }))?;
                                        }
                                        None => {
                                            c.target = *amount;
                                            c.extra.insert("goal".into(), Value::Object(goal));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Change::Schedules { ops } => {
                for op in ops {
                    match op {
                        ScheduleOp::Add { schedule } => {
                            let list = b.extra.entry("schedules").or_insert(json!([]));
                            // Proposals stay parent-only: a subcategory is the person's to choose.
                            let mut schedule = schedule.clone();
                            if let Some(transaction) = schedule.get_mut("transaction") {
                                urbudget_core::subcategories::strip_json(transaction);
                            }
                            list.as_array_mut().ok_or_else(|| t!("Invalid schedules: {error}", error = "not a list"))?.push(schedule);
                        }
                        ScheduleOp::Change { id, amount, payee, category, frequency, next_date } => {
                            let s = schedule_mut(&mut b, id)?;
                            let name = s["transaction"]["payee"].as_str().unwrap_or_default().to_owned();
                            let parts = s["transaction"]["splits"].as_array().map_or(0, Vec::len);
                            // A transfer inside the budget has no parts: its amount is its own, and it has no category.
                            let whole = parts == 0 && s["transaction"]["transferAccountId"].is_string();
                            if category.is_some() && whole {
                                return Err(t!("A scheduled transfer inside the budget has no category."));
                            }
                            if (amount.is_some() || category.is_some()) && parts != 1 && !whole {
                                return Err(t!("{payee} is split between categories. Change it in Scheduled.", payee = name));
                            }
                            if let Some(amount) = amount {
                                if *amount == 0 {
                                    return Err(t!("Enter an amount other than zero."));
                                }
                                s["transaction"]["amount"] = json!(amount);
                                if !whole {
                                    s["transaction"]["splits"][0]["amount"] = json!(amount);
                                }
                            }
                            if let Some(category) = category {
                                // Ready to Assign chosen is marked, as `ledger::set_category` marks it.
                                urbudget_core::subcategories::restate_json(&mut s["transaction"]["splits"][0], category.as_deref());
                                s["transaction"]["splits"][0]["categoryId"] = json!(category);
                                s["transaction"]["splits"][0]["unassigned"] = json!(category.is_none());
                            }
                            if let Some(payee) = payee {
                                s["transaction"]["payee"] = json!(payee);
                            }
                            if let Some(frequency) = frequency {
                                s["frequency"] = json!(frequency);
                            }
                            if let Some(date) = next_date {
                                s["nextDate"] = json!(date);
                                s["transaction"]["date"] = json!(date);
                            }
                        }
                        ScheduleOp::Pause { id, paused } => schedule_mut(&mut b, id)?["paused"] = json!(paused),
                        ScheduleOp::Delete { id } => {
                            schedule_mut(&mut b, id)?;
                            if let Some(list) = b.extra.get_mut("schedules").and_then(Value::as_array_mut) {
                                list.retain(|s| s["id"] != json!(id));
                            }
                        }
                        ScheduleOp::Enter { id } | ScheduleOp::Skip { id } => {
                            let due = crate::schedules::read(&b)?
                                .into_iter()
                                .find(|s| &s.id == id)
                                .ok_or_else(|| t!("A schedule in this proposal was deleted."))?
                                .next_date
                                .ok_or_else(|| t!("That schedule has nothing left to enter."))?;
                            crate::schedules::apply(&mut b, &due, Some(id), None, matches!(op, ScheduleOp::Skip { .. }))?;
                        }
                    }
                }
                crate::schedules::validate_schedules(&b)?;
            }
            Change::Delete { ids } => {
                for id in ids {
                    let t = b.transactions.iter().find(|t| &t.id == id).ok_or_else(|| t!("A transaction in this proposal was deleted."))?;
                    if t.status == Cleared::Reconciled || t.transfer_status == Some(Cleared::Reconciled) {
                        return Err(t!("{payee} on {date} is reconciled. Delete it in the register if you mean to.", payee = t.payee, date = t.date));
                    }
                }
                b.transactions.retain(|t| !ids.contains(&t.id));
            }
            Change::Deposits { account, picks } => {
                let rows = waiting(&b, account)?;
                let mut choices = vec![];
                for p in picks {
                    // One brought in since (in the app's own review, say) is simply done.
                    let Some(row) = rows.iter().find(|r| r.id == p.row) else { continue };
                    let mut row = row.clone();
                    // The assistant's pick, read against the review as it is now: a choice, not a suggestion taken.
                    row.suggested_action.clear();
                    if row.transfer_account_id.is_none() && p.matching.is_none() {
                        row.transfer_account_id = p.other.clone();
                    }
                    choices.push(bank_import::Choice { row, action: if p.matching.is_some() { "match" } else { "new" }.into(), match_id: p.matching.clone() });
                }
                b = investments::import(b, account, choices)?;
            }
            Change::Holdings { account, snapshot } => {
                b = investments::record(b, account, snapshot.clone())?;
            }
            Change::Notes { add, remove } => {
                let mut kept = notes(&b);
                kept.retain(|n| !remove.contains(n));
                for note in add {
                    if !kept.contains(note) {
                        kept.push(note.clone());
                    }
                }
                keep_notes(&mut b, kept)?;
            }
        }
        // A broker account's balance stays the broker's value whatever was added to it.
        investments::settle(&mut b);
        validate(&b)?;
        Ok(b)
    }
}

/// One part of a transaction: its category, amount and memo. A part with no category is marked
/// Ready to Assign's by `unassigned_rest` once it's in place.
fn part(category: &Option<String>, amount: i64, memo: &str) -> Split {
    Split {
        extra: if memo.is_empty() { Default::default() } else { serde_json::Map::from_iter([("memo".to_string(), json!(memo))]).into() },
        category_id: category.clone(),
        amount,
    }
}

/// An existing transaction's lines made again from a proposal's parts, keeping each line's
/// identity (`split_identity::rebuild`): a part continues the first unused line with its category,
/// else the unused line in its place. Bank evidence, reimbursement links, loan facts and a
/// subcategory of a line that keeps its category stay with it; new parts start clean. Each part
/// says its own memo.
fn reparted(original: &[Split], parts: &[(Option<String>, i64, String)]) -> Vec<Split> {
    use urbudget_core::split_identity::{rebuild, Line};
    let open = |j: usize, used: &HashSet<usize>| j < original.len() && !used.contains(&j) && ledger::transfer(&original[j]).is_none();
    let mut used = HashSet::new();
    // First the parts that keep a line's category, then the rest by place.
    let mut from: Vec<Option<usize>> = parts
        .iter()
        .map(|(category, _, _)| {
            let j = (0..original.len()).find(|j| open(*j, &used) && original[*j].category_id == *category)?;
            used.insert(j);
            Some(j)
        })
        .collect();
    for (i, line) in from.iter_mut().enumerate() {
        if line.is_none() && open(i, &used) {
            used.insert(i);
            *line = Some(i);
        }
    }
    let plan = parts.iter().zip(from).map(|((category, amount, _), from)| Line { from, category_id: category.clone(), amount: *amount });
    let mut splits = rebuild(original, plan);
    for (split, (category, _, memo)) in splits.iter_mut().zip(parts) {
        if category.is_some() {
            split.extra.remove("unassigned");
        }
        if memo.is_empty() {
            split.extra.remove("memo");
        } else {
            split.extra.insert("memo".into(), json!(memo));
        }
    }
    splits
}

/// A proposal's part with no category is Ready to Assign (the card says so, and choosing it on a
/// row gives none): written as the editors write that choice (`ledger::set_category`), so money
/// out is taken from Unassigned rather than left needing a category.
fn unassigned_rest(t: &mut Transaction) {
    for s in t.splits.iter_mut().filter(|s| s.category_id.is_none() && ledger::transfer(s).is_none()) {
        ledger::set_category(s, None);
    }
}

fn add_rules(b: &mut Budget, rules: &[Rule]) {
    if rules.is_empty() {
        return;
    }
    let list = b.extra.entry("payeeRules").or_insert(json!([]));
    if !list.is_array() {
        *list = json!([]);
    }
    if let Some(list) = list.as_array_mut() {
        for r in rules {
            list.push(json!({ "id": r.id, "match": r.matching, "payee": r.payee, "categoryId": r.category }));
        }
    }
}

/// The patch as JSON, without the timestamps budget moves log or the times new transactions
/// were added, for comparing two runs.
pub fn normalize(patch: &Patch) -> Value {
    let mut v = serde_json::to_value(patch).unwrap_or(Value::Null);
    if let Some(set) = v.pointer_mut("/extras/set").and_then(Value::as_object_mut) {
        set.remove("moneyMoves");
    }
    if let Some(upsert) = v.pointer_mut("/transactions/upsert").and_then(Value::as_array_mut) {
        for t in upsert.iter_mut().filter_map(Value::as_object_mut) {
            t.remove("createdAt");
        }
    }
    v
}

pub fn build(change: Change, title: String, before: &Budget) -> Result<Proposal, String> {
    let after = change.run(before.clone())?;
    let patch = Patch::diff(before, &after);
    if patch.is_empty() {
        return Err(t!("That wouldn't change anything."));
    }
    let card = card(&change, before, &after)?;
    let summary = summary(&title, &card);
    Ok(Proposal {
        id: new_id("p"),
        title,
        kind: change.kind().into(),
        status: Status::Proposed,
        expected: Some(normalize(&patch)),
        import: None,
        report: None,
        workbook: None,
        saved: None,
        change: Some(change),
        card,
        summary,
        problem: None,
        fixes: None,
        review: None,
        bank_texts: None,
        ..Proposal::default()
    })
}

pub enum Recheck {
    /// Still the same change: apply this patch.
    Same(Patch),
    /// The budget moved; the proposal now looks like this.
    Changed(Proposal),
}

/// Runs a proposal again on the budget as it is now.
pub fn recheck(p: &Proposal, current: &Budget) -> Recheck {
    let mut refreshed = p.clone();
    if p.fixes.is_some() {
        refreshed.problem = Some(t!("Apply these from the import they're for."));
        return Recheck::Changed(refreshed);
    }
    let Some(change) = &p.change else {
        refreshed.status = Status::Failed;
        refreshed.problem = Some(if p.report.is_some() { t!("A report doesn't change the budget.") } else { t!("Open the import review to add these.") });
        return Recheck::Changed(refreshed);
    };
    // Every row left out by the user: there's nothing to apply until one is chosen again.
    if change.is_empty() && p.review.is_some() {
        refreshed.problem = Some(t!("Choose at least one change to apply."));
        return Recheck::Changed(refreshed);
    }
    match change.run(current.clone()) {
        Ok(after) => {
            let patch = Patch::diff(current, &after);
            let normalized = normalize(&patch);
            if p.expected.as_ref() == Some(&normalized) {
                return Recheck::Same(patch);
            }
            if patch.is_empty() {
                refreshed.status = Status::Failed;
                refreshed.problem = Some(t!("Your budget already has these changes."));
                return Recheck::Changed(refreshed);
            }
            // The card again, with what the user chose on it.
            let again = match &p.review {
                Some(r) => revise(p, r.revision.clone(), current),
                None => card(change, current, &after).map(|c| {
                    let mut q = p.clone();
                    q.summary = summary(&q.title, &c);
                    q.card = c;
                    q.expected = Some(normalized);
                    q
                }),
            };
            match again {
                Ok(q) => {
                    refreshed = q;
                    refreshed.updated = true;
                    refreshed.problem = Some(t!("Your budget changed since this was proposed, so it was updated. Check it, then apply."));
                }
                Err(e) => {
                    refreshed.status = Status::Failed;
                    refreshed.problem = Some(e);
                }
            }
            Recheck::Changed(refreshed)
        }
        Err(e) => {
            // A transaction it names was deleted since: the rest of it is still offered.
            if let Some(rest) = without_gone(p, current) {
                return Recheck::Changed(rest);
            }
            refreshed.status = Status::Failed;
            refreshed.problem = Some(t!("This can't be applied any more: {problem}", problem = e));
            Recheck::Changed(refreshed)
        }
    }
}

/// The proposal without the parts of it that are no longer in the budget, with the user's
/// choices made again on what's left. None when nothing is gone, or nothing is left.
fn without_gone(p: &Proposal, current: &Budget) -> Option<Proposal> {
    let original = match &p.review {
        Some(r) => r.original.change.clone()?,
        None => p.change.clone()?,
    };
    let (kept, gone) = original.present(current);
    if gone == 0 || kept.is_empty() {
        return None;
    }
    let after = kept.run(current.clone()).ok()?;
    let patch = Patch::diff(current, &after);
    if patch.is_empty() {
        return None;
    }
    let mut q = p.clone();
    q.card = card(&kept, current, &after).ok()?;
    q.change = Some(kept);
    q.expected = Some(normalize(&patch));
    q.review = None;
    q.summary = summary(&q.title, &q.card);
    if let Some(r) = &p.review {
        q = revise(&q, r.revision.clone(), current).ok()?;
    }
    q.updated = true;
    q.problem = Some(t!("{n|# transaction in this was|# transactions in this were} deleted since it was proposed. The rest is still here: check it, then apply.", n = gone));
    Some(q)
}

/// The proposal as the user chose on its card (rows left out, categories and amounts given),
/// made on the budget as it is now. Every choice is made on the assistant's own version, so a row
/// left out can be chosen again; an empty revision puts that version back.
pub fn revise(p: &Proposal, revision: Revision, current: &Budget) -> Result<Proposal, String> {
    if !matches!(p.status, Status::Proposed | Status::Undone) {
        return Err(t!("This proposal was already handled."));
    }
    let original = match &p.review {
        Some(r) => r.original.clone(),
        None => Original { change: p.change.clone(), fixes: p.fixes.clone(), card: p.card.clone() },
    };
    let mut out = p.clone();
    out.problem = None;
    if let Some(fixes) = &original.fixes {
        let revised = revised_fixes(fixes, &revision)?;
        let mut card = original.card.clone();
        for row in &mut card.rows {
            let Some(key) = row.key.clone() else { continue };
            row.skipped = revision.skips(&key);
            let given = revision.get(&key).and_then(|s| s.amount);
            if let (Some(amount), Some(fix)) = (given, revised.fields.iter().find(|x| fix_key(&x.line, x.field) == key)) {
                row.label = fix_label(&fix.line, fix.field, &fix.from, &fix.to);
                row.amount = Some(amount);
                row.edited = true;
            }
        }
        out.fixes = Some(revised);
        out.card = card;
    } else if let Some(change) = &original.change {
        let all = change.run(current.clone())?;
        let full = card(change, current, &all)?;
        let revised = change.revised(&revision, &full)?;
        let mut part = None;
        out.expected = None;
        if !revised.is_empty() {
            let after = revised.run(current.clone())?;
            let patch = Patch::diff(current, &after);
            if !patch.is_empty() {
                part = Some(card_as(&revised, current, &after, change.single())?);
                out.expected = Some(normalize(&patch));
            }
        }
        if let (Change::Add { transactions, .. }, Some(part)) = (change, part.as_mut()) {
            // One transaction's splits are named by their place: the place each had before others were left out.
            if transactions.len() == 1 {
                let kept: Vec<usize> = (0..transactions[0].splits.len()).filter(|i| !revision.skips(&format!("s:{i}"))).collect();
                for row in &mut part.rows {
                    if let Some(i) = row.key.as_deref().and_then(|k| k.strip_prefix("s:")).and_then(|i| i.parse::<usize>().ok()) {
                        row.key = kept.get(i).map(|k| format!("s:{k}"));
                    }
                }
            }
        }
        out.card = merge(full, part, &revision);
        out.change = Some(revised);
    } else {
        return Err(t!("Nothing on this card can be left out or changed."));
    }
    out.review = (!revision.is_empty()).then(|| Review { original, revision });
    out.summary = summary(&out.title, &out.card);
    Ok(out)
}

/// The card of the whole change, each row as the part the user chose shows it (its amounts and
/// balances as they'll be), the rest left out.
fn merge(full: Card, part: Option<Card>, r: &Revision) -> Card {
    let Some(part) = part else {
        let mut card = Card { total: None, warning: None, ..full };
        for row in card.rows.iter_mut().filter(|row| row.key.is_some()) {
            row.skipped = true;
        }
        return card;
    };
    let mut rows = vec![];
    for row in &full.rows {
        let key = row.key.as_deref();
        rows.push(match key.and_then(|k| part.rows.iter().find(|p| p.key.as_deref() == Some(k))) {
            Some(shown) => {
                // What can be changed is the whole change's; the category is the one it gives now, the user's.
                let edit = row.edit.clone().map(|e| match &shown.edit {
                    Some(now) => RowEdit { category_id: now.category_id.clone(), ..e },
                    None => e,
                });
                Row { edit, edited: key.is_some_and(|k| r.get(k).is_some()), ..shown.clone() }
            }
            None => Row { skipped: key.is_some(), ..row.clone() },
        });
    }
    Card { rows, ..part }
}

impl Change {
    /// The change without the parts whose transactions are no longer in the budget, and how many
    /// were left out.
    fn present(&self, current: &Budget) -> (Change, usize) {
        let ids: HashSet<&str> = current.transactions.iter().map(|t| t.id.as_str()).collect();
        match self {
            Change::Edits { edits, rules } => {
                let kept: Vec<Edit> = edits.iter().filter(|e| ids.contains(e.id.as_str())).cloned().collect();
                let gone = edits.len() - kept.len();
                (Change::Edits { edits: kept, rules: rules.clone() }, gone)
            }
            Change::Delete { ids: wanted } => {
                let kept: Vec<String> = wanted.iter().filter(|id| ids.contains(id.as_str())).cloned().collect();
                let gone = wanted.len() - kept.len();
                (Change::Delete { ids: kept }, gone)
            }
            _ => (self.clone(), 0),
        }
    }
    /// Nothing left to do: every part of it left out.
    pub fn is_empty(&self) -> bool {
        match self {
            Change::Moves { moves, .. } => moves.is_empty(),
            Change::AutoAssign { categories, .. } => categories.is_empty(),
            Change::Edits { edits, rules } => edits.is_empty() && rules.is_empty(),
            Change::Add { transactions, .. } => transactions.is_empty(),
            Change::Payees { renames, rules, removed } => renames.is_empty() && rules.is_empty() && removed.is_empty(),
            Change::Accounts { ops } => ops.is_empty(),
            Change::Notes { add, remove } => add.is_empty() && remove.is_empty(),
            Change::Categories { ops } => ops.is_empty(),
            Change::Schedules { ops } => ops.is_empty(),
            Change::Delete { ids } => ids.is_empty(),
            Change::Deposits { picks, .. } => picks.is_empty(),
            Change::Holdings { snapshot, .. } => snapshot.positions.is_empty() && snapshot.total.trim().is_empty() && snapshot.cash.trim().is_empty(),
        }
    }
    /// One new transaction, shown by its splits.
    fn single(&self) -> Option<bool> {
        match self {
            Change::Add { transactions, .. } => Some(transactions.len() == 1),
            _ => None,
        }
    }
    /// The change as the user chose on its card (`full`, the card of all of it).
    pub(super) fn revised(&self, r: &Revision, full: &Card) -> Result<Change, String> {
        let label = |key: &str| full.rows.iter().find(|row| row.key.as_deref() == Some(key)).map_or_else(String::new, |row| row.label.clone());
        Ok(match self {
            Change::Moves { month, moves } => {
                // A category left out keeps what it has: the moves to it and from it are left out.
                let left = |c: &Option<String>| c.as_ref().is_some_and(|c| r.skips(&format!("c:{c}")));
                let mut kept: Vec<Move> = moves.iter().filter(|m| !left(&m.from) && !left(&m.to)).cloned().collect();
                for s in &r.set {
                    let (Some(id), Some(amount)) = (s.key.strip_prefix("c:"), s.amount) else { continue };
                    let mine: Vec<usize> = kept.iter().enumerate().filter(|(_, m)| touches(m, id)).map(|(i, _)| i).collect();
                    let [i] = mine[..] else {
                        if mine.is_empty() {
                            continue;
                        }
                        return Err(t!("{label} gets money from more than one place: leave it out, or ask for another amount.", label = label(&s.key)));
                    };
                    // The amount the category changes by: more is given to it, less is taken from it.
                    let other = if kept[i].to.as_deref() == Some(id) { kept[i].from.clone() } else { kept[i].to.clone() };
                    match amount.cmp(&0) {
                        Ordering::Greater => kept[i] = Move { from: other, to: Some(id.into()), amount },
                        Ordering::Less => kept[i] = Move { from: Some(id.into()), to: other, amount: -amount },
                        Ordering::Equal => {
                            kept.remove(i);
                        }
                    }
                }
                Change::Moves { month: month.clone(), moves: kept }
            }
            Change::AutoAssign { month, .. } if !r.is_empty() => {
                // Chosen from: what it assigns, as moves from Ready to Assign, with the user's amounts.
                let moves = full
                    .rows
                    .iter()
                    .filter_map(|row| {
                        let key = row.key.as_deref()?;
                        let id = key.strip_prefix("c:")?;
                        if r.skips(key) {
                            return None;
                        }
                        let amount = r.get(key).and_then(|s| s.amount).or(row.amount)?;
                        match amount.cmp(&0) {
                            Ordering::Greater => Some(Move { from: None, to: Some(id.into()), amount }),
                            Ordering::Less => Some(Move { from: Some(id.into()), to: None, amount: -amount }),
                            Ordering::Equal => None,
                        }
                    })
                    .collect();
                Change::Moves { month: month.clone(), moves }
            }
            Change::AutoAssign { .. } => self.clone(),
            Change::Edits { edits, rules } => {
                for given in &r.set {
                    if let Some(edit) = given.key.strip_prefix("t:").and_then(|id| edits.iter().find(|e| e.id == id)) {
                        if given.amount.is_some() && edit.amount.is_none() {
                            return Err(t!("This card doesn't propose an amount change for {label}. Ask for a new proposal.", label = label(&given.key)));
                        }
                    }
                }
                Change::Edits {
                    edits: edits
                        .iter()
                        .filter(|e| !r.skips(&format!("t:{}", e.id)))
                        .map(|e| {
                            let mut e = e.clone();
                            if let Some(category) = r.get(&format!("t:{}", e.id)).and_then(|s| s.category.clone()).filter(|_| e.category.is_some()) {
                                e.category = Some(category);
                                // The user chose it: nothing to check any more.
                                e.unsure = false;
                            }
                            if let Some(amount) = r.get(&format!("t:{}", e.id)).and_then(|s| s.amount).filter(|_| e.amount.is_some()) {
                                e.amount = Some(amount);
                                e.unsure = false;
                            }
                            e
                        })
                        .collect(),
                    rules: rules.iter().filter(|x| !r.skips(&format!("r:{}", x.id))).cloned().collect(),
                }
            },
            Change::Add { account, transactions, from_file } => {
                let zero = |key: &str| t!("{label}'s amount can't be zero: leave it out instead.", label = label(key));
                let mut chosen = vec![];
                if let [t] = &transactions[..] {
                    let mut t = t.clone();
                    let mut splits = vec![];
                    for (i, (category, amount, memo)) in t.splits.iter().enumerate() {
                        let key = format!("s:{i}");
                        if r.skips(&key) {
                            continue;
                        }
                        let s = r.get(&key);
                        let amount = s.and_then(|s| s.amount).unwrap_or(*amount);
                        if amount == 0 {
                            return Err(zero(&key));
                        }
                        splits.push((s.and_then(|s| s.category.clone()).unwrap_or_else(|| category.clone()), amount, memo.clone()));
                    }
                    if !splits.is_empty() {
                        t.amount = splits.iter().map(|s| s.1).sum();
                        t.splits = splits;
                        chosen.push(t);
                    }
                } else {
                    for t in transactions {
                        let key = format!("t:{}", t.id);
                        if r.skips(&key) {
                            continue;
                        }
                        let mut t = t.clone();
                        if let Some(s) = r.get(&key) {
                            if let Some(amount) = s.amount {
                                if amount == 0 {
                                    return Err(zero(&key));
                                }
                                if let [split] = &mut t.splits[..] {
                                    split.1 = amount;
                                } else if amount != t.amount {
                                    return Err(t!("{label} is split: leave it out, or ask for another amount.", label = label(&key)));
                                }
                                t.amount = amount;
                            }
                            if let (Some(category), [split]) = (&s.category, &mut t.splits[..]) {
                                split.0 = category.clone();
                            }
                        }
                        chosen.push(t);
                    }
                }
                Change::Add { account: account.clone(), transactions: chosen, from_file: *from_file }
            }
            Change::Payees { renames, rules, removed } => Change::Payees {
                renames: renames.iter().filter(|x| !r.skips(&format!("p:{}", x.from))).cloned().collect(),
                rules: rules.iter().filter(|x| !r.skips(&format!("r:{}", x.id))).cloned().collect(),
                removed: removed.iter().filter(|id| !r.skips(&format!("x:{id}"))).cloned().collect(),
            },
            Change::Accounts { ops } => {
                // A new account left out takes what was to be done with it along.
                let left: Vec<&str> = ops.iter().enumerate().filter(|(i, _)| r.skips(&format!("a:{i}"))).filter_map(|(_, op)| match op {
                    AccountOp::Add { id, .. } => Some(id.as_str()),
                    _ => None,
                }).collect();
                fn of(op: &AccountOp) -> Option<&str> {
                    match op {
                        AccountOp::Add { .. } => None,
                        AccountOp::Rename { id, .. } | AccountOp::Type { id, .. } | AccountOp::Close { id, .. } | AccountOp::Limit { id, .. } | AccountOp::Opening { id, .. } => Some(id.as_str()),
                    }
                }
                Change::Accounts {
                    ops: ops.iter().enumerate().filter(|(i, op)| !r.skips(&format!("a:{i}")) && !of(op).is_some_and(|id| left.contains(&id))).map(|(_, op)| op.clone()).collect(),
                }
            }
            Change::Notes { add, remove } => Change::Notes {
                add: add.iter().enumerate().filter(|(i, _)| !r.skips(&format!("n:+{i}"))).map(|(_, n)| n.clone()).collect(),
                remove: remove.iter().enumerate().filter(|(i, _)| !r.skips(&format!("n:-{i}"))).map(|(_, n)| n.clone()).collect(),
            },
            Change::Categories { ops } => {
                // A new category left out takes what was to be done with it along.
                let left: Vec<&str> = ops.iter().enumerate().filter(|(i, _)| r.skips(&format!("g:{i}"))).filter_map(|(_, op)| match op {
                    CategoryOp::Add { id, .. } => Some(id.as_str()),
                    _ => None,
                }).collect();
                fn of(op: &CategoryOp) -> Option<&str> {
                    match op {
                        CategoryOp::Rename { id, .. } | CategoryOp::Move { id, .. } | CategoryOp::Hide { id, .. } | CategoryOp::Target { id, .. } | CategoryOp::Delete { id, .. } => Some(id.as_str()),
                        _ => None,
                    }
                }
                Change::Categories {
                    ops: ops.iter().enumerate().filter(|(i, op)| !r.skips(&format!("g:{i}")) && !of(op).is_some_and(|id| left.contains(&id))).map(|(_, op)| op.clone()).collect(),
                }
            }
            Change::Schedules { ops } => Change::Schedules { ops: ops.iter().enumerate().filter(|(i, _)| !r.skips(&format!("h:{i}"))).map(|(_, op)| op.clone()).collect() },
            Change::Delete { ids } => Change::Delete { ids: ids.iter().filter(|id| !r.skips(&format!("t:{id}"))).cloned().collect() },
            Change::Deposits { account, picks } => Change::Deposits { account: account.clone(), picks: picks.iter().filter(|p| !r.skips(&format!("d:{}", p.row))).cloned().collect() },
            Change::Holdings { account, snapshot } => {
                let mut kept = snapshot.clone();
                kept.positions.retain(|p| !r.skips(&holding_key(&crate::flex::clean(&p.symbol), &crate::flex::clean(&p.name))));
                // With a holding left out, the account's whole value is no longer the one given.
                if kept.positions.len() != snapshot.positions.len() {
                    kept.total = String::new();
                }
                Change::Holdings { account: account.clone(), snapshot: kept }
            }
        })
    }
}

/// Fixes for a bank file as the user chose on their card: fixes left out, amounts given.
fn revised_fixes(f: &crate::bank_statement::Fixes, r: &Revision) -> Result<crate::bank_statement::Fixes, String> {
    use crate::bank_statement::Field;
    let mut out = f.clone();
    out.fields.retain(|x| !r.skips(&fix_key(&x.line, x.field)));
    for x in &mut out.fields {
        let Some(amount) = r.get(&fix_key(&x.line, x.field)).and_then(|s| s.amount).filter(|_| x.field == Field::Amount) else { continue };
        if amount == 0 {
            return Err(t!("Line {line}'s amount can't be zero: leave the fix out instead.", line = x.line));
        }
        x.to = money(amount);
    }
    out.include.retain(|x| !r.skips(&format!("i:{}", x.line)));
    if r.skips("x") {
        out.structure = None;
    }
    Ok(out)
}

/// A fix to a line's field: its row's key on the card, and its label.
pub fn fix_key(line: &str, field: crate::bank_statement::Field) -> String {
    format!("f:{line}:{}", field_name(field))
}
/// The card names the field in the app's language; `field_name` stays the key's (and the model's).
pub fn fix_label(line: &str, field: crate::bank_statement::Field, from: &str, to: &str) -> String {
    use crate::bank_statement::Field;
    let from = if from.is_empty() { t!("empty") } else { from.to_owned() };
    match field {
        Field::Date => t!("Line {line} · date: {from} \u{2192} {to}", line, from, to),
        Field::Payee => t!("Line {line} · payee: {from} \u{2192} {to}", line, from, to),
        Field::Memo => t!("Line {line} · memo: {from} \u{2192} {to}", line, from, to),
        Field::Amount => t!("Line {line} · amount: {from} \u{2192} {to}", line, from, to),
        Field::TransferAccountId => t!("Line {line} · transfer account: {from} \u{2192} {to}", line, from, to),
    }
}
pub fn field_name(field: crate::bank_statement::Field) -> &'static str {
    use crate::bank_statement::Field;
    match field {
        Field::Date => "date",
        Field::Payee => "payee",
        Field::Memo => "memo",
        Field::Amount => "amount",
        Field::TransferAccountId => "transferAccountId",
    }
}

impl Proposal {
    /// What the user changed on the card, for the assistant: "2 of 5 left out, 1 changed by the user".
    pub fn choices(&self) -> Option<String> {
        self.review.as_ref()?;
        let rows = self.card.rows.iter().filter(|r| r.key.is_some()).count();
        let left = self.card.rows.iter().filter(|r| r.skipped).count();
        let changed = self.card.rows.iter().filter(|r| r.edited).count();
        let mut parts = vec![];
        if left > 0 {
            parts.push(format!("{left} of {rows} left out"));
        }
        if changed > 0 {
            parts.push(format!("{changed} changed"));
        }
        (!parts.is_empty()).then(|| format!("{} by the user", parts.join(", ")))
    }
}

fn summary(title: &str, card: &Card) -> Value {
    let row = |r: &Row| {
        let mut v = json!({ "label": r.label });
        if let Some(d) = &r.detail {
            v["detail"] = json!(d);
        }
        if let Some(a) = r.amount {
            v["amount"] = json!(money(a));
        }
        if let (Some(b), Some(a)) = (r.before, r.after) {
            v["before"] = json!(money(b));
            v["after"] = json!(money(a));
        }
        if let Some(b) = &r.badge {
            v["badge"] = json!(b);
        }
        if r.skipped {
            v["leftOutByUser"] = json!(true);
        }
        if r.edited {
            v["changedByUser"] = json!(true);
        }
        v
    };
    json!({
        "title": title,
        "rows": card.rows.iter().take(MAX_ROWS).map(row).collect::<Vec<_>>(),
        "total": card.total.as_ref().map(row),
        "rowsNotShown": card.rows.len().saturating_sub(MAX_ROWS) + card.more,
        "stats": card.stats.iter().map(|s| json!({ "label": s.label, "value": s.text.clone().or(s.amount.map(money)) })).collect::<Vec<_>>(),
        "check": card.check.as_ref().map(|(ok, text)| json!({ "passed": ok, "text": text })),
        "warning": card.warning,
        "note": card.note,
    })
}

fn card(change: &Change, before: &Budget, after: &Budget) -> Result<Card, String> {
    card_as(change, before, after, change.single())
}

/// A change's card; `single` (for new transactions) shows the one transaction by its splits.
fn card_as(change: &Change, before: &Budget, after: &Budget, single: Option<bool>) -> Result<Card, String> {
    let names = Names::new(after);
    match change {
        Change::Moves { month, .. } | Change::AutoAssign { month, .. } => {
            let (sb, sa) = (engine::calculate(before, month)?, engine::calculate(after, month)?);
            let mut rows = vec![];
            for c in &after.categories {
                let (Some(b), Some(a)) = (
                    sb.categories.iter().find(|s| s.id == c.id),
                    sa.categories.iter().find(|s| s.id == c.id),
                ) else {
                    continue;
                };
                if a.assigned != b.assigned {
                    // A category's amount can be changed where one move gives it (or takes from it).
                    let amount = match change {
                        Change::Moves { moves, .. } => moves.iter().filter(|m| touches(m, &c.id)).count() == 1,
                        _ => true,
                    };
                    rows.push(Row {
                        label: c.name.clone(),
                        amount: Some(a.assigned - b.assigned),
                        before: Some(b.available),
                        after: Some(a.available),
                        key: Some(format!("c:{}", c.id)),
                        edit: amount.then(|| RowEdit { amount: true, ..RowEdit::default() }),
                        ..Row::default()
                    });
                }
            }
            if rows.is_empty() {
                return Err(t!("That wouldn't change any category."));
            }
            let highlight = Highlight {
                month: Some(month.clone()),
                categories: after
                    .categories
                    .iter()
                    .filter(|c| rows.iter().any(|r| r.label == c.name))
                    .map(|c| c.id.clone())
                    .collect(),
                ..Highlight::default()
            };
            Ok(Card {
                kicker: t!("Proposal · Budget"),
                rows,
                total: Some(Row {
                    label: t!("Ready to assign"),
                    amount: Some(sa.ready_to_assign - sb.ready_to_assign),
                    before: Some(sb.ready_to_assign),
                    after: Some(sa.ready_to_assign),
                    ..Row::default()
                }),
                warning: (sa.ready_to_assign < 0 && sb.ready_to_assign >= 0)
                    .then(|| t!("This would assign more than you have ready to assign.")),
                highlight,
                ..Card::default()
            })
        }
        Change::Edits { edits, rules } => {
            let by_id: std::collections::HashMap<&str, &Transaction> =
                before.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
            let was = Names::new(before);
            let mut rows = vec![];
            for e in edits {
                let Some(old) = by_id.get(e.id.as_str()) else { continue };
                let new = after.transactions.iter().find(|t| t.id == e.id).unwrap_or(old);
                // Each change as it was and as it will be.
                let mut parts = vec![];
                if e.category.is_some() {
                    let (from, to) = (was.category_label_shown(old), names.category_label_shown(new));
                    parts.push(if from == to || from.is_empty() { to } else { t!("{from} \u{2192} {to}", from, to) });
                }
                if e.payee.is_some() && new.payee != old.payee {
                    parts.push(t!("Payee: {from} \u{2192} {to}", from = old.payee, to = new.payee));
                }
                if e.memo.is_some() {
                    parts.push(if new.memo.is_empty() {
                        t!("Clear memo")
                    } else if old.memo.is_empty() {
                        t!("Memo: {memo}", memo = super::tools::truncate(&new.memo, 30))
                    } else {
                        t!("Memo: {from} \u{2192} {to}", from = super::tools::truncate(&old.memo, 20), to = super::tools::truncate(&new.memo, 30))
                    });
                }
                if let Some(c) = e.cleared {
                    parts.push(if c { t!("Uncleared \u{2192} Cleared") } else { t!("Cleared \u{2192} Uncleared") });
                }
                if e.approve {
                    parts.push(t!("Approve"));
                }
                if let Some(f) = &e.flag {
                    parts.push(f.as_ref().map_or_else(|| t!("Remove flag"), |f| flag_label(f)));
                }
                if e.splits.is_some() {
                    let said: Vec<String> = new.splits.iter().map(|s| format!("{} {}", names.category_shown(s.category_id.as_deref()), money(s.amount.abs()))).collect();
                    parts.push(t!("Split: {parts}", parts = said.join(comma())));
                }
                if e.date.is_some() && new.date != old.date {
                    parts.push(t!("Date: {from} \u{2192} {to}", from = short_date(&old.date), to = short_date(&new.date)));
                }
                if e.account.is_some() && new.account_id != old.account_id {
                    parts.push(t!("Account: {from} \u{2192} {to}", from = was.account(&old.account_id), to = names.account(&new.account_id)));
                }
                let rule = rules.iter().any(|r| new.payee.to_lowercase().contains(&r.matching.to_lowercase()));
                rows.push(Row {
                    label: format!("{} · {}", new.payee, short_date(&new.date)),
                    detail: Some(parts.join(" · ")),
                    amount: Some(new.amount),
                    before: e.amount.map(|_| old.amount),
                    after: e.amount.map(|_| new.amount),
                    badge: if e.unsure {
                        Some(t!("Check this"))
                    } else {
                        rule.then(|| t!("+ rule"))
                    },
                    tone: e.unsure.then(|| "warn".into()),
                    key: Some(format!("t:{}", e.id)),
                    edit: (e.category.is_some() || e.amount.is_some()).then(|| RowEdit {
                        category: e.category.is_some(),
                        category_id: new.splits.first().and_then(|s| s.category_id.clone()),
                        amount: e.amount.is_some(),
                    }),
                    ..Row::default()
                });
            }
            // Rules are rows of their own, to leave out apart from the edits they'd have made.
            rows.extend(rules.iter().map(|r| rule_row(r, &names)));
            let unsure = edits.iter().filter(|e| e.unsure).count();
            Ok(Card {
                kicker: t!("Proposal · Transactions"),
                rows,
                note: (unsure > 0).then(|| t!("{n|# is|# are} marked to check.", n = unsure)),
                highlight: Highlight { transactions: edits.iter().map(|e| e.id.clone()).collect(), ..Highlight::default() },
                ..Card::default()
            })
        }
        Change::Add { account, transactions, from_file } => {
            let mut rows = vec![];
            for n in transactions {
                let t = after.transactions.iter().find(|t| t.id == n.id).ok_or_else(|| t!("Missing new transaction"))?;
                if single.unwrap_or(transactions.len() == 1) {
                    if t.splits.is_empty() {
                        // A transfer inside the budget: one row named by the other account, with no category to choose.
                        rows.push(Row {
                            label: names.category_label_shown(t),
                            amount: Some(t.amount),
                            key: Some("s:0".into()),
                            edit: Some(RowEdit { amount: true, ..RowEdit::default() }),
                            ..Row::default()
                        });
                    }
                    for (i, s) in t.splits.iter().enumerate() {
                        rows.push(Row {
                            label: names.category_shown(s.category_id.as_deref()),
                            detail: s.extra.get("memo").and_then(Value::as_str).map(str::to_owned),
                            amount: Some(s.amount),
                            key: Some(format!("s:{i}")),
                            edit: Some(RowEdit { category: true, category_id: s.category_id.clone(), amount: true }),
                            ..Row::default()
                        });
                    }
                } else {
                    rows.push(Row {
                        label: format!("{} · {}", t.payee, short_date(&t.date)),
                        detail: Some(names.category_label_shown(t)),
                        amount: Some(t.amount),
                        key: Some(format!("t:{}", n.id)),
                        edit: Some(RowEdit {
                            category: t.splits.len() == 1 && t.transfer_account_id.is_none(),
                            category_id: (t.splits.len() == 1).then(|| t.splits[0].category_id.clone()).flatten(),
                            amount: true,
                        }),
                        ..Row::default()
                    });
                }
            }
            let mut stats = vec![];
            if let (Some(true), [t]) = (single, &transactions[..]) {
                // A transfer with no payee given is named by the other account, as the register names it.
                let payee = match &t.transfer {
                    Some(other) if t.payee.is_empty() => t!("Transfer: {account}", account = names.account(other)),
                    _ => t.payee.clone(),
                };
                stats.push(Stat { label: t!("Payee"), text: Some(payee), amount: None });
                stats.push(Stat { label: t!("Date"), text: Some(short_date(&t.date)), amount: None });
                stats.push(Stat { label: t!("Amount"), text: None, amount: Some(t.amount) });
            }
            Ok(Card {
                kicker: t!("Proposal · {account}", account = names.account(account)),
                rows,
                stats,
                warning: from_file.then(|| t!("Read from a file. Check the amounts.")),
                highlight: Highlight { transactions: transactions.iter().map(|n| n.id.clone()).collect(), ..Highlight::default() },
                ..Card::default()
            })
        }
        Change::Payees { renames, rules, removed } => {
            let mut rows = vec![];
            for r in renames {
                let count = before.transactions.iter().filter(|t| t.payee == r.from).count();
                rows.push(Row {
                    label: t!("{from} → {to}", from = r.from, to = r.to),
                    detail: Some(t!("{n|# transaction|# transactions}", n = count)),
                    key: Some(format!("p:{}", r.from)),
                    ..Row::default()
                });
            }
            for r in rules {
                rows.push(rule_row(r, &names));
            }
            // A rule taken away, as it reads now.
            let kept = before.extra.get("payeeRules").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            for id in removed {
                let Some(rule) = kept.iter().find(|r| r["id"] == json!(id)) else { continue };
                let mut parts = vec![];
                if let Some(payee) = rule["payee"].as_str().filter(|p| !p.is_empty()) {
                    parts.push(t!("rename to {payee}", payee));
                }
                if let Some(category) = rule["categoryId"].as_str() {
                    parts.push(names.category_shown(Some(category)));
                }
                rows.push(Row {
                    label: t!("Rule: payees containing \u{201c}{text}\u{201d}", text = rule["match"].as_str().unwrap_or_default()),
                    detail: (!parts.is_empty()).then(|| parts.join(" · ")),
                    badge: Some(t!("remove")),
                    key: Some(format!("x:{id}")),
                    ..Row::default()
                });
            }
            Ok(Card { kicker: t!("Proposal · Payees"), rows, highlight: Highlight { page: Some("payees".into()), ..Highlight::default() }, ..Card::default() })
        }
        Change::Accounts { ops } => {
            let was = Names::new(before);
            let mut rows = vec![];
            let mut warning = None;
            let today = engine::current_month();
            let balances = engine::calculate(before, &today).ok();
            for (i, op) in ops.iter().enumerate() {
                let key = Some(format!("a:{i}"));
                rows.push(match op {
                    AccountOp::Add { name, account_type, opening_balance, credit_limit, .. } => {
                        let mut parts = vec![type_label(account_type)];
                        if let Some(limit) = credit_limit.filter(|limit| *limit > 0) {
                            parts.push(t!("limit {amount}", amount = money(limit)));
                        }
                        Row { label: t!("New account: {name}", name), detail: Some(parts.join(" · ")), amount: Some(*opening_balance), badge: Some(t!("new")), key, ..Row::default() }
                    }
                    AccountOp::Rename { id, name } => Row { label: t!("{from} → {to}", from = was.account(id), to = name), detail: Some(t!("rename")), key, ..Row::default() },
                    AccountOp::Type { id, account_type } => {
                        let from = before.accounts.iter().find(|a| &a.id == id).and_then(|a| a.extra.get("accountType").and_then(Value::as_str)).map(type_label);
                        let to = type_label(account_type);
                        Row { label: was.account(id), detail: Some(match from { Some(from) => t!("{from} → {to}", from, to), None => to }), key, ..Row::default() }
                    }
                    AccountOp::Close { id, closed } => {
                        // What's still in it when it closes: worth a look before it leaves the lists.
                        let balance = balances.as_ref().and_then(|s| s.accounts.iter().find(|a| &a.id == id)).map(|a| a.balance).filter(|b| *closed && *b != 0);
                        if balance.is_some() {
                            warning = Some(t!("An account closed with money in it still counts in your budget. Move the money out first, or check its balance."));
                        }
                        Row { label: was.account(id), amount: balance, badge: Some(if *closed { t!("close") } else { t!("reopen") }), tone: balance.map(|_| "warn".into()), key, ..Row::default() }
                    }
                    AccountOp::Limit { id, limit: Some(limit) } => Row { label: was.account(id), detail: Some(t!("credit limit")), amount: Some(*limit), key, ..Row::default() },
                    AccountOp::Limit { id, limit: None } => Row { label: was.account(id), badge: Some(t!("remove limit")), key, ..Row::default() },
                    AccountOp::Opening { id, amount } => {
                        let from = before.accounts.iter().find(|a| &a.id == id).map(|a| a.opening_balance);
                        Row { label: was.account(id), detail: Some(t!("starting balance")), amount: Some(*amount), before: from, after: Some(*amount), key, ..Row::default() }
                    }
                });
            }
            Ok(Card { kicker: t!("Proposal · Accounts"), rows, warning, highlight: Highlight { page: Some("accounts".into()), ..Highlight::default() }, ..Card::default() })
        }
        Change::Categories { ops } => {
            let was = Names::new(before);
            let mut rows = vec![];
            let mut touched = vec![];
            let mut deleting = false;
            for (i, op) in ops.iter().enumerate() {
                let key = Some(format!("g:{i}"));
                let name = |id: &str| names.category(Some(id));
                rows.push(match op {
                    CategoryOp::Add { name, group, .. } => Row { label: t!("New category: {name}", name), detail: Some(group.clone()), key, ..Row::default() },
                    CategoryOp::Rename { id, name } => Row { label: t!("{from} → {to}", from = was.category(Some(id)), to = name), detail: Some(t!("rename")), key, ..Row::default() },
                    CategoryOp::Move { id, group } => {
                        let from = before.categories.iter().find(|c| &c.id == id).map_or_else(String::new, |c| c.group.clone());
                        Row { label: name(id), detail: Some(t!("{from} → {to}", from, to = group)), key, ..Row::default() }
                    }
                    CategoryOp::Hide { id, hidden } => Row { label: name(id), badge: Some(if *hidden { t!("hide") } else { t!("show") }), key, ..Row::default() },
                    CategoryOp::RenameGroup { from, to } => Row { label: t!("Group: {from} → {to}", from, to), detail: Some(t!("rename")), key, ..Row::default() },
                    CategoryOp::Target { id, amount: Some(amount), kind, by, .. } => Row {
                        label: name(id),
                        detail: Some(match by.as_ref().filter(|_| kind == "byDate") {
                            Some(date) => t!("Target: {kind}, {date}", kind = target_label(kind), date = short_date(date)),
                            None => t!("Target: {kind}", kind = target_label(kind)),
                        }),
                        amount: Some(*amount),
                        key,
                        ..Row::default()
                    },
                    CategoryOp::Target { id, amount: None, .. } => Row { label: name(id), badge: Some(t!("remove target")), key, ..Row::default() },
                    CategoryOp::Delete { id, replacement } => {
                        deleting = true;
                        Row {
                            label: was.category(Some(id)),
                            detail: Some(t!("Its transactions and assigned money go to {category}", category = was.category_shown(replacement.as_deref()))),
                            badge: Some(t!("delete")),
                            tone: Some("warn".into()),
                            key,
                            ..Row::default()
                        }
                    }
                });
                if let CategoryOp::Rename { id, .. } | CategoryOp::Move { id, .. } | CategoryOp::Hide { id, .. } | CategoryOp::Target { id, .. } | CategoryOp::Add { id, .. } = op {
                    if !touched.contains(id) {
                        touched.push(id.clone());
                    }
                }
            }
            // One that's deleted isn't there to show afterwards.
            touched.retain(|id| after.categories.iter().any(|c| &c.id == id));
            Ok(Card {
                kicker: t!("Proposal · Categories"),
                rows,
                warning: deleting.then(|| t!("A deleted category leaves the budget, with its history moved where the card says. Undo brings it back while this is the budget's latest change.")),
                highlight: Highlight { categories: touched, ..Highlight::default() },
                ..Card::default()
            })
        }
        Change::Schedules { ops } => {
            let existing = crate::schedules::read(before).unwrap_or_default();
            let mut rows = vec![];
            for (i, op) in ops.iter().enumerate() {
                let key = Some(format!("h:{i}"));
                let of = |id: &str| existing.iter().find(|s| s.id == id).ok_or_else(|| t!("A schedule in this proposal was deleted."));
                // A schedule by name: its payee, or for a transfer, which has none, the other account.
                let who = |s: &crate::schedules::Schedule| if s.transaction.payee.is_empty() { names.category_label_shown(&s.transaction) } else { s.transaction.payee.clone() };
                // Which one, when two have the same payee: its account and how often it comes.
                let which = |s: &crate::schedules::Schedule| format!("{} · {}", names.account(&s.transaction.account_id), frequency_label(&s.frequency));
                rows.push(match op {
                    ScheduleOp::Add { schedule } => {
                        let s: crate::schedules::Schedule = serde_json::from_value(schedule.clone()).map_err(|e| t!("Invalid schedules: {error}", error = e))?;
                        // A transfer with no payee is named by its accounts, once: not again as its category.
                        let named = s.transaction.payee.is_empty();
                        let who = if named { names.category_label_shown(&s.transaction) } else { s.transaction.payee.clone() };
                        let from = short_date(&s.anchor_date);
                        Row {
                            label: format!("{} · {}", who, frequency_label(&s.frequency)),
                            detail: Some(if named { t!("from {date}", date = from) } else { t!("from {date} · {category}", date = from, category = names.category_label_shown(&s.transaction)) }),
                            amount: Some(s.transaction.amount),
                            badge: Some(t!("new")),
                            key,
                            ..Row::default()
                        }
                    }
                    ScheduleOp::Change { id, amount, payee, category, frequency, next_date } => {
                        let s = of(id)?;
                        let mut parts = vec![];
                        if let Some(payee) = payee {
                            parts.push(t!("Payee: {from} \u{2192} {to}", from = s.transaction.payee, to = payee));
                        }
                        if let Some(category) = category {
                            parts.push(t!("{from} \u{2192} {to}", from = names.category_label_shown(&s.transaction), to = names.category_shown(category.as_deref())));
                        }
                        if let Some(frequency) = frequency {
                            parts.push(t!("{from} \u{2192} {to}", from = frequency_label(&s.frequency), to = frequency_label(frequency)));
                        }
                        if let Some(date) = next_date {
                            parts.push(t!("next on {date}", date = short_date(date)));
                        }
                        Row {
                            label: who(s),
                            detail: Some(if parts.is_empty() { which(s) } else { parts.join(" · ") }),
                            amount: Some(amount.unwrap_or(s.transaction.amount)),
                            before: amount.map(|_| s.transaction.amount),
                            after: *amount,
                            key,
                            ..Row::default()
                        }
                    }
                    ScheduleOp::Pause { id, paused } => {
                        let s = of(id)?;
                        Row { label: who(s), detail: Some(which(s)), amount: Some(s.transaction.amount), badge: Some(if *paused { t!("pause") } else { t!("resume") }), key, ..Row::default() }
                    }
                    ScheduleOp::Delete { id } => {
                        let s = of(id)?;
                        Row { label: who(s), detail: Some(which(s)), amount: Some(s.transaction.amount), badge: Some(t!("delete")), tone: Some("warn".into()), key, ..Row::default() }
                    }
                    ScheduleOp::Enter { id } | ScheduleOp::Skip { id } => {
                        let s = of(id)?;
                        let due = s.next_date.as_deref().map(short_date).unwrap_or_default();
                        Row {
                            label: format!("{} · {due}", who(s)),
                            detail: Some(which(s)),
                            amount: Some(s.transaction.amount),
                            badge: Some(if matches!(op, ScheduleOp::Enter { .. }) { t!("enter") } else { t!("skip") }),
                            key,
                            ..Row::default()
                        }
                    }
                });
            }
            Ok(Card { kicker: t!("Proposal · Scheduled"), rows, highlight: Highlight { page: Some("scheduled".into()), ..Highlight::default() }, ..Card::default() })
        }
        Change::Delete { ids } => {
            let was = Names::new(before);
            let rows: Vec<Row> = ids
                .iter()
                .filter_map(|id| before.transactions.iter().find(|t| &t.id == id))
                .map(|t| Row {
                    label: format!("{} · {}", t.payee, short_date(&t.date)),
                    detail: Some(format!("{} · {}", was.account(&t.account_id), was.category_label_shown(t))),
                    amount: Some(t.amount),
                    key: Some(format!("t:{}", t.id)),
                    ..Row::default()
                })
                .collect();
            Ok(Card {
                kicker: t!("Proposal · Delete"),
                rows,
                warning: Some(t!("These leave the budget. Undo brings them back while this is its latest change.")),
                highlight: Highlight { transactions: ids.clone(), ..Highlight::default() },
                ..Card::default()
            })
        }
        Change::Deposits { account, picks } => {
            let was = Names::new(before);
            let waiting = waiting(before, account)?;
            let mut rows = vec![];
            let mut touched = vec![];
            for p in picks {
                let Some(row) = waiting.iter().find(|r| r.id == p.row) else { continue };
                // What it becomes: the transaction it's matched to, a transfer with another
                // account, or an entry with no other side.
                let found = p.matching.as_ref().and_then(|id| {
                    let own = row.candidate_details.iter().find(|c| c.id == *id).map_or(id.as_str(), |c| c.transaction_id.as_str());
                    before.transactions.iter().find(|t| t.id == own)
                });
                let other = row.transfer_account_id.as_ref().or(p.other.as_ref());
                let detail = match (found, other) {
                    (Some(t), _) if t.account_id != *account && t.transfer_account_id.as_deref() != Some(account.as_str()) => {
                        t!("Joins {payee} on {date} in {account} as a transfer", payee = t.payee, date = short_date(&t.date), account = was.account(&t.account_id))
                    }
                    (Some(t), _) => t!("Already in the budget on {date}: matched", date = short_date(&t.date)),
                    (None, Some(other)) if row.amount < 0 => t!("Transfer to {account}", account = was.account(other)),
                    (None, Some(other)) => t!("Transfer from {account}", account = was.account(other)),
                    (None, None) => t!("Added with no other account"),
                };
                touched.push(found.map_or_else(|| row.id.clone(), |t| t.id.clone()));
                rows.push(Row {
                    label: format!("{} · {}", if row.memo.is_empty() { row.payee.as_str() } else { row.memo.as_str() }, short_date(&row.date)),
                    detail: Some(detail),
                    amount: Some(row.amount),
                    // The budget keeps its own figure for a match made in another currency.
                    badge: found.filter(|t| t.amount.abs() != row.amount.abs()).map(|t| t!("{amount} in the budget", amount = money(t.amount.abs()))),
                    key: Some(format!("d:{}", row.id)),
                    ..Row::default()
                });
            }
            Ok(Card {
                kicker: t!("Proposal · {account}", account = names.account(account)),
                rows,
                note: Some(t!("Money you moved, as Interactive Brokers listed it. In the budget it counts as money put in or taken out, not as a gain or a loss.")),
                highlight: Highlight { transactions: touched, ..Highlight::default() },
                ..Card::default()
            })
        }
        Change::Holdings { account, snapshot } => {
            // As the budget would keep them: in its own currency, a broker's cash worked out.
            let after = investments::record(before.clone(), account, snapshot.clone())?;
            let held = investments::find(&after, account).ok_or_else(|| t!("Account not found."))?;
            let listed = snapshot.as_of == held.as_of;
            let mut rows: Vec<Row> = vec![];
            if listed {
                for p in &held.positions {
                    let figures = if p.quantity.is_empty() || p.price.is_empty() { String::new() } else { format!("{} × {}", p.quantity, p.price) };
                    let named = if p.name.is_empty() { "" } else { p.symbol.as_str() };
                    let detail = [named, figures.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
                    rows.push(Row {
                        label: if p.name.is_empty() { p.symbol.clone() } else { p.name.clone() },
                        detail: (!detail.is_empty()).then_some(detail),
                        amount: Some(p.value),
                        badge: p.cost.map(|cost| t!("cost {amount}", amount = money(cost))),
                        key: Some(holding_key(&p.symbol, &p.name)),
                        ..Row::default()
                    });
                }
                rows.extend(held.cash.iter().map(|c| Row { label: t!("Cash"), amount: Some(c.value), ..Row::default() }));
            }
            let value = held.values.iter().find(|(day, _)| *day == snapshot.as_of).map_or(held.total, |(_, value)| *value);
            Ok(Card {
                kicker: t!("Proposal · {account}", account = names.account(account)),
                rows,
                total: Some(Row { label: t!("Value on {date}", date = short_date(&snapshot.as_of)), amount: Some(value), ..Row::default() }),
                note: Some(t!("The account's balance follows this value. What it changes by beyond the money you put in or take out is recorded as Market change.")),
                ..Card::default()
            })
        }
        Change::Notes { add, remove } => {
            let row = |(i, note): (usize, &String), sign: char, badge: String| Row { label: note.clone(), badge: Some(badge), key: Some(format!("n:{sign}{i}")), ..Row::default() };
            let mut rows: Vec<Row> = add.iter().enumerate().map(|n| row(n, '+', t!("remember"))).collect();
            rows.extend(remove.iter().enumerate().map(|n| row(n, '-', t!("forget"))));
            Ok(Card {
                kicker: t!("Proposal · Notes"),
                rows,
                note: Some(t!("Kept with this budget and sent to the assistant with every message. You can read and change them in the assistant's settings.")),
                ..Card::default()
            })
        }
    }
}

fn touches(m: &Move, category: &str) -> bool {
    m.from.as_deref() == Some(category) || m.to.as_deref() == Some(category)
}

fn rule_row(r: &Rule, names: &Names) -> Row {
    let mut parts = vec![];
    if !r.payee.is_empty() {
        parts.push(t!("rename to {payee}", payee = r.payee));
    }
    if r.category.is_some() {
        parts.push(names.category_shown(r.category.as_deref()));
    }
    Row {
        label: t!("New rule: payees containing \u{201c}{text}\u{201d}", text = r.matching),
        detail: (!parts.is_empty()).then(|| parts.join(" · ")),
        badge: Some(t!("rule")),
        key: Some(format!("r:{}", r.id)),
        ..Row::default()
    }
}
/// A flag as a card names it: "Red flag".
fn flag_label(color: &str) -> String {
    match color {
        "red" => t!("Red flag"),
        "orange" => t!("Orange flag"),
        "yellow" => t!("Yellow flag"),
        "green" => t!("Green flag"),
        "blue" => t!("Blue flag"),
        "purple" => t!("Purple flag"),
        other => t!("{color} flag", color = capitalize(other)),
    }
}
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// What a holding's row on a card is known by: its symbol, or its name when it has none.
fn holding_key(symbol: &str, name: &str) -> String {
    format!("p:{}", if symbol.is_empty() { name } else { symbol })
}
fn short_date(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map_or_else(|_| date.to_owned(), crate::i18n::day_month)
}

/// A proposal to open the import review with converted rows.
#[allow(clippy::too_many_arguments)]
pub fn build_import(
    account: &str,
    account_name: &str,
    source: &str,
    rows: Vec<ImportRow>,
    expected: Expected,
    skipped: Vec<String>,
    mapped: bool,
    budget: &Budget,
) -> Result<Proposal, String> {
    let file = ImportFile { account: account.into(), source: source.into(), rows };
    let outflow: i64 = file.rows.iter().filter(|r| r.amount < 0).map(|r| -r.amount).sum();
    let inflow: i64 = file.rows.iter().filter(|r| r.amount > 0).map(|r| r.amount).sum();
    let first = file.rows.iter().map(|r| r.date.as_str()).min().unwrap_or_default();
    let last = file.rows.iter().map(|r| r.date.as_str()).max().unwrap_or_default();
    let preview = bank_import::preview(budget, account, &file.csv()?, "csv", "ymd", false)?;
    let duplicates = preview.iter().filter(|r| r.duplicate).count();
    let matches = preview.iter().filter(|r| !r.duplicate && !r.candidates.is_empty()).count();
    let mut problems = vec![];
    if let Some(n) = expected.count.filter(|n| *n != file.rows.len()) {
        problems.push(t!("{expected} rows expected, {found} found", expected = n, found = file.rows.len()));
    }
    if let Some(x) = expected.outflow.filter(|x| *x != outflow) {
        problems.push(t!("money out {expected} expected, {found} found", expected = money(x), found = money(outflow)));
    }
    if let Some(x) = expected.inflow.filter(|x| *x != inflow) {
        problems.push(t!("money in {expected} expected, {found} found", expected = money(x), found = money(inflow)));
    }
    let checked = expected.count.is_some() || expected.outflow.is_some() || expected.inflow.is_some();
    let check = if checked {
        Some(if problems.is_empty() {
            (true, t!("Totals match the statement"))
        } else {
            (false, t!("Doesn't match the statement: {problems}", problems = problems.join(list_separator())))
        })
    } else if mapped {
        Some((true, t!("Every row converted from the sheet's own columns")))
    } else {
        None
    };
    let mut notes = vec![];
    if duplicates + matches > 0 {
        let mut parts = vec![];
        if duplicates > 0 {
            parts.push(t!("{n|# looks like a duplicate|# look like duplicates}", n = duplicates));
        }
        if matches > 0 {
            parts.push(t!("{n|# matches an existing entry|# match existing entries}", n = matches));
        }
        notes.push(t!("In the review: {parts}.", parts = parts.join(comma())));
    } else {
        notes.push(t!("The import review shows each row before anything is added."));
    }
    if !skipped.is_empty() {
        let shown: Vec<_> = skipped.iter().take(4).cloned().collect();
        let rows = format!("{}{}", shown.join(list_separator()), if skipped.len() > 4 { "…" } else { "" });
        notes.push(t!("Left out {n|# row|# rows}: {rows}.", n = skipped.len(), rows));
    }
    let card = Card {
        kicker: t!("Import file · {account}", account = account_name),
        rows: vec![],
        stats: vec![
            Stat { label: t!("Dates"), text: Some(format!("{} – {}", short_date(first), short_date(last))), amount: None },
            Stat { label: t!("Outflow"), text: None, amount: Some(outflow) },
            Stat { label: t!("Inflow"), text: None, amount: Some(inflow) },
        ],
        check,
        warning: (!mapped).then(|| t!("Read by the assistant. Check the amounts in the review.")),
        note: Some(notes.join(" ")),
        ..Card::default()
    };
    let title = t!("{n|# transaction|# transactions} ready to review", n = file.rows.len());
    let mut summary = summary(&title, &card);
    summary["duplicates"] = json!(duplicates);
    summary["matchesExisting"] = json!(matches);
    summary["skippedRows"] = json!(skipped);
    Ok(Proposal {
        id: new_id("p"),
        title,
        kind: "import".into(),
        status: Status::Proposed,
        change: None,
        import: Some(file),
        report: None,
        workbook: None,
        saved: None,
        expected: None,
        card,
        summary,
        problem: None,
        fixes: None,
        review: None,
        bank_texts: None,
        ..Proposal::default()
    })
}

/// A question the assistant asks with its answers as buttons: the user's pick is their next
/// message. Kept as a card so it's still there when the conversation is opened again.
pub fn build_question(question: String, options: Vec<String>) -> Proposal {
    let rows: Vec<Row> = options.iter().enumerate().map(|(i, o)| Row { label: o.clone(), key: Some(format!("o:{i}")), ..Row::default() }).collect();
    let card = Card { kicker: t!("Question"), rows, ..Card::default() };
    Proposal {
        id: new_id("p"),
        summary: json!({ "question": question, "options": options }),
        title: question,
        kind: "question".into(),
        card,
        ..Proposal::default()
    }
}

/// Figures the assistant looked up, as a card to read at a glance: a row for each, a total
/// when it's a sum, and what the app can go to from it.
pub fn build_figures(title: String, period: Option<String>, rows: Vec<Row>, total: bool, highlight: Highlight) -> Proposal {
    let sum: i64 = rows.iter().filter_map(|r| r.amount).sum();
    let card = Card {
        kicker: t!("Figures"),
        stats: period.iter().map(|p| Stat { label: t!("Period"), text: Some(p.clone()), amount: None }).collect(),
        total: total.then(|| Row { label: t!("Total"), amount: Some(sum), ..Row::default() }),
        rows,
        highlight,
        ..Card::default()
    };
    let summary = summary(&title, &card);
    Proposal { id: new_id("p"), title, kind: "figures".into(), card, summary, ..Proposal::default() }
}

/// A place in the app the assistant points to: a card whose Show goes there, and which the
/// desktop goes to as it arrives.
pub fn build_show(title: String, detail: Option<String>, highlight: Highlight) -> Proposal {
    let card = Card { kicker: t!("In the app"), note: detail, highlight, ..Card::default() };
    let summary = json!({ "title": title });
    Proposal { id: new_id("p"), title, kind: "show".into(), card, summary, ..Proposal::default() }
}

/// A card for fixes to a bank file being imported: each fix, with why.
pub fn build_fix(fixes: crate::bank_statement::Fixes, rows: Vec<Row>, note: Option<String>) -> Proposal {
    let count = fixes.fields.len() + fixes.include.len() + fixes.structure.is_some() as usize;
    let title = t!("{n|# fix|# fixes} for the import", n = count);
    let card = Card { kicker: t!("Import fixes"), rows, note, ..Card::default() };
    let summary = summary(&title, &card);
    Proposal {
        id: new_id("p"),
        title,
        kind: "fix".into(),
        status: Status::Proposed,
        change: None,
        import: None,
        report: None,
        workbook: None,
        saved: None,
        expected: None,
        card,
        summary,
        problem: None,
        fixes: Some(fixes),
        review: None,
        bank_texts: None,
        ..Proposal::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assistant::tools::tests::sample;

    #[test]
    fn covering_overspending_shows_before_and_after() {
        let b = sample();
        let change = Change::Moves {
            month: "2026-10".into(),
            moves: vec![Move { from: None, to: Some("dining".into()), amount: 24000 }],
        };
        let p = build(change, "Cover dining".into(), &b).unwrap();
        assert_eq!(p.card.rows[0].label, "Dining out");
        assert_eq!(p.card.rows[0].before, Some(-24000));
        assert_eq!(p.card.rows[0].after, Some(0));
        assert_eq!(p.card.total.as_ref().unwrap().amount, Some(-24000));
        assert_eq!(p.card.highlight.categories, vec!["dining".to_string()]);
    }

    #[test]
    fn applying_again_on_the_same_budget_is_the_same_change() {
        let b = sample();
        let change = Change::Moves {
            month: "2026-10".into(),
            moves: vec![Move { from: None, to: Some("dining".into()), amount: 24000 }],
        };
        let p = build(change, "Cover dining".into(), &b).unwrap();
        match recheck(&p, &b) {
            Recheck::Same(patch) => {
                let mut after = b.clone();
                patch.apply(&mut after);
                assert_eq!(engine::calculate(&after, "2026-10").unwrap().categories.iter().find(|c| c.id == "dining").unwrap().available, 0);
            }
            Recheck::Changed(_) => panic!("expected the same change"),
        }
    }

    #[test]
    fn an_edit_to_the_same_row_makes_the_proposal_out_of_date() {
        let b = sample();
        let change = Change::Edits {
            edits: vec![Edit {
                id: "t2".into(),
                amount: None,
                previous_amount: None,
                category: Some(Some("coffee".into())),
                payee: None,
                memo: None,
                cleared: None,
                approve: true,
                flag: None,
                unsure: false,
                ..Default::default()
            }],
            rules: vec![Rule { id: "r1".into(), matching: "bakery".into(), payee: String::new(), category: Some("coffee".into()) }],
        };
        let p = build(change, "Categorize".into(), &b).unwrap();
        assert_eq!(p.card.rows[0].badge.as_deref(), Some("+ rule"));
        let mut edited = b.clone();
        edited.transactions[1].memo = "changed".into();
        assert!(matches!(recheck(&p, &edited), Recheck::Changed(_)));
        assert!(matches!(recheck(&p, &b), Recheck::Same(_)));
    }

    #[test]
    fn a_new_receipt_keeps_its_id_and_splits() {
        let b = sample();
        let change = Change::Add {
            account: "checking".into(),
            transactions: vec![NewTransaction {
                id: "new1".into(),
                date: "2026-10-15".into(),
                payee: "Corner Market".into(),
                memo: String::new(),
                amount: -18640,
                cleared: false,
                splits: vec![(Some("groceries".into()), -14290, String::new()), (Some("dining".into()), -4350, String::new())],
                ..Default::default()
            }],
            from_file: true,
        };
        let p = build(change, "Receipt".into(), &b).unwrap();
        assert_eq!(p.card.rows.len(), 2);
        assert!(p.card.warning.is_some());
        let Recheck::Same(patch) = recheck(&p, &b) else { panic!() };
        // It's added when it's applied; that time isn't part of what was proposed.
        let mut later = patch.clone();
        let new = &mut later.transactions.as_mut().unwrap().upsert[0];
        assert!(new.created_at().is_some());
        new.set_created_at("2099-01-01T00:00:00.000Z");
        assert_eq!(normalize(&later), normalize(&patch));
        let mut after = b.clone();
        patch.apply(&mut after);
        assert!(after.transactions.iter().any(|t| t.id == "new1" && t.splits.len() == 2));
        // Once applied, applying again can't add it twice.
        assert!(matches!(recheck(&p, &after), Recheck::Changed(ref r) if r.status == Status::Failed));
    }

    #[test]
    fn imports_check_totals_against_the_statement() {
        let b = sample();
        let rows = vec![
            ImportRow { date: "2026-10-01".into(), payee: "Salary".into(), memo: String::new(), amount: 500000, transfer_account_id: None },
            ImportRow { date: "2026-10-03".into(), payee: "Bistro".into(), memo: String::new(), amount: -124000, transfer_account_id: None },
        ];
        let p = build_import(
            "checking",
            "Everyday",
            "statement.xlsx",
            rows.clone(),
            Expected { count: Some(2), outflow: Some(124000), inflow: Some(500000) },
            vec![],
            true,
            &b,
        )
        .unwrap();
        assert_eq!(p.card.check, Some((true, "Totals match the statement".into())));
        let bad = build_import("checking", "Everyday", "s", rows, Expected { count: Some(3), ..Expected::default() }, vec![], false, &b).unwrap();
        assert!(!bad.card.check.unwrap().0);
        assert!(p.import.unwrap().csv().unwrap().starts_with("Date,Payee,Memo,Amount"));
    }

    fn skip(keys: &[&str]) -> Revision {
        Revision { skip: keys.iter().map(|k| k.to_string()).collect(), set: vec![] }
    }
    fn row<'a>(p: &'a Proposal, key: &str) -> &'a Row {
        p.card.rows.iter().find(|r| r.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no row {key}"))
    }
    fn applied(p: &Proposal, b: &Budget) -> Budget {
        let Recheck::Same(patch) = recheck(p, b) else { panic!("expected the same change") };
        let mut after = b.clone();
        patch.apply(&mut after);
        after
    }

    #[test]
    fn a_category_left_out_of_budget_moves_keeps_what_it_has_and_another_gets_another_amount() {
        let b = sample();
        let moves = vec![
            Move { from: None, to: Some("dining".into()), amount: 24000 },
            Move { from: None, to: Some("groceries".into()), amount: 30000 },
            Move { from: Some("coffee".into()), to: Some("dining".into()), amount: 5000 },
        ];
        let p = build(Change::Moves { month: "2026-10".into(), moves }, "Cover October".into(), &b).unwrap();
        // Every category the change touches, each named; one moved to from two places can't take an amount of its own.
        assert_eq!(p.card.rows.len(), 3);
        assert_eq!(row(&p, "c:dining").amount, Some(29000));
        assert!(row(&p, "c:dining").edit.is_none());
        assert!(row(&p, "c:coffee").edit.as_ref().is_some_and(|e| e.amount));
        let revision = Revision {
            skip: vec!["c:groceries".into()],
            set: vec![RowSet { key: "c:coffee".into(), amount: Some(-2000), ..RowSet::default() }],
        };
        let q = revise(&p, revision.clone(), &b).unwrap();
        assert!(row(&q, "c:groceries").skipped);
        assert_eq!(row(&q, "c:groceries").amount, Some(30000));
        assert!(row(&q, "c:coffee").edited);
        assert_eq!(row(&q, "c:coffee").amount, Some(-2000));
        assert_eq!(row(&q, "c:dining").amount, Some(26000));
        assert_eq!(q.card.total.as_ref().unwrap().amount, Some(-24000));
        let after = applied(&q, &b);
        let month = engine::calculate(&after, "2026-10").unwrap();
        let assigned = |id: &str| month.categories.iter().find(|c| c.id == id).unwrap().assigned;
        assert_eq!((assigned("dining"), assigned("coffee"), assigned("groceries")), (126000, 18000, 0));
        // A category moved to from two places can't be given an amount.
        let two = Revision { set: vec![RowSet { key: "c:dining".into(), amount: Some(1000), ..RowSet::default() }], ..revision };
        assert!(revise(&q, two, &b).unwrap_err().contains("more than one place"));
        // Choosing again starts from the assistant's own: the category left out comes back.
        let back = revise(&q, Revision::default(), &b).unwrap();
        assert!(back.review.is_none());
        assert_eq!(back.change, p.change);
        assert!(back.card.rows.iter().all(|r| !r.skipped && !r.edited));
    }

    #[test]
    fn auto_assign_given_an_amount_becomes_moves_from_ready_to_assign() {
        let b = sample();
        let change = Change::AutoAssign { month: "2026-10".into(), method: "underfunded".into(), categories: vec!["dining".into(), "groceries".into()] };
        let p = build(change, "Fund October".into(), &b).unwrap();
        let first = p.card.rows[0].key.clone().unwrap();
        let q = revise(&p, Revision { set: vec![RowSet { key: first.clone(), amount: Some(1234), ..RowSet::default() }], ..Revision::default() }, &b).unwrap();
        assert!(matches!(q.change, Some(Change::Moves { .. })));
        assert_eq!(row(&q, &first).amount, Some(1234));
        assert_eq!(q.card.rows.len(), p.card.rows.len());
    }

    #[test]
    fn edits_show_what_changes_and_can_be_left_out_or_given_another_category() {
        let b = sample();
        let change = Change::Edits {
            edits: vec![
                Edit { id: "t1".into(), amount: None, previous_amount: None, category: None, payee: None, memo: Some("team lunch".into()), cleared: None, approve: false, flag: None, unsure: false, ..Default::default() },
                Edit { id: "t2".into(), amount: None, previous_amount: None, category: Some(Some("coffee".into())), payee: Some("Bakery".into()), memo: None, cleared: None, approve: true, flag: None, unsure: true, ..Default::default() },
            ],
            rules: vec![Rule { id: "r1".into(), matching: "bakery".into(), payee: String::new(), category: Some("coffee".into()) }],
        };
        let p = build(change, "Categorize".into(), &b).unwrap();
        // Before and after, and the rule as a row of its own.
        assert_eq!(row(&p, "t:t2").detail.as_deref(), Some("Uncategorized \u{2192} Coffee · Payee: Corner Bakery \u{2192} Bakery · Approve"));
        assert_eq!(row(&p, "t:t1").detail.as_deref(), Some("Memo: team lunch"));
        assert!(row(&p, "t:t1").edit.is_none());
        let unsupported = Revision {
            set: vec![RowSet { key: "t:t1".into(), amount: Some(-120000), ..RowSet::default() }],
            ..Revision::default()
        };
        assert!(revise(&p, unsupported, &b).unwrap_err().contains("doesn't propose an amount change"));
        assert_eq!(row(&p, "t:t2").edit.as_ref().unwrap().category_id.as_deref(), Some("coffee"));
        assert_eq!(row(&p, "r:r1").badge.as_deref(), Some("rule"));
        let revision = Revision {
            skip: vec!["t:t1".into(), "r:r1".into()],
            set: vec![RowSet { key: "t:t2".into(), category: Some(Some("groceries".into())), ..RowSet::default() }],
        };
        let q = revise(&p, revision, &b).unwrap();
        let Some(Change::Edits { edits, rules }) = &q.change else { panic!() };
        assert_eq!((edits.len(), rules.len()), (1, 0));
        assert_eq!(edits[0].category, Some(Some("groceries".into())));
        // Chosen by the user: nothing left to check.
        assert!(!edits[0].unsure);
        assert!(row(&q, "t:t1").skipped && row(&q, "r:r1").skipped);
        assert!(row(&q, "t:t2").edited);
        assert!(row(&q, "t:t2").detail.as_deref().unwrap().starts_with("Uncategorized \u{2192} Groceries"));
        // The row's category to change from is the user's, so the assistant's can be chosen again.
        assert_eq!(row(&q, "t:t2").edit.as_ref().unwrap().category_id.as_deref(), Some("groceries"));
        assert_eq!(q.choices().as_deref(), Some("2 of 3 left out, 1 changed by the user"));
        assert_eq!(q.summary["rows"][0]["leftOutByUser"], json!(true));
        let after = applied(&q, &b);
        let t2 = after.transactions.iter().find(|t| t.id == "t2").unwrap();
        assert_eq!(t2.splits[0].category_id.as_deref(), Some("groceries"));
        assert_eq!(after.transactions.iter().find(|t| t.id == "t1").unwrap().memo, "");
        // Ready to Assign is a category to give, too.
        let ready = Revision { set: vec![RowSet { key: "t:t2".into(), category: Some(None), ..RowSet::default() }], ..Revision::default() };
        let r = revise(&p, serde_json::from_value(serde_json::to_value(&ready).unwrap()).unwrap(), &b).unwrap();
        let Some(Change::Edits { edits, .. }) = &r.change else { panic!() };
        assert_eq!(edits[1].category, Some(None));
        assert_eq!(row(&r, "t:t2").edit.as_ref().unwrap().category_id, None);
    }

    #[test]
    fn splitting_an_existing_transaction_keeps_its_line_identity() {
        let mut b = sample();
        // The saved line carries a bank row, a stable leg and a memo of its own.
        let line = &mut b.transactions[0].splits[0];
        line.extra.insert("bankImportIds".into(), json!(["bank-1"]));
        line.extra.insert("legId".into(), json!("lg-1"));
        line.extra.insert("memo".into(), json!("dinner"));
        let parts = vec![(Some("coffee".into()), -4000, "tip".to_string()), (Some("dining".into()), -120000, String::new())];
        let p = build(Change::Edits {
            edits: vec![Edit { id: "t1".into(), splits: Some(parts), ..Default::default() }],
            rules: vec![],
        }, "Split the dinner".into(), &b).unwrap();
        let after = applied(&p, &b);
        let splits = &after.transactions[0].splits;
        assert_eq!(splits.len(), 2);
        // The dining part continues the dining line, wherever it stands: it keeps its identity.
        assert_eq!((splits[1].category_id.as_deref(), splits[1].amount), (Some("dining"), -120000));
        assert_eq!(splits[1].extra.get("bankImportIds"), Some(&json!(["bank-1"])));
        assert_eq!(splits[1].extra.get("legId"), Some(&json!("lg-1")));
        // A part says its own memo: none here.
        assert!(splits[1].extra.get("memo").is_none());
        // The new part starts clean, with its memo.
        assert_eq!((splits[0].category_id.as_deref(), splits[0].amount), (Some("coffee"), -4000));
        assert!(splits[0].extra.get("bankImportIds").is_none() && splits[0].extra.get("legId").is_none());
        assert_eq!(splits[0].extra.get("memo"), Some(&json!("tip")));
        // Applying it again on the same budget is the same change.
        assert!(matches!(recheck(&p, &b), Recheck::Same(_)));
    }

    fn amount_edit(b: &Budget, amount: i64) -> Proposal {
        build(Change::Edits {
            edits: vec![Edit {
                id: "t1".into(), amount: Some(amount), previous_amount: Some(b.transactions[0].amount),
                category: None, payee: None, memo: None, cleared: None, approve: false, flag: None, unsure: true,
                ..Default::default()
            }],
            rules: vec![],
        }, "Correct the amount".into(), b).unwrap()
    }

    #[test]
    fn existing_amount_edits_can_be_revised_and_left_out_without_losing_the_original() {
        let b = sample();
        let p = amount_edit(&b, -120000);
        let revision = Revision { set: vec![RowSet { key: "t:t1".into(), amount: Some(-119930), ..RowSet::default() }], ..Revision::default() };
        let q = revise(&p, revision, &b).unwrap();
        let shown = row(&q, "t:t1");
        assert_eq!((shown.before, shown.after, shown.amount), (Some(-124000), Some(-119930), Some(-119930)));
        assert!(shown.edit.as_ref().unwrap().amount && shown.edited);
        assert!(shown.badge.is_none());
        let after = applied(&q, &b);
        assert_eq!((after.transactions[0].amount, after.transactions[0].splits[0].amount), (-119930, -119930));
        let restore = revise(&q, Revision::default(), &b).unwrap();
        assert_eq!(applied(&restore, &b).transactions[0].amount, -120000);
        let skipped = revise(&q, skip(&["t:t1"]), &b).unwrap();
        assert!(skipped.expected.is_none() && row(&skipped, "t:t1").skipped);
        for amount in [0, i64::MAX] {
            let invalid = Revision { set: vec![RowSet { key: "t:t1".into(), amount: Some(amount), ..RowSet::default() }], ..Revision::default() };
            assert!(revise(&p, invalid, &b).is_err());
        }
    }

    #[test]
    fn an_amount_changed_since_the_proposal_cannot_be_silently_overwritten() {
        let b = sample();
        let p = amount_edit(&b, -120000);
        assert!(matches!(recheck(&p, &b), Recheck::Same(_)));
        let mut current = b.clone();
        current.transactions[0].amount = -125000;
        current.transactions[0].splits[0].amount = -125000;
        let Recheck::Changed(refreshed) = recheck(&p, &current) else { panic!("must not silently replace a later correction") };
        assert_eq!(refreshed.status, Status::Failed);
        assert!(refreshed.problem.unwrap().contains("different amount now"));
        assert!(revise(&p, Revision::default(), &current).is_err());
        // Already applied remains an ordinary handled proposal, not another change.
        let after = applied(&p, &b);
        let Recheck::Changed(again) = recheck(&p, &after) else { panic!("must not apply twice") };
        assert_eq!(again.status, Status::Failed);
        assert!(again.problem.unwrap().contains("already has these changes"));
    }

    #[test]
    fn changing_a_whole_transfer_across_the_budget_edge_keeps_its_category() {
        let mut b = sample();
        b.accounts.push(Account {
            id: "tracking".into(), name: "Tracking".into(), kind: AccountKind::Tracking,
            opening_balance: 0, archived: false, extra: Default::default(),
        });
        let transaction = &mut b.transactions[0];
        transaction.transfer_account_id = Some("tracking".into());
        transaction.transfer_status = Some(Cleared::Cleared);
        transaction.payee.clear();
        let p = amount_edit(&b, -120000);
        let after = applied(&p, &b);
        let t = &after.transactions[0];
        assert_eq!(t.transfer_account_id.as_deref(), Some("tracking"));
        assert_eq!((t.amount, t.splits[0].amount), (-120000, -120000));
        assert_eq!(t.splits[0].category_id.as_deref(), Some("dining"));
    }

    #[test]
    fn a_transaction_moved_to_another_account_takes_the_shape_that_account_gives_it() {
        let mut b = sample();
        b.accounts.push(Account {
            id: "tracking".into(), name: "Tracking".into(), kind: AccountKind::Tracking,
            opening_balance: 0, archived: false, extra: Default::default(),
        });
        let moved = |b: &Budget, id: &str, account: &str| {
            let change = Change::Edits { edits: vec![Edit { id: id.into(), account: Some(account.into()), ..Default::default() }], rules: vec![] };
            change.run(b.clone()).unwrap().transactions.into_iter().find(|t| t.id == id).unwrap()
        };
        // Spending moved into a tracking account has no category there.
        assert_eq!(b.transactions[0].splits[0].category_id.as_deref(), Some("dining"));
        let t = moved(&b, "t1", "tracking");
        assert_eq!((t.account_id.as_str(), t.splits.len(), t.splits[0].category_id.as_deref()), ("tracking", 1, None));
        // A transfer inside the budget has no parts. Moved so it crosses the budget's edge it has
        // one, in Unassigned; moved back inside, none again.
        let transfer = &mut b.transactions[1];
        transfer.transfer_account_id = Some("card".into());
        transfer.transfer_status = Some(Cleared::Uncleared);
        transfer.payee.clear();
        transfer.splits.clear();
        let id = transfer.id.clone();
        let amount = transfer.amount;
        let across = moved(&b, &id, "tracking");
        assert_eq!((across.splits.len(), across.splits[0].category_id.as_deref(), across.splits[0].amount), (1, None, amount));
        let mut wider = b.clone();
        wider.transactions[1] = across;
        assert!(moved(&wider, &id, "checking").splits.is_empty());
    }

    #[test]
    fn a_receipt_keeps_its_splits_named_by_place_and_takes_their_new_amounts() {
        let b = sample();
        let change = Change::Add {
            account: "checking".into(),
            transactions: vec![NewTransaction {
                id: "new1".into(),
                date: "2026-10-15".into(),
                payee: "Corner Market".into(),
                memo: String::new(),
                amount: -18640,
                cleared: false,
                splits: vec![(Some("groceries".into()), -14290, String::new()), (Some("dining".into()), -4350, String::new())],
                ..Default::default()
            }],
            from_file: true,
        };
        let p = build(change, "Receipt".into(), &b).unwrap();
        let q = revise(
            &p,
            Revision { skip: vec!["s:0".into()], set: vec![RowSet { key: "s:1".into(), amount: Some(-3000), category: Some(Some("coffee".into())) }] },
            &b,
        )
        .unwrap();
        assert!(row(&q, "s:0").skipped);
        assert_eq!(row(&q, "s:0").label, "Groceries");
        assert!(row(&q, "s:1").edited);
        assert_eq!((row(&q, "s:1").label.as_str(), row(&q, "s:1").amount), ("Coffee", Some(-3000)));
        assert_eq!(q.card.stats[2].amount, Some(-3000));
        let after = applied(&q, &b);
        let t = after.transactions.iter().find(|t| t.id == "new1").unwrap();
        assert_eq!((t.amount, t.splits.len()), (-3000, 1));
        // An amount of nothing is a row to leave out.
        let zero = Revision { set: vec![RowSet { key: "s:1".into(), amount: Some(0), ..RowSet::default() }], ..Revision::default() };
        assert!(revise(&p, zero, &b).unwrap_err().contains("leave it out"));
    }

    #[test]
    fn several_new_transactions_keep_their_rows_when_all_but_one_are_left_out() {
        let b = sample();
        let new = |id: &str, amount: i64| NewTransaction {
            id: id.into(),
            date: "2026-10-15".into(),
            payee: format!("Shop {id}"),
            memo: String::new(),
            amount,
            cleared: false,
            splits: vec![(Some("groceries".into()), amount, String::new())],
            ..Default::default()
        };
        let change = Change::Add { account: "checking".into(), transactions: vec![new("a", -1000), new("b", -2000)], from_file: false };
        let p = build(change, "Two".into(), &b).unwrap();
        let q = revise(&p, skip(&["t:a"]), &b).unwrap();
        assert_eq!(q.card.rows.iter().map(|r| r.key.clone().unwrap()).collect::<Vec<_>>(), ["t:a", "t:b"]);
        assert!(row(&q, "t:a").skipped && !row(&q, "t:b").skipped);
        assert!(q.card.stats.is_empty());
    }

    #[test]
    fn a_card_with_every_row_left_out_applies_nothing_until_one_is_chosen_again() {
        let b = sample();
        let change = Change::Payees {
            renames: vec![Rename { from: "Corner Bakery".into(), to: "Bakery".into() }],
            rules: vec![Rule { id: "r1".into(), matching: "bistro".into(), payee: "Bistro".into(), category: None }],
            removed: vec![],
        };
        let p = build(change, "Tidy payees".into(), &b).unwrap();
        let q = revise(&p, skip(&["p:Corner Bakery", "r:r1"]), &b).unwrap();
        assert!(q.card.rows.iter().all(|r| r.skipped));
        assert!(q.expected.is_none());
        let Recheck::Changed(r) = recheck(&q, &b) else { panic!() };
        assert_eq!(r.status, Status::Proposed);
        assert_eq!(r.problem.as_deref(), Some("Choose at least one change to apply."));
        // A budget changed since: the card is made again with what the user chose.
        let mut changed = b.clone();
        changed.transactions.push(Transaction { id: "t9".into(), payee: "Corner Bakery".into(), ..changed.transactions[1].clone() });
        let one = revise(&p, skip(&["r:r1"]), &b).unwrap();
        let Recheck::Changed(fresh) = recheck(&one, &changed) else { panic!() };
        assert!(row(&fresh, "r:r1").skipped);
        assert_eq!(row(&fresh, "p:Corner Bakery").detail.as_deref(), Some("3 transactions"));
        assert!(matches!(recheck(&fresh, &changed), Recheck::Same(_)));
    }

    #[test]
    fn fixes_for_an_import_are_left_out_or_given_another_amount() {
        use crate::bank_statement::{Field, FieldFix, Fixes, IncludeFix, Structure};
        let fixes = Fixes {
            structure: Some(Structure { flip_signs: true, ..Structure::default() }),
            fields: vec![FieldFix { line: "30".into(), line_version: 0, field: Field::Amount, from: "n/a".into(), to: "-12.40".into() }],
            include: vec![IncludeFix { line: "90".into(), line_version: 0, include: true }],
            ..Fixes::default()
        };
        let rows = vec![
            Row { label: fix_label("30", Field::Amount, "n/a", "-12.40"), amount: Some(-1240), key: Some(fix_key("30", Field::Amount)), edit: Some(RowEdit { amount: true, ..RowEdit::default() }), ..Row::default() },
            Row { label: "Line 90 · include it".into(), key: Some("i:90".into()), ..Row::default() },
            Row { label: "Purchases written as positive".into(), key: Some("x".into()), ..Row::default() },
        ];
        let p = build_fix(fixes, rows, None);
        let q = revise(
            &p,
            Revision { skip: vec!["i:90".into(), "x".into()], set: vec![RowSet { key: "f:30:amount".into(), amount: Some(-1500), ..RowSet::default() }] },
            &sample(),
        )
        .unwrap();
        let f = q.fixes.as_ref().unwrap();
        assert_eq!((f.fields[0].to.as_str(), f.include.len(), f.structure.is_none()), ("-15.00", 0, true));
        assert_eq!(q.card.rows[0].label, "Line 30 · amount: n/a \u{2192} -15.00");
        assert!(q.card.rows[0].edited && q.card.rows[1].skipped && q.card.rows[2].skipped);
        // Back to the assistant's own.
        let back = revise(&q, Revision::default(), &sample()).unwrap();
        assert_eq!(back.fixes, p.fixes);
        assert_eq!(back.card, p.card);
    }
}
