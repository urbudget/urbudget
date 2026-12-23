//! The only local source of unsent changes for an enrolled budget. Each
//! row belongs to the file's binding. Revision is also the immutable upper
//! bound in a prepared upload. Receiving a head never appends an edit.
pub(crate) mod actions;
pub(crate) mod effects;
use crate::sync_storage::Writers;
use crate::{
    domain::Budget,
    patch::{Collection, Keyed, Patch},
    store::{Origin, Store, HEAVY_EXTRAS},
};
pub(crate) use actions::Action;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;
fn error(e: impl ToString) -> String {
    e.to_string()
}

// A missing property and an explicit null are different instructions.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Write {
    Set(Value),
    Remove,
    Object(Fields),
    Rows {
        edits: Fields,
        order: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remove_empty: bool,
    },
}
type Fields = BTreeMap<String, Write>;
type Records = BTreeMap<String, Fields>;

fn rows(key: &str, list: &[Value]) -> Option<(Vec<String>, Map<String, Value>)> {
    let mut order = Vec::new();
    let mut rows = Map::new();
    for row in list {
        let id = match key {
            "moneyMoves" => row["operationId"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| crate::financial::operation_id(row)),
            "smsImportedMessageIds" | "bankImportIds" => row.as_str()?.to_owned(),
            "splits" => crate::sync_changes::split_key(row)?.to_owned(),
            crate::posting_facts::KEY => row.get("leg")?.to_string(),
            _ => row
                .get(crate::sync_changes::row_key(key))?
                .as_str()?
                .to_owned(),
        };
        if rows.insert(id.clone(), row.clone()).is_some() {
            return None;
        }
        order.push(id);
    }
    Some((order, rows))
}
fn action_change(k: &str, old: Option<&Value>, new: Option<&Value>) -> Write {
    let collaborative = matches!(
        k,
        "targetChanges"
            | "expectedIncomeChanges"
            | "ynabMonths"
            | "moneyMoves"
            | "smsImportedMessageIds"
            | "bankImportIds"
            | "payees"
            | "payeeRules"
            | "loans"
            | "investments"
            | "schedules"
            | "subcategories"
    );
    if collaborative && (old.is_none() || new.is_none()) && old.or(new).is_some_and(Value::is_array)
    {
        let empty = Value::Array(vec![]);
        let mut result = change(k, old.or(Some(&empty)), new.or(Some(&empty)));
        if let Write::Rows {
            edits,
            order,
            remove_empty,
        } = &mut result
        {
            *remove_empty = new.is_none();
            // Absent and explicitly empty are distinct. Preserve the explicit
            // empty order as a write, without replacing concurrently added rows.
            if edits.is_empty() && order.is_none() {
                *order = Some(Vec::new());
            }
        }
        return result;
    }
    // A month a key: the first one written doesn't replace another device's first.
    if matches!(k, "bankImportMatches" | "bankImportRows" | crate::snooze::KEY) && old.is_none() {
        if let Some(Value::Object(map)) = new {
            return Write::Object(writes(&Map::new(), map));
        }
    }
    change(k, old, new)
}
fn change(k: &str, old: Option<&Value>, new: Option<&Value>) -> Write {
    match (old, new) {
        (_, None) => Write::Remove,
        (Some(Value::Object(a)), Some(Value::Object(b))) => Write::Object(writes(a, b)),
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            if let (Some((before, x)), Some((after, y))) = (rows(k, a), rows(k, b)) {
                Write::Rows {
                    edits: writes(&x, &y),
                    order: (before != after).then_some(after),
                    remove_empty: false,
                }
            } else {
                Write::Set(Value::Array(b.clone()))
            }
        }
        (_, Some(v)) => Write::Set(v.clone()),
    }
}
fn writes(seen: &Map<String, Value>, new: &Map<String, Value>) -> Fields {
    let mut out = Fields::new();
    for k in seen.keys().chain(new.keys()) {
        if seen.get(k) != new.get(k) && !out.contains_key(k) {
            out.insert(k.clone(), change(k, seen.get(k), new.get(k)));
        }
    }
    out
}

fn apply(row: &mut Map<String, Value>, fields: &Fields) -> Result<()> {
    for (key, value) in fields {
        match value {
            Write::Remove => {
                row.remove(key);
            }
            Write::Set(v) => {
                row.insert(key.clone(), v.clone());
            }
            Write::Object(edits) => apply(
                row.get_mut(key)
                    .and_then(Value::as_object_mut)
                    .ok_or("Missing ordered edit object")?,
                edits,
            )?,
            Write::Rows { edits, order, .. } => {
                let list = row
                    .get_mut(key)
                    .and_then(Value::as_array_mut)
                    .ok_or("Missing ordered edit list")?;
                let (prior, mut items) = rows(key, list).ok_or("Invalid ordered edit identity")?;
                apply(&mut items, edits)?;
                *list = order
                    .as_ref()
                    .unwrap_or(&prior)
                    .iter()
                    .map(|id| items.remove(id).ok_or("Missing ordered row".to_owned()))
                    .collect::<Result<_>>()?;
                if !items.is_empty() {
                    return Err("Incomplete ordered edit list".into());
                }
            }
        }
    }
    Ok(())
}

fn expand<T: Keyed + Serialize + serde::de::DeserializeOwned>(
    old: &Option<Collection<T>>,
    new: &mut Option<Collection<T>>,
    edits: &Records,
) -> Result<()> {
    if let (Some(old), Some(new)) = (old, new) {
        for row in &old.upsert {
            if let Some(fields) = edits.get(row.key()) {
                let mut value = serde_json::to_value(row).map_err(error)?;
                apply(value.as_object_mut().unwrap(), fields)?;
                new.upsert
                    .push(serde_json::from_value(value).map_err(error)?);
            }
        }
    }
    Ok(())
}

/// Prior values are guards and context for dependent operations. They
/// never travel with the published instructions.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Batch {
    pub(crate) seen: Patch,
    pub(crate) changes: Patch,
    accounts: Records,
    categories: Records,
    postings: Records,
    extras: Fields,
}

fn strip(p: &mut Patch) {
    if let Some(extra) = &mut p.extras {
        for key in HEAVY_EXTRAS {
            extra.set.remove(*key);
        }
        extra.delete.retain(|k| !HEAVY_EXTRAS.contains(&k.as_str()));
        if extra.set.is_empty() && extra.delete.is_empty() {
            p.extras = None
        }
    }
}

impl Batch {
    // Materialize only the original decisions, for financial constraints
    // (loan references, linked movements, deletion and historical evidence).
    pub(crate) fn forward(&self) -> Result<Patch> {
        let mut patch = self.changes.clone();
        expand(&self.seen.accounts, &mut patch.accounts, &self.accounts)?;
        expand(
            &self.seen.categories,
            &mut patch.categories,
            &self.categories,
        )?;
        expand(
            &self.seen.transactions,
            &mut patch.transactions,
            &self.postings,
        )?;
        if let (Some(old), Some(new)) = (&self.seen.extras, &mut patch.extras) {
            for key in self.extras.keys() {
                if let Some(value) = old.set.get(key) {
                    new.set.insert(key.clone(), value.clone());
                }
            }
            apply(&mut new.set, &self.extras)?;
        }
        Ok(patch)
    }
}

