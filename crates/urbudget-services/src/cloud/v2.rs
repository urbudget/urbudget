//! Account-wide automatic snapshot sync. A durable installation delivery slot owns every
//! request until a terminal server receipt has been acknowledged locally.
use super::{crypto, Cloud, Session};
use crate::t;
use crate::{budgets, domain::Budget, library_api, store::Store, Database, Library};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use urbudget_core::sync_storage::{Binding, RemoteIdentity, UploadIntent};

type Result<T> = std::result::Result<T, String>;

/// Recursive key sorting matches the Worker protocol fixture. Integer counters are strings.
pub fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            format!(
                "{{{}}}",
                sorted
                    .into_iter()
                    .map(|(k, v)| format!("{}:{}", json!(k), canonical(v)))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        _ => value.to_string(),
    }
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn string(value: &Value, field: &str) -> Result<String> {
    value[field]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Sync response is missing {field}."))
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Payload {
    pub format: String,
    pub sha256: Option<String>,
    pub length: u64,
    pub meta: String,
    pub context: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    pub budget_id: String,
    pub incarnation: String,
    pub version: String,
    pub key_generation: String,
    pub state: String,
    pub payload: Option<Payload>,
    pub updated_sequence: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub retained_until: Option<String>,
    pub device: String,
    /// On a head the account's move to protocol 2 seeded: where it started. Absent from a
    /// Worker older than this field.
    #[serde(default)]
    pub legacy: Option<LegacyOrigin>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyOrigin {
    pub incarnation: String,
    pub revision: String,
}
/// The latest v1 revision this head's incarnation can continue, when that can be shown: the head
/// still has the incarnation the move to protocol 2 gave it, however often it has been rewritten
/// since. A restored budget has a new incarnation and continues nothing a v1 device knew.
fn legacy_revision(head: &Head) -> Option<u64> {
    match &head.legacy {
        Some(origin) if origin.incarnation == head.incarnation => {
            urbudget_core::sync_storage::decimal(&origin.revision).ok()
        }
        Some(_) => None,
        // From a Worker that doesn't record origins, only a head nobody has rewritten says so.
        None => head
            .payload
            .as_ref()
            .filter(|p| p.format == "legacy-v1")
            .and_then(|_| urbudget_core::sync_storage::decimal(&head.version).ok()),
    }
}

pub(super) struct Transport<'a> {
    cloud: &'a Cloud,
    session: Session,
    installation: String,
}
impl<'a> Transport<'a> {
    pub(super) fn new(cloud: &'a Cloud, installation: String) -> Result<Self> {
        Ok(Self {
            cloud,
            session: cloud.session().map_err(String::from)?,
            installation,
        })
    }
    fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder> {
        self.cloud
            .for_session(
                &self.session,
                self.cloud
                    .client
                    .request(method, format!("{}/api/v2/sync{path}", super::site())),
            )
            .map(|r| r.header("X-Sync-Installation", &self.installation))
            .map_err(String::from)
    }
    async fn response(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let response = request
            .send()
            .await
            .map_err(|_| "OFFLINE: Sync will retry when a connection is available.".to_owned())?;
        self.cloud
            .check_session(&self.session)
            .map_err(String::from)?;
        if response.status().is_success() {
            return Ok(response);
        }
        let not_found = response.status() == reqwest::StatusCode::NOT_FOUND;
        let mut error = super::failure(response).await;
        if not_found && error.code == "error" { error.code = "not_found".into(); }
        if error.status == 401 {
            self.cloud.forget_session(&self.session);
        }
        Err(format!("{}: {}", error.code, error.message))
    }
    pub(super) async fn json(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut request = self.request(method, path)?;
        if let Some(body) = body {
            request = request.json(&body);
        }
        let value = self
            .response(request)
            .await?
            .json()
            .await
            .map_err(|e| format!("Unreadable sync response: {e}"))?;
        self.cloud
            .check_session(&self.session)
            .map_err(String::from)?;
        Ok(value)
    }
    fn scoped(
        &self,
        method: Method,
        path: &str,
        bootstrap: &Value,
    ) -> Result<reqwest::RequestBuilder> {
        Ok(self
            .request(method, path)?
            .header("X-Sync-Generation", string(bootstrap, "keyGeneration")?)
            .header("X-Sync-Epoch", string(bootstrap, "catalogEpoch")?))
    }
    /// `held`: this device has the account's key, said to the server with each catalog request
    /// ([`HELD`]).
    async fn catalog(&self, bootstrap: &Value, held: bool) -> Result<Value> {
        self.response(self.scoped(Method::GET, "/catalog/snapshot", bootstrap)?.header(HELD, held_value(held)))
            .await?
            .json()
            .await
            .map_err(|e| e.to_string())
    }
    async fn download(&self, bootstrap: &Value, head: &Head) -> Result<Vec<u8>> {
        let request = self
            .scoped(
                Method::GET,
                &format!("/budgets/{}/content", head.budget_id),
                bootstrap,
            )?
            .query(&[
                ("incarnation", &head.incarnation),
                ("version", &head.version),
            ]);
        let response = self.response(request).await?;
        let described = response
            .headers()
            .get("X-Sync-Payload")
            .and_then(|v| v.to_str().ok())
            .ok_or("The server did not identify its encrypted payload.")?;
        let descriptor: Payload = serde_json::from_str(described).map_err(|e| e.to_string())?;
        if head.payload.as_ref() != Some(&descriptor) {
            return Err("The encrypted content changed during download; retry sync.".into());
        }
        if response
            .content_length()
            .is_some_and(|n| n > 50 * 1024 * 1024)
        {
            return Err("The sync payload exceeds the download limit.".into());
        }
        let bytes = response.bytes().await.map_err(|e| e.to_string())?.to_vec();
        self.cloud
            .check_session(&self.session)
            .map_err(String::from)?;
        if bytes.len() > 50 * 1024 * 1024 {
            return Err("The sync payload exceeds the download limit.".into());
        }
        Ok(bytes)
    }
}

fn key_service(account: &str, generation: &str) -> String {
    super::service(&format!("com.urbudget.sync-v2.{account}.{generation}"))
}
pub(super) fn read_key(cloud: &Cloud, account: &str, generation: &str) -> Option<crypto::Key> {
    super::vault::read(&key_service(account, generation))
        .and_then(|k| BASE64.decode(k).ok())
        .and_then(|k| k.try_into().ok())
        .or_else(|| {
            cloud
                .v2_keys
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&(account.into(), generation.into()))
                .copied()
        })
}
fn store_key(cloud: &Cloud, account: &str, generation: &str, key: crypto::Key) -> Result<()> {
    if super::vault::store().is_some() {
        super::vault::save(&key_service(account, generation), &BASE64.encode(key))?;
    }
    cloud
        .v2_keys
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert((account.into(), generation.into()), key);
    Ok(())
}
pub(super) fn forget_keys(cloud: &Cloud, account: Option<&str>) -> Result<()> {
    if let Some(account) = account {
        let library = budgets::Budgets::load(&cloud.data_dir)?;
        let state = library.account_state(account)?;
        if let Some(generation) = state["bootstrap"]["keyGeneration"].as_str() {
            super::vault::delete(&key_service(account, generation))?;
        }
        if let Some(slot) = library.pending_delivery(account)? {
            if slot.manifest.get("key").is_some() {
                super::vault::delete(&key_service(
                    account,
                    &format!("pending-{}", slot.operation_id),
                ))?;
            }
        }
    }
    cloud
        .v2_keys
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    Ok(())
}

/// A protocol-1 account that has a passphrase, on a server that accepts moving it to protocol 2.
/// With no key generation there is nothing to move: the first passphrase creates a v2 account.
fn upgrade_offered(bootstrap: &Value) -> bool {
    bootstrap["protocol"] == 1
        && bootstrap["activationEnabled"] == true
        && bootstrap["keyGeneration"].is_string()
}

/// `key` when it opens the account key check in `bootstrap`.
///
/// This is why a device that already syncs on protocol 1 moves without the passphrase. The
/// Worker's `migrateProtocol` copies the v1 key generation, salt and key check into the v2
/// account unchanged (`controlWrites` in web/src/sync-v2/repository.ts), and migrated content
/// keeps its v1 encryption (`legacy-v1` payloads). The key a passphrase would derive for the
/// moved account is therefore byte for byte the v1 key this device saved when the passphrase
/// was entered here. The check rules out a stale key: after a passphrase reset elsewhere it no
/// longer opens the account's check, and the person is asked for the passphrase instead.
pub(super) fn verified_key(key: Option<crypto::Key>, bootstrap: &Value) -> Option<crypto::Key> {
    let check = BASE64.decode(bootstrap["check"].as_str()?).ok()?;
    key.filter(|key| crypto::matches_check(key, &check))
}

/// `(upgrade_available, upgrade_needs_passphrase)` from a selected account's saved state. Reads
/// this device's saved protocol-1 key only when a move is on offer.
fn upgrade_status(state: &Value, signed_in: bool, saved: impl FnOnce() -> Option<crypto::Key>) -> (bool, bool) {
    let bootstrap = &state["bootstrap"];
    if !signed_in || state["protocol"] == 2 || !upgrade_offered(bootstrap) {
        return (false, false);
    }
    (true, verified_key(saved(), bootstrap).is_none())
}

/// The current generation's key, adopting this device's verified protocol-1 key when the
/// account was moved to v2 elsewhere (see `verified_key`), so it keeps syncing unlocked.
pub(super) fn current_key(cloud: &Cloud, account: &str, generation: &str, bootstrap: &Value) -> Option<crypto::Key> {
    read_key(cloud, account, generation).or_else(|| {
        let key = verified_key(cloud.sync.key(), bootstrap)?;
        store_key(cloud, account, generation, key).ok()?;
        Some(key)
    })
}

/// The key this device holds for the account's current generation, on either protocol, when
/// it still opens the account's key check.
pub(super) fn held_key(cloud: &Cloud, account: &str, bootstrap: &Value) -> Option<crypto::Key> {
    let generation = bootstrap["keyGeneration"].as_str()?;
    let key = if bootstrap["protocol"] == 2 {
        current_key(cloud, account, generation, bootstrap)
    } else {
        cloud.sync.key()
    };
    verified_key(key, bootstrap)
}

/// The devices that sync with the signed-in account, this one first, then the most recently
/// seen: `{devices: [{id, name, addedAt, lastSeenAt, current}]}`. A device that registered
/// before the server kept names has none until its next sync. Listing is all this does: a
/// device keeps the key it was given, and only a reset takes that back.
pub async fn devices(cloud: &Cloud, library: &Library) -> Result<Value> {
    let account = cloud.selected_account().ok_or("Sign in to your UrBudget account first.")?;
    let mine = library.lock().account_state(&account)?["installationId"].as_str().unwrap_or_default().to_owned();
    let listed = Transport::new(cloud, String::new())?.json(Method::GET, "/installations", None).await?;
    let mut devices: Vec<Value> = listed["installations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| json!({
            "id": row["installationId"], "name": row["device"], "addedAt": row["createdAt"],
            "lastSeenAt": row["lastSeenAt"], "current": row["installationId"] == mine.as_str(),
        }))
        .collect();
    devices.sort_by(|a, b| {
        let key = |d: &Value| (d["current"] != true, std::cmp::Reverse(d["lastSeenAt"].as_str().unwrap_or_default().to_owned()));
        key(a).cmp(&key(b))
    });
    Ok(json!({ "devices": devices }))
}

/// What the account's key is made from, as far as `bootstrap` says: a recovery code the app
/// made (`"code"`) or a passphrase someone chose. `None` when the account has no key yet. An
/// account from before recovery codes says nothing, and its key is from a passphrase.
pub(super) fn secret_kind(bootstrap: &Value) -> Option<&'static str> {
    bootstrap["keyGeneration"].as_str()?;
    Some(if bootstrap["secret"] == "code" { "code" } else { "passphrase" })
}

/// Notes the recovery copy the server now holds for the account's key.
pub(super) fn save_recovery(library: &Library, account: &str, recovery: &Value) -> Result<()> {
    let mut library = library.lock();
    let mut state = library.account_state(account)?;
    state["bootstrap"]["recovery"] = recovery.clone();
    library.set_account_state(account, &state)
}

pub fn is_active(cloud: &Cloud, library: &Library) -> bool {
    cloud
        .selected_account()
        .and_then(|id| library.lock().account_state(&id).ok())
        .is_some_and(|s| s["protocol"] == 2)
}
pub fn unlocked(cloud: &Cloud) -> Option<bool> {
    let library = budgets::Budgets::load(&cloud.data_dir).ok()?;
    unlocked_catalog(cloud, &library)
}
pub(super) fn unlocked_catalog(cloud: &Cloud, library: &budgets::Budgets) -> Option<bool> {
    let account = cloud.selected_account()?;
    let state = library.account_state(&account).ok()?;
    if state["protocol"] != 2 {
        return None;
    }
    Some(
        state["bootstrap"]["keyGeneration"]
            .as_str()
            .is_some_and(|g| read_key(cloud, &account, g).is_some()),
    )
}
/// Status describes persisted work now, rather than the last successful HTTP attempt.
pub(super) fn decorate_status(cloud: &Cloud, catalog: &budgets::Budgets, status: &mut super::sync::Status) {
    let Some(account) = cloud.selected_account() else {
        return;
    };
    let Ok(state) = catalog.account_state(&account) else {
        return;
    };
    if cloud.token().is_some() {
        status.secret = secret_kind(&state["bootstrap"]);
        status.recovery = state["bootstrap"]["recovery"].is_object();
        status.recovery_unsaved = super::recovery::unsaved(cloud, &account, &state["bootstrap"]).is_some();
    }
    if state["protocol"] != 2 {
        (status.upgrade_available, status.upgrade_needs_passphrase) =
            upgrade_status(&state, cloud.token().is_some(), || cloud.sync.key());
        return;
    }
    status.protocol = 2;
    status.enabled = state["enabled"] == true;
    status.reset_elsewhere = !status.unlocked && cloud.token().is_some() && state[RESET_ELSEWHERE] == true;
    let Ok(entries) = catalog.try_list_all() else {
        return;
    };
    let mut last = status.last.clone().unwrap_or(super::sync::Report {
        at: now(),
        state: "ok",
        message: None,
        budgets: vec![],
        open_changed: false,
        changed_budgets: None,
        library_version: None,
    });
    let mut rows = Vec::with_capacity(entries.len());
    for entry in entries {
        let prior = last.budgets.iter().find(|r| r.id == entry.id).cloned();
        let blocked = state["blockedDelivery"]["localBudgetId"].as_str() == Some(entry.id.as_str());
        let phase = if blocked || entry.status == "error" {
            "error"
        } else if entry.status == "deletion_conflict" {
            "deletion_conflict"
        } else if entry.lifecycle == "recovery" {
            "recovery"
        } else if entry.lifecycle == "trashed" {
            if entry.pending {
                "queued"
            } else {
                "trashed"
            }
        } else if entry.lifecycle == "purged" {
            "purged"
        } else if entry.account_id.is_none() {
            "local_only"
        } else if entry.account_id.as_deref() != Some(&account) || cloud.token().is_none() {
            "signed_out"
        } else if entry.availability == "evicted" {
            "evicted"
        } else if entry.availability == "unavailable" {
            "error"
        } else if !status.unlocked {
            "locked"
        } else if state["enabled"] != true {
            "paused"
        } else if entry.pending {
            match prior.as_ref().map(|r| r.state) {
                Some("conflict") => "conflict",
                Some("error") => "error",
                Some("subscription_required") => "subscription_required",
                Some("waiting") => "waiting",
                _ => "queued",
            }
        } else if entry.availability == "remote" {
            "cloud_only"
        } else if entry.status == "waiting" {
            // The last pass held incoming changes behind an open editor or an unsaved draft.
            // Nothing here is waiting to upload, but this copy is behind: not "synced".
            "waiting"
        } else {
            "synced"
        };
        let mut row = prior.unwrap_or_else(|| report_entry(&entry, phase, None));
        row.state = phase;
        if blocked { row.message = state["blockedDelivery"]["message"].as_str().map(str::to_owned); }
        row.name = entry.name;
        rows.push(row);
    }
    if rows.iter().any(|r| {
        matches!(
            r.state,
            "conflict" | "error" | "recovery" | "subscription_required" | "deletion_conflict"
        )
    }) {
        last.state = "attention";
    } else if rows
        .iter()
        .any(|r| r.state == "queued" || r.state == "waiting")
    {
        last.state = "waiting";
    } else if !status.unlocked {
        last.state = if cloud.token().is_none() {
            "signed_out"
        } else {
            "locked"
        };
    }
    if state["blockedDelivery"].is_object() {
        last.state = "attention";
        last.message = state["blockedDelivery"]["message"].as_str().map(str::to_owned);
    }
    last.budgets = rows;
    status.last = Some(last);
}

