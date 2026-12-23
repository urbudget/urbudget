//! Isolated service qualification. No converter or installed-app entry point.
//! The driver creates a new device under the local Worker fixture directory.
use super::*;
use rusqlite::functions::FunctionFlags;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub use journal::history::{
    delivery::{freeze_complete, Posting, Witness},
    visibility::{trial::Authority, Permission},
};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
const BAD: &str = "Expected a disposable history QA device.";

pub fn start(dir: &Path) -> Result<()> {
    let root = dir.canonicalize().map_err(|_| BAD)?;
    let sandbox = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../target/sync-v2-instances")
        .canonicalize()
        .map_err(|_| BAD)?;
    if root.parent().and_then(Path::parent) != Some(&sandbox)
        || !root
            .file_name()
            .and_then(|x| x.to_str())
            .is_some_and(|s| s.starts_with("history-"))
    {
        return Err(BAD.into());
    }
    let marker = root.join(".history-qa");
    if !marker.exists() {
        if root.read_dir().map_err(|_| BAD)?.next().is_some() {
            return Err(BAD.into());
        }
        std::fs::File::create_new(marker).map_err(|_| BAD)?;
    }
    ROOT.set(root).map_err(|_| BAD.into())
}

pub(super) fn allowed(path: &Path) -> bool {
    ROOT.get().is_some_and(|root| {
        path.file_name().is_some_and(|f| f == "budget.sqlite3")
            && path
                .parent()
                .and_then(|p| p.canonicalize().ok())
                .is_some_and(|dir| dir.starts_with(root))
            && !path.is_symlink()
    })
}

fn register(c: &Connection) -> Result<()> {
    c.create_scalar_function(
        "urbudget_storage_protocol",
        0,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |_| Ok(confirmed::WRITER),
    )
    .map_err(|e| e.to_string())
}

pub(crate) fn reopen(c: &Connection, path: &Path) -> Result<bool> {
    if !allowed(path) || !confirmed::active(c)? {
        return Ok(false);
    }
    register(c)?;
    crate::store::check_versions(c)?;
    confirmed::snapshot(c, |tx| confirmed::read(tx).map(drop))?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
        .map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn download(path: &Path, id: &str) -> Result<Store> {
    if ROOT.get().is_none() {
        return Store::open_budget(path, id);
    }
    if !allowed(path) {
        return Err(BAD.into());
    }
    let fresh = match std::fs::File::create_new(path) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e.to_string()),
    };
    let store = Store::open_budget(path, id)?;
    if fresh {
        register(&store.connection)?;
    }
    Ok(store)
}

pub(super) fn enabled(c: &Connection) -> Result<bool> {
    Ok(ROOT.get().is_some() && confirmed::active(c)? && confirmed::writer::authorized(c)?)
}

pub fn active(store: &Store) -> Result<bool> {
    enabled(&store.connection)
}

pub(super) fn terminal(c: &Connection) -> Result<Option<String>> {
    c.query_row(
        "SELECT operation_id FROM sync_upload_v2 WHERE state='terminal'",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn cleanup(store: &mut Store, catalog: &mut crate::budgets::Budgets) -> Result<()> {
    if active(store)? {
        if let Some(op) = terminal(&store.connection)? {
            store.cleanup_history(catalog, &op)?;
        }
    }
    Ok(())
}

pub fn freeze_posting(
    store: &mut Store,
    full: UploadIntent<Publication<'_>>,
    draft: Posting,
    token: &str,
    authority: Option<&Authority>,
) -> Result<UploadIntent<()>> {
    let (intent, reference) = full.replace(draft);
    intent.candidate.compare_local(reference)?;
    store.freeze_for(intent, token, authority)
}

static EXIT_AT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

// Only the local QA driver can arm a deliberate process exit. Desktop
// and mobile dispatchers have no method for this.
pub fn arm_exit(phase: &str) -> Result<()> {
    if ROOT.get().is_none() || phase.is_empty() {
        return Err(BAD.into());
    }
    *EXIT_AT.lock().map_err(|_| BAD)? = Some(phase.to_owned());
    Ok(())
}
pub fn interrupt(phase: &str) {
    if ROOT.get().is_some() && EXIT_AT.lock().is_ok_and(|at| at.as_deref() == Some(phase)) {
        std::process::exit(73);
    }
}
