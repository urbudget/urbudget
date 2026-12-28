use crate::commands::Step;
use crate::domain::*;
use crate::edit_review::{Approval, Basis, Review};
use crate::format;
use crate::patch::{Collection, Keyed, Patch};
use crate::t;
use chrono::Utc;
use rusqlite::{
    params, params_from_iter, types::Value as SqlValue, Connection, TransactionBehavior,
};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

type Result<T> = std::result::Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let temporary = path.with_extension("json.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).map_err(error)?;
    file.write_all(bytes).map_err(error)?;
    file.sync_all().map_err(error)?;
    drop(file);
    std::fs::rename(temporary, path).map_err(error)
}

fn is_backup_name(name: &str) -> bool {
    let Some(stamp) = name.strip_prefix("budget-").and_then(|s| {
        s.strip_suffix(".sqlite3")
            .or_else(|| s.strip_suffix(".json"))
    }) else {
        return false;
    };
    let parts: Vec<_> = stamp.split('-').collect();
    (parts.len() == 2 || parts.len() == 3)
        && parts[0].len() == 8
        && parts[1].len() == 6
        && (parts.len() == 2 || parts[2].len() == 9)
        && parts.iter().all(|s| s.bytes().all(|b| b.is_ascii_digit()))
}

/// Extras that are kept for audit and export but never shown or edited in the UI.
/// They stay in the database and in exports; they are not sent to the window.
pub const HEAVY_EXTRAS: &[&str] = crate::audience::DEVICE;

/// Transaction fields the window never shows or edits: an import's own copy of each transaction
/// (YNAB's), most of an imported budget's size. They are left out of what the window receives
/// and put back on every transaction it sends (see `Cache::restore`).
pub const HIDDEN_FIELDS: &[&str] = &["source"];

fn has_hidden(t: &Transaction) -> bool {
    HIDDEN_FIELDS.iter().any(|k| t.extra.contains_key(*k))
}
/// Drops `t`'s hidden fields. The other extras are copied; the hidden ones never are.
fn hide(t: &mut Transaction) {
    let imported = t.extra.contains_key("source");
    // `remove` alone copies a shared map, even when the key isn't there.
    if t.extra.contains_key("hasImportSource") {
        t.extra.remove("hasImportSource");
    }
    if has_hidden(t) {
        t.extra = t
            .extra
            .iter()
            .filter(|(k, _)| !HIDDEN_FIELDS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect::<Map<_, _>>()
            .into();
    }
    if imported {
        t.extra.insert("hasImportSource".into(), Value::Bool(true));
    }
}
/// Remembers the extras of the transactions that have hidden fields, by id.
fn keep_hidden<'a>(
    kept: &mut HashMap<String, Extra>,
    transactions: impl IntoIterator<Item = &'a Transaction>,
) {
    for t in transactions {
        if has_hidden(t) {
            kept.insert(t.id.clone(), t.extra.clone());
        }
    }
}
/// Puts back the hidden fields the window left out of `t`, from the extras `kept` for it.
fn restore_hidden(t: &mut Transaction, kept: Option<&Extra>) {
    // A window-only hint, reconstructed from the actual import metadata on every read.
    if t.extra.contains_key("hasImportSource") {
        t.extra.remove("hasImportSource");
    }
    let Some(kept) = kept else {
        return;
    };
    for k in HIDDEN_FIELDS {
        if let (false, Some(v)) = (t.extra.contains_key(*k), kept.get(*k)) {
            t.extra.insert((*k).into(), v.clone());
        }
    }
}
/// Gives the transactions a command added (in `after`, not `before`) the time they were added,
/// when the command didn't. The window gets them in the command's patch, so it has the same time.
fn stamp_added(before: &Budget, after: &mut Budget) {
    let known: HashSet<&str> = before.transactions.iter().map(|t| t.id.as_str()).collect();
    let now = stamp_now();
    for t in &mut after.transactions {
        if t.created_at().is_none() && !known.contains(t.id.as_str()) {
            t.set_created_at(&now);
        }
    }
}
fn touches_heavy(p: &Patch) -> bool {
    p.extras.as_ref().is_some_and(|e| {
        HEAVY_EXTRAS
            .iter()
            .any(|k| e.set.contains_key(*k) || e.delete.iter().any(|d| d == k))
    })
}
/// The budget as the window receives it: without heavy extras or hidden transaction fields.
pub fn for_window(b: &Budget) -> Budget {
    let mut light = b.clone();
    for k in HEAVY_EXTRAS {
        light.extra.remove(*k);
    }
    light.transactions.iter_mut().for_each(hide);
    light
}
/// What a window receives of a change: no hidden fields, no heavy extras. The history keeps the
/// stored form: a hidden inverse on the undo stack would erase `source`.
pub fn for_window_patch(patch: &mut Patch) {
    if let Some(c) = &mut patch.transactions {
        c.upsert.iter_mut().for_each(hide);
    }
    if let Some(e) = &mut patch.extras {
        for k in HEAVY_EXTRAS {
            e.set.remove(*k);
            e.delete.retain(|d| d != k);
        }
        if e.set.is_empty() && e.delete.is_empty() {
            patch.extras = None;
        }
    }
}
fn serialize_light<S: Serializer>(b: &Budget, s: S) -> std::result::Result<S::Ok, S::Error> {
    for_window(b).serialize(s)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(serialize_with = "serialize_light")]
    pub budget: Budget,
    pub token: String,
    pub saved_at: String,
    pub database_path: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub token: String,
    /// The revision captured with this snapshot or save acknowledgement.
    #[serde(skip)]
    pub revision: i64,
    pub saved_at: String,
    pub database_path: String,
}
/// One committed edit. `patch` and `inverse` hold records as stored, with `source`.
#[derive(Debug)]
pub struct Edit {
    pub patch: Patch,
    pub inverse: Patch,
    pub status: Status,
}

/// A committed request can only replay its delta while it is still the head.
pub enum RequestReceipt {
    Current { patch: Box<Patch>, status: Status },
    Refresh,
}

fn day_context(month: &str, as_of: Option<&str>, day: &str) -> Result<crate::calendar::CalculationContext> {
    let context = crate::calendar::CalculationContext::new(month, day)?;
    if as_of.is_some_and(|m| m != context.as_of_month) {
        return Err(t!("Invalid calculation reference month."));
    }
    Ok(context)
}

/// Totals for the saved budget after a successful engine edit.
struct EditTotals {
    token: String,
    month: String,
    as_of: String,
    /// The calendar day they were seen on, when the edit sent one (day rules such as a loan
    /// minimum past due differ from one day to the next within a month).
    day: Option<String>,
    summary: Summary,
}

/// The totals an edit replies with: `month` as seen on the request's `day` when it sends one, so
/// day rules (a loan minimum past due, `effectiveTarget.overdue`) match the next full
/// `calculate`; else by its as-of month, as before. A day must be in the as-of month.
pub fn edit_totals(b: &Budget, month: &str, as_of: Option<&str>, day: Option<&str>) -> Result<Summary> {
    #[cfg(feature = "test-support")]
    let _profile = crate::test_support::sync_metrics::span("totals");
    match day {
        Some(day) => crate::engine::calculate_in(b, month, &day_context(month, as_of, day)?),
        None => match as_of {
            Some(reference) => crate::engine::calculate_at(b, month, reference),
            None => crate::engine::calculate(b, month),
        },
    }
}

