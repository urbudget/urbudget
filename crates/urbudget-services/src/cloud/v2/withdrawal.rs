//! An isolated, local recovery copy for a former writer. A device-only vault
//! key remains available while sync is locked. The API still requires the
//! original account to be signed in and unlocked to list or recover anything.
use super::*;
use urbudget_core::sync_storage::EditorCheckpoint;
use zeroize::Zeroizing;
use super::super::{codes, recovery};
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
        .ok_or_else(|| t!("Unlock this device to recover local changes."))?;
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

// The same public inputs used by sync_unlock. Never persist a derived
// secret or a typed code. The recovery wrapper is itself ciphertext.
fn parameters(b: &Value) -> Option<Value> {
    let recovery = &b["recovery"];
    let wrapped = recovery["wrapped"].as_str().zip(recovery["salt"].as_str())
        .map(|(wrapped, salt)| json!({"wrapped":wrapped,"salt":salt}));
    Some(json!({"keyGeneration":b["keyGeneration"].as_str()?, "check":b["check"].as_str()?,
        "salt":b["salt"].as_str()?, "recovery":wrapped}))
}

pub(super) fn before_bootstrap(catalog: &budgets::Budgets, account: &str, previous: &Value, next: &Value) -> Result<()> {
    let changed = previous["check"] != next["check"] || previous["recovery"] != next["recovery"];
    if changed {
        if let Some(info) = parameters(previous) {
            catalog.remember_withdrawn_unlock(account, ACCOUNT_FRAME, &info)?;
        }
    }
    Ok(())
}

