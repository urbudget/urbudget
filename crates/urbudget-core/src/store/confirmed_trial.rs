//! Disposable files only. This is a reader/conversion experiment, never an
//! app command. It deliberately materializes the full parent on every read.
//! Only private, clean files and adjacent, already resolved memo pages.
use super::register::memo_only;
use super::*;
use crate::sync_storage::{self as sync, Binding};
use rusqlite::{functions::FunctionFlags, OpenFlags};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
type Check<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const STORAGE: u32 = 6;
const WRITER: u32 = 15;
const MAX_STEPS: usize = 31;
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Head {
    format: u32,
    previous_storage: u32,
    generation: String,
    checkpoint: String,
    steps: usize,
    bytes: usize,
    tip: String,
    version: String,
    revision: i64,
}

#[track_caller]
fn ensure(ok: bool) -> Check<()> {
    if ok {
        Ok(())
    } else {
        Err(format!(
            "Inconsistent or ineligible trial file at {}",
            std::panic::Location::caller()
        )
        .into())
    }
}

fn digest(data: &impl Serialize) -> Check<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(data)?)))
}

fn connect(path: &Path) -> Check<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(Duration::ZERO)?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.create_scalar_function(
        "urbudget_storage_protocol",
        0,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |_| Ok(WRITER),
    )?;
    Ok(db)
}

