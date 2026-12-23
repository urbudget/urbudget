//! A prepared delta owns the exact request, a reference to its verified parent,
//! and the local result of the frozen edit prefix. The wire page can exclude
//! private fields. It must never be used to reconstruct the local candidate.
//!
//! Keep the existing unique prepared slot, operation ID and terminal receipt.
//! Old readers expect a Budget here. A string is deliberately outside that
//! grammar so they cannot promote a partial ledger or retire the queue.
use super::*;
use crate::{ordered_edits::FrozenExecution, patch::Patch};
use serde::de::{value::MapAccessDeserializer, MapAccess, Visitor};
use sha2::{Digest, Sha256};
use std::{fmt, io::Read};

pub(crate) mod history;
const FORMAT: &str = "Finish syncing in the newer UrBudget before downgrading. urbudget-upload/1/";
const BROKEN: &str = "RECOVERY_REQUIRED: The frozen upload no longer matches its journal. Preserve this budget for recovery.";
fn err(e: impl ToString) -> String {
    e.to_string()
}

pub(super) enum Candidate {
    Full(Budget),
    Journal(String),
    History(String),
}

// Untagged deserialization buffers every field of legacy snapshots. Dispatch
// on the first token so older large uploads retain the streaming reader.
impl<'de> Deserialize<'de> for Candidate {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Candidate;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a complete budget or a versioned upload journal")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                m: M,
            ) -> std::result::Result<Candidate, M::Error> {
                Budget::deserialize(MapAccessDeserializer::new(m)).map(Candidate::Full)
            }
            fn visit_str<E: serde::de::Error>(self, s: &str) -> std::result::Result<Candidate, E> {
                let (tag, history) = if let Some(tag) = s.strip_prefix(FORMAT) {
                    (tag, false)
                } else if let Some(tag) = s.strip_prefix(history::FORMAT) {
                    (tag, true)
                } else {
                    return Err(E::custom(
                        "UPDATE_REQUIRED: Unknown upload journal version.",
                    ));
                };
                if tag.len() != 64 || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(E::custom(BROKEN));
                }
                Ok(if history {
                    Candidate::History(tag.to_owned())
                } else {
                    Candidate::Journal(tag.to_owned())
                })
            }
        }
        d.deserialize_any(Reader)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal {
    parent: [u8; 32],
    prefix: [u8; 32],
    patch: Patch,
    removed: Vec<String>,
    // Only changed writer paths. The per-save results include the original
    // undo evidence, decisions and order, even for equal-value writes.
    execution: FrozenExecution,
}

impl<C> UploadIntent<C> {
    pub(crate) fn replace<T>(self, candidate: T) -> (UploadIntent<T>, C) {
        (
            UploadIntent {
                operation_id: self.operation_id,
                identity: self.identity,
                expected_version: self.expected_version,
                local_revision: self.local_revision,
                candidate,
                manifest: self.manifest,
                payload: self.payload,
                metadata: self.metadata,
                digest: self.digest,
            },
            self.candidate,
        )
    }
    pub fn into_request(self) -> UploadIntent<()> {
        self.replace(()).0
    }
}

// Pin the exact SQLite bytes. Reading the blob incrementally costs a fixed
// buffer regardless of ledger length. No dependence on future JSON encoders.
fn parent(db: &Connection) -> Result<[u8; 32]> {
    if confirmed::active(db)? || suffix::tip(db)?.is_some() {
        return Err(BROKEN.into());
    }
    let mut input = db
        .blob_open("main", "sync_binding_v2", "data", 1, true)
        .map_err(err)?;
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("parent_digest_bytes", input.len());
    let mut hash = Sha256::new();
    let mut buf = [0u8; 16384];
    loop {
        let n = input.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().into())
}

fn prefix(db: &Connection, cut: i64) -> Result<[u8; 32]> {
    let mut stmt = db
        .prepare("SELECT revision,body FROM sync_authored WHERE revision<=?1 ORDER BY revision")
        .map_err(err)?;
    let mut rows = stmt.query([cut]).map_err(err)?;
    let mut hash = Sha256::new();
    while let Some(row) = rows.next().map_err(err)? {
        let data = row.get_ref(1).map_err(err)?.as_blob().map_err(err)?;
        hash.update(row.get::<_, i64>(0).map_err(err)?.to_le_bytes());
        hash.update((data.len() as u64).to_le_bytes());
        hash.update(data);
    }
    Ok(hash.finalize().into())
}

// This local consistency check is separate from the authenticated wire
// digest. Bind both durable halves, including the operation ID and cut.
fn tag(request: &UploadIntent<()>, body: &[u8]) -> Result<String> {
    tag_for(FORMAT, request, body)
}

fn tag_for(format: &str, request: &UploadIntent<()>, body: &[u8]) -> Result<String> {
    let mut h = Sha256::new();
    h.update(format);
    serde_json::to_writer(&mut h, request).map_err(err)?;
    h.update(body);
    Ok(format!("{:x}", h.finalize()))
}