fn identity(account: &str, bootstrap: &Value, head: &Head) -> Result<RemoteIdentity> {
    Ok(RemoteIdentity {
        account_id: account.into(),
        key_generation: head.key_generation.clone(),
        catalog_epoch: string(bootstrap, "catalogEpoch")?,
        budget_id: head.budget_id.clone(),
        incarnation: head.incarnation.clone(),
    })
}
fn aad(context: &Value, metadata: bool) -> Vec<u8> {
    format!(
        "urbudget:v2:{}:{}",
        if metadata { "meta" } else { "budget" },
        canonical(context)
    )
    .into_bytes()
}
const MAX_CIPHERTEXT: usize = 50 * 1024 * 1024;
fn check_upload_size(length: usize) -> Result<()> {
    if length > MAX_CIPHERTEXT {
        Err("PAYLOAD_TOO_LARGE: This budget exceeds the 50 MiB sync limit. Your edits are saved on this device; reduce the budget before syncing it.".into())
    } else { Ok(()) }
}
fn seal(key: &crypto::Key, context: &Value, budget: &Budget) -> Result<(Vec<u8>, Payload)> {
    let mut light = budget.clone();
    for field in crate::store::HEAVY_EXTRAS {
        light.extra.remove(*field);
    }
    let plain = crypto::compress(
        &serde_json::to_vec(&json!({"format":2,"app":env!("CARGO_PKG_VERSION"),"budget":light}))
            .map_err(|e| e.to_string())?,
    )?;
    let bytes = crypto::seal(key, &aad(context, false), &plain)?;
    check_upload_size(bytes.len())?;
    let meta = BASE64.encode(crypto::seal(
        key,
        &aad(context, true),
        &serde_json::to_vec(&json!({"name":budget.name,"currency":budget.currency}))
            .map_err(|e| e.to_string())?,
    )?);
    let payload = Payload {
        format: "v2".into(),
        sha256: Some(hash(&bytes)),
        length: bytes.len() as u64,
        meta,
        context: context.clone(),
    };
    Ok((bytes, payload))
}
fn decrypt(key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<Budget> {
    let payload = head
        .payload
        .as_ref()
        .ok_or("This budget has no retained encrypted content.")?;
    if bytes.len() as u64 != payload.length
        || payload
            .sha256
            .as_ref()
            .is_some_and(|expected| *expected != hash(bytes))
    {
        return Err("The downloaded ciphertext does not match its advertised checksum.".into());
    }
    let context = &payload.context;
    let plain = if payload.format == "v2" {
        if context["accountId"] != account
            || context["keyGeneration"] != head.key_generation
            || context["budgetId"] != head.budget_id
            || context["incarnation"] != head.incarnation
        {
            return Err("The downloaded payload belongs to a different budget identity.".into());
        }
        crypto::open(key, &aad(context, false), bytes)?
    } else if payload.format == "legacy-v1" {
        crypto::open(
            key,
            format!("urbudget:budget:{}", head.budget_id).as_bytes(),
            bytes,
        )?
    } else {
        return Err("UPDATE_REQUIRED: This budget uses a newer encrypted format.".into());
    };
    let envelope: Value =
        serde_json::from_slice(&crypto::decompress(&plain)?).map_err(|e| e.to_string())?;
    if envelope["format"].as_u64().unwrap_or(u64::MAX) > 2
        || envelope["budget"]["schemaVersion"].as_u64().unwrap_or(0)
            > crate::format::MAX_BUDGET_SCHEMA as u64
    {
        return Err("UPDATE_REQUIRED: Update UrBudget to open this budget.".into());
    }
    let budget: Budget =
        serde_json::from_value(envelope["budget"].clone()).map_err(|e| e.to_string())?;
    crate::domain::validate(&budget)?;
    Ok(budget)
}

/// `decrypt` of a library budget's cloud copy. One only a newer UrBudget reads is remembered for
/// the budget, which keeps the copy on this device as it is, across restarts (plan 5.4); one this
/// build reads again lets the budget be edited again.
fn decrypt_entry(library: &Library, entry: &budgets::Listing, key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<Budget> {
    match decrypt(key, account, head, bytes) {
        Ok(budget) => {
            forget_newer_cloud_copy(library, &entry.id)?;
            Ok(budget)
        }
        Err(error) => {
            if crate::format::is_update_required(&error) {
                library.lock().set_update_required(&entry.id, true)?;
            }
            Err(error)
        }
    }
}
/// This build reads the budget's cloud copy: a mark that a newer UrBudget made it goes.
fn forget_newer_cloud_copy(library: &Library, id: &str) -> Result<()> {
    let mut catalog = library.lock();
    if catalog.cloud_update_required(id)? {
        catalog.set_update_required(id, false)?;
    }
    Ok(())
}

/// Probe before registering: legacy clients have no accountId and old Workers have no v2 routes.
/// A known v2 account must never silently fall back to the legacy publication engine.
pub(super) async fn probe_bootstrap(cloud: &Cloud, library: &Library) -> Result<Option<(String, Value)>> {
    let transport = Transport::new(cloud, String::new())?;
    let bootstrap = match transport.json(Method::GET, "/bootstrap", None).await {
        Ok(value) => value,
        Err(error) if !is_active(cloud, library)
            && (error.starts_with("not_found:") || error.starts_with("OFFLINE:")) => return Ok(None),
        Err(error) => return Err(error),
    };
    let account = string(&bootstrap, "accountId")?;
    cloud.backfill_account_id(&transport.session, &account)?;
    let prior = library.lock().ensure_account(&account)?;
    if prior["protocol"] == 2 && bootstrap["protocol"] != 2 {
        return Err("The server returned an older account protocol. Sync is paused to protect this account's data.".into());
    }
    save_bootstrap(library, &account, &bootstrap)?;
    Ok(Some((account, bootstrap)))
}
async fn connect_bootstrap<'a>(
    cloud: &'a Cloud, library: &Library, account: String, bootstrap: Value,
) -> Result<(String, Transport<'a>, Value)> {
    if bootstrap["protocol"] != 2 && bootstrap["activationEnabled"] != true {
        return Err("Automatic budget discovery is not enabled for this account.".into());
    }
    let state = library.lock().ensure_account(&account)?;
    let transport = Transport::new(cloud, string(&state, "installationId")?)?;
    // Registered once, and once more by a device that registered before the server kept names,
    // so the account's list of devices can call it something (`devices`).
    if state["registered"] != true || state["deviceNamed"] != true {
        transport.json(Method::POST, "/installations", Some(json!({
            "installationId":transport.installation,"device":super::device_name()
        }))).await?;
        let mut catalog = library.lock();
        let mut fresh = catalog.account_state(&account)?;
        fresh["registered"] = json!(true);
        fresh["deviceNamed"] = json!(true);
        catalog.set_account_state(&account, &fresh)?;
    }
    Ok((account, transport, bootstrap))
}
async fn connect<'a>(cloud: &'a Cloud, library: &Library) -> Result<(String, Transport<'a>, Value)> {
    let (account, bootstrap) = probe_bootstrap(cloud, library).await?
        .ok_or("OFFLINE: Sync will retry when a connection is available.")?;
    connect_bootstrap(cloud, library, account, bootstrap).await
}

fn save_bootstrap(library: &Library, account: &str, bootstrap: &Value) -> Result<()> {
    let mut library = library.lock();
    let mut state = library.account_state(account)?;
    state["protocol"] = bootstrap["protocol"].clone();
    state["bootstrap"] = bootstrap.clone();
    library.set_account_state(account, &state)
}

/// How a delivery reports that this library's installation identity was just replaced. A pass
/// stops on it and starts over under the new identity.
const INSTALLATION_REPLACED: &str = "INSTALLATION_REPLACED:";
fn installation_replaced(error: &str) -> bool {
    error.starts_with(INSTALLATION_REPLACED)
}

/// The server answered that this installation's sequence is behind the one it holds, or was
/// used for something else: the data folder was restored from a backup or copied, and another
/// run of it went on syncing under the same identity. No receipt for the slot's request can
/// arrive any more, so waiting would stop this device uploading for good.
///
/// The request is dropped with the identity, never sent again under a new sequence: it may
/// have been accepted from the other run and built on since. What it carried is still here, as
/// the budget's unsynced changes or a pending lifecycle job, and goes again under the new
/// identity through the checks every device's changes pass: the server's version and
/// incarnation comparison, the merge against this copy's last synced base, a deletion's
/// reviewed version. Returns false, changing nothing, when the slot has an answer to complete.
fn replace_installation(transport: &Transport<'_>, db: Option<&Database>, library: &Library, account: &str) -> Result<bool> {
    let Some(slot) = library.lock().pending_delivery(account)? else { return Ok(false); };
    if slot.receipt.is_some() {
        return Ok(false);
    }
    if let Some(local) = slot.local_budget_id.as_deref() {
        // The budget's own record of the upload ends without moving its base: its changes stay
        // unsynced. The same receipt every time, so a crash before the next step repeats it.
        let receipt = json!({"sequence":slot.sequence,"digest":slot.digest,"operationId":slot.operation_id,"accountId":account,
            "kind":slot.manifest["kind"],"outcome":"cancelled","code":"installation_replaced"});
        let settle = |store: &mut Store| store.acknowledge_upload(&slot.operation_id, &slot.digest, None, &receipt);
        let path = library.lock().database(local)?;
        if path.exists() {
            match db {
                Some(db) => library_api::with_store(db, library, local, settle)?,
                None => settle(&mut Store::open_budget(&path, local)?)?,
            }
        }
    }
    library.lock().replace_installation(account, &slot)?;
    if slot.manifest.get("key").is_some() {
        // A passphrase change that was never answered: its key was only for that request.
        let pending = format!("pending-{}", slot.operation_id);
        let _ = super::vault::delete(&key_service(account, &pending));
        transport.cloud.v2_keys.lock().unwrap_or_else(|e| e.into_inner()).remove(&(account.into(), pending));
    }
    if let (Some(local), Some(db)) = (slot.local_budget_id.as_deref(), db) {
        let _ = library_api::with_store(db, library, local, |s| s.forget_completed_upload(&slot.operation_id));
    }
    Ok(true)
}

/// Recover the one global delivery slot before making any other mutation. The operation's
/// body and ciphertext are read from durable storage, never re-encrypted on a retry.
async fn deliver(transport: &Transport<'_>, db: Option<&Database>, library: &Library, account: &str) -> Result<Option<Value>> {
    let mut result = deliver_inner(transport, db, library, account).await;
    if result.as_ref().is_err_and(|error| matches!(error.split(':').next(), Some("stale_sequence" | "sequence_reused"))) {
        // If the slot can't be let go of safely, the server's own error stands.
        if replace_installation(transport, db, library, account).unwrap_or(false) {
            result = Err(format!("{INSTALLATION_REPLACED} {}", t!("This device's sync data was restored from a backup or copied from another device. It syncs under a new identity now, and changes not yet uploaded are kept.")));
        }
    }
    let mut catalog = library.lock();
    let mut state = catalog.account_state(account)?;
    match &result {
        Ok(_) => { if let Some(object) = state.as_object_mut() { object.remove("blockedDelivery"); } }
        Err(message) => {
            if let Some(slot) = catalog.pending_delivery(account)? {
                state["blockedDelivery"] = json!({"sequence":slot.sequence,"operationId":slot.operation_id,
                    "localBudgetId":slot.local_budget_id,"message":message});
            }
        }
    }
    catalog.set_account_state(account, &state)?;
    result
}

async fn deliver_inner(
    transport: &Transport<'_>,
    db: Option<&Database>,
    library: &Library,
    account: &str,
) -> Result<Option<Value>> {
    let Some(slot) = library.lock().pending_delivery(account)? else {
        return Ok(None);
    };
    if slot.installation_id != transport.installation {
        return Err("The pending upload belongs to another installation. Preserve this library for recovery.".into());
    }
    let receipt = if let Some(receipt) = slot.receipt.clone() {
        receipt
    } else {
        let (obsolete, removed) = {
            let catalog = library.lock();
            let state = catalog.account_state(account)?;
            let obsolete = matches!(
                slot.manifest["kind"].as_str(),
                Some("create" | "update" | "restore")
            ) && state["bootstrap"]["protocol"] == 2
                && (state["bootstrap"]["keyGeneration"] != slot.manifest["keyGeneration"]
                    || state["bootstrap"]["catalogEpoch"] != slot.manifest["catalogEpoch"]);
            let removed = slot.local_budget_id.as_deref().is_some_and(|id| {
                catalog
                    .list_all()
                    .iter()
                    .any(|e| e.id == id && e.lifecycle != "active")
            });
            (obsolete, removed)
        };
        let prepared = if obsolete || removed {
            transport
                .json(
                    Method::POST,
                    &format!("/mutations/{}/cancel", slot.sequence),
                    Some(json!({"digest":slot.digest,"manifest":slot.manifest})),
                )
                .await?
        } else {
            let mut response = transport.json(Method::POST, &format!("/mutations/{}/prepare", slot.sequence), Some(slot.manifest.clone())).await;
            if response.as_ref().is_err_and(|e| e.starts_with("installation_required:")) {
                transport.json(Method::POST, "/installations", Some(json!({"installationId":transport.installation,"device":super::device_name()}))).await?;
                response = transport.json(Method::POST, &format!("/mutations/{}/prepare", slot.sequence), Some(slot.manifest.clone())).await;
            }
            match response {
                Err(error) if matches!(error.split(':').next(), Some("invalid_manifest" | "too_large" | "invalid_body")) => {
                    // A server-authenticated cancellation, never a guessed sequence advance.
                    // The invalid immutable candidate is discarded; saved edits remain dirty.
                    transport.json(Method::POST, &format!("/mutations/{}/cancel", slot.sequence),
                        Some(json!({"digest":slot.digest,"manifest":slot.manifest}))).await?
                }
                other => other?,
            }
        };
        if prepared["state"] == "terminal" {
            prepared["receipt"].clone()
        } else {
            if prepared["digest"] != slot.digest || prepared["sequence"] != slot.sequence {
                return Err("The server prepared a different sync operation.".into());
            }
            if slot.manifest.get("payload").is_some() && prepared["blobReady"] != true {
                let request = transport
                    .request(Method::PUT, &format!("/mutations/{}/blob", slot.sequence))?
                    .header("X-Sync-Digest", &slot.digest)
                    .header("Content-Type", "application/octet-stream")
                    .body(slot.payload.clone());
                transport.response(request).await?;
            }
            let terminal = transport
                .json(
                    Method::POST,
                    &format!("/mutations/{}/commit", slot.sequence),
                    Some(json!({"digest":slot.digest})),
                )
                .await?;
            if terminal["state"] != "terminal" {
                return Err("Sync has not confirmed this operation yet.".into());
            }
            terminal["receipt"].clone()
        }
    };
    if receipt["sequence"] != slot.sequence
        || receipt["digest"] != slot.digest
        || receipt["operationId"] != slot.operation_id
        || receipt["accountId"] != account
        || receipt["kind"] != slot.manifest["kind"]
        || !matches!(
            receipt["outcome"].as_str(),
            Some("accepted" | "rejected" | "cancelled" | "expired")
        )
    {
        return Err(
            "The sync receipt does not match this installation's pending operation.".into(),
        );
    }
    library
        .lock()
        .record_delivery_receipt(account, &slot.sequence, &slot.digest, &receipt)?;
    if let Some(local) = slot.local_budget_id.as_deref() {
        let accepted = if receipt["outcome"] == "accepted" {
            Some(string(&receipt["budget"], "version")?)
        } else {
            None
        };
        let acknowledge = |store: &mut Store| {
            store.acknowledge_upload(
                &slot.operation_id,
                &slot.digest,
                accepted.as_deref(),
                &receipt,
            )
        };
        if let Some(db) = db {
            library_api::with_store(db, library, local, acknowledge)?;
        } else {
            let library = library.lock();
            let path = library.database(local)?;
            if !path.exists() {
                return Err("The pending upload's local budget is missing. Preserve this delivery slot for recovery.".into());
            }
            let mut store = Store::open_budget(&path, local)?;
            acknowledge(&mut store)?;
        }
    }
    if receipt["outcome"] == "accepted"
        && matches!(
            receipt["kind"].as_str(),
            Some("keySetup" | "keyReset" | "migrateProtocol")
        )
    {
        let generation = string(&receipt, "keyGeneration")?;
        if receipt["kind"] != "migrateProtocol" {
            let key = read_key(
                transport.cloud,
                account,
                &format!("pending-{}", slot.operation_id),
            )
            .ok_or("Unlock the pending passphrase change before completing sync.")?;
            store_key(transport.cloud, account, &generation, key)?;
            if receipt["kind"] == "keyReset" {
                if let Some(old) = slot.manifest["keyGeneration"]
                    .as_str()
                    .filter(|old| *old != generation)
                {
                    super::vault::delete(&key_service(account, old))?;
                    transport
                        .cloud
                        .v2_keys
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&(account.into(), old.into()));
                }
            }
        }
        let mut library = library.lock();
        let mut state = library.account_state(account)?;
        state["protocol"] = json!(2);
        state["enabled"] = json!(true);
        state["bootstrap"]["keyGeneration"] = json!(generation);
        state["bootstrap"]["catalogEpoch"] = receipt["catalogEpoch"].clone();
        state["bootstrap"]["protocol"] = json!(2);
        if slot.manifest.get("key").is_some() {
            state["bootstrap"]["salt"] = slot.manifest["key"]["salt"].clone();
            state["bootstrap"]["check"] = slot.manifest["key"]["check"].clone();
            // A new key has no recovery copy, and says what it is made from.
            state["bootstrap"]["secret"] = match slot.manifest["key"]["secret"].as_str() {
                Some(secret) => json!(secret),
                None => json!("passphrase"),
            };
            state["bootstrap"]["recovery"] = Value::Null;
        }
        if receipt["kind"] == "keyReset" {
            // The reset this installation asked for: its budgets go back into sync by
            // themselves (`reenroll_after_reset`). Written with the new generation, and again
            // on every replay of this receipt, so it can't be lost between the two.
            state[REENROLL] = json!(generation);
        }
        library.set_account_state(account, &state)?;
    }
    if slot.local_budget_id.is_none() {
        let mut catalog = library.lock();
        if catalog.job(&slot.operation_id)?.is_none() {
            catalog.enqueue_job(&budgets::LifecycleJob {
                operation_id: slot.operation_id.clone(),
                local_budget_id: None,
                kind: slot.manifest["kind"].as_str().unwrap_or("control").into(),
                payload: slot.manifest.clone(),
                state: "pending".into(),
                receipt: None,
            })?;
        }
        catalog.finish_job(&slot.operation_id, &receipt)?;
    }
    library
        .lock()
        .complete_delivery(account, &slot.sequence, &slot.digest)?;
    if slot.manifest.get("key").is_some() {
        // The durable receipt and installation sequence already acknowledge success.
        // Credential cleanup must not turn it into an apparent failed reset: a retry
        // would otherwise allocate a new destructive operation. On failure the redundant
        // pending key remains protected in the vault; the current generation key is saved.
        let _ = super::vault::delete(&key_service(
            account,
            &format!("pending-{}", slot.operation_id),
        ));
        transport
            .cloud
            .v2_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(account.into(), format!("pending-{}", slot.operation_id)));
    }
    if let Some(local) = slot.local_budget_id.as_deref() {
        if let Some(db) = db {
            library_api::with_store(db, library, local, |s| {
                s.forget_completed_upload(&slot.operation_id)
            })?;
        }
    }
    Ok(Some(receipt))
}

fn accepted(receipt: &Value) -> Result<()> {
    if receipt["outcome"] == "accepted" {
        Ok(())
    } else {
        Err(format!(
            "{}: Sync operation {}. Local changes have been preserved.",
            receipt["code"].as_str().unwrap_or("rejected"),
            receipt["outcome"].as_str().unwrap_or("rejected")
        ))
    }
}