fn tables(c: &Connection) -> Check<Vec<String>> {
    let mut q=c.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT GLOB 'sqlite_*' ORDER BY name")?;
    let names = q
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    ensure(
        names
            .iter()
            .all(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')),
    )?;
    Ok(names)
}

enum Fence {
    Install,
    Check,
    Remove,
}
fn fences(c: &Connection, mode: Fence) -> Check<()> {
    // Include the financial tables and every side table, even empty ones.
    for table in tables(c)? {
        for verb in ["INSERT", "UPDATE", "DELETE"] {
            let name = format!("trial_guard_{table}_{verb}");
            let sql=format!("CREATE TRIGGER {name} BEFORE {verb} ON {table} WHEN urbudget_storage_protocol() IS NOT {WRITER} BEGIN SELECT RAISE(ABORT,'Unsupported trial writer'); END");
            match mode {
                Fence::Install => c.execute_batch(&sql)?,
                Fence::Check => ensure(
                    c.query_row(
                        "SELECT sql FROM sqlite_schema WHERE type='trigger' AND name=?1",
                        [name],
                        |r| r.get::<_, String>(0),
                    )? == sql,
                )?,
                Fence::Remove => c.execute_batch(&format!("DROP TRIGGER {name}"))?,
            }
        }
    }
    Ok(())
}

fn checkpoint(c: &Connection, previous_storage: u32, b: &Binding) -> Check<Head> {
    let generation = crate::budgets::new_id();
    let hash = digest(&(1, previous_storage, &generation, b))?;
    sync::write_binding(c, b)?;
    Ok(Head {
        format: 1,
        previous_storage,
        generation,
        checkpoint: hash.clone(),
        steps: 0,
        bytes: 0,
        tip: hash,
        version: b.remote_version.clone(),
        revision: b.acknowledged_local_revision,
    })
}

fn save_head(c: &Connection, h: &Head) -> Check<()> {
    let text = serde_json::to_string(h)?;
    ensure(c.execute("INSERT INTO sync_confirmed_head VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",[text])?==1)
}

fn apply(b: &mut Binding, page: Value) -> Check<()> {
    let (next, writers) = Store::install_page(b.base.clone(), page, b.writers.confirmed.clone())?;
    // A page in this experiment must preserve order, lifetime and every
    // non-memo field. Full replay checks shape, ownership and ledger limits.
    ensure(memo_only(b.base.clone(), &next))?;
    b.base = next;
    b.writers.confirmed = writers;
    b.remote_version = sync::decimal(&b.remote_version)?
        .checked_add(1)
        .ok_or("version overflow")?
        .to_string();
    b.acknowledged_local_revision = b
        .acknowledged_local_revision
        .checked_add(1)
        .ok_or("revision overflow")?;
    Ok(())
}

fn read(c: &Connection) -> Check<(Binding, Option<Head>)> {
    let (protocol, schema) = versions(c)?;
    format::check_schema(schema)?;
    let converted = protocol == STORAGE;
    let flags: (bool, i64) = c.query_row(
        "SELECT NOT dirty AND NOT blocked AND NOT retired,
         (SELECT revision FROM metadata WHERE id=1) FROM sync_local_state WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    ensure(flags.0 && sync::action_writer_installed(c)?)?;
    for table in [
        "sync_notices_v2",
        "sync_authored",
        "sync_execution",
        "sync_upload_v2",
        "editor_checkpoints",
        "own_record",
        "resource_access",
        "sync_base",
    ] {
        ensure(
            !c.query_row(&format!("SELECT EXISTS(SELECT 1 FROM {table})"), [], |r| {
                r.get::<_, bool>(0)
            })?,
        )?;
    }
    let suffix = sync::suffix::tip(c)?;
    let gap: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM sync_catchup)", [], |r| {
        r.get(0)
    })?;
    ensure(gap == suffix.is_some() && (!converted || !gap))?;
    for name in ["sync_confirmed_head", "sync_confirmed_step"] {
        ensure(sync::has_table(c, name)? == converted)?;
    }
    let mut b = sync::read_binding(c)?.ok_or("unbound")?;
    ensure(schema == b.base.schema_version)?;
    if let Some((version, revision)) = suffix {
        ensure(b.remote_version == version && b.acknowledged_local_revision == revision)?;
    }
    sync::valid_identity(&b.identity)?;
    ensure(
        sync::decimal(&b.remote_version)? > 0
            && b.writers.gap.is_none()
            && b.acknowledged_local_revision >= 0,
    )?;
    crate::format::check_checkpoint(&b.base, 10)?;
    validate(&b.base)?;
    let head = if converted {
        fences(c, Fence::Check)?;
        let raw: String =
            c.query_row("SELECT data FROM sync_confirmed_head WHERE id=1", [], |r| {
                r.get(0)
            })?;
        let h: Head = serde_json::from_str(&raw)?;
        ensure(
            h.format == 1
                && !h.generation.is_empty()
                && h.steps <= MAX_STEPS
                && h.bytes <= MAX_BYTES,
        )?;
        ensure(
            h.previous_storage >= format::storage_protocol_for(schema)
                && h.previous_storage <= format::MAX_STORAGE_PROTOCOL,
        )?;
        let mut hash = digest(&(1, h.previous_storage, &h.generation, &b))?;
        ensure(hash == h.checkpoint)?;
        let (count, bytes): (u32, u32) = c.query_row(
            "SELECT count(*),coalesce(sum(length(body)),0) FROM sync_confirmed_step",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure((count as usize, bytes as usize) == (h.steps, h.bytes))?;
        let mut q = c.prepare(
            "SELECT seq,generation,parent,body,checksum FROM sync_confirmed_step ORDER BY seq",
        )?;
        let mut rows = q.query([])?;
        for seq in 1..=h.steps {
            let row = rows.next()?.ok_or("missing step")?;
            let body = row.get_ref(3)?.as_blob()?;
            ensure(
                row.get::<_, u32>(0)? as usize == seq
                    && row.get::<_, String>(1)? == h.generation
                    && row.get::<_, String>(2)? == hash,
            )?;
            hash = step_hash(&hash, seq, body)?;
            ensure(row.get::<_, String>(4)? == hash)?;
            apply(&mut b, serde_json::from_slice(body)?)?;
        }
        ensure(
            h.tip == hash
                && h.revision == b.acknowledged_local_revision
                && h.version == b.remote_version,
        )?;
        Some(h)
    } else {
        check_versions(c)?;
        ensure(
            c.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name GLOB 'trial_guard_*'",
                [],
                |r| r.get::<_, i64>(0),
            )? == 0,
        )?;
        None
    };
    let mut saved = read_rows(c, schema)?;
    for name in HEAVY_EXTRAS {
        saved.extra.remove(*name);
    }
    ensure(saved == b.base && flags.1 == b.acknowledged_local_revision)?;
    Ok((b, head))
}

fn step_hash(parent: &str, seq: usize, body: &[u8]) -> Check<String> {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&(parent, seq))?);
    hash.update(body);
    Ok(format!("{:x}", hash.finalize()))
}

fn snapshot(path: &Path) -> Check<(Binding, Option<Head>)> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = c.unchecked_transaction()?;
    read(&tx)
}