pub(super) fn eligible(intent: &UploadIntent, base: &Binding) -> bool {
    // Assignment patches carry keyed values only. Even an order-only
    // change from a legacy unsorted parent must round-trip exactly.
    fn ordered(b: &Budget) -> bool {
        b.assignments
            .windows(2)
            .all(|w| (&w[0].month, &w[0].category_id) < (&w[1].month, &w[1].category_id))
    }
    let after = &intent.candidate;
    intent.manifest["payload"]["context"]["writer"] == "effects-1"
        && base.writers.gap.is_none()
        && after.schema_version >= base.base.schema_version
        && (after.assignments == base.base.assignments || (ordered(&base.base) && ordered(after)))
}

pub(super) fn persist(
    tx: &rusqlite::Transaction<'_>,
    intent: UploadIntent,
    base: &Binding,
    mut execution: FrozenExecution,
) -> Result<UploadIntent> {
    let (request, candidate) = intent.replace(());
    let old = &base.writers.confirmed;
    let removed = old
        .keys()
        .filter(|key| !execution.writers.contains_key(*key))
        .cloned()
        .collect();
    execution.writers.retain(|key, v| old.get(key) != Some(v));
    let journal = Journal {
        parent: parent(tx)?,
        prefix: prefix(tx, request.local_revision)?,
        patch: Patch::diff(&base.base, &candidate),
        removed,
        execution,
    };
    let body = serde_json::to_vec(&journal).map_err(err)?;
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("execution_write_bytes", body.len());
    let marker = format!("{FORMAT}{}", tag(&request, &body)?);
    let stored = request.replace(marker).0;
    persist_pair(tx, &stored, &body)?;
    Ok(stored.replace(candidate).0)
}

fn persist_pair(
    tx: &rusqlite::Transaction<'_>,
    stored: &UploadIntent<String>,
    body: &[u8],
) -> Result<()> {
    super::write_record(tx, stored)?;
    #[cfg(any(test, feature = "history-qa"))]
    if stored.candidate.starts_with(history::FORMAT) {
        history::delivery::interrupt("prepared-request");
    }
    // A retry can only reuse the exact same pair of records.
    tx.execute(
        "INSERT INTO sync_execution(operation_id,digest,body) VALUES(?1,?2,?3)
        ON CONFLICT(operation_id) DO NOTHING",
        params![stored.operation_id, stored.digest, body],
    )
    .map_err(err)?;
    if tx.changes()==0 && !tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_execution WHERE operation_id=?1 AND digest=?2 AND body=?3)",
        params![stored.operation_id,stored.digest,body], |r|r.get::<_,bool>(0)).map_err(err)? {
        return Err(BROKEN.into());
    }
    Ok(())
}