/// Both paths submit the exact forward patch to the same review and commit.
/// A safe status delta needs just the old and new row, never a budget clone.
struct PreparedEdit {
    inverse: Option<Patch>,
    authored: Option<crate::ordered_edits::Action>,
    patch: Patch,
    candidate: Candidate,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Origin {
    User,
    Undo(i64),
    Withdraw(i64),
    Redo(i64),
    Schedule,
}

/// Exactly one scalar decision. Routing, amount and relationship changes
/// deliberately remain on the grouped executor.
#[derive(Clone, Copy)]
pub(crate) enum PostingField { Memo, Payee, Status }

enum Candidate {
    Budget(Box<Budget>),
    Posting { field: PostingField, index: usize, changed: Box<Transaction>, inverse: Box<Patch> },
}

mod incoming;
mod register;
pub use register::RegisterParent;
pub(crate) use incoming::access_stamp;
use incoming::Incoming;

/// The saved budget, without heavy extras. Every edit is made on a copy and committed at once.
struct Cache {
    register: Option<register::Base>,
    received: Incoming,
    totals: Option<EditTotals>,
    token: String,
    /// What the file holds. It's checked when it's read and before each commit, so a read of it
    /// never checks it again (`domain::known_valid`).
    persisted: Budget,
    heavy: Map<String, Value>,
    /// `heavy` serialized once as `"key":value,...`, spliced into extras writes.
    heavy_json: String,
    /// The extras of every transaction the window has received without its hidden fields, by
    /// id. Kept after a delete, so undoing one puts its fields back too.
    hidden: HashMap<String, Extra>,
    /// The budget schema the file says: `metadata.budget_schema`, 2 when the file has none.
    schema: u32,
    /// What the saved content requires (`format::required`): read once for a revision, then
    /// extended by each commit's patch, so an edit never reads the whole budget again for it.
    content: format::Requirement,
}
impl Cache {
    /// Keeps `budget` as the file now gives it: assignments come back in key order, and an Undo or
    /// Redo adds one at the end. The next edit is played on this copy and compared with its result
    /// in that order (`ordered_edits::Entry::resolve`).
    fn hold(&mut self, mut budget: Budget) {
        budget.assignments.sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
        self.persisted = budget;
    }
    /// Puts back the hidden fields the window left out of `t`.
    fn restore(&self, t: &mut Transaction) {
        restore_hidden(t, self.hidden.get(&t.id));
    }
    /// Restores the transactions in a patch from the window.
    fn restore_patch(&self, patch: &mut Patch) {
        if let Some(c) = &mut patch.transactions {
            for t in &mut c.upsert {
                self.restore(t);
            }
        }
    }
}

// A reviewed command may allocate fresh identities. Keep exactly its changes
// until the next attempt, without retaining a second copy of the ledger.
// commit_prepared still enforces the preview key, date, token and write fence.
struct ReviewedCommand {
    token: String,
    steps: Vec<Step>,
    linked: bool,
    key: String,
    patch: Patch,
    inverse: Patch,
    action: Option<crate::ordered_edits::Action>,
    schema: u32,
}

pub struct Store {
    pub(crate) connection: Connection,
    path: PathBuf,
    /// Budget id, part of every save token so a window can never commit into another budget.
    id: String,
    cache: Option<Cache>,
    /// Device-local policy shared by the library's open and background sync stores.
    backup_preferences: PathBuf,
    /// The approval of the edits committed inside `approved`: the key of the review the person saw.
    request: Option<(String,String)>,
    reviewed_command: Option<Box<ReviewedCommand>>,
    approval: Option<Approval>,
    reservation: Option<crate::sync_storage::RemoteIdentity>,
    /// The as-of day the review of an edit binds, while `edit_steps` runs.
    review_day: Option<String>,
    /// Set while a newer UrBudget's cloud copy holds this budget (`Budgets::update_hold`, plan
    /// 5.4): shared with the library, so a sync pass that finds such a copy stops every write at
    /// once, and the one that can read it again lets them through.
    update_hold: Option<crate::budgets::UpdateHold>,
}

/// Refuses a write while `hold` is set: this budget's copy here is behind a cloud copy only a
/// newer UrBudget can read, so nothing may change it. Checked before an edit and again under its
/// write transaction.
fn check_hold(hold: &Option<crate::budgets::UpdateHold>) -> Result<()> {
    if hold.as_ref().map(crate::budgets::UpdateHold::active).transpose()?.unwrap_or(false) {
        Err(format::newer_cloud_copy())
    } else {
        Ok(())
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct BackupPreferences {
    keep: usize,
}

/// All ordinary writers prepare the complete financial result before taking
/// the patch. History keeps the timestamps already present in its input.
pub(crate) fn prepare_local(before: &Budget, after: &mut Budget, stamp: bool) -> Result<Patch> {
    finalize_local(before, after, stamp)?;
    Ok(Patch::diff(before, after))
}

pub(crate) fn finalize_local(before: &Budget, after: &mut Budget, stamp: bool) -> Result<()> {
    crate::investments::settle(after);
    if stamp {
        stamp_added(before, after);
    }
    if stamp {
        crate::posting_facts::local(&before.transactions, &mut after.transactions, false)?;
    }
    crate::posting_facts::resume(after)?;
    crate::financial::edit(before, after)
}

fn split(mut budget: Budget) -> (Budget, Map<String, Value>) {
    let mut heavy = Map::new();
    for k in HEAVY_EXTRAS {
        if let Some(v) = budget.extra.remove(*k) {
            heavy.insert((*k).into(), v);
        }
    }
    (budget, heavy)
}
fn fragment(heavy: &Map<String, Value>) -> Result<String> {
    let s = serde_json::to_string(heavy).map_err(error)?;
    Ok(s[1..s.len() - 1].to_owned())
}
fn extras_json(extra: &Map<String, Value>, heavy_json: &str) -> Result<String> {
    let mut s = serde_json::to_string(extra).map_err(error)?;
    if !heavy_json.is_empty() {
        s.pop();
        if s.len() > 1 {
            s.push(',');
        }
        s.push_str(heavy_json);
        s.push('}');
    }
    Ok(s)
}
/// The revision part of a `{budget}:{revision}:{data_version}` token.
fn revision(token: &str) -> &str {
    token.split(':').nth(1).unwrap_or_default()
}
fn has_column(c: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut query = c.prepare(&format!("PRAGMA table_info({table})")).map_err(error)?;
    let names = query.query_map([], |r| r.get::<_, String>(1)).map_err(error)?;
    for name in names {
        if name.map_err(error)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}
/// A file's storage protocol (`user_version`) and budget schema, read in the caller's
/// transaction. A file without `metadata.budget_schema` is at the default schema.
fn versions(c: &Connection) -> Result<(u32, u32)> {
    use rusqlite::OptionalExtension;
    let storage: u32 = c.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(error)?;
    let schema = if has_column(c, "metadata", "budget_schema")? {
        c.query_row("SELECT budget_schema FROM metadata WHERE id=1", [], |r| r.get::<_, Option<u32>>(0))
            .optional()
            .map_err(error)?
            .flatten()
            .unwrap_or(format::DEFAULT_BUDGET_SCHEMA)
    } else {
        format::DEFAULT_BUDGET_SCHEMA
    };
    Ok((storage, schema))
}
/// Refuses a file this build can't write: storage protocol or budget schema newer than it knows.
pub(crate) fn check_versions(c: &Connection) -> Result<(u32, u32)> {
    let (storage, schema) = versions(c)?;
    format::check_storage(storage)?;
    format::check_schema(schema)?;
    Ok((storage, schema))
}
/// Moves the file to `schema` and its storage protocol, inside the caller's write transaction:
/// the schema in metadata, `user_version` and the triggers that fence older writers, together
/// with the edit that needs them, or none of it.
fn adopt(tx: &Connection, schema: u32) -> Result<()> {
    if !has_column(tx, "metadata", "budget_schema")? {
        tx.execute_batch(&format!(
            "ALTER TABLE metadata ADD COLUMN budget_schema INTEGER NOT NULL DEFAULT {}",
            format::DEFAULT_BUDGET_SCHEMA
        ))
        .map_err(error)?;
    }
    tx.execute("UPDATE metadata SET budget_schema=?1 WHERE id=1", [schema]).map_err(error)?;
    let storage = format::storage_protocol_for(schema);
    let current: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(error)?;
    if storage > current {
        crate::sync_storage::install_writer_floor(tx, storage)?;
        tx.pragma_update(None, "user_version", storage).map_err(error)?;
    }
    Ok(())
}
/// The records of a budget file as stored, at `schema`, before normalizing or validating.
fn read_rows(tx: &Connection, schema: u32) -> Result<Budget> {
    let (name, currency) = tx
        .query_row("SELECT name,currency FROM metadata WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(error)?;
    fn records<T: serde::de::DeserializeOwned>(c: &Connection, table: &str) -> Result<Vec<T>> {
        let mut stmt = c
            .prepare(&format!("SELECT data FROM {table} ORDER BY position"))
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(error)?;
        rows.map(|r| serde_json::from_str(&r.map_err(error)?).map_err(error))
            .collect()
    }
    let assignments = {
        let mut stmt = tx
            .prepare(
                "SELECT a.month,a.category_id,a.amount,COALESCE(e.data,'{}') FROM assignments a LEFT JOIN assignment_extras e ON a.month=e.month AND a.category_id=e.category_id ORDER BY a.month,a.category_id",
            )
            .map_err(error)?;
        let values = stmt
            .query_map([], |r| {
                Ok(Assignment {
                    extra: serde_json::from_str(&r.get::<_, String>(3)?).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            3,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?,
                    month: r.get(0)?,
                    category_id: r.get(1)?,
                    amount: r.get(2)?,
                })
            })
            .map_err(error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(error)?;
        values
    };
    Ok(Budget {
        schema_version: schema,
        name,
        currency,
        accounts: records(tx, "accounts")?,
        categories: records(tx, "categories")?,
        transactions: records(tx, "transactions")?,
        assignments,
        extra: serde_json::from_str(
            &tx.query_row("SELECT data FROM budget_extras WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .map_err(error)?,
        )
        .map_err(error)?,
    })
}

/// A budget file read without changing it or registering a writer: what `read_only` returns.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    /// The file's storage protocol and budget schema.
    pub storage: u32,
    pub schema: u32,
    /// The file needs a newer UrBudget: this build only reads it.
    pub update_required: bool,
    pub token: String,
    pub revision: i64,
    pub saved_at: String,
    /// The records as stored, when this build can still read them. Not validated: shown only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget: Option<Budget>,
}

/// A table row stored as `(id, position, ...indexed columns, data)`.
trait Row: Keyed + Serialize {
    const TABLE: &'static str;
    const COLUMNS: &'static [&'static str];
    fn values(&self, position: i64) -> Result<Vec<SqlValue>>;
}
impl Row for Account {
    const TABLE: &'static str = "accounts";
    const COLUMNS: &'static [&'static str] = &["id", "position", "data"];
    fn values(&self, position: i64) -> Result<Vec<SqlValue>> {
        Ok(vec![
            self.id.clone().into(),
            position.into(),
            serde_json::to_string(self).map_err(error)?.into(),
        ])
    }
}
impl Row for Category {
    const TABLE: &'static str = "categories";
    const COLUMNS: &'static [&'static str] = &["id", "position", "data"];
    fn values(&self, position: i64) -> Result<Vec<SqlValue>> {
        Ok(vec![
            self.id.clone().into(),
            position.into(),
            serde_json::to_string(self).map_err(error)?.into(),
        ])
    }
}
impl Row for Transaction {
    const TABLE: &'static str = "transactions";
    const COLUMNS: &'static [&'static str] = &[
        "id",
        "position",
        "account_id",
        "transfer_account_id",
        "date",
        "data",
    ];
    fn values(&self, position: i64) -> Result<Vec<SqlValue>> {
        Ok(vec![
            self.id.clone().into(),
            position.into(),
            self.account_id.clone().into(),
            self.transfer_account_id.clone().into(),
            self.date.clone().into(),
            serde_json::to_string(self).map_err(error)?.into(),
        ])
    }
}
fn upsert_sql<T: Row>(reposition: bool) -> String {
    let placeholders: Vec<String> = (1..=T::COLUMNS.len()).map(|i| format!("?{i}")).collect();
    let updates: Vec<String> = T::COLUMNS
        .iter()
        .filter(|c| **c != "id" && (reposition || **c != "position"))
        .map(|c| format!("{c}=excluded.{c}"))
        .collect();
    format!(
        "INSERT INTO {}({}) VALUES ({}) ON CONFLICT(id) DO UPDATE SET {}",
        T::TABLE,
        T::COLUMNS.join(","),
        placeholders.join(","),
        updates.join(",")
    )
}
fn delete_rows<T: Row>(tx: &Connection, change: &Collection<T>) -> Result<()> {
    let mut stmt = tx
        .prepare_cached(&format!("DELETE FROM {} WHERE id=?1", T::TABLE))
        .map_err(error)?;
    for id in &change.delete {
        stmt.execute([id]).map_err(error)?;
    }
    Ok(())
}
/// Writes changed rows. Untouched rows keep their stored position unless records moved.
fn write_rows<T: Row>(
    tx: &Connection,
    before: &[T],
    after: &[T],
    change: &Collection<T>,
) -> Result<()> {
    // Without adds, removals or reordering, every upsert keeps its position.
    if change.delete.is_empty() && change.order.is_none() && before.len() == after.len() {
        let mut stmt = tx.prepare_cached(&upsert_sql::<T>(false)).map_err(error)?;
        for x in &change.upsert {
            stmt.execute(params_from_iter(x.values(0)?)).map_err(error)?;
        }
        return Ok(());
    }
    let previous: HashMap<&str, usize> = before
        .iter()
        .enumerate()
        .map(|(i, x)| (x.key(), i))
        .collect();
    let mut last = None;
    let mut appended = false;
    let in_place = after.iter().all(|x| match previous.get(x.key()) {
        Some(&i) => {
            let ordered = !appended && last.is_none_or(|l| i > l);
            last = Some(i);
            ordered
        }
        None => {
            appended = true;
            true
        }
    });
    if in_place {
        let mut next: i64 = tx
            .query_row(
                &format!("SELECT COALESCE(MAX(position),-1)+1 FROM {}", T::TABLE),
                [],
                |r| r.get(0),
            )
            .map_err(error)?;
        let mut stmt = tx.prepare_cached(&upsert_sql::<T>(false)).map_err(error)?;
        for x in &change.upsert {
            let position = if previous.contains_key(x.key()) {
                0 // Ignored: existing rows keep their position.
            } else {
                next += 1;
                next - 1
            };
            stmt.execute(params_from_iter(x.values(position)?))
                .map_err(error)?;
        }
    } else {
        let changed: HashSet<&str> = change.upsert.iter().map(Keyed::key).collect();
        let mut upsert = tx.prepare_cached(&upsert_sql::<T>(true)).map_err(error)?;
        let mut reposition = tx
            .prepare_cached(&format!("UPDATE {} SET position=?2 WHERE id=?1", T::TABLE))
            .map_err(error)?;
        for (i, x) in after.iter().enumerate() {
            if changed.contains(x.key()) {
                upsert
                    .execute(params_from_iter(x.values(i as i64)?))
                    .map_err(error)?;
            } else {
                reposition
                    .execute(params![x.key(), i as i64])
                    .map_err(error)?;
            }
        }
    }
    Ok(())
}
/// Writes the rows `patch` changes from `before` to `after`, then bumps the revision.
fn write_changes(
    tx: &Connection,
    before: &Budget,
    after: &Budget,
    patch: &Patch,
    heavy_json: &str,
) -> Result<()> {
    tx.execute_batch("PRAGMA defer_foreign_keys=ON;")
        .map_err(error)?;
    // Dependents first: transactions reference accounts, assignments reference categories.
    if let Some(c) = &patch.transactions {
        delete_rows(tx, c)?;
    }
    if let Some(a) = &patch.assignments {
        let mut stmt = tx
            .prepare_cached("DELETE FROM assignments WHERE month=?1 AND category_id=?2")
            .map_err(error)?;
        for k in &a.delete {
            stmt.execute([&k.month, &k.category_id]).map_err(error)?;
        }
    }
    if let Some(c) = &patch.accounts {
        write_rows(tx, &before.accounts, &after.accounts, c)?;
    }
    if let Some(c) = &patch.categories {
        write_rows(tx, &before.categories, &after.categories, c)?;
    }
    if let Some(c) = &patch.transactions {
        write_rows(tx, &before.transactions, &after.transactions, c)?;
    }
    if let Some(a) = &patch.assignments {
        let mut stmt = tx
            .prepare_cached("INSERT INTO assignments VALUES (?1,?2,?3) ON CONFLICT(month,category_id) DO UPDATE SET amount=excluded.amount")
            .map_err(error)?;
        for x in &a.upsert {
            stmt.execute(params![x.month, x.category_id, x.amount])
                .map_err(error)?;
            tx.execute("INSERT INTO assignment_extras(month,category_id,data) VALUES (?1,?2,?3) ON CONFLICT(month,category_id) DO UPDATE SET data=excluded.data",
                params![x.month, x.category_id, serde_json::to_string(&x.extra).map_err(error)?]).map_err(error)?;
        }
    }
    if let Some(c) = &patch.accounts {
        delete_rows(tx, c)?;
    }
    if let Some(c) = &patch.categories {
        delete_rows(tx, c)?;
    }
    if patch.extras.is_some() {
        tx.execute(
            "UPDATE budget_extras SET data=?1 WHERE id=1",
            [extras_json(&after.extra, heavy_json)?],
        )
        .map_err(error)?;
    }
    tx.execute(
        "UPDATE metadata SET revision=revision+1,saved_at=?1,name=?2,currency=?3 WHERE id=1",
        params![Utc::now().to_rfc3339(), after.name, after.currency],
    )
    .map_err(error)?;
    Ok(())
}
/// What a write puts in the file.
enum Rows<'a> {
    /// The rows `patch` changes from `before` to `after`, and the extras with `heavy_json` when
    /// they changed.
    Changes { before: &'a Budget, after: &'a Budget, patch: &'a Patch, heavy_json: &'a str },
    /// The whole budget: every table rewritten, heavy extras included.
    Whole(&'a Budget),
}

/// The sync record received content is written with, in the same transaction.
enum Record<'a> {
    Local(Option<Box<crate::ordered_edits::Entry>>),
    /// A complete, unpublished first revision. No live editor owns its drafts.
    Recovery(&'a [crate::sync_storage::EditorCheckpoint]),
    /// Protocol 1: the version this budget last synced as.
    Base { revision: u64, base: &'a Budget },
    /// Protocol 2: the binding and any frozen upload. `adopting`: another incarnation of the same
    /// budget replaces this one.
    V2 {
        correction: Option<Box<crate::ordered_edits::Entry>>,
        binding: &'a crate::sync_storage::Binding,
        intent: Option<&'a crate::sync_storage::UploadIntent>,
        adopting: bool,
        actions: bool,
        delivered: &'a [String],
        withdrawn: Option<&'a str>,
        own: Option<&'a crate::sync_storage::OwnRecord>,
        dirty: bool,
        notices: &'a [String],
    },
}

enum ReceiveMode { Download, Adopt, Merge }

// The callback only wakes the process-local coordinator. SQLite remains the restart queue.
type LocalCommit = fn(&Path, bool);
static LOCAL_COMMIT: std::sync::OnceLock<LocalCommit> = std::sync::OnceLock::new();
pub fn on_local_commit(callback: LocalCommit) {
    let _ = LOCAL_COMMIT.set(callback);
}
pub(crate) fn wake_sync(path: &Path, saved: bool) {
    if let Some(callback) = LOCAL_COMMIT.get() { callback(path, saved); }
}

/// The file a write goes to.
struct Target<'a> {
    connection: &'a mut Connection,
    path: &'a Path,
    id: &'a str,
    request: Option<&'a (String,String)>,
    hold: &'a Option<crate::budgets::UpdateHold>,
}

/// The one way a budget reaches the file, for edits, trusted replacements and sync alike. Under
/// the write lock: the file is still at `expected` (and so is the cache's copy, `cached`, when the
/// rows are relative to it), this UrBudget reads the file's formats and no update hold is on.
/// Then the schema it adopts, its rows and its sync record go in together, or none of it. A change
/// with nothing in it and no record writes nothing. The status is read inside the lock: read after
/// the commit, it could acknowledge a competing writer's version.
fn write_locked(
    Target { connection, path, id, hold, request }: Target<'_>,
    expected: &str,
    cached: Option<&str>,
    conflict: impl Fn() -> String,
    schema: Option<u32>,
    rows: Rows<'_>,
    record: Record<'_>,
) -> Result<Status> {
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(error)?;
    let current = Store::status_from(&tx, path, id)?;
    if current.token != expected || cached.is_some_and(|c| c != expected) {
        return Err(conflict());
    }
    let (_, file_schema) = check_versions(&tx)?;
    check_hold(hold)?;
    let empty = matches!(&rows, Rows::Changes { patch, .. } if patch.is_empty());
    // A sparse editor can explicitly write the same scalar already visible
    // on this device. That decision still gets a revision, a writer and a
    // receipt. A command with no declared writes remains a no-op.
    let declared = matches!(&record, Record::Local(Some(entry)) if !entry.action.empty() || entry.action.is_unproven());
    if empty && !declared && matches!(record, Record::Local(_)) {
        return Ok(current);
    }
    if let Record::V2 { binding, adopting, .. } = &record {
        check_binding(&tx, &current, binding, *adopting)?;
    }
    // Only the writer can supply an edit. Enrollment can race preparation
    // through another connection, so recheck it under the revision lock.
    let local = matches!(record, Record::Local(_));
    if matches!(record, Record::Recovery(_))
        && (current.revision != 0 || !current.saved_at.is_empty()
            || crate::ordered_edits::enrolled(&tx)?
            || tx.query_row("SELECT EXISTS(SELECT 1 FROM editor_checkpoints)", [], |r| r.get::<_, bool>(0)).map_err(error)?)
    {
        return Err("Cannot replace an existing budget with a recovery copy.".into());
    }
    if let Record::Local(edit) = &record {
        if crate::ordered_edits::enrolled(&tx)? != edit.is_some() {
            return Err("CONFLICT: Sync enrollment changed while preparing this edit.".into());
        }
        if edit.is_some() {
            let loaded;
            let prior = match &rows {
                Rows::Changes { before, .. } => *before,
                Rows::Whole(_) => { loaded = read_rows(&tx, file_schema)?; &loaded }
            };
            crate::sync_storage::suffix::compact(&tx)?;
            crate::ordered_edits::bootstrap(&tx, current.revision, prior)?;
        }
    }
    // A later identical write still invalidates a local history token, even
    // when it leaves every visible value unchanged (including ABA).
    if empty && (declared || matches!(&record, Record::V2 { actions: true, .. })) {
        tx.execute("UPDATE metadata SET revision=revision+1 WHERE id=1", []).map_err(error)?;
    }
    if let Some(schema) = schema {
        adopt(&tx, schema)?;
    }
    match rows {
        Rows::Changes { before, after, patch, heavy_json } if !empty => {
            write_changes(&tx, before, after, patch, heavy_json)?
        }
        Rows::Changes { .. } => {}
        Rows::Whole(budget) => write_whole(&tx, budget)?,
    }
    let status = Store::status_from(&tx, path, id)?;
    if let (Some((request_id,fingerprint)), Rows::Changes{patch,..})=(request,&rows) {
        // One local receipt and the updated rows are inseparable. No request
        // payloads, credentials or full budgets are logged.
        tx.execute("INSERT INTO local_requests(request_id,fingerprint,revision,patch) VALUES(?1,?2,?3,?4)",
            params![request_id,fingerprint,status.revision,serde_json::to_vec(patch).map_err(error)?]).map_err(error)?;
        tx.execute("DELETE FROM local_requests WHERE rowid <= (SELECT rowid FROM local_requests ORDER BY rowid DESC LIMIT 1 OFFSET 64)",[]).map_err(error)?;
    }
    match record {
        Record::Recovery(drafts) => {
            for draft in drafts {
                if draft.editor_id.is_empty() || draft.epoch.is_empty() {
                    return Err("An editor checkpoint requires its identity and epoch.".into());
                }
                // Duplicate IDs are an invalid snapshot, never last-write-wins.
                tx.execute("INSERT INTO editor_checkpoints(editor_id,epoch,data) VALUES(?1,?2,?3)",
                    params![draft.editor_id, draft.epoch, serde_json::to_string(draft).map_err(error)?])
                    .map_err(error)?;
            }
        }
        Record::Local(authored) => if let Some(edit) = authored {
            let saved = match rows {
                Rows::Changes { after, .. } => after,
                Rows::Whole(budget) => budget,
            };
            crate::ordered_edits::commit(&tx, status.revision, *edit, saved)?;
        },
        Record::Base { revision, base } => {
            if matches!(rows, Rows::Changes {after, ..} if after == base) {
                crate::ordered_edits::retire(&tx, status.revision)?;
            }
            write_sync_base(&tx, revision, base)?;
        }
        Record::V2 { binding, intent, notices, dirty, adopting, actions, delivered, withdrawn, own, correction } => {
            if adopting {
                tx.execute_batch("DELETE FROM sync_history_roots; DELETE FROM sync_reversals; DELETE FROM sync_local_lineage; DELETE FROM local_requests;").map_err(error)?;
            }
            if actions { crate::sync_storage::ensure_action_writer(&tx)?; }
            if !adopting {
                let through: Option<String> = tx.query_row(
                    "SELECT MAX(through) FROM sync_catchup", [], |r| r.get(0),
                ).map_err(error)?;
                if let Some(required) = through {
                    if crate::sync_storage::decimal(&binding.remote_version)? < crate::sync_storage::decimal(&required)? {
                        return Err("SYNC_GAP: Reload the budget through its accepted version.".into());
                    }
                }
            }
            if let Some(id) = withdrawn {
                crate::ordered_edits::remember_withdrawal(&tx, id)?;
            }
            if !delivered.is_empty() {
                // IDs covered by this verified parent or withdrawn together. The cursor and
                // the surviving journal must change together, even after a crash.
                // A matching edit proof on another installation does not
                // certify the provisional before-values on this installation.
                tx.execute("UPDATE sync_authored SET body=CAST(json_set(CAST(body AS TEXT),'$.action.unprovenPredecessor',json('true')) AS BLOB)
                    WHERE json_extract(CAST(body AS TEXT),'$.action.reverseOf') IN (SELECT value FROM json_each(?1))",
                    [serde_json::to_string(delivered).map_err(error)?]).map_err(error)?;
                tx.execute("DELETE FROM sync_authored WHERE json_extract(CAST(body AS TEXT),'$.action.actionId') IN (SELECT value FROM json_each(?1))",
                    [serde_json::to_string(delivered).map_err(error)?]).map_err(error)?;
            }
            if !dirty || adopting { crate::ordered_edits::retire(&tx, status.revision)?; }
            // Never rewrite a verified parent. Record the independent local
            // correction and its upload obligation in the receipt transaction.
            write_binding(&tx, &status, binding, intent, dirty || correction.is_some())?;
            if let Some(entry) = correction {
                let Rows::Changes { after, .. } = rows else { return Err("Missing corrected snapshot".into()) };
                crate::ordered_edits::commit(&tx, status.revision, *entry, after)?;
            }
            if let Some(own) = own {
                Store::write_own_record(&tx, own)?;
            }
            tx.execute("DELETE FROM sync_catchup WHERE id=1", []).map_err(error)?;
            crate::sync_storage::write_notices(&tx, binding, notices)?;
        }
    }
    tx.commit().map_err(error)?;
    if local { wake_sync(path, true); }
    Ok(status)
}

/// Received content under protocol 2 is refused while an upload waits to be resolved, and when its
/// binding would rewind the file's or replace it without a safe adoption. `current`: the file's
/// status under the lock, before anything is written.
fn check_binding(
    tx: &Connection,
    current: &Status,
    binding: &crate::sync_storage::Binding,
    adopting: bool,
) -> Result<()> {
    if tx
        .query_row("SELECT EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='prepared')", [], |r| r.get::<_, bool>(0))
        .map_err(error)?
    {
        return Err("Resolve the pending sync operation before receiving another version.".into());
    }
    if let Some((identity, version, acknowledged)) = crate::sync_storage::binding_header(tx)? {
        if identity != binding.identity {
            if !adopting
                || identity.account_id != binding.identity.account_id
                || identity.budget_id != binding.identity.budget_id
            {
                return Err("A different sync incarnation requires explicit safe adoption.".into());
            }
            let dirty: bool = tx
                .query_row("SELECT dirty FROM sync_local_state WHERE id=1", [], |r| r.get(0))
                .map_err(error)?;
            if dirty || current.revision != acknowledged {
                return Err("Preserve local edits before adopting the restored cloud budget.".into());
            }
        } else if crate::sync_storage::decimal(&binding.remote_version)?
            < crate::sync_storage::decimal(&version)?
        {
            return Err("An older remote version cannot replace verified ancestry.".into());
        }
    } else if adopting && current.revision != 0 {
        return Err("An existing unassociated budget requires reviewed reconciliation.".into());
    }
    Ok(())
}

/// The binding received content acknowledges and any frozen upload, at the revision just written.
fn write_binding(
    tx: &rusqlite::Transaction<'_>,
    status: &Status,
    binding: &crate::sync_storage::Binding,
    intent: Option<&crate::sync_storage::UploadIntent>,
    dirty: bool,
) -> Result<()> {
    let revision = if dirty { -1 } else { status.revision };
    crate::sync_storage::write_binding_at(tx, binding, revision)?;
    if let Some(intent) = intent {
        let mut captured = intent.clone();
        captured.local_revision = status.revision;
        crate::sync_storage::write_intent(tx, &captured)?;
    }
    tx.execute("UPDATE sync_local_state SET dirty=?1,blocked=0 WHERE id=1", [dirty])
        .map_err(error)?;
    Ok(())
}
/// Rewrites every table with `budget`, then bumps the revision.
fn write_whole(tx: &Connection, budget: &Budget) -> Result<()> {
    // A complete snapshot commits atomically; a crash can never leave half a transfer or split.
    tx.execute_batch("DELETE FROM transactions; DELETE FROM assignments; DELETE FROM accounts; DELETE FROM categories;").map_err(error)?;
    {
        let mut accounts = tx
            .prepare_cached("INSERT INTO accounts VALUES (?1,?2,?3)")
            .map_err(error)?;
        for (i, a) in budget.accounts.iter().enumerate() {
            accounts
                .execute(params_from_iter(a.values(i as i64)?))
                .map_err(error)?;
        }
        let mut categories = tx
            .prepare_cached("INSERT INTO categories VALUES (?1,?2,?3)")
            .map_err(error)?;
        for (i, c) in budget.categories.iter().enumerate() {
            categories
                .execute(params_from_iter(c.values(i as i64)?))
                .map_err(error)?;
        }
        let mut transactions = tx
            .prepare_cached("INSERT INTO transactions VALUES (?1,?2,?3,?4,?5,?6)")
            .map_err(error)?;
        for (i, t) in budget.transactions.iter().enumerate() {
            transactions
                .execute(params_from_iter(t.values(i as i64)?))
                .map_err(error)?;
        }
        let mut assignments = tx
            .prepare_cached("INSERT INTO assignments VALUES (?1,?2,?3)")
            .map_err(error)?;
        for a in &budget.assignments {
            assignments
                .execute(params![a.month, a.category_id, a.amount])
                .map_err(error)?;
            tx.execute(
                "INSERT INTO assignment_extras(month,category_id,data) VALUES (?1,?2,?3)",
                params![
                    a.month,
                    a.category_id,
                    serde_json::to_string(&a.extra).map_err(error)?
                ],
            )
            .map_err(error)?;
        }
    }
    tx.execute(
        "UPDATE budget_extras SET data=?1 WHERE id=1",
        [serde_json::to_string(&budget.extra).map_err(error)?],
    )
    .map_err(error)?;
    tx.execute(
        "UPDATE metadata SET revision=revision+1,saved_at=?1,name=?2,currency=?3 WHERE id=1",
        params![Utc::now().to_rfc3339(), budget.name, budget.currency],
    )
    .map_err(error)?;
    Ok(())
}
fn write_sync_base(tx: &Connection, revision: u64, base: &Budget) -> Result<()> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(&serde_json::to_vec(base).map_err(error)?)
        .map_err(error)?;
    let data = encoder.finish().map_err(error)?;
    tx.execute(
        "INSERT INTO sync_base VALUES (1,?1,?2) ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,data=excluded.data",
        params![revision as i64, data],
    )
    .map_err(error)?;
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_budget(path, "")
    }
    pub fn open_budget(path: &Path, id: &str) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(error)?;
        }
        let connection = Connection::open(path).map_err(error)?;
        connection
            .busy_timeout(Duration::from_secs(3))
            .map_err(error)?;
        // Access is decided before anything writes. A file a newer UrBudget made is never
        // migrated and gets no writer from this build: `read_only` is how it's shown.
        check_versions(&connection)?;
        crate::sync_storage::register_writer(&connection)?;
        connection
            .execute_batch(
                "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;",
            )
            .map_err(error)?;
        // Named columns: a protocol-4 file's metadata has one more.
        connection.execute_batch("BEGIN IMMEDIATE").map_err(error)?;
        // An upgraded peer could have changed the format since preflight.
        check_versions(&connection)?;
        connection.execute_batch("
            CREATE TABLE IF NOT EXISTS metadata (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, saved_at TEXT NOT NULL, name TEXT NOT NULL, currency TEXT NOT NULL);
            INSERT INTO metadata(id,revision,saved_at,name,currency) SELECT 1,0,'','My budget','SAR' WHERE NOT EXISTS(SELECT 1 FROM metadata WHERE id=1);
            CREATE TABLE IF NOT EXISTS accounts (id TEXT PRIMARY KEY, position INTEGER NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
            CREATE TABLE IF NOT EXISTS categories (id TEXT PRIMARY KEY, position INTEGER NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
            CREATE TABLE IF NOT EXISTS transactions (id TEXT PRIMARY KEY, position INTEGER NOT NULL, account_id TEXT NOT NULL REFERENCES accounts(id), transfer_account_id TEXT REFERENCES accounts(id), date TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)));
            CREATE INDEX IF NOT EXISTS transaction_account_date ON transactions(account_id, date);
            CREATE TABLE IF NOT EXISTS assignments (month TEXT NOT NULL, category_id TEXT NOT NULL REFERENCES categories(id), amount INTEGER NOT NULL, PRIMARY KEY(month, category_id));
            CREATE TABLE IF NOT EXISTS assignment_extras (month TEXT NOT NULL, category_id TEXT NOT NULL, data TEXT NOT NULL CHECK(json_valid(data)), PRIMARY KEY(month,category_id), FOREIGN KEY(month,category_id) REFERENCES assignments(month,category_id) ON DELETE CASCADE);
            CREATE TABLE IF NOT EXISTS budget_extras (id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL CHECK(json_valid(data))); INSERT INTO budget_extras SELECT 1,'{}' WHERE NOT EXISTS(SELECT 1 FROM budget_extras WHERE id=1);
            CREATE TABLE IF NOT EXISTS sync_base (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, data BLOB NOT NULL);
            ").map_err(error)?;
        crate::sync_storage::install_schema(&connection)?;
        crate::sync_storage::check_journal_writer(&connection)?;
        // Again under the write lock: another app may have changed the file since. Dropping the
        // connection on an error rolls the transaction back.
        let (version, _) = check_versions(&connection)?;
        // Opening never moves a file to a newer protocol: only adopting schema 3 does (`adopt`).
        // Even assigning the same user_version writes SQLite's header and invalidates another
        // connection's data_version/save token, so current storage is left alone.
        if version < format::DEFAULT_STORAGE_PROTOCOL {
            connection
                .pragma_update(None, "user_version", format::DEFAULT_STORAGE_PROTOCOL)
                .map_err(error)?;
        }
        connection.execute_batch("COMMIT;").map_err(error)?;
        Ok(Self {
            connection,
            path: path.to_path_buf(),
            id: id.to_owned(),
            cache: None,
            backup_preferences: path.with_file_name("backup-settings.json"),
            request: None,
            reviewed_command: None,
            approval: None,
            reservation: None,
            review_day: None,
            update_hold: None,
        })
    }

    /// Reads a budget file without changing it: no writer, no migration, versions, revision and
    /// records in one read transaction. How a file `open_budget` refuses with `UPDATE_REQUIRED:`
    /// is still shown. `with_budget` reads the records too, when this build can parse them.
    pub fn read_only(path: &Path, id: &str, with_budget: bool) -> Result<Access> {
        let mut connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(error)?;
        connection
            .busy_timeout(Duration::from_secs(3))
            .map_err(error)?;
        let tx = connection.transaction().map_err(error)?;
        let (storage, schema) = versions(&tx)?;
        let status = Self::status_from(&tx, path, id)?;
        if with_budget { crate::sync_storage::check_access(&tx, path)?; }
        let budget = if with_budget { read_rows(&tx, schema).ok() } else { None };
        Ok(Access {
            storage,
            schema,
            update_required: format::check_storage(storage).and(format::check_schema(schema)).is_err(),
            token: status.token,
            revision: status.revision,
            saved_at: status.saved_at,
            budget,
        })
    }

    pub fn with_backup_preferences(mut self, data_dir: &Path) -> Self {
        self.backup_preferences = data_dir.join("backup-settings.json");
        self
    }

    /// The library's hold on this budget (`Budgets::update_hold`): while it is set every write is
    /// refused with `UPDATE_REQUIRED:` and scheduled posting waits.
    pub fn with_update_hold(mut self, hold: crate::budgets::UpdateHold) -> Self {
        self.update_hold = Some(hold);
        self
    }
    /// Whether a newer UrBudget's cloud copy holds this budget now: it can be read, not changed.
    /// Whether a newer UrBudget's cloud copy holds this budget. A catalog that can't be read is
    /// an error, never taken for a hold.
    pub fn update_held(&self) -> Result<bool> {
        Ok(self.update_hold.as_ref().map(crate::budgets::UpdateHold::active).transpose()?.unwrap_or(false))
    }
    pub(crate) fn check_update_hold(&self) -> Result<()> {
        check_hold(&self.update_hold)
    }

    /// Migrates the old web preference once. Later launches use the native policy even when
    /// localStorage was cleared; background sync never needs a window to enforce retention.
    pub fn initialize_backup_retention(&self, legacy_keep: usize) -> Result<usize> {
        if self.backup_preferences.exists() {
            return self.backup_retention();
        }
        let keep = if [0, 5, 10, 30].contains(&legacy_keep) {
            legacy_keep
        } else {
            0
        };
        self.set_backup_retention(keep)?;
        Ok(keep)
    }

    pub fn backup_retention(&self) -> Result<usize> {
        let bytes = match std::fs::read(&self.backup_preferences) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(error(e)),
        };
        let preferences: BackupPreferences = serde_json::from_slice(&bytes).map_err(error)?;
        if ![0, 5, 10, 30].contains(&preferences.keep) {
            return Err(t!("Invalid backup retention setting."));
        }
        Ok(preferences.keep)
    }

    pub fn set_backup_retention(&self, keep: usize) -> Result<()> {
        if ![0, 5, 10, 30].contains(&keep) {
            return Err(t!("Choose all backups, or the newest 5, 10 or 30."));
        }
        write_atomic(
            &self.backup_preferences,
            &serde_json::to_vec(&BackupPreferences { keep }).map_err(error)?,
        )
    }

    fn retain_backups(&self) -> Result<()> {
        let keep = self.backup_retention()?;
        if keep > 0 {
            self.prune_backups(keep)?;
        }
        Ok(())
    }

    fn status_from(connection: &Connection, path: &Path, id: &str) -> Result<Status> {
        let (revision, saved_at): (i64, String) = connection
            .query_row(
                "SELECT revision,saved_at FROM metadata WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(error)?;
        // data_version detects writes by other connections even if they do not update revision.
        let data_version: i64 = connection
            .pragma_query_value(None, "data_version", |r| r.get(0))
            .map_err(error)?;
        Ok(Status {
            token: format!("{id}:{revision}:{data_version}"),
            revision,
            saved_at,
            database_path: path.to_string_lossy().into_owned(),
        })
    }
    /// Local host delivery uses the same request identity after a lost reply.
    /// The caller still supplies the original expected token on a retry.
    pub fn request_receipt(&self, id: &str, fingerprint: &str) -> Result<Option<RequestReceipt>> {
        use rusqlite::OptionalExtension;
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Invalid local request ID".into());
        }
        let prior: Option<(String, i64, Vec<u8>)> = self
            .connection
            .query_row(
                "SELECT fingerprint,revision,patch FROM local_requests WHERE request_id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(error)?;
        let Some((original, revision, changes)) = prior else {
            return Ok(None);
        };
        if fingerprint != original {
            return Err("REQUEST_REUSED: Different input for a committed request.".into());
        }
        let status = self.status()?;
        // A replay on a newer revision must refresh the entire view. The
        // stored patch is meaningful only on its original predecessor.
        Ok(Some(if status.revision == revision {
            RequestReceipt::Current { patch: serde_json::from_slice(&changes).map_err(error)?, status }
        } else { RequestReceipt::Refresh }))
    }

    pub fn with_request<T>(
        &mut self,
        request: Option<(String, String)>,
        f: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let previous = std::mem::replace(&mut self.request, request);
        let result = f(self);
        self.request = previous;
        result
    }

    pub fn status(&self) -> Result<Status> {
        Self::status_from(&self.connection, &self.path, &self.id)
    }
    /// Inspect an existing file without creating it, changing its schema or registering a
    /// writer. Notifications for a closed budget must not invalidate another window's token.
    pub fn existing_status(path: &Path, id: &str) -> Result<Status> {
        Self::inspect_file(path, |tx| Self::status_from(tx, path, id))
    }

    pub(crate) fn inspect_file<T>(path: &Path, read: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(error)?;
        connection
            .busy_timeout(Duration::from_secs(3))
            .map_err(error)?;
        let tx = connection.transaction().map_err(error)?;
        read(&tx)
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    /// The budget's folder: backups, exports, imports and the recovery file live here.
    pub fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }
    /// The saved revision, which every save increments.
    pub fn revision(&self) -> Result<i64> {
        self.connection
            .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
            .map_err(error)
    }
    /// The saved budget with heavy extras, read from the file.
    pub fn saved(&mut self) -> Result<(Budget, Status)> {
        self.read()
    }

    /// A revision-checked light snapshot for publication. A different SQLite
    /// connection changes data_version even if it preserved the revision.
    /// Never let a draft, editor projection or heavy export enter the stream.
    pub fn publication_view(&mut self) -> Result<(std::borrow::Cow<'_, Budget>, Status)> {
        let (light, status) = self.saved_light()?;
        let schema = format::floor(light.schema_version, light.schema_version, format::required(light).schema);
        let mut budget = std::borrow::Cow::Borrowed(light);
        if schema != light.schema_version {
            budget.to_mut().schema_version = schema;
        }
        Ok((budget, status))
    }

    /// All standalone reads share this revision boundary. A cold read returns
    /// the token from the same SQLite snapshot as its rows. A warm check also
    /// sees commits by other connections that left metadata.revision intact.
    fn checked_cache(&mut self) -> Result<(&mut Cache, Status)> {
        self.check_resource(false)?;
        let mut status = self.status()?;
        if !self.cache.as_ref().is_some_and(|cache| cache.token == status.token) {
            let (full, observed) = self.read()?;
            self.remember(full, observed.token.clone())?;
            status = observed;
        }
        Ok((self.cache.as_mut().expect("revision loaded"), status))
    }

    /// The exact saved revision without heavy extras, before applying publication floors.
    pub fn saved_light(&mut self) -> Result<(&Budget, Status)> {
        let (cache, status) = self.checked_cache()?;
        Ok((&cache.persisted, status))
    }

    /// Serialize an already-current light register by reference. The cached
    /// register keeps import originals, so only a filtered copy may expose
    /// those rows. saved_light checks access and the SQLite revision first.
    pub fn saved_window(&mut self) -> Result<(std::borrow::Cow<'_, Budget>, Status)> {
        let (saved, status) = self.saved_light()?;
        let view = if saved.transactions.iter().any(|t| has_hidden(t) || t.extra.contains_key("hasImportSource")) {
            std::borrow::Cow::Owned(for_window(saved))
        } else {
            std::borrow::Cow::Borrowed(saved)
        };
        Ok((view, status))
    }

    pub fn received_window_patch(&self, from: &str) -> Result<Option<(Status, Patch)>> {
        self.check_resource(false)?;
        let Some(cache) = &self.cache else { return Ok(None) };
        let status = self.status()?;
        if status.token != cache.token || cache.received.access != access_stamp(&self.connection)? {
            return Ok(None);
        }
        Ok(cache.received.since(from, &status.token).map(|patch| (status, patch)))
    }

    /// Stop reads and writes without copying or discarding unacknowledged work.
    pub fn fence_withdrawal(&self, account: &str, grant: &str) -> Result<()> {
        let updated = self.connection.execute(
            "UPDATE resource_access SET role='removed' WHERE account_id=?1 AND grant_id=?2",
            rusqlite::params![account, grant],
        ).map_err(error)?;
        if updated == 0 { return Err(format!("ACCESS_CHANGED: {}", crate::t!("Access changed. Refresh and try again."))); }
        Ok(())
    }

    /// Settle the end of write access under the same lock as local edits. A removed
    /// file stays closed even if saving the device-only copy has to be retried.
    pub fn freeze_withdrawal(&self, account: &str, grant: &str, out: bool) -> Result<Option<Value>> {
        let tx = rusqlite::Transaction::new_unchecked(&self.connection, rusqlite::TransactionBehavior::Immediate).map_err(error)?;
        let drafts = self.editor_checkpoints()?;
        let recovery = match std::fs::read(self.recovery_path()) {
            Ok(bytes) => Some(serde_json::from_slice::<Value>(&bytes).map_err(error)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(error(e)),
        };
        let pending = self.sync_dirty()? || !drafts.is_empty() || recovery.is_some();
        if out || pending {
            self.fence_withdrawal(account, grant)?;
        } else {
            // Fence a stale editor before releasing the file to the new role.
            tx.execute("UPDATE resource_access SET role='viewer' WHERE account_id=?1 AND grant_id=?2 AND role='editor'",
                rusqlite::params![account, grant]).map_err(error)?;
        }
        tx.commit().map_err(error)?;
        if !pending { return Ok(None); }
        let tx = self.connection.unchecked_transaction().map_err(error)?;
        let (_, schema) = check_versions(&tx)?;
        let budget = read_rows(&tx, schema)?;
        validate(&budget)?;
        tx.commit().map_err(error)?;
        Ok(Some(serde_json::json!({"budget":budget,"drafts":drafts,"recovery":recovery})))
    }

    fn read(&mut self) -> Result<(Budget, Status)> {
        self.check_resource(false)?;
        let tx = self.connection.transaction().map_err(error)?;
        let status = Self::status_from(&tx, &self.path, &self.id)?;
        // A newer app may have upgraded the file since it was opened: refused before normalizing.
        let (_, schema) = check_versions(&tx)?;
        let mut budget = read_rows(&tx, schema)?;
        crate::ynab::normalize_import_metadata(&mut budget);
        validate(&budget)?;
        tx.commit().map_err(error)?;
        Ok((budget, status))
    }
    fn remember(&mut self, full: Budget, token: String) -> Result<&mut Cache> {
        let (light, heavy) = split(full);
        let heavy_json = fragment(&heavy)?;
        let mut hidden = HashMap::new();
        keep_hidden(&mut hidden, &light.transactions);
        Ok(self.cache.insert(Cache {
            register: None,
            received: Incoming::new(access_stamp(&self.connection)?),
            totals: None,
            token,
            schema: light.schema_version,
            content: format::required(&light),
            persisted: light,
            heavy,
            heavy_json,
            hidden,
        }))
    }
    /// Reads the complete budget, including heavy extras, and keeps its light copy.
    pub fn load(&mut self) -> Result<Snapshot> {
        let (budget, status) = self.read()?;
        self.remember(budget.clone(), status.token.clone())?;
        Ok(Snapshot {
            budget,
            token: status.token,
            saved_at: status.saved_at,
            database_path: status.database_path,
        })
    }
    /// Like `load`, without heavy extras: what the window receives.
    pub fn load_light(&mut self) -> Result<Snapshot> {
        let (budget, status) = self.read()?;
        let budget = self.remember(budget, status.token.clone())?.persisted.clone();
        Ok(Snapshot {
            budget,
            token: status.token,
            saved_at: status.saved_at,
            database_path: status.database_path,
        })
    }
    /// Forgets the copy of the saved budget, so the next use reads the file again. A failed commit
    /// does this; the recovery file stays for an explicit recovery or export.
    pub fn invalidate_draft(&mut self) {
        self.cache = None;
        self.reviewed_command = None;
    }
    fn cache(&mut self) -> Result<&mut Cache> {
        self.checked_cache().map(|(cache, _)| cache)
    }
    /// Runs `f` on the saved budget, or on a copy of it with `patch` applied.
    pub fn read_draft<T>(
        &mut self,
        patch: Option<Patch>,
        f: impl FnOnce(&Budget) -> Result<T>,
    ) -> Result<T> {
        let cache = self.cache()?;
        match patch.filter(|p| !p.is_empty()) {
            Some(mut p) => {
                cache.restore_patch(&mut p);
                let mut copy = cache.persisted.clone();
                p.apply(&mut copy);
                f(&copy)
            }
            None => crate::domain::known_valid(&cache.persisted, || f(&cache.persisted)),
        }
    }
    /// A copy of the open budget, to read outside the store's lock; as checked as the original
    /// (`domain::known_valid`). With `expected`, only if that's still the saved revision.
    pub fn working_copy(&mut self, expected: Option<&str>) -> Result<Budget> {
        let cache = self.cache()?;
        if expected.is_some_and(|e| e != cache.token) {
            return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit."));
        }
        Ok(cache.persisted.clone())
    }
    /// A stable read snapshot. Callers can release the Store lock before deriving reports.
    /// The window's relative patch applies to the copy only.
    pub fn snapshot_draft(&mut self, patch: Option<Patch>) -> Result<Budget> {
        let cache = self.cache()?;
        let mut snapshot = cache.persisted.clone();
        if let Some(mut p) = patch.filter(|p| !p.is_empty()) {
            cache.restore_patch(&mut p);
            p.apply(&mut snapshot);
        }
        Ok(snapshot)
    }
    /// Runs `f` on a copy of the saved budget (plus `patch`) and returns what it changed, as the
    /// window receives it. Nothing is saved.
    pub fn change_draft(
        &mut self,
        patch: Option<Patch>,
        f: impl FnOnce(Budget) -> Result<Budget>,
    ) -> Result<Patch> {
        let token = self.status()?.token;
        let mut changes = self.read_draft(patch, |before| {
            let loans = crate::loan_records::Baseline::of(before);
            let mut after = f(before.clone())?;
            // A broker account's balance stays the broker's value whatever was just entered.
            crate::investments::settle(&mut after);
            stamp_added(before, &mut after);
            // Refused before the window takes it, whichever engine function wrote it.
            loans.check(&after)?;
            Ok(Patch::diff(before, &after))
        })?;
        if let Some(c) = &mut changes.transactions {
            // An import sends redacted rows to the editor. Attach its
            // originals only to the revision that produced this draft.
            keep_hidden(&mut self.current(&token)?.hidden, &c.upsert);
            c.upsert.iter_mut().for_each(hide);
        }
        Ok(changes)
    }
    /// The saved budget and draft with heavy extras restored, for exports.
    pub fn full_draft(&mut self, patch: Option<Patch>) -> Result<Budget> {
        Ok(Self::export_draft(self.cache()?, patch))
    }
    fn export_draft(cache: &Cache, patch: Option<Patch>) -> Budget {
        let mut budget = cache.persisted.clone();
        if let Some(mut p) = patch {
            cache.restore_patch(&mut p);
            p.apply(&mut budget);
        }
        for (k, v) in &cache.heavy {
            budget.extra.entry(k.clone()).or_insert_with(|| v.clone());
        }
        budget
    }
    /// A fresh start must use the same source snapshot the window used for its balances.
    pub fn fresh_start_source(
        &mut self,
        patch: Option<Patch>,
        expected_token: &str,
    ) -> Result<Budget> {
        let cache = self.cache()?;
        if cache.token != expected_token {
            return Err(t!(
                "CONFLICT: The source budget changed. Fetch it and try the fresh start again."
            ));
        }
        Ok(Self::export_draft(cache, patch))
    }
    /// Runs `f` with `approval` for every edit it commits: the key of the review the person saw
    /// (`edit_review`). Without one, an edit that needs approval is refused and changes nothing.
    pub fn approved<T>(&mut self, approval: Option<Approval>, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let previous = std::mem::replace(&mut self.approval, approval);
        let result = f(self);
        self.approval = previous;
        result
    }

    /// Internal service authority, intentionally separate from the JSON approval.
    /// Rechecking the review key still binds this attempt to the exact edit.
    pub fn with_reservation<T>(&mut self, grant: Option<crate::sync_storage::RemoteIdentity>,
        f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let previous = std::mem::replace(&mut self.reservation, grant);
        let result = f(self);
        self.reservation = previous;
        result
    }

    /// A presentation hint only. Never part of the ledger, backup or patch.
    /// Confirmation and live authorization are enforced again during commit.
    pub fn authoring_limit(&self, schema: u32) -> u32 {
        if format::COMPATIBILITY_RELEASE { return schema; }
        if schema == format::DEFAULT_BUDGET_SCHEMA {
            if let Some(hold) = &self.update_hold {
                if hold.active().unwrap_or(true) || hold.sync_impact().is_err() { return schema; }
            }
        }
        format::MAX_BUDGET_SCHEMA
    }

    /// What the store knows of the saved budget an edit applies to.
    fn basis<'a>(&'a self, cache: &'a Cache) -> Basis<'a> {
        Basis {
            sync: self.update_hold.as_ref(),
            before: &cache.persisted,
            revision: revision(&cache.token).parse().unwrap_or_default(),
            schema: cache.schema,
            content: &cache.content,
        }
    }

    /// Checks a user's edit of the saved budget (`patch`, proposing `incoming` as its schema)
    /// against the approval in scope. Refuses it if it needs one it doesn't have; otherwise says
    /// the schema to save it at and the schema it adopts, if any. A change to
    /// sync availability asks first. `commit_inner` verifies a backup before adoption.
    fn review_edit(&self, patch: &Patch, incoming: u32) -> Result<(u32, Option<u32>)> {
        let cache = self.cache.as_ref().expect("cache loaded");
        let checked = crate::edit_review::enforce(&self.basis(cache), patch, incoming, self.review_day.as_deref(), self.approval.as_ref())?;
        if checked.upgrade.as_ref().is_some_and(|u| u.sync_impact.is_some()) {
            let Some(grant) = &self.reservation else {
                return Err(crate::edit_review::RESERVE_UPGRADE.into());
            };
            if !self.update_hold.as_ref().ok_or_else(crate::edit_review::stale_preview)?.matches_reservation(grant)? {
                return Err(crate::edit_review::stale_preview());
            }
        }
        Ok((checked.schema, checked.upgrade.map(|u| u.to)))
    }

    /// The cache, at `expected_token`. One that is behind is read again.
    fn current(&mut self, expected_token: &str) -> Result<&mut Cache> {
        let cache = self.cache()?;
        if cache.token != expected_token {
            return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit."));
        }
        Ok(cache)
    }

    /// The review of committing `after` over the saved budget at `expected_token`. Changes nothing.
    fn preview_after(&mut self, expected_token: &str, mut after: Budget, as_of: Option<&str>) -> Result<Review> {
        if self.current(expected_token)?.token != expected_token {
            return Err(t!("CONFLICT: The budget changed. Reload it before saving your edit."));
        }
        let cache = self.cache.as_ref().expect("cache loaded");
        let patch = prepare_local(&cache.persisted, &mut after, true)?;
        crate::edit_review::review(&self.basis(cache), &patch, after.schema_version, as_of)
    }

    /// The review of `steps`, as `edit_steps` with the same `as_of` would commit them.
    pub fn preview_steps(
        &mut self,
        expected_token: &str,
        mut steps: Vec<Step>,
        as_of: Option<&str>,
    ) -> Result<Review> {
        self.current(expected_token)?;
        self.restore_steps(&mut steps)?;
        let cache = self.cache.as_ref().expect("cache loaded");
        if cache.token != expected_token {
            return Err(t!(
                "CONFLICT: The budget changed. Reload it before saving your edit."
            ));
        }
        let linked = crate::ordered_edits::enrolled(&self.connection)?;
        let save = crate::commands::execute_save(&cache.persisted, steps.clone(), linked)?;
        let review = crate::edit_review::review(
            &self.basis(cache), &save.patch, save.budget.schema_version, as_of,
        )?;
        self.reviewed_command = (!review.approvals.is_empty()).then(|| Box::new(ReviewedCommand {
            token: expected_token.to_owned(),
            steps,
            linked,
            key: review.preview_key.clone(),
            patch: save.patch,
            inverse: save.inverse,
            action: save.action,
            schema: save.budget.schema_version,
        }));
        Ok(review)
    }

    /// The review of `patch` over the saved budget, as `edit_patch` would commit it.
    pub fn preview_patch(&mut self, expected_token: &str, mut patch: Patch) -> Result<Review> {
        let cache = self.current(expected_token)?;
        cache.restore_patch(&mut patch);
        let mut after = cache.persisted.clone();
        patch.apply(&mut after);
        self.preview_after(expected_token, after, None)
    }

    /// The review of a complete budget an app sends (`edit_whole` and the native save).
    pub fn preview_budget(&mut self, expected_token: &str, mut budget: Budget) -> Result<Review> {
        let cache = self.current(expected_token)?;
        for k in HEAVY_EXTRAS {
            budget.extra.remove(*k);
        }
        for t in &mut budget.transactions {
            cache.restore(t);
        }
        crate::posting_facts::local(&cache.persisted.transactions, &mut budget.transactions, true)?;
        self.preview_after(expected_token, budget, None)
    }

    /// A copy of the file as it is now, checked to be readable, before an upgrade changes it.
    fn adoption_backup(&self) -> Result<String> {
        self.verified_backup(|| t!("A backup of this budget couldn't be made, so it wasn't upgraded. Check the space on this device and try again."))
    }

    /// A copy of the file as it is now, checked to be readable; `failed` says what didn't happen.
    fn verified_backup(&self, failed: impl Fn() -> String) -> Result<String> {
        let path = self.backup().map_err(|_| failed())?;
        // Opened for writing, though nothing writes, so closing it leaves no `-wal` or `-shm`
        // beside the backup (the copy keeps the budget's journal mode).
        let copy = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| failed())?;
        let check: String = copy.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|_| failed())?;
        let readable = copy.query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get::<_, i64>(0));
        copy.close().map_err(|_| failed())?;
        if check != "ok" || readable.is_err() {
            return Err(failed());
        }
        Ok(path)
    }

    /// Writes `patch`, relative to the cache and already validated and reviewed, leaving the
    /// budget `candidate` holds: `upgrade` is the schema it adopts.
    fn commit_inner(
        &mut self,
        expected_token: &str,
        origin: Origin,
        patch: &mut Patch,
        inverse: &mut Patch,
        candidate: &mut Candidate,
        authored: &mut Option<crate::ordered_edits::Action>,
        upgrade: Option<u32>,
    ) -> Result<Status> {
        self.check_sync_writable()?;
        if upgrade.is_some() {
            if self.status()?.token != expected_token {
                return Err(t!("CONFLICT: The database changed. Your edits are safe in the recovery draft. Fetch the database or export your draft before continuing."));
            }
            self.adoption_backup()?;
        }
        let Store {
            connection,
            path,
            id,
            cache,
            update_hold,
            ..
        } = self;
        let cache = cache.as_mut().expect("cache loaded");
        let linked = crate::ordered_edits::enrolled(connection)?;
        let entry = if linked || authored.is_some() || matches!(candidate, Candidate::Posting { .. }) {
            use crate::ordered_edits::Entry;
            let resolved = match candidate {
                Candidate::Budget(next) => Entry::resolve(
                    connection,
                    &cache.persisted,
                    next,
                    patch, authored.clone(),
                    inverse,
                    origin,
                )?,
                Candidate::Posting { field, index, changed, .. } => Entry::posting(
                    *field, linked.then_some(cache.persisted.schema_version),
                    &cache.persisted.transactions[*index],
                    changed,
                    inverse.clone(),
                    patch.schema_version,
                )?,
            };
            linked.then(|| Box::new(resolved))
        } else {
            None
        };
        if origin == Origin::User && authored.is_none() {
            *authored = entry.as_ref().map(|entry| entry.action.clone());
        }
        let status = write_locked(
            Target {
                connection,
                path,
                id,
                request: self.request.as_ref(),
                hold: update_hold,
            },
            expected_token,
            Some(&cache.token),
            || {
                t!("CONFLICT: The database changed. Your edits are safe in the recovery draft. Fetch the database or export your draft before continuing.")
            },
            upgrade,
            Rows::Changes {
                before: &cache.persisted,
                // A status change keeps every row where it is: the patch's row is all that's written.
                after: match candidate {
                    Candidate::Budget(after) => after,
                    Candidate::Posting { .. } => &cache.persisted,
                },
                patch,
                heavy_json: &cache.heavy_json,
            },
            Record::Local(entry),
        )?;
        cache.received.clear();
        cache.register = None;
        if patch.is_empty() {
            cache.token = status.token.clone();
            return Ok(status);
        }
        match candidate {
            Candidate::Posting { index, changed, .. } => {
                cache.persisted.transactions[*index].clone_from(changed)
            }
            Candidate::Budget(after) => cache.hold((**after).clone()),
        }
        if let Some(schema) = upgrade {
            cache.schema = schema;
            cache.persisted.schema_version = schema;
        }
        cache.content = std::mem::take(&mut cache.content).union(&format::required_by_patch(patch));
        cache.token = status.token.clone();
        // The save succeeded; a stale recovery file is only offered again if this fails.
        if origin == Origin::User {
            let _ = std::fs::remove_file(path.with_file_name("recovery.json"));
        }
        Ok(status)
    }

    /// Ready to edit at `expected_token`. Rows are read only if the cache doesn't hold them.
    pub fn prepare_edit(&mut self, expected_token: &str) -> Result<()> {
        self.check_sync_writable()?;
        self.current(expected_token)?;
        Ok(())
    }

    /// Runs `f` on a copy of the budget and commits what it changed. `check` sees the result as it
    /// will be stored, with new rows' times, which decide the ledger's order within a day. What it
    /// returns comes back with the edit. If either fails, everything stays as it was.
    pub fn edit<T>(
        &mut self,
        expected_token: &str,
        f: impl FnOnce(Budget) -> Result<Budget>,
        check: impl FnOnce(&Budget) -> Result<T>,
    ) -> Result<(Edit, T)> {
        self.prepare_edit(expected_token)?;
        let cache = self.cache.as_ref().expect("cache loaded");
        let after = f(cache.persisted.clone())?;
        self.commit_edit(expected_token, after, Origin::User, true, check)
    }

    /// Commits an app's steps; the reply's totals are for `month` as of `as_of`, seen on `day` (the
    /// request's `asOfDate`), so day flags such as `effectiveTarget.overdue` are right at once. A
    /// single ordinary status change reuses the last totals; other edits follow the full command
    /// path, calendar guards and validation included.
    pub fn edit_steps(
        &mut self, expected: &str, steps: Vec<Step>, month: &str, as_of: Option<&str>, day: Option<&str>,
    ) -> Result<(Edit, Summary)> {
        if let Some(day) = day {
            // Refused before anything runs: a day outside the as-of month is a bad request.
            day_context(month, as_of, day)?;
        }
        // The review of this edit binds its as-of day (`edit_review`).
        let review = std::mem::replace(&mut self.review_day, as_of.map(str::to_owned));
        let result = self.edit_steps_reviewed(expected, steps, month, as_of, day);
        self.review_day = review;
        result
    }

    fn edit_steps_reviewed(
        &mut self,
        expected: &str,
        mut steps: Vec<Step>,
        month: &str,
        as_of: Option<&str>,
        day: Option<&str>,
    ) -> Result<(Edit, Summary)> {
        self.prepare_edit(expected)?;
        let reviewed = self.reviewed_command.take().filter(|r| {
            r.token == expected && self.approval.as_ref().is_some_and(|a| a.preview_key == r.key)
        });
        let shortcut = match reviewed {
            Some(_) => None,
            None => self.posting_change(expected, &steps, month, as_of, day)?,
        };
        let result = if let Some((index, field, changed, summary)) = shortcut
        {
            let one = |row: &Transaction| Patch {
                transactions: Some(Collection {
                    upsert: vec![row.clone()],
                    delete: vec![],
                    order: None,
                }),
                ..Patch::default()
            };
            let cache = self.cache.as_ref().unwrap();
            let row = &cache.persisted.transactions[index];
            let inverse = one(row);
            let patch = one(&changed);
            let prepared = PreparedEdit {
                inverse: None,
                authored: None,
                patch,
                candidate: Candidate::Posting {
                    field, index,
                    changed: Box::new(changed),
                    inverse: Box::new(inverse),
                },
            };
            (
                self.commit_prepared(expected, Origin::User, prepared)?,
                summary,
            )
        } else {
            self.restore_steps(&mut steps)?;
            let before = &self.cache.as_ref().expect("cache loaded").persisted;
            let linked = crate::ordered_edits::enrolled(&self.connection)?;
            let result = if let Some(reviewed) = reviewed {
                if reviewed.linked != linked || reviewed.steps != steps {
                    self.reviewed_command = Some(reviewed);
                    return Err(crate::edit_review::stale_preview());
                }
                // Validate the review before consuming its generated IDs. A reservation
                // round trip must be able to resume this same patch, including after
                // a failed request. Never regenerate a deposit or its funding leg.
                if let Err(e) = self.review_edit(&reviewed.patch, reviewed.schema) {
                    self.reviewed_command = Some(reviewed);
                    return Err(e);
                }
                let mut budget = before.clone();
                reviewed.patch.clone().apply(&mut budget);
                budget.schema_version = reviewed.schema;
                crate::commands::Save {
                    budget,
                    patch: reviewed.patch,
                    inverse: reviewed.inverse,
                    action: reviewed.action,
                }
            } else {
                crate::commands::execute_save(before, steps, linked)?
            };
            // The step that made it, or its review, ended with its check.
            let summary = crate::domain::known_valid(&result.budget, || edit_totals(&result.budget, month, as_of, day))?;
            let prepared = PreparedEdit {
                inverse: Some(result.inverse),
                patch: result.patch,
                authored: result.action,
                candidate: Candidate::Budget(Box::new(result.budget)),
            };
            (
                self.commit_prepared(expected, Origin::User, prepared)?,
                summary,
            )
        };
        self.cache.as_mut().unwrap().totals = as_of.map(|reference| EditTotals {
            token: result.0.status.token.clone(),
            month: month.into(),
            as_of: reference.into(),
            day: day.map(str::to_owned),
            summary: result.1.clone(),
        });
        Ok(result)
    }

    fn posting_change(&self, expected:&str, steps:&[Step], month:&str, as_of:Option<&str>, day:Option<&str>)
        -> Result<Option<(usize, PostingField, Transaction, Summary)>> {
        let Some(cache)=self.cache.as_ref().filter(|c| c.token==expected) else {return Ok(None)};
        let b=&cache.persisted;
        if let Some((index,status,summary))=self.status_change(expected,steps,month,as_of,day)? {
            let row=&b.transactions[index];
            let mut changed=row.clone();
            crate::posting_facts::manual(&mut changed,&row.account_id,status,b.schema_version)?;
            changed.status=status;
            return Ok(Some((index,PostingField::Status,changed,summary)));
        }
        let [Step::Command { method, params }] = steps else {return Ok(None)};
        if method!="saveTransaction" || params["removeFields"].as_array().is_none_or(|r|!r.is_empty())
            || params.get("through").is_some() || params.get("asOfMonth").is_some()
            || params["transaction"].as_object().is_none_or(|r|r.len()!=2) {
            return Ok(None);
        }
        let fields=&params["transaction"];
        let Some(id)=fields["id"].as_str() else {return Ok(None)};
        let Some(index)=b.transactions.iter().position(|row|row.id==id) else {return Ok(None)};
        let row=&b.transactions[index];
        let mut changed=row.clone();
        let field=if let Some(memo)=fields["memo"].as_str() {
            changed.memo=memo.into();
            PostingField::Memo
        } else if let Some(payee)=fields["payee"].as_str() {
            changed.payee=payee.into();
            PostingField::Payee
        } else {return Ok(None)};
        if !crate::domain::valid_posting_text(&changed) {return Ok(None);}
        // Text changes invalidate views such as search. Only numeric summaries
        // are reused, under the exact revision and calculation context.
        let summary=match cache.totals.as_ref().filter(|last| last.token==expected && last.month==month
            && Some(last.as_of.as_str())==as_of && last.day.as_deref()==day) {
            Some(last)=>last.summary.clone(),
            None=>crate::domain::known_valid(b,||edit_totals(b,month,as_of,day))?,
        };
        Ok(Some((index,field,changed,summary)))
    }

    /// The clearing shortcut: a single ordinary status change, with its totals seen on `day`. The
    /// totals kept from the last edit are reused only when they were seen on the same day.
    pub(crate) fn status_change(
        &self, expected: &str, steps: &[Step], month: &str, as_of: Option<&str>, day: Option<&str>,
    ) -> Result<Option<(usize, Cleared, Summary)>> {
        let [Step::Command { method, params }] = steps else { return Ok(None) };
        let action = &params["action"];
        if method != "workflow" || action["type"] != "bulk" || action["operation"] != "status"
            || params.get("asOfMonth").is_some() || action.get("expectedAsOfMonth").is_some()
        {
            return Ok(None);
        }
        let Some(cache) = &self.cache else { return Ok(None) };
        let Some(reference) = as_of else { return Ok(None) };
        if cache.token != expected {
            return Ok(None);
        }
        let Some(ids) = action["ids"].as_array() else { return Ok(None) };
        let [Value::String(id)] = ids.as_slice() else { return Ok(None) };
        let Some(index) = cache.persisted.transactions.iter().position(|t| &t.id == id)
            else { return Ok(None) };
        let row = &cache.persisted.transactions[index];
        let account = action["accountId"].as_str().unwrap_or("all");
        let status = match action["value"].as_str() {
            Some("cleared") => Cleared::Cleared,
            Some("uncleared") => Cleared::Uncleared,
            _ => return Ok(None),
        };
        if row.status == status || row.status == Cleared::Reconciled
            || (account != "all" && account != row.account_id)
            || row.transfer_account_id.is_some()
            || row.splits.iter().any(|s| crate::ledger::transfer(s).is_some())
        {
            return Ok(None);
        }
        // Status only partitions the account balance. Spending, reservations,
        // future plans and net worth all use the full signed amount.
        let mut summary = match &cache.totals {
            Some(last) if last.token == expected && last.month == month && last.as_of == reference
                && last.day.as_deref() == day => {
                last.summary.clone()
            }
            // A first tap still needs totals, but no budget copies or diff passes.
            _ if !cache.persisted.extra.contains_key(crate::investments::KEY) => {
                crate::domain::known_valid(&cache.persisted, || edit_totals(&cache.persisted, month, Some(reference), day))?
            }
            _ => return Ok(None),
        };
        let Some(a) = summary.accounts.iter_mut().find(|a| a.id == row.account_id)
            else { return Ok(None) };
        // The cached delta only describes accounts whose cleared totals also hold today.
        let effective = day.map(str::to_owned)
            .or_else(|| crate::engine::calculation_day(&cache.persisted, reference));
        if effective.is_some_and(|d| row.date > d) || a.cleared_through_today.is_some() {
            return Ok(None);
        }
        let delta = if status == Cleared::Cleared { row.amount } else { -row.amount };
        a.cleared += delta;
        a.uncleared -= delta;
        summary.validate_numeric_range()?;
        Ok(Some((index, status, summary)))
    }

    /// Puts back what an app's steps may have left out, as `edit_whole` does for a whole budget.
    /// Runs after `prepare_edit`. A step finds what an earlier one sent, but in `sent`, not in the
    /// cache: the edit can still be refused, and `commit_edit` keeps what it actually stored.
    pub fn restore_steps(&mut self, steps: &mut [Step]) -> Result<()> {
        let cache = self.cache()?;
        let mut sent = HashMap::new();
        let mut restore = |t: &mut Transaction| {
            let kept = sent.get(&t.id).or_else(|| cache.hidden.get(&t.id));
            restore_hidden(t, kept);
            keep_hidden(&mut sent, [&*t]);
        };
        for step in steps {
            match step {
                Step::Patch { patch } => {
                    if touches_heavy(patch) {
                        return Err("A step can't change heavy extras.".into());
                    }
                    if let Some(c) = &mut patch.transactions {
                        c.upsert.iter_mut().for_each(&mut restore);
                    }
                }
                // Sparse commands are expanded by the engine against the current
                // persisted row, including hidden fields and prior steps in this Save.
                Step::Command { method, params } if method == "saveTransaction" && !params["removeFields"].is_array() => {
                    if let Some(record) = params.get_mut("transaction") {
                        let mut t: Transaction = serde_json::from_value(record.take())
                            .map_err(|e| format!("Invalid transaction: {e}"))?;
                        restore(&mut t);
                        *record = serde_json::to_value(&t).map_err(error)?;
                    }
                }
                Step::Command { .. } => {}
            }
        }
        Ok(())
    }

    /// A complete budget an app sent, as an edit.
    pub fn edit_whole(&mut self, expected_token: &str, mut budget: Budget) -> Result<Edit> {
        self.prepare_edit(expected_token)?;
        let cache = self.cache.as_ref().expect("cache loaded");
        for k in HEAVY_EXTRAS {
            budget.extra.remove(*k);
        }
        for t in &mut budget.transactions {
            cache.restore(t);
        }
        crate::posting_facts::local(&cache.persisted.transactions, &mut budget.transactions, true)?;
        self.commit_edit(expected_token, budget, Origin::User, false, |_| Ok(())).map(|(edit, _)| edit)
    }

    /// Undo and redo: `patch` as it stands, with nothing stamped. A restored transaction is new
    /// to the diff, and a legacy one with no time must not gain today's.
    pub fn edit_patch(&mut self, expected_token: &str, patch: Patch) -> Result<Edit> {
        self.history_patch(expected_token, patch, Some(self.status()?.revision))
    }

    /// The original revision names the exact local journal row, even after
    /// several Undos. Redo supplies no withdrawal target and gets a fresh ID.
    pub fn history_patch(&mut self, expected_token: &str, patch: Patch, undo_revision: Option<i64>) -> Result<Edit> {
        let revision = undo_revision.unwrap_or(self.status()?.revision);
        self.history_step(expected_token, patch, revision, undo_revision.is_none())
    }

    pub fn history_step(&mut self, expected_token: &str, patch: Patch, revision: i64, redo: bool) -> Result<Edit> {
        let undo_revision = (!redo).then_some(revision);
        let origin = undo_revision.map_or(Origin::Redo(revision), Origin::Undo);
        self.prepare_edit(expected_token)?;
        if touches_heavy(&patch) {
            // The cache never holds heavy keys, so apply can't delete one: the whole budget is saved.
            let (before, _) = self.saved()?;
            let mut after = before.clone();
            patch.apply(&mut after);
            // Settled here, as the save will be, so the edit and its inverse are what was saved.
            crate::investments::settle(&mut after);
            let status = self.save_reviewed_inner(&after, expected_token, false, origin)?;
            return Ok(Edit {
                patch: Patch::diff(&before, &after),
                inverse: Patch::diff(&after, &before),
                status,
            });
        }
        let withdrawn = match undo_revision {
            Some(id) => crate::ordered_edits::without_tail(&self.connection,id,&patch)?,
            None => None,
        };
        let before = &self.cache.as_ref().unwrap().persisted;
        let edit = if let Some(after) = withdrawn {
            self.commit_edit(expected_token,after,Origin::Withdraw(revision),false,|_|Ok(()))?.0
        } else if let Some((mut after, action)) = crate::ordered_edits::history_plan(&self.connection,revision,before)? {
            let patch = prepare_local(before,&mut after,false)?;
            self.commit_prepared(expected_token, origin, PreparedEdit {
                patch, inverse: None, authored:Some(action), candidate:Candidate::Budget(Box::new(after)),
            })?
        } else {
            self.commit_edit(expected_token,self.apply_history_patch(patch),origin,false,|_|Ok(()))?.0
        };
        // Rebuilt, as `save` does when an undo ends there. An undo can take `source` off a row or
        // remove the row, and a copy left here would put it back on the row's next edit.
        let Cache { persisted, hidden, .. } = self.cache.as_mut().expect("cache loaded");
        hidden.clear();
        keep_hidden(hidden, &persisted.transactions);
        Ok(edit)
    }

    fn apply_history_patch(&self,patch:Patch)->Budget {
        let mut after=self.cache.as_ref().expect("cache loaded").persisted.clone();
        patch.apply(&mut after);
        after
    }

    /// Whether `budget` carries the saved heavy extras. False when it leaves them out.
    pub fn heavy_unchanged(&mut self, expected_token: &str, budget: &Budget) -> Result<bool> {
        self.prepare_edit(expected_token)?;
        let cache = self.cache.as_ref().expect("cache loaded");
        Ok(HEAVY_EXTRAS
            .iter()
            .all(|k| cache.heavy.get(*k) == budget.extra.get(*k)))
    }

    /// Commits `after`. `recover`: this is an edit, which owns the recovery file. It
    /// writes one only if the commit fails, and a successful edit clears any left by an earlier
    /// failure, as a save does. False, for undo and redo: the file isn't touched at all.
    fn commit_edit<T>(
        &mut self,
        expected_token: &str,
        mut after: Budget,
        origin: Origin,
        stamp: bool,
        check: impl FnOnce(&Budget) -> Result<T>,
    ) -> Result<(Edit, T)> {
        let before = &self.cache.as_ref().expect("cache loaded").persisted;
        let patch = prepare_local(before, &mut after, stamp)?;
        let checked = check(&after)?;
        let prepared = PreparedEdit {
            inverse: None,
            authored: None,
            patch,
            candidate: Candidate::Budget(Box::new(after)),
        };
        Ok((
            self.commit_prepared(expected_token, origin, prepared)?,
            checked,
        ))
    }

    fn commit_prepared(
        &mut self,
        expected_token: &str,
        origin: Origin,
        PreparedEdit {
            mut patch,
            mut candidate,
            mut authored,
            inverse,
        }: PreparedEdit,
    ) -> Result<Edit> {
        let recover = origin == Origin::User;
        let requested = match &candidate {
            Candidate::Budget(after) => after.schema_version,
            Candidate::Posting { .. } => self.cache.as_ref().expect("cache loaded").schema,
        };
        let (schema, upgrade) = self.review_edit(&patch, requested)?;
        let cache = self.cache.as_mut().expect("cache loaded");
        patch.schema_version = (schema > cache.persisted.schema_version).then_some(schema);
        let mut inverse = match &mut candidate {
            Candidate::Posting { inverse, .. } => std::mem::take(&mut **inverse),
            Candidate::Budget(after) => {
                after.schema_version = schema;
                if recover && authored.is_none() {
                    if let Some(rows) = &mut patch.transactions {
                        crate::split_identity::identify_new_splits(
                            &cache.persisted.transactions,
                            &mut after.transactions,
                            &mut rows.upsert,
                            crate::ordered_edits::enrolled(&self.connection)?,
                        );
                    }
                }
                let inverse = inverse.unwrap_or_else(|| patch.inverse(&cache.persisted, after));
                if recover {
                    crate::subcategories::check_patch(
                        &cache.persisted,
                        after,
                        &patch,
                        crate::subcategories::Mode::Check,
                    )?;
                }
                if let Some(c) = &patch.transactions {
                    keep_hidden(&mut cache.hidden, &c.upsert);
                }
                inverse
            }
        };
        match self.commit_inner(
            expected_token,
            origin,
            &mut patch,
            &mut inverse,
            &mut candidate,
            &mut authored,
            upgrade,
        ) {
            Ok(status) => {
                // A no-op save has always cleared a stale recovery file; commit's empty path doesn't.
                if recover && patch.is_empty() {
                    let _ = self.discard_recovery();
                }
                Ok(Edit {
                    patch,
                    inverse,
                    status,
                })
            }
            Err(error) => {
                // Before invalidating: save_recovery needs the cache and its token.
                if recover {
                    let _ = self.save_recovery(&candidate, authored.as_ref());
                }
                self.invalidate_draft();
                Err(error)
            }
        }
    }

    /// Replaces the complete budget (imports, restores, copies and new budgets). Heavy extras in
    /// `budget` are stored too. Trusted: it keeps the budget's schema floor and adopts what the
    /// content needs without asking, after a verified backup of anything already saved. A user's
    /// own edit goes through `save_reviewed`.
    pub fn save(&mut self, budget: &Budget, expected_token: &str) -> Result<Status> {
        self.save_at(budget, expected_token, 0, false, Origin::User)
    }

    /// Only the recovery publisher may use this on its reserved file. A nonempty
    /// first revision proves that every checkpoint committed in the same WAL
    /// transaction. Verify a prior commit before resuming a failed publication.
    pub(crate) fn initialize_recovery(
        &mut self, budget: &mut Budget, drafts: &[crate::sync_storage::EditorCheckpoint],
    ) -> Result<()> {
        self.check_sync_writable()?;
        let status = self.status()?;
        validate(budget)?;
        let (file, schema) = self.floor_for(budget, 0)?;
        budget.schema_version = schema.max(file);
        if !status.saved_at.is_empty() {
            if status.revision != 1 || self.saved()?.0 != *budget || self.editor_checkpoints()? != drafts {
                return Err("The unfinished recovery copy changed.".into());
            }
            return Ok(());
        }
        write_locked(
            Target {
                connection: &mut self.connection, path: &self.path, id: &self.id,
                request: None, hold: &self.update_hold,
            },
            &status.token, None, || "The recovery destination changed.".into(),
            (schema > file).then_some(schema), Rows::Whole(budget), Record::Recovery(drafts),
        )?;
        Ok(())
    }

    /// `save` for an edit the person makes: refused without the approvals it needs, as every
    /// other edit is (`edit_review`).
    pub fn save_reviewed(&mut self, budget: &Budget, expected_token: &str) -> Result<Status> {
        self.save_reviewed_inner(budget, expected_token, false, Origin::User)
    }

    /// `save_reviewed` of a complete budget an app sends as a new edit (a native save that also
    /// changes heavy extras): its subcategory choices are checked as `commit_edit` checks them.
    /// Undo and Redo replay history through `save_reviewed` unchecked.
    pub fn save_checked(&mut self, budget: &Budget, expected_token: &str) -> Result<Status> {
        self.save_reviewed_inner(budget, expected_token, true, Origin::User)
    }

    fn save_reviewed_inner(&mut self, budget: &Budget, expected_token: &str, check: bool, origin: Origin) -> Result<Status> {
        self.check_sync_writable()?;
        self.current(expected_token)?;
        let (mut light, heavy) = split(budget.clone());
        let persisted = &self.cache.as_ref().expect("cache loaded").persisted;
        if check { crate::posting_facts::local(&persisted.transactions, &mut light.transactions, true)?; }
        let patch = prepare_local(persisted, &mut light, false)?;
        if check {
            crate::subcategories::check_patch(persisted, &light, &patch, crate::subcategories::Mode::Check)?;
        }
        let (schema, _) = self.review_edit(&patch, light.schema_version)?;
        light.extra.extend(heavy);
        self.save_at(&light, expected_token, schema, false, origin)
    }

    /// The schema a complete `budget` is saved at over this file: never below the file's, nor
    /// below `minimum`. Reads every record.
    fn floor_for(&self, budget: &Budget, minimum: u32) -> Result<(u32, u32)> {
        let (_, file) = versions(&self.connection)?;
        Ok((file, format::floor(file, budget.schema_version, format::required(budget).schema).max(minimum)))
    }

    /// Before a trusted write adopts a newer schema: a verified backup, unless nothing is saved
    /// yet or the caller already made one.
    fn backup_before_adopting(&self, expected_token: &str, backed_up: bool) -> Result<()> {
        let status = self.status()?;
        if status.token != expected_token {
            return Err(t!("CONFLICT: The database changed. Your edits are safe in the recovery draft. Fetch the database or export your draft before continuing."));
        }
        if !backed_up && !status.saved_at.is_empty() {
            self.adoption_backup()?;
        }
        Ok(())
    }

    fn save_at(
        &mut self,
        budget: &Budget,
        expected_token: &str,
        minimum: u32,
        backed_up: bool,
        origin: Origin,
    ) -> Result<Status> {
        self.check_sync_writable()?;
        // Full local saves have the same durable identities as command saves.
        let mut saved = budget.clone();
        let prior = if crate::ordered_edits::enrolled(&self.connection)? {
            let (before, _) = self.saved()?;
            crate::ordered_edits::prepare_links(&before, &mut saved);
            crate::split_identity::identify_saved_splits(
                &before.transactions,
                &mut saved.transactions,
            );
            Some(before)
        } else {
            None
        };
        validate(&saved)?;
        let (file, schema) = self.floor_for(&saved, minimum)?;
        saved.schema_version = schema.max(file);
        let entry = if let Some(before) = prior {
            let mut forward = Patch::diff(&before, &saved);
            let mut inverse = forward.inverse(&before, &saved);
            Some(Box::new(crate::ordered_edits::Entry::resolve(
                &self.connection,
                &before,
                &mut saved,
                &mut forward, None,
                &mut inverse,
                origin,
            )?))
        } else {
            None
        };
        if schema > file {
            self.backup_before_adopting(expected_token, backed_up)?;
        }
        let Store {
            connection,
            path,
            id,
            update_hold,
            ..
        } = self;
        let status = write_locked(
            Target {
                connection,
                path,
                id,
                request: self.request.as_ref(),
                hold: update_hold,
            },
            expected_token,
            None,
            || {
                t!("CONFLICT: The database changed. Your edits are safe in the recovery draft. Fetch the database or export your draft before continuing.")
            },
            (schema > file).then_some(schema),
            Rows::Whole(&saved),
            Record::Local(entry),
        )?;
        self.remember(saved, status.token.clone())?;
        Ok(status)
    }

    /// The version this budget last synced as and its cloud revision: the base the next sync's
    /// merge compares both sides with. Without heavy extras. One that can't be read is treated
    /// as missing, which only makes the next merge ask more.
    pub fn sync_base(&self) -> Result<Option<(u64, Budget)>> {
        Self::base_from(&self.connection)
    }
    pub(crate) fn base_from(connection: &Connection) -> Result<Option<(u64, Budget)>> {
        use rusqlite::OptionalExtension;
        use std::io::Read;
        let row: Option<(i64, Vec<u8>)> = connection
            .query_row("SELECT revision,data FROM sync_base WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(error)?;
        Ok(row.and_then(|(revision, data)| {
            let mut json = Vec::new();
            flate2::read::GzDecoder::new(&data[..])
                .read_to_end(&mut json)
                .ok()?;
            Some((revision as u64, serde_json::from_slice(&json).ok()?))
        }))
    }
    /// Records `base` as published on the first sync protocol at `revision`, and retires the
    /// edits it carried. Only the test writer of that protocol (`cloud::legacy` in the services
    /// crate) still publishes there.
    #[cfg(any(test, feature = "test-support"))]
    pub fn acknowledge_legacy(&self, revision: u64, base: &Budget, through: i64) -> Result<()> {
        let tx = self.connection.unchecked_transaction().map_err(error)?;
        write_sync_base(&tx, revision, base)?;
        crate::ordered_edits::retire(&tx, through)?;
        tx.commit().map_err(error)
    }
    /// As if this budget last synced before sync bases were kept.
    #[cfg(any(test, feature = "test-support"))]
    pub fn forget_sync_base(&self) -> Result<()> {
        self.connection
            .execute("DELETE FROM sync_base", [])
            .map_err(error)?;
        Ok(())
    }
    /// Saves a budget sync merged or downloaded together with its new sync base, in one
    /// transaction, so a merge can never be applied twice. Only rows that differ are written,
    /// and heavy extras stay as they are.
    pub fn save_synced(
        &mut self,
        budget: &Budget,
        expected_token: &str,
        revision: u64,
        base: &Budget,
    ) -> Result<Status> {
        self.check_sync_writable()?;
        validate(budget)?;
        let (budget, _) = split(budget.clone());
        self.save_received(budget, expected_token, Record::Base { revision, base })
    }

    /// Commits received content, account-scoped ancestry and any frozen outgoing request
    /// together. The library delivery slot is deliberately a later, replayable transaction.
    pub fn save_sync_v2(
        &mut self,
        budget: &Budget,
        expected_token: &str,
        binding: &crate::sync_storage::Binding,
        intent: Option<&crate::sync_storage::UploadIntent>,
    ) -> Result<Status> {
        self.save_sync_v2_inner(std::borrow::Cow::Borrowed(budget), expected_token, binding, intent, ReceiveMode::Download, &[], false, &[], None, None)
    }

    pub fn save_merge_with_notices(&mut self, budget: &Budget, expected_token: &str,
        binding: &crate::sync_storage::Binding, intent: Option<&crate::sync_storage::UploadIntent>,
        notices: &[String]) -> Result<Status> {
        self.save_sync_v2_inner(std::borrow::Cow::Borrowed(budget), expected_token, binding, intent, ReceiveMode::Merge, notices, false, &[], None, None)
    }

    /// A clean old incarnation may follow an explicit remote restore automatically. Unknown
    /// outcomes, saved edits and checkpoints must be preserved/reconciled before rebinding.
    pub fn adopt_sync_v2(
        &mut self,
        budget: &Budget,
        expected_token: &str,
        binding: &crate::sync_storage::Binding,
    ) -> Result<Status> {
        self.save_sync_v2_inner(std::borrow::Cow::Borrowed(budget), expected_token, binding, None, ReceiveMode::Adopt, &[], false, &[], None, None)
    }

    /// Install the writer fence, cursor, projection and queue in one transaction.
    /// A receiving device is protected even before it authors its first edit.
    pub fn receive_actions(
        &mut self,
        budget: &Budget,
        token: &str,
        binding: &crate::sync_storage::Binding,
        notices: &[String],
        adopting: bool,
    ) -> Result<Status> {
        let mode = if adopting {
            ReceiveMode::Adopt
        } else {
            ReceiveMode::Merge
        };
        self.save_sync_v2_inner(std::borrow::Cow::Borrowed(budget), token, binding, None, mode, notices, true, &[], None, None)
    }

    pub fn receive_verified(&mut self, budget: &Budget, token: &str,
        binding: &crate::sync_storage::Binding, notices: &[String], stream: bool, delivered: &[String]) -> Result<Status> {
        self.save_sync_v2_inner(std::borrow::Cow::Borrowed(budget), token, binding, None, ReceiveMode::Merge, notices, stream, delivered, None, None)
    }

    /// The personal cursor and learned field names describe this exact
    /// projection. Persist them even when only the learned names changed.
    pub fn install_download(
        &mut self,
        binding: &crate::sync_storage::Binding,
        token: &str,
        stream: bool,
        adopting: bool,
        own: Option<&crate::sync_storage::OwnRecord>,
    ) -> Result<Status> {
        let mode = if adopting { ReceiveMode::Adopt } else if stream { ReceiveMode::Merge } else { ReceiveMode::Download };
        self.save_sync_v2_inner(std::borrow::Cow::Borrowed(&binding.base), token, binding, None,
            mode, &[], stream, &[], None, own)
    }

    pub fn receive_after_lookup(&mut self, budget: Budget, token: &str,
        binding: &crate::sync_storage::Binding, notices: &[String], stream: bool, retired: &[String], withdrawn: Option<&str>,
        own: Option<&crate::sync_storage::OwnRecord>) -> Result<Status> {
        self.save_sync_v2_inner(std::borrow::Cow::Owned(budget), token, binding, None, ReceiveMode::Merge, notices, stream, retired, withdrawn, own)
    }

    fn save_sync_v2_inner(
        &mut self,
        budget: std::borrow::Cow<'_, Budget>,
        expected_token: &str,
        binding: &crate::sync_storage::Binding,
        intent: Option<&crate::sync_storage::UploadIntent>,
        mode: ReceiveMode,
        notices: &[String],
        actions: bool,
        delivered: &[String],
        withdrawn: Option<&str>,
        own: Option<&crate::sync_storage::OwnRecord>,
    ) -> Result<Status> {
        let adopting = matches!(mode, ReceiveMode::Adopt);
        if !adopting {
            self.check_resource(false)?;
            self.check_receive()?;
        }
        // Incoming changes to the same budget wait only for editors that may still be open.
        // Replacing it with another incarnation waits for every draft, a dead process's too.
        let held = if adopting {
            self.editor_checkpoints()?
        } else {
            self.live_editor_checkpoints()?
        };
        if !held.is_empty() {
            return Err(t!("Save your changes first."));
        }
        if adopting && self.folder().join("recovery.json").exists() {
            return Err(
                "Resolve this budget's recovery before adopting another incarnation.".into(),
            );
        }
        validate(&budget)?;
        crate::sync_storage::valid_identity(&binding.identity)?;
        let (budget, _) = split(budget.into_owned());
        if let Some(intent) = intent {
            if intent.identity != binding.identity
                || intent.expected_version != binding.remote_version
                || intent.candidate != budget
            {
                return Err(
                    "The prepared upload does not match the merged budget and cloud base.".into(),
                );
            }
        } else if !matches!(mode, ReceiveMode::Merge) && budget != binding.base {
            return Err(
                "A merged budget needs a durable upload intent before it can be saved.".into(),
            );
        }
        // The services put the floor on what they seal and bind (cloud/v2.rs), so the floor
        // `save_received` keeps changes nothing they compared.
        // Persist the parent and the pending changes atomically. Until a request
        // can actually be sent, this is the same restart queue as any local save.
        let dirty = intent.is_some() || budget != binding.base || (actions && !adopting && self.has_undelivered(delivered)?);
        let mut correction = None;
        let mut budget = budget;
        if matches!(mode, ReceiveMode::Merge) && intent.is_none()
            && !crate::posting_facts::enabled(budget.schema_version) && access_stamp(&self.connection)?.is_none() {
            if let Some(mut next) = crate::ordered_edits::actions::legacy::displaced(&self.cache()?.persisted, &budget)? {
                let mut forward = Patch::diff(&budget, &next);
                let mut inverse = forward.inverse(&budget, &next);
                correction = Some(Box::new(crate::ordered_edits::Entry::resolve(
                    &self.connection, &budget, &mut next, &mut forward, None, &mut inverse, Origin::User,
                )?));
                validate(&next)?;
                budget = next;
            }
        }
        self.save_received(budget, expected_token, Record::V2 { binding, intent, adopting, dirty, notices, actions, delivered, withdrawn, own, correction })
    }

    /// Received content, without heavy extras (the saved ones stay): kept at the file's floor,
    /// adopting what it needs after a verified backup, as a restore does, and written with its
    /// sync record. The caller validated it; the engine has already applied the ordered edits.
    fn save_received(&mut self, mut budget: Budget, expected_token: &str, record: Record<'_>) -> Result<Status> {
        if self.cache()?.token != expected_token {
            return Err(t!("CONFLICT: The database changed while syncing. Sync tries again shortly."));
        }
        let (file, schema) = self.floor_for(&budget, 0)?;
        if schema > file && !self.status()?.saved_at.is_empty() {
            // The same revision may already have been protected by a
            // competing edit or an interrupted adoption.
            self.backup_before_merge()?;
        }
        budget.schema_version = schema;
        let Store { connection, path, id, cache, update_hold, .. } = self;
        let cache = cache.as_mut().expect("cache loaded");
        let patch = Patch::diff(&cache.persisted, &budget);
        let access = access_stamp(connection)?;
        let eligible = matches!(&record, Record::V2 { actions: true, adopting: false, dirty: false, correction: None, .. })
            && cache.schema == schema;
        let status = write_locked(
            Target { connection, path, id, request:None, hold: update_hold },
            expected_token,
            Some(&cache.token),
            || t!("CONFLICT: The database changed while syncing. Sync tries again shortly."),
            (schema > file).then_some(schema),
            Rows::Changes {
                before: &cache.persisted,
                after: &budget,
                patch: &patch,
                heavy_json: &cache.heavy_json,
            },
            record,
        );
        let status = match status {
            Ok(status) => status,
            Err(error) => {
                self.invalidate_draft();
                return Err(error);
            }
        };
        cache.register = None;
        cache.schema = schema;
        cache.content = std::mem::take(&mut cache.content).union(&format::required_by_patch(&patch));
        cache.totals = None;
        if let Some(rows) = &patch.transactions {
            for id in rows.delete.iter().chain(rows.upsert.iter().map(|t| &t.id)) {
                cache.hidden.remove(id);
            }
            keep_hidden(&mut cache.hidden, &rows.upsert);
        }
        cache.received.record(access, expected_token, &status.token, eligible, patch);
        cache.hold(budget);
        cache.token = status.token.clone();
        Ok(status)
    }

    /// Applies due schedules to the saved budget and commits them.
    pub fn run_schedules(&mut self, expected_token: &str, through: &str) -> Result<Snapshot> {
        let mut status = self.status()?;
        if status.token != expected_token {
            return Err(t!("CONFLICT: Database changed before scheduled posting."));
        }
        // While a newer UrBudget's cloud copy holds the budget, nothing is posted (plan 5.4): what
        // comes due waits for the update, and the window's upkeep isn't told of a refusal.
        let held = self.update_held()?;
        let enrolled=crate::ordered_edits::enrolled(&self.connection)?;
        let cache = self.current(expected_token)?;
        let before = &cache.persisted;
        let mut next = before.clone();
        // Transactions dated ahead are scheduled ones; then whatever is due is entered.
        if !held {
            crate::schedules::schedule_future(&mut next, through)?;
            crate::schedules::apply(&mut next, through, None, None, false)?;
        }
        if next != *before {
            finalize_local(before,&mut next,false)?;
            let patch = Patch::capture(before,&next,None);
            // A schedule's archived choice coming back is the schedule's own, not a new pick.
            crate::subcategories::check_patch(before, &next, &patch, crate::subcategories::Mode::Schedules)?;
            let inverse=patch.inverse(before,&next);
            let authored=enrolled
                .then(||crate::ordered_edits::Action::command(before,patch.clone(),&inverse,crate::commands::CommandWrites::Advance))
                .transpose()?;
            let prepared = PreparedEdit { inverse:Some(inverse), authored, patch, candidate: Candidate::Budget(Box::new(next)) };
            status = self.commit_prepared(expected_token, Origin::Schedule, prepared)?.status;
            // As every save does, this one ends the recovery an earlier failed edit left.
            let _ = self.discard_recovery();
        }
        let persisted = &self.current(&status.token)?.persisted;
        Ok(Snapshot {
            budget: persisted.clone(),
            token: status.token,
            saved_at: status.saved_at,
            database_path: status.database_path,
        })
    }

    pub fn backup(&self) -> Result<String> {
        let directory = self
            .path
            .parent()
            .ok_or_else(|| t!("Missing database directory"))?
            .join("backups");
        std::fs::create_dir_all(&directory).map_err(error)?;
        let path = directory.join(format!(
            "budget-{}.sqlite3",
            Utc::now().format("%Y%m%d-%H%M%S-%f")
        ));
        {
            let mut destination = Connection::open(&path).map_err(error)?;
            let backup =
                rusqlite::backup::Backup::new(&self.connection, &mut destination).map_err(error)?;
            backup
                .run_to_completion(64, Duration::from_millis(5), None)
                .map_err(error)?;
        }
        self.retain_backups()?;
        if !path.is_file() {
            return Err(t!("The sync backup was removed by retention. Keep all backups or check the device date before continuing."));
        }
        Ok(path.to_string_lossy().into_owned())
    }

    /// A portable, complete snapshot of the saved budget, accepted by Restore's JSON picker.
    /// Android shares this file; internal pre-import/sync backups remain SQLite snapshots.
    pub fn backup_portable(&mut self) -> Result<String> {
        let (budget, _) = self.saved()?;
        self.backup_sync_version(&budget)
    }

    /// Retains the complete offered version before an explicit whole-budget sync choice.
    /// This writes only a normal portable backup; the saved budget, editor draft and sync
    /// ancestry remain untouched. The user's usual backup retention policy still applies.
    pub fn backup_sync_version(&self, budget: &Budget) -> Result<String> {
        use std::io::Write;
        validate(budget)?;
        let bytes = serde_json::to_vec_pretty(budget).map_err(error)?;
        let directory = self.folder().join("backups");
        std::fs::create_dir_all(&directory).map_err(error)?;
        for attempt in 0..100 {
            let stamp = Utc::now() + chrono::Duration::nanoseconds(attempt);
            let path = directory.join(format!("budget-{}.json", stamp.format("%Y%m%d-%H%M%S-%f")));
            let temporary = path.with_extension("json.tmp");
            let mut options = std::fs::OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            // The temporary name reserves this timestamp across simultaneous writers.
            let mut file = match options.open(&temporary) {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(error(e)),
            };
            if path.exists() {
                drop(file);
                std::fs::remove_file(&temporary).map_err(error)?;
                continue;
            }
            let result = (|| -> Result<()> {
                file.write_all(&bytes).map_err(error)?;
                file.sync_all().map_err(error)?;
                drop(file);
                #[cfg(windows)]
                {
                    use std::os::windows::ffi::OsStrExt;
                    #[link(name = "kernel32")]
                    extern "system" {
                        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
                    }
                    let from: Vec<u16> =
                        temporary.as_os_str().encode_wide().chain(Some(0)).collect();
                    let to: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
                    // SAFETY: both UTF-16 paths are NUL terminated and live through the call.
                    // WRITE_THROUGH publishes durably without replacing an existing backup.
                    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0x8) } == 0 {
                        return Err(error(std::io::Error::last_os_error()));
                    }
                }
                #[cfg(not(windows))]
                {
                    std::fs::rename(&temporary, &path).map_err(error)?;
                    std::fs::File::open(&directory)
                        .map_err(error)?
                        .sync_all()
                        .map_err(error)?;
                    // Also persist creation of the backup directory itself on its first use.
                    std::fs::File::open(self.folder())
                        .map_err(error)?
                        .sync_all()
                        .map_err(error)?;
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = std::fs::remove_file(&temporary);
                return Err(e);
            }
            self.retain_backups()?;
            // A clock rollback can make this copy sort before existing backups. Never
            // authorize replacing a version if retention already removed its recovery copy.
            if !path.is_file() {
                return Err(t!("The sync backup was removed by retention. Keep all backups or check the device date before continuing."));
            }
            return Ok(path.to_string_lossy().into_owned());
        }
        Err(t!("Could not reserve a unique backup filename. Try again."))
    }

    /// Reuse a verified snapshot on retry. Revision equality alone is
    /// insufficient after a restore. Compare the full file content too.
    pub fn backup_before_merge(&self) -> Result<String> {
        let dir = self.folder().join("backups");
        let newest = std::fs::read_dir(dir).into_iter().flatten().flatten()
            .map(|entry| entry.path()).filter(|p| p.extension().is_some_and(|ext| ext == "sqlite3"))
            .max();
        if let Some(path) = newest {
            let matches = || -> Result<bool> {
                let conn = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
                let rev: i64 = conn.query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0)).map_err(error)?;
                if self.status()?.revision != rev { return Ok(false); }
                let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(error)?;
                let schema = versions(&self.connection)?.1;
                Ok(check == "ok" && versions(&conn)?.1 == schema &&
                    read_rows(&conn, schema)? == read_rows(&self.connection, schema)?)
            };
            if matches().unwrap_or(false) { return Ok(path.to_string_lossy().into_owned()); }
        }
        self.verified_backup(|| t!("A backup of this budget couldn't be made, so it wasn't restored. Check the space on this device and try again."))
    }

    /// The recovery copy of a cloud version whose competing labels or names a merge settled for
    /// this device (brief 01, plan 5.1): an identical copy already in Backups is reused, so a
    /// retried merge of the same version writes none; otherwise one is written and verified by
    /// [`Store::backup_sync_version`]. Returns the copy's path.
    pub fn sync_recovery_copy(&self, budget: &Budget) -> Result<String> {
        let bytes = serde_json::to_vec_pretty(budget).map_err(error)?;
        let directory = self.folder().join("backups");
        let existing = std::fs::read_dir(&directory).into_iter().flatten().flatten().map(|e| e.path()).find(|path| {
            path.extension().is_some_and(|e| e == "json")
                && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("budget-"))
                && std::fs::metadata(path).is_ok_and(|m| m.len() == bytes.len() as u64)
                && std::fs::read(path).is_ok_and(|b| b == bytes)
        });
        match existing {
            Some(path) => Ok(path.to_string_lossy().into_owned()),
            None => self.backup_sync_version(budget),
        }
    }

    /// Restoring is a complete replacement, not an edit patch: omitted optional/hidden
    /// fields must not survive from the previous budget. Keep a readable pre-restore copy.
    pub fn restore_backup(&mut self, budget: &Budget, expected_token: &str) -> Result<Snapshot> {
        self.check_sync_writable()?;
        validate(budget)?;
        if self.status()?.token != expected_token {
            return Err(t!(
                "CONFLICT: The database changed. Fetch the saved budget before restoring."
            ));
        }
        // A user-initiated replacement is authoring, unlike receiving a remote
        // snapshot or publishing a recovery copy. Protect the recovery draft too.
        let (current, requested) = self.floor_for(budget, 0)?;
        format::check_authoring(current, requested)?;
        // A restore can adopt a newer format. Verify the retained copy before writing.
        self.verified_backup(|| t!("A backup of this budget couldn't be made, so it wasn't restored. Check the space on this device and try again."))?;
        self.save_at(budget, expected_token, 0, true, Origin::User)?;
        let _ = self.discard_recovery();
        self.load_light()
    }

    /// Deletes all but the newest `keep` backups this app made (timestamped SQLite/JSON files in
    /// the budget's backups folder). Other files there are never touched. Returns how many went.
    pub fn prune_backups(&self, keep: usize) -> Result<usize> {
        if keep == 0 {
            return Ok(0);
        }
        let directory = self
            .path
            .parent()
            .ok_or_else(|| t!("Missing database directory"))?
            .join("backups");
        let Ok(entries) = std::fs::read_dir(&directory) else {
            return Ok(0);
        };
        let mut backups: Vec<_> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(is_backup_name)
            })
            .collect();
        // Timestamped names sort oldest first.
        backups.sort();
        let excess = backups.len().saturating_sub(keep);
        for path in &backups[..excess] {
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(error(e)),
            }
        }
        Ok(excess)
    }

    fn recovery_path(&self) -> PathBuf {
        self.path.with_file_name("recovery.json")
    }
    /// Writes the changes of an edit that couldn't be saved (not the whole budget) next to the
    /// database, so they can be restored or exported.
    fn save_recovery(&self, candidate: &Candidate, action: Option<&crate::ordered_edits::Action>) -> Result<()> {
        let Some(cache) = &self.cache else {
            return Ok(());
        };
        let path = self.recovery_path();
        let patch = match candidate {
            Candidate::Budget(after) => Patch::diff(&cache.persisted, after),
            Candidate::Posting { index, changed, .. } => {
                let mut after = cache.persisted.clone();
                after.transactions[*index].clone_from(changed);
                Patch::diff(&cache.persisted, &after)
            }
        };
        if patch.is_empty() {
            if path.exists() {
                std::fs::remove_file(path).map_err(error)?;
            }
            return Ok(());
        }
        let mut draft = serde_json::json!({
            "version": 2,
            "baseRevision": revision(&cache.token),
            "patch": patch,
        });
        if let Some(recorded) = action {
            draft["version"] = 3.into();
            draft["budgetId"] = self.id.clone().into();
            draft["action"] = serde_json::to_value(recorded).map_err(error)?;
        }
        use std::io::Write;
        let temporary = path.with_extension("json.tmp");
        let mut options = std::fs::OpenOptions::new();
        options.create(true).truncate(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary).map_err(error)?;
        file.write_all(&serde_json::to_vec(&draft).map_err(error)?)
            .map_err(error)?;
        file.sync_all().map_err(error)?;
        std::fs::rename(temporary, path).map_err(error)
    }
    /// Returns `{ budget, matches }` for an edit an earlier session couldn't save.
    /// `matches` is true when it was based on the budget that is saved now.
    pub fn read_recovery(&mut self) -> Result<Option<Value>> {
        Ok(self.recovery()?.map(|(view, _)| view))
    }

    // Private journal data never crosses the app bridge. A v3 draft can
    // only be committed by replaying its original save on its own base.
    fn recovery(&mut self) -> Result<Option<(Value, Option<PreparedEdit>)>> {
        let path = self.recovery_path();
        if !path.exists() {
            return Ok(None);
        }
        let value: Value =
            serde_json::from_slice(&std::fs::read(path).map_err(error)?).map_err(error)?;
        let version = value.get("version").and_then(Value::as_u64);
        if matches!(version, Some(2 | 3)) {
            let recorded = version == Some(3);
            let own = !recorded || value["budgetId"].as_str() == Some(self.id.as_str());
            let base = value
                .get("baseRevision")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let patch: Patch =
                serde_json::from_value(value.get("patch").cloned().unwrap_or_default())
                    .map_err(error)?;
            let cache = self.cache()?;
            let mut budget = cache.persisted.clone();
            patch.clone().apply(&mut budget);
            let matches = own && base == revision(&cache.token);
            let view = serde_json::json!({ "budget": for_window(&budget), "matches": matches });
            let prepared = if recorded && matches {
                Some(PreparedEdit {
                    candidate: Candidate::Budget(Box::new(budget)),
                    patch,
                    inverse: None,
                    authored: Some(serde_json::from_value(value["action"].clone()).map_err(error)?),
                })
            } else {
                None
            };
            return Ok(Some((view, prepared)));
        }
        // Earlier versions stored the whole draft; its base cannot be verified.
        Ok(Some((serde_json::json!({
            "budget": value.get("budget").cloned().unwrap_or_default(),
            "matches": false,
        }), None)))
    }
    /// A current draft resumes the interrupted save. Only a patch-only
    /// legacy draft needs the command adapter. Neither can change its base.
    pub fn edit_recovery(&mut self, expected: &str, month: &str, as_of: Option<&str>, day: Option<&str>) -> Result<(Edit, Summary)> {
        self.prepare_edit(expected)?;
        let Some((view, recorded)) = self.recovery()? else {
            return self.edit_steps(expected, vec![], month, as_of, day);
        };
        if view["matches"] != true {
            return Err(t!("CONFLICT: The database changed. Your edits are safe in the recovery draft. Fetch the database or export your draft before continuing."));
        }
        let Some(prepared) = recorded else {
            let kept: Budget = serde_json::from_value(view["budget"].clone()).map_err(error)?;
            let saved = for_window(&self.snapshot_draft(None)?);
            let steps = vec![Step::Patch { patch: Patch::diff(&saved, &kept) }];
            return self.edit_steps(expected, steps, month, as_of, day);
        };
        if touches_heavy(&prepared.patch) {
            return Err("CONFLICT: Recovery no longer matches the saved budget.".into());
        }
        if let Some(day) = day { day_context(month, as_of, day)?; }
        let Candidate::Budget(next) = &prepared.candidate else { unreachable!() };
        crate::financial::edit(&self.cache()?.persisted, next)?;
        let summary = crate::domain::known_valid(next, || edit_totals(next, month, as_of, day))?;
        let review = std::mem::replace(&mut self.review_day, as_of.map(str::to_owned));
        // Entry::resolve replays the same journal, verifies the draft and
        // commits it with its original ID before recovery can be cleared.
        let edit = self.commit_prepared(expected, Origin::User, prepared);
        self.review_day = review;
        Ok((edit?, summary))
    }

    pub fn discard_recovery(&self) -> Result<()> {
        let path = self.recovery_path();
        if path.exists() {
            std::fs::remove_file(path).map_err(error)?;
        }
        Ok(())
    }
}