/// Retrying the submitted reset completes that operation; it cannot implicitly request a
/// second destructive reset after recovering the first one's lost acknowledgement.
fn completed_reset_retry(
    reset: bool,
    manifest: &Value,
    receipt: &Value,
    pending_key_verified: bool,
) -> Result<Option<Value>> {
    if !reset || manifest["kind"] != "keyReset" {
        return Ok(None);
    }
    if !pending_key_verified {
        return Err(
            "Verify the passphrase used for the pending key change before completing it.".into(),
        );
    }
    accepted(receipt)?;
    Ok(Some(json!({"created":false,"protocol":2})))
}

/// The control operation that creates, resets or moves the account key. A move carries no
/// key details: the Worker keeps the protocol-1 generation, salt and check (`verified_key`).
fn control_manifest(account: &str, installation: &str, operation: &str, bootstrap: &Value, created: bool, reset: bool) -> Value {
    json!({"accountId":account,"installationId":installation,"operationId":operation,
        "kind":if reset {"keyReset"} else if created {"keySetup"} else {"migrateProtocol"},
        "keyGeneration":bootstrap["keyGeneration"],"catalogEpoch":bootstrap["catalogEpoch"],"expectedProtocol":bootstrap["protocol"]})
}

/// Whether setting sync up, unlocking it or resetting it goes through protocol 2 here. Otherwise
/// `setup` answers `None` and the caller's protocol-1 engine does it.
///
/// The server takes a v2 reset (`keyReset`) only from an account already on protocol 2, and
/// answers `upgrade_required` on protocol 1. Moving there first proves the old passphrase, which
/// someone resetting may not have. So an account still on protocol 1 resets through its own
/// engine, with activation on or off, and moves over at its next unlock.
fn set_up_on_v2(bootstrap: &Value, reset: bool) -> bool {
    bootstrap["protocol"] == 2 || (!reset && bootstrap["activationEnabled"] == true)
}

/// What proves this device may hold the account's content key.
#[derive(Clone, Copy)]
pub(super) enum Secret<'a> {
    /// Typed by the person, a passphrase or a recovery code as it reads: it creates, resets,
    /// or derives the current generation's key.
    Passphrase(&'a str),
    /// Nothing typed: a first setup or a reset makes a recovery code here and the key from it,
    /// exactly as a passphrase would. The answer carries the code as `recoveryCode`.
    Generate,
    /// The protocol-1 key this device saved, used only once it opens the account's key check
    /// (`verified_key`). It can move or unlock an existing account, never create or reset one.
    Saved,
    /// The key itself, handed over by a device that has it (`pairing`) or opened from the
    /// recovery copy (`recovery`). Like `Saved`, kept only once it opens the key check.
    Key(crypto::Key),
}

/// The person's answer when the saved key can't stand in for the passphrase.
fn passphrase_needed() -> String {
    t!("Enter your sync passphrase to move this account to the new sync.")
}
/// A key change this device started can only be finished with what started it.
fn pending_secret_needed() -> String {
    t!("This device was in the middle of changing the sync key. Enter the passphrase or recovery code it was started with.")
}
fn already_set_up() -> String {
    t!("Sync is already set up for this account. Unlock it with a code from a device that syncs, or with your recovery code.")
}
pub(super) fn not_set_up() -> String {
    t!("Sync isn't set up for this account yet. Turn it on first.")
}
pub(super) fn key_changed() -> String {
    t!("Sync was reset on another device. Unlock sync on this device again.")
}

/// Sets sync up, unlocks it or resets it with `passphrase`. With `None`, a first setup or a
/// reset makes a recovery code here and the key from it; the answer then carries the code as
/// `recoveryCode`.
pub async fn try_setup(
    cloud: &Cloud,
    library: &Library,
    passphrase: Option<&str>,
    reset: bool,
) -> Result<Option<Value>> {
    try_unlock(cloud, library, passphrase.map_or(Secret::Generate, Secret::Passphrase), reset).await
}

/// Moves a protocol-1 account to protocol 2 with the key this device saved for protocol 1, or
/// unlocks one another device already moved. `Ok(None)` when urbudget.app doesn't accept moves.
pub async fn try_saved_key(cloud: &Cloud, library: &Library) -> Result<Option<Value>> {
    try_unlock(cloud, library, Secret::Saved, false).await
}

/// `Ok(None)` when this account doesn't go through protocol 2 here: the caller's protocol-1
/// engine does it.
pub(super) async fn try_unlock(
    cloud: &Cloud,
    library: &Library,
    secret: Secret<'_>,
    reset: bool,
) -> Result<Option<Value>> {
    let _operation = cloud.sync.operation().await?;
    let done = match setup_once(cloud, library, secret, reset).await {
        // A restored data folder unlocks under its new identity in the same attempt.
        Err(error) if installation_replaced(&error) => setup_once(cloud, library, secret, reset).await,
        result => result,
    }?;
    let Some((mut answer, owes_code)) = done else { return Ok(None) };
    if owes_code {
        // This finished a key change whose own code is gone, so the person has nothing that
        // unlocks another device. A replacement code gives them one.
        answer["recoveryCode"] = super::recovery::replace(cloud, library).await?;
    }
    Ok(Some(answer))
}

fn unlocked_answer(created: bool, code: Option<String>) -> Value {
    let mut answer = json!({"created":created,"protocol":2});
    if let Some(code) = code {
        answer["recoveryCode"] = json!(code);
    }
    answer
}

/// The answer, and whether it still owes the person a recovery code (`try_unlock`).
async fn setup_once(
    cloud: &Cloud,
    library: &Library,
    secret: Secret<'_>,
    reset: bool,
) -> Result<Option<(Value, bool)>> {
    let Some((account, bootstrap)) = probe_bootstrap(cloud, library).await? else { return Ok(None); };
    if !set_up_on_v2(&bootstrap, reset) { return Ok(None); }
    let (account, transport, mut bootstrap) = connect_bootstrap(cloud, library, account, bootstrap).await?;
    if let Secret::Passphrase(passphrase) = secret {
        if passphrase.chars().count() < 8 {
            return Err("Use a passphrase of at least 8 characters.".into());
        }
    }
    save_bootstrap(library, &account, &bootstrap)?;
    let generating = matches!(secret, Secret::Generate);
    // Set when this attempt finishes a key change that was started without a passphrase and
    // the code that change made is no longer here.
    let mut owes_code = false;
    // A pending key change owns its own salt and key check, including after process death.
    let pending = library.lock().pending_delivery(&account)?;
    if let Some(slot) = pending {
        let mut finished_with = None;
        let pending_key_verified = if let Some(salt) = slot.manifest["key"]["salt"].as_str() {
            let salt = BASE64.decode(salt).map_err(|e| e.to_string())?;
            let check = slot.manifest["key"]["check"].as_str().unwrap_or_default();
            let opens = |key: &crypto::Key| BASE64.decode(check).is_ok_and(|check| crypto::matches_check(key, &check));
            let service = format!("pending-{}", slot.operation_id);
            // Only what started a key change can finish it: the saved key predates it.
            let key = match secret {
                Secret::Passphrase(passphrase) => Some(crypto::derive(passphrase, &salt)?),
                // The code that attempt made is kept until someone confirms saving it. Failing
                // that, the key it made is still in the vault.
                Secret::Generate => match super::recovery::kept_for(cloud, &account, check) {
                    Some(code) => {
                        let key = crypto::derive(&code, &salt)?;
                        finished_with = Some(code);
                        Some(key)
                    }
                    None => read_key(cloud, &account, &service),
                },
                Secret::Saved | Secret::Key(_) => None,
            };
            let Some(key) = key.filter(opens) else {
                return Err(match secret {
                    Secret::Passphrase(_) => "Enter the passphrase used for the pending key change.".into(),
                    _ => pending_secret_needed(),
                });
            };
            store_key(cloud, &account, &service, key)?;
            owes_code = generating && finished_with.is_none();
            true
        } else {
            false
        };
        let receipt = deliver(&transport, None, library, &account)
            .await?
            .ok_or("The pending key operation disappeared before its outcome was confirmed.")?;
        if let Some(mut completed) =
            completed_reset_retry(reset, &slot.manifest, &receipt, pending_key_verified)?
        {
            // deliver() durably installed the accepted generation/epoch/key and enabled
            // state. A subsequent offline bootstrap fetch cannot invalidate that success.
            if let Some(code) = finished_with {
                completed["recoveryCode"] = json!(code);
            }
            return Ok(Some((completed, owes_code)));
        }
        bootstrap = transport.json(Method::GET, "/bootstrap", None).await?;
        save_bootstrap(library, &account, &bootstrap)?;
    }
    let created = bootstrap["keyGeneration"].is_null();
    if created && matches!(secret, Secret::Saved | Secret::Key(_)) {
        return Err(not_set_up());
    }
    if !created && !reset {
        let generation = string(&bootstrap, "keyGeneration")?;
        let key = match secret {
            Secret::Passphrase(passphrase) => {
                let salt = BASE64
                    .decode(string(&bootstrap, "salt")?)
                    .map_err(|e| e.to_string())?;
                crypto::derive(passphrase, &salt)?
            }
            Secret::Saved => verified_key(cloud.sync.key(), &bootstrap).ok_or_else(passphrase_needed)?,
            Secret::Key(key) => key,
            // Sync is already on. A device that holds the key gets through, as after an
            // attempt of its own whose answer was lost; any other is told how to unlock.
            Secret::Generate => read_key(cloud, &account, &generation).ok_or_else(already_set_up)?,
        };
        if verified_key(Some(key), &bootstrap).is_none() {
            return Err(match secret {
                Secret::Passphrase(_) => "That isn't the sync passphrase for this account.".into(),
                Secret::Generate => already_set_up(),
                Secret::Saved => passphrase_needed(),
                Secret::Key(_) => key_changed(),
            });
        }
        store_key(cloud, &account, &generation, key)?;
    }
    let mut code = None;
    if created || reset || bootstrap["protocol"] != 2 {
        let operation = budgets::new_id();
        let mut manifest = control_manifest(&account, &transport.installation, &operation, &bootstrap, created, reset);
        if created || reset {
            if super::vault::store().is_none() {
                return Err("A secure credential store is required to safely create or reset the sync passphrase on this device.".into());
            }
            let made = match secret {
                Secret::Generate => Some(super::codes::encode(&super::codes::new(super::codes::Kind::Recovery)?)),
                _ => None,
            };
            let phrase = match (secret, made.as_deref()) {
                (Secret::Passphrase(passphrase), _) => passphrase,
                (_, Some(made)) => made,
                // A new key needs something new to make it from.
                _ => return Err(not_set_up()),
            };
            let salt: [u8; crypto::SALT_LEN] = crypto::random()?;
            let key = crypto::derive(phrase, &salt)?;
            let check = BASE64.encode(crypto::key_check(&key)?);
            manifest["key"] = json!({"salt":BASE64.encode(salt),"check":check});
            match &made {
                Some(made) => {
                    manifest["key"]["secret"] = json!("code");
                    // Kept before the request leaves, so the code outlives a crash or a lost answer.
                    super::recovery::keep(cloud, &account, made, &check)?;
                }
                // A code kept for the key this one replaces would open nothing.
                None => super::recovery::forget(cloud, &account)?,
            }
            store_key(cloud, &account, &format!("pending-{operation}"), key)?;
            code = made;
        }
        let digest = hash(canonical(&manifest).as_bytes());
        library
            .lock()
            .prepare_delivery(&account, &operation, None, &manifest, &[], "", &digest)?;
        let receipt = deliver(&transport, None, library, &account)
            .await?
            .ok_or("The key operation was not queued.")?;
        accepted(&receipt)?;
        if reset {
            return Ok(Some((unlocked_answer(created, code), false)));
        }
        bootstrap = transport.json(Method::GET, "/bootstrap", None).await?;
    }
    save_bootstrap(library, &account, &bootstrap)?;
    {
        let mut library = library.lock();
        let mut state = library.account_state(&account)?;
        state["enabled"] = json!(true);
        library.set_account_state(&account, &state)?;
    }
    // A device that already had the key hands back the code it still holds unconfirmed.
    let code = code.or_else(|| generating.then(|| super::recovery::unsaved(cloud, &account, &bootstrap)).flatten());
    let owes_code = owes_code && code.is_none();
    Ok(Some((unlocked_answer(created, code), owes_code)))
}

#[cfg(test)]
mod setup_route_tests {
    use super::*;
    #[test]
    fn a_reset_on_an_account_still_on_protocol_1_stays_with_its_own_engine() {
        let on = |protocol: u8, activation: bool| json!({"protocol":protocol,"activationEnabled":activation});
        // The server answers a v2 reset on protocol 1 with upgrade_required, so it never goes there.
        assert!(!set_up_on_v2(&on(1, true), true));
        assert!(!set_up_on_v2(&on(1, false), true));
        // Unlocking with activation on moves the account, as before.
        assert!(set_up_on_v2(&on(1, true), false));
        assert!(!set_up_on_v2(&on(1, false), false));
        // An account on protocol 2 sets up, unlocks and resets there.
        assert!(set_up_on_v2(&on(2, false), true));
        assert!(set_up_on_v2(&on(2, true), false));
    }
}

#[cfg(test)]
mod upgrade_tests {
    use super::*;

    const KEY: crypto::Key = [7; 32];
    fn bootstrap(protocol: u8, key: &crypto::Key) -> Value {
        json!({"accountId":"account-a","protocol":protocol,"keyGeneration":"3","salt":BASE64.encode([1u8; 16]),
            "check":BASE64.encode(crypto::key_check(key).unwrap()),"catalogEpoch":null,"activationEnabled":true})
    }
    fn state(bootstrap: Value) -> Value {
        json!({"protocol":bootstrap["protocol"].clone(),"bootstrap":bootstrap})
    }

    #[test]
    fn a_signed_in_v1_account_with_a_passphrase_is_offered_the_move() {
        let v1 = state(bootstrap(1, &KEY));
        assert_eq!(upgrade_status(&v1, true, || Some(KEY)), (true, false), "the saved key moves it");
        assert_eq!(upgrade_status(&v1, true, || None), (true, true), "a locked device needs the passphrase");
        assert_eq!(upgrade_status(&v1, true, || Some([8; 32])), (true, true), "a key from before a reset elsewhere is stale");
    }

    #[test]
    fn no_move_is_offered_where_there_is_nothing_to_move_or_the_server_refuses_it() {
        let never = || -> Option<crypto::Key> { panic!("the saved key is read only when a move is offered") };
        assert_eq!(upgrade_status(&state(bootstrap(1, &KEY)), false, never), (false, false), "signed out");
        let mut off = bootstrap(1, &KEY);
        off["activationEnabled"] = json!(false);
        assert_eq!(upgrade_status(&state(off), true, never), (false, false), "activation is off");
        let mut no_key = bootstrap(1, &KEY);
        no_key["keyGeneration"] = Value::Null;
        assert_eq!(upgrade_status(&state(no_key), true, never), (false, false), "the first passphrase creates a v2 account");
        assert_eq!(upgrade_status(&state(bootstrap(2, &KEY)), true, never), (false, false), "already moved");
        let mut moved_here = state(bootstrap(1, &KEY));
        moved_here["protocol"] = json!(2);
        assert_eq!(upgrade_status(&moved_here, true, never), (false, false), "moved by this device before the next bootstrap");
        assert_eq!(upgrade_status(&Value::Null, true, never), (false, false), "never synced since updating");
        assert_eq!(upgrade_status(&json!({"protocol":1}), true, never), (false, false));
    }

    #[test]
    fn only_a_key_that_opens_the_account_check_stands_in_for_the_passphrase() {
        let moved = bootstrap(2, &KEY);
        assert_eq!(verified_key(Some(KEY), &moved), Some(KEY), "migration kept the v1 check, so the v1 key opens v2");
        assert_eq!(verified_key(Some([8; 32]), &moved), None);
        assert_eq!(verified_key(None, &moved), None);
        let mut unreadable = moved.clone();
        unreadable["check"] = json!("not base64!");
        assert_eq!(verified_key(Some(KEY), &unreadable), None);
        unreadable["check"] = Value::Null;
        assert_eq!(verified_key(Some(KEY), &unreadable), None);
    }

    #[test]
    fn the_move_keeps_the_v1_key_details_on_the_server() {
        let v1 = bootstrap(1, &KEY);
        let manifest = control_manifest("account-a", "installation", "operation", &v1, false, false);
        assert_eq!(manifest["kind"], "migrateProtocol");
        assert_eq!(manifest["expectedProtocol"], 1);
        assert_eq!(manifest["keyGeneration"], "3");
        assert!(manifest.get("key").is_none(), "the Worker rejects key details on a move");
        assert_eq!(control_manifest("a", "i", "o", &v1, true, false)["kind"], "keySetup");
        assert_eq!(control_manifest("a", "i", "o", &v1, false, true)["kind"], "keyReset");
    }
}

#[cfg(test)]
mod reset_retry_tests {
    use super::*;

    #[test]
    fn recovered_reset_acknowledgement_finishes_without_requesting_another_reset() {
        let manifest = json!({"kind":"keyReset","operationId":"original-reset","key":{"salt":"submitted-salt","check":"submitted-check"}});
        let receipt = json!({"outcome":"accepted","kind":"keyReset","operationId":"original-reset","keyGeneration":"2"});
        assert_eq!(
            completed_reset_retry(true, &manifest, &receipt, true).unwrap(),
            Some(json!({"created":false,"protocol":2}))
        );
        assert!(
            completed_reset_retry(true, &manifest, &receipt, false).is_err(),
            "an accepted receipt alone cannot bypass the submitted passphrase check"
        );
        for outcome in ["rejected", "cancelled", "expired"] {
            let failed = json!({"outcome":outcome,"code":"recorded_failure","kind":"keyReset","operationId":"original-reset"});
            let error = completed_reset_retry(true, &manifest, &failed, true).unwrap_err();
            assert!(error.contains(outcome));
        }
        assert_eq!(
            completed_reset_retry(false, &manifest, &receipt, true).unwrap(),
            None
        );
        assert_eq!(
            completed_reset_retry(true, &json!({"kind":"update"}), &receipt, false).unwrap(),
            None
        );
    }
}

