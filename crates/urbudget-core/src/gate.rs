//! Whether a budget someone else shared may be read on this device right now.
//!
//! The file says whose membership it came with. Whether that person is signed in here, and holds
//! their sync key, is the app's to know. So the app installs one answer for its data folder and
//! every read asks it: nothing has to be marked as locked when someone signs out, and nothing can
//! be left open because a mark was missed. A process that installed none reads no such budget.
//!
//! An owner's budget never asks. Sharing it takes nothing from them that a private one has.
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
