//! Account access is a live decision by the host for this data directory.
//! The SQLite role alone cannot authorize a shared file, even in another window.
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub type Gate = dyn Fn(&str, &str) -> bool + Send + Sync;
static GATES: RwLock<Vec<(PathBuf, Arc<Gate>)>> = RwLock::new(Vec::new());

pub fn install(root: &Path, gate: Arc<Gate>) {
    let Ok(root) = root.canonicalize() else {
        return;
    };
    let mut gates = GATES.write().unwrap_or_else(|e| e.into_inner());
    gates.retain(|(other, _)| *other != root);
    gates.push((root, gate));
}

pub(crate) fn allows(folder: &Path, account: &str, generation: &str) -> bool {
    let Ok(folder) = folder.canonicalize() else {
        return false;
    };
    let gate = {
        let gates = GATES.read().unwrap_or_else(|e| e.into_inner());
        gates
            .iter()
            .filter(|(dir, _)| folder.starts_with(dir))
            .max_by_key(|(dir, _)| dir.components().count())
            .map(|(_, gate)| gate.clone())
    };
    gate.is_some_and(|gate| gate(account, generation))
}