fn metadata(key: &crypto::Key, head: &Head) -> Option<(String, String)> {
    let payload = head.payload.as_ref()?;
    let bytes = BASE64.decode(&payload.meta).ok()?;
    let associated = if payload.format == "v2" {
        aad(&payload.context, true)
    } else {
        format!("urbudget:meta:{}", head.budget_id).into_bytes()
    };
    let raw = crypto::open(key, &associated, &bytes).ok()?;
    let value: Value = serde_json::from_slice(&raw).ok()?;
    Some((
        value["name"].as_str()?.into(),
        value["currency"].as_str()?.into(),
    ))
}
fn observe(
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: Option<&crypto::Key>,
    head: &Head,
) -> Result<String> {
    let names = key.and_then(|key| metadata(key, head));
    library.lock().observe_catalog_json(
        account,
        &head.key_generation,
        &string(bootstrap, "catalogEpoch")?,
        &serde_json::to_value(head).map_err(|e| e.to_string())?,
        names.as_ref().map(|v| v.0.as_str()),
        names.as_ref().map(|v| v.1.as_str()),
    )
}

async fn reconcile_catalog(
    transport: &Transport<'_>,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: Option<&crypto::Key>,
) -> Result<()> {
    let state = library.lock().account_state(account)?;
    let same_epoch = state["cursorEpoch"] == bootstrap["catalogEpoch"];
    let mut cursor = state["cursor"]
        .as_str()
        .filter(|_| same_epoch)
        .map(str::to_owned);
    if let Some(after) = cursor.clone() {
        let query = transport
            .scoped(Method::GET, "/catalog/changes", bootstrap)?
            .header(HELD, held_value(key.is_some()))
            .query(&[("after", after)]);
        match transport.response(query).await {
            Ok(response) => {
                let mut page: Value = response.json().await.map_err(|e| e.to_string())?;
                let through = string(&page, "through")?;
                loop {
                    if page["catalogEpoch"] != bootstrap["catalogEpoch"]
                        || page["keyGeneration"] != bootstrap["keyGeneration"]
                    {
                        return Err("The catalog scope changed; restart reconciliation.".into());
                    }
                    for event in page["events"]
                        .as_array()
                        .ok_or("Invalid catalog event page.")?
                    {
                        if event["type"] == "budget" {
                            let head: Head = serde_json::from_value(event["head"].clone())
                                .map_err(|e| e.to_string())?;
                            observe(library, account, bootstrap, key, &head)?;
                        } else {
                            return Err("The catalog was reset; refresh its bootstrap.".into());
                        }
                    }
                    let next = string(&page, "cursor")?;
                    if page["hasMore"] != true {
                        cursor = Some(next);
                        break;
                    }
                    if cursor.as_deref() == Some(&next) {
                        return Err("The catalog cursor did not advance.".into());
                    }
                    cursor = Some(next.clone());
                    page = transport
                        .response(
                            transport
                                .scoped(Method::GET, "/catalog/changes", bootstrap)?
                                .header(HELD, held_value(key.is_some()))
                                .query(&[("after", next), ("through", through.clone())]),
                        )
                        .await?
                        .json()
                        .await
                        .map_err(|e| e.to_string())?;
                }
            }
            Err(error) if error.starts_with("cursor_expired:") => cursor = None,
            Err(error) => return Err(error),
        }
    }
    if cursor.is_none() {
        let snapshot = transport.catalog(bootstrap, key.is_some()).await?;
        if snapshot["catalogEpoch"] != bootstrap["catalogEpoch"]
            || snapshot["keyGeneration"] != bootstrap["keyGeneration"]
        {
            return Err("The catalog changed during bootstrap.".into());
        }
        let heads: Vec<Head> =
            serde_json::from_value(snapshot["budgets"].clone()).map_err(|e| e.to_string())?;
        let present: std::collections::BTreeSet<_> =
            heads.iter().map(|h| h.budget_id.clone()).collect();
        for head in &heads {
            observe(library, account, bootstrap, key, head)?;
        }
        // A missing active-snapshot entry is never evidence of deletion. Query its identity.
        let known: Vec<_> = library
            .lock()
            .list_all()
            .into_iter()
            .filter(|e| e.account_id.as_deref() == Some(account))
            .filter_map(|e| e.remote_id)
            .filter(|id| !present.contains(id))
            .collect();
        for ids in known.chunks(100) {
            let response: Value = transport
                .response(
                    transport
                        .scoped(Method::POST, "/budgets/status", bootstrap)?
                        .json(&json!({"ids":ids})),
                )
                .await?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            if response["catalogEpoch"] != bootstrap["catalogEpoch"] {
                return Err("The catalog changed during identity reconciliation.".into());
            }
            for status in response["budgets"]
                .as_array()
                .ok_or("Invalid budget status response.")?
            {
                if !status["head"].is_null() {
                    let head: Head = serde_json::from_value(status["head"].clone())
                        .map_err(|e| e.to_string())?;
                    observe(library, account, bootstrap, key, &head)?;
                }
            }
        }
        // Trash is part of the unified library even on a newly installed device.
        let mut after = String::new();
        loop {
            let page: Value = transport
                .response(
                    transport
                        .scoped(Method::GET, "/trash", bootstrap)?
                        .query(&[("after", &after)]),
                )
                .await?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            if page["catalogEpoch"] != bootstrap["catalogEpoch"] {
                return Err("The trash catalog changed during download.".into());
            }
            for raw in page["budgets"].as_array().ok_or("Invalid trash page.")? {
                let head: Head = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
                observe(library, account, bootstrap, key, &head)?;
            }
            match page["next"].as_str() {
                Some(next) if next > after.as_str() => after = next.into(),
                Some(_) => return Err("The trash cursor did not advance.".into()),
                None => break,
            }
        }
        cursor = Some(string(&snapshot, "highwater")?);
    }
    let mut library = library.lock();
    let mut state = library.account_state(account)?;
    // The account's catalog was replaced since this device last synced, which only a reset does,
    // and this device hasn't the new key: its screen says so until it is added again.
    if key.is_some() {
        if let Some(object) = state.as_object_mut() {
            object.remove(RESET_ELSEWHERE);
        }
    } else if state["cursorEpoch"].is_string() && !same_epoch {
        state[RESET_ELSEWHERE] = json!(true);
    }
    state["cursor"] = json!(cursor);
    state["cursorEpoch"] = bootstrap["catalogEpoch"].clone();
    library.set_account_state(account, &state)
}

/// In an account's saved state: sync was reset on another device, and this one hasn't the new key.
const RESET_ELSEWHERE: &str = "resetElsewhere";

/// Sent with each catalog request: whether this device holds the account's key ("1") or asks
/// while locked ("0"). The server lists a device among the account's devices on the first, and a
/// device a reset cut off stays out of the list until then. Apps from before this say neither.
const HELD: &str = "X-Sync-Unlocked";
fn held_value(held: bool) -> &'static str {
    if held { "1" } else { "0" }
}

/// In an account's saved state: the key generation a reset asked for on this device made.
/// While it is the account's generation, the budgets this device synced under an older key are
/// its to enroll again.
const REENROLL: &str = "reenrollAfterReset";

/// What a reset does with one budget that synced under the key it replaced.
#[derive(Debug, PartialEq)]
enum AfterReset {
    /// Nothing ties it to an older key: made since, enrolled again already, or never uploaded.
    Current,
    /// It has a new identity and uploads on this pass.
    Enrolled,
    /// Something of it is unresolved. It becomes a copy to recover by hand, as on every other
    /// device, on the pass after this one (`process_budget`).
    Kept,
    /// A request about it holds this installation's delivery slot. Next pass.
    Waiting,
}

/// Puts this device's budgets back into sync after a reset it performed.
///
/// A reset deletes every budget from the server with the old key, so each device's copies are
/// all that's left of them, and no device can tell its copy from another's. A device that only
/// learns of the reset keeps each copy to recover by hand: two devices adding the same budget
/// again would make two of it. The device that asked for the reset is one device, so here each
/// budget that was syncing is given a new identity under the new key and uploads again as it
/// is, with no one doing anything. The other devices receive it as a new budget beside their
/// own kept copy.
///
/// A budget with a conflict waiting for review, or holding a draft that was never saved, is
/// left for `process_budget` to keep as a copy, as before: what is unresolved about it was
/// about the cloud version that is gone. One not downloaded to this device has nothing here to
/// upload. Nothing of the old identity is sent again: the file lets go of its binding and of
/// any upload prepared for it (`Store::detach_sync`), and the budget's first request under
/// the new key is a `create` with ids made here.
///
/// It needs neither the network nor the content key. Returns the budgets this pass must not
/// judge by the identity the reset deleted:
/// - one left to be kept as a copy. Keeping it closes it if it is open, and the pass that runs
///   inside `sync_reset` reports to no one, so that waits for the next pass, whose report the
///   app acts on as it does today;
/// - one whose own request holds the delivery slot, which is enrolled once that settles.
///
/// A budget whose file can't be read now is reported in `errors`, which holds it back the same
/// way, and is tried again on the next pass.
fn reenroll_after_reset(
    db: &Database,
    library: &Library,
    account: &str,
    generation: &str,
    errors: &mut BTreeMap<String, String>,
) -> Result<std::collections::BTreeSet<String>> {
    let mut held = std::collections::BTreeSet::new();
    let mut unfinished = false;
    let state = library.lock().account_state(account)?;
    let Some(made) = state[REENROLL].as_str() else {
        return Ok(held);
    };
    // After a later reset elsewhere this device is one of the others.
    if made == generation {
        let in_delivery = library.lock().pending_delivery(account)?.and_then(|slot| slot.local_budget_id);
        let entries = library.lock().try_list_all()?;
        for entry in entries.iter().filter(|e| {
            e.account_id.as_deref() == Some(account) && e.lifecycle == "active" && e.availability == "local" && !e.missing
        }) {
            // The head cached for its identity says so too: where an earlier attempt stopped
            // between the file and the catalog, the file has no binding left to say it.
            let old_head = match entry.remote_id.as_deref() {
                Some(remote) => head_for(library, account, remote)?.is_some_and(|head| head.key_generation != generation),
                None => false,
            };
            let decided = library_api::with_store(db, library, &entry.id, |store| {
                let old = match store.sync_binding()? {
                    Some(binding) => binding.identity.key_generation != generation,
                    None => old_head,
                };
                if !old {
                    return Ok(AfterReset::Current);
                }
                // A copy behind a newer UrBudget's cloud copy is never published as the budget.
                if entry.status == "conflict"
                    || store.update_held()
                    || store.sync_blocked()?
                    || store.has_unsaved_draft()
                    || store.read_recovery()?.is_some()
                    || !store.editor_checkpoints()?.is_empty()
                {
                    return Ok(AfterReset::Kept);
                }
                if in_delivery.as_deref() == Some(entry.id.as_str()) {
                    return Ok(AfterReset::Waiting);
                }
                store.detach_sync()?;
                Ok(AfterReset::Enrolled)
            })
            .and_then(|decided| {
                if decided == AfterReset::Enrolled {
                    library.lock().reenroll(&entry.id, account, &budgets::new_id(), &budgets::new_id())?;
                }
                Ok(decided)
            });
            match decided {
                Ok(AfterReset::Kept) => { held.insert(entry.id.clone()); }
                Ok(AfterReset::Waiting) => { unfinished = true; held.insert(entry.id.clone()); }
                Ok(AfterReset::Current | AfterReset::Enrolled) => {}
                Err(error) => { unfinished = true; errors.insert(entry.id.clone(), error); }
            }
        }
        // Not finished: the note stays, and the next pass takes up the budgets left.
        if unfinished {
            return Ok(held);
        }
    }
    let mut catalog = library.lock();
    let mut state = catalog.account_state(account)?;
    if let Some(object) = state.as_object_mut() {
        object.remove(REENROLL);
    }
    catalog.set_account_state(account, &state)?;
    Ok(held)
}

#[cfg(test)]
mod reenroll_tests {
    use super::*;
    use urbudget_core::test_support::sample;

    const ACCOUNT: &str = "account";
    fn library(dir: &std::path::Path) -> Library {
        Library(std::sync::Mutex::new(budgets::Budgets::load(dir).unwrap()))
    }
    fn head(remote: &str, generation: &str) -> Head {
        Head {
            budget_id: remote.into(), incarnation: format!("{remote}-first"), version: "1".into(), key_generation: generation.into(),
            state: "active".into(), payload: None, updated_sequence: "1".into(), updated_at: now(), deleted_at: None, retained_until: None,
            device: "this".into(), legacy: None,
        }
    }
    /// A budget on this device that synced under key generation `generation`: its local id.
    fn synced(library: &Library, remote: &str, generation: &str) -> String {
        let scope = json!({"catalogEpoch":"epoch"});
        let head = head(remote, generation);
        let id = observe(library, ACCOUNT, &scope, None, &head).unwrap();
        let path = library.lock().database(&id).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut store = Store::open_budget(&path, &id).unwrap();
        let token = store.status().unwrap().token;
        let saved = store.save(&sample(), &token).unwrap();
        store.bind_sync(&Binding {
            identity: identity(ACCOUNT, &scope, &head).unwrap(), remote_version: "1".into(),
            acknowledged_local_revision: saved.revision, base: sample(),
        }).unwrap();
        drop(store);
        library.lock().mark_available(&id).unwrap();
        id
    }
    /// What applying this device's own accepted reset leaves in the account's state.
    fn note(library: &Library, generation: &str) {
        let mut catalog = library.lock();
        let mut state = catalog.ensure_account(ACCOUNT).unwrap();
        state[REENROLL] = json!(generation);
        catalog.set_account_state(ACCOUNT, &state).unwrap();
    }
    fn noted(library: &Library) -> Value {
        library.lock().account_state(ACCOUNT).unwrap()[REENROLL].clone()
    }
    fn row(library: &Library, id: &str) -> budgets::Listing {
        library.lock().list_all().into_iter().find(|e| e.id == id).unwrap()
    }
    fn file(library: &Library, id: &str) -> Store {
        Store::open_budget(&library.lock().database(id).unwrap(), id).unwrap()
    }
    /// The budgets the pass holds back, and the ones it couldn't read.
    fn run(library: &Library, generation: &str) -> (Vec<String>, Vec<String>) {
        let mut errors = BTreeMap::new();
        let held = reenroll_after_reset(&Database::new(None), library, ACCOUNT, generation, &mut errors).unwrap();
        (held.into_iter().collect(), errors.into_keys().collect())
    }
    /// Enrolled again: the same budget, under ids the account never had, with nothing of the
    /// old identity left to send and its content waiting to upload.
    fn assert_enrolled_again(library: &Library, id: &str, remote: &str) {
        let now = row(library, id);
        assert_eq!((now.lifecycle.as_str(), now.account_id.as_deref()), ("active", Some(ACCOUNT)));
        assert_ne!(now.remote_id.as_deref(), Some(remote));
        assert_ne!(now.incarnation, Some(format!("{remote}-first")));
        assert_eq!(head_for(library, ACCOUNT, now.remote_id.as_deref().unwrap()).unwrap(), None);
        let store = file(library, id);
        assert!(store.sync_binding().unwrap().is_none() && store.pending_upload().unwrap().is_none());
        assert!(store.sync_dirty().unwrap());
    }
    fn assert_untouched(library: &Library, id: &str, remote: &str, generation: &str) {
        let now = row(library, id);
        assert_eq!((now.lifecycle.as_str(), now.remote_id.as_deref()), ("active", Some(remote)));
        assert_eq!(file(library, id).sync_binding().unwrap().unwrap().identity.key_generation, generation);
    }