// The tests own their temporary library. These external preconditions are
// supplied by the fixture. An app converter would have to hold the library
// operation guard and read the real catalog and delivery state here.
#[derive(Default)]
struct Library {
    hold: bool,
    job: bool,
    pending: bool,
}
fn convert(path: &Path, up: bool, library: &Library, cut: impl Fn(&str)) -> Check<()> {
    ensure(!library.hold && !library.job && !library.pending)?;
    let mut c = connect(path)?;
    let backup = tempfile::tempdir_in(path.parent().ok_or("No fixture directory")?)?;
    let copy = backup.path().join("before.db");
    // Compare on the very same connection. A second writer might even
    // change a row and change it back between the backup and our lock.
    let stamp =
        |db: &Connection| db.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0));
    let before = stamp(&c)?;
    c.backup("main", &copy, None)?;
    let (prior, original) = snapshot(&copy)?;
    ensure(original.is_none() == up)?;
    cut("backup");
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure(!path.with_file_name("recovery.json").try_exists()?)?;
    ensure(stamp(&tx)? == before)?;
    let (b, head) = read(&tx)?;
    ensure(prior == b && head == original)?;
    if up {
        let storage = check_versions(&tx)?.0;
        // A real gap never reaches this line. A verified old suffix is
        // materialized and cleared by the existing checkpoint trigger.
        tx.execute_batch("CREATE TABLE sync_confirmed_head(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL);
            CREATE TABLE sync_confirmed_step(seq INTEGER PRIMARY KEY,generation TEXT NOT NULL,parent TEXT NOT NULL,
            body BLOB NOT NULL,checksum TEXT NOT NULL);")?;
        cut("schema");
        let h = checkpoint(&tx, storage, &b)?;
        cut("checkpoint");
        save_head(&tx, &h)?;
        fences(&tx, Fence::Install)?;
        tx.pragma_update(None, "user_version", STORAGE)?;
    } else {
        let h = head.ok_or("Missing trial format")?;
        sync::write_binding(&tx, &b)?;
        cut("checkpoint");
        fences(&tx, Fence::Remove)?;
        tx.execute_batch("DROP TABLE sync_confirmed_step; DROP TABLE sync_confirmed_head;")?;
        cut("schema");
        tx.pragma_update(None, "user_version", h.previous_storage)?;
    }
    cut("fences");
    let (after, h) = read(&tx)?;
    ensure(after == b && h.is_some() == up)?;
    tx.commit()?;
    cut("committed");
    Ok(())
}

// Synthetic confirmed incoming save. A local receipt is *not* an incoming
// save and must never increment the financial revision like this.
fn receive(path: &Path, body: &[u8], cut: impl Fn(&str)) -> Check<()> {
    ensure(body.len() <= MAX_BYTES)?;
    ensure(!path.with_file_name("recovery.json").try_exists()?)?;
    receive_on(&mut connect(path)?, body, cut)
}

fn receive_on(c: &mut Connection, body: &[u8], cut: impl Fn(&str)) -> Check<()> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (mut b, h) = read(&tx)?;
    let mut h = h.ok_or("Not converted")?;
    let before = b.base.clone();
    apply(&mut b, serde_json::from_slice(body)?)?;
    let patch = crate::patch::Patch::diff(&before, &b.base);
    if patch.is_empty() {
        tx.execute("UPDATE metadata SET revision=revision+1 WHERE id=1", [])?;
    } else {
        write_changes(&tx, &before, &b.base, &patch, "")?;
    }
    ensure(tx.execute("UPDATE sync_local_state SET dirty=0 WHERE id=1", [])? == 1)?;
    cut("rows");
    if h.steps == MAX_STEPS || h.bytes + body.len() > MAX_BYTES {
        h = checkpoint(&tx, h.previous_storage, &b)?;
        cut("checkpoint");
        tx.execute("DELETE FROM sync_confirmed_step", [])?;
    } else {
        h.steps += 1;
        h.bytes += body.len();
        let hash = step_hash(&h.tip, h.steps, body)?;
        tx.execute(
            "INSERT INTO sync_confirmed_step VALUES(?1,?2,?3,?4,?5)",
            params![h.steps as i64, h.generation, h.tip, body, hash],
        )?;
        h.tip = hash;
        h.version.clone_from(&b.remote_version);
        h.revision = b.acknowledged_local_revision;
    }
    cut("history");
    save_head(&tx, &h)?;
    cut("head");
    ensure(read(&tx)?.0 == b)?;
    tx.commit()?;
    cut("committed");
    Ok(())
}

mod cases;
