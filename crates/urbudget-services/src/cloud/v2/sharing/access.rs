//! What the account's access to a budget means for the copy on this device.
use super::*;

/// Brings every copy in line with what the server says now, before the catalog moves on. `heads`
/// are the budgets it told about, and `withdrawn` the ones it no longer lists. One this person
/// was put out of, or may only read now, keeps the work it has that was never sent, as a copy to
/// recover from. Needs no key, so it happens on a locked device too.
///
/// Answers whether the open budget was closed.
pub(in super::super) fn settle(db: &Database, library: &Library, account: &str, heads: &BTreeMap<String, Head>, withdrawn: &[String]) -> Result<bool> {
    if withdrawn.is_empty() && heads.values().all(|h| h.access.is_none()) {
        return Ok(false);
    }
    let mut closed = false;
    let entries = library.lock().sync_entries()?;
    for entry in entries.iter().filter(|e| e.account_id.as_deref() == Some(account)) {
        let Some(remote) = entry.remote_id.as_ref() else { continue };
        let out = withdrawn.contains(remote);
        let access = heads.get(remote).filter(|_| !out).and_then(|h| h.access.as_ref());
        if !out && access.is_none() {
            continue;
        }
        let mut aside = false;
        if !entry.missing && entry.availability == "local" {
            aside = library_api::with_store(db, library, &entry.id, |store| {
                if access.is_none_or(|a| a.role == "viewer") && store.retire()? {
                    return Ok(true);
                }
                if let Some(a) = access {
                    store.set_resource_access(account, &a.grant, a.write_revision, &a.role)?;
                }
                Ok(false)
            })?;
        }
        if out || aside {
            if db.store().is_ok_and(|s| s.id() == entry.id) {
                library.lock().clear_current()?;
                db.replace(None);
                closed = true;
            }
        }
        if aside {
            let mut library = library.lock();
            library.quarantine_binding(&entry.id, &json!({"reason":"access_ended","budgetUid":entry.budget_uid}))?;
            library.set_entry_status(&entry.id, &t!("You can't edit this shared budget any more. This copy has changes that were never synced: recover it if you need them."))?;
        }
    }
    Ok(closed)
}