    #[test]
    fn the_device_that_reset_enrolls_what_it_was_syncing_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path());
        let old = synced(&library, "remote-old", "1");
        let current = synced(&library, "remote-current", "2");
        let private = library.lock().create().unwrap();
        // Enrolled and never uploaded: it has no identity the server ever knew.
        let unsent = library.lock().create().unwrap();
        {
            let mut store = file(&library, &unsent);
            let token = store.status().unwrap().token;
            store.save(&sample(), &token).unwrap();
        }
        library.lock().mark_available(&unsent).unwrap();
        library.lock().associate(&unsent, ACCOUNT, "remote-unsent", "unsent-first").unwrap();
        let revision = file(&library, &old).status().unwrap().revision;
        // A device that only hears of a reset does nothing here: `process_budget` keeps its copies.
        assert_eq!(run(&library, "2"), Default::default());
        assert_untouched(&library, &old, "remote-old", "1");
        note(&library, "2");
        assert_eq!(run(&library, "2"), Default::default());
        assert_enrolled_again(&library, &old, "remote-old");
        let (content, status) = file(&library, &old).saved().unwrap();
        assert_eq!((content, status.revision), (sample(), revision), "its content is exactly as it was");
        assert_untouched(&library, &current, "remote-current", "2");
        assert_eq!(row(&library, &private).account_id, None);
        assert_eq!(row(&library, &unsent).remote_id.as_deref(), Some("remote-unsent"));
        assert_eq!(noted(&library), Value::Null, "done once");
        assert_eq!(library.lock().recovery_hint(&old).unwrap().unwrap()["reenrolledFrom"]["remoteId"], "remote-old");
    }

    #[test]
    fn after_a_later_reset_elsewhere_this_device_is_one_of_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path());
        let id = synced(&library, "remote", "1");
        note(&library, "2");
        assert_eq!(run(&library, "3"), Default::default());
        assert_untouched(&library, &id, "remote", "1");
        assert_eq!(noted(&library), Value::Null);
    }

    #[test]
    fn an_attempt_that_stopped_between_the_file_and_the_catalog_is_finished() {
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path());
        let id = synced(&library, "remote", "1");
        note(&library, "2");
        // The file let go of its identity, and the process died before the catalog heard.
        file(&library, &id).detach_sync().unwrap();
        assert_eq!(row(&library, &id).remote_id.as_deref(), Some("remote"));
        assert_eq!(run(&library, "2"), Default::default());
        assert_enrolled_again(&library, &id, "remote");
        assert_eq!(noted(&library), Value::Null);
    }

    #[test]
    fn an_unresolved_budget_is_left_to_be_kept_as_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path());
        let conflict = synced(&library, "remote-conflict", "1");
        library.lock().set_entry_status(&conflict, "conflict").unwrap();
        let draft = synced(&library, "remote-draft", "1");
        file(&library, &draft).checkpoint_editor(&urbudget_core::sync_storage::EditorCheckpoint {
            editor_id: "editor".into(), epoch: "one".into(), process_owner: "an earlier run".into(),
            target: json!({"kind":"transaction"}), baseline: Value::Null, draft: json!({"amount":"-"}),
        }).unwrap();
        let removed = synced(&library, "remote-removed", "1");
        file(&library, &removed).set_sync_blocked(true).unwrap();
        let trashed = synced(&library, "remote-trashed", "1");
        library.lock().set_lifecycle(&trashed, "trashed").unwrap();
        // Behind a cloud copy a newer UrBudget made: never published as the budget (plan 5.4).
        let newer = synced(&library, "remote-newer", "1");
        library.lock().set_update_required(&newer, true).unwrap();
        note(&library, "2");
        // Held back from this pass, so the pass that keeps them as copies is one the app hears from.
        let mut unresolved = vec![conflict.clone(), draft.clone(), removed.clone(), newer.clone()];
        unresolved.sort();
        assert_eq!(run(&library, "2"), (unresolved, vec![]));
        for (id, remote) in [(&conflict, "remote-conflict"), (&draft, "remote-draft"), (&removed, "remote-removed"), (&newer, "remote-newer")] {
            assert_untouched(&library, id, remote, "1");
        }
        assert_eq!(row(&library, &trashed).remote_id.as_deref(), Some("remote-trashed"));
        // Decided at the reset: the next pass holds nothing back, and saving the draft later
        // doesn't put the budget back by itself.
        assert_eq!(noted(&library), Value::Null);
        assert_eq!(run(&library, "2"), Default::default());
        assert_untouched(&library, &draft, "remote-draft", "1");
    }

    #[test]
    fn a_budget_whose_request_is_in_flight_or_whose_file_cant_be_read_waits_for_the_next_pass() {
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path());
        let sending = synced(&library, "remote-sending", "1");
        let broken = synced(&library, "remote-broken", "1");
        let fine = synced(&library, "remote-fine", "1");
        // An upload for one of them holds the installation's delivery slot, its outcome unknown.
        let intent = {
            let mut store = file(&library, &sending);
            let (mut edited, _) = store.saved().unwrap();
            edited.name = "Edited".into();
            let token = store.status().unwrap().token;
            let status = store.save(&edited, &token).unwrap();
            let binding = store.sync_binding().unwrap().unwrap();
            let intent = UploadIntent {
                operation_id: "operation".into(), identity: binding.identity, expected_version: "1".into(), local_revision: status.revision,
                candidate: store.saved().unwrap().0, manifest: json!({"kind":"update"}), payload: vec![1, 2, 3], metadata: "meta".into(), digest: "digest".into(),
            };
            store.prepare_upload(&intent, &status.token).unwrap();
            intent
        };
        library.lock().prepare_delivery(ACCOUNT, &intent.operation_id, Some(&sending), &intent.manifest, &intent.payload, &intent.metadata, &intent.digest).unwrap();
        let path = library.lock().database(&broken).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"not a database").unwrap();
        note(&library, "2");
        assert_eq!(run(&library, "2"), (vec![sending.clone()], vec![broken.clone()]));
        assert_enrolled_again(&library, &fine, "remote-fine");
        assert_eq!(file(&library, &sending).pending_upload().unwrap(), Some(intent.clone()), "a request that may have been sent is never dropped");
        assert_eq!(row(&library, &sending).remote_id.as_deref(), Some("remote-sending"));
        assert_eq!(noted(&library), json!("2"), "the budgets left are taken up by the next pass");
        // The delivery settles (here: answered as rejected) and the file is readable again.
        std::fs::write(&path, bytes).unwrap();
        let slot = library.lock().pending_delivery(ACCOUNT).unwrap().unwrap();
        let receipt = json!({"outcome":"rejected","code":"invalidated_generation"});
        library.lock().record_delivery_receipt(ACCOUNT, &slot.sequence, &slot.digest, &receipt).unwrap();
        file(&library, &sending).acknowledge_upload(&intent.operation_id, &intent.digest, None, &receipt).unwrap();
        library.lock().complete_delivery(ACCOUNT, &slot.sequence, &slot.digest).unwrap();
        assert_eq!(run(&library, "2"), Default::default());
        for (id, remote) in [(&sending, "remote-sending"), (&broken, "remote-broken")] {
            assert_enrolled_again(&library, id, remote);
        }
        assert_eq!(file(&library, &sending).saved().unwrap().0.name, "Edited");
        assert_eq!(noted(&library), Value::Null);
    }
}

/// Sync is on for a device that holds the account's key. Setting sync up, moving the account
/// here, an approval and the recovery code each say so as they unlock (`setup_once`). A device
/// that already synced on protocol 1 and follows a move made on another device unlocks by
/// itself instead (`current_key`), and said nothing, so every budget it had stayed "paused"
/// with no way to resume. A device that turned sync off keeps it off: only an unset flag turns on.
fn turn_on_when_held(library: &Library, account: &str) -> Result<bool> {
    let mut library = library.lock();
    let mut state = library.account_state(account)?;
    if !state["enabled"].is_null() {
        return Ok(false);
    }
    state["enabled"] = json!(true);
    library.set_account_state(account, &state)?;
    Ok(true)
}

#[cfg(test)]
mod turn_on_tests {
    use super::*;

    fn library(dir: &std::path::Path, state: Value) -> Library {
        let mut catalog = budgets::Budgets::load(dir).unwrap();
        catalog.ensure_account("account").unwrap();
        let mut merged = catalog.account_state("account").unwrap();
        for (k, v) in state.as_object().unwrap() {
            merged[k] = v.clone();
        }
        catalog.set_account_state("account", &merged).unwrap();
        Library(std::sync::Mutex::new(catalog))
    }
    fn enabled(library: &Library) -> Value {
        library.lock().account_state("account").unwrap()["enabled"].clone()
    }

    #[test]
    fn a_device_that_followed_a_move_elsewhere_turns_sync_on() {
        // What a desktop that synced on protocol 1 saved after another device moved the account.
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path(), json!({"protocol":2,"legacyAdopted":true,"registered":true}));
        assert!(turn_on_when_held(&library, "account").unwrap());
        assert_eq!(enabled(&library), json!(true));
        let state = library.lock().account_state("account").unwrap();
        assert_eq!(state["legacyAdopted"], json!(true), "the rest of the state is kept");
        assert!(!turn_on_when_held(&library, "account").unwrap(), "once is enough");
    }

    #[test]
    fn sync_turned_off_here_stays_off() {
        let dir = tempfile::tempdir().unwrap();
        let library = library(dir.path(), json!({"protocol":2,"enabled":false}));
        assert!(!turn_on_when_held(&library, "account").unwrap());
        assert_eq!(enabled(&library), json!(false));
    }
}

pub fn enroll_created(cloud: &Cloud, library: &Library, id: &str) -> Result<()> {
    let Some(account) = cloud.selected_account() else {
        return Ok(());
    };
    let mut library = library.lock();
    let state = library.account_state(&account)?;
    if state["enabled"] == true && state["protocol"] == 2 {
        library.associate(id, &account, &budgets::new_id(), &budgets::new_id())?;
        library.set_entry_status(id, "queued")?;
    }
    Ok(())
}
/// Whether a budget is one of the app's samples, which stay on their device.
fn is_sample(budget: &Budget) -> bool {
    // A sample from before the phone apps marked theirs is known the way those apps know it
    // (android SampleBudget.kt): by the account and the purchase every such sample has.
    let older = budget.accounts.iter().any(|account| account.id == "sample-checking")
        && budget.transactions.iter().any(|transaction| transaction.id == "sample-market");
    older || budget.extra.get("sample").is_some_and(|sample| sample.is_object() || sample == true)
}

/// Budgets sync unless someone says otherwise: every budget kept on this device with no
/// account joins the signed-in account, as a new budget there, once sync is on and unlocked.
/// Left alone are:
/// - a budget the person chose to keep on this device (`Budgets::device_only`);
/// - the app's samples;
/// - one that belongs to another account, which never moves by itself;
/// - a copy of a budget the account already has under the same id (`known`), whose row says to
///   compare the two (`unlinked_legacy_copy`);
/// - one that can't be read.
/// Nothing is matched by name or content: a budget this device made apart from the account's
/// becomes a second budget there, for the person to keep or remove. Returns how many joined.
fn enroll_local(library: &Library, account: &str, known: &std::collections::BTreeSet<String>) -> Result<usize> {
    let mut library = library.lock();
    let state = library.account_state(account)?;
    if state["enabled"] != true || state["protocol"] != 2 {
        return Ok(0);
    }
    let mut joined = 0;
    for entry in library.list_all() {
        if entry.account_id.is_some() || entry.lifecycle != "active" || entry.availability != "local" || entry.missing {
            continue;
        }
        if known.contains(&entry.id) || library.device_only(&entry.id)? {
            continue;
        }
        let ordinary = crate::store::Store::open_budget(std::path::Path::new(&entry.path), &entry.id)
            .and_then(|mut store| store.saved())
            .is_ok_and(|(budget, _)| !is_sample(&budget));
        if !ordinary {
            continue;
        }
        library.associate(&entry.id, account, &budgets::new_id(), &budgets::new_id())?;
        library.set_entry_status(&entry.id, "queued")?;
        joined += 1;
    }
    Ok(joined)
}

/// `enroll_local` at the moment sync is turned on for an account, on the device that made its
/// key, so its budgets are on their way before the first pass. The account was empty a moment
/// ago, so it has no budget of its own yet.
pub(super) fn enroll_existing(cloud: &Cloud, library: &Library) -> Result<usize> {
    match cloud.selected_account() {
        Some(account) => enroll_local(library, &account, &Default::default()),
        None => Ok(0),
    }
}

/// A new budget joins the signed-in account unless it is a sample or the person chose to keep
/// it on this device (`local_only`), which is remembered so sync never adds it later either.
pub fn create_with_scope(
    cloud: &Cloud,
    library: &mut budgets::Budgets,
    budget: &Budget,
    local_only: bool,
) -> Result<String> {
    if is_sample(budget) {
        library.create()
    } else if local_only {
        let id = library.create()?;
        library.set_device_only(&id, true)?;
        Ok(id)
    } else {
        create_owned(cloud, library)
    }
}
pub fn create_owned(cloud: &Cloud, library: &mut budgets::Budgets) -> Result<String> {
    let account = cloud.selected_account().filter(|account| {
        library
            .account_state(account)
            .is_ok_and(|s| s["enabled"] == true && s["protocol"] == 2)
    });
    library.create_owned(account.as_deref())
}
pub fn enable(
    cloud: &Cloud,
    library: &Library,
    enabled: bool,
    ids: &[String],
) -> Result<super::Status> {
    let account = cloud
        .selected_account()
        .ok_or("Sign in to your UrBudget account first.")?;
    let mut library = library.lock();
    let mut state = library.account_state(&account)?;
    if state["protocol"] != 2 {
        return Err("Unlock account Sync before enabling automatic sync.".into());
    }
    state["enabled"] = json!(enabled);
    library.set_account_state(&account, &state)?;
    if enabled {
        for id in ids {
            let entry = library
                .list_all()
                .into_iter()
                .find(|e| &e.id == id)
                .ok_or("That budget no longer exists.")?;
            if entry.account_id.is_some() {
                if entry.account_id.as_deref() != Some(&account) {
                    return Err(
                        "This budget belongs to another account. Make a local copy to move it."
                            .into(),
                    );
                }
                continue;
            }
            if entry.lifecycle != "active" || entry.availability != "local" {
                return Err(
                    "Only an active local budget can be associated with this account.".into(),
                );
            }
            library.associate(id, &account, &budgets::new_id(), &budgets::new_id())?;
            library.set_entry_status(id, "queued")?;
            // Adding it is the person changing their mind about keeping it here only.
            library.set_device_only(id, false)?;
        }
    }
    drop(library);
    Ok(cloud.status())
}

fn head_for(library: &Library, account: &str, remote: &str) -> Result<Option<Head>> {
    library
        .lock()
        .cached_catalog_head(account, remote)?
        .map(|v| serde_json::from_value(v).map_err(|e| e.to_string()))
        .transpose()
}
fn report_entry(
    entry: &budgets::Listing,
    state: &'static str,
    message: Option<String>,
) -> super::sync::BudgetSync {
    super::sync::BudgetSync {
        id: entry.id.clone(),
        name: entry.name.clone(),
        currency: Some(entry.currency.clone()).filter(|c| !c.is_empty()),
        state,
        device: None,
        updated_at: None,
        message,
        conflicts: vec![],
        notes: vec![],
        review: None,
    }
}
fn close_removed(db: &Database, library: &Library, id: &str) -> Result<bool> {
    let open = db.store().is_ok_and(|s| s.id() == id);
    if !open {
        return Ok(false);
    }
    // Checkpoint an in-memory draft before the open Store is detached. Per-editor raw
    // fields were already checkpointed by adapters and remain in the retained database.
    library_api::with_store(db, library, id, |store| {
        if store.has_unsaved_draft() {
            let draft = serde_json::to_value(store.full_draft(None)?).map_err(|e| e.to_string())?;
            store.checkpoint_editor(&urbudget_core::sync_storage::EditorCheckpoint {
                editor_id: format!("closed-budget-draft-{}", library_api::process_owner()),
                epoch: store.status()?.token,
                process_owner: library_api::process_owner(),
                target: json!({"kind":"budget"}),
                baseline: json!({}),
                draft,
            })?;
        }
        store.set_sync_blocked(true)
    })?;
    library.lock().clear_current()?;
    db.replace(None);
    Ok(true)
}

async fn send_saved(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    entry: &budgets::Listing,
) -> Result<Value> {
    if library.lock().pending_delivery(account)?.is_some() {
        return Err("Another sync operation needs attention before this upload can be published. Your changes are saved locally.".into());
    }
    let (intent, token) = library_api::with_store(db, library, &entry.id, |store| {
        if let Some(intent) = store.pending_upload()? {
            return Ok((intent, String::new()));
        }
        let (mut budget, status) = store.saved()?;
        for field in crate::store::HEAVY_EXTRAS {
            budget.extra.remove(*field);
        }
        // What goes up says the budget's format floor, as `prepare_upload` compares it.
        let file = budget.schema_version;
        crate::format::raise_to_floor(&mut budget, file);
        let binding = store.sync_binding()?;
        let remote = entry
            .remote_id
            .as_deref()
            .ok_or("This budget is not associated with an account.")?;
        let incarnation = binding
            .as_ref()
            .map(|b| b.identity.incarnation.as_str())
            .or(entry.incarnation.as_deref())
            .ok_or("This budget has no sync incarnation.")?;
        let identity = RemoteIdentity {
            account_id: account.into(),
            key_generation: string(bootstrap, "keyGeneration")?,
            catalog_epoch: string(bootstrap, "catalogEpoch")?,
            budget_id: remote.into(),
            incarnation: incarnation.into(),
        };
        if binding.as_ref().is_some_and(|b| b.identity != identity) {
            return Err("RECOVERY_REQUIRED: This budget's remote identity changed; preserve a copy before continuing.".into());
        }
        let expected = binding
            .as_ref()
            .map(|b| b.remote_version.as_str())
            .unwrap_or("0");
        let operation = budgets::new_id();
        let context = json!({"format":"v2","accountId":account,"keyGeneration":identity.key_generation,"budgetId":remote,"incarnation":incarnation,"operationId":operation,"parentVersion":expected});
        let (bytes, payload) = seal(key, &context, &budget)?;
        let mut manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":operation,"kind":if expected=="0" {"create"}else{"update"},"keyGeneration":identity.key_generation,"catalogEpoch":identity.catalog_epoch,"budgetId":remote,"expectedVersion":expected,"payload":payload});
        manifest[if expected == "0" {
            "newIncarnation"
        } else {
            "incarnation"
        }] = json!(incarnation);
        let intent = UploadIntent {
            operation_id: operation,
            identity,
            expected_version: expected.into(),
            local_revision: status.revision,
            candidate: budget,
            manifest: manifest.clone(),
            payload: bytes,
            metadata: payload.meta,
            digest: hash(canonical(&manifest).as_bytes()),
        };
        store.prepare_upload(&intent, &status.token)?;
        Ok((intent, status.token))
    })?;
    let _ = token;
    library.lock().prepare_delivery(
        account,
        &intent.operation_id,
        Some(&entry.id),
        &intent.manifest,
        &intent.payload,
        &intent.metadata,
        &intent.digest,
    )?;
    let receipt = deliver(transport, Some(db), library, account)
        .await?
        .ok_or("The upload was not queued.")?;
    if receipt["outcome"] == "accepted" {
        let head: Head =
            serde_json::from_value(receipt["budget"].clone()).map_err(|e| e.to_string())?;
        observe(library, account, bootstrap, Some(key), &head)?;
    }
    accepted(&receipt)?;
    Ok(receipt)
}

fn merged_intent(
    transport: &Transport<'_>,
    key: &crypto::Key,
    binding: &Binding,
    budget: &Budget,
    local_revision: i64,
) -> Result<UploadIntent> {
    let operation = budgets::new_id();
    let context = json!({"format":"v2","accountId":binding.identity.account_id,"keyGeneration":binding.identity.key_generation,
        "budgetId":binding.identity.budget_id,"incarnation":binding.identity.incarnation,"operationId":operation,"parentVersion":binding.remote_version});
    let (bytes, payload) = seal(key, &context, budget)?;
    let manifest = json!({"accountId":binding.identity.account_id,"installationId":transport.installation,"operationId":operation,"kind":"update",
        "keyGeneration":binding.identity.key_generation,"catalogEpoch":binding.identity.catalog_epoch,"budgetId":binding.identity.budget_id,
        "incarnation":binding.identity.incarnation,"expectedVersion":binding.remote_version,"payload":payload});
    Ok(UploadIntent {
        operation_id: operation,
        identity: binding.identity.clone(),
        expected_version: binding.remote_version.clone(),
        local_revision,
        candidate: budget.clone(),
        payload: bytes,
        metadata: payload.meta,
        digest: hash(canonical(&manifest).as_bytes()),
        manifest,
    })
}

