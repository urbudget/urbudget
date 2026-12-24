//! A binding consists of a legacy-readable checkpoint and a bounded suffix
//! of accepted register changes. Both are local to the financial database.
//! The financial rows, suffix and required catch-up version commit together.
//! Previous clients already understand catch-up. They re-read the verified
//! server suffix before publishing. Never let one author against stale owners.
use super::*;
use crate::{ordered_edits::effects::WriterChanges, patch::Patch};

const LIMIT: i64 = 31;
const BYTES: i64 = 8 * 1024 * 1024;
fn err(e: impl ToString) -> String {
    e.to_string()
}

pub(crate) fn distance(from: &str, to: &str) -> Result<Option<usize>> {
    let n = decimal(to)?.saturating_sub(decimal(from)?);
    Ok((1..=LIMIT as u64).contains(&n).then_some(n as usize))
}

pub(super) fn install(db: &Connection) -> Result<()> {
    db.execute_batch("
        CREATE TABLE IF NOT EXISTS sync_received(
          revision INTEGER PRIMARY KEY, parent TEXT NOT NULL, version TEXT NOT NULL,
          body BLOB NOT NULL);
        CREATE TRIGGER IF NOT EXISTS sync_before_old_edit BEFORE INSERT ON sync_authored
          WHEN EXISTS(SELECT 1 FROM sync_received)
          BEGIN SELECT RAISE(ABORT,'Sync this budget before editing it with this version of UrBudget.'); END;
    ").map_err(err)?;
    // A checkpoint replaces the entire suffix, including when a previous
    // binary catches up or a local copy loses its sync associations.
    for op in ["INSERT", "UPDATE", "DELETE"] {
        db.execute_batch(&format!(
            "CREATE TRIGGER IF NOT EXISTS sync_checkpoint_{op}
            AFTER {op} ON sync_binding_v2 WHEN EXISTS(SELECT 1 FROM sync_received)
            BEGIN DELETE FROM sync_received; DELETE FROM sync_catchup; END;"
        ))
        .map_err(err)?;
    }
    Ok(())
}

pub(crate) fn tip(db: &Connection) -> Result<Option<(String, i64)>> {
    if !has_table(db, "sync_received")? {
        return Ok(None);
    }
    // The header is also used by read-only scheduling. Check the sequence
    // using only the small metadata columns, without decoding any bodies.
    let mut q = db
        .prepare(
            "SELECT revision,parent,version,length(body),
                (SELECT through FROM sync_catchup WHERE id=1)
                FROM sync_received ORDER BY revision",
        )
        .map_err(err)?;
    let mut rows = q.query([]).map_err(err)?;
    let mut tip: Option<(String, i64)> = None;
    let mut required: Option<String> = None;
    let mut bytes = 0;
    let mut count = 0;
    while let Some(row) = rows.next().map_err(err)? {
        count += 1;
        let revision: i64 = row.get(0).map_err(err)?;
        let parent: String = row.get(1).map_err(err)?;
        let version: String = row.get(2).map_err(err)?;
        bytes += row.get::<_, i64>(3).map_err(err)?;
        required = row.get(4).map_err(err)?;
        if count == 1
            && !checkpoint_header(db)?
                .is_some_and(|(_, v, r)| v == parent && r.checked_add(1) == Some(revision))
        {
            return Err("Missing sync suffix parent.".into());
        }
        if count > LIMIT
            || bytes > BYTES
            || distance(&parent, &version)?.is_none()
            || tip
                .as_ref()
                .is_some_and(|(v, r)| *v != parent || r.checked_add(1) != Some(revision))
        {
            return Err("Broken sync suffix ancestry.".into());
        }
        tip = Some((version, revision));
    }
    if tip.as_ref().map(|t| &t.0) != required.as_ref() {
        return Err("Incomplete sync suffix. Preserve the local file for recovery.".into());
    }
    Ok(tip)
}

pub(crate) fn encode(
    db: &Connection,
    patch: &Patch,
    writers: &WriterChanges,
) -> Result<Option<Vec<u8>>> {
    let (count, bytes): (i64, i64) = db
        .query_row(
            "SELECT count(*),coalesce(sum(length(body)),0) FROM sync_received",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    if count >= LIMIT {
        return Ok(None);
    }
    let data = serde_json::to_vec(&(patch, writers)).map_err(err)?;
    Ok((data.len() as i64 <= BYTES - bytes).then_some(data))
}

pub(crate) fn append(
    tx: &rusqlite::Transaction<'_>,
    parent: &str,
    version: &str,
    revision: i64,
    body: &[u8],
) -> Result<()> {
    if distance(parent, version)?.is_none() {
        return Err("Non-contiguous sync suffix.".into());
    }
    tx.execute(
        "INSERT INTO sync_received(revision,parent,version,body) VALUES(?1,?2,?3,?4)",
        params![revision, parent, version, body],
    )
    .map_err(err)?;
    tx.execute(
        "INSERT OR REPLACE INTO sync_catchup(id,through) VALUES(1,?1)",
        [version],
    )
    .map_err(err)?;
    tx.execute("UPDATE sync_local_state SET dirty=0 WHERE id=1", [])
        .map_err(err)?;
    Ok(())
}

/// Full replay is for cold reads, checkpoints, local authoring and merges.
/// The caller keeps the checkpoint SELECT or transaction open throughout.
pub(super) fn replay(db: &Connection, mut binding: Binding) -> Result<Binding> {
    let Some((version, revision)) = tip(db)? else {
        return Ok(binding);
    };
    // Coalesce replacements by ID. Newly inserted rows keep their first
    // insertion order even if a subsequent page overwrites the same row.
    let mut changes = std::collections::HashMap::new();
    let mut evidence: Option<WriterChanges> = None;
    let mut query = db
        .prepare("SELECT revision,parent,version,body FROM sync_received ORDER BY revision")
        .map_err(err)?;
    let mut rows = query.query([]).map_err(err)?;
    while let Some(r) = rows.next().map_err(err)? {
        let next: i64 = r.get(0).map_err(err)?;
        let parent: String = r.get(1).map_err(err)?;
        let target: String = r.get(2).map_err(err)?;
        if binding.remote_version != parent
            || binding.acknowledged_local_revision.checked_add(1) != Some(next)
            || binding.writers.gap.is_some()
            || distance(&parent, &target)?.is_none()
        {
            return Err("Broken sync suffix ancestry.".into());
        }
        let data = r.get_ref(3).map_err(err)?.as_blob().map_err(err)?;
        let (mut patch, writers): (Patch, WriterChanges) =
            serde_json::from_slice(data).map_err(err)?;
        if let Some(delta) = patch.transactions.take() {
            if !delta.delete.is_empty() || delta.order.is_some() {
                return Err("Invalid register suffix.".into());
            }
            for row in delta.upsert {
                let pos = changes.len();
                let key = row.id.clone();
                let first = changes.get(&key).map_or(pos, |(i, _)| *i);
                changes.insert(key, (first, row));
            }
        }
        if !patch.is_empty() {
            return Err("Unexpected structural sync change.".into());
        }
        match &mut evidence {
            None => evidence = Some(writers),
            Some(previous) => previous.extend(writers)?,
        }
        binding.remote_version = target;
        binding.acknowledged_local_revision = next;
    }
    if binding.remote_version != version || binding.acknowledged_local_revision != revision {
        return Err("Incomplete sync suffix.".into());
    }
    for row in &mut binding.base.transactions {
        if let Some((_, updated)) = changes.remove(&row.id) {
            *row = updated;
        }
    }
    let mut appended: Vec<_> = changes.into_values().collect();
    appended.sort_unstable_by_key(|(i, _)| *i);
    binding
        .base
        .transactions
        .extend(appended.into_iter().map(|(_, row)| row));
    evidence
        .ok_or("Missing sync evidence.")?
        .apply(&mut binding.writers.confirmed);
    crate::domain::validate(&binding.base)?;
    crate::format::check_checkpoint(&binding.base, 10)?;
    Ok(binding)
}

pub(crate) fn compact(db: &Connection) -> Result<()> {
    if tip(db)?.is_some() {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("suffix_compaction");
        let b = read_binding(db)?.ok_or("Missing checkpoint for sync suffix.")?;
        write_binding(db, &b)?;
    }
    Ok(())
}
