//! Writes for disposable core tests and newly downloaded QA fixtures only.
use super::*;
use rusqlite::Transaction;

#[cfg(test)]
pub(crate) use super::guards::tables;

pub(crate) fn authorized(c: &Connection) -> Result<bool> {
    c.query_row("SELECT urbudget_storage_protocol()", [], |r| {
        r.get::<_, u32>(0)
    })
    .map(|n| n == WRITER)
    .map_err(err)
}
fn writable(c: &Connection) -> Result<()> {
    writable_for(c, None)
}

// Only the transaction applying a verified outcome can move its own
// parent. Every other preparation, terminal or orphan still fences writes.
fn writable_for(c: &Connection, operation: Option<&str>) -> Result<()> {
    ensure(!c.is_autocommit() && authorized(c)?)?;
    let pinned: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_execution)
         OR EXISTS(SELECT 1 FROM sync_upload_v2 WHERE operation_id IS NOT ?1
                   OR state!='terminal' OR receipt IS NULL)
         OR (?1 IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_upload_v2 WHERE operation_id=?1))",
            [operation],
            |r| r.get(0),
        )
        .map_err(err)?;
    ensure(!pinned)
}

fn save_head(db: &Connection, h: &Head) -> Result<()> {
    let data = serde_json::to_string(h).map_err(err)?;
    let changed = db.execute(
        "INSERT INTO sync_confirmed_head VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
        [data],
    ).map_err(err)?;
    ensure(changed == 1)
}

fn install(c: &Transaction<'_>, previous: u32, b: &Binding, cut: &impl Fn(&str)) -> Result<Head> {
    validate(b)?;
    valid_identity(&b.identity)?;
    decimal(&b.remote_version)?;
    let generation = crate::budgets::new_id();
    let hash = checkpoint_hash(&generation, previous, b)?;
    super::super::write_checkpoint(
        c,
        b,
        b.acknowledged_local_revision,
        "sync_confirmed_checkpoint",
    )?;
    cut("checkpoint");
    c.execute("DELETE FROM sync_confirmed_step", [])
        .map_err(err)?;
    cut("history");
    let h = Head {
        format: FORMAT,
        previous_storage: previous,
        generation,
        identity: b.identity.clone(),
        checkpoint: hash.clone(),
        steps: 0,
        bytes: 0,
        pages: 0,
        tip: hash,
        version: b.remote_version.clone(),
        revision: b.acknowledged_local_revision,
    };
    save_head(c, &h)?;
    Ok(h)
}

#[cfg(test)]
pub(crate) fn upgrade(
    c: &Transaction<'_>,
    previous: u32,
    b: &Binding,
    cut: &impl Fn(&str),
) -> Result<()> {
    initialize(c, previous, b, cut)
}