fn original_key(account: &str, info: &Value, typed: &str) -> Result<Zeroizing<crypto::Key>> {
    if let Some(code) = codes::decode(typed) {
        if let Some(key) = recovery::key_from_code(account, info, &code) {
            return Ok(Zeroizing::new(key));
        }
    }
    let salt = BASE64.decode(info["salt"].as_str().ok_or_else(bad_recovery)?).map_err(|_| bad_recovery())?;
    verified_key(Some(crypto::derive(typed, &salt)?), info).map(Zeroizing::new)
        .ok_or_else(|| t!("That isn't the sync passphrase for this account."))
}
fn bad_recovery() -> String {
    t!("The original sync key is required to recover these changes.")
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
    let mut catalog = library.lock();
    let info = if vault { None } else {
        let state = catalog.account_state(account)?;
        let b = &state["bootstrap"];
        verified_key(key.copied(), b).ok_or_else(bad_recovery)?;
        Some(parameters(b).ok_or_else(bad_recovery)?)
    };
    catalog.keep_withdrawn(account, id, &sealed, info.as_ref())?;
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
        let catalog = library.lock();
        let current = &catalog.account_state(&account)?["bootstrap"];
        for id in ids {
            let previous_key = catalog.withdrawn_unlock(&account, &id)?
                .is_some_and(|info| info["check"] != current["check"]);
            entries.push(json!({"id":format!("withdrawn-{id}"),"name":t!("Recovered local changes"),
                "currency":"","previousKey":previous_key,"lifecycle":"recovery","current":false,"availability":"local","path":"",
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
    secret: Option<&str>,
) -> Result<Option<String>> {
    let account = cloud
        .selected_account()
        .ok_or_else(|| t!("Sign in to recover your changes."))?;
    if !shared_unlocked(cloud, &account, library) || !matches!(kind, "recover" | "purge") {
        return Err(format!("ACCESS_CHANGED: {}", t!("Unlock this account to recover changes.")));
    }
    let sealed = library.lock().withdrawn(&account, id)?;
    let mut recovered = None;
    if kind == "recover" {
        let state = library.lock().account_state(&account)?;
        let key = Zeroizing::new(held_key(cloud, &account, &state["bootstrap"]).ok_or_else(|| t!("Unlock sync to recover your changes."))?);
        let info = library.lock().withdrawn_unlock(&account, id)?;
        let key = match info.filter(|info| info["check"] != state["bootstrap"]["check"]) {
            Some(info) => original_key(&account, &info, secret.ok_or_else(bad_recovery)?)?,
            None => key,
        };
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
        if !shared_unlocked(cloud, &account, library) {
            return Err(format!("ACCESS_CHANGED: {}", t!("Unlock this account to recover changes.")));
        }
        let mut catalog = library.lock();
        let copy = catalog.create_withdrawn_copy(&account, id)?;
        let saved = (|| -> Result<()> {
            let mut store = Store::open_budget(&catalog.database(&copy)?, &copy)?;
            let token = store.status()?.token;
            // A saved budget is the durable completion marker for startup
            // repair. Every draft must already be durable when it appears.
            for draft in drafts {
                store.checkpoint_editor(&draft)?;
            }
            store.save(&budget, &token)?;
            catalog.mark_available(&copy)
        })();
        if let Err(error) = saved {
            catalog.release_initialization(&copy);
            // A failed save can be retried without first restarting the app.
            let _ = library_api::repair_local_catalog(&mut catalog);
            return Err(error);
        }
        recovered = Some(copy);
    } else {
        library.lock().forget_withdrawn(&account, id)?;
    }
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

#[test]
fn reset_and_restart_preserve_only_the_unlock_parameters_for_the_original_generation() {
    let dir = tempfile::tempdir().unwrap();
    let salt = crypto::random::<{ crypto::SALT_LEN }>().unwrap();
    let passphrase = "old device phrase";
    let key = crypto::derive(passphrase, &salt).unwrap();
    let sealed = protect("guest", "file", b"pending drafts", false, Some(&key)).unwrap().unwrap();
    let (code, recovery) = recovery::wrap("guest", "3", &key).unwrap();
    let old = json!({"keyGeneration":"3","salt":BASE64.encode(salt),"check":BASE64.encode(crypto::key_check(&key).unwrap()),
        "recovery":recovery,"private":"excluded"});
    let next = json!({"keyGeneration":"4","salt":BASE64.encode(salt),"check":"replacement"});
    {
        let mut catalog = budgets::Budgets::load(dir.path()).unwrap();
        // A copy from before this upgrade has no companion row.
        catalog.keep_withdrawn("guest","file",&sealed,None).unwrap();
        catalog.keep_withdrawn("guest","new",&sealed,parameters(&old).as_ref()).unwrap();
        before_bootstrap(&catalog,"guest",&old,&next).unwrap();
        before_bootstrap(&catalog,"guest",&next,&Value::Null).unwrap();
    }
    let catalog = budgets::Budgets::load(dir.path()).unwrap();
    let info = catalog.withdrawn_unlock("guest","file").unwrap().unwrap();
    assert_eq!(info, parameters(&old).unwrap());
    assert_eq!(catalog.withdrawn_unlock("guest","new").unwrap().as_ref(),Some(&info));
    assert!(info.get("private").is_none());
    assert!(catalog.withdrawn_unlock("other","file").unwrap().is_none());
    assert!(original_key("guest",&info,"wrong").is_err());
    for credential in [passphrase, &code] {
        let key = original_key("guest",&info,credential).unwrap();
        let bytes = catalog.withdrawn("guest","file").unwrap();
        assert_eq!(open_work("guest","file",&bytes,&key).unwrap(),b"pending drafts");
    }
    catalog.forget_withdrawn("guest","file").unwrap();
    assert!(catalog.withdrawn_unlock("guest","file").unwrap().is_none());
}

#[test]
fn restart_publishes_only_a_complete_recovered_copy_and_consumes_its_source_once() {
    for saved in [false,true] {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = budgets::Budgets::load(dir.path()).unwrap();
        catalog.keep_withdrawn("guest","old",b"sealed",Some(&json!({"check":"old"}))).unwrap();
        let copy = catalog.create_withdrawn_copy("guest","old").unwrap();
        assert!(catalog.create_withdrawn_copy("guest","old").is_err());
        let mut store = Store::open_budget(&catalog.database(&copy).unwrap(), &copy).unwrap();
        let draft = EditorCheckpoint { editor_id:"note".into(),epoch:"first".into(),process_owner:String::new(),
            target:json!({}),baseline:json!({}),draft:json!({"memo":"unfinished"}) };
        store.checkpoint_editor(&draft).unwrap();
        if saved {
            let token = store.status().unwrap().token;
            store.save(&urbudget_core::test_support::sample(),&token).unwrap();
        }
        drop(store);
        drop(catalog);
        let mut catalog = budgets::Budgets::load(dir.path()).unwrap();
        for _ in 0..2 { library_api::repair_local_catalog(&mut catalog).unwrap(); }
        assert_eq!(catalog.withdrawn_ids("guest").unwrap().is_empty(),saved);
        assert_eq!(catalog.withdrawn_unlock("guest","old").unwrap().is_none(),saved);
        assert_eq!(catalog.create_withdrawn_copy("guest","old").is_err(),saved);
        if saved {
            let store = Store::open_budget(&catalog.database(&copy).unwrap(),&copy).unwrap();
            assert_eq!(store.editor_checkpoints().unwrap(), [draft]);
        }
    }
}