pub(crate) fn enrolled(c: &Connection) -> Result<bool> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM sync_binding_v2) OR EXISTS(SELECT 1 FROM sync_base) OR EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='prepared')",[],|r|r.get(0)).map_err(error)
}
pub(crate) fn retire(c: &Connection, through: i64) -> Result<()> {
    c.execute("DELETE FROM sync_authored WHERE revision<=?1", [through])
        .map_err(error)?;
    Ok(())
}
// A bound, upgraded file must have its original IDs. Synthesizing a new
// edit from its visible projection would publish already delivered changes.
fn require_legacy(c: &Connection) -> Result<()> {
    if crate::sync_storage::action_writer_installed(c)?
        && crate::sync_storage::read_binding(c)?
            .is_some_and(|b| b.remote_version != "0" && b.acknowledged_local_revision >= 0)
    {
        return Err(
            "JOURNAL_MISSING: Local changes have no recorded edits. File preserved.".into(),
        );
    }
    Ok(())
}

/// Convert a dirty pre-journal file before its first new write. An old
/// upload can still receive a receipt, so preserve its exact revision cut.
pub(crate) fn bootstrap(c: &Connection, revision: i64, saved: &Budget) -> Result<()> {
    let needed:bool=c.query_row("SELECT dirty AND NOT EXISTS(SELECT 1 FROM sync_catchup) AND NOT EXISTS(SELECT 1 FROM sync_authored) FROM sync_local_state WHERE id=1",[],|r|r.get(0)).map_err(error)?;
    if !needed {
        return Ok(());
    }
    // Checked before the first append, which installs the writer this looks for.
    let legacy = require_legacy(c);
    let mut base = match crate::sync_storage::read_binding(c)? {
        Some(b) => Some(b.base),
        None => Store::base_from(c)?.map(|(_, b)| b),
    };
    if let Some(frozen) = Store::prepared_from(c)? {
        if let Some(original) = &base {
            legacy.clone()?;
            append(
                c,
                frozen.local_revision,
                Entry::from_legacy(original, &frozen.candidate)?,
            )?;
        }
        if frozen.local_revision == revision {
            return Ok(());
        }
        base = Some(frozen.candidate);
    }
    if let Some(original) = base {
        let mut light = saved.clone();
        for key in HEAVY_EXTRAS {
            light.extra.remove(*key);
        }
        if original != light {
            legacy?;
            append(c, revision, Entry::from_legacy(&original, &light)?)?;
        }
    }
    Ok(())
}

/// Only an explicit history command can withdraw the actual unpublished tail.
/// Re-entering a previous value is an ordinary edit with its own receipt.
pub(crate) fn without_tail(c: &Connection, id: i64, inverse: &Patch) -> Result<Option<Budget>> {
    use rusqlite::OptionalExtension;
    let Some(binding) = crate::sync_storage::read_binding(c)? else {
        return Ok(None);
    };
    if binding.writers.gap.is_some()
        || crate::sync_storage::journal::request(c, None)?.is_some_and(|f| f.local_revision >= id)
    {
        return Ok(None);
    }
    let tail:Option<Vec<u8>>=c.query_row("SELECT body FROM sync_authored WHERE revision=?1 AND revision=(SELECT max(revision) FROM sync_authored)",[id],|r|r.get(0)).optional().map_err(error)?;
    let Some(tail) = tail else { return Ok(None) };
    let tail = read_entry(&tail)?;
    if tail.inverse != *inverse {
        return Ok(None);
    }
    let mut writers = binding.writers.confirmed;
    let before = actions::tracked(binding.base, through(c, id - 1)?, &mut writers)?.budget;
    // The edit that first needed a newer format keeps the file in it. Undo is then an edit too,
    // so the shared budget reaches the same format.
    Ok((tail.action.schema() <= Some(before.schema_version)).then_some(before))
}

pub(crate) fn commit(c: &Connection, revision: i64, mut edit: Entry, saved: &Budget) -> Result<()> {
    if let Some(HistoryWrite::Withdraw(id)) = &edit.history {
        // A request may have been sealed since the editor prepared this Undo.
        let body: Vec<u8> = c
            .query_row(
                "SELECT body FROM sync_authored WHERE revision=?1",
                [id],
                |r| r.get(0),
            )
            .map_err(error)?;
        remember(c, revision, &read_entry(&body)?.action)?;
        if crate::sync_storage::journal::request(c, None)?.is_some_and(|p|p.local_revision>=*id)
            || c.execute("DELETE FROM sync_authored WHERE revision=?1 AND revision=(SELECT max(revision) FROM sync_authored)",[id]).map_err(error)?!=1 {
            return Err("CONFLICT: Publication changed during Undo.".into());
        }
        return settle_if_empty(c, revision, saved);
    }
    use rusqlite::OptionalExtension;
    if edit.action.empty() && !edit.action.unproven_predecessor {
        return settle_if_empty(c, revision, saved);
    }
    let Some(history) = edit.history.take() else {
        if edit.action.creates_rows() {
            // New purchases do not depend on unrelated queued edits. Only a
            // pending deletion can introduce a new tombstone for re-entry.
            // The partial index is maintained by SQLite as rows are
            // inserted, withdrawn or retired. Pre-index saves without
            // metadata conservatively require the original replay.
            let affected: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sync_authored INDEXED BY sync_pending_deletions
                WHERE coalesce(json_array_length(CAST(body AS TEXT),'$.deletedTransactions'),1)>0
                  AND (json_type(CAST(body AS TEXT),'$.deletedTransactions') IS NULL
                    OR EXISTS(SELECT 1 FROM json_each(CAST(body AS TEXT),'$.deletedTransactions')
                       WHERE value IN (SELECT value FROM json_each(?1)))))",
                    [serde_json::to_string(&edit.action.created_ids()).map_err(error)?],
                    |r| r.get(0),
                )
                .map_err(error)?;
            let visible = if affected {
                visible_writers(c, read(c)?)?
            } else {
                crate::sync_storage::checkpoint_writers(c)?
            };
            edit.action.remember_deletes(&visible);
        }
        let targets = edit.action.existing_ids();
        if !targets.is_empty() && edit.action.requires.is_none() {
            // Reuse the checkpoint unless this queue recreated one of these
            // identities. Unrelated appends do not replay the offline log.
            let pending: bool = c
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sync_authored INDEXED BY sync_pending_creations
                 WHERE coalesce(json_array_length(CAST(body AS TEXT),'$.createdTransactions'),1)>0
                 AND (json_type(CAST(body AS TEXT),'$.createdTransactions') IS NULL OR
                   EXISTS(SELECT 1 FROM json_each(CAST(body AS TEXT),'$.createdTransactions')
                          WHERE value IN (SELECT value FROM json_each(?1)))))",
                    [serde_json::to_string(&targets).map_err(error)?],
                    |r| r.get(0),
                )
                .map_err(error)?;
            let visible = if pending {
                visible_writers(c, read(c)?)?
            } else {
                crate::sync_storage::checkpoint_writers(c)?
            };
            edit.action.bind_lifetimes(&visible);
        }
        return append(c, revision, edit);
    };
    let frozen = crate::sync_storage::journal::request(c, None)?.map_or(-1, |p| p.local_revision);
    let tail: Option<(i64,Vec<u8>)> = c.query_row(
        "SELECT revision,body FROM sync_authored WHERE revision>?1 ORDER BY revision DESC LIMIT 1",
        [frozen], |r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(error)?;
    if let Some((id, bytes)) = tail {
        let previous = read_entry(&bytes)?;
        if matches!(history, HistoryWrite::Undo { revision, ref forward } if revision==id && *forward==previous.inverse)
        {
            c.execute("DELETE FROM sync_authored WHERE revision=?1", [id])
                .map_err(error)?;
            return settle_if_empty(c, revision, saved);
        }
    }
    if edit.action.requires.is_none() {
        edit.action.requires = Some(edit.action.observed(&visible_writers(c, read(c)?)?));
    }
    append(c, revision, edit)
}

