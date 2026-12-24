//! What the account's access to a budget means for the copy on this device.
use super::*;

enum Retirement {
    Keep,
    AwaitDelivery,
    Retire(Option<Value>),
}

/// Fence stale access before the catalog moves. An unresolved upload
/// still needs its original file for acknowledgement. Only remaining
/// local work belongs in a recovery copy. Returns whether the editor closed.
pub(in super::super) fn settle(
    db: &Database, library: &Library, account: &str, heads: &BTreeMap<String, Head>,
    withdrawn: &mut Vec<String>, held: &mut std::collections::BTreeSet<String>, key: Option<&crypto::Key>,
) -> Result<bool> {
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
        let prior = head_for(library, account, remote)?.and_then(|h| h.access);
        let lost_write = prior.as_ref().is_some_and(|before| before.role == "editor"
            && access.is_some_and(|now| now.role != "owner" && (now.role == "viewer" || now.write_revision != before.write_revision)));
        let mut aside = false;
        if !entry.missing && entry.availability == "local" {
            let retirement = library_api::with_catalog_store(db, library, &entry.id, |store, catalog| {
                if let Some((_, role)) = store.resource_access()? {
                    if out || lost_write || role == "removed" {
                        let prior = prior.as_ref().ok_or(BAD_KEY)?;
                        if catalog.awaiting_delivery(account, &entry.id)? {
                            store.fence_withdrawal(account, &prior.grant)?;
                            return Ok(Retirement::AwaitDelivery);
                        }
                        let retire = out || role == "removed";
                        let work = store.freeze_withdrawal(account, &prior.grant, retire)?;
                        if retire || work.is_some() { return Ok(Retirement::Retire(work)); }
                    }
                }
                if let Some(a) = access {
                    store.set_resource_access(account, &a.grant, a.write_revision, &a.role)?;
                }
                Ok(Retirement::Keep)
            })?;
            if !matches!(retirement, Retirement::Keep) {
                closed |= db.close_if_open(&mut library.lock(), &entry.id)?;
                let kept = match retirement {
                    Retirement::Retire(Some(work)) => super::super::withdrawal::keep(library, account, &entry.id, &work, key)?,
                    Retirement::Retire(None) => true,
                    Retirement::AwaitDelivery => false,
                    Retirement::Keep => unreachable!(),
                };
                if !kept {
                    // Keep the old grant and the frozen file. The cursor and
                    // this retry obligation commit together. On restart the
                    // status lookup will include this alias even without an event.
                    held.insert(remote.clone());
                    withdrawn.retain(|id| id != remote);
                    continue;
                }
                aside = true;
            }
        }
        if out && !aside {
            closed |= db.close_if_open(&mut library.lock(), &entry.id)?;
        }
        if aside && !out { withdrawn.push(remote.clone()); }
    }
    Ok(closed)
}
