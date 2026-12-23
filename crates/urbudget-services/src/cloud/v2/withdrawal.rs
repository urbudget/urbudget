//! An isolated, local recovery copy for a former writer. A device-only vault
//! key remains available while sync is locked. The API still requires the
//! original account to be signed in and unlocked to list or recover anything.
use super::*;
use urbudget_core::sync_storage::EditorCheckpoint;
use zeroize::Zeroizing;
fn service(account: &str, id: &str) -> String {
    super::super::service(&format!(
        "com.urbudget.withdrawn.{}",
        hash(&aad_for(account, id))
    ))
}
fn aad_for(account: &str, id: &str) -> Vec<u8> {
    canonical(&json!(["withdrawn/1", account, id])).into_bytes()
}
fn local_key(account: &str, id: &str) -> Result<Zeroizing<crypto::Key>> {
    let raw = crate::vault::read(&service(account, id))
        .ok_or("Unlock this device to recover local changes.")?;
    let bytes = BASE64.decode(raw).map_err(|e| e.to_string())?;
    Ok(Zeroizing::new(
        bytes.try_into().map_err(|_| "Invalid recovery key.")?,
    ))
}
// No persistent device secret exists on Linux without a keyring. In that
// case use the account's verified key, with a distinct local-only context.
// The original device-vault frames remain readable without conversion.
const ACCOUNT_FRAME: &[u8] = b"UBWR\x02";
fn account_aad(account: &str, id: &str) -> Vec<u8> {
    canonical(&json!(["withdrawn/account/2", account, id])).into_bytes()
}
fn protect(account: &str, id: &str, data: &[u8], vault: bool, sync: Option<&crypto::Key>) -> Result<Option<Vec<u8>>> {
    if vault {
        let key = Zeroizing::new(crypto::random::<32>()?);
        let sealed = crypto::seal(&key, &aad_for(account, id), data)?;
        crate::vault::save(&service(account, id), &BASE64.encode(*key))?;
        if *local_key(account, id)? != *key {
            return Err("Unable to retain the recovery key.".into());
        }
        return Ok(Some(sealed));
    }
    let Some(key) = sync else { return Ok(None) };
    let mut sealed = crypto::seal(key, &account_aad(account, id), data)?;
    sealed.splice(..0, ACCOUNT_FRAME.iter().copied());
    Ok(Some(sealed))
}

fn open_work(account: &str, id: &str, sealed: &[u8], key: &crypto::Key) -> Result<Vec<u8>> {
    if let Some(frame) = sealed.strip_prefix(ACCOUNT_FRAME) {
        return crypto::open(key, &account_aad(account, id), frame);
    }
    crypto::open(&*local_key(account, id)?, &aad_for(account, id), sealed)
}

/// False leaves the fenced original in place until there is a usable key.
pub(super) fn keep(library: &Library, account: &str, id: &str, work: &Value, key: Option<&crypto::Key>) -> Result<bool> {
    if library.lock().withdrawn_ids(account)?.iter().any(|s| s == id) {
        return Ok(true);
    }
    let vault = crate::vault::store().is_some();
    if !vault && key.is_none() { return Ok(false); }
    let data = crypto::compress(&serde_json::to_vec(work).map_err(|e| e.to_string())?)?;
    let Some(sealed) = protect(account, id, &data, vault, key)? else { return Ok(false) };
    library.lock().keep_withdrawn(account, id, &sealed)?;
    Ok(true)
}

pub(crate) fn list(cloud: &Cloud, library: &Library, view: &mut Value) -> Result<()> {
    let Some(account) = cloud.selected_account() else {
        return Ok(());
    };
    let ids = library.lock().withdrawn_ids(&account)?;
    let locked = !shared_unlocked(cloud, &account, library);
    if ids.is_empty() || cloud.token().is_none() {
        return Ok(());
    }
    if let Some(entries) = view["entries"].as_array_mut() {
        for id in ids {
            entries.push(json!({"id":format!("withdrawn-{id}"),"name":t!("Recovered local changes"),
                "currency":"","lifecycle":"recovery","current":false,"availability":"local","path":"",
                "accountId":account,"scope":"local","pending":false,"missing":false,"status":if locked {"locked"} else {"recovery"},
                "closed":locked.then_some("unlock"),"updateRequired":false}));
        }
    }
    Ok(())
}
pub(crate) fn act(
    cloud: &Cloud,
    library: &Library,
    id: &str,
    kind: &str,
) -> Result<Option<String>> {
    let account = cloud
        .selected_account()
        .ok_or("Sign in to recover your changes.")?;
    if !shared_unlocked(cloud, &account, library) || !matches!(kind, "recover" | "purge") {
        return Err("ACCESS_CHANGED: Unlock this account to recover changes.".into());
    }
    let sealed = library.lock().withdrawn(&account, id)?;
    let mut recovered = None;
    if kind == "recover" {
        let state = library.lock().account_state(&account)?;
        let key = Zeroizing::new(held_key(cloud, &account, &state["bootstrap"]).ok_or("Unlock sync to recover your changes.")?);
        let data = open_work(&account, id, &sealed, &key)?;
        let mut work: Value =
            serde_json::from_slice(&crypto::decompress(&data)?).map_err(|e| e.to_string())?;
        let mut budget: Budget =
            serde_json::from_value(work["budget"].take()).map_err(|e| e.to_string())?;
        let mut drafts: Vec<EditorCheckpoint> =
            serde_json::from_value(work["drafts"].take()).map_err(|e| e.to_string())?;
        let mut journal = work["recovery"].take();
        if !journal.is_null() {
            if let Some(value) = journal.get_mut("patch") {
                let patch: crate::patch::Patch =
                    serde_json::from_value(value.take()).map_err(|e| e.to_string())?;
                let mut draft = budget.clone();
                patch.apply(&mut draft);
                journal = json!({"budget":draft,"matches":false});
            }
            drafts.push(EditorCheckpoint {
                editor_id: "recovery-file".into(),
                epoch: budgets::new_id(),
                process_owner: crate::library_api::process_owner(),
                target: json!({"kind":"budget"}),
                baseline: json!({}),
                draft: journal,
            });
        }
        budget.name = format!("{} ({})", budget.name, t!("Recovered local changes"));
        let mut catalog = library.lock();
        let copy = catalog.create_device_only()?;
        let mut store = Store::open_budget(&catalog.database(&copy)?, &copy)?;
        let token = store.status()?.token;
        store.save(&budget, &token)?;
        for draft in drafts {
            store.checkpoint_editor(&draft)?;
        }
        catalog.mark_available(&copy)?;
        recovered = Some(copy);
    }
    library.lock().forget_withdrawn(&account, id)?;
    if !sealed.starts_with(ACCOUNT_FRAME) {
        let _ = crate::vault::delete(&service(&account, id));
    }
    Ok(recovered)
}

#[test]
fn a_keyring_free_copy_requires_the_original_account_key_and_identity() {
    let key = [23; 32];
    let bytes = b"pending drafts";
    assert!(protect("guest", "file", bytes, false, None).unwrap().is_none());
    let sealed = protect("guest", "file", bytes, false, Some(&key)).unwrap().unwrap();
    assert_eq!(open_work("guest", "file", &sealed, &key).unwrap(), bytes);
    assert!(open_work("guest", "file", &sealed, &[17; 32]).is_err());
    assert!(open_work("other", "file", &sealed, &key).is_err());
    assert!(open_work("guest", "other", &sealed, &key).is_err());
}