impl Journal {
    fn load(db: &Connection, request: &UploadIntent<()>, expected: &str) -> Result<Self> {
        let body: Vec<u8> = db
            .query_row(
                "SELECT body FROM sync_execution WHERE operation_id=?1 AND digest=?2",
                params![request.operation_id, request.digest],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?
            .ok_or(BROKEN)?;
        #[cfg(feature = "test-support")]
        crate::test_support::sync_metrics::count("execution_read_bytes", body.len());
        if tag(request, &body)? != expected {
            return Err(BROKEN.into());
        }
        let journal: Self = serde_json::from_slice(&body).map_err(err)?;
        if prefix(db, request.local_revision)? != journal.prefix || parent(db)? != journal.parent {
            return Err(BROKEN.into());
        }
        Ok(journal)
    }

    fn restore(
        mut self,
        prior: &mut Binding,
        keep_parent: bool,
    ) -> Result<(Budget, FrozenExecution)> {
        // Gap recovery still needs the original checkpoint. Lost-change
        // notices can also need the name of a deleted record.
        let mut candidate = if keep_parent || self.execution.needs_before() {
            prior.base.clone()
        } else {
            std::mem::take(&mut prior.base)
        };
        let sort = self.patch.assignments.is_some();
        self.patch.apply(&mut candidate);
        if sort {
            candidate
                .assignments
                .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
        }
        crate::domain::validate(&candidate)?;
        crate::format::check_checkpoint(&candidate, 10)?;
        let mut writers = if keep_parent {
            prior.writers.confirmed.clone()
        } else {
            std::mem::take(&mut prior.writers.confirmed)
        };
        for key in self.removed {
            writers.remove(&key);
        }
        writers.extend(self.execution.writers);
        self.execution.writers = writers;
        Ok((candidate, self.execution))
    }
}

pub(super) type Stored = UploadIntent<Candidate>;
impl Stored {
    pub(super) fn materialize(
        self,
        db: &Connection,
        prior: Option<&mut Binding>,
        keep_parent: bool,
    ) -> Result<(UploadIntent, Option<FrozenExecution>)> {
        let (request, stored) = self.replace(());
        let (candidate, execution) = match stored {
            Candidate::Full(b) => (b, None),
            Candidate::History(expected) => {
                let (journal, proof) = history::History::load(db, &request, &expected, None)?;
                let (b, e) = journal.restore(proof.ok_or(BROKEN)?.0)?;
                (b, Some(e))
            }
            Candidate::Journal(expected) => {
                let journal = Journal::load(db, &request, &expected)?;
                let (b, e) = journal.restore(prior.ok_or(BROKEN)?, keep_parent)?;
                (b, Some(e))
            }
        };
        Ok((request.replace(candidate).0, execution))
    }
}

// Keep the SELECT active until both records and their parent have been
// checked, including on a separate read-only account delivery connection.
fn prepared<T>(
    db: &Connection,
    operation: Option<&str>,
    f: impl FnOnce(Stored) -> Result<T>,
) -> Result<Option<T>> {
    history::check_pair(db)?;
    let sql = format!("SELECT {},operation_id FROM sync_upload_v2 WHERE state='prepared' AND (?1 IS NULL OR operation_id=?1)", frozen::SOURCE);
    db.query_row(&sql, [operation], |row| {
        let id: String = row.get(2)?;
        Ok(
            frozen::read::<Stored>(db, "sync_upload_v2", row).and_then(|stored| {
                if stored.operation_id != id
                    || confirmed::active(db)? != matches!(stored.candidate, Candidate::History(_))
                {
                    return Err(BROKEN.into());
                }
                f(stored)
            }),
        )
    })
    .optional()
    .map_err(err)?
    .transpose()
}

pub(crate) fn request(
    db: &Connection,
    operation: Option<&str>,
) -> Result<Option<UploadIntent<()>>> {
    confirmed::snapshot(db, |db| {
        prepared(db, operation, |stored| {
            let (request, candidate) = stored.replace(());
            match candidate {
                Candidate::Journal(expected) => {
                    Journal::load(db, &request, &expected)?;
                }
                Candidate::History(expected) => {
                    history::History::load(db, &request, &expected, None)?;
                }
                Candidate::Full(_) => {}
            }
            Ok(request)
        })
    })
}

pub(super) fn full(db: &Connection) -> Result<Option<UploadIntent>> {
    confirmed::snapshot(db, |db| {
        prepared(db, None, |stored| {
            let mut base = if matches!(stored.candidate, Candidate::Journal(_)) {
                read_binding(db)?
            } else {
                None
            };
            Ok(stored.materialize(db, base.as_mut(), false)?.0)
        })
    })
}

/// Offline compatibility conversion for a planned rollback. Do not create
/// or migrate a database, touch the account sequence, or open the network.
/// A crash leaves either representation usable by the current reader.
pub fn expand_prepared_upload(path: &std::path::Path) -> Result<bool> {
    // The system temporary directory on macOS can be reached via /var.
    // Resolve directories only. SQLite must still refuse a symlink leaf.
    let file = path
        .file_name()
        .ok_or("Expected an existing budget database.")?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let path = dir.canonicalize().map_err(err)?.join(file);
    let mut db = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(err)?;
    register_writer(&db)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    crate::store::check_versions(&tx)?;
    let Some(stored) = prepared(&tx, None, Ok)? else {
        return Ok(false);
    };
    if matches!(stored.candidate, Candidate::Full(_)) {
        return Ok(false);
    }
    let mut parent = read_binding(&tx)?.ok_or(BROKEN)?;
    let (intent, execution) = stored.materialize(&tx, Some(&mut parent), false)?;
    let execution = execution.ok_or(BROKEN)?;
    if tx
        .execute(
            "UPDATE sync_execution SET body=?3 WHERE operation_id=?1 AND digest=?2",
            params![
                intent.operation_id,
                intent.digest,
                serde_json::to_vec(&execution).map_err(err)?
            ],
        )
        .map_err(err)?
        != 1
    {
        return Err(BROKEN.into());
    }
    // Only the local candidate changes shape. Use the legacy streaming
    // writer, then compare the whole intent before releasing the lock.
    if tx.execute("DELETE FROM sync_upload_v2 WHERE operation_id=?1 AND state='prepared' AND receipt IS NULL",
        [&intent.operation_id]).map_err(err)? != 1 {return Err(BROKEN.into());}
    super::write_intent(&tx, &intent)?;
    if !tx
        .query_row(
            &format!(
                "SELECT {} FROM sync_upload_v2 WHERE operation_id=?1 AND state='prepared'",
                frozen::SOURCE
            ),
            [&intent.operation_id],
            |row| Ok(frozen::matches(&tx, "sync_upload_v2", row, &intent)),
        )
        .map_err(err)??
    {
        return Err(BROKEN.into());
    }
    tx.commit().map_err(err)?;
    Ok(true)
}