#[cfg(feature = "history-qa")]
pub(crate) fn first_download(c: &Transaction<'_>, b: &Binding) -> Result<()> {
    // Only a connection created exclusively for a new download gets this
    // writer before a head exists. An existing binding can never enter here.
    ensure(
        b.acknowledged_local_revision == 1
            && c.query_row(
                "SELECT revision=1 AND NOT EXISTS(SELECT 1 FROM sync_binding_v2)
         AND NOT EXISTS(SELECT 1 FROM sync_base) AND NOT EXISTS(SELECT 1 FROM sync_authored)
         FROM metadata WHERE id=1",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?,
    )?;
    initialize(c, crate::store::check_versions(c)?.0, b, &|_| {})
}

fn initialize(c: &Transaction<'_>, previous: u32, b: &Binding, cut: &impl Fn(&str)) -> Result<()> {
    writable(c)?;
    // Rename the one existing table. Legacy SQL prepared before conversion
    // must fail at reprepare, not decode a stale parent on a warm handle.
    c.execute_batch("ALTER TABLE sync_binding_v2 RENAME TO sync_confirmed_checkpoint;
        CREATE TABLE sync_confirmed_head(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL CHECK(json_valid(data)));
        CREATE TABLE sync_confirmed_step(generation TEXT NOT NULL,seq INTEGER NOT NULL CHECK(seq>0),parent TEXT NOT NULL,
            body BLOB NOT NULL,checksum TEXT NOT NULL,PRIMARY KEY(generation,seq)) WITHOUT ROWID;").map_err(err)?;
    cut("schema");
    install(c, previous, b, cut)?;
    // Legacy checkpoint triggers have now cleared any verified suffix.
    ensure(gap(c)?.is_none())?;
    guards::change(c, true)?;
    c.pragma_update(None, "user_version", STORAGE).map_err(err)
}

#[cfg(test)]
pub(crate) fn downgrade(
    c: &Transaction<'_>,
    h: &Head,
    b: &Binding,
    cut: &impl Fn(&str),
) -> Result<()> {
    writable(c)?;
    ensure(head(c)? == *h && gap(c)?.is_none())?;
    guards::change(c, false)?;
    super::super::write_checkpoint(
        c,
        b,
        b.acknowledged_local_revision,
        "sync_confirmed_checkpoint",
    )?;
    cut("checkpoint");
    c.execute_batch(
        "DROP TABLE sync_confirmed_step; DROP TABLE sync_confirmed_head;
        ALTER TABLE sync_confirmed_checkpoint RENAME TO sync_binding_v2;",
    )
    .map_err(err)?;
    cut("schema");
    c.pragma_update(None, "user_version", h.previous_storage)
        .map_err(err)
}

// An in-memory plan is valid only inside its immediate transaction. No
// unverified network value is accepted by this storage layer.
pub(crate) struct Plan {
    head: Head,
    step: Step,
    body: Vec<u8>,
    pages: usize,
    operation: Option<String>,
}

pub(crate) fn prepare(
    tx: &Transaction<'_>,
    proof: &Proof,
    source: Source,
    version: &str,
    revision: i64,
    patch: &Patch,
    writers: &WriterChanges,
) -> Result<Plan> {
    prepare_for(tx, proof, source, version, revision, patch, writers, None)
}

pub(crate) fn prepare_for(
    tx: &Transaction<'_>,
    proof: &Proof,
    source: Source,
    version: &str,
    revision: i64,
    patch: &Patch,
    writers: &WriterChanges,
    operation: Option<&str>,
) -> Result<Plan> {
    writable_for(tx, operation)?;
    ensure(operation.is_none() || source == Source::Local)?;
    ensure(proof.current(tx)? && gap(tx)?.is_none())?;
    let h = &proof.head;
    let mut patch = patch.clone();
    let rows = if let Some(rows) = patch.transactions.take() {
        ensure(rows.delete.is_empty() && rows.order.is_none())?;
        rows.upsert
    } else {
        Vec::new()
    };
    ensure(patch.is_empty())?;
    let step = Step {
        format: FORMAT,
        source,
        parent: h.version.clone(),
        before: h.revision,
        version: version.into(),
        revision,
        rows,
        writers: writers.clone(),
    };
    let pages = step.validate(&h.version, h.revision)?;
    let body = serde_json::to_vec(&step).map_err(err)?;
    Ok(Plan {
        operation: operation.map(str::to_owned),
        head: h.clone(),
        step,
        body,
        pages,
    })
}

// Financial writes set dirty via SQLite triggers. Clear it in the
// same transaction only for a verified, completely applied revision.
fn mark_received(tx: &Transaction<'_>, revision: i64) -> Result<()> {
    ensure(tx.execute(
        "UPDATE sync_local_state SET dirty=0 WHERE id=1 AND blocked=0 AND retired=0
         AND (SELECT revision FROM metadata WHERE id=1)=?1 AND NOT EXISTS(SELECT 1 FROM sync_authored)",
        [revision]).map_err(err)? == 1)
}

impl Plan {
    pub(crate) fn fits(&self) -> bool {
        self.head.pages + self.pages <= MAX_STEPS
            && self.head.steps < MAX_STEPS
            && self.body.len() <= MAX_BYTES - self.head.bytes
    }

    // Used by the byte-limit and disk-full fixtures. Whitespace is part of
    // the exact stored bytes and the checksum, never the decoded change.
    #[cfg(test)]
    pub(crate) fn pad(&mut self, len: usize) {
        assert!(self.body.len() <= len);
        self.body.resize(len, b' ');
    }

    pub(crate) fn commit(self, tx: &Transaction<'_>, cut: &impl Fn(&str)) -> Result<Proof> {
        writable_for(tx, self.operation.as_deref())?;
        let fits = self.fits();
        let Self {
            operation,
            head: mut h,
            step,
            body,
            pages,
        } = self;
        ensure(head(tx)? == h && gap(tx)?.is_none())?;
        let saved: i64 = tx
            .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
            .map_err(err)?;
        ensure(match step.source {
            Source::Receive => saved == step.revision,
            Source::Local => saved >= step.revision,
        })?;
        if !fits {
            let (mut b, p) = read(tx)?;
            let source = step.source;
            step.apply(&mut b)?;
            return replace_from(tx, &p, source, &b, None, operation.as_deref(), cut);
        }
        if step.source == Source::Receive {
            mark_received(tx, step.revision)?;
        }
        h.steps += 1;
        h.bytes += body.len();
        h.pages += pages;
        let hash = step_hash(&h.generation, &h.tip, h.steps, &body)?;
        tx.execute("INSERT INTO sync_confirmed_step(generation,seq,parent,body,checksum) VALUES(?1,?2,?3,?4,?5)",
            params![h.generation,h.steps as i64,h.tip,body,hash]).map_err(err)?;
        cut("history");
        h.tip = hash;
        h.version = step.version;
        h.revision = step.revision;
        save_head(tx, &h)?;
        cut("head");
        Proof::capture(tx, h)
    }
}

// Replacement is the only way to change accepted rows. A real gap may be
// closed only after reading through the target or retained with its evidence.
pub(crate) fn replace(
    tx: &Transaction<'_>,
    proof: &Proof,
    b: &Binding,
    through: Option<&str>,
    cut: &impl Fn(&str),
) -> Result<Proof> {
    replace_from(tx, proof, Source::Receive, b, through, None, cut)
}

pub(crate) fn replace_from(
    tx: &Transaction<'_>,
    proof: &Proof,
    source: Source,
    b: &Binding,
    through: Option<&str>,
    operation: Option<&str>,
    cut: &impl Fn(&str),
) -> Result<Proof> {
    writable_for(tx, operation)?;
    ensure(operation.is_none() || source == Source::Local)?;
    ensure(
        proof.current(tx)?
            && proof.head.identity == b.identity
            && proof.head.revision <= b.acknowledged_local_revision
            && decimal(&b.remote_version)? >= decimal(&proof.head.version)?,
    )?;
    let saved: i64 = tx
        .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
        .map_err(err)?;
    ensure(saved >= b.acknowledged_local_revision)?;
    if saved == b.acknowledged_local_revision {
        let (_, schema) = crate::store::versions(tx)?;
        ensure(crate::store::confirmed_projection(tx, schema)? == b.base)?;
    }
    let current = decimal(&b.remote_version)?;
    let target = through.map(decimal).transpose()?;
    if let Some(required) = gap(tx)? {
        ensure(target.unwrap_or(current) >= decimal(&required)?)?;
    }
    ensure(target.is_some() == b.writers.gap.is_some() && target.is_none_or(|v| v > current))?;
    ensure(
        tx.execute("DELETE FROM sync_confirmed_head WHERE id=1", [])
            .map_err(err)?
            == 1,
    )?;
    let previous = proof
        .head
        .previous_storage
        .max(crate::format::storage_protocol_for(b.base.schema_version));
    install(tx, previous, b, cut)?;
    match through {
        Some(t) => require_through(tx, t)?,
        None => clear_gap(tx)?,
    }
    // A local confirmation still has an authored prefix. Its caller
    // retires that prefix and checks for later edits in this transaction.
    if source == Source::Receive && saved == b.acknowledged_local_revision {
        mark_received(tx, saved)?;
    }
    cut("head");
    let (verified, p) = read(tx)?;
    ensure(verified == *b)?;
    Ok(p)
}