/// YNAB's Register and Plan CSVs, with the full JSON beside them: the files of a YNAB export
/// folder, by name.
pub fn export_ynab(budget: &Budget) -> Result<[(&'static str, Vec<u8>); 3]> {
    Ok([
        (
            "Register.csv",
            crate::ynab::export_register(budget)?.into_bytes(),
        ),
        ("Plan.csv", crate::ynab::export_plan(budget)?.into_bytes()),
        ("UrBudget.json", export_recovery_draft(budget)?),
    ])
}

/// A full backup of the budget as JSON. Only a valid budget is exported this way.
pub fn export(budget: &Budget) -> Result<Vec<u8>> {
    validate(budget)?;
    export_recovery_draft(budget)
}

/// Preserve a budget even when validation is what prevents recovery.
/// This is explicitly a recovery file, not a validated backup or a database write.
pub fn export_recovery_draft(budget: &Budget) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(budget).map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tests::{purchase, sample};

    #[test]
    fn reopening_and_readonly_status_preserve_other_window_token_but_a_save_changes_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut first = Store::open_budget(&path, "budget").unwrap();
        let initial = first.status().unwrap().token;
        first.save(&sample(), &initial).unwrap();
        let before = first.status().unwrap().token;
        for _ in 0..3 {
            let second = Store::open_budget(&path, "budget").unwrap();
            assert_eq!(second.revision().unwrap(), first.revision().unwrap());
            drop(second);
            let read = Store::existing_status(&path, "budget").unwrap();
            assert_eq!(read.revision, first.revision().unwrap());
            assert_eq!(first.status().unwrap().token, before);
        }
        let mut second = Store::open_budget(&path, "budget").unwrap();
        let mut changed = sample();
        changed.name = "Saved by second window".into();
        let token = second.status().unwrap().token;
        second.save(&changed, &token).unwrap();
        assert_ne!(first.status().unwrap().token, before);
        assert!(first.save(&sample(), &before).is_err());
        let absent = dir.path().join("absent/new.sqlite3");
        assert!(Store::existing_status(&absent, "absent").is_err());
        assert!(!absent.parent().unwrap().exists());
    }

    #[test]
    fn assignment_extension_metadata_migrates_and_patch_only_edits_survive_reopen() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("budget.sqlite3");
        let mut store = Store::open(&path).unwrap();
        let original = sample();
        let token = store.status().unwrap().token;
        store.save(&original, &token).unwrap();
        // Simulate a database created before assignment metadata had its own optional table.
        store
            .connection
            .execute_batch("DROP TABLE assignment_extras")
            .unwrap();
        drop(store);
        let mut store = Store::open(&path).unwrap();
        let before = store.load().unwrap();
        assert_eq!(before.budget, original);
        let mut after = before.budget.clone();
        after.assignments[0]
            .extra
            .insert("sourceId".into(), serde_json::json!("legacy-row"));
        let patch = Patch::diff(&before.budget, &after);
        assert!(
            patch.assignments.is_some(),
            "metadata-only changes are real assignment changes"
        );
        commit_patch(&mut store, &before.token, patch).unwrap();
        drop(store);
        assert_eq!(
            Store::open(&path)
                .unwrap()
                .load()
                .unwrap()
                .budget
                .assignments[0]
                .extra["sourceId"],
            "legacy-row"
        );
    }
    fn transaction(id: &str) -> Transaction {
        let mut t = purchase();
        t.id = id.into();
        t
    }
    #[test]
    fn recovery_export_preserves_an_invalid_budget_without_certifying_it() {
        let mut invalid = sample();
        invalid.name = "Unsaved recovery".into();
        invalid.extra.insert(
            "calculationAsOfMonth".into(),
            serde_json::json!("not-a-month"),
        );
        invalid.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"preserve": "full source"}),
        );
        assert!(export(&invalid).is_err());
        let exported: Budget =
            serde_json::from_slice(&export_recovery_draft(&invalid).unwrap()).unwrap();
        assert_eq!(exported, invalid);
        assert!(
            validate(&exported).is_err(),
            "exporting does not silently repair or certify the budget"
        );
    }
    /// Commits the window's `patch` as an edit, the way the apps send one.
    fn commit_patch(store: &mut Store, token: &str, patch: Patch) -> Result<Status> {
        store.edit_steps(token, vec![Step::Patch { patch }], "2026-10", None, None).map(|(edit, _)| edit.status)
    }
    /// Loads the budget and commits `edit` of it as a patch.
    fn edit(store: &mut Store, f: impl FnOnce(&mut Budget)) -> Status {
        let before = store.load_light().unwrap();
        let mut after = before.budget.clone();
        f(&mut after);
        commit_patch(store, &before.token, Patch::diff(&before.budget, &after)).unwrap()
    }
    #[test]
    fn scheduled_posting_moves_transactions_dated_ahead_into_scheduled() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let token = store.load().unwrap().token;
        let mut budget = sample();
        let ahead = |id: &str| {
            let mut t = transaction(id);
            t.date = "2999-01-01".into();
            t.status = Cleared::Uncleared;
            t
        };
        let mut imported = ahead("imported");
        imported.extra.insert(
            "source".into(),
            serde_json::json!({ "id": "ynab-imported" }),
        );
        budget
            .transactions
            .extend([ahead("typed"), imported, transaction("today")]);
        let saved = store.save(&budget, &token).unwrap();

        let posted = store.run_schedules(&saved.token, "2026-10-19").unwrap();
        let ids = |b: &Budget| {
            b.transactions
                .iter()
                .map(|t| t.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&posted.budget), ["imported", "today"]);
        // Saved: a fresh load has the one-time schedule, and the import keeps its source.
        let loaded = store.load().unwrap();
        let schedules = crate::schedules::read(&loaded.budget).unwrap();
        assert_eq!(schedules.len(), 1);
        assert_eq!(
            (schedules[0].id.as_str(), schedules[0].frequency.as_str()),
            ("typed", "never")
        );
        assert_eq!(schedules[0].next_date.as_deref(), Some("2999-01-01"));
        assert!(loaded
            .budget
            .transactions
            .iter()
            .any(|t| t.id == "imported" && t.extra.contains_key("source")));
        assert_eq!(loaded.token, posted.token);
    }
    #[test]
    fn a_transaction_a_command_adds_reaches_the_window_and_the_database_with_when_it_was_added() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let token = store.load().unwrap().token;
        let mut budget = sample();
        budget.transactions.push(transaction("old"));
        let saved = store.save(&budget, &token).unwrap();
        let window = store.load_light().unwrap().budget;

        // The command didn't stamp it; the time comes back in the patch. The one already there
        // stays without one.
        let changes = store
            .change_draft(None, |mut b| {
                b.transactions.push(transaction("new"));
                Ok(b)
            })
            .unwrap();
        let upserts = &changes.transactions.as_ref().unwrap().upsert;
        assert_eq!(upserts.len(), 1);
        let added = upserts[0].created_at().unwrap().to_owned();

        // The window applies it and sends it back; saved and loaded again, it's the same.
        let mut next = window.clone();
        changes.apply(&mut next);
        commit_patch(&mut store, &saved.token, Patch::diff(&window, &next)).unwrap();
        let loaded = store.load().unwrap().budget;
        let created = |id: &str| {
            loaded
                .transactions
                .iter()
                .find(|t| t.id == id)
                .unwrap()
                .created_at()
                .map(str::to_owned)
        };
        assert_eq!((created("old"), created("new")), (None, Some(added)));
    }
    #[test]
    fn the_window_never_receives_import_source_data_and_never_drops_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let token = store.load().unwrap().token;
        let mut budget = sample();
        for id in ["a", "b"] {
            let mut t = transaction(id);
            t.extra.insert(
                "source".into(),
                serde_json::json!({ "id": format!("ynab-{id}") }),
            );
            t.extra.insert("flag".into(), "red".into());
            budget.transactions.push(t);
        }
        store.save(&budget, &token).unwrap();
        let saved_source = |store: &mut Store, id: &str| {
            let (b, _) = store.saved().unwrap();
            b.transactions
                .into_iter()
                .find(|t| t.id == id)
                .and_then(|t| t.extra.get("source").cloned())
        };
        let snapshot = store.load_light().unwrap();
        let window: Budget =
            serde_json::from_value(serde_json::to_value(&snapshot).unwrap()["budget"].clone())
                .unwrap();
        assert!(window
            .transactions
            .iter()
            .all(|t| !t.extra.contains_key("source") && t.extra["flag"] == "red"));
        assert!(window
            .transactions
            .iter()
            .all(|t| t.extra["hasImportSource"] == true));

        // An edit from the window keeps the source.
        let mut edited = window.clone();
        edited
            .transactions
            .iter_mut()
            .find(|t| t.id == "a")
            .unwrap()
            .memo = "Edited".into();
        let token = commit_patch(&mut store, &snapshot.token, Patch::diff(&window, &edited)).unwrap().token;
        assert_eq!(saved_source(&mut store, "a").unwrap()["id"], "ynab-a");

        // So does deleting a transaction and undoing it.
        let mut deleted = edited.clone();
        deleted.transactions.retain(|t| t.id != "b");
        let token = commit_patch(&mut store, &token, Patch::diff(&edited, &deleted)).unwrap().token;
        assert!(saved_source(&mut store, "b").is_none());
        let token = commit_patch(&mut store, &token, Patch::diff(&deleted, &edited)).unwrap().token;
        assert_eq!(saved_source(&mut store, "b").unwrap()["id"], "ynab-b");

        // Changes worked out for the window leave it out; a transaction it sends gets it back.
        let changes = store
            .change_draft(None, |mut b| {
                b.transactions
                    .iter_mut()
                    .for_each(|t| t.memo = "Changed".into());
                Ok(b)
            })
            .unwrap();
        let upserts = changes.transactions.unwrap().upsert;
        assert!(upserts.len() == 2 && upserts.iter().all(|t| !t.extra.contains_key("source")));
        let mut sent = upserts[0].clone();
        store.cache().unwrap().restore(&mut sent);
        assert!(sent.extra.contains_key("source"));

        // And so does an app's whole budget.
        let mut whole = edited;
        whole.transactions.iter_mut().for_each(|t| t.memo = "Whole".into());
        store.edit_whole(&token, whole).unwrap();
        assert_eq!(saved_source(&mut store, "a").unwrap()["id"], "ynab-a");
        assert_eq!(saved_source(&mut store, "b").unwrap()["id"], "ynab-b");
    }
    #[test]
    fn legacy_import_roles_reach_the_window_without_source_and_explicit_clear_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let token = store.load().unwrap().token;
        let mut budget = sample();
        budget.extra.insert("sourceExport".into(), serde_json::json!({"data":{"plan":{
            "categories":[{"id":"rta","internal":true,"name":"Inflow: Ready to Assign"},{"id":"food","name":"Food"}],
            "payees":[{"id":"opening","name":"Starting Balance"}]
        }}}));
        for (id, category) in [
            ("opening", "rta"),
            ("rta", "rta"),
            ("cleared", "food"),
            ("unknown", "unknown"),
            ("named", "unknown"),
            ("explicit", "unknown"),
        ] {
            let mut t = transaction(id);
            t.splits[0].category_id = None;
            t.extra.insert(
                "source".into(),
                serde_json::json!({"category_id":category,"payee_id":id}),
            );
            if id == "opening" {
                t.payee = "Starting Balance".into();
                t.splits[0].extra.insert("source".into(), Value::Null);
            }
            if matches!(id, "unknown" | "named" | "explicit") {
                t.payee = "Starting Balance".into();
                t.extra.get_mut("source").unwrap()["payee_name"] =
                    serde_json::json!("Starting Balance");
            }
            if id == "named" {
                t.extra.get_mut("source").unwrap()["category_name"] =
                    serde_json::json!("Inflow: Ready to Assign");
            }
            if id == "explicit" {
                t.splits[0]
                    .extra
                    .insert("unassigned".into(), Value::Bool(true));
            }
            budget.transactions.push(t);
        }
        store.save(&budget, &token).unwrap();
        let snapshot = store.load_light().unwrap();
        let window: Budget =
            serde_json::from_value(serde_json::to_value(&snapshot).unwrap()["budget"].clone())
                .unwrap();
        assert!(!window.extra.contains_key("sourceExport"));
        assert!(window
            .transactions
            .iter()
            .all(|t| !t.extra.contains_key("source")));
        let find = |id: &str| window.transactions.iter().find(|t| t.id == id).unwrap();
        assert_eq!(find("opening").extra["startingBalance"], true);
        assert_eq!(find("opening").splits[0].extra["unassigned"], true);
        assert_eq!(find("rta").splits[0].extra["unassigned"], true);
        assert_eq!(find("cleared").splits[0].extra["unassigned"], false);
        assert!(!find("unknown").splits[0].extra.contains_key("unassigned"));
        assert!(
            !find("unknown").extra.contains_key("startingBalance"),
            "a payee alone cannot prove an opening entry"
        );
        assert_eq!(find("named").extra["startingBalance"], true);
        assert_eq!(find("named").splits[0].extra["unassigned"], true);
        assert_eq!(find("explicit").extra["startingBalance"], true);
        let mut edited = window.clone();
        edited
            .transactions
            .iter_mut()
            .find(|t| t.id == "rta")
            .unwrap()
            .splits[0]
            .extra
            .insert("unassigned".into(), Value::Bool(false));
        commit_patch(&mut store, &snapshot.token, Patch::diff(&window, &edited)).unwrap();
        drop(store);
        let mut reopened = Store::open(&path).unwrap();
        let saved = reopened.load().unwrap().budget;
        let cleared = saved.transactions.iter().find(|t| t.id == "rta").unwrap();
        assert_eq!(cleared.extra["source"]["category_id"], "rta");
        assert_eq!(cleared.splits[0].extra["unassigned"], false);
        assert!(!crate::ledger::explicitly_unassigned(
            cleared,
            &cleared.splits[0]
        ));
        assert_eq!(saved.transactions.len(), budget.transactions.len());
    }
    #[test]
    fn complete_budget_roundtrips_and_failed_commit_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let snapshot = store.load().unwrap();
        let mut budget = crate::domain::tests::sample();
        budget.transactions.push(crate::domain::tests::purchase());
        store.save(&budget, &snapshot.token).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.budget, budget);
        store.connection.execute_batch("CREATE TRIGGER fail_insert BEFORE INSERT ON transactions BEGIN SELECT RAISE(ABORT, 'Simulated disk write failure'); END;").unwrap();
        let before = store.load().unwrap();
        budget.name = "Must not persist".into();
        assert!(store.save(&budget, &before.token).is_err());
        let after = store.load().unwrap();
        assert_eq!(after.budget, loaded.budget);
        assert_eq!(after.token, before.token);
    }
    #[test]
    fn save_survives_reopen_and_backup_is_readable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let first = store.load().unwrap();
        let mut budget = first.budget;
        budget.name = "Persisted".into();
        store.save(&budget, &first.token).unwrap();
        let backup = store.backup().unwrap();
        drop(store);
        assert_eq!(Store::open(&path).unwrap().load().unwrap().budget, budget);
        assert_eq!(
            Store::open(Path::new(&backup))
                .unwrap()
                .load()
                .unwrap()
                .budget,
            budget
        );
    }
    #[test]
    fn pruning_keeps_the_newest_backups_and_leaves_other_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let store = Store::open(&path).unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        for stamp in [
            "20260101-000000",
            "20260102-000000",
            "20260103-000000",
            "20260104-000000",
        ] {
            std::fs::write(backups.join(format!("budget-{stamp}.sqlite3")), b"x").unwrap();
        }
        std::fs::write(backups.join("notes.txt"), b"mine").unwrap();
        assert_eq!(store.prune_backups(2).unwrap(), 2);
        let mut left: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "budget-20260103-000000.sqlite3",
                "budget-20260104-000000.sqlite3",
                "notes.txt"
            ]
        );
    }
    #[test]
    fn portable_backup_restores_everything_without_old_hidden_or_optional_fields() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let mut original = sample();
        original.transactions.push(purchase());
        original.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"original": "import bytes"}),
        );
        original
            .extra
            .insert("schedules".into(), serde_json::json!([]));
        original.transactions[0].extra.insert(
            "source".into(),
            serde_json::json!({"originalId": "source-1"}),
        );
        let token = store.status().unwrap().token;
        store.save(&original, &token).unwrap();
        let path = store.backup_portable().unwrap();
        assert!(path.ends_with(".json"));
        let portable: Budget = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(portable, original);
        let mut replacement = original.clone();
        replacement.extra.clear();
        replacement.transactions[0].extra.remove("source");
        replacement.name = "Restored clean backup".into();
        let token = store.status().unwrap().token;
        store.restore_backup(&replacement, &token).unwrap();
        assert_eq!(store.saved().unwrap().0, replacement);
        assert!(!store
            .full_draft(None)
            .unwrap()
            .extra
            .contains_key("sourceExport"));
        let before = std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|s| s == "sqlite3"))
            .unwrap();
        assert_eq!(Store::open(&before).unwrap().saved().unwrap().0, original);
        let token = store.status().unwrap().token;
        store.restore_backup(&portable, &token).unwrap();
        assert_eq!(store.saved().unwrap().0, original);
    }
    #[test]
    fn offered_sync_version_is_a_readable_backup_without_changing_the_budget_or_ancestry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let mut saved = sample();
        saved.transactions.push(purchase());
        saved
            .extra
            .insert("sourceExport".into(), serde_json::json!({"local":"audit"}));
        store.save(&saved, &store.status().unwrap().token).unwrap();
        store.acknowledge_legacy(7, &saved, store.status().unwrap().revision).unwrap();
        let snapshot = store.load().unwrap();
        let token = store.status().unwrap().token;
        let mut remote = saved.clone();
        remote.name = "Offered cloud version".into();
        remote.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"remote":"all audit data"}),
        );
        remote.transactions[0]
            .extra
            .insert("source".into(), serde_json::json!({"id":"remote-hidden"}));
        remote.transactions[0].memo = "Remote-only edit".into();
        store.set_backup_retention(5).unwrap();
        for _ in 0..6 {
            store.backup().unwrap();
        }
        let backup_path = store.backup_sync_version(&remote).unwrap();
        let entries: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(entries.len(), 5);
        assert!(entries
            .iter()
            .all(|path| is_backup_name(path.file_name().unwrap().to_str().unwrap())));
        assert!(entries.contains(&PathBuf::from(&backup_path)));
        let recovered: Budget =
            serde_json::from_slice(&std::fs::read(&backup_path).unwrap()).unwrap();
        assert_eq!(recovered, remote);
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(store.saved().unwrap().0, saved);
        assert_eq!(store.full_draft(None).unwrap(), saved);
        assert_eq!(store.sync_base().unwrap(), Some((7, saved.clone())));
        assert_eq!(snapshot.token, token);
        // A failed validation creates no partial or listed backup and changes no state.
        remote.transactions[0].amount -= 1;
        assert!(store.backup_sync_version(&remote).is_err());
        assert_eq!(
            std::fs::read_dir(dir.path().join("backups"))
                .unwrap()
                .count(),
            5
        );
        assert_eq!(store.full_draft(None).unwrap(), saved);
        assert_eq!(store.sync_base().unwrap(), Some((7, saved)));
    }

    #[test]
    fn sync_backup_does_not_authorize_replacement_if_clock_rollback_prunes_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("budget.db")).unwrap();
        store.set_backup_retention(5).unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        for day in 1..=5 {
            std::fs::write(
                backups.join(format!("budget-999901{day:02}-000000.json")),
                b"preserved future-dated copy",
            )
            .unwrap();
        }
        assert!(store.backup_sync_version(&sample()).is_err());
        assert!(store.backup().is_err());
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 5);
        store.set_backup_retention(0).unwrap();
        let path = store.backup_sync_version(&sample()).unwrap();
        let restored: Budget = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(restored, sample());
        assert_eq!(std::fs::read_dir(backups).unwrap().count(), 6);
    }

    #[test]
    fn every_new_backup_enforces_the_native_retention_setting_across_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.initialize_backup_retention(5).unwrap(), 5);
        let folder = dir.path().join("backups");
        let count = || {
            std::fs::read_dir(&folder)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| is_backup_name(&e.file_name().to_string_lossy()))
                .count()
        };
        for _ in 0..7 {
            store.backup().unwrap();
        }
        assert_eq!(count(), 5);
        drop(store);
        store = Store::open(&path).unwrap();
        assert_eq!(store.initialize_backup_retention(0).unwrap(), 5);
        for _ in 0..7 {
            store.backup_portable().unwrap();
        }
        assert_eq!(count(), 5);
        std::fs::write(folder.join("budget-my-notes.sqlite3"), "personal file").unwrap();
        for keep in [10, 30] {
            store.set_backup_retention(keep).unwrap();
            for _ in 0..keep + 2 {
                store.backup().unwrap();
            }
            assert_eq!(count(), keep);
        }
        store.set_backup_retention(0).unwrap();
        store.backup().unwrap();
        store.backup_portable().unwrap();
        assert_eq!(count(), 32);
        assert_eq!(store.prune_backups(0).unwrap(), 0);
        assert!(folder.join("budget-my-notes.sqlite3").exists());
        assert!(store.set_backup_retention(1).is_err());
        assert_eq!(store.backup_retention().unwrap(), 0);
    }
    #[test]
    fn invalid_or_stale_restore_never_replaces_the_current_budget() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let original = store.saved().unwrap().0;
        let token = store.status().unwrap().token;
        let mut invalid = original.clone();
        invalid.schema_version = 9999;
        assert!(store.restore_backup(&invalid, &token).is_err());
        assert!(store.restore_backup(&sample(), "stale").is_err());
        assert_eq!(store.saved().unwrap().0, original);
        assert!(!dir.path().join("backups").exists());
    }
    #[test]
    fn competing_writer_is_rejected_without_losing_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut a = Store::open(&path).unwrap();
        let mut b = Store::open(&path).unwrap();
        let first = a.load().unwrap();
        let second = b.load().unwrap();
        let mut changed = second.budget;
        changed.name = "Other window".into();
        b.save(&changed, &second.token).unwrap();
        assert!(a
            .save(&first.budget, &first.token)
            .unwrap_err()
            .starts_with("CONFLICT:"));
        assert_eq!(a.load().unwrap().budget.name, "Other window");
    }
    #[test]
    fn draft_readers_and_receive_share_the_current_sqlite_revision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let first = store.load().unwrap();
        let other = Connection::open(&path).unwrap();
        crate::sync_storage::register_writer(&other).unwrap();
        let rename = |name| other.execute("UPDATE metadata SET name=?1", [name]).unwrap();
        rename("First");
        assert_eq!(store.read_draft(None, |b| Ok(b.name.clone())).unwrap(), "First");
        rename("Second");
        assert_eq!(store.snapshot_draft(None).unwrap().name, "Second");
        rename("Third");
        assert_eq!(store.full_draft(None).unwrap().name, "Third");
        rename("Fourth");
        assert!(store.save_synced(&first.budget, &first.token, 2, &first.budget)
            .unwrap_err().starts_with("CONFLICT:"));
        assert_eq!(store.working_copy(None).unwrap().name, "Fourth");
        // A diff against the stale cache would miss the name reverting.
        rename("Fifth");
        let token = store.status().unwrap().token;
        store.save_synced(&first.budget, &token, 2, &first.budget).unwrap();
        assert_eq!(store.saved().unwrap().0.name, first.budget.name);
    }

    #[test]
    fn discarded_previews_cannot_replace_a_saved_import_original() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let mut saved = sample();
        let mut t = purchase();
        t.extra.insert("source".into(), serde_json::json!({"original":1}));
        saved.transactions.push(t);
        let token = store.status().unwrap().token;
        let token = store.save(&saved, &token).unwrap().token;
        let mut preview = saved.clone();
        preview.transactions[0].extra.insert("source".into(), serde_json::json!({"draft":2}));
        let patch = Patch::diff(&saved, &preview);
        store.read_draft(Some(patch.clone()), |_| Ok(())).unwrap();
        store.snapshot_draft(Some(patch.clone())).unwrap();
        store.full_draft(Some(patch.clone())).unwrap();
        let journal = serde_json::json!({"version":2,"baseRevision":revision(&token),"patch":patch});
        std::fs::write(store.recovery_path(), journal.to_string()).unwrap();
        assert!(store.read_recovery().unwrap().unwrap()["matches"] == true);
        store.discard_recovery().unwrap();
        let mut redacted = for_window(&saved).transactions.remove(0);
        store.cache().unwrap().restore(&mut redacted);
        assert_eq!(redacted.extra["source"], saved.transactions[0].extra["source"]);
    }

    #[test]
    fn raw_sql_change_is_detected_even_without_revision_bump() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut a = Store::open(&path).unwrap();
        let first = a.load().unwrap();
        let other = Connection::open(&path).unwrap();
        crate::sync_storage::register_writer(&other).unwrap();
        other
            .execute("UPDATE metadata SET name='Raw writer'", [])
            .unwrap();
        assert_ne!(a.status().unwrap().token, first.token);
        assert!(a.save(&first.budget, &first.token).is_err());
    }
    #[test]
    fn validation_failure_keeps_previous_database_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let snapshot = store.load().unwrap();
        let mut bad = snapshot.budget.clone();
        bad.currency = "INVALID".into();
        assert!(store.save(&bad, &snapshot.token).is_err());
        assert_eq!(store.load().unwrap().budget, snapshot.budget);
    }
    #[test]
    fn metadata_round_trips_without_dropping_unknown_ynab_fields() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let mut b = crate::domain::tests::sample();
        b.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"futureField":[1,2,3]}),
        );
        b.categories[0]
            .extra
            .insert("note".into(), serde_json::json!("Original note"));
        let token = store.status().unwrap().token;
        store.save(&b, &token).unwrap();
        assert_eq!(store.load().unwrap().budget, b);
    }

    #[test]
    fn commits_write_only_changes_and_reload_identically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let token = store.status().unwrap().token;
        let mut b = sample();
        b.transactions = (0..20).map(|i| transaction(&format!("t{i:02}"))).collect();
        store.save(&b, &token).unwrap();
        // Edit, delete, append, assign, rename and add an extra in one commit.
        edit(&mut store, |d| {
            d.transactions[3].memo = "Edited".into();
            d.transactions.retain(|t| t.id != "t07");
            d.transactions.push(transaction("new"));
            d.assignments[0].amount = 123;
            d.name = "Renamed".into();
            d.extra.insert(
                "ynabMonths".into(),
                serde_json::json!([{"month":"2026-10-01","note":"Hi"}]),
            );
        });
        // Reorder, then delete an account's transactions and the account itself.
        edit(&mut store, |d| {
            d.transactions.reverse();
            d.categories.reverse();
        });
        let expected = store.load().unwrap().budget;
        drop(store);
        let mut reopened = Store::open(&path).unwrap();
        let loaded = reopened.load().unwrap().budget;
        assert_eq!(loaded, expected);
        assert_eq!(loaded.name, "Renamed");
        assert_eq!(loaded.transactions.first().unwrap().id, "new");
        assert!(!loaded.transactions.iter().any(|t| t.id == "t07"));
        assert_eq!(
            loaded
                .transactions
                .iter()
                .find(|t| t.id == "t03")
                .unwrap()
                .memo,
            "Edited"
        );
        assert_eq!(loaded.categories[0].id, "payment");
        assert_eq!(loaded.assignments[0].amount, 123);
        edit(&mut reopened, |d| {
            d.transactions.retain(|t| t.account_id != "card");
            d.accounts.retain(|a| a.id != "card");
            d.categories.retain(|c| c.id != "payment");
        });
        let after = reopened.load().unwrap().budget;
        assert_eq!(after.accounts.len(), 1);
        assert!(after.transactions.is_empty());
    }

    #[test]
    fn heavy_extras_stay_in_the_database_but_not_in_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let token = store.status().unwrap().token;
        let mut b = sample();
        b.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"data":{"server_knowledge":7}}),
        );
        store.save(&b, &token).unwrap();
        let light = store.load_light().unwrap();
        assert!(!light.budget.extra.contains_key("sourceExport"));
        assert!(!serde_json::to_string(&store.load().unwrap())
            .unwrap()
            .contains("server_knowledge"));
        edit(&mut store, |d| {
            d.extra.insert("ynabMonths".into(), serde_json::json!([]));
        });
        let full = store.load().unwrap().budget;
        assert_eq!(
            full.extra["sourceExport"],
            serde_json::json!({"data":{"server_knowledge":7}})
        );
        assert_eq!(store.full_draft(None).unwrap(), full);
    }

    #[test]
    fn an_edit_refuses_a_competing_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let snapshot = store.load_light().unwrap();
        let mut mine = snapshot.budget.clone();
        mine.name = "Mine".into();
        {
            let writer = Connection::open(&path).unwrap();
            crate::sync_storage::register_writer(&writer).unwrap();
            writer
                .execute("UPDATE metadata SET revision=revision+1", [])
                .unwrap();
        }
        assert!(commit_patch(&mut store, &snapshot.token, Patch::diff(&snapshot.budget, &mine))
            .unwrap_err()
            .starts_with("CONFLICT:"));
        assert_eq!(store.load().unwrap().budget.name, "My budget");
    }

    #[test]
    fn scheduled_posting_saves_what_is_due_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let mut budget = sample();
        budget.extra.insert(
            "schedules".into(),
            serde_json::json!([{
                "id": "rent", "nextDate": "2026-10-01", "anchorDate": "2026-10-01",
                "frequency": "monthly", "transaction": purchase()
            }]),
        );
        let token = store.status().unwrap().token;
        let token = store.save(&budget, &token).unwrap().token;

        assert!(store.run_schedules("stale", "2026-10-01").is_err());
        assert_eq!(store.saved().unwrap().0, budget);

        let posted = store.run_schedules(&token, "2026-10-01").unwrap();
        assert_eq!(posted.budget.transactions.len(), 1);
        assert_eq!(posted.token, store.saved().unwrap().1.token);
        let repeated = store.run_schedules(&posted.token, "2026-10-01").unwrap();
        assert_eq!(repeated.token, posted.token);
        assert_eq!(repeated.budget, posted.budget);
    }

    #[test]
    fn snapshot_and_save_revisions_stay_bound_to_their_own_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let (initial, initial_status) = store.saved().unwrap();
        let mut next = initial.clone();
        next.name = "First save".into();
        let acknowledged = store.save(&next, &initial_status.token).unwrap();
        let (read, read_status) = store.saved().unwrap();
        let mut writer = Store::open(&path).unwrap();
        let other_token = writer.status().unwrap().token;
        let mut other = next.clone();
        other.name = "Another writer".into();
        writer.save(&other, &other_token).unwrap();

        assert_eq!(read, next);
        assert_eq!(read_status.revision, acknowledged.revision);
        assert_eq!(acknowledged.revision, initial_status.revision + 1);
        assert_eq!(store.revision().unwrap(), acknowledged.revision + 1);
    }

    #[test]
    fn fresh_start_source_checks_the_token_and_restores_hidden_source_without_changing_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open_budget(&path, "original").unwrap();
        let mut budget = sample();
        let mut t = purchase();
        t.extra.insert(
            "source".into(),
            serde_json::json!({"debt_transaction_type": "interest"}),
        );
        budget.transactions.push(t);
        let token = store.status().unwrap().token;
        let token = store.save(&budget, &token).unwrap().token;
        let window = for_window(&budget);
        let mut edited = window.clone();
        edited.name = "Current window draft".into();
        let source = store
            .fresh_start_source(Some(Patch::diff(&window, &edited)), &token)
            .unwrap();
        assert_eq!(source.name, edited.name);
        assert_eq!(
            source.transactions[0].extra["source"]["debt_transaction_type"],
            "interest"
        );
        assert_eq!(store.full_draft(None).unwrap(), budget);
        assert!(store
            .fresh_start_source(None, &token.replacen("original", "other", 1))
            .is_err());
        {
            let writer = Connection::open(&path).unwrap();
            crate::sync_storage::register_writer(&writer).unwrap();
            writer
                .execute("UPDATE metadata SET revision=revision+1", [])
                .unwrap();
        }
        assert!(store.fresh_start_source(None, &token).is_err());
    }

    #[test]
    fn a_failed_edit_leaves_its_changes_to_recover_until_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let snapshot = store.load_light().unwrap();
        let mut mine = snapshot.budget.clone();
        mine.name = "Unsaved".into();
        mine.extra
            .insert("note".into(), serde_json::json!("x".repeat(100_000)));
        store.connection.execute_batch("CREATE TEMP TRIGGER fail_save BEFORE UPDATE ON metadata BEGIN SELECT RAISE(ABORT, 'Simulated disk write failure'); END;").unwrap();
        assert!(commit_patch(&mut store, &snapshot.token, Patch::diff(&snapshot.budget, &mine)).is_err());
        // The token is unchanged: nothing reached the database.
        assert_eq!(store.status().unwrap().token, snapshot.token);
        drop(store);
        let mut reopened = Store::open(&path).unwrap();
        reopened.load_light().unwrap();
        let recovered = reopened.read_recovery().unwrap().unwrap();
        assert_eq!(recovered["budget"]["name"], "Unsaved");
        assert_eq!(recovered["matches"], true);
        let file = std::fs::read(reopened.recovery_path()).unwrap();
        // A save elsewhere makes it stale.
        let token = reopened.status().unwrap().token;
        let mut other = snapshot.budget.clone();
        other.name = "Elsewhere".into();
        reopened.save(&other, &token).unwrap();
        assert_eq!(reopened.read_recovery().unwrap().unwrap()["matches"], false);
        reopened.discard_recovery().unwrap();
        assert!(reopened.read_recovery().unwrap().is_none());
        // An edit that saves removes one an earlier failure left.
        std::fs::write(reopened.recovery_path(), file).unwrap();
        edit(&mut reopened, |d| d.name = "Saved".into());
        assert!(reopened.read_recovery().unwrap().is_none());
    }

    #[test]
    fn tokens_from_one_budget_never_commit_into_another() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Store::open_budget(&dir.path().join("a.db"), "budget-a").unwrap();
        let mut b = Store::open_budget(&dir.path().join("b.db"), "budget-b").unwrap();
        let token_a = a.load_light().unwrap().token;
        let snapshot_b = b.load_light().unwrap();
        assert_ne!(
            token_a, snapshot_b.token,
            "same revision, different budgets"
        );
        let mut changed = snapshot_b.budget.clone();
        changed.name = "Wrong budget".into();
        let patch = Patch::diff(&snapshot_b.budget, &changed);
        assert!(commit_patch(&mut b, &token_a, patch.clone()).unwrap_err().starts_with("CONFLICT:"));
        assert!(commit_patch(&mut b, &snapshot_b.token, patch).is_ok());
    }

    #[test]
    fn version_one_recovery_files_are_still_offered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        std::fs::write(
            path.with_file_name("recovery.json"),
            serde_json::to_vec(&serde_json::json!({"budget": {"name": "Old draft"}, "base": "x"}))
                .unwrap(),
        )
        .unwrap();
        let recovered = store.read_recovery().unwrap().unwrap();
        assert_eq!(recovered["budget"]["name"], "Old draft");
        assert_eq!(recovered["matches"], false);
    }

    #[test]
    fn a_synced_save_writes_the_budget_and_its_base_together() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut store = Store::open(&path).unwrap();
        let mut b = sample();
        b.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"data":{"server_knowledge":7}}),
        );
        store.save(&b, &store.status().unwrap().token).unwrap();
        assert!(store.sync_base().unwrap().is_none());
        let (light, _) = split(b.clone());
        let mut merged = light.clone();
        merged.transactions.push(transaction("from-phone"));
        let token = store.status().unwrap().token;
        store.save_synced(&merged, &token, 3, &light).unwrap();
        drop(store);
        let mut reopened = Store::open(&path).unwrap();
        let (saved, _) = reopened.saved().unwrap();
        // Heavy extras stay; the base is kept as given.
        assert_eq!(saved.extra["sourceExport"]["data"]["server_knowledge"], 7);
        assert_eq!(saved.transactions.len(), 1);
        assert_eq!(reopened.sync_base().unwrap(), Some((3, light.clone())));
        assert_eq!(reopened.sync_base().unwrap().map(|(revision, _)| revision), Some(3));
        // A failed write leaves neither the budget nor the base changed.
        reopened.connection.execute_batch("CREATE TEMP TRIGGER fail_insert BEFORE INSERT ON transactions BEGIN SELECT RAISE(ABORT, 'Simulated disk write failure'); END;").unwrap();
        let mut more = merged.clone();
        more.transactions.push(transaction("another"));
        let token = reopened.status().unwrap().token;
        assert!(reopened.save_synced(&more, &token, 4, &merged).is_err());
        assert_eq!(reopened.sync_base().unwrap().map(|(revision, _)| revision), Some(3));
        assert_eq!(reopened.saved().unwrap().0.transactions.len(), 1);
        // The interrupted delivery retries on the same token after restart.
        drop(reopened);
        let mut reopened = Store::open(&path).unwrap();
        let retry = reopened.save_synced(&more, &token, 4, &merged).unwrap();
        assert_eq!(reopened.saved().unwrap().0.transactions.len(), 2);
        assert_eq!(reopened.sync_base().unwrap().map(|(revision, _)| revision), Some(4));
        assert_eq!(reopened.status().unwrap().token, retry.token);
    }

    #[test]
    fn extras_json_splices_heavy_fields() {
        let heavy = serde_json::json!({"sourceExport": {"a": 1}});
        let fragment = fragment(heavy.as_object().unwrap()).unwrap();
        for light in [serde_json::json!({}), serde_json::json!({"x": [1]})] {
            let joined: Value =
                serde_json::from_str(&extras_json(light.as_object().unwrap(), &fragment).unwrap())
                    .unwrap();
            assert_eq!(joined["sourceExport"]["a"], 1);
        }
        assert_eq!(extras_json(&Map::new(), "").unwrap(), "{}");
    }

    /// A store holding `budget`, saved, with its token.
    fn saved_store(path: &Path, budget: &Budget) -> (Store, String) {
        let mut store = Store::open(path).unwrap();
        let token = store.status().unwrap().token;
        let token = store.save(budget, &token).unwrap().token;
        (store, token)
    }
    fn imported() -> Transaction {
        let mut t = transaction("imported");
        t.extra
            .insert("source".into(), serde_json::json!({"id": "ynab-row"}));
        t
    }

    #[test]
    fn edit_whole_commits_changed_rows_without_a_recovery_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let mut changed = sample();
        changed.name = "Edited".into();
        changed.transactions.push(transaction("new"));
        let edit = store.edit_whole(&token, changed.clone()).unwrap();
        assert_eq!(edit.patch.name.as_deref(), Some("Edited"));
        assert_eq!(edit.patch.transactions.unwrap().upsert[0].id, "new");
        assert_eq!(edit.inverse.name, Some(sample().name));
        assert_eq!(edit.inverse.transactions.unwrap().delete, ["new"]);
        assert_ne!(edit.status.token, token);
        assert_eq!(store.status().unwrap().token, edit.status.token);
        assert!(!path.with_file_name("recovery.json").exists());
        drop(store);
        assert_eq!(Store::open(&path).unwrap().saved().unwrap().0, changed);
    }

    #[test]
    fn edit_whole_keeps_source_and_heavy_extras() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut full = sample();
        full.extra.insert(
            "sourceExport".into(),
            serde_json::json!({"data":{"server_knowledge":7}}),
        );
        full.transactions.push(imported());
        let (mut store, _) = saved_store(&path, &full);
        // A window's copy of the row has a hint in place of `source`, and an app's still has it.
        let light = for_window(&full).transactions;
        for (name, transactions) in [
            ("Sent with source", full.transactions.clone()),
            ("Sent without source", light),
        ] {
            let mut sent = full.clone();
            sent.name = name.into();
            sent.transactions = transactions;
            let token = store.status().unwrap().token;
            assert!(store.heavy_unchanged(&token, &sent).unwrap());
            let before = store.saved().unwrap().0;
            let edit = store.edit_whole(&token, sent).unwrap();
            assert!(edit.patch.transactions.is_none(), "only the name changed");
            assert!(edit.inverse.extras.is_none(), "undo must not touch them");
            let (saved, _) = store.saved().unwrap();
            assert_eq!(saved.name, name);
            assert_eq!(saved.extra, full.extra);
            assert_eq!(saved.transactions, full.transactions);
            let mut undone = saved.clone();
            edit.inverse.apply(&mut undone);
            assert_eq!(undone, before);
        }
    }

    #[test]
    fn publication_reuses_only_an_exact_light_revision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut b = sample();
        b.extra.insert("sourceExport".into(),serde_json::json!({"private":true}));
        let (mut store, _) = saved_store(&path,&b);
        let (view, first) = store.publication_view().unwrap();
        assert!(!view.extra.contains_key("sourceExport"));
        let mut peer = Store::open(&path).unwrap();
        let mut next = peer.saved().unwrap().0;
        next.name = "From peer".into();
        peer.save(&next,&peer.status().unwrap().token).unwrap();
        let (view, second) = store.publication_view().unwrap();
        assert_ne!(first.token,second.token);
        assert_eq!(view.name,"From peer");
        assert!(matches!(view,std::borrow::Cow::Borrowed(_)));
        assert!(!view.extra.contains_key("sourceExport"));
        assert!(store.saved().unwrap().0.extra.contains_key("sourceExport"));
    }

    #[test]
    fn edit_whole_reads_no_rows_while_the_cache_is_current() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut budget = sample();
        budget.transactions.push(transaction("untouched"));
        let (mut store, _) = saved_store(&path, &budget);
        let token = store.load_light().unwrap().token;
        // On this connection, so the token stays: reading this row now fails.
        store
            .connection
            .execute("UPDATE transactions SET data='{}'", [])
            .unwrap();
        assert_eq!(store.status().unwrap().token, token);
        let mut changed = budget.clone();
        changed.name = "Edited".into();
        assert!(store.heavy_unchanged(&token, &changed).unwrap());
        let edit = store.edit_whole(&token, changed).unwrap();
        assert_eq!(edit.patch.name.as_deref(), Some("Edited"));
        assert!(store.saved().is_err(), "the row was unreadable throughout");
    }

    #[test]
    fn prepare_edit_reloads_a_stale_cache_under_a_matching_token() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, _) = saved_store(&path, &sample());
        store.load_light().unwrap();
        let mut elsewhere = sample();
        elsewhere.transactions.push(transaction("from-elsewhere"));
        {
            let mut other = Store::open(&path).unwrap();
            let token = other.status().unwrap().token;
            other.save(&elsewhere, &token).unwrap();
        }
        let token = store.status().unwrap().token;
        assert_ne!(store.cache.as_ref().unwrap().token, token);
        store.prepare_edit(&token).unwrap();
        assert_eq!(store.cache.as_ref().unwrap().token, token);
        // Undo's patch must be from what's saved now, not from the stale cache.
        let mut changed = elsewhere.clone();
        changed.name = "Edited".into();
        let edit = store.edit_whole(&token, changed.clone()).unwrap();
        assert!(edit.patch.transactions.is_none());
        assert!(edit.inverse.transactions.is_none());
        assert_eq!(store.saved().unwrap().0, changed);
    }

    #[test]
    fn prepare_edit_refuses_a_stale_token_and_a_blocked_budget() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let refused = store.prepare_edit("budget:0:0").unwrap_err();
        assert!(refused.starts_with("CONFLICT: The budget changed."));
        store
            .connection
            .execute("UPDATE sync_local_state SET blocked=1 WHERE id=1", [])
            .unwrap();
        let mut changed = sample();
        changed.name = "Edited".into();
        let blocked = store.edit_whole(&token, changed).unwrap_err();
        assert!(blocked.starts_with("This budget was removed"));
        assert_eq!(store.saved().unwrap().0, sample());
    }

    #[test]
    fn failed_edit_writes_recovery_and_reads_the_file_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        store.connection.execute_batch("CREATE TRIGGER fail_save BEFORE UPDATE ON metadata BEGIN SELECT RAISE(ABORT, 'Simulated disk failure'); END;").unwrap();
        let mut changed = sample();
        changed.name = "Rejected".into();
        let failed = store.edit_whole(&token, changed).unwrap_err();
        assert!(failed.contains("Simulated disk failure"));
        assert!(store.cache.is_none());
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(store.full_draft(None).unwrap(), sample());
        assert_eq!(
            store.read_recovery().unwrap().unwrap()["budget"]["name"],
            "Rejected"
        );
    }

    #[test]
    fn edit_commits_what_the_function_changed_and_stamps_new_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let (edit, _) = store
            .edit(
                &token,
                |mut budget| {
                    budget.transactions.push(transaction("added"));
                    Ok(budget)
                },
                |_| Ok(()),
            )
            .unwrap();
        let added = &edit.patch.transactions.as_ref().unwrap().upsert[0];
        assert!(added.created_at().is_some());
        assert_eq!(store.saved().unwrap().0.transactions, [added.clone()]);
        assert_eq!(edit.inverse.transactions.unwrap().delete, ["added"]);
    }

    #[test]
    fn edit_checks_the_budget_as_it_will_be_stored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let add = |mut budget: Budget| {
            budget.transactions.push(transaction("added"));
            Ok(budget)
        };
        let refused = store.edit(&token, add, |after| {
            assert!(after.transactions[0].created_at().is_some());
            Err::<(), _>("It doesn't add up.".to_owned())
        });
        assert_eq!(refused.unwrap_err(), "It doesn't add up.");
        assert_eq!(store.status().unwrap().token, token);
        assert!(store.read_recovery().unwrap().is_none());
        let (_, checked) = store.edit(&token, add, |after| Ok(after.transactions.clone())).unwrap();
        assert_eq!(store.saved().unwrap().0.transactions, checked);
    }

    #[test]
    fn a_failed_edit_function_leaves_everything_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let failed = store.edit(
            &token,
            |mut budget| {
                budget.name = "Half done".into();
                Err("It stopped.".into())
            },
            |_| Ok(()),
        );
        assert_eq!(failed.unwrap_err(), "It stopped.");
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(store.full_draft(None).unwrap(), sample());
        assert!(store.read_recovery().unwrap().is_none());
    }

    #[test]
    fn a_commit_landing_during_an_edit_stops_it_with_recovery_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let failed = store.edit(
            &token,
            |mut budget| {
                // Sync's connection gets in after the token check and before the write lock.
                let mut other = Store::open(&path).unwrap();
                let current = other.status().unwrap().token;
                let mut elsewhere = sample();
                elsewhere.name = "From elsewhere".into();
                other.save(&elsewhere, &current).unwrap();
                budget.name = "Lost the race".into();
                Ok(budget)
            },
            |_| Ok(()),
        );
        assert!(failed.unwrap_err().starts_with("CONFLICT: The database changed."));
        assert!(store.cache.is_none(), "the copy is read again");
        assert_eq!(store.saved().unwrap().0.name, "From elsewhere");
        assert_eq!(store.read_recovery().unwrap().unwrap()["budget"]["name"], "Lost the race");
    }

    #[test]
    fn restore_steps_puts_back_hidden_fields_and_refuses_what_isnt_a_step() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut budget = sample();
        budget.transactions.push(imported());
        let (mut store, token) = saved_store(&path, &budget);
        store.prepare_edit(&token).unwrap();
        let mut sent = transaction("imported");
        sent.extra.insert("hasImportSource".into(), true.into());

        let mut patch = Step::Patch {
            patch: Patch {
                transactions: Some(Collection {
                    upsert: vec![sent.clone()],
                    delete: vec![],
                    order: None,
                }),
                ..Patch::default()
            },
        };
        store.restore_steps(std::slice::from_mut(&mut patch)).unwrap();
        let Step::Patch { patch } = patch else {
            unreachable!()
        };
        let restored = &patch.transactions.unwrap().upsert[0];
        assert_eq!(restored.extra["source"]["id"], "ynab-row");
        assert!(!restored.extra.contains_key("hasImportSource"));

        let mut command = Step::Command {
            method: "saveTransaction".into(),
            params: serde_json::json!({ "transaction": sent }),
        };
        store.restore_steps(std::slice::from_mut(&mut command)).unwrap();
        let Step::Command { params, .. } = command else {
            unreachable!()
        };
        assert_eq!(params["transaction"]["source"]["id"], "ynab-row");
        assert!(params["transaction"].get("hasImportSource").is_none());

        for mut step in [
            Step::Command {
                method: "saveTransaction".into(),
                params: serde_json::json!({ "transaction": { "id": 5 } }),
            },
            serde_json::from_value(serde_json::json!({"patch":{"extras":{"delete":["sourceExport"]}}})).unwrap(),
            serde_json::from_value(serde_json::json!({"patch":{"extras":{"set":{"sourceExport":{}}}}})).unwrap(),
        ] {
            assert!(store.restore_steps(std::slice::from_mut(&mut step)).is_err(), "{step:?}");
        }
    }

    #[test]
    fn invalid_edit_changes_nothing_and_writes_no_recovery_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let mut invalid = sample();
        invalid.name = " ".into();
        assert!(store.edit_whole(&token, invalid).is_err());
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(store.full_draft(None).unwrap(), sample());
        assert!(!path.with_file_name("recovery.json").exists());
    }

    #[test]
    fn no_op_edit_removes_a_stale_recovery_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let recovery = path.with_file_name("recovery.json");
        std::fs::write(&recovery, "{}").unwrap();
        let edit = store.edit_whole(&token, sample()).unwrap();
        assert!(edit.patch.is_empty());
        assert!(edit.inverse.is_empty());
        assert_eq!(edit.status.token, token);
        assert!(!recovery.exists());
    }

    fn assignment(month: &str) -> Assignment {
        Assignment {
            extra: Map::new(),
            month: month.into(),
            category_id: "food".into(),
            amount: 500,
        }
    }

    #[test]
    fn an_edit_that_adds_an_assignment_leaves_nothing_for_schedules_or_sync_to_wait_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let (mut store, token) = saved_store(&path, &sample());
        let mut changed = sample();
        // Kept here in memory; a read sorts it. Nothing may take that for an unsaved change.
        changed.assignments.push(assignment("2026-01"));
        let saved = store.edit_whole(&token, changed).unwrap().status;
        let (stored, _) = store.saved().unwrap();
        assert_eq!(stored.assignments[0].month, "2026-01");
        let token = store
            .run_schedules(&saved.token, "2026-10-21")
            .unwrap()
            .token;
        store.save_synced(&stored, &token, 1, &stored).unwrap();
    }

    #[test]
    fn an_edit_that_only_reorders_assignments_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut budget = sample();
        budget.assignments.push(assignment("2026-11"));
        let (mut store, token) = saved_store(&path, &budget);
        store.load_light().unwrap();
        budget.assignments.reverse();
        let edit = store.edit_whole(&token, budget).unwrap();
        assert!(edit.patch.is_empty());
        assert_eq!(edit.status.token, token);
    }

    #[test]
    fn edits_keep_stored_order_across_commits_without_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.db");
        let mut budget = sample();
        budget.transactions = ["a", "b", "c"].map(transaction).to_vec();
        let (mut store, _) = saved_store(&path, &budget);
        store.load_light().unwrap();
        // Delete, append, move and edit in a row, each from the cache the last one left.
        let steps: [fn(&mut Budget); 4] = [
            |b| b.transactions.retain(|t| t.id != "b"),
            |b| b.transactions.push(transaction("d")),
            |b| b.transactions.swap(0, 2),
            |b| b.transactions[1].memo = "Edited".into(),
        ];
        for step in steps {
            step(&mut budget);
            let token = store.status().unwrap().token;
            store.edit_whole(&token, budget.clone()).unwrap();
            assert_eq!(store.saved().unwrap().0, budget);
        }
    }

    /// Brief 07's defect, fixed in 01 wave 3: an edit's totals are seen on the request's day, so a
    /// loan minimum past due reads overdue at once, as the next full calculation has it. The
    /// status-only path reuses totals only when they were seen on the same day.
    #[test]
    fn an_edits_totals_are_seen_on_the_requests_day() {
        use crate::loan_records::tests::{plan, planned};
        let dir = tempfile::tempdir().unwrap();
        let mut b = planned(plan());
        b.assignments.clear();
        b.transactions = vec![transaction("coffee")];
        let (mut store, token) = saved_store(&dir.path().join("budget.db"), &b);
        store.load_light().unwrap();
        let step = |v: serde_json::Value| -> Step { serde_json::from_value(v).unwrap() };
        let assign = |amount: i64| step(serde_json::json!({"method": "workflow", "params": {"action":
            {"type": "assignAmount", "month": "2027-01", "categoryId": "auto", "amount": amount}}}));
        let status = |value: &str| step(serde_json::json!({"method": "workflow", "params": {"action":
            {"type": "bulk", "ids": ["coffee"], "operation": "status", "value": value, "accountId": "all"}}}));
        let overdue = |s: &Summary| s.categories.iter().find(|c| c.id == "auto").unwrap()
            .effective_target.as_ref().expect("a linked goal has an effective target").overdue;
        let json = |s: &Summary| serde_json::to_value(s).unwrap();
        let full = |store: &mut Store, day: &str| {
            let context = crate::calendar::CalculationContext::new("2027-01", day).unwrap();
            json(&crate::engine::calculate_in(&store.load().unwrap().budget, "2027-01", &context).unwrap())
        };
        // The 350.00 minimum was due on the 20th; 200.00 is assigned. On the 25th it's overdue.
        let (edit, summary) = store.edit_steps(&token, vec![assign(20000)], "2027-01", Some("2027-01"), Some("2027-01-25")).unwrap();
        assert!(overdue(&summary));
        assert_eq!(json(&summary), full(&mut store, "2027-01-25"), "the edit's totals are the full calculation's");
        // Before the fix, by month alone: nothing is overdue within the month.
        let (edit, by_month) = store.edit_steps(&edit.status.token, vec![assign(20500)], "2027-01", Some("2027-01"), None).unwrap();
        assert!(!overdue(&by_month));
        // The status-only path, on the 25th and then on the 5th: totals of each day, not the last.
        let token = edit.status.token;
        assert!(store.status_change(&token, &[status("uncleared")], "2027-01", Some("2027-01"), Some("2027-01-25")).unwrap().is_some());
        let (edit, on_25th) = store.edit_steps(&token, vec![status("uncleared")], "2027-01", Some("2027-01"), Some("2027-01-25")).unwrap();
        assert!(overdue(&on_25th));
        assert_eq!(json(&on_25th), full(&mut store, "2027-01-25"));
        let (edit, on_5th) = store.edit_steps(&edit.status.token, vec![status("cleared")], "2027-01", Some("2027-01"), Some("2027-01-05")).unwrap();
        assert!(!overdue(&on_5th));
        assert_eq!(json(&on_5th), full(&mut store, "2027-01-05"));
        // A day outside the as-of month is refused before anything is saved.
        let token = edit.status.token;
        let refused = store.edit_steps(&token, vec![assign(1)], "2027-01", Some("2027-01"), Some("2027-02-01")).unwrap_err();
        assert_eq!(refused, "Invalid calculation reference month.");
        assert_eq!(store.status().unwrap().token, token);
    }
}