// A pending revision and its acknowledged trace share the same execution
// boundaries. Old saves without this information remain a single unit.
fn pin_suffix(c: &Connection, cut: i64, target: &str, reverse: &Action) -> Result<()> {
    let mut q=c.prepare("SELECT revision, body FROM sync_authored WHERE revision>?1 AND json_extract(CAST(body AS TEXT),'$.action.reverseOf')=?2").map_err(error)?;
    let entries = q
        .query_map(params![cut, target], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))
        })
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?;
    for (revision, body) in entries {
        let mut entry = read_entry(&body)?;
        entry.action = reverse.with_id(entry.action.action_id);
        entry.outcome = None;
        entry.deleted_transactions = entry.action.deleted_transactions();
        entry.created_transactions = entry.action.insertions();
        c.execute(
            "UPDATE sync_authored SET body=?2 WHERE revision=?1",
            params![revision, serde_json::to_vec(&entry).map_err(error)?],
        )
        .map_err(error)?;
    }
    Ok(())
}

impl Store {
    /// Pin the host's reachable history before accepting another request.
    /// A single durable set works across the open and background connections.
    /// The newest receipts are retained separately for a just-committed save.
    pub fn protect_history(&self, revisions: &[i64]) -> Result<()> {
        if !enrolled(&self.connection)? {
            return Ok(());
        }
        self.connection
            .execute(
                "INSERT INTO sync_history_roots(id,revisions) VALUES(1,?1)
             ON CONFLICT(id) DO UPDATE SET revisions=excluded.revisions
             WHERE revisions<>excluded.revisions",
                [serde_json::to_string(revisions).map_err(error)?],
            )
            .map_err(error)?;
        Ok(())
    }
}

fn remember(c: &Connection, revision: i64, action: &Action) -> Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO sync_reversals(revision,body) VALUES(?1,?2)",
        params![revision, serde_json::to_vec(action).map_err(error)?],
    )
    .map_err(error)?;
    // Equal decisions, non-history saves and Redo can advance the journal
    // independently of the bounded session stacks.
    c.execute(
        "DELETE FROM sync_reversals WHERE revision <
      (SELECT revision FROM sync_reversals ORDER BY revision DESC LIMIT 1 OFFSET 99)
      AND revision NOT IN (SELECT value FROM sync_history_roots,json_each(revisions))",
        [],
    )
    .map_err(error)?;
    Ok(())
}

// Called in the receive transaction only after the Worker has proved
// neither member of this isolated pair has a receipt at the new head.
pub(crate) fn remember_withdrawal(c: &Connection, undo_id: &str) -> Result<()> {
    if crate::sync_storage::journal::request(c, None)?.is_some() {
        return Err("CONFLICT: Upload started during receipt lookup".into());
    }
    let mut q = c
        .prepare("SELECT revision,body FROM sync_authored ORDER BY revision DESC LIMIT 2")
        .map_err(error)?;
    let mut rows = q.query([]).map_err(error)?;
    let undo = rows.next().map_err(error)?.ok_or("Missing withdrawal")?;
    let revision = undo.get::<_, i64>(0).map_err(error)?;
    let undo = read_entry(&undo.get::<_, Vec<u8>>(1).map_err(error)?)?.action;
    let original = rows
        .next()
        .map_err(error)?
        .ok_or("Missing withdrawal target")?;
    let original = read_entry(&original.get::<_, Vec<u8>>(1).map_err(error)?)?.action;
    if original.reverse_of.is_some()
        || undo.action_id != undo_id
        || undo.reverse_of.as_ref() != Some(&original.action_id)
    {
        return Err("CONFLICT: The pending tail changed during receipt lookup".into());
    }
    remember(c, revision, &original)
}

pub(crate) fn history_plan(
    c: &Connection,
    revision: i64,
    before: &Budget,
) -> Result<Option<(Budget, Action)>> {
    use rusqlite::OptionalExtension;
    let stored: Option<Vec<u8>> = c
        .query_row(
            "SELECT body FROM sync_reversals WHERE revision=?1",
            [revision],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)?;
    let mut plan: Action = if let Some(bytes) = stored {
        serde_json::from_slice(&bytes).map_err(error)?
    } else {
        let Some(binding) = crate::sync_storage::read_binding(c)? else {
            return Ok(None);
        };
        let Some(body) = c
            .query_row(
                "SELECT body FROM sync_authored WHERE revision=?1",
                [revision],
                |r| r.get::<_, Vec<u8>>(0),
            )
            .optional()
            .map_err(error)?
        else {
            // A linked history entry is never authorized by a caller's
            // cached inverse. Suppress an unprovable reversal.
            return Ok(Some((before.clone(), Action::unproven())));
        };
        let target = read_entry(&body)?.action;
        let mut writers = binding.writers.confirmed;
        let prior = actions::tracked(binding.base, through(c, revision - 1)?, &mut writers)?.budget;
        let mut trace = vec![];
        actions::run(&prior, &[target], &mut writers, Some(&mut trace), true, None)?;
        trace
            .pop()
            .and_then(|t| t.reversal)
            .ok_or("Missing reversal evidence")?
    };
    plan = plan.with_id(crate::budgets::new_id());
    let pending = read(c)?;
    let mut lineage: BTreeMap<String, Writers> = pending
        .iter()
        .filter(|a| a.reverse_of.is_some())
        .map(|a| (a.action_id.clone(), a.restores.clone()))
        .collect();
    let mut q = c
        .prepare("SELECT edit_id, predecessors FROM sync_local_lineage")
        .map_err(error)?;
    let mut rows = q.query([]).map_err(error)?;
    while let Some(row) = rows.next().map_err(error)? {
        lineage.insert(
            row.get(0).map_err(error)?,
            serde_json::from_slice(&row.get::<_, Vec<u8>>(1).map_err(error)?).map_err(error)?,
        );
    }
    let mut owners = visible_writers(c, pending)?;
    plan.follow_reversals(&owners, &lineage);
    let after = actions::replay(before.clone(), std::slice::from_ref(&plan), &mut owners, None)?.budget;
    Ok(Some((after, plan)))
}

fn visible_writers(c: &Connection, pending: Vec<Action>) -> Result<Writers> {
    if pending.is_empty() {
        return crate::sync_storage::checkpoint_writers(c);
    }
    let (base, mut writers) = match crate::sync_storage::read_binding(c)? {
        Some(b) => (b.base, b.writers.gap.unwrap_or(b.writers.confirmed)),
        None => {
            let Some((_, base)) = Store::base_from(c)? else {
                return Ok(Writers::new());
            };
            (base, Writers::new())
        }
    };
    actions::tracked(base, pending, &mut writers)?;
    Ok(writers)
}

