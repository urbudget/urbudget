//! A save nobody can open, and the owner putting back the last one that does.
//!
//! Whoever may change a shared budget can also send something no app reads, by a fault or on
//! purpose, and the server can't tell: it reads none of it. From then on nothing reaches anyone,
//! and changing the key would need the very copy that can't be opened. So the owner's device can
//! go by what it opened itself ([`Transport::read_sound`]).
//!
//! It never does by itself. What this app can't open a newer one may, and later changes by others
//! can go with it, so the owner is told, chooses, and the next pass does it.
use super::*;
use urbudget_core::sync_storage::OwnRecord;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Stuck {
    /// The version that can't be opened.
    pub(super) version: String,
    /// It says it is from a newer UrBudget, which may be true.
    pub(super) newer: bool,
    /// The owner chose to put this device's copy back.
    pub(super) asked: bool,
}
type All = BTreeMap<String, Stuck>;
const STUCK: &str = "stuckShares";

pub(super) fn all(library: &Library, account: &str) -> Result<All> {
    Ok(serde_json::from_value(library.lock().account_state(account)?[STUCK].clone()).unwrap_or_default())
}
fn keep(library: &Library, account: &str, all: &All) -> Result<()> {
    let mut library = library.lock();
    let mut state = library.account_state(account)?;
    state[STUCK] = json!(all);
    library.set_account_state(account, &state)
}

/// An error in what a page says, told apart from not getting the page.
pub(in super::super) fn unreadable(head: &Head, error: String) -> String {
    if head.access.is_none() || crate::format::is_update_required(&error) { error } else { format!("{UNREADABLE} {error}") }
}
const UNREADABLE: &str = "UNREADABLE:";

/// Remembers whether the latest save of a shared budget opened here, for the sharing screen.
pub(in super::super) fn note(cloud: &Cloud, library: &Library, account: &str, head: &Head, error: Option<&str>) -> Result<()> {
    let (Some(uid), Some(_)) = (&head.budget_uid, &head.access) else { return Ok(()) };
    let newer = error.is_some_and(crate::format::is_update_required);
    if error.is_some_and(|e| !newer && !e.starts_with(UNREADABLE)) {
        return Ok(());
    }
    let mut all = all(library, account)?;
    let before = all.get(uid).cloned().unwrap_or_default();
    if error.is_none() { all.remove(uid); } else {
        all.insert(uid.clone(), Stuck { version: head.version.clone(), newer, asked: before.asked && before.version == head.version && before.newer == newer });
    }
    if all.get(uid).unwrap_or(&Stuck::default()) == &before { return Ok(()); }
    keep(library, account, &all)?;
    if error.is_some() && before.asked {
        // Saved over again before this device got to it.
        super::super::super::live::signal(cloud);
    }
    Ok(())
}

/// The owner's choice, for the next pass.
pub(super) fn ask(cloud: &Cloud, library: &Library, account: &str, uid: &str, version: &str, newer: &Value) -> Result<Value> {
    let mut all = all(library, account)?;
    all.get_mut(uid).filter(|s| s.version == version && newer == s.newer).ok_or_else(panel::changed)?.asked = true;
    keep(library, account, &all)?;
    super::super::super::live::signal(cloud);
    Ok(json!({}))
}

/// What this device last opened of the budget, if it has a copy.
pub(super) fn copy(db: &Database, library: &Library, account: &str, head: &Head) -> Result<Option<(Binding, OwnRecord)>> {
    let entries = library.lock().sync_entries()?;
    let Some(entry) = entries.iter().find(|e| e.account_id.as_deref() == Some(account)
        && e.remote_id.as_deref() == Some(&head.budget_id) && !e.missing) else { return Ok(None) };
    library_api::with_store(db, library, &entry.id, |store| Ok(match store.sync_binding()? {
        Some(binding) if binding.identity.budget_id == head.budget_id && binding.identity.incarnation == head.incarnation =>
            Some((binding, store.own_record()?)),
        _ => None,
    }))
}
