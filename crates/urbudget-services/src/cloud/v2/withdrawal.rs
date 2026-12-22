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
pub(super) fn keep(library: &Library, account: &str, id: &str, work: &Value) -> Result<()> {
    if library
        .lock()
        .withdrawn_ids(account)?
        .iter()
        .any(|s| s == id)
    {
        return Ok(());
    }
    let key = Zeroizing::new(crypto::random::<32>()?);
    let data = crypto::compress(&serde_json::to_vec(work).map_err(|e| e.to_string())?)?;
    let sealed = crypto::seal(&key, &aad_for(account, id), &data)?;
    crate::vault::save(&service(account, id), &BASE64.encode(*key))?;
    if *local_key(account, id)? != *key {
        return Err("Unable to retain the recovery key.".into());
    }
    library.lock().keep_withdrawn(account, id, &sealed)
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
        let key = local_key(&account, id)?;
        let data = crypto::open(&key, &aad_for(&account, id), &sealed)?;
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
    let _ = crate::vault::delete(&service(&account, id));
    Ok(recovered)
}