fn settle_if_empty(c: &Connection, revision: i64, saved: &Budget) -> Result<()> {
    let empty: bool = c
        .query_row("SELECT NOT EXISTS(SELECT 1 FROM sync_authored)", [], |r| {
            r.get(0)
        })
        .map_err(error)?;
    if empty {
        if let Some(mut binding) = crate::sync_storage::read_binding(c)? {
            let mut light = saved.clone();
            for key in HEAVY_EXTRAS {
                light.extra.remove(*key);
            }
            if binding.remote_version != "0"
                && binding.base == light
                && !c
                    .query_row("SELECT EXISTS(SELECT 1 FROM sync_catchup)", [], |r| {
                        r.get::<_, bool>(0)
                    })
                    .map_err(error)?
            {
                binding.acknowledged_local_revision = revision;
                crate::sync_storage::write_binding(c, &binding)?;
                c.execute("UPDATE sync_local_state SET dirty=0 WHERE id=1", [])
                    .map_err(error)?;
            }
        }
    }
    Ok(())
}
fn append(c: &Connection, revision: i64, mut edit: Entry) -> Result<()> {
    if edit.action.empty() && !edit.action.unproven_predecessor {
        return Ok(());
    }
    crate::sync_storage::ensure_action_writer(c)?;
    edit.edits_transactions = edit.action.edits_transactions()
        || edit
            .groups
            .iter()
            .flatten()
            .any(|path| path.starts_with("transactions/"));
    edit.deleted_transactions = edit.action.deleted_transactions();
    edit.created_transactions = edit.action.insertions();
    if let Some(outcome) = &mut edit.outcome { outcome.bind(&edit.action)?; }
    let data = serde_json::to_vec(&edit).map_err(error)?;
    c.execute(
        "INSERT INTO sync_authored(revision,body) VALUES (?1,?2)",
        params![revision, data],
    )
    .map_err(error)?;
    Ok(())
}

/// Only the forward action crosses the network. The inverse is local Undo data.
#[derive(Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outcome: Option<actions::Saved>,
    inverse: Patch,
    // Local execution metadata. Publication takes only action.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<BTreeSet<String>>,
    #[serde(default, rename = "editsTransactions")]
    edits_transactions: bool,
    #[serde(default, rename = "deletedTransactions")]
    deleted_transactions: Vec<String>,
    #[serde(default, rename = "createdTransactions")]
    created_transactions: Vec<String>,
    #[serde(skip)]
    history: Option<HistoryWrite>,
}
enum HistoryWrite {
    Withdraw(i64),
    Undo { revision: i64, forward: Patch },
    Redo,
}
impl Entry {
    /// A command may calculate a candidate, but the durable result is the
    /// application of its explicit instructions. Refuse to store anything
    /// the other engines could not reproduce from this revision.
    pub(crate) fn resolve(
        connection: &Connection,
        before: &Budget,
        next: &mut Budget,
        forward: &mut Patch,
        authored: Option<Action>,
        inverse: &mut Patch,
        origin: Origin,
    ) -> Result<Self> {
        if let Origin::Withdraw(id) = origin {
            return Ok(Self {
                action: Action::default(),
                outcome: None,
                inverse: inverse.clone(),
                groups: vec![],
                edits_transactions: false,
                deleted_transactions: vec![],
                created_transactions: vec![],
                history: Some(HistoryWrite::Withdraw(id)),
            });
        }
        let planned = authored.is_some() && matches!(origin, Origin::Undo(_) | Origin::Redo(_));
        let mut entry = Self::budget(before, forward.clone(), authored, inverse.clone(), origin)?;
        if planned {
            entry.history = None;
        }
        // Pre-upgrade inverses without recorded groups stay indivisible.
        // Diagnostic retention must never alter the safety of a reversal.
        let mut base = before.clone();
        for k in HEAVY_EXTRAS {
            base.extra.remove(*k);
        }
        let mut trace = Vec::new();
        let mut visible = if planned {
            visible_writers(connection, read(connection)?)?
        } else {
            Writers::new()
        };
        let mut applied = if enrolled(connection)? {
            let (applied, outcome) = actions::author(base, &entry.action, &mut visible, &mut trace)?;
            entry.outcome = outcome;
            applied
        } else {
            actions::replay(base, std::slice::from_ref(&entry.action), &mut visible, Some(&mut trace))?.budget
        };
        let effect = trace.pop().ok_or("Missing local execution result")?;
        entry.groups = effect.groups();
        for k in HEAVY_EXTRAS {
            if let Some(value) = next.extra.get(*k) {
                applied.extra.insert((*k).to_owned(), value.clone());
            }
        }
        // SQLite reads assignments in key order.
        next.assignments
            .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
        if applied != *next {
            return Err(format!(
                "ACTION_MISMATCH: {} did not reproduce its local write. Nothing was committed.",
                entry.action.action_id
            ));
        }
        // Derive the local undo data from the executor's accepted writes.
        // Preserve the optimistic candidate check for adapter regressions.
        *forward = Patch::capture(before, &applied, None);
        *inverse = forward.inverse(before, &applied);
        entry.inverse = inverse.clone();
        strip(&mut entry.inverse);
        *next = applied;
        Ok(entry)
    }
    fn budget(
        before: &Budget,
        mut forward: Patch,
        authored: Option<Action>,
        mut inverse: Patch,
        origin: Origin,
    ) -> Result<Self> {
        strip(&mut inverse);
        strip(&mut forward);
        let action = if let Some(mut action) = authored {
            action.set_schema(forward.schema_version);
            action
        } else if origin == Origin::User {
            Action::command(
                before,
                forward.clone(),
                &inverse,
                crate::commands::CommandWrites::Replacement,
            )?
        } else {
            // An inverse can intentionally restore a previously deleted row.
            Action::author(before, forward.clone(), &inverse, vec![])?
        };
        let history = match origin {
            Origin::Undo(revision) => Some(HistoryWrite::Undo { revision, forward }),
            Origin::Redo(_) => Some(HistoryWrite::Redo),
            _ => None,
        };
        Ok(Self {
            action,
            outcome: None,
            inverse,
            groups: vec![],
            edits_transactions: false,
            deleted_transactions: vec![],
            created_transactions: vec![],
            history,
        })
    }
    pub(crate) fn posting(
        field: crate::store::PostingField,
        current_schema: Option<u32>,
        old: &crate::domain::Transaction,
        new: &crate::domain::Transaction,
        inverse: Patch,
        schema: Option<u32>,
    ) -> Result<Self> {
        let mut action = Action::posting(field, old, new)?;
        action.set_schema(schema);
        let outcome = match current_schema {
            Some(schema) => actions::Saved::posting(&action, schema, old, new)?,
            None => None,
        };
        Ok(Self {
            action,
            outcome,
            inverse,
            groups: vec![],
            edits_transactions: false,
            deleted_transactions: vec![],
            created_transactions: vec![],
            history: None,
        })
    }
    fn from_legacy(before: &Budget, after: &Budget) -> Result<Self> {
        Self::budget(
            before,
            Patch::diff(before, after),
            None,
            Patch::diff(after, before),
            Origin::User,
        )
    }
    fn new(batch: Batch) -> Result<Self> {
        let action = Action::upgrade(&batch.seen, batch.forward()?)?;
        Ok(Self {
            action,
            outcome: None,
            inverse: batch.seen,
            groups: vec![],
            edits_transactions: false,
            deleted_transactions: vec![],
            created_transactions: vec![],
            history: None,
        })
    }
}
// v6 had no action ID. Assign once, inside the schema transaction, so
// preparing a request, a restart and its eventual receipt see the same ID.
pub(crate) fn migrate_journal(c: &Connection) -> Result<()> {
    let mut q=c.prepare("SELECT revision,body FROM sync_authored WHERE json_type(CAST(body AS TEXT),'$.seen') IS NOT NULL").map_err(error)?;
    let rows = q
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?;
    if !rows.is_empty() {
        crate::sync_storage::ensure_action_writer(c)?;
    }
    for (revision, data) in rows {
        let mut entry = Entry::new(serde_json::from_slice(&data).map_err(error)?)?;
        entry.deleted_transactions = entry.action.deleted_transactions();
        entry.created_transactions = entry.action.insertions();
        entry.edits_transactions = entry.action.edits_transactions();
        c.execute(
            "UPDATE sync_authored SET body=?1 WHERE revision=?2",
            params![serde_json::to_vec(&entry).map_err(error)?, revision],
        )
        .map_err(error)?;
    }
    Ok(())
}
fn read_entry(data: &[u8]) -> Result<Entry> {
    let entry: Entry = serde_json::from_slice(data).map_err(error)?;
    if entry.action.version != actions::CURRENT {
        return Err("UPDATE_REQUIRED: Unknown action format".into());
    }
    // Fail before conflict handling can mistake damaged evidence for a rejected edit.
    if let Some(outcome) = &entry.outcome { outcome.validate(&entry.action)?; }
    Ok(entry)
}