async fn process_budget(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    entry: &budgets::Listing,
    open_clean: bool,
    report: &mut super::sync::Report,
    resolution: Option<(&str, &crate::sync_merge::ReviewedChoices)>,
) -> Result<super::sync::BudgetSync> {
    if let Some(slot) = library.lock().pending_delivery(account)? {
        if slot.local_budget_id.as_deref() == Some(&entry.id) {
            return Ok(report_entry(entry, "error", Some("This upload's outcome is unresolved. Your edits are saved; sync will keep checking its receipt.".into())));
        }
    }
    let remote_id = entry
        .remote_id
        .as_deref()
        .ok_or("Account budget has no remote identity.")?;
    let head = head_for(library, account, remote_id)?;
    let Some(head) = head else {
        if entry.lifecycle != "active" {
            return Ok(report_entry(entry, "trashed", None));
        }
        let known =
            library_api::with_store(db, library, &entry.id, |s| Ok(s.sync_binding()?.is_some()))?;
        if known {
            return Err("RECOVERY_REQUIRED: The account no longer recognizes this budget identity. Your local copy is preserved.".into());
        }
        if bootstrap["entitlement"]["active"] != true {
            return Ok(report_entry(
                entry,
                "subscription_required",
                Some("Your local budget is safe. Renew Sync to upload it.".into()),
            ));
        }
        send_saved(transport, db, library, account, bootstrap, key, entry).await?;
        return Ok(report_entry(entry, "uploaded", None));
    };
    if head.key_generation != string(bootstrap, "keyGeneration")? {
        library
            .lock()
            .quarantine_binding(&entry.id, &json!({"reason":"key_changed","head":head}))?;
        if !entry.missing {
            report.open_changed |= close_removed(db, library, &entry.id)?;
        }
        return Ok(report_entry(entry,"recovery",Some("The account's encryption key changed. Recover this preserved local budget as a new copy.".into())));
    }
    if head.state != "active" {
        if !entry.missing {
            library_api::with_store(db, library, &entry.id, |s| s.set_sync_blocked(true))?;
            report.open_changed |= close_removed(db, library, &entry.id)?;
        }
        return Ok(report_entry(
            entry,
            if head.state == "purged" {
                "purged"
            } else {
                "trashed"
            },
            Some("Removed from this account. Local recovery data is retained.".into()),
        ));
    }
    let jobs = library.lock().jobs()?;
    if jobs.iter().any(|j| j.local_budget_id.as_deref() == Some(&entry.id) && deletion_conflict_applies(j, &head)) {
        return Ok(report_entry(entry, "deletion_conflict", Some("This budget changed on another device. Review the newer version before deleting it.".into())));
    }
    if jobs
        .iter()
        .any(|j| j.local_budget_id.as_deref() == Some(&entry.id) && j.kind == "trash")
    {
        return Ok(report_entry(
            entry,
            "queued",
            Some("Deletion will sync when its pending delivery is resolved.".into()),
        ));
    }
    if entry.availability == "evicted" {
        return Ok(report_entry(entry, "evicted", None));
    }
    if entry.availability == "unavailable" {
        return Err("The local budget file is missing. Its identity is preserved; recover it or explicitly download its cloud copy.".into());
    }
    let desired = identity(account, bootstrap, &head)?;
    if entry.missing || entry.availability == "remote" {
        let bytes = transport.download(bootstrap, &head).await?;
        let budget = decrypt_entry(library, entry, key, account, &head, &bytes)?;
        let (path, root) = {
            let catalog = library.lock();
            (catalog.database(&entry.id)?, catalog.data_dir().to_owned())
        };
        let job = budgets::LifecycleJob {
            operation_id: format!("download-{}", entry.id),
            local_budget_id: Some(entry.id.clone()),
            kind: "download".into(),
            payload: json!({"accountId":account,"remoteId":remote_id}),
            state: "pending".into(),
            receipt: None,
        };
        library.lock().enqueue_job(&job)?;
        std::fs::create_dir_all(path.parent().ok_or("Invalid budget path.")?)
            .map_err(|e| e.to_string())?;
        let mut store = Store::open_budget(&path, &entry.id)?.with_backup_preferences(&root);
        if store.read_recovery()?.is_some() || !store.editor_checkpoints()?.is_empty() {
            return Err("Recover or discard this budget's preserved draft before downloading into its file.".into());
        }
        let status = store.status()?;
        if !status.saved_at.is_empty() && store.sync_binding()?.is_none() {
            return Err("A local file appeared during download without verified ancestry. Preserve it for recovery.".into());
        }
        store.save_sync_v2(
            &budget,
            &status.token,
            &Binding {
                identity: desired,
                remote_version: head.version.clone(),
                acknowledged_local_revision: status.revision,
                base: budget.clone(),
            },
            None,
        )?;
        drop(store);
        let mut catalog = library.lock();
        catalog.activate_binding(&entry.id, account, remote_id, &head.incarnation)?;
        return Ok(report_entry(entry, "downloaded", None));
    }
    // `drafts`: anything unsaved kept in this file, which another incarnation must not replace.
    // `unsafe_editor`: what incoming changes to the same budget wait for, which leaves out a
    // checkpoint whose process has died. That one is a draft to recover, not an open form, and
    // waiting on it would hold this budget's sync in both directions until someone found it.
    let (binding, dirty, drafts, unsafe_editor, open) =
        library_api::with_store(db, library, &entry.id, |s| {
            let unsaved = s.has_unsaved_draft() || s.read_recovery()?.is_some();
            Ok((
                s.sync_binding()?,
                s.sync_dirty()?,
                unsaved || !s.editor_checkpoints()?.is_empty(),
                unsaved || !s.live_editor_checkpoints()?.is_empty(),
                entry.current,
            ))
        })?;
    let Some(binding) = binding else {
        return Err("RECOVERY_REQUIRED: This local file has no verified ancestry for the existing cloud budget. Preserve it as a separate copy.".into());
    };
    let incarnation_changed = binding.identity != desired;
    if !incarnation_changed && entry.incarnation.as_deref() != Some(head.incarnation.as_str()) {
        // The financial DB commit precedes catalog bookkeeping. Repair that second step
        // from verified ancestry after a crash instead of rebuilding an obsolete upload.
        let mut catalog = library.lock();
        catalog.activate_binding(&entry.id, account, remote_id, &head.incarnation)?;
    }
    if incarnation_changed && (dirty || drafts) {
        library_api::with_store(db, library, &entry.id, |s| s.set_sync_blocked(true))?;
        library.lock().quarantine_binding(
            &entry.id,
            &json!({"reason":"incarnation_changed","oldIdentity":binding.identity,"newHead":head}),
        )?;
        report.open_changed |= close_removed(db, library, &entry.id)?;
        observe(library, account, bootstrap, Some(key), &head)?;
        return Ok(report_entry(entry,"recovery",Some("This budget was restored or its account key changed. Recover your local changes as a copy before adopting the new version.".into())));
    }
    if binding.remote_version == head.version && !incarnation_changed {
        // The cloud's copy is the one this device last synced, so it is no newer than this build.
        forget_newer_cloud_copy(library, &entry.id)?;
        if dirty {
            if bootstrap["entitlement"]["active"] != true {
                return Ok(report_entry(
                    entry,
                    "subscription_required",
                    Some("Your local changes are saved. Renew Sync to upload them.".into()),
                ));
            }
            send_saved(transport, db, library, account, bootstrap, key, entry).await?;
            return Ok(report_entry(entry, "uploaded", None));
        }
        return Ok(report_entry(entry, "synced", None));
    }
    if unsafe_editor || (open && !open_clean) {
        return Ok(report_entry(
            entry,
            "waiting",
            Some(
                "Save or finish reviewing your local draft before incoming changes are applied."
                    .into(),
            ),
        ));
    }
    let bytes = transport.download(bootstrap, &head).await?;
    let remote = decrypt_entry(library, entry, key, account, &head, &bytes)?;
    let mut outcome = report_entry(entry, "downloaded", None);
    let mut changed = false;
    let mut upload = false;
    let mut review: Option<Value> = None;
    library_api::with_store(db, library, &entry.id, |store| {
        // Checked again under the store's lock, by the same rule as above: another incarnation
        // waits for every draft, incoming changes only for editors that may still be open.
        let held = if incarnation_changed {
            store.editor_checkpoints()?
        } else {
            store.live_editor_checkpoints()?
        };
        if store.has_unsaved_draft() || store.read_recovery()?.is_some() || !held.is_empty() {
            return Err("Save or recover the local draft before receiving changes.".into());
        }
        let (mut local, status) = store.saved()?;
        for field in crate::store::HEAVY_EXTRAS {
            local.extra.remove(*field);
        }
        let latest = store
            .sync_binding()?
            .ok_or("The local sync ancestry changed during download.")?;
        if latest != binding {
            return Err("The local sync ancestry changed during download; retry sync.".into());
        }
        let new_binding = Binding {
            identity: desired.clone(),
            remote_version: head.version.clone(),
            acknowledged_local_revision: status.revision,
            base: remote.clone(),
        };
        if incarnation_changed {
            store.adopt_sync_v2(&remote, &status.token, &new_binding)?;
            changed = local != remote;
            return Ok(());
        }
        let merged = if let Some((reviewed_token, choices)) = resolution {
            if status.token != reviewed_token {
                return Err("The budget changed while applying the reviewed conflict choices. Review it again.".into());
            }
            crate::sync_merge::merge_reviewed(Some(&binding.base), &local, &remote, choices)?
        } else {
            crate::sync_merge::merge(Some(&binding.base), &local, &remote, &Default::default())?
        };
        let mut merged = merged;
        // The merged budget keeps this file's floor, the cloud copy's schema and what its content
        // needs, whichever version a review kept (plan 5.2, 5.3: no downgrade through a merge):
        // the same budget is sealed, frozen in the upload intent, saved and compared with its base.
        crate::format::raise_to_floor(&mut merged.budget, local.schema_version.max(remote.schema_version));
        if !merged.conflicts.is_empty() {
            outcome.state = "conflict";
            outcome.conflicts = merged.conflicts;
            outcome.notes = merged.notes;
            review = Some(
                json!({"token":status.token,"identity":desired,"version":head.version,"conflicts":outcome.conflicts}),
            );
            return Ok(());
        }
        changed = local != merged.budget;
        upload = merged.budget != remote;
        let intent = if upload {
            Some(merged_intent(
                transport,
                key,
                &new_binding,
                &merged.budget,
                status.revision,
            )?)
        } else {
            None
        };
        if let Some(choice) = resolution.and_then(|(_, choices)| choices.get("budget/validation")) {
            // The chosen version remains current; retain the losing version as the newest
            // restorable backup without immediately pruning it through a second backup.
            if choice.side == "local" { store.backup_sync_version(&remote)?; }
            else { store.backup()?; }
        } else if changed && (!local.accounts.is_empty() || !local.transactions.is_empty()) {
            store.backup()?;
        }
        // Labels or names settled for this device: the cloud's version is kept, verified, as the
        // newest backup before anything is saved or uploaded. A failure leaves both as they were.
        // A review answered for this device (X19: one loan link over another) keeps the cloud's
        // coherent version the same way.
        let recovery = merged.needs_recovery_copy().then(|| merged.recovery_note()).flatten();
        let kept_local = resolution.is_some_and(|(_, choices)| choices.values().any(|c| c.side == "local"));
        if recovery.is_some() || kept_local {
            store.sync_recovery_copy(&remote)?;
        }
        store.save_sync_v2(&merged.budget, &status.token, &new_binding, intent.as_ref())?;
        outcome.notes = merged.notes;
        outcome.notes.extend(recovery);
        outcome.state = if upload { "merged" } else { "downloaded" };
        Ok(())
    })?;
    report.open_changed |= changed && db.store().is_ok_and(|s| s.id() == entry.id);
    if let Some(review) = review {
        let mut catalog = library.lock();
        let mut state = catalog.account_state(account)?;
        if !state["reviews"].is_object() {
            state["reviews"] = json!({});
        }
        outcome.review = Some(review.clone());
        state["reviews"][&entry.id] = review;
        catalog.set_account_state(account, &state)?;
        return Ok(outcome);
    }
    if incarnation_changed {
        let mut catalog = library.lock();
        catalog.activate_binding(&entry.id, account, remote_id, &head.incarnation)?;
    }
    if upload {
        if bootstrap["entitlement"]["active"] == true {
            send_saved(transport, db, library, account, bootstrap, key, entry).await?;
        } else {
            outcome.state = "subscription_required";
            outcome.message = Some(
                "Incoming changes were merged safely. Renew Sync to upload your remaining changes."
                    .into(),
            );
        }
    }
    Ok(outcome)
}

fn deletion_conflict_applies(job: &budgets::LifecycleJob, head: &Head) -> bool {
    job.kind == "deletion_conflict"
        && job.payload["newHead"]["incarnation"] == head.incarnation
        && job.payload["newHead"]["keyGeneration"] == head.key_generation
}
fn deletion_matches_review(job: &budgets::LifecycleJob, head: &Head, bootstrap: &Value) -> bool {
    let reviewed = &job.payload["reviewedHead"];
    reviewed["version"] == head.version
        && reviewed["incarnation"] == head.incarnation
        && reviewed["keyGeneration"] == head.key_generation
        && reviewed["catalogEpoch"] == bootstrap["catalogEpoch"]
}

fn record_deletion_conflict(library: &Library, job: &budgets::LifecycleJob, head: &Head) -> Result<()> {
    let mut catalog = library.lock();
    // If a server CAS already completed this job, retain that immutable receipt. The
    // separate durable review marker also repairs a crash immediately after its receipt.
    if catalog.job(&job.operation_id)?.is_some_and(|j| j.state != "complete") {
        catalog.finish_job(&job.operation_id, &json!({"outcome":"cancelled","code":"deletion_conflict","budget":head}))?;
    }
    let local = job.local_budget_id.as_deref().ok_or("Missing deletion budget.")?;
    let conflict_id = format!("review-{}", job.operation_id);
    if catalog.job(&conflict_id)?.is_none() {
        catalog.enqueue_job(&budgets::LifecycleJob {
            operation_id: conflict_id,
            local_budget_id: Some(local.into()),
            kind: "deletion_conflict".into(),
            payload: json!({"accountId":job.payload["accountId"],"reviewedHead":job.payload["reviewedHead"],"newHead":head}),
            state: "recovery".into(), receipt: None,
        })?;
    }
    catalog.set_entry_status(local, "deletion_conflict")
}
fn interrupted_deletion_review(library: &Library, entry: &budgets::Listing, head: &Head) -> Result<Option<budgets::LifecycleJob>> {
    // Receiving another device's tombstone never creates a local delete intent. A later
    // restored incarnation must follow normal adoption/recovery even if this device once
    // deleted an older incarnation itself.
    if head.state != "active" || entry.incarnation.as_deref() != Some(&head.incarnation) {
        return Ok(None);
    }
    let prior = library.lock().latest_trash_job(&entry.id)?;
    Ok(prior.filter(|job| job.state == "complete" && job.receipt.as_ref().is_some_and(|r|
        matches!(r["code"].as_str(), Some("conflict" | "deletion_conflict")))))
}
async fn drain_lifecycle(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: Option<&crypto::Key>,
) -> Result<()> {
    // A crash after receiving a rejected CAS must preserve the original review, never
    // reconstruct an unreviewed destructive operation against the latest version.
    let pending = library.lock().jobs()?;
    let entries = library.lock().list_all();
    for entry in entries.iter().filter(|e| e.account_id.as_deref() == Some(account) && e.lifecycle == "trashed") {
        if pending.iter().any(|j| j.local_budget_id.as_deref() == Some(&entry.id)
            && matches!(j.kind.as_str(), "trash" | "restore" | "purge" | "deletion_conflict")) { continue; }
        let Some(remote) = entry.remote_id.as_deref() else { continue; };
        let Some(head) = head_for(library, account, remote)? else { continue; };
        let Some(prior) = interrupted_deletion_review(library, entry, &head)? else { continue; };
        record_deletion_conflict(library, &prior, &head)?;
    }
    // A delivery that failed inside the loop below is retried, and its job finished, at the top
    // of a later pass. What that failed attempt reported no longer describes the job.
    {
        let mut catalog = library.lock();
        let mut state = catalog.account_state(account)?;
        if let Some(errors) = state["lifecycleErrors"].as_object_mut() {
            let mut settled = vec![];
            for operation in errors.keys() {
                if catalog.job(operation)?.is_some_and(|job| job.state == "complete" && job.receipt.as_ref().is_some_and(|r|
                    r["outcome"] == "accepted" || matches!(r["code"].as_str(), Some("conflict" | "deletion_conflict")))) {
                    settled.push(operation.clone());
                }
            }
            if !settled.is_empty() {
                errors.retain(|operation, _| !settled.contains(operation));
                catalog.set_account_state(account, &state)?;
            }
        }
    }
    let jobs = library.lock().jobs()?;
    // Only unsubmitted actions are coalesced: a job whose request holds the installation's
    // delivery slot is never finished or superseded here (see the loop below).
    let mut latest = BTreeMap::new();
    for job in &jobs {
        if job.payload["accountId"] == account
            && matches!(job.kind.as_str(), "trash" | "restore" | "purge")
        {
            if let Some(local) = job.local_budget_id.as_deref() {
                latest.insert(local.to_owned(), job.operation_id.clone());
            }
        }
    }
    for job in jobs {
        if job.payload["accountId"] != account
            || !matches!(job.kind.as_str(), "trash" | "restore" | "purge")
        {
            continue;
        }
        // While a delivery is unsettled, because this pass couldn't reach the server for it or
        // an action above just failed, the server's answer for it is unknown and no other
        // sequence can be allocated. Every action waits for a later pass: finishing the slot's
        // own job here (as superseded, or from what the catalog now shows) would record an
        // outcome its real receipt then contradicts, and the slot could never complete.
        if library.lock().pending_delivery(account)?.is_some() {
            break;
        }
        let result: Result<()> = async {
        let local = job
            .local_budget_id
            .as_deref()
            .ok_or("A lifecycle action is missing its local budget.")?;
        if latest.get(local) != Some(&job.operation_id) {
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"cancelled","code":"superseded_before_dispatch"}),
            )?;
            return Ok(());
        }
        let entry = library
            .lock()
            .list_all()
            .into_iter()
            .find(|e| e.id == local)
            .ok_or("The lifecycle budget is missing.")?;
        let remote = entry
            .remote_id
            .as_deref()
            .ok_or("The lifecycle budget has no account identity.")?;
        let head = head_for(library, account, remote)?;
        if job.kind == "restore" && head.as_ref().is_none_or(|h| h.state == "active") {
            let same = head
                .as_ref()
                .is_none_or(|h| entry.incarnation.as_deref() == Some(&h.incarnation));
            if same {
                if !entry.missing {
                    library_api::with_store(db, library, local, |s| s.set_sync_blocked(false))?;
                }
                library.lock().set_lifecycle(local, "active")?;
            }
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"accepted","code":"already_active","budget":head}),
            )?;
            return Ok(());
        }
        if head.is_none() && job.kind == "trash" {
            // A never-uploaded budget can be removed without manufacturing a cloud object.
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"accepted","code":"never_uploaded"}),
            )?;
            return Ok(());
        }
        let head = head.ok_or(
            "The remote budget identity is unknown; preserve the requested lifecycle action.",
        )?;
        if bootstrap["keyGeneration"] != head.key_generation {
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"rejected","code":"invalidated_generation","budget":head}),
            )?;
            return Ok(());
        }
        if (head.state == "trashed" || head.state == "purged") && job.kind == "trash" {
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"accepted","code":"already_trashed","budget":head}),
            )?;
            return Ok(());
        }
        if job.kind == "trash" && entry.incarnation.as_deref() != Some(&head.incarnation) {
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"rejected","code":"incarnation_changed","budget":head}),
            )?;
            return Ok(());
        }
        if job.kind == "restore" && head.state == "purged" {
            library.lock().finish_job(
                &job.operation_id,
                &json!({"outcome":"rejected","code":"gone","budget":head}),
            )?;
            library.lock().set_entry_status(
                local,
                "The retained cloud copy has expired. Recover an available local copy.",
            )?;
            return Ok(());
        }
        if job.kind == "trash" && !deletion_matches_review(&job, &head, bootstrap) {
            record_deletion_conflict(library, &job, &head)?;
            return Ok(());
        }
        let mut manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":job.operation_id,"kind":job.kind,
            "keyGeneration":bootstrap["keyGeneration"],"catalogEpoch":bootstrap["catalogEpoch"],"budgetId":remote,"incarnation":head.incarnation,"expectedVersion":head.version});
        let mut bytes = vec![];
        let mut meta = String::new();
        if job.kind == "restore" {
            if bootstrap["entitlement"]["active"] != true {
                library
                    .lock()
                    .set_entry_status(local, "subscription_required")?;
                return Ok(());
            }
            if head.state != "trashed" {
                return Err("Only a retained trashed budget can be restored.".into());
            }
            let Some(key) = key else {
                library.lock().set_entry_status(local, "locked")?;
                return Ok(());
            };
            let source = transport.download(bootstrap, &head).await?;
            let budget = decrypt(key, account, &head, &source)?;
            let incarnation = budgets::new_id();
            let context = json!({"format":"v2","accountId":account,"keyGeneration":bootstrap["keyGeneration"],"budgetId":remote,"incarnation":incarnation,"operationId":job.operation_id,"parentVersion":head.version});
            let (sealed, payload) = seal(key, &context, &budget)?;
            bytes = sealed;
            meta = payload.meta.clone();
            manifest["newIncarnation"] = json!(incarnation);
            manifest["source"] = json!({"incarnation":head.incarnation,"version":head.version,"sha256":head.payload.as_ref().and_then(|p|p.sha256.as_ref())});
            manifest["payload"] = serde_json::to_value(payload).map_err(|e| e.to_string())?;
        }
        let digest = hash(canonical(&manifest).as_bytes());
        library.lock().prepare_delivery(
            account,
            &job.operation_id,
            None,
            &manifest,
            &bytes,
            &meta,
            &digest,
        )?;
        let receipt = deliver(transport, Some(db), library, account)
            .await?
            .ok_or("Lifecycle delivery disappeared.")?;
        if let Ok(head) = serde_json::from_value::<Head>(receipt["budget"].clone()) {
            observe(library, account, bootstrap, key, &head)?;
        }
        if receipt["outcome"] != "accepted" && receipt["code"] == "conflict" && job.kind == "trash" {
            let latest: Head = serde_json::from_value(receipt["budget"].clone()).map_err(|e| e.to_string())?;
            record_deletion_conflict(library, &job, &latest)?;
            return Ok(());
        }
        accepted(&receipt)?;
        Ok(())
        }.await;
        // Not this action's failure: it stays pending and goes again under the new identity.
        if let Err(error) = &result {
            if installation_replaced(error) { return Err(error.clone()); }
        }
        let mut catalog = library.lock();
        let mut state = catalog.account_state(account)?;
        if !state["lifecycleErrors"].is_object() { state["lifecycleErrors"] = json!({}); }
        if let Err(error) = result {
            state["lifecycleErrors"][&job.operation_id] = json!({"localBudgetId":job.local_budget_id,"message":error});
            if let Some(local) = job.local_budget_id.as_deref() { catalog.set_entry_status(local, "error")?; }
        } else if let Some(errors) = state["lifecycleErrors"].as_object_mut() {
            // A successful newer action also clears failures of earlier completed actions on
            // this budget. Otherwise a repaired lifecycle would remain in attention forever.
            errors.retain(|operation, error| operation != &job.operation_id
                && (job.local_budget_id.is_none() || error["localBudgetId"].as_str() != job.local_budget_id.as_deref()));
        }
        catalog.set_account_state(account, &state)?;
    }
    Ok(())
}

