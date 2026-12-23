//! Only this test module can issue writer 15. Exercise the real reader
//! and register window on disposable SQLite files, never installed ones.
use super::register::memo_only;
use super::*;
use crate::sync_storage::confirmed::{
    self,
    writer::{self, tables},
    Head, Source, MAX_BYTES, MAX_STEPS, STORAGE, WRITER,
};
use crate::sync_storage::{self as sync, Binding};
use rusqlite::{functions::FunctionFlags, OpenFlags};
use serde_json::json;
type Check<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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
    let (parent, proof) = sync::read_parent(c)?;
    let b = parent.ok_or("unbound")?;
    ensure(proof.is_some() == converted && !confirmed::has_gap(c)?)?;
    if !converted {
        check_versions(c)?;
    }
    sync::valid_identity(&b.identity)?;
    ensure(
        schema == b.base.schema_version
            && sync::decimal(&b.remote_version)? > 0
            && b.writers.gap.is_none()
            && b.acknowledged_local_revision >= 0,
    )?;
    crate::format::check_checkpoint(&b.base, 10)?;
    validate(&b.base)?;
    let head = proof.map(|p| p.head);
    let saved = confirmed_projection(c, schema)?;
    ensure(saved == b.base && flags.1 == b.acknowledged_local_revision)?;
    Ok((b, head))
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
        writer::upgrade(&tx, check_versions(&tx)?.0, &b, &cut)?;
    } else {
        writer::downgrade(&tx, &head.ok_or("Missing history")?, &b, &cut)?;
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
    let (mut b, proof) = confirmed::read(&tx)?;
    let before = b.base.clone();
    let page: Value = serde_json::from_slice(body)?;
    let result = crate::ordered_edits::effects::RegisterPage::parse(
        vec![page.clone()],
        before.schema_version,
    )?
    .ok_or("Expected a register change")?
    .apply(
        &before,
        before
            .transactions
            .iter()
            .filter(|t| t.id == "tx")
            .cloned()
            .collect(),
        crate::ordered_edits::effects::verified_usage(&before)?,
        None,
    )?
    .ok_or("Unsupported page")?;
    apply(&mut b, page)?;
    let patch = crate::patch::Patch::diff(&before, &b.base);
    let mut plan = writer::prepare(
        &tx,
        &proof,
        Source::Receive,
        &b.remote_version,
        b.acknowledged_local_revision,
        &patch,
        &result.writers,
    )?;
    if body.len() == MAX_BYTES {
        plan.pad(MAX_BYTES);
    }
    if patch.is_empty() {
        tx.execute("UPDATE metadata SET revision=revision+1 WHERE id=1", [])?;
    } else {
        write_changes(&tx, &before, &b.base, &patch, "")?;
    }
    cut("rows");
    plan.commit(&tx, &cut)?;
    ensure(read(&tx)?.0 == b)?;
    tx.commit()?;
    cut("committed");
    Ok(())
}

mod cases;