fn read(c: &Connection) -> Result<Vec<Action>> {
    through(c, i64::MAX)
}
fn through(c: &Connection, revision: i64) -> Result<Vec<Action>> {
    let mut q = c
        .prepare("SELECT body FROM sync_authored WHERE revision<=?1 ORDER BY revision")
        .map_err(error)?;
    let mut cursor = q.query([revision]).map_err(error)?;
    let mut batches = vec![];
    while let Some(row) = cursor.next().map_err(error)? {
        let data: Vec<u8> = row.get(0).map_err(error)?;
        let mut entry = read_entry(&data)?;
        entry.action.saved = entry.outcome.map(std::sync::Arc::new);
        batches.push(entry.action);
    }
    Ok(batches)
}

// An older caller may still resolve a serialized action list. Those bytes
// never contain local results. A typed resolution, by contrast, must also
// match the result evidence read from the same durable queue at freeze.
fn matches_queue(durable: &mut [Action], input: &[Action]) -> bool {
    if input.iter().all(|a| a.saved.is_none()) {
        for action in durable.iter_mut() { action.saved = None; }
    }
    durable == input
}

// Private execution evidence is frozen in the same transaction as the
// immutable bytes. A receipt after restart promotes these exact results.
#[derive(Serialize, Deserialize)]
pub(crate) struct FrozenExecution {
    pub(crate) writers: Writers,
    results: Vec<FrozenResult>,
}
#[derive(Serialize, Deserialize)]
struct FrozenResult {
    id: String,
    reason: Option<String>,
    count: usize,
    trace: Value,
    reversal: Action,
    #[serde(default)]
    restored: Writers,
}

impl FrozenExecution {
    pub(crate) fn needs_before(&self) -> bool {
        self.results.iter().any(|result| {
            result.trace["operations"].as_array()
                .is_some_and(|ops| ops.iter().any(|op| op["reason"].is_string()))
        })
    }
}

fn capture_execution(
    binding: crate::sync_storage::Binding,
    queue: &[Action],
    candidate: &Budget,
) -> Result<FrozenExecution> {
    let mut writers = binding.writers.confirmed;
    let mut trace = vec![];
    let result = actions::run(
        &binding.base,
        queue,
        &mut writers,
        Some(&mut trace),
        true,
        None,
    )?;
    if result.budget != *candidate || trace.len() != queue.len() {
        return Err("Captured execution differs from the frozen budget.".into());
    }
    freeze_results(queue, writers, trace)
}

fn freeze_results(
    queue: &[Action],
    writers: Writers,
    trace: Vec<actions::Trace>,
) -> Result<FrozenExecution> {
    if trace.len() != queue.len() {
        return Err("Duplicate edit ID".into());
    }
    let results = queue
        .iter()
        .zip(trace)
        .map(|(action, details)| {
            Ok(FrozenResult {
                id: action.action_id.clone(),
                reason: details.reason.map(str::to_owned),
                count: details.written_count(),
                trace: serde_json::to_value(&details).map_err(error)?,
                restored: details.restored,
                reversal: details.reversal.ok_or("Missing frozen reversal")?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(FrozenExecution { writers, results })
}

// None inside the pair means the audience filter returned the candidate
// unchanged. The writers always pass through their own filter.
type SharedProjection = (Option<Budget>, Writers);

fn publication_wire<'a>(
    candidate: &'a Budget,
    writers: &'a Writers,
    shared: Option<&'a SharedProjection>,
) -> (&'a Budget, &'a Writers) {
    match shared {
        Some((filtered, visible)) => (filtered.as_ref().unwrap_or(candidate), visible),
        None => (candidate, writers),
    }
}

/// Opaque short-lived evidence. A caller can seal the returned writes
/// but cannot manufacture or modify their private execution record.
pub struct Publication<'a> {
    candidate: Budget,
    /// In a shared budget, what the others get of the candidate and its writers.
    shared: Option<SharedProjection>,
    page: Option<Value>,
    evidence: Evidence<'a>,
}

pub(crate) struct Evidence<'a> {
    binding: Option<&'a crate::sync_storage::Binding>,
    queue: Vec<Action>,
    frozen: FrozenExecution,
}

impl<'a> Evidence<'a> {
    pub(crate) fn parent(&self) -> Option<&'a crate::sync_storage::Binding> {
        self.binding
    }
}

impl<'a> Publication<'a> {
    pub fn initial(candidate: Budget) -> Self {
        Self {
            candidate,
            shared: None,
            page: None,
            evidence: Evidence {
                binding: None,
                queue: Vec::new(),
                frozen: FrozenExecution { writers: Writers::new(), results: Vec::new() },
            },
        }
    }
    pub fn budget(&self) -> &Budget { &self.candidate }
    pub fn writers(&self) -> &Writers { &self.evidence.frozen.writers }
    pub fn page(&self) -> Option<&Value> { self.page.as_ref() }
    /// The budget and writers to upload: everything in a private budget, and in a shared one
    /// what everyone in it may see. The page always matches these.
    pub fn wire(&self) -> (&Budget, &Writers) {
        publication_wire(&self.candidate, self.writers(), self.shared.as_ref())
    }

    pub(crate) fn into_parts(self) -> (Budget, Evidence<'a>) {
        (self.candidate, self.evidence)
    }
}

