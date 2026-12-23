//! Confirmed ancestry. Format 6 is readable, but no application opens it
//! for writing. A cold reader validates the complete chain in one snapshot.
//! Only a verified register window may carry a proof across transactions.
use super::*;
use crate::{
    domain::Transaction,
    ordered_edits::effects::WriterChanges,
    patch::{Collection, Patch},
};
use sha2::{Digest, Sha256};

mod guards;
#[cfg(any(test, feature = "history-qa"))]
pub(crate) mod writer;

pub(crate) const STORAGE: u32 = 6;
pub(crate) const WRITER: u32 = 15;
pub(crate) const MAX_STEPS: usize = 31;
pub(crate) const MAX_BYTES: usize = 8 * 1024 * 1024;
const FORMAT: u32 = 1;
const INVALID: &str = "Inconsistent confirmed sync history. Preserve the budget for recovery.";

fn err(e: impl ToString) -> String {
    e.to_string()
}
fn ensure(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(INVALID.into())
    }
}

pub(crate) fn snapshot<T>(
    db: &Connection,
    read: impl FnOnce(&Connection) -> Result<T>,
) -> Result<T> {
    if db.is_autocommit() {
        let tx = db.unchecked_transaction().map_err(err)?;
        read(&tx)
    } else {
        read(db)
    }
}