pub async fn run(
    cloud: &Cloud,
    db: &Database,
    library: &Library,
    open_clean: bool,
) -> Result<super::sync::Report> {
    let mut report = super::sync::Report {
        at: now(),
        state: "ok",
        message: None,
        budgets: vec![],
        open_changed: false,
        changed_budgets: None,
        library_version: None,
    };
    let _operation = cloud.sync.operation().await?;
    let mut result = run_inner(cloud, db, library, open_clean, &mut report).await;
    if result.as_ref().is_err_and(|error| installation_replaced(error)) {
        // The new identity is in place and the old one's unanswered request is gone. The pass
        // starts over once, so this wake still uploads what was waiting.
        report.state = "ok";
        report.message = None;
        report.budgets.clear();
        result = run_inner(cloud, db, library, open_clean, &mut report).await;
    }
    if let Err(error) = result {
        report.state = if error.starts_with("OFFLINE:") {
            "offline"
        } else if cloud.token().is_none() {
            "signed_out"
        } else {
            "error"
        };
        report.message = Some(error);
    }
    Ok(cloud.sync.finish(report))
}
pub async fn discover_active(cloud: &Cloud, library: &Library) -> Result<bool> {
    if is_active(cloud, library) {
        return Ok(true);
    }
    if cloud.token().is_none() {
        return Ok(false);
    }
    let _operation = cloud.sync.operation().await?;
    let Some((_, bootstrap)) = probe_bootstrap(cloud, library).await? else { return Ok(false); };
    Ok(bootstrap["protocol"] == 2)
}
async fn run_inner(
    cloud: &Cloud,
    db: &Database,
    library: &Library,
    open_clean: bool,
    report: &mut super::sync::Report,
) -> Result<()> {
    if cloud.token().is_none() {
        report.state = "signed_out";
        return Ok(());
    }
    let (account, transport, mut bootstrap) = connect(cloud, library).await?;
    save_bootstrap(library, &account, &bootstrap)?;
    if bootstrap["protocol"] != 2 {
        return Err("Unlock Sync to activate the account protocol.".into());
    }
    // Receipt repair does not require a current content key or an active subscription.
    let repaired = match deliver(&transport, Some(db), library, &account).await {
        Ok(receipt) => receipt,
        Err(error) if installation_replaced(&error) => return Err(error),
        Err(error) => { report.state = "attention"; report.message = Some(error); None }
    };
    if repaired.as_ref().is_some_and(|r| {
        r["keyGeneration"] != bootstrap["keyGeneration"]
            || r["catalogEpoch"] != bootstrap["catalogEpoch"]
    }) {
        bootstrap = transport.json(Method::GET, "/bootstrap", None).await?;
        save_bootstrap(library, &account, &bootstrap)?;
    }
    let generation = string(&bootstrap, "keyGeneration")?;
    let key = current_key(cloud, &account, &generation, &bootstrap);
    if key.is_some() {
        turn_on_when_held(library, &account)?;
    }
    let mut entry_errors = BTreeMap::new();
    // Before anything reads the catalog: a budget this device is to enroll again must not be
    // judged first by the identity the reset deleted.
    let after_reset = reenroll_after_reset(db, library, &account, &generation, &mut entry_errors)?;
    if !entry_errors.is_empty() { report.state = "attention"; }
    adopt_legacy_bindings(&transport, db, library, &account, &bootstrap, key.is_some()).await?;
    reconcile_catalog(&transport, library, &account, &bootstrap, key.as_ref()).await?;
    // Deletion is catalog metadata: it must invalidate editors even while content is locked.
    let observed = library.lock().list_all();
    for entry in observed
        .into_iter()
        .filter(|e| e.account_id.as_deref() == Some(&account) && !e.missing)
    {
        let head = entry
            .remote_id
            .as_deref()
            .map(|id| head_for(library, &account, id))
            .transpose()?
            .flatten();
        if head.as_ref().is_some_and(|h| h.state != "active") {
            let closed = library_api::with_store(db, library, &entry.id, |s| s.set_sync_blocked(true))
                .and_then(|_| close_removed(db, library, &entry.id));
            match closed {
                Ok(changed) => report.open_changed |= changed,
                Err(error) => { library.lock().set_entry_status(&entry.id,"error")?; entry_errors.insert(entry.id, error); report.state="attention"; }
            }
        }
    }
    let enabled = library.lock().account_state(&account)?["enabled"] == true;
    // Recover a crash after per-budget preparation but before delivery-slot allocation.
    let entries = library.lock().list_all();
    for entry in &entries {
        if entry.account_id.as_deref() != Some(&account) || entry.missing {
            continue;
        }
        let pending = match library_api::with_store(db, library, &entry.id, |s| s.pending_upload()) {
            Ok(pending) => pending,
            Err(error) => { library.lock().set_entry_status(&entry.id,"error")?; entry_errors.insert(entry.id.clone(),error); report.state="attention"; continue; }
        };
        if let Some(intent) = pending {
            if library.lock().pending_delivery(&account)?.is_some() { continue; }
            if bootstrap["entitlement"]["active"] != true || !enabled {
                continue;
            }
            let recovered = async {
                library.lock().prepare_delivery(&account, &intent.operation_id, Some(&entry.id), &intent.manifest, &intent.payload, &intent.metadata, &intent.digest)?;
                deliver(&transport, Some(db), library, &account).await
            }.await;
            if let Err(error) = recovered {
                if installation_replaced(&error) { return Err(error); }
                report.state = "attention"; report.message = Some(error);
            }
        }
    }
    // Trash/purge contain no financial plaintext and remain available with a locked key.
    // Unknown content outcomes above are settled before any lifecycle sequence is allocated;
    // restore alone waits for a key because it must authenticate and re-seal retained content.
    if let Err(error) = drain_lifecycle(&transport, db, library, &account, &bootstrap, key.as_ref()).await {
        if installation_replaced(&error) { return Err(error); }
        report.state = "attention"; report.message = Some(error);
    }
    if key.is_none() {
        if report.state != "attention" { report.state = "locked"; }
        return Ok(());
    }
    let key = key.unwrap();
    // Catalog cursors also advance while locked. Decode cached metadata after unlocking,
    // even when an evicted budget has no subsequent event or download.
    let cached = library.lock().catalog_heads(&account)?;
    let mapped: std::collections::BTreeSet<_> = library
        .lock()
        .list_all()
        .into_iter()
        .filter(|e| e.account_id.as_deref() == Some(&account))
        .filter_map(|e| e.remote_id)
        .collect();
    for cached in cached {
        let head: Head = serde_json::from_value(cached.metadata).map_err(|e| e.to_string())?;
        if head.key_generation == generation {
            if let Some((name, currency)) = metadata(&key, &head) {
                if name != cached.name
                    || currency != cached.currency
                    || !mapped.contains(&head.budget_id)
                {
                    observe(library, &account, &bootstrap, Some(&key), &head)?;
                }
            }
        }
    }
    let account_budgets = account_budget_ids(library, &account, &bootstrap)?;
    // Budgets sync unless someone says otherwise. Without a plan nothing could upload, so
    // nothing is given an identity it can't use.
    if enabled && bootstrap["entitlement"]["active"] == true {
        enroll_local(library, &account, &account_budgets)?;
    }
    let entries = library.lock().list_all();
    let lifecycle_errors = library.lock().account_state(&account)?["lifecycleErrors"].clone();
    for entry in entries {
        let mut outcome = if let Some(error) = entry_errors.remove(&entry.id) {
            report_entry(&entry,"error",Some(error))
        } else if entry.account_id.is_none() {
            report_entry(&entry, "local_only", unlinked_legacy_copy(&entry, &account_budgets))
        } else if entry.account_id.as_deref() != Some(&account) {
            report_entry(
                &entry,
                "signed_out",
                Some("This budget belongs to another account.".into()),
            )
        } else if !enabled && entry.lifecycle == "active" {
            report_entry(&entry, "paused", None)
        } else if after_reset.contains(&entry.id) {
            // Left as it is for this pass (`reenroll_after_reset`).
            report_entry(&entry, if entry.status == "conflict" { "conflict" } else { "queued" }, None)
        } else {
            match process_budget(
                &transport, db, library, &account, &bootstrap, &key, &entry, open_clean, report,
                None,
            )
            .await
            {
                Ok(outcome) => outcome,
                Err(error) if installation_replaced(&error) => return Err(error),
                // A newer UrBudget made the cloud copy or the file: remembered where it was found
                // (`decrypt_entry`, `library_api::open_store`), never written.
                Err(error) if crate::format::is_update_required(&error) => {
                    report.state = "attention";
                    report_entry(&entry, "update_app", Some(error))
                }
                Err(error) => {
                    report.state = "attention";
                    report_entry(
                        &entry,
                        if error.starts_with("OFFLINE:") {
                            "queued"
                        } else {
                            "error"
                        },
                        Some(error),
                    )
                }
            }
        };
        if let Some(error) = lifecycle_errors.as_object().into_iter().flat_map(|e| e.values()).find(|e| e["localBudgetId"] == entry.id) {
            outcome.state = "error";
            outcome.message = error["message"].as_str().map(str::to_owned);
        }
        if matches!(
            outcome.state,
            "conflict" | "recovery" | "error" | "subscription_required" | "deletion_conflict"
        ) {
            report.state = "attention";
        }
        library.lock().set_entry_status(&entry.id, outcome.state)?;
        report.budgets.push(outcome);
    }
    Ok(())
}

/// Legacy IDs may be associated only from the old device's explicit tracking ledger and a
/// verified persisted base in the same key generation. Display names never establish ancestry.
///
/// A copy links while the account's head still continues its v1 history (`legacy_revision`),
/// however often other devices have rewritten that head since the move. It links at the revision
/// this device last synced, and the pass that follows merges what it missed against that base.
/// A copy that can't be shown to continue the head (restored since, or this device's ledger is
/// gone) is never merged by guesswork: it stays on this device, the account's budget arrives
/// beside it, and every pass says so on its row (`unlinked_legacy_copy`).
async fn adopt_legacy_bindings(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    held: bool,
) -> Result<()> {
    let state = library.lock().account_state(account)?;
    if state["legacyAdopted"] == true {
        return Ok(());
    }
    let ledger_path = library.lock().data_dir().join("sync-state.json");
    let ledger: Value = match std::fs::read(ledger_path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Value::Null,
        Err(e) => return Err(e.to_string()),
    };
    let tracked = (ledger["generation"]
        .as_u64()
        .map(|v| v.to_string())
        .as_deref()
        == bootstrap["keyGeneration"].as_str())
    .then(|| ledger["budgets"].as_object().cloned())
    .flatten()
    .unwrap_or_default();
    let candidates: Vec<_> = library
        .lock()
        .list_all()
        .into_iter()
        .filter(|e| e.account_id.is_none() && !e.missing && e.lifecycle == "active")
        .filter(|e| tracked.contains_key(&e.id))
        .collect();
    if !candidates.is_empty() {
        let snapshot = transport.catalog(bootstrap, held).await?;
        let heads: Vec<Head> =
            serde_json::from_value(snapshot["budgets"].clone()).map_err(|e| e.to_string())?;
        for entry in candidates {
            let Some(head) = heads.iter().find(|h| h.budget_id == entry.id) else {
                continue;
            };
            let Some(migrated) = legacy_revision(head) else {
                continue;
            };
            let track = &tracked[&entry.id];
            let tracked_version = track["revision"].as_u64().unwrap_or(0);
            let ack = track["localRevision"].as_i64().unwrap_or(-1);
            let binding = library_api::with_store(db, library, &entry.id, |store| {
                if store.sync_binding()?.is_some() {
                    return Ok(None);
                }
                let base = store.sync_base()?;
                let Some((version, base)) = base.filter(|(version, _)| {
                    tracked_version > 0 && *version >= tracked_version && *version <= migrated
                }) else {
                    return Ok(None);
                };
                Ok(Some(Binding {
                    identity: identity(account, bootstrap, head)?,
                    remote_version: version.to_string(),
                    acknowledged_local_revision: if version == tracked_version {
                        ack
                    } else {
                        -1
                    },
                    base,
                }))
            })?;
            if let Some(binding) = binding {
                library_api::with_store(db, library, &entry.id, |s| s.bind_sync(&binding))?;
                library.lock().associate(
                    &entry.id,
                    account,
                    &head.budget_id,
                    &head.incarnation,
                )?;
            }
        }
    }
    let mut catalog = library.lock();
    let mut state = catalog.account_state(account)?;
    state["legacyAdopted"] = json!(true);
    catalog.set_account_state(account, &state)
}

/// The account's budgets a copy on this device alone may be an unlinked v1 copy of. Protocol 1
/// synced a budget under its local id, and protocol 2 gives every budget it creates a new one
/// (`enroll_created`, `enable`), so a budget kept only here that has the id of one of these is
/// this device's v1 copy of it, and the account's own budget is in the library beside it. That
/// includes copies a device forked before linking could follow a rewritten head.
fn account_budget_ids(library: &Library, account: &str, bootstrap: &Value) -> Result<std::collections::BTreeSet<String>> {
    Ok(library
        .lock()
        .catalog_heads(account)?
        .into_iter()
        .filter(|h| h.state == "active" && bootstrap["keyGeneration"].as_str() == Some(h.key_generation.as_str()))
        .map(|h| h.budget_id)
        .collect())
}
/// What a budget kept only on this device says on its row when it is a v1 copy of one of the
/// account's budgets that couldn't be linked to it (`adopt_legacy_bindings`).
fn unlinked_legacy_copy(entry: &budgets::Listing, account_budgets: &std::collections::BTreeSet<String>) -> Option<String> {
    (entry.account_id.is_none() && entry.lifecycle == "active" && account_budgets.contains(&entry.id)).then(|| {
        t!("Kept on this device only. This copy's history couldn't be matched to the same budget in your account, which is in the library too. Compare the two and keep the one you want.")
    })
}

