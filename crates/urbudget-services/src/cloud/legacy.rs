//! Test support, never built into an app (the `test-support` feature): writes what an app on
//! the first sync protocol ("protocol 1") left on urbudget.app and on its device. The apps no
//! longer carry that client, so this is how the move to the new sync (`sync::sync_upgrade`,
//! `v2::adopt_legacy_bindings`) stays tested end to end on real data: by
//! web/scripts/sync-v2-instances.mjs --legacy and the protocol-1 checks of sync-v2-checks.mjs
//! and sync-v2-approval.mjs, through examples/sync_qa.rs.
//!
//! It writes protocol 1 as the last apps with it did (web/test/legacy-worker.ts): one key per account,
//! made from a passphrase, at a generation; each budget one encrypted copy with a revision,
//! uploaded over the revision it replaces. On the device: the key where those apps saved it,
//! each budget's sync base in its own database, and the ledger (`sync::LEDGER`). It never
//! merges: a copy changed on both sides is refused, as the scripts never need one.
use super::{crypto, device_name, sync, Cloud};
use crate::domain::Budget;
use crate::store::{Store, HEAVY_EXTRAS};
use crate::{library_api, Database, Library};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use base64::Engine as _;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The envelope format of a protocol-1 checkpoint with no parent; `sync::encode_budget` picks a
/// newer one where the content needs it, as those apps did.
const CHECKPOINT: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct Ledger {
    budgets: BTreeMap<String, Tracked>,
    #[serde(default)]
    generation: u64,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tracked {
    revision: u64,
    local_revision: i64,
}

fn read_ledger(cloud: &Cloud) -> Result<Ledger, String> {
    match std::fs::read(cloud.sync.ledger()) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ledger::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn write_ledger(cloud: &Cloud, ledger: &Ledger) -> Result<(), String> {
    std::fs::write(cloud.sync.ledger(), serde_json::to_vec_pretty(ledger).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn without_heavy(mut budget: Budget) -> Budget {
    for k in HEAVY_EXTRAS {
        budget.extra.remove(*k);
    }
    budget
}
fn text(p: &Value, key: &str) -> Result<String, String> {
    p[key].as_str().map(str::to_owned).ok_or_else(|| format!("Missing {key}."))
}

/// The writer's methods, `None` for any other:
/// - `qa_legacy_setup {passphrase}` sets the account's protocol-1 key up with it, or checks it
///   against the one there, and saves it here as those apps did → `{created, generation}`.
/// - `qa_legacy_publish {id}` uploads the budget's saved version over the revision this device
///   last synced, as a change set on its sync base where it has one → `{revision}`.
/// - `qa_legacy_download {id}` brings the cloud's copy onto this device, as a new budget under
///   its id or over a copy unchanged since it last synced here → `{revision}`.
pub async fn dispatch(cloud: &Cloud, db: &Database, library: &Library, method: &str, p: &Value) -> Option<Result<Value, String>> {
    Some(match method {
        "qa_legacy_setup" => setup(cloud, text(p, "passphrase").ok()).await,
        "qa_legacy_publish" => match text(p, "id") {
            Ok(id) => publish(cloud, db, library, &id).await,
            Err(error) => Err(error),
        },
        "qa_legacy_download" => match text(p, "id") {
            Ok(id) => download(cloud, db, library, &id).await,
            Err(error) => Err(error),
        },
        _ => return None,
    })
}

async fn setup(cloud: &Cloud, passphrase: Option<String>) -> Result<Value, String> {
    let passphrase = passphrase.ok_or("Missing passphrase.")?;
    let _one = cloud.sync.operation().await?;
    let session = cloud.session()?;
    let (key, generation, created) = match cloud.call_session(Method::GET, "/sync/key", None, Some(&session), None).await {
        Ok(found) => {
            let salt = BASE64.decode(found["salt"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
            let check = BASE64.decode(found["check"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
            let key = crypto::derive(&passphrase, &salt)?;
            if !crypto::matches_check(&key, &check) {
                return Err("That isn't the sync passphrase for this account.".into());
            }
            (key, found["generation"].as_u64().unwrap_or(0), false)
        }
        Err(failure) if failure.code == "no_key" => {
            let salt: [u8; crypto::SALT_LEN] = crypto::random()?;
            let key = crypto::derive(&passphrase, &salt)?;
            let body = json!({ "salt": BASE64.encode(salt), "check": BASE64.encode(crypto::key_check(&key)?) });
            let answer = cloud.call_session(Method::PUT, "/sync/key", Some(body), Some(&session), Some(0)).await?;
            (key, answer["generation"].as_u64().unwrap_or(0), true)
        }
        Err(failure) => return Err(failure.message),
    };
    cloud.check_session(&session)?;
    // Cleared first, as those apps did: an old key never pairs with a new generation.
    cloud.sync.set_key(None)?;
    let mut ledger = read_ledger(cloud)?;
    if ledger.generation != generation {
        ledger.budgets.clear();
    }
    ledger.generation = generation;
    write_ledger(cloud, &ledger)?;
    cloud.sync.set_key(Some(key))?;
    Ok(json!({ "created": created, "generation": generation }))
}

fn budget_aad(id: &str) -> Vec<u8> {
    format!("urbudget:budget:{id}").into_bytes()
}
fn meta_aad(id: &str) -> Vec<u8> {
    format!("urbudget:meta:{id}").into_bytes()
}

async fn publish(cloud: &Cloud, db: &Database, library: &Library, id: &str) -> Result<Value, String> {
    let _one = cloud.sync.operation().await?;
    let key = cloud.sync.key().ok_or("Set protocol 1 up on this device first (qa_legacy_setup).")?;
    let mut ledger = read_ledger(cloud)?;
    let expected = ledger.budgets.get(id).map_or(0, |t| t.revision);
    let (budget, local_revision, parent) = library_api::with_store(db, library, id, |store| {
        let (budget, status) = store.saved()?;
        let parent = store.sync_base()?.filter(|(revision, _)| *revision == expected).map(|(_, base)| base);
        Ok((without_heavy(budget), status.revision, parent))
    })?;
    // Those apps never knew schema 3: nothing that needs it went up on protocol 1.
    if budget.schema_version < 4 && crate::format::needs_newer_schema(&budget) {
        return Err("Protocol 1 never published a budget that needs the new sync.".into());
    }
    let plain = sync::encode_budget(CHECKPOINT, &budget, parent.as_ref(), None)?;
    let sealed = crypto::seal(&key, &budget_aad(id), &plain)?;
    let meta = json!({ "name": budget.name, "currency": budget.currency }).to_string();
    let meta = BASE64.encode(crypto::seal(&key, &meta_aad(id), meta.as_bytes())?);
    let session = cloud.session()?;
    let response = cloud
        .for_session(&session, cloud.request(Method::PUT, &format!("/sync/budgets/{id}")))?
        .header("X-Sync-Generation", ledger.generation.to_string())
        .header("If-Match", expected.to_string())
        .header("X-Sync-Meta", meta)
        .header("X-Device", device_name())
        .header("Content-Type", "application/octet-stream")
        .body(sealed)
        .send()
        .await
        .map_err(super::offline)?;
    if !response.status().is_success() {
        return Err(super::failure(response).await.message);
    }
    let answer: Value = response.json().await.unwrap_or(Value::Null);
    cloud.check_session(&session)?;
    let revision = answer["revision"].as_u64().unwrap_or(expected + 1);
    library_api::with_store(db, library, id, |store| store.acknowledge_legacy(revision, &budget, local_revision))?;
    ledger.budgets.insert(id.to_owned(), Tracked { revision, local_revision });
    write_ledger(cloud, &ledger)?;
    Ok(json!({ "revision": revision }))
}

async fn download(cloud: &Cloud, db: &Database, library: &Library, id: &str) -> Result<Value, String> {
    let _one = cloud.sync.operation().await?;
    let key = cloud.sync.key().ok_or("Set protocol 1 up on this device first (qa_legacy_setup).")?;
    let mut ledger = read_ledger(cloud)?;
    let session = cloud.session()?;
    let response = cloud
        .for_session(&session, cloud.request(Method::GET, &format!("/sync/budgets/{id}")))?
        .header("X-Sync-Generation", ledger.generation.to_string())
        .send()
        .await
        .map_err(super::offline)?;
    if !response.status().is_success() {
        return Err(super::failure(response).await.message);
    }
    let revision: u64 = response
        .headers()
        .get("X-Revision")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or("The cloud copy has no revision.")?;
    let bytes = response.bytes().await.map_err(super::offline)?;
    cloud.check_session(&session)?;
    let plain = crypto::open(&key, &budget_aad(id), &bytes)?;
    let raw: Value = serde_json::from_slice(&crypto::decompress(&plain)?).map_err(|e| e.to_string())?;
    let budget: Budget = serde_json::from_value(raw["budget"].clone()).map_err(|e| e.to_string())?;
    crate::domain::validate(&budget)?;
    let budget = without_heavy(budget);
    let here = library.lock().list_all().into_iter().any(|e| e.id == id && !e.missing);
    let local_revision = if here {
        let tracked = ledger.budgets.get(id).copied();
        library_api::with_store(db, library, id, |store| {
            let status = store.status()?;
            if tracked.is_none_or(|t| t.local_revision != status.revision) {
                return Err("This copy changed since it last synced on protocol 1. Publish it first.".into());
            }
            Ok(store.save_synced(&budget, &status.token, revision, &budget)?.revision)
        })?
    } else {
        let (path, data_dir) = {
            let mut library = library.lock();
            library.adopt(id)?;
            (library.database(id)?, library.data_dir().to_owned())
        };
        let saved = Store::open_budget(&path, id).and_then(|store| {
            let mut store = store.with_backup_preferences(&data_dir);
            let token = store.status()?.token;
            Ok(store.save_synced(&budget, &token, revision, &budget)?.revision)
        });
        match saved {
            Ok(local_revision) => {
                library.lock().mark_available(id)?;
                local_revision
            }
            Err(error) => {
                let _ = library.lock().forget_new(id);
                return Err(error);
            }
        }
    };
    ledger.budgets.insert(id.to_owned(), Tracked { revision, local_revision });
    write_ledger(cloud, &ledger)?;
    Ok(json!({ "revision": revision }))
}