// A missing or mismatched version is never permission to interpret a
// checkpoint as the current ledger, including after a partial restore.
pub(crate) fn present(db: &Connection) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name GLOB 'sync_confirmed_*')",
        [],
        |r| r.get(0),
    )
    .map_err(err)
}
pub(crate) fn active(db: &Connection) -> Result<bool> {
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(err)?;
    if version == STORAGE {
        if !present(db)? {
            return Err(crate::format::update_required());
        }
        Ok(true)
    } else {
        crate::format::check_storage(version)?;
        ensure(!present(db)?)?;
        Ok(false)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Head {
    format: u32,
    pub(crate) previous_storage: u32,
    pub(crate) generation: String,
    pub(crate) identity: RemoteIdentity,
    checkpoint: String,
    pub(crate) steps: usize,
    pub(crate) bytes: usize,
    pub(crate) pages: usize,
    tip: String,
    pub(crate) version: String,
    pub(crate) revision: i64,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub(crate) enum Source {
    Receive,
    Local,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    format: u32,
    source: Source,
    parent: String,
    version: String,
    before: i64,
    revision: i64,
    rows: Vec<Transaction>,
    writers: WriterChanges,
}

impl Step {
    fn validate(&self, version: &str, revision: i64) -> Result<usize> {
        ensure(
            self.format == FORMAT
                && self.parent == version
                && self.before == revision
                && revision >= 0,
        )?;
        let pages = suffix::distance(version, &self.version)?.ok_or(INVALID)?;
        match self.source {
            Source::Receive => ensure(revision.checked_add(1) == Some(self.revision))?,
            Source::Local => ensure(pages == 1 && self.revision > revision)?,
        }
        let mut ids = std::collections::HashSet::new();
        ensure(self.rows.iter().all(|r| ids.insert(&r.id)))?;
        self.writers.check_history()?;
        Ok(pages)
    }

    fn apply(self, binding: &mut Binding) -> Result<()> {
        // Apply in commit order. A later replacement of an insertion must
        // not move it behind rows appended by intervening steps.
        Patch {
            transactions: Some(Collection {
                upsert: self.rows,
                delete: vec![],
                order: None,
            }),
            ..Default::default()
        }
        .apply(&mut binding.base);
        self.writers.apply(&mut binding.writers.confirmed);
        binding.remote_version = self.version;
        binding.acknowledged_local_revision = self.revision;
        validate(binding)
    }
}

fn validate(b: &Binding) -> Result<()> {
    crate::domain::validate(&b.base)?;
    crate::format::check_checkpoint(&b.base, 10)?;
    ensure(crate::format::required(&b.base).schema <= b.base.schema_version)
}

fn checkpoint_hash(generation: &str, previous: u32, b: &Binding) -> Result<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(
        &mut hash,
        &("confirmed-checkpoint", FORMAT, generation, previous, b),
    )
    .map_err(err)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn step_hash(generation: &str, parent: &str, seq: usize, body: &[u8]) -> Result<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(
        &mut hash,
        &("confirmed-step", FORMAT, generation, parent, seq),
    )
    .map_err(err)?;
    hash.update(body);
    Ok(format!("{:x}", hash.finalize()))
}

pub(crate) fn head(c: &Connection) -> Result<Head> {
    let raw: String = c
        .query_row(
            "SELECT data FROM sync_confirmed_head WHERE id=1 AND octet_length(data)<=65536",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let h: Head = serde_json::from_str(&raw).map_err(err)?;
    if h.format != FORMAT {
        return Err(crate::format::update_required());
    }
    ensure(
        !h.generation.is_empty()
            && h.steps <= h.pages
            && h.pages <= MAX_STEPS
            && h.bytes <= MAX_BYTES
            && h.previous_storage >= crate::format::DEFAULT_STORAGE_PROTOCOL
            && h.previous_storage <= crate::format::MAX_STORAGE_PROTOCOL,
    )?;
    valid_identity(&h.identity)?;
    decimal(&h.version)?;
    Ok(h)
}

// The proof never crosses a Store boundary. The register cursor also binds
// the open store, financial token, access, schema, personal stamp and usage.
#[derive(Clone, PartialEq)]
pub(crate) struct Proof {
    pub(crate) head: Head,
    data: i64,
    schema: i64,
    writes: u64,
}
impl Proof {
    pub(crate) fn capture(c: &Connection, head: Head) -> Result<Self> {
        Ok(Self {
            head,
            data: c
                .pragma_query_value(None, "data_version", |r| r.get(0))
                .map_err(err)?,
            schema: c
                .pragma_query_value(None, "schema_version", |r| r.get(0))
                .map_err(err)?,
            writes: c.total_changes(),
        })
    }
    pub(crate) fn current(&self, c: &Connection) -> Result<bool> {
        ensure(!c.is_autocommit())?;
        Ok(active(c)? && *self == Self::capture(c, head(c)?)?)
    }
}

pub(crate) fn read(c: &Connection) -> Result<(Binding, Proof)> {
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("confirmed_cold_read", 1);
    ensure(!c.is_autocommit() && active(c)?)?;
    let (_, schema) = crate::store::versions(c)?;
    crate::format::check_schema(schema)?;
    guards::verify(c)?;
    let h = head(c)?;
    let mut b: Binding = c
        .query_row(
            &format!(
                "SELECT {} FROM sync_confirmed_checkpoint WHERE id=1",
                frozen::SOURCE
            ),
            [],
            |row| Ok(frozen::read(c, "sync_confirmed_checkpoint", row)),
        )
        .map_err(err)??;
    let saved: i64 = c
        .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
        .map_err(err)?;
    ensure(
        b.base.schema_version <= schema
            && h.revision <= saved
            && b.acknowledged_local_revision >= 0,
    )?;
    valid_identity(&b.identity)?;
    decimal(&b.remote_version)?;
    validate(&b)?;
    ensure(
        b.identity == h.identity
            && h.previous_storage >= crate::format::storage_protocol_for(b.base.schema_version),
    )?;
    let mut hash = checkpoint_hash(&h.generation, h.previous_storage, &b)?;
    ensure(hash == h.checkpoint)?;
    let (count, size): (i64, i64) = c
        .query_row(
            "SELECT count(*),coalesce(sum(octet_length(body)),0) FROM sync_confirmed_step",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    ensure(
        count == h.steps as i64
            && size == h.bytes as i64
            && (count == 0 || b.writers.gap.is_none()),
    )?;
    let mut q = c
        .prepare("SELECT seq,generation,parent,body,checksum FROM sync_confirmed_step ORDER BY seq")
        .map_err(err)?;
    let mut rows = q.query([]).map_err(err)?;
    let mut pages = 0;
    for seq in 1..=h.steps {
        let row = rows.next().map_err(err)?.ok_or(INVALID)?;
        ensure(
            row.get::<_, i64>(0).map_err(err)? == seq as i64
                && row.get::<_, String>(1).map_err(err)? == h.generation
                && row.get::<_, String>(2).map_err(err)? == hash,
        )?;
        let body = row.get_ref(3).map_err(err)?.as_blob().map_err(err)?;
        hash = step_hash(&h.generation, &hash, seq, body)?;
        ensure(row.get::<_, String>(4).map_err(err)? == hash)?;
        let step: Step = serde_json::from_slice(body).map_err(err)?;
        pages += step.validate(&b.remote_version, b.acknowledged_local_revision)?;
        ensure(pages <= MAX_STEPS)?;
        step.apply(&mut b)?;
    }
    ensure(
        h.pages == pages
            && h.tip == hash
            && h.version == b.remote_version
            && h.revision == b.acknowledged_local_revision,
    )?;
    if let Some(required) = gap(c)? {
        ensure(b.writers.gap.is_some() && decimal(&required)? > decimal(&b.remote_version)?)?;
    } else {
        ensure(b.writers.gap.is_none())?;
    }
    Ok((b, Proof::capture(c, h)?))
}

// On legacy files a catch-up row can be a compatibility marker. In
// format 6 it is exclusively a real outstanding catch-up obligation.
pub(crate) fn gap(c: &Connection) -> Result<Option<String>> {
    c.query_row("SELECT through FROM sync_catchup WHERE id=1", [], |r| {
        r.get(0)
    })
    .optional()
    .map_err(err)
}
pub(crate) fn has_gap(c: &Connection) -> Result<bool> {
    snapshot(c, |db| {
        let real = active(db)? || suffix::tip(db)?.is_none();
        Ok(real && gap(db)?.is_some())
    })
}
pub(crate) fn clear_gap(c: &Connection) -> Result<()> {
    c.execute("DELETE FROM sync_catchup WHERE id=1", [])
        .map_err(err)?;
    Ok(())
}
pub(crate) fn require_through(c: &Connection, target: &str) -> Result<()> {
    decimal(target)?;
    c.execute(
        "INSERT OR REPLACE INTO sync_catchup(id,through) VALUES(1,?1)",
        [target],
    )
    .map_err(err)?;
    Ok(())
}

pub(crate) fn can_prepare(c: &Connection) -> Result<bool> {
    // The version-one delivery journal pins an exact legacy checkpoint.
    // No format-six file can start a preparation on that journal.
    Ok(!active(c)? && gap(c)?.is_none())
}

pub(crate) fn enrolled(c: &Connection) -> Result<bool> {
    snapshot(c, |db| {
        if active(db)? {
            return Ok(true);
        }
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_binding_v2) OR EXISTS(SELECT 1 FROM sync_base)
             OR EXISTS(SELECT 1 FROM sync_upload_v2 WHERE state='prepared')",
            [],
            |r| r.get(0),
        )
        .map_err(err)
    })
}
pub(crate) fn before_local_edit(c: &Connection) -> Result<()> {
    if active(c)? {
        #[cfg(any(test, feature = "history-qa"))]
        if writer::authorized(c)? {
            read(c)?;
            return Ok(());
        }
        return Err(crate::format::update_required());
    }
    suffix::compact(c)
}