pub(crate) fn verify_frozen(
    c: &Connection,
    binding: &crate::sync_storage::Binding,
    intent: &crate::sync_storage::UploadIntent,
    partial: bool,
    publication: Option<Evidence<'_>>,
) -> Result<Option<FrozenExecution>> {
    #[cfg(feature = "test-support")]
    let _profile = crate::test_support::sync_metrics::span("execution_verify");
    let Some(ids) = intent.manifest.get("editIds") else {
        return if partial
            || matches!(
                intent.manifest["payload"]["context"]["writer"].as_str(),
                Some("effects-1" | "effects-base-1")
            ) {
            Err("An action upload must identify every edit.".into())
        } else {
            Ok(None)
        };
    };
    let mut queue = through(c, intent.local_revision)?;
    if queue.is_empty()
        || queue.len() > 512
        || ids != &serde_json::json!(queue.iter().map(|a| &a.action_id).collect::<Vec<_>>())
    {
        return Err("The upload does not identify the frozen edits.".into());
    }
    let frozen = match publication {
        Some(result) if result.binding == Some(binding) && matches_queue(&mut queue, &result.queue) => result.frozen,
        Some(_) => return Err("CONFLICT: The publication inputs changed before freeze.".into()),
        None => capture_execution(binding.clone(), &queue, &intent.candidate)?,
    };
    Ok(Some(frozen))
}

pub(crate) fn acknowledged(
    c: &Connection,
    intent: &crate::sync_storage::UploadIntent,
    receipt: &Value,
    version: &str,
    prior: Option<&crate::sync_storage::Binding>,
    restored: Option<FrozenExecution>,
) -> Result<Writers> {
    let Some(ids) = intent.manifest.get("editIds") else {
        return Ok(Writers::new());
    };
    Store::verify_edit_receipts(&intent.manifest, receipt)?;
    let queue = through(c, intent.local_revision)?;
    if !ids.as_array().is_some_and(|list| list.len() == queue.len()) {
        return Err("Edit receipt count differs from the frozen journal.".into());
    }
    for (ordinal, action) in queue.iter().enumerate() {
        if ids[ordinal] != action.action_id {
            return Err("Edit receipt does not match the frozen journal.".into());
        }
    }
    let mut writers = Writers::new();
    if let Some(binding) = prior {
        let frozen = if let Some(restored) = restored {
            restored
        } else {
            use rusqlite::OptionalExtension;
            let saved: Option<Vec<u8>> = c
                .query_row(
                    "SELECT body FROM sync_execution WHERE operation_id=?1 AND digest=?2",
                    params![intent.operation_id, intent.digest],
                    |r| r.get(0),
                )
                .optional()
                .map_err(error)?;
            match saved {
                Some(data) => serde_json::from_slice(&data).map_err(error)?,
                None if matches!(
                    intent.manifest["payload"]["context"]["writer"].as_str(),
                    Some("effects-1" | "effects-base-1")
                ) =>
                {
                    return Err("Missing frozen execution evidence".into())
                }
                // Old pending bytes were created before local executions were pinned.
                None => capture_execution(binding.clone(), &queue, &intent.candidate)?,
            }
        };
        if frozen.results.len() != queue.len() {
            return Err("Missing frozen edit".into());
        }
        writers = frozen.writers;
        // The journal, proof, local outcome and cursor commit in one SQLite transaction.
        // Do not log financial values. Only an inapplicable action keeps its recoverable input.
        let mut rows = c
            .prepare("SELECT revision FROM sync_authored WHERE revision<=?1 ORDER BY revision")
            .map_err(error)?;
        let revisions = rows
            .query_map([intent.local_revision], |r| r.get::<_, i64>(0))
            .map_err(error)?;
        let mut lost = Vec::new();
        for (ordinal, (action, revision)) in queue.iter().zip(revisions).enumerate() {
            let details = &frozen.results[ordinal];
            let revision = revision.map_err(error)?;
            if details.id != action.action_id {
                return Err("Frozen evidence does not match receipt".into());
            }
            remember(c, revision, &details.reversal)?;
            if action.reverse_of.is_some() && details.count > 0 {
                c.execute(
                    "INSERT OR REPLACE INTO sync_local_lineage(edit_id,predecessors) VALUES(?1,?2)",
                    params![
                        action.action_id,
                        serde_json::to_vec(&details.restored).map_err(error)?
                    ],
                )
                .map_err(error)?;
                c.execute("DELETE FROM sync_local_lineage WHERE rowid <= (SELECT rowid FROM sync_local_lineage ORDER BY rowid DESC LIMIT 1 OFFSET 100)",[]).map_err(error)?;
            }
            // A long offline queue can split a pending reversal from its
            // original. Only the unfrozen suffix may acquire new evidence.
            pin_suffix(c, intent.local_revision, &details.id, &details.reversal)?;
            let reason = details.reason.as_deref();
            let recovery = reason
                .map(|_| serde_json::to_vec(action))
                .transpose()
                .map_err(error)?;
            let outcome = if crate::sync_storage::decimal(version)?
                != crate::sync_storage::decimal(&intent.expected_version)? + 1
            {
                "awaiting gap"
            } else {
                // The account has this save now, so what became of it is final.
                lost.extend(action.lost_note(&details.trace, [&intent.candidate, &binding.base]));
                reason.unwrap_or("applied")
            };
            c.execute("INSERT OR REPLACE INTO sync_edit_log (edit_id, revision, version, ordinal, outcome, path_count, recovery, trace)
                VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![action.action_id,revision,version,ordinal as i64,outcome,details.count as i64,recovery,serde_json::to_vec(&details.trace).map_err(error)?]).map_err(error)?;
        }
        c.execute("DELETE FROM sync_edit_log WHERE recovery IS NULL AND rowid NOT IN (SELECT rowid FROM sync_edit_log ORDER BY rowid DESC LIMIT 256)",[]).map_err(error)?;
        // Only this device ran these saves from its own journal, and a receipt settles once: the
        // person who made the change is told, one time.
        crate::sync_storage::write_notices(c, binding, &lost)?;
    }
    Ok(writers)
}

impl Store {
    pub fn verify_edit_receipts(manifest: &Value, receipt: &Value) -> Result<()> {
        let Some(ids) = manifest.get("editIds") else {
            return Ok(());
        };
        let ids = ids.as_array().ok_or("Invalid edit list")?;
        if manifest.get("editProofs").is_some() && manifest["editProofs"] != receipt["editProofs"] {
            return Err("Edit content proofs differ from the frozen upload.".into());
        }
        let edits = receipt["edits"].as_array().ok_or("Missing edit receipts")?;
        if ids.is_empty()
            || ids.len() != edits.len()
            || ids
                .iter()
                .zip(edits)
                .enumerate()
                .any(|(n, (id, e))| e["id"] != *id || e["ordinal"] != n)
        {
            return Err("Edit receipts do not match the submitted order. Journal retained.".into());
        }
        Ok(())
    }

    /// Bound the manifest without splitting a user command.
    pub fn publication_cut(&self, revision: i64) -> Result<i64> {
        self.connection.query_row("SELECT CASE WHEN EXISTS(SELECT 1 FROM sync_authored LIMIT 1 OFFSET 512) THEN (SELECT revision FROM sync_authored ORDER BY revision LIMIT 1 OFFSET 511) ELSE ?1 END", [revision], |r|r.get(0)).map_err(error)
    }

