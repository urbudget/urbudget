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
use serde::Deserialize;
use urbudget_core::sync_storage::OwnRecord;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Stuck {
    /// The version that can't be opened.
    pub(super) version: String,
    /// It says it is from a newer UrBudget, which may be true.
    pub(super) newer: bool,
    /// Owner approval, valid only for the same source and current head.
    pub(super) asked: bool,
    #[serde(default)]
    pub(super) source: Option<Source>,
}
/// The owner confirms a specific source range, local binding and membership.
/// Older clients ignore the extra record. An old confirmation cannot authorize
/// reading a retired stream.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in super::super) struct Source {
    grant: String,
    epoch: u64,
    roster: u64,
    incarnation: String,
    local: Option<String>,
    pub(in super::super) first: u64,
    pub(in super::super) floor: u64,
}

impl Source {
    // Keep the platform bridge opaque, including optional fields and counters.
    pub(super) fn token(&self) -> String {
        hash(json!(self).to_string().as_bytes())
    }

    pub(super) fn select(head: &Head, row: &Value, local: Option<&Binding>) -> Option<Self> {
        let access = head.access.as_ref()?;
        if head.state != "active" || access.role != "owner" || row["role"] != "owner"
            || row["grantId"] != access.grant || row["epoch"] != access.epoch
            || row["budgetId"] != head.budget_id || row["uid"] != head.budget_uid.as_deref()?
        { return None; }
        let top = urbudget_core::sync_storage::decimal(&head.version).ok()?;
        let range = &row["recovery"];
        let (first, floor) = if range.is_null() {
            // Older Workers can serve the active chain only. Without
            // archive metadata require the original verified local fallback.
            local?;
            let first = top.checked_sub(1)? / 32 * 32 + 1;
            (first, first)
        } else {
            if range["version"] != head.version || range["incarnation"] != head.incarnation { return None; }
            let first = urbudget_core::sync_storage::decimal(range["first"].as_str()?).ok()?;
            let floor = match range["archive"].as_str() {
                Some(raw) => urbudget_core::sync_storage::decimal(raw).ok()?,
                None => first,
            };
            if floor == 0 || top.checked_sub(first)? >= 32 || first.checked_sub(floor)? > 64 { return None; }
            (first, floor)
        };
        let local = local.map(|b| b.remote_version.clone());
        if let Some(version) = &local {
            if urbudget_core::sync_storage::decimal(version).ok()? >= top { return None; }
        } else if floor == top { return None; }
        Some(Self { grant: access.grant.clone(), epoch: access.epoch, roster: row["roster"].as_u64()?,
            incarnation: head.incarnation.clone(), local, first, floor })
    }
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
        all.insert(uid.clone(), Stuck { version: head.version.clone(), newer, asked: before.asked && before.source.is_some() && before.version == head.version && before.newer == newer,
            source: before.source.clone() });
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
pub(super) fn ask(cloud: &Cloud, library: &Library, account: &str, uid: &str, version: &str, newer: &Value, source: Source) -> Result<Value> {
    let mut all = all(library, account)?;
    let save = all.get_mut(uid).filter(|s| s.version == version && newer == s.newer).ok_or_else(panel::changed)?;
    save.asked = true;
    save.source = Some(source);
    keep(library, account, &all)?;
    super::super::super::live::signal(cloud);
    Ok(json!({}))
}

pub(super) fn invalidate(library: &Library, account: &str, uid: &str) -> Result<()> {
    let mut all = all(library, account)?;
    if let Some(save) = all.get_mut(uid) {
        save.asked = false;
        save.source = None;
        keep(library, account, &all)?;
    }
    Ok(())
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
