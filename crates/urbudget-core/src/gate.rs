//! Whether a budget someone else shared may be read on this device right now.
//!
//! The file says whose membership it came with. Whether that person is signed in here, and holds
//! their sync key, is the app's to know. So the app installs one answer for its data folder and
//! every read asks it: nothing has to be marked as locked when someone signs out, and nothing can
//! be left open because a mark was missed. A process that installed none reads no such budget.
//!
//! What is read is often kept: a prepared search, a register's rows. Those come with a [`Permit`]
//! from the file, and ask again each time they're used.
//!
//! Shared content needs the same check on the owner's devices. Private files remain available.
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Open,
    /// Another account is signed in, or none.
    SignIn,
    /// The account is signed in and this device hasn't its key.
    Unlock,
}

impl Answer {
    /// The answer as a read gives it.
    pub(crate) fn check(self) -> Result<(), String> {
        match self {
            Answer::Open => Ok(()),
            Answer::Unlock => Err(format!("ACCESS_CHANGED: {}", crate::t!("Unlock sync on this device first."))),
            Answer::SignIn => Err(format!("ACCESS_CHANGED: {}", crate::t!("Sign in to the account this budget was shared with."))),
        }
    }
}

/// A prepared register or search can outlive the file handle and can even predate
/// promotion. Check the current file on each use, including while removal is pending.
#[derive(Clone, Debug, Default)]
pub struct Permit(Option<(PathBuf, Option<String>)>);

impl Permit {
    pub(crate) fn file(path: &Path, account: Option<String>) -> Self {
        Self(Some((path.to_owned(), account)))
    }
    pub fn check(&self) -> Result<(), String> {
        let Some((path, account)) = &self.0 else { return Ok(()) };
        let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| format!("ACCESS_CHANGED: {}", crate::t!("The budget is unavailable.")))?;
        let current = crate::sync_storage::access_row(&db)?.map(|(owner, _)| owner);
        if &current != account { return Answer::SignIn.check(); }
        crate::sync_storage::check_access(&db, path)
    }
}

/// Answers for an account.
pub type Gate = dyn Fn(&str) -> Answer + Send + Sync;

static GATES: RwLock<Vec<(PathBuf, Arc<Gate>)>> = RwLock::new(Vec::new());

/// The answer for every budget file under `data_dir`, in place of an earlier one.
pub fn install(data_dir: &Path, gate: Arc<Gate>) {
    let dir = real(data_dir);
    let mut gates = GATES.write().unwrap_or_else(|e| e.into_inner());
    gates.retain(|(other, _)| *other != dir);
    gates.push((dir, gate));
}

/// The answer when it isn't yes.
pub(crate) fn closed(path: &Path, account: &str) -> Option<Answer> {
    Some(ask(path, account)).filter(|answer| *answer != Answer::Open)
}
pub(crate) fn ask(path: &Path, account: &str) -> Answer {
    let folder = real(path);
    let gate = {
        let gates = GATES.read().unwrap_or_else(|e| e.into_inner());
        gates.iter().filter(|(dir, _)| folder.starts_with(dir)).max_by_key(|(dir, _)| dir.as_os_str().len())
            .map(|(_, gate)| gate.clone())
    };
    gate.map_or(Answer::SignIn, |gate| gate(account))
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}