/// Cancel a stale deletion and open its current incarnation for an explicit new decision.
/// Dirty saved content and raw editor checkpoints retain the normal merge/recovery guards.
pub async fn review_deletion(cloud: &Cloud, db: &Database, library: &Library, id: &str) -> Result<Value> {
    let _operation = cloud.sync.operation().await?;
    let (account, transport, bootstrap) = connect(cloud, library).await?;
    save_bootstrap(library, &account, &bootstrap)?;
    deliver(&transport, Some(db), library, &account).await?;
    let key = read_key(cloud, &account, &string(&bootstrap, "keyGeneration")?)
        .ok_or("Unlock Sync to review the newer budget before deleting it.")?;
    reconcile_catalog(&transport, library, &account, &bootstrap, Some(&key)).await?;
    let entry = library.lock().try_list_all()?.into_iter().find(|e| e.id == id)
        .ok_or("That budget no longer exists.")?;
    if entry.account_id.as_deref() != Some(&account) {
        return Err("Sign in to the account that owns this budget.".into());
    }
    let head = head_for(library, &account, entry.remote_id.as_deref().ok_or("This budget is local-only.")?)?
        .ok_or("The remote budget identity is unavailable. Preserve your local copy.")?;
    if head.state != "active" || entry.incarnation.as_deref() != Some(&head.incarnation)
        || bootstrap["keyGeneration"] != head.key_generation {
        return Err("This budget was removed or restored elsewhere. Use Restore or Recover as a copy to review it safely.".into());
    }
    if !entry.missing {
        let desired = identity(&account, &bootstrap, &head)?;
        library_api::with_store(db, library, id, |store| {
            if store.sync_binding()?.is_some_and(|b| b.identity != desired) {
                return Err("The budget's identity changed. Recover your local changes as a copy.".into());
            }
            store.set_sync_blocked(false)
        })?;
    }
    library.lock().review_deletion(id)?;
    let entry = library.lock().try_list_all()?.into_iter().find(|e| e.id == id)
        .ok_or("That budget no longer exists.")?;
    let mut report = super::sync::Report {
        at: now(), state: "ok", message: None, budgets: vec![], open_changed: false,
        changed_budgets: None, library_version: None,
    };
    let mut outcome = process_budget(&transport, db, library, &account, &bootstrap, &key, &entry, true, &mut report, None).await?;
    if matches!(outcome.state, "evicted" | "cloud_only") {
        // Explicit review, like Open, is permission to hydrate an evicted download.
        let mut download = entry.clone();
        download.availability = "remote".into();
        outcome = process_budget(&transport, db, library, &account, &bootstrap, &key, &download, true, &mut report, None).await?;
    }
    library.lock().set_entry_status(id, outcome.state)?;
    let active = library_api::open_local(db, library, id)?;
    Ok(json!({"library":library_api::snapshot(db,library)?,"active":active,"recoveredId":null}))
}
pub async fn open(cloud: &Cloud, db: &Database, library: &Library, id: &str) -> Result<Value> {
    ensure_download(cloud, db, library, id).await?;
    library_api::open_local(db, library, id)
}
/// Download without persisting a selection or replacing the window's open store.
pub async fn download(cloud: &Cloud, library: &Library, id: &str) -> Result<()> {
    ensure_download(cloud, &Database::new(None), library, id).await
}
async fn ensure_download(cloud: &Cloud, db: &Database, library: &Library, id: &str) -> Result<()> {
    let mut entry = library
        .lock()
        .list_all()
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("That budget no longer exists.")?;
    if entry.lifecycle != "active" {
        return Err("Restore this budget or recover it as a copy before opening it.".into());
    }
    if entry.missing || entry.availability == "evicted" {
        let _operation = cloud.sync.operation().await?;
        let (account, transport, bootstrap) = connect(cloud, library).await?;
        if entry.account_id.as_deref() != Some(&account) {
            return Err("Sign in to the account that owns this budget.".into());
        }
        let key = read_key(cloud, &account, &string(&bootstrap, "keyGeneration")?)
            .ok_or("Enter this account's sync passphrase first.")?;
        reconcile_catalog(&transport, library, &account, &bootstrap, Some(&key)).await?;
        entry.availability = "remote".into();
        let mut report = super::sync::Report {
            at: now(),
            state: "ok",
            message: None,
            budgets: vec![],
            open_changed: false,
            changed_budgets: None,
            library_version: None,
        };
        let outcome = process_budget(
            &transport,
            db,
            library,
            &account,
            &bootstrap,
            &key,
            &entry,
            true,
            &mut report,
            None,
        )
        .await?;
        if !matches!(outcome.state, "downloaded" | "synced" | "uploaded") {
            return Err(outcome
                .message
                .unwrap_or("This budget is not available to open yet.".into()));
        }
    }
    Ok(())
}

fn validate_displayed_review(stored: &Value, displayed: &Value, choices: &crate::sync_merge::Choices) -> Result<()> {
    let stale = "The budget changed since these conflicts were reviewed. Sync again and review the current values.";
    if displayed["token"].as_str().is_none() || displayed["version"].as_str().is_none()
        || displayed["token"] != stored["token"] || displayed["version"] != stored["version"]
        || displayed["identity"] != stored["identity"] { return Err(stale.into()); }
    let shown = displayed["conflicts"].as_array().ok_or(stale)?;
    let current = stored["conflicts"].as_array().ok_or(stale)?;
    let mut keys = std::collections::BTreeSet::new();
    for conflict in shown {
        let key = conflict["key"].as_str().ok_or(stale)?;
        if !keys.insert(key) || conflict["fingerprint"].as_str().is_none()
            || !current.iter().any(|c| c["key"] == key && c["fingerprint"] == conflict["fingerprint"]) {
            return Err(stale.into());
        }
    }
    if shown.is_empty() || choices.iter().any(|(k,v)| !keys.contains(k.as_str()) || !matches!(v.as_str(), "local" | "cloud")) {
        return Err(stale.into());
    }
    Ok(())
}

pub async fn resolve(
    cloud: &Cloud,
    db: &Database,
    library: &Library,
    id: &str,
    keep: &str,
    choices: crate::sync_merge::Choices,
    open_clean: bool,
    displayed_review: Option<Value>,
) -> Result<super::sync::Report> {
    let operation = cloud.sync.operation().await?;
    let (account, transport, bootstrap) = connect(cloud, library).await?;
    deliver(&transport, Some(db), library, &account).await?;
    let key = read_key(cloud, &account, &string(&bootstrap, "keyGeneration")?)
        .ok_or("Enter this account's sync passphrase first.")?;
    reconcile_catalog(&transport, library, &account, &bootstrap, Some(&key)).await?;
    let entry = library
        .lock()
        .list_all()
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("That budget no longer exists.")?;
    let review = library.lock().account_state(&account)?["reviews"][id].clone();
    let head = head_for(
        library,
        &account,
        entry
            .remote_id
            .as_deref()
            .ok_or("This budget is local-only.")?,
    )?
    .ok_or("The cloud budget is unavailable.")?;
    let displayed = displayed_review.ok_or("Review the current conflict values before choosing a resolution.")?;
    validate_displayed_review(&review, &displayed, &choices)?;
    let token = library_api::with_store(db, library, id, |s| Ok(s.status()?.token))?;
    if review["token"] != token
        || review["version"] != head.version
        || review["identity"]
            != serde_json::to_value(identity(&account, &bootstrap, &head)?)
                .map_err(|e| e.to_string())?
    {
        return Err("The budget changed since these conflicts were reviewed. Sync again and review the current values.".into());
    }
    let mut choices = choices;
    if matches!(keep, "local" | "cloud") {
        for conflict in displayed["conflicts"]
            .as_array()
            .ok_or("Review the current conflicts first.")?
        {
            if let Some(key) = conflict["key"].as_str() {
                choices.insert(key.into(), keep.into());
            }
        }
    } else if keep != "merge" {
        return Err("Choose a current conflict resolution.".into());
    }
    let reviewed: crate::sync_merge::ReviewedChoices = displayed["conflicts"]
        .as_array()
        .ok_or("Review the current conflicts first.")?
        .iter()
        .filter_map(|c| {
            let key = c["key"].as_str()?;
            let side = choices.get(key)?;
            let fingerprint = c["fingerprint"].as_str()?;
            Some((
                key.into(),
                crate::sync_merge::ReviewedChoice {
                    side: side.clone(),
                    fingerprint: fingerprint.into(),
                },
            ))
        })
        .collect();
    let mut report = super::sync::Report {
        at: now(),
        state: "ok",
        message: None,
        budgets: vec![],
        open_changed: false,
        changed_budgets: None,
        library_version: None,
    };
    let result = process_budget(
        &transport,
        db,
        library,
        &account,
        &bootstrap,
        &key,
        &entry,
        open_clean,
        &mut report,
        Some((&token, &reviewed)),
    )
    .await;
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(error) => report_entry(&entry, "error", Some(error)),
    };
    report.budgets.push(outcome);
    let changed = report.open_changed;
    drop(operation);
    let mut next = run(cloud, db, library, open_clean).await?;
    next.open_changed |= changed;
    // The second pass cannot erase a committed merge's invalidation or its review notes.
    for prior in report.budgets {
        if let Some(entry) = next.budgets.iter_mut().find(|e| e.id == prior.id) {
            if prior.state != "error" && entry.state == "synced" {
                *entry = prior;
            }
        }
    }
    Ok(cloud.sync.finish(next))
}

#[cfg(test)]
mod deletion_review_tests {
    use super::*;
    #[test]
    fn displayed_conflicts_cannot_be_replaced_or_answer_unseen_keys() {
        let shown=json!({"token":"saved-1","version":"2","identity":{"accountId":"a"},"conflicts":[{"key":"amount","fingerprint":"before"}]});
        assert!(validate_displayed_review(&shown,&shown,&Default::default()).is_ok());
        let mut current=shown.clone(); current["version"]=json!("3"); current["conflicts"][0]["fingerprint"]=json!("after");
        assert!(validate_displayed_review(&current,&shown,&Default::default()).is_err());
        let mut choices=crate::sync_merge::Choices::new(); choices.insert("unseen".into(),"local".into());
        assert!(validate_displayed_review(&shown,&shown,&choices).is_err());
        let mut forged=shown.clone();forged["conflicts"][0]["fingerprint"]=json!("forged");
        assert!(validate_displayed_review(&shown,&forged,&Default::default()).is_err());
    }
    #[test]
    fn oversized_candidates_are_rejected_before_any_sequence_is_allocated() {
        assert!(check_upload_size(MAX_CIPHERTEXT).is_ok());
        assert!(check_upload_size(MAX_CIPHERTEXT+1).unwrap_err().contains("PAYLOAD_TOO_LARGE"));
    }

    #[test]
    fn a_head_continues_its_v1_history_only_in_the_incarnation_the_move_gave_it() {
        let head = |incarnation: &str, format: &str, legacy: Value| -> Head {
            serde_json::from_value(json!({"budgetId":"remote","incarnation":incarnation,"version":"45","keyGeneration":"7","state":"active",
                "payload":{"format":format,"sha256":null,"length":1,"meta":"","context":{}},"updatedSequence":"3","updatedAt":"","deletedAt":null,
                "retainedUntil":null,"device":"","legacy":legacy})).unwrap()
        };
        let origin = json!({"incarnation":"seeded","revision":"42"});
        // Rewritten by other devices since the account moved over: still the same history.
        assert_eq!(legacy_revision(&head("seeded", "v2", origin.clone())), Some(42));
        assert_eq!(legacy_revision(&head("seeded", "legacy-v1", origin.clone())), Some(42));
        // Restored: a new incarnation, which a v1 device's history says nothing about.
        assert_eq!(legacy_revision(&head("restored", "v2", origin)), None);
        // Made on protocol 2.
        assert_eq!(legacy_revision(&head("made-here", "v2", Value::Null)), None);
        // A Worker from before heads recorded their origin: only an untouched head shows it.
        let mut old: Value = serde_json::to_value(head("seeded", "legacy-v1", Value::Null)).unwrap();
        old.as_object_mut().unwrap().remove("legacy");
        assert_eq!(legacy_revision(&serde_json::from_value(old.clone()).unwrap()), Some(45));
        old["payload"]["format"] = json!("v2");
        assert_eq!(legacy_revision(&serde_json::from_value(old).unwrap()), None);
    }
    #[test]
    fn a_budget_kept_here_with_an_account_budgets_id_says_it_wasnt_linked() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library(std::sync::Mutex::new(budgets::Budgets::load(dir.path()).unwrap()));
        let v1_copy = library.lock().create().unwrap();
        let private = library.lock().create().unwrap();
        for (budget, generation, state) in [(v1_copy.as_str(), "7", "active"), ("made-on-v2", "7", "active"), ("old-key", "6", "active"), ("gone", "7", "trashed")] {
            library.lock().observe_catalog(&budgets::CatalogHead {
                account_id:"account".into(), key_generation:generation.into(), catalog_epoch:"epoch".into(),
                budget_id:budget.into(), incarnation:"seeded".into(), version:"43".into(), state:state.into(),
                name:"Budget".into(), currency:"SAR".into(), metadata:json!({}),
            }).unwrap();
        }
        let ids = account_budget_ids(&library, "account", &json!({"keyGeneration":"7"})).unwrap();
        assert_eq!(ids.iter().map(String::as_str).collect::<Vec<_>>(), [v1_copy.as_str(), "made-on-v2"]);
        let entries = library.lock().list_all();
        let row = |id: &str| unlinked_legacy_copy(entries.iter().find(|e| e.id == id).unwrap(), &ids);
        assert!(row(&v1_copy).is_some_and(|m| m.starts_with("Kept on this device only.")));
        assert_eq!(row(&private), None);
    }
    #[test]
    fn remote_tombstones_and_restores_cannot_manufacture_local_delete_intent() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library(std::sync::Mutex::new(budgets::Budgets::load(dir.path()).unwrap()));
        let id = library.lock().observe_catalog(&budgets::CatalogHead {
            account_id:"account".into(), key_generation:"1".into(), catalog_epoch:"epoch".into(),
            budget_id:"remote".into(), incarnation:"original".into(), version:"2".into(), state:"trashed".into(),
            name:"Remote budget".into(), currency:"SAR".into(), metadata:json!({}),
        }).unwrap();
        let entry = library.lock().try_list_all().unwrap().remove(0);
        let mut head = Head {
            budget_id:"remote".into(), incarnation:"original".into(), version:"3".into(), key_generation:"1".into(),
            state:"active".into(), payload:None, updated_sequence:"3".into(),updated_at:now(),deleted_at:None,retained_until:None,device:"peer".into(),
            legacy:None,
        };
        assert!(interrupted_deletion_review(&library,&entry,&head).unwrap().is_none(), "observed remote tombstones are not local delete intents");
        let job = budgets::LifecycleJob {
            operation_id:"local-trash".into(),local_budget_id:Some(id),kind:"trash".into(),
            payload:json!({"accountId":"account"}),state:"pending".into(),receipt:None,
        };
        library.lock().enqueue_job(&job).unwrap();
        library.lock().finish_job(&job.operation_id,&json!({"outcome":"rejected","code":"conflict"})).unwrap();
        assert_eq!(interrupted_deletion_review(&library,&entry,&head).unwrap().unwrap().operation_id,job.operation_id,
            "a crash after rejected local CAS still restores its review marker");
        let conflict = budgets::LifecycleJob {
            kind:"deletion_conflict".into(), payload:json!({"newHead":head}), ..job.clone()
        };
        assert!(deletion_conflict_applies(&conflict,&head));
        head.incarnation="restored".into();
        assert!(!deletion_conflict_applies(&conflict,&head), "a persisted review marker cannot block a later restore");
        assert!(interrupted_deletion_review(&library,&entry,&head).unwrap().is_none(),
            "an older local delete cannot block a later restored incarnation");
    }
}
#[cfg(test)]
mod newer_cloud_copy_tests {
    use super::*;

    /// Plan 5.4 (review A2-F1): the sync pass that finds a cloud copy only a newer UrBudget reads
    /// marks the budget, and the budget open in this session stops writing at once; the pass that
    /// reads the cloud's copy again (after this app's update) lets it be edited again.
    #[test]
    fn a_cloud_copy_from_a_newer_app_holds_the_budget_until_this_build_reads_one() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        let call = |method: &str, p: Value| crate::block_on(runtime.dispatch(method, p));
        let id = call("create_budget", json!({"budget": urbudget_core::test_support::sample()})).unwrap();
        let id = id.as_str().unwrap().to_owned();
        call("library_open", json!({"id": id})).unwrap();
        let entry = runtime.library.lock().list_all().into_iter().find(|e| e.id == id).unwrap();
        let key: crypto::Key = [7; 32];
        let context = json!({"format":"v2","accountId":"account","keyGeneration":"7","budgetId":"remote","incarnation":"first"});
        let sealed = |budget: &Budget| {
            let (bytes, payload) = seal(&key, &context, budget).unwrap();
            let head = Head {
                budget_id: "remote".into(), incarnation: "first".into(), version: "9".into(), key_generation: "7".into(),
                state: "active".into(), payload: Some(payload), updated_sequence: "9".into(), updated_at: now(),
                deleted_at: None, retained_until: None, device: "newer-phone".into(), legacy: None,
            };
            (head, bytes)
        };
        let save = |name: &str| {
            let loaded = call("load_budget", json!({})).unwrap();
            let mut budget = loaded["budget"].clone();
            budget["name"] = json!(name);
            call("save_budget", json!({"budget": budget, "expectedToken": loaded["token"]}))
        };

        let mut newer = urbudget_core::test_support::sample();
        newer.schema_version = crate::format::MAX_BUDGET_SCHEMA + 1;
        let (head, bytes) = sealed(&newer);
        let refused = decrypt_entry(&runtime.library, &entry, &key, "account", &head, &bytes).unwrap_err();
        assert!(crate::format::is_update_required(&refused), "{refused}");
        assert!(runtime.library.lock().cloud_update_required(&id).unwrap());
        let stale = save("Edited on a stale copy").unwrap_err();
        assert!(crate::format::is_update_required(&stale), "{stale}");

        // Another failure leaves the mark as it is.
        let (head, _) = sealed(&urbudget_core::test_support::sample());
        assert!(decrypt_entry(&runtime.library, &entry, &key, "account", &head, b"damaged").is_err());
        assert!(runtime.library.lock().cloud_update_required(&id).unwrap());

        // Updated, this build reads the cloud's copy: the budget is editable again.
        let (head, bytes) = sealed(&urbudget_core::test_support::sample());
        decrypt_entry(&runtime.library, &entry, &key, "account", &head, &bytes).unwrap();
        assert!(!runtime.library.lock().update_required(&id).unwrap());
        save("Edited after the update").unwrap();
    }
}