    /// Current edits already carry everything needed to replay the prefix.
    /// Only a pre-journal file needs an owned copy of its saved projection.
    pub fn publication_prefix(
        &mut self,
        status: &crate::store::Status,
        base: &Budget,
    ) -> Result<(i64, Value)> {
        let (cut, queue) = self.pending_prefix(status, base)?;
        Ok((cut, serde_json::to_value(queue).map_err(error)?))
    }

    fn pending_prefix(&mut self, status: &crate::store::Status, base: &Budget) -> Result<(i64, Vec<Action>)> {
        if self.status()?.token != status.token {
            return Err("The budget changed before sync. Retry with its latest revision.".into());
        }
        if !self.has_pending_edits()? {
            let saved = self.publication_view()?.0.into_owned();
            self.import_pending(&status.token, Some(base), &saved)?;
        }
        let cut = self.publication_cut(status.revision)?;
        Ok((cut, through(&self.connection, cut)?))
    }

    pub fn apply_tracked(
        accepted: Budget,
        actions: Value,
        writers: &mut Writers,
    ) -> Result<Budget> {
        let (budget, next) = Self::execute_page(accepted, actions, writers.clone())?;
        *writers = next;
        Ok(budget)
    }

    /// The shared boundary for both the receiving service and publication.
    /// Success returns a matched budget and writer checkpoint. A rejected
    /// prefix has no observable effect. A catch-up can transfer ownership
    /// of both inputs without copying a long history on every page.
    pub fn execute_page(
        accepted: Budget,
        actions: Value,
        mut writers: Writers,
    ) -> Result<(Budget, Writers)> {
        let result = actions::tracked(
            accepted,
            serde_json::from_value(actions).map_err(error)?,
            &mut writers,
        )?;
        Ok((result.budget, writers))
    }

    /// Published only inside the authenticated payload. Exclude recovery
    /// images, UI drafts, local sequence numbers and heavy import material.
    pub fn ordered_publication(&self) -> Result<Value> {
        serde_json::to_value(read(&self.connection)?).map_err(error)
    }

    /// Both a joining client and an existing client use this same engine.
    pub fn apply_actions(accepted: &Budget, actions: Value) -> Result<Budget> {
        Self::apply_page(accepted.clone(), actions)
    }

    /// A catch-up can consume a long suffix without cloning the budget on each page.
    pub fn apply_page(accepted: Budget, actions: Value) -> Result<Budget> {
        Ok(actions::execute(accepted, serde_json::from_value(actions).map_err(error)?)?.budget)
    }

    /// Fail closed on a writer that did not describe the stored result. Report
    /// only the revision and collection, never a transaction value.
    pub fn verify_publication(
        base: &Budget,
        saved: &Budget,
        actions: &Value,
        revision: i64,
        writers: &mut Writers,
    ) -> Result<()> {
        let (replayed, staged) =
            Self::execute_page(base.clone(), actions.clone(), writers.clone())?;
        if &replayed == saved {
            *writers = staged;
            return Ok(());
        }
        let area = if replayed.transactions != saved.transactions {
            "transactions"
        } else if replayed.assignments != saved.assignments {
            "assignments"
        } else if replayed.categories != saved.categories {
            "categories"
        } else if replayed.accounts != saved.accounts {
            "accounts"
        } else if replayed.extra != saved.extra {
            "budget properties"
        } else {
            "header"
        };
        Err(format!(
            "ACTION_MISMATCH: Cannot reproduce {area} at revision {revision}. Journal retained."
        ))
    }

    pub fn has_pending_edits(&self) -> Result<bool> {
        self.connection
            .query_row("SELECT EXISTS(SELECT 1 FROM sync_authored)", [], |r| {
                r.get(0)
            })
            .map_err(error)
    }

    /// A legacy dirty file can lack an authored queue. Capture the old net
    /// edit once, before accepting any new parent. The revision guard prevents
    /// a concurrent editor from publishing a prefix based on stale data.
    pub fn apply_pending_actions(
        &mut self,
        token: &str,
        base: Option<&Budget>,
        saved: &Budget,
        accepted: &Budget,
    ) -> Result<crate::projection::Projection> {
        self.project_pending(token, base, saved, accepted, None, &[])
    }

    pub fn has_undelivered(&self, delivered: &[String]) -> Result<bool> {
        if delivered.is_empty() {
            return self.has_pending_edits();
        }
        self.connection.query_row("SELECT EXISTS(SELECT 1 FROM sync_authored WHERE json_extract(CAST(body AS TEXT),'$.action.actionId') NOT IN (SELECT value FROM json_each(?1)))",
            [serde_json::to_string(delivered).map_err(error)?], |r| r.get(0)).map_err(error)
    }

    /// Legacy checkpoints have no ownership map. Persist the version that
    /// changed each guarded field so a retry after restart evaluates the same
    /// condition as the original receive. No snapshot diff on action streams.
    pub fn checkpoint_guards(
        &self,
        base: &Budget,
        head: &Budget,
        version: &str,
        mut known: Writers,
    ) -> Result<Writers> {
        if !read(&self.connection)?
            .iter()
            .any(|action| action.requires.is_some())
        {
            return Ok(Writers::new());
        }
        if base != head {
            let mut changes = Action::record(base, head)?;
            changes.action_id = format!("checkpoint/{version}");
            changes.record_effects(&mut known);
        }
        Ok(known)
    }

    /// Before rebasing on a different parent, verify the entire local
    /// projection against its original parent. No accepted ids may be removed
    /// until this succeeds. A legacy file without a queue uses import_pending.
    pub fn pending_matches_saved(
        &self,
        binding: &crate::sync_storage::Binding,
        saved: &Budget,
        token: &str,
    ) -> Result<bool> {
        if !self.has_pending_edits()? { return Ok(true); }
        let queue = read(&self.connection)?;
        let mut writers = binding.writers.confirmed.clone();
        let replay = actions::run(&binding.base, &queue, &mut writers, None, true, None)?;
        if self.status()?.token != token || !self.matches_sync_binding(binding)? {
            return Err("The local sync ancestry changed during download; retry sync.".into());
        }
        Ok(replay.budget == *saved)
    }

    pub fn project_pending(
        &mut self,
        token: &str,
        base: Option<&Budget>,
        saved: &Budget,
        accepted: &Budget,
        confirmed: Option<Writers>,
        delivered: &[String],
    ) -> Result<crate::projection::Projection> {
        // Legacy snapshots carry no edit identities. Conservatively guard
        // history against properties changed since our last common snapshot.
        self.import_pending(token, base, saved)?;
        let mut queue = if base.is_none() {
            vec![Action::record(&Budget::default(), saved)?]
        } else {
            read(&self.connection)?
        };
        queue.retain(|a| !delivered.contains(&a.action_id));
        for action in &mut queue {
            if action
                .reverse_of
                .as_ref()
                .is_some_and(|id| delivered.contains(id))
            {
                action.unproven_predecessor = true;
            }
        }
        let mut writers = match confirmed {
            Some(w) => w,
            None => {
                let mut w = Writers::new();
                if let Some(b) = base.filter(|b| *b != accepted) {
                    if queue.iter().any(|a| a.requires.is_some()) {
                        Action::record(b, accepted)?.record_effects(&mut w);
                    }
                }
                w
            }
        };
        let mut out = actions::run(accepted, &queue, &mut writers, None, false, None)?;
        if let Some(b) = base {
            recovery(&mut out, b, accepted);
        }
        Ok(out)
    }

    pub fn apply_pending_tracked(
        &mut self,
        token: &str,
        base: Option<&Budget>,
        saved: &Budget,
        accepted: &Budget,
        writers: Writers,
    ) -> Result<crate::projection::Projection> {
        self.project_pending(token, base, saved, accepted, Some(writers), &[])
    }

    fn import_pending(&mut self, token: &str, base: Option<&Budget>, saved: &Budget) -> Result<()> {
        let status = self.status()?;
        if status.token != token {
            return Err("The budget changed before sync. Retry with its latest revision.".into());
        }
        if let Some(original) = base {
            if !self.has_pending_edits()?
                && original != saved
                && !self
                    .connection
                    .query_row("SELECT EXISTS(SELECT 1 FROM sync_catchup)", [], |r| {
                        r.get::<_, bool>(0)
                    })
                    .map_err(error)?
            {
                let tx = self
                    .connection
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(error)?;
                let rev: i64 = tx
                    .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
                    .map_err(error)?;
                if rev != status.revision {
                    return Err("The budget changed during sync.".into());
                }
                require_legacy(&tx)?;
                append(&tx, rev, Entry::from_legacy(original, saved)?)?;
                tx.commit().map_err(error)?;
            }
        }
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) fn import_actions(
    base: Option<&Budget>,
    saved: &Budget,
    accepted: &Budget,
) -> Result<crate::projection::Projection> {
    let empty = Budget::default();
    let b = base.unwrap_or(&empty);
    let mut head = accepted.clone();
    // Legacy snapshots have no action IDs. Allocate legacy row names once
    // from the verified common file, never from the edited display values.
    for t in &mut head.transactions {
        if let Some(prior) = b.transactions.iter().find(|p| p.id == t.id) {
            if prior.splits != t.splits {
                crate::split_identity::inherit_legacy(t, &prior.splits);
            }
        }
    }
    // Pre-journal imports carried whole record replacements, including
    // explicit recreation. New actions do not recreate a deleted target.
    let mut restored = false;
    for t in &saved.transactions {
        if b.transactions.iter().any(|old| old.id == t.id && old != t)
            && !head.transactions.iter().any(|x| x.id == t.id)
        {
            head.transactions.push(t.clone());
            restored = true;
        }
    }
    // A snapshot with no local changes has no intent to displace.
    let change = Action::record(b, saved)?;
    let mut out = actions::execute(head, if change.empty() { vec![] } else { vec![change] })?;
    for (t, source) in out.budget.transactions.iter_mut().filter_map(|t| {
        accepted
            .transactions
            .iter()
            .find(|a| a.id == t.id)
            .map(|a| (t, a))
    }) {
        if source.splits.iter().all(|s| !s.extra.contains_key("legId")) {
            for l in &mut t.splits {
                if l.extra
                    .get("legId")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.starts_with("lg-origin-"))
                {
                    l.extra.remove("legId");
                }
            }
        }
    }
    recovery(&mut out, b, accepted);
    out.superseded_remote |= restored;
    Ok(out)
}

// Recovery metadata is deliberately downstream of application. It cannot
// affect a financial value, retry or author an action.
fn recovery(out: &mut crate::projection::Projection, base: &Budget, head: &Budget) {
    if base == head || &out.budget == head {
        return;
    }
    let before: BTreeMap<_, _> = base.transactions.iter().map(|t| (&t.id, t)).collect();
    let current: BTreeMap<_, _> = head.transactions.iter().map(|t| (&t.id, t)).collect();
    for t in &out.budget.transactions {
        let (Some(old), Some(accepted)) = (before.get(&t.id), current.get(&t.id)) else {
            continue;
        };
        if *old == *accepted || t == *accepted {
            continue;
        }
        for (n, line) in t.splits.iter().enumerate() {
            let lookup = |r: &crate::domain::Transaction| {
                let id = line.extra.get("legId").or_else(|| line.extra.get("id"));
                let target = r
                    .splits
                    .iter()
                    .find(|s| {
                        id.is_some() && s.extra.get("legId").or_else(|| s.extra.get("id")) == id
                    })
                    .or_else(|| r.splits.get(n));
                target
                    .and_then(|s| s.extra.get("subcategoryId"))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            let local = line
                .extra
                .get("subcategoryId")
                .cloned()
                .unwrap_or(Value::Null);
            let remote = lookup(accepted);
            if local != remote && lookup(old) != remote {
                out.recovery.push(crate::projection::LabelLoss {
                    kind: "transaction",
                    id: t.id.clone(),
                    field: "subcategoryId",
                    local,
                    remote,
                });
            }
        }
        if t.amount != accepted.amount && old.amount != accepted.amount
            || t.status != accepted.status && old.status != accepted.status
            || t.memo != accepted.memo && old.memo != accepted.memo
            || t.account_id != accepted.account_id && old.account_id != accepted.account_id
            || t.splits != accepted.splits && old.splits != accepted.splits
            || t.extra.get(crate::posting_facts::KEY)
                != accepted.extra.get(crate::posting_facts::KEY)
                && old.extra.get(crate::posting_facts::KEY)
                    != accepted.extra.get(crate::posting_facts::KEY)
        {
            out.displaced.insert((t.id.clone(), "posting"));
        }
    }
    if (head.name != base.name && head.name != out.budget.name)
        || head
            .assignments
            .iter()
            .any(|a| !base.assignments.contains(a) && !out.budget.assignments.contains(a))
        || head
            .categories
            .iter()
            .any(|a| !base.categories.contains(a) && !out.budget.categories.contains(a))
        || head.transactions.iter().any(|t| {
            before.get(&t.id).is_some_and(|old| *old != t)
                && !out.budget.transactions.iter().any(|x| x.id == t.id)
        })
        || head.extra.iter().any(|(k, v)| {
            k != "moneyMoves" && base.extra.get(k) != Some(v) && out.budget.extra.get(k) != Some(v)
        })
    {
        out.displaced.insert((String::new(), "budget value"));
    }
    #[cfg(any(test, feature = "test-support"))]
    { out.superseded_remote = !out.displaced.is_empty() || !out.recovery.is_empty(); }
}

// A direct local loan move carries the funding choice it displaced, just
// like a move from the loan editor. This metadata stays inside encryption.
pub(crate) fn prepare_links(before: &Budget, after: &mut Budget) {
    let Some(old) = before.extra.get("loans").and_then(Value::as_array) else {
        return;
    };
    for loan in after
        .extra
        .get_mut("loans")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let Some(prior) = old.iter().find(|p| p["accountId"] == loan["accountId"]) else {
            continue;
        };
        if prior["categoryId"] != loan["categoryId"]
            && loan["payoffPlan"]["fundFromCategory"] == true
            && prior["categoryId"].is_string()
            && loan.get("previousFundingCategory").is_none()
        {
            loan["previousFundingCategory"] = prior["categoryId"].clone();
            loan["previousFunded"] = prior["payoffPlan"]["fundFromCategory"].clone();
        }
    }
}
