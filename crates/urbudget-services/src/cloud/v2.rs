//! Account-wide automatic snapshot sync. A durable installation delivery slot owns every
//! request until a terminal server receipt has been acknowledged locally.
mod sharing;
mod device_list;
pub(crate) mod withdrawal;
use super::{crypto, Cloud, Session};
use crate::t;
use crate::{budgets, domain::Budget, library_api, store::Store, Database, Library};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use reqwest::Method;
pub use urbudget_sync_transport::{canonical,Head,Payload,LegacyOrigin};
use urbudget_sync_transport::{HELD,held_value,string,Mutation};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use urbudget_core::sync_storage::{Binding, OwnRecord, RemoteIdentity, SyncProbe, UploadIntent, Writers, WriterState};

type Result<T> = std::result::Result<T, String>;

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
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

#[cfg(test)]
mod transport_tests;

pub(super) struct Auth<'a> {
    cloud: &'a Cloud,
    session: Session,
}
impl urbudget_sync_transport::Authentication for Auth<'_> {
    fn request(&self, method: Method, path: &str) -> Result<reqwest::RequestBuilder> {
        let describe = path == "/bootstrap" || path.starts_with("/catalog/") || path == "/installations/synced"
            || (method == Method::POST && path == "/installations");
        self.cloud
            .for_session(
                &self.session,
                self.cloud
                    .client
                    .request(method, format!("{}/api/v2/sync{path}", super::site())),
            )
            .map(|request| if describe { device_list::identify(request) } else { request })
            .map_err(String::from)
    }
    fn check(&self) -> Result<()> {
        self.cloud
            .check_session(&self.session)
            .map_err(String::from)
    }
    fn failure(&self, status: u16, body: Value) -> String {
        let mut error = super::failure_body(status, body);
        if status == 404 && error.code == "error" {
            error.code = "not_found".into();
        }
        if error.status == 401 {
            self.cloud.forget_session(&self.session);
        }
        format!("{}: {}", error.code, error.message)
    }
}

pub(super) struct Transport<'a>(urbudget_sync_transport::Client<Auth<'a>>);
impl<'a> std::ops::Deref for Transport<'a> {
    type Target = urbudget_sync_transport::Client<Auth<'a>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<'a> Transport<'a> {
    pub(super) fn new(cloud: &'a Cloud, installation: String) -> Result<Self> {
        let session = cloud.session().map_err(String::from)?;
        Ok(Self(urbudget_sync_transport::Client {
            auth: Auth { cloud, session },
            installation,
        }))
    }
}

mod read;

fn key_service(account: &str, generation: &str) -> String {
    super::service(&format!("com.urbudget.sync-v2.{account}.{generation}"))
}
pub(super) fn read_key(cloud: &Cloud, account: &str, generation: &str) -> Option<crypto::Key> {
    find_key(&cloud.v2_keys, account, generation)
}
/// A second process can lock sync. The vault refreshes a changed file, so consult
/// it before every use. Memory is authoritative only on a device with no vault.
pub(super) fn find_key(keys: &super::HeldKeys, account: &str, generation: &str) -> Option<crypto::Key> {
    if super::vault::store().is_some() {
        let raw = super::vault::read(&key_service(account, generation))?;
        return BASE64.decode(raw).ok()?.try_into().ok();
    }
    keys.lock().unwrap_or_else(|e| e.into_inner()).get(&(account.to_owned(), generation.to_owned())).copied()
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
pub(crate) fn shared_unlocked(cloud:&Cloud,account:&str,library:&Library)->bool{
    cloud.selected_account().as_deref()==Some(account) && cloud.token().is_some() && library.lock().account_state(account).ok()
        .is_some_and(|state|held_key(cloud,account,&state["bootstrap"]).is_some())
}
pub(super) fn held_key(cloud: &Cloud, account: &str, bootstrap: &Value) -> Option<crypto::Key> {
    let generation = bootstrap["keyGeneration"].as_str()?;
    let key = if bootstrap["protocol"] == 2 {
        current_key(cloud, account, generation, bootstrap)
    } else {
        cloud.sync.key()
    };
    verified_key(key, bootstrap)
}

/// Closes the open budget when whoever is signed in now may not read it: someone signed out, or
/// locked sync, with a budget open that another person shares with them.
pub(crate) fn close_unreadable(db: &Database, library: &Library) -> Result<bool> {
    db.close_matching(&mut library.lock(), |store| Ok(store.require_resource_reader().is_err()))
}

pub async fn household(cloud: &Cloud, db: &Database, library: &Library, params: &Value) -> Result<Value> {
    let _operation = cloud.sync.operation().await?;
    sharing::panel::load(cloud, db, library, params).await
}

/// The shared budgets this account is in, or something it does to one (`sharing::command`).
pub async fn resources(cloud: &Cloud, db: &Database, library: &Library, command: Option<&Value>) -> Result<Value> {
    let _operation = cloud.sync.operation().await?;
    if let Some(command) = command {
        return sharing::command(cloud, db, library, command).await;
    }
    let (_, transport, bootstrap) = connect(cloud, library).await?;
    transport.read_json(transport.scoped(Method::GET, "/sharing/resources", &bootstrap)?).await
}

/// The devices that sync with the signed-in account, this one first, then the most recently
/// seen. The last successful pass is distinct from catalog contact. A device that registered
/// before the server kept names has none until its next sync. A name is
/// never an identity. A reinstall may have the same name as the old one.
pub async fn devices(cloud: &Cloud, library: &Library) -> Result<Value> {
    let account = cloud.selected_account().ok_or_else(|| t!("Sign in to your UrBudget account first."))?;
    let mine = library.lock().account_state(&account)?["installationId"].as_str().unwrap_or_default().to_owned();
    let listed = Transport::new(cloud, String::new())?.json(Method::GET, "/installations", None).await?;
    let mut devices: Vec<Value> = listed["installations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| device_list::row(row, &mine))
        .collect();
    devices.sort_by(|a, b| {
        let key = |d: &Value| (d["current"] != true, std::cmp::Reverse(d["lastSeenAt"].as_str().unwrap_or_default().to_owned()));
        key(a).cmp(&key(b))
    });
    Ok(json!({ "devices": devices }))
}

/// Retire a registration. Neither its session nor local key is revoked.
/// The server checks for an in-flight write in the retirement transaction.
pub async fn remove_device(cloud: &Cloud, library: &Library, id: &str) -> Result<Value> {
    if id.is_empty() || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("Invalid sync device.".into());
    }
    let _operation = cloud.sync.operation().await?;
    let (account, transport, bootstrap) = connect(cloud, library).await?;
    if id == transport.installation {
        return Err(t!("You can't remove this device from here."));
    }
    if cloud.selected_account().as_deref() != Some(account.as_str())
        || held_key(cloud, &account, &bootstrap).is_none() {
        return Err(t!("Unlock sync on this device first."));
    }
    let answer = transport.json(Method::DELETE, &format!("/installations/{id}"), None).await?;
    if answer["installationId"] != id || answer["status"] != "retired" {
        return Err("Incomplete device removal response.".into());
    }
    super::live::signal(cloud);
    Ok(Value::Null)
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

pub(super) fn is_active(cloud: &Cloud, library: &Library) -> Result<bool> {
    let Some(account) = cloud.selected_account() else { return Ok(false) };
    Ok(library.lock().account_state(&account)?["protocol"] == 2)
}
/// Status describes persisted work now, rather than the last successful HTTP attempt.
pub(super) fn decorate_status(cloud: &Cloud, catalog: &budgets::Budgets, status: &mut super::sync::Status) {
    describe(cloud, catalog, status);
    // What waits to be delivered keeps its error with its code, and the last pass may have spoken
    // another language.
    status.last = status.last.take().map(super::sync::Report::told);
}
/// A budget shared with an account that was signed in here before. The library leaves it out
/// (`library_api::leave_out_others`), so sync says nothing of it either: counted, it would keep
/// "Sync paused" up for whoever is signed in now, with nothing they could do about it.
fn someone_elses(entry: &budgets::Listing, account: &str) -> bool {
    entry.account_id.as_deref() != Some(account) && entry.closed == Some(urbudget_core::gate::Answer::SignIn)
}
fn describe(cloud: &Cloud, catalog: &budgets::Budgets, status: &mut super::sync::Status) {
    let Some(account) = cloud.selected_account() else {
        return;
    };
    let state = match catalog.account_state(&account) {
        Ok(state) => state,
        Err(error) => { status.last = Some(super::sync::Report::new("error", Some(error))); return; }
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
    status.unlocked = cloud.token().is_some() && state["bootstrap"]["keyGeneration"]
        .as_str()
        .is_some_and(|generation| read_key(cloud, &account, generation).is_some());
    status.protocol = 2;
    status.enabled = state["enabled"] == true;
    status.reset_elsewhere = !status.unlocked && cloud.token().is_some() && state[RESET_ELSEWHERE] == true;
    let entries = match catalog.try_list_all() {
        Ok(entries) => entries,
        Err(error) => { status.last = Some(super::sync::Report::new("error", Some(error))); return; }
    };
    let mut last = status.last.clone().unwrap_or_else(|| super::sync::Report::new("ok", None));
    let mut rows = Vec::with_capacity(entries.len());
    let retrying = state["blockedDelivery"]["message"].as_str()
        .is_some_and(|message| failure_state(message) != "attention");
    for entry in entries.into_iter().filter(|entry| !someone_elses(entry, &account)) {
        let prior = last.budgets.iter().find(|r| r.id == entry.id).cloned();
        let blocked = state["blockedDelivery"]["localBudgetId"].as_str() == Some(entry.id.as_str());
        let phase = if blocked && retrying {
            "queued"
        } else if blocked || entry.status == "error" {
            "error"
        } else if entry.lifecycle == "trashed" && entry.status == "waiting" {
            // An interrupted cancellation from this or a pre-upgrade pass.
            "queued"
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
        } else if entry.pending || entry.status == "queued" {
            // A partial incoming page also leaves work queued, even if
            // this device has made no edits of its own.
            match entry.status.as_str() {
                "subscription_required" => "subscription_required",
                "waiting" => "waiting",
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
    if rows.iter().any(|r| matches!(r.state, "error" | "recovery" | "subscription_required")) {
        last.state = "attention";
    } else if rows
        .iter()
        .any(|r| r.state == "queued" || r.state == "waiting")
    {
        last.state = "waiting";
        // Report the queue's actual blocker. A device still on the old app
        // no longer holds every save, and a server upgrade is a separate wait.
        if last.message.is_none() {
            last.message = rows.iter().filter(|r| r.state == "queued").find_map(|r| r.message.clone());
        }
    } else if !status.unlocked {
        last.state = if cloud.token().is_none() {
            "signed_out"
        } else {
            "locked"
        };
    }
    if state["blockedDelivery"].is_object() && !retrying {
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
const TOO_LARGE: &str = "PAYLOAD_TOO_LARGE: This budget exceeds the 50 MiB sync limit. Your edits are saved on this device; reduce the budget before syncing it.";
fn check_upload_size(length: usize) -> Result<()> {
    if length > MAX_CIPHERTEXT {
        Err(TOO_LARGE.into())
    } else { Ok(()) }
}
mod publish;
#[cfg(feature = "test-support")]
pub use publish::memo_comparison;
mod conversion;
#[cfg(test)]
mod qualification;

#[cfg(test)]
fn seal(
    key: &crypto::Key,
    context: &Value,
    budget: &Budget,
    parent: Option<&Budget>,
) -> Result<(Vec<u8>, Payload)> {
    let mut light = budget.clone();
    for field in crate::store::HEAVY_EXTRAS {
        light.extra.remove(*field);
    }
    let plain=super::sync::encode_budget(2,&light,parent)?;
    seal_page(key, context, budget, &plain)
}

fn seal_page(key:&crypto::Key,context:&Value,budget:&Budget,plain:&[u8])->Result<(Vec<u8>,Payload)> {
    let bytes = crypto::seal(&*sharing::purpose(key,context,false)?, &aad(context, false), plain)?;
    check_upload_size(bytes.len())?;
    let meta = BASE64.encode(crypto::seal(
        &*sharing::purpose(key,context,true)?,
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

fn unpack_page(key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<Vec<u8>> {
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
        if !sharing::matches(context,head,account)
        {
            return Err("The downloaded payload belongs to a different budget identity.".into());
        }
        crypto::open(&*sharing::purpose(key,context,false)?, &aad(context, false), bytes)?
    } else if payload.format == "legacy-v1" {
        crypto::open(
            key,
            format!("urbudget:budget:{}", head.budget_id).as_bytes(),
            bytes,
        )?
    } else {
        return Err("UPDATE_REQUIRED: This budget uses a newer encrypted format.".into());
    };
    sharing::limits::unpack(context, &plain)
}

fn open_page(key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice(&unpack_page(key, account, head, bytes)?).map_err(|e| e.to_string())
}

// The encrypted context commits to the previous version. The stream reader
// supplies the content cursor (already adjusted for trash), even for history.
fn check_parent(context: &Value, cursor: u64) -> Result<()> {
    let parent = cursor.checked_sub(1).ok_or("Invalid content version.")?;
    if context["parentVersion"] != parent.to_string() {
        return Err("The encrypted content does not belong at this version.".into());
    }
    Ok(())
}

fn check_effect_format(format: Option<u64>) -> Result<()> {
    match format {
        Some(10) => Ok(()),
        Some(11..) => Err(crate::format::update_required()),
        _ => Err("Invalid effect page format.".into()),
    }
}

fn decrypt(key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<(Budget, Value)> {
    let raw = unpack_page(key, account, head, bytes)?;
    if let Some(payload) = head.payload.as_ref() {
        if matches!(payload.context["writer"].as_str(), Some("effects-base-1")) {
            check_parent(&payload.context, urbudget_core::sync_storage::decimal(&head.version)?)?;
        }
    }
    // Avoid a second object graph for the register. Keep the compatibility
    // reader for older envelopes and its update-required error precedence.
    #[derive(serde::Deserialize)]
    struct Current {
        format: u64,
        budget: Budget,
        writers: Value,
    }
    if head.payload.as_ref().is_some_and(|p| p.context["writer"] == "effects-base-1") {
        if let Ok(page) = serde_json::from_slice::<Current>(&raw) {
            if page.format != 10 || !page.writers.is_object()
                || page.budget.schema_version > crate::format::MAX_BUDGET_SCHEMA
            {
                return Err("UPDATE_REQUIRED: Update UrBudget to open this budget.".into());
            }
            drop(raw);
            return checked_checkpoint(page.budget, page.writers, page.format);
        }
    }
    decode_checkpoint(head, serde_json::from_slice(&raw).map_err(|e| e.to_string())?)
}

fn decode_checkpoint(head:&Head, mut envelope:Value) -> Result<(Budget,Value)> {
    let writer = head.payload.as_ref().and_then(|p| p.context.get("writer"));
    let supported = match writer {
        Some(w) if w == "effects-base-1" => envelope["format"] == 10 && envelope["writers"].is_object(),
        Some(_) => false,
        None => envelope["format"]
            .as_u64()
            .is_some_and(|v| (1..=4).contains(&v)),
    };
    if !supported
        || envelope["budget"]["schemaVersion"].as_u64().unwrap_or(0)
            > crate::format::MAX_BUDGET_SCHEMA as u64
    {
        return Err("UPDATE_REQUIRED: Update UrBudget to open this budget.".into());
    }
    let budget: Budget =
        serde_json::from_value(envelope["budget"].take()).map_err(|e| e.to_string())?;
    checked_checkpoint(budget, envelope.get_mut("writers").map(Value::take).unwrap_or_default(), envelope["format"].as_u64().unwrap_or_default())
}

fn checked_checkpoint(budget: Budget, writers: Value, format: u64) -> Result<(Budget, Value)> {
    crate::domain::validate(&budget)?;
    crate::format::check_checkpoint(&budget, format)?;
    Ok((budget, writers))
}

/// `decrypt` of a library budget's cloud copy. One only a newer UrBudget reads is remembered for
/// the budget, which keeps the copy on this device as it is, across restarts (plan 5.4); one this
/// build reads again lets the budget be edited again.
#[cfg(test)]
fn decrypt_entry(library: &Library, entry: &budgets::Listing, key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<(Budget, Value)> {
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
/// `None` only for a device not known to be on protocol 2, when the server has no v2 routes or
/// can't be reached; a known v2 account gets the error. Nothing falls back to protocol 1, whose
/// client is gone: callers say why nothing synced (`sync::not_on_v2`).
pub(super) async fn probe_bootstrap(cloud: &Cloud, library: &Library) -> Result<Option<(String, Value)>> {
    let mut transport = Transport::new(cloud, String::new())?;
    if let Some(account) = cloud.selected_account() {
        let state = library.lock().account_state(&account)?;
        if let Some(installation) = state["installationId"].as_str() {
            transport.0.installation = installation.to_owned();
        }
    }
    let bootstrap = match transport.json(Method::GET, "/bootstrap", None).await {
        Ok(value) => value,
        Err(error) if !is_active(cloud, library)?
            && (error.starts_with("not_found:") || error.starts_with("OFFLINE:")) => return Ok(None),
        Err(error) => return Err(error),
    };
    let account = string(&bootstrap, "accountId")?;
    cloud.backfill_account_id(&transport.auth.session, &account)?;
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

/// Reserve before the first incompatible transaction. The server acknowledges
/// one specific private head without changing its format. No store or library
/// lock spans network I/O. A failed or lost reply never commits a local edit.
pub(crate) async fn reserve_upgrade(cloud: &Cloud, library: &Library, local: &str) -> Result<RemoteIdentity> {
    let _operation = cloud.sync.operation().await?;
    let unavailable = || t!("The new sync isn't available for this account yet. Try again later.");
    let entry = library.lock().sync_entry(local)?.ok_or_else(unavailable)?;
    let (account, transport, bootstrap) = connect(cloud, library).await?;
    let generation = string(&bootstrap, "keyGeneration")?;
    if entry.account_id.as_ref() != Some(&account) || bootstrap["publicationPaused"] == true
        || (bootstrap["budgetUpgrades"] != 1 && bootstrap["effects"] != true)
        || current_key(cloud, &account, &generation, &bootstrap).is_none()
    {
        return Err(unavailable());
    }
    let wanted = RemoteIdentity {
        account_id: account,
        key_generation: generation,
        catalog_epoch: string(&bootstrap,"catalogEpoch")?,
        budget_id: entry.remote_id.ok_or_else(unavailable)?,
        incarnation: entry.incarnation.ok_or_else(unavailable)?,
    };
    let request = transport.scoped(Method::POST, "/upgrade/reserve", &bootstrap)?
        .json(&json!({"budgetId":wanted.budget_id,"incarnation":wanted.incarnation}));
    let response = transport.read_json(request).await.map_err(|_| unavailable())?;
    if serde_json::from_value::<RemoteIdentity>(response).ok().as_ref() != Some(&wanted) {
        return Err(unavailable());
    }
    Ok(wanted)
}

fn save_bootstrap(library: &Library, account: &str, bootstrap: &Value) -> Result<()> {
    let mut library = library.lock();
    let mut state = library.account_state(account)?;
    withdrawal::before_bootstrap(&library, account, &state["bootstrap"], bootstrap)?;
    state["protocol"] = bootstrap["protocol"].clone();
    state["bootstrap"] = bootstrap.clone();
    if let Some(kept) = state["bootstrap"].as_object_mut() {
        // Read anew each time, and checked against the last one seen (`sharing::ensure`).
        kept.remove("trust");
    }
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
fn replace_installation(transport: &Transport<'_>, db: &Database, library: &Library, account: &str) -> Result<bool> {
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
            library_api::with_store(db, library, local, settle)?;
        }
    }
    library.lock().replace_installation(account, &slot)?;
    if slot.manifest.get("key").is_some() {
        // A passphrase change that was never answered: its key was only for that request.
        let pending = format!("pending-{}", slot.operation_id);
        let _ = super::vault::delete(&key_service(account, &pending));
        transport.auth.cloud.v2_keys.lock().unwrap_or_else(|e| e.into_inner()).remove(&(account.into(), pending));
    }
    if let Some(local) = slot.local_budget_id.as_deref() {
        let _ = library_api::with_store(db, library, local, |s| s.forget_completed_upload(&slot.operation_id));
    }
    Ok(true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    New,
    Resume,
    Reset,
}

/// Recover the one global delivery slot before making any other mutation. The operation's
/// body and ciphertext are read from durable storage, never re-encrypted on a retry.
async fn deliver(transport: &Transport<'_>, db: &Database, library: &Library, account: &str) -> Result<Option<Value>> {
    resolve_delivery(transport, db, library, account, Delivery::New).await
}

// Reset must be able to close an old slot without unlocking or resending it.
async fn resolve_delivery(transport: &Transport<'_>, db: &Database, library: &Library, account: &str, mode: Delivery) -> Result<Option<Value>> {
    let mut result = deliver_inner(transport, db, library, account, mode).await;
    if result.as_ref().is_err_and(|error| matches!(error.split(':').next(), Some("stale_sequence" | "sequence_reused" | "installation_retired"))) {
        // If the slot can't be let go of safely, the server's own error stands.
        if replace_installation(transport, db, library, account).unwrap_or(false) {
            result = Err(format!("{INSTALLATION_REPLACED} {}", t!("This device's sync data was restored from a backup or copied from another device. It syncs under a new identity now, and changes not yet uploaded are kept.")));
        }
    }
    let mut catalog = library.lock();
    let mut state = catalog.account_state(account)?;
    match &result {
        Ok(_) => { if let Some(object) = state.as_object_mut() { object.remove("blockedDelivery"); object.remove("receiptProbe"); } }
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

fn failure_state(error: &str) -> &'static str {
    if rate_limited(error) { "waiting" }
    else if error.starts_with("OFFLINE:") { "offline" }
    else { "attention" }
}

// Keep a permanent error visible when another budget is only waiting
// for the connection. A lost response is never a terminal job failure.
fn report_failure(report: &mut super::sync::Report, error: String) {
    let state = failure_state(&error);
    if state == "attention" || (report.state != "attention" && !(report.state == "offline" && state == "waiting")) {
        report.state = state;
        report.message = Some(error);
    }
}

fn rate_limited(error: &str) -> bool {
    error.starts_with("rate_limited:")
}

fn prepare_backoff(bootstrap: &Value) -> Option<&str> {
    bootstrap["prepareRetryAt"].as_str().filter(|until| {
        chrono::DateTime::parse_from_rfc3339(until).is_ok_and(|at| at > chrono::Utc::now())
    })
}

// A prepare limit only fences new writes. A lost commit reply can be settled
// through the read endpoint, even while locked. Bound checks for the same
// uncertain outcome across notifications, failed requests and restarts.
async fn receipt_during_backoff(
    transport: &Transport<'_>,
    library: &Library,
    slot: &budgets::DeliverySlot,
    until: &str,
) -> Result<Value> {
    let limited = || format!("rate_limited: Saved changes will retry after {until}.");
    {
        let mut catalog = library.lock();
        let mut state = catalog.account_state(&slot.account_id)?;
        let probe = &state["receiptProbe"];
        let now = chrono::Utc::now().timestamp();
        if probe["operationId"] == slot.operation_id && probe["window"] == until
            && probe["at"].as_i64().is_some_and(|at| (0..30).contains(&now.saturating_sub(at)))
        {
            return Err(limited());
        }
        state["receiptProbe"] = json!({"operationId":slot.operation_id,"window":until,"at":now});
        catalog.set_account_state(&slot.account_id, &state)?;
    }
    installation_receipt(transport, slot).await?.ok_or_else(limited)
}

// A read can settle a lost commit even while new content is disabled.
// Never call prepare, send a blob or retry a commit to find out.
async fn installation_receipt(transport: &Transport<'_>, slot: &budgets::DeliverySlot) -> Result<Option<Value>> {
    let status = transport.json(Method::GET,
        &format!("/installations/{}/receipt", transport.installation), None).await?;
    if status["installationId"] != slot.installation_id {
        return Err("The sync receipt belongs to another installation.".into());
    }
    if status["lastSequence"] != slot.sequence || !status["receipt"].is_object() {
        return Ok(None);
    }
    // The normal delivery path verifies the complete receipt before writing anything.
    Ok(Some(json!({"state":"terminal","receipt":status["receipt"]})))
}

/// Sync decisions for budget content. Lifecycle metadata and receipt reads
/// remain possible while the device is paused. The operation lock serializes
/// changes to the device preference with the pass that uses this policy.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ContentAccess { Paused, Locked, ReadOnly, Publish }

impl ContentAccess {
    fn for_account(state: &Value, bootstrap: &Value, unlocked: bool) -> Self {
        if state["enabled"] != true { Self::Paused }
        else if !unlocked { Self::Locked }
        else if bootstrap["entitlement"]["active"] != true { Self::ReadOnly }
        else { Self::Publish }
    }

    fn hold(self) -> Option<&'static str> {
        match self {
            Self::Paused => Some("paused"),
            Self::Locked => Some("locked"),
            Self::ReadOnly => Some("subscription_required"),
            Self::Publish => None,
        }
    }

    /// A budget with other people in it syncs on its owner's plan.
    fn for_budget(self, head: Option<&Head>) -> Self {
        if self == Self::ReadOnly && head.and_then(|h| h.access.as_ref()).is_some_and(|a| a.role != "owner" || a.rotating == 1) { Self::Publish } else { self }
    }
}

/// The version an accepted write became. Only a private budget's receipt has its whole head.
fn accepted_version(receipt:&Value)->Result<String>{
    let version=match (receipt["acceptedVersion"].as_str(),receipt["budget"]["version"].as_str()){
        (Some(a),Some(b)) if a!=b=>return Err("Conflicting receipt versions.".into()),
        (Some(v),_)|(_,Some(v))=>v,
        _=>return Err("Missing accepted version.".into()),
    };
    urbudget_core::sync_storage::decimal(version)?;
    Ok(version.to_owned())
}
#[test]
fn accepted_version_survives_promotion(){
    assert_eq!(accepted_version(&json!({"budget":{"version":"3"}})).unwrap(),"3");
    assert_eq!(accepted_version(&json!({"budget":null,"acceptedVersion":"3"})).unwrap(),"3");
    assert!(accepted_version(&json!({"budget":{"version":"2"},"acceptedVersion":"3"})).is_err());
    assert!(accepted_version(&json!({})).is_err());
}

// Only a retry needs to discover whether a previous attempt committed or
// lost permission. A failed read leaves the slot intact and cannot fall
// through to uploading its bytes. The ordinary receipt path validates all
// outcomes before recording them, even while locked or after withdrawal.
async fn resume_resource(
    transport: &Transport<'_>,
    slot: &budgets::DeliverySlot,
    bootstrap: &Value,
) -> Result<Option<Value>> {
    if let Some(status) = installation_receipt(transport, slot).await? {
        return Ok(Some(status));
    }
    let resource = &slot.manifest["resource"];
    if resource["epoch"] == 0 { return Ok(None); }
    let id = &slot.manifest["budgetId"];
    let head = scoped_head(transport, bootstrap, id).await?;
    let access = &head["access"];
    if ["grant", "writeRevision", "roster", "epoch"].iter().any(|field| access[*field] != resource[*field]) {
        return cancel_slot(transport, slot).await.map(Some);
    }
    Ok(None)
}

/// Resolve just this alias without advancing the account's event cursor.
async fn scoped_head(transport: &Transport<'_>, bootstrap: &Value, id: &Value) -> Result<Value> {
    let current = transport.read_json(
        transport.scoped(Method::POST, "/budgets/status", bootstrap)?
            .json(&json!({"ids":[id]})),
    ).await?;
    let status = &current["budgets"][0];
    if current["catalogEpoch"] != bootstrap["catalogEpoch"]
        || current["keyGeneration"] != bootstrap["keyGeneration"]
        || status["budgetId"] != *id
        || current["budgets"].as_array().map(Vec::len) != Some(1)
    {
        return Err("Incomplete status response.".into());
    }
    if status.get("head").is_none() || !status["hold"].is_null()
        || (!status["head"].is_null() && status["head"]["budgetId"] != *id)
    {
        return Err("Incomplete resource status".into());
    }
    Ok(status["head"].clone())
}

async fn cancel_slot(transport: &Transport<'_>, slot: &budgets::DeliverySlot) -> Result<Value> {
    transport.json(Method::POST, &format!("/mutations/{}/cancel", slot.sequence),
        Some(json!({"digest":slot.digest,"manifest":slot.manifest}))).await
}

async fn deliver_inner(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    mode: Delivery,
) -> Result<Option<Value>> {
    let Some(mut slot) = library.lock().pending_delivery(account)? else {
        return Ok(None);
    };
    if slot.account_id != account || slot.installation_id != transport.installation {
        return Err("The pending upload belongs to another installation. Preserve this library for recovery.".into());
    }
    let mutation=Mutation {
        sequence:&slot.sequence, digest:&slot.digest,
        manifest:&slot.manifest,operation_id:&slot.operation_id,
    };
    let receipt = if let Some(mut receipt) = slot.receipt.clone() {
        // Older versions could freeze a resource receipt before validating
        // its edit evidence. Repair only that evidence, never the outcome.
        mutation.verify(account, &receipt)?;
        if receipt["outcome"] == "accepted" && slot.manifest["resource"].is_object()
            && Store::verify_edit_receipts(&slot.manifest, &receipt).is_err()
        {
            let current = installation_receipt(transport, &slot).await?
                .ok_or("Missing evidence for the recorded upload.")?;
            let fresh = &current["receipt"];
            mutation.verify(account, fresh)?;
            if fresh["outcome"] != "accepted" || accepted_version(fresh)? != accepted_version(&receipt)? {
                return Err("The terminal upload outcome changed.".into());
            }
            for field in ["edits", "editProofs"] {
                if let Some(value) = fresh.get(field) { receipt[field] = value.clone(); }
            }
        }
        receipt
    } else {
        let (obsolete, removed, held, blocked) = {
            let catalog = library.lock();
            let state = catalog.account_state(account)?;
            let content = matches!(slot.manifest["kind"].as_str(),
                Some("create" | "update" | "restore" | "convertLegacy"));
            let obsolete = content && state["bootstrap"]["protocol"] == 2
                && (state["bootstrap"]["keyGeneration"] != slot.manifest["keyGeneration"]
                    || state["bootstrap"]["catalogEpoch"] != slot.manifest["catalogEpoch"]);
            let removed = match slot.local_budget_id.as_deref() {
                Some(id) => catalog.lifecycle(id)?.as_deref() != Some("active"),
                None => false,
            };
            // Every content send, including a retry of already encrypted bytes,
            // needs the currently selected account and its current key. Receipt
            // lookup and cancellation never authorize a new content commit.
            let bootstrap = &state["bootstrap"];
            let cloud = transport.auth.cloud;
            let held = content && (cloud.selected_account().as_deref() != Some(account)
                || bootstrap["accountId"] != account
                || match ContentAccess::for_account(&state, bootstrap, held_key(cloud, account, bootstrap).is_some()) {
                    ContentAccess::Publish=>false,ContentAccess::ReadOnly=>!slot.manifest["resource"].is_object(),_=>true
                });
            let paused_write = bootstrap["sharedWritesPaused"] == true
                && slot.manifest["kind"] == "update" && slot.manifest["resource"].is_object()
                && slot.manifest["resource"]["wraps"].is_null();
            (obsolete || paused_write || (mode == Delivery::Reset && content), removed, held, prepare_backoff(bootstrap).map(str::to_owned))
        };
        let resume = !obsolete && !removed && mode == Delivery::Resume && slot.manifest["resource"].is_object();
        let recovered = if let Some(until) = blocked.as_deref().filter(|_| !obsolete && !removed) {
            Some(receipt_during_backoff(transport, library, &slot, until).await?)
        } else if resume {
            let bootstrap = library.lock().account_state(account)?["bootstrap"].take();
            resume_resource(transport, &slot, &bootstrap).await?
        } else { None };
        let prepared = if obsolete || removed {
            cancel_slot(transport, &slot).await?
        } else if let Some(terminal) = recovered {
            terminal
        } else if held {
            if resume { return Ok(None) }
            let Some(terminal) = installation_receipt(transport, &slot).await? else {
                return Ok(None);
            };
            terminal
        } else {
            transport.prepare(&mutation, &super::device_name()).await?
        };
        transport.finish(&mutation, &prepared, std::mem::take(&mut slot.payload)).await?
    };
    mutation.verify(account,&receipt)?;
    drop(slot.payload);
    if receipt["outcome"] == "accepted" {
        Store::verify_edit_receipts(&slot.manifest, &receipt)?;
        if slot.local_budget_id.is_some() { accepted_version(&receipt)?; }
    }
    library
        .lock()
        .record_delivery_receipt(account, &slot.sequence, &slot.digest, &receipt)?;
    if let Some(local) = slot.local_budget_id.as_deref() {
        let accepted = if receipt["outcome"] == "accepted" {
            Some(accepted_version(&receipt)?)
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
        // A second connection would advance data_version behind the open editor.
        library_api::with_store(db, library, local, acknowledge)?;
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
                transport.auth.cloud,
                account,
                &format!("pending-{}", slot.operation_id),
            )
            .ok_or("Unlock the pending passphrase change before completing sync.")?;
            store_key(transport.auth.cloud, account, &generation, key)?;
            if receipt["kind"] == "keyReset" {
                if slot.manifest["expectedProtocol"] == 1 {
                    // The accepted reset already invalidated the old generation.
                    // Redundant local key cleanup must never trigger another reset.
                    let _ = transport.auth.cloud.sync.forget();
                }
                if let Some(old) = slot.manifest["keyGeneration"]
                    .as_str()
                    .filter(|old| *old != generation)
                {
                    super::vault::delete(&key_service(account, old))?;
                    transport
                        .auth.cloud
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
            .auth.cloud
            .v2_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(account.into(), format!("pending-{}", slot.operation_id)));
    }
    if let Some(local) = slot.local_budget_id.as_deref() {
        library_api::with_store(db, library, local, |s| {
            s.forget_completed_upload(&slot.operation_id)
        })?;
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
        return Err(pending_secret_needed());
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

// Registration creates the first catalog epoch. Only fill that missing
// precondition, never retarget a reset if another device changed the key.
fn registered_reset_epoch(before: &Value, current: &Value) -> Result<String> {
    if current["activationEnabled"] != true || current["protocol"] != 1
        || ["accountId", "keyGeneration", "check"].iter().any(|&k| current[k] != before[k])
    {
        return Err(key_changed());
    }
    string(current, "catalogEpoch")
}

/// An unmigrated account can only change through a v2 control while
/// activation is enabled. There is no legacy key or budget write fallback.
fn set_up_on_v2(bootstrap: &Value) -> bool {
    bootstrap["protocol"] == 2 || bootstrap["activationEnabled"] == true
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
    db: &Database,
    library: &Library,
    passphrase: Option<&str>,
    reset: bool,
) -> Result<Option<Value>> {
    try_unlock(cloud, db, library, passphrase.map_or(Secret::Generate, Secret::Passphrase), reset).await
}

/// Moves a protocol-1 account to protocol 2 with the key this device saved for protocol 1, or
/// unlocks one another device already moved. `Ok(None)` when urbudget.app doesn't accept moves.
pub async fn try_saved_key(cloud: &Cloud, db: &Database, library: &Library) -> Result<Option<Value>> {
    try_unlock(cloud, db, library, Secret::Saved, false).await
}

/// `try_saved_key` inside a sync pass, which already holds the sync operation.
pub(super) async fn move_with_saved_key(cloud: &Cloud, db: &Database, library: &Library) -> Result<()> {
    setup_once(cloud, db, library, Secret::Saved, false,None).await.map(|_| ())
}

/// `Ok(None)` when this account doesn't go through protocol 2 here (`set_up_on_v2`).
pub(super) async fn try_unlock(
    cloud: &Cloud,
    db: &Database,
    library: &Library,
    secret: Secret<'_>,
    reset: bool,
) -> Result<Option<Value>> {
    unlock_confirmed(cloud,db,library,secret,reset,None).await
}
pub(super) async fn unlock_confirmed(cloud:&Cloud,db:&Database,library:&Library,secret:Secret<'_>,reset:bool,close_owned:Option<&str>)->Result<Option<Value>>{
    let _operation = cloud.sync.operation().await?;
    let done = match setup_once(cloud, db, library, secret, reset,close_owned).await {
        // A restored data folder unlocks under its new identity in the same attempt.
        Err(error) if installation_replaced(&error) => setup_once(cloud, db, library, secret, reset,close_owned).await,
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
    db: &Database,
    library: &Library,
    secret: Secret<'_>,
    reset: bool,
    close_owned: Option<&str>,
) -> Result<Option<(Value, bool)>> {
    // No answer, for an account not known here to be on protocol 2: said as before protocol 1
    // went, in the app's language.
    let (account, bootstrap) = probe_bootstrap(cloud, library).await?.ok_or_else(super::told::offline)?;
    if !set_up_on_v2(&bootstrap) { return Ok(None); }
    let (account, transport, mut bootstrap) = connect_bootstrap(cloud, library, account, bootstrap).await?;
    if let Secret::Passphrase(passphrase) = secret {
        if passphrase.chars().count() < 8 {
            return Err(t!("Use a passphrase of at least 8 characters."));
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
                return Err(pending_secret_needed());
            };
            store_key(cloud, &account, &service, key)?;
            owes_code = generating && finished_with.is_none();
            true
        } else {
            false
        };
        let receipt = match resolve_delivery(&transport, db, library, &account, if reset { Delivery::Reset } else { Delivery::Resume }).await {
            Ok(None) if !reset && !pending_key_verified && bootstrap["keyGeneration"].is_string() => Value::Null,
            // A still-unpublished content edit cannot prevent unlocking an
            // existing key. Keep its immutable slot for automatic retry.
            Err(e) if !reset && !pending_key_verified && bootstrap["protocol"] == 2
                && matches!(slot.manifest["kind"].as_str(), Some("create" | "update" | "trash" | "restore" | "purge" | "convertLegacy"))
                && bootstrap["keyGeneration"].is_string() && rate_limited(&e) => Value::Null,
            other => other?.ok_or("The pending key operation disappeared before its outcome was confirmed.")?,
        };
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
    if reset && bootstrap["protocol"] == 1 && bootstrap["catalogEpoch"].is_null() {
        let current = transport.json(Method::GET, "/bootstrap", None).await?;
        bootstrap["catalogEpoch"] = json!(registered_reset_epoch(&bootstrap, &current)?);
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
                Secret::Passphrase(_) => t!("That isn't the sync passphrase for this account."),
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
        if reset && !created {
            if let Some(owned) = close_owned { manifest["closeOwned"] = json!(owned); }
        }
        if created || reset {
            if super::vault::store().is_none() {
                return Err(t!("This device can't keep the sync key safely, so sync can't be set up or reset here."));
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
        let receipt = deliver(&transport, db, library, &account)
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
    fn first_registration_must_not_retarget_a_reset() {
        let before = json!({"accountId":"a","protocol":1,"activationEnabled":true,"keyGeneration":"7","check":"old"});
        let mut current = before.clone();
        current["catalogEpoch"] = json!("epoch");
        assert_eq!(registered_reset_epoch(&before, &current).unwrap(), "epoch");
        for (field, changed) in [
            ("accountId", json!("b")), ("protocol", json!(2)), ("keyGeneration", json!("8")),
            ("check", json!("other")), ("activationEnabled", json!(false)), ("catalogEpoch", Value::Null),
        ] {
            let mut raced = current.clone();
            raced[field] = changed;
            assert!(registered_reset_epoch(&before, &raced).is_err(), "{field}");
        }
    }

    #[test]
    fn an_explicit_legacy_reset_uses_one_generation_bound_control() {
        let b=json!({"protocol":1,"activationEnabled":true,"keyGeneration":"7","catalogEpoch":"epoch"});
        assert!(set_up_on_v2(&b));
        assert!(!set_up_on_v2(&json!({"protocol":1,"activationEnabled":false})));
        assert!(set_up_on_v2(&json!({"protocol":2,"activationEnabled":false})));
        let m=control_manifest("account","device","operation",&b,false,true);
        assert_eq!(m["kind"],"keyReset");
        assert_eq!(m["expectedProtocol"],1);
        assert_eq!(m["keyGeneration"],"7");
        assert_eq!(m["catalogEpoch"],"epoch");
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
    let raw = crypto::open(&*sharing::purpose(key,&payload.context,true).ok()?, &associated, &bytes).ok()?;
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
    let names = key.and_then(|key| sharing::content(key, bootstrap, head).ok()).and_then(|key|metadata(&key, head));
    library.lock().observe_catalog_json(
        account,
        &head.key_generation,
        &string(bootstrap, "catalogEpoch")?,
        &serde_json::to_value(head).map_err(|e| e.to_string())?,
        names.as_ref().map(|v| v.0.as_str()),
        names.as_ref().map(|v| v.1.as_str()),
    )
}

/// What the server could say about a budget, and this build understand, when the list was read.
/// Later changes only add to a list read on the same terms. An app that was updated, or a server
/// that learned something new, starts from the whole list again.
fn catalog_terms(bootstrap: &Value) -> Value {
    json!({"identities": bootstrap["budgetIdentities"], "sharing": !crate::format::COMPATIBILITY_RELEASE && bootstrap["sharing"] == true, "resources": 1})
}

/// Brings this device's list of the account's budgets, and what the account may do with each, up
/// to date. Answers whether the open budget was closed.
async fn reconcile_catalog(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: Option<&crypto::Key>,
) -> Result<bool> {
    let state = library.lock().account_state(account)?;
    let mut heads_by_id=BTreeMap::<String,Head>::new();
    let mut withdrawn=Vec::<String>::new();
    let mut refresh=std::collections::BTreeSet::<String>::new();
    let mut held = std::collections::BTreeSet::new();
    if let Some(previous) = state["resourceHolds"].as_array() {
        refresh.extend(previous.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    let same_epoch = state["cursorEpoch"] == bootstrap["catalogEpoch"];
    let terms = catalog_terms(bootstrap);
    let mut cursor = state["cursor"]
        .as_str()
        .filter(|_| same_epoch && state["catalogTerms"] == terms)
        .map(str::to_owned);
    if let Some(after) = cursor.clone() {
        let query = transport
            .scoped(Method::GET, "/catalog/changes", bootstrap)?
            .header(HELD, held_value(key.is_some()))
            .query(&[("after", after)]);
        match transport.read_json(query).await {
            Ok(mut page) => {
                let through = string(&page, "through")?;
                loop {
                    if page["catalogEpoch"] != bootstrap["catalogEpoch"]
                        || page["keyGeneration"] != bootstrap["keyGeneration"]
                    {
                        return Err("The catalog scope changed; restart reconciliation.".into());
                    }
                    if page["events"].as_array().is_some_and(|events|events.iter().any(|e|e["type"]=="refresh")){
                        cursor=None;
                        heads_by_id.clear();
                        break;
                    }
                    let mut position=urbudget_core::sync_storage::decimal(cursor.as_deref().ok_or("Missing cursor")?)?;
                    if page["through"]!=through {return Err("Invalid catalog bound".into())}
                    for event in page["events"]
                        .as_array()
                        .ok_or("Invalid catalog event page.")?
                    {
                        position=position.checked_add(1).ok_or("Invalid cursor")?;
                        if event["sequence"]!=position.to_string(){return Err("Invalid catalog sequence".into())}
                        if event["type"]=="access"{
                            refresh.insert(string(event,"budgetId")?);
                        }else if event["type"] == "budget" {
                            let head: Head = serde_json::from_value(event["head"].clone())
                                .map_err(|e| e.to_string())?;
                            heads_by_id.insert(head.budget_id.clone(),head);
                        } else {
                            return Err("The catalog was reset; refresh its bootstrap.".into());
                        }
                    }
                    let next = string(&page, "cursor")?;
                    if position.to_string()!=next || position>urbudget_core::sync_storage::decimal(&through)?
                        || (page["hasMore"]==true)!=(next!=through){return Err("Invalid catalog page boundary".into())}
                    if page["hasMore"] != true {
                        cursor = Some(next);
                        break;
                    }
                    if cursor.as_deref() == Some(&next) {
                        return Err("The catalog cursor did not advance.".into());
                    }
                    cursor = Some(next.clone());
                    page = transport
                        .read_json(
                            transport
                                .scoped(Method::GET, "/catalog/changes", bootstrap)?
                                .header(HELD, held_value(key.is_some()))
                                .query(&[("after", next), ("through", through.clone())]),
                        )
                        .await?;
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
            heads_by_id.insert(head.budget_id.clone(),head.clone());
        }
        // A missing active-snapshot entry is never evidence of deletion. Query its identity.
        let known: Vec<_> = library
            .lock()
            .mapped_remote_ids(account)?
            .into_iter()
            .filter(|id| !present.contains(id))
            .collect();
        refresh.extend(known);
        // Trash is part of the unified library even on a newly installed device.
        let mut after = String::new();
        loop {
            let page: Value = transport
                .read_json(
                    transport
                        .scoped(Method::GET, "/trash", bootstrap)?
                        .query(&[("after", &after)]),
                )
                .await?;
            if page["catalogEpoch"] != bootstrap["catalogEpoch"] {
                return Err("The trash catalog changed during download.".into());
            }
            for raw in page["budgets"].as_array().ok_or("Invalid trash page.")? {
                let head: Head = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
                heads_by_id.insert(head.budget_id.clone(),head);
            }
            match page["next"].as_str() {
                Some(next) if next > after.as_str() => after = next.into(),
                Some(_) => return Err("The trash cursor did not advance.".into()),
                None => break,
            }
        }
        cursor = Some(string(&snapshot, "highwater")?);
    }
        for ids in refresh.into_iter().collect::<Vec<_>>().chunks(100) {
            let response: Value = transport
                .read_json(
                    transport
                        .scoped(Method::POST, "/budgets/status", bootstrap)?
                        .json(&json!({"ids":ids})),
                )
                .await?;
            if response["catalogEpoch"] != bootstrap["catalogEpoch"] {
                return Err("The catalog changed during identity reconciliation.".into());
            }
            if response["keyGeneration"]!=bootstrap["keyGeneration"] || response["budgets"].as_array().map(Vec::len)!=Some(ids.len()){
                return Err("Incomplete status response.".into())
            }
            for (expected,status) in ids.iter().zip(response["budgets"]
                .as_array()
                .ok_or("Invalid budget status response.")?)
            {
                if status["budgetId"]!=*expected{return Err("Unrequested status".into())}
                if status["hold"] == "key" {
                    // Keep local work and retry this alias on the next pass,
                    // even after the recipient cursor has advanced.
                    heads_by_id.remove(expected);
                    held.insert(expected.clone());
                    continue;
                }
                if status.get("head").is_none() || !status["hold"].is_null() {
                    return Err("Incomplete resource status".into());
                }
                if status["head"].is_null(){
                    heads_by_id.remove(expected);
                    // Someone else's budget this account is out of, or its own handed over. One it
                    // owned before a reset is kept like any other budget from before one.
                    if library.lock().cached_catalog_head(account,expected)?
                        .is_some_and(|h|h["access"].is_object() && (same_epoch || h["access"]["role"]!="owner")){
                        withdrawn.push(expected.clone());
                    }
                }else{
                    let head: Head = serde_json::from_value(status["head"].clone())
                        .map_err(|e| e.to_string())?;
                    if &head.budget_id!=expected{return Err("Mismatched resource".into())}
                    heads_by_id.insert(head.budget_id.clone(),head);
                }
            }
        }
    let mut observations=Vec::new();
    for head in heads_by_id.values(){
        if bootstrap["keyGeneration"]!=head.key_generation{return Err("Catalog generation mismatch".into())}
        let (name,currency)=key.and_then(|key|sharing::content(key,bootstrap,head).ok()).and_then(|k|metadata(&k,head))
            .unwrap_or_else(||("Budget".into(),String::new()));
        observations.push(budgets::CatalogHead{account_id:account.into(),key_generation:head.key_generation.clone(),
            catalog_epoch:string(bootstrap,"catalogEpoch")?,budget_id:head.budget_id.clone(),incarnation:head.incarnation.clone(),
            version:head.version.clone(),state:head.state.clone(),name,currency,metadata:json!(head)});
    }
    let recovery_key = if crate::vault::store().is_none() { verified_key(key.copied(), bootstrap) } else { None };
    let closed = sharing::settle(db, library, account, &heads_by_id, &mut withdrawn, &mut held, recovery_key.as_ref())?;
    observations.retain(|head| !held.contains(&head.budget_id));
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
    if !held.is_empty() {
        state["resourceHolds"] = json!(held);
    } else if let Some(object) = state.as_object_mut() {
        object.remove("resourceHolds");
    }
    state["catalogTerms"] = terms;
    state["cursor"] = json!(cursor);
    state["cursorEpoch"] = bootstrap["catalogEpoch"].clone();
    library.commit_catalog(account,&state,&observations,&withdrawn)?;
    if let (Some(epoch), Some(pos)) = (state["cursorEpoch"].as_str(), state["cursor"].as_str().and_then(|c| c.parse().ok())) {
        transport.auth.cloud.live.observed(account, epoch, pos);
    }
    Ok(closed)
}

/// In an account's saved state: sync was reset on another device, and this one hasn't the new key.
const RESET_ELSEWHERE: &str = "resetElsewhere";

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
        let entries = library.lock().sync_entries()?;
        for entry in entries.iter().filter(|e| {
            e.account_id.as_deref() == Some(account) && e.lifecycle == "active" && e.availability == "local" && !e.missing
        }) {
            // What the account shared is its own again. What others shared with it isn't.
            if entry.access.as_ref().is_some_and(|access| access.role != "owner") {
                continue;
            }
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
                    || store.update_held()?
                    || store.sync_blocked()?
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
            state: "active".into(), payload: None, updated_sequence: "1".into(), updated_at: super::super::sync::now(), deleted_at: None, retained_until: None,
            device: "this".into(), legacy: None, budget_uid: None, access: None,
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
            writers: Default::default(),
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

/// Whether a budget is one of the app's samples, which stay on their device.
fn is_sample(budget: &Budget) -> bool {
    // A sample from before the phone apps marked theirs is known the way those apps know it
    // (android SampleBudget.kt): by the account and the purchase every such sample has.
    let older = budget.accounts.iter().any(|account| account.id == "sample-checking")
        && budget.transactions.iter().any(|transaction| transaction.id == "sample-market");
    older || budget.extra.get("sample").is_some_and(|sample| sample.is_object() || sample == true)
}

/// Whether the account's own budgets sync here: it's on, and the account isn't known to have no
/// plan for them (`bootstrap` is the server's last answer). A guest needs none for a budget
/// someone shares, and their own then stay on the device, not marked as failing to sync, until a
/// pass finds a plan and takes them in.
fn takes_private(state: &Value) -> bool {
    state["enabled"] == true && state["protocol"] == 2 && state["bootstrap"]["entitlement"]["active"] != false
}

/// Budgets sync unless someone says otherwise: every budget kept on this device with no
/// account joins the signed-in account, as a new budget there, once sync is on and unlocked.
/// Left alone are:
/// - a budget the person chose to keep on this device (`Budgets::device_only`);
/// - the app's samples and unbound preview files above the release floor;
/// - one that belongs to another account, which never moves by itself;
/// - a copy of a budget the account already has under the same id (`known`), whose row says to
///   compare the two (`unlinked_legacy_copy`);
/// - one that can't be read.
/// Nothing is matched by name or content: a budget this device made apart from the account's
/// becomes a second budget there, for the person to keep or remove. Returns how many joined.
fn enroll_local(library: &Library, account: &str, known: &std::collections::BTreeSet<String>) -> Result<usize> {
    let mut library = library.lock();
    if !takes_private(&library.account_state(account)?) {
        return Ok(0);
    }
    let mut joined = 0;
    for entry in library.sync_entries()? {
        if entry.account_id.is_some() || entry.lifecycle != "active" || entry.availability != "local" || entry.missing {
            continue;
        }
        if known.contains(&entry.id) || library.device_only(&entry.id)? {
            continue;
        }
        let ordinary = crate::store::Store::open_budget(std::path::Path::new(&entry.path), &entry.id)
            .and_then(|mut store| store.saved())
            .is_ok_and(|(budget, _)| !is_sample(&budget) && crate::format::check_new_private(&budget).is_ok());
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
        library.create_device_only()
    } else {
        // Validate before reserving a library row.
        crate::format::check_new_private(budget)?;
        create_owned(cloud, library)
    }
}
pub fn create_owned(cloud: &Cloud, library: &mut budgets::Budgets) -> Result<String> {
    if let Some(account) = cloud.selected_account() {
        if takes_private(&library.account_state(&account)?) {
            return library.create_owned(Some(&account));
        }
    }
    library.create_owned(None)
}
pub fn enable(
    cloud: &Cloud,
    library: &Library,
    enabled: bool,
    ids: &[String],
) -> Result<super::Status> {
    let account = cloud
        .selected_account()
        .ok_or_else(|| t!("Sign in to your UrBudget account first."))?;
    let mut library = library.lock();
    let mut state = library.account_state(&account)?;
    if state["protocol"] != 2 {
        return Err(t!("Unlock sync on this device first."));
    }
    // Validate the entire selection before enabling sync or changing any
    // binding. A newer local recovery copy must never join as a stuck upload.
    if enabled && crate::format::COMPATIBILITY_RELEASE {
        for id in ids {
            let entry = library.sync_entry(id)?.ok_or_else(|| t!("That budget no longer exists."))?;
            if entry.account_id.is_none() {
                let access = Store::read_only(std::path::Path::new(&entry.path), id, false)?;
                if access.update_required {
                    return Err(crate::format::update_required());
                }
                crate::format::check_authoring(crate::format::DEFAULT_BUDGET_SCHEMA, access.schema)?;
            }
        }
    }
    state["enabled"] = json!(enabled);
    library.set_account_state(&account, &state)?;
    if enabled {
        for id in ids {
            let entry = library
                .sync_entry(id)?
                .ok_or_else(|| t!("That budget no longer exists."))?;
            if entry.account_id.is_some() {
                if entry.account_id.as_deref() != Some(&account) {
                    return Err(t!("This budget belongs to another account."));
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
        notes: vec![],
        notice_token: None,
    }
}
fn close_removed(db: &Database, library: &Library, id: &str) -> Result<bool> {
    db.close_matching(&mut library.lock(), |store| {
        if store.id() != id { return Ok(false) }
        // Editor checkpoints remain in the retained database.
        store.set_sync_blocked(true)?;
        Ok(true)
    })
}

// Stable across batching and operation retries. The content tag stays opaque
// even for low-entropy actions such as toggling a status.
fn edit_proof(key: &crypto::Key, budget: &str, incarnation: &str, edit: &Value) -> String {
    use hmac::{Hmac, Mac};
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("fixed-size account key");
    // A reversal's authored intent is its target. Its before-values may
    // change when the target executes at another position before acceptance.
    let bound;
    let edit = if let Some(target) = edit["reverseOf"].as_str() {
        bound = json!({"actionId":edit["actionId"],"reverseOf":target});
        &bound
    } else { edit };
    mac.update(canonical(&json!(["urbudget-edit-v1", budget, incarnation, edit])).as_bytes());
    BASE64.encode(mac.finalize().into_bytes())
}

async fn covered_edits(
    transport: &Transport<'_>,
    key: &crypto::Key,
    head: &Head,
    bootstrap: &Value,
    pending: Value,
) -> Result<Vec<String>> {
    let keys=head.access.as_ref().map(|_|sharing::Keys::open(key,bootstrap)).transpose()?;
    let mut delivered = Vec::new();
    for page in pending
        .as_array()
        .ok_or("Invalid local journal")?
        .chunks(512)
    {
        let ids: Vec<_> = page.iter().map(|a| &a["actionId"]).collect();
        let result=transport.receipts(head,bootstrap,&ids).await?;
        for row in result["receipts"]
            .as_array()
            .ok_or("Missing edit receipts")?
        {
            let id = string(row, "id")?;
            let edit = page
                .iter()
                .find(|a| a["actionId"] == id)
                .ok_or("Unrequested edit receipt")?;
            let shared=keys.as_ref().is_some_and(|k|row["proof"] == edit_proof(&k.proof,head.budget_uid.as_deref().unwrap_or_default(),&head.incarnation,edit));
            if (!shared && row["proof"] != edit_proof(key, &head.budget_id, &head.incarnation, edit))
                || urbudget_core::sync_storage::decimal(&string(row, "version")?)?
                    > urbudget_core::sync_storage::decimal(&head.version)?
            {
                return Err(
                    "EDIT_INTEGRITY: Cannot prove the previously accepted edit. Journal retained."
                        .into(),
                );
            }
            delivered.push(id);
        }
    }
    Ok(delivered)
}

fn effects_stream(head:&Head) -> bool {
    head.payload.as_ref().is_some_and(|p| matches!(p.context["writer"].as_str(),Some("effects-1"|"effects-base-1")))
}

/// How far a copy with everything `head` tells of has come.
fn position(head: &Head) -> String {
    urbudget_core::sync_storage::position(&head.version, head.access.as_ref().map_or(0, |a| a.personal))
}
fn up_to_date(binding: &Binding, own: &OwnRecord, head: &Head) -> bool {
    binding.remote_version == head.version && own.stamp >= head.access.as_ref().map_or(0, |a| a.personal)
}

fn upload_hint(store: &Store, desired: &RemoteIdentity, head: &Head)
    -> Result<Option<urbudget_core::sync_storage::PublicationHint>>
{
    store.publication_hint(desired, &head.version, head.access.as_ref().map(|a|
        (a.grant.as_str(), a.write_revision, a.role.as_str(), a.personal)))
}

/// What sealing this copy's next upload came to.
enum Sealed {
    Reconcile,
    WaitingForServer,
    FormatHold(String),
    /// Nothing to send now.
    Nothing,
    /// The person's own fields changed, and their devices have to have them first.
    Own(OwnRecord, urbudget_core::audience::Personal),
    Upload(UploadIntent<()>),
}

async fn send_saved(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    entry: &budgets::Listing,
    parent_head: Option<&Head>,
    route: Option<(&RemoteIdentity, &urbudget_core::sync_storage::PublicationHint)>,
    outcome: &mut super::sync::BudgetSync,
) -> Result<()> {
    let access = ContentAccess::for_account(&library.lock().account_state(account)?, bootstrap, true).for_budget(parent_head);
    // Someone left: nothing more goes up until the owner's device has made a new key.
    if parent_head.and_then(|h| h.access.as_ref()).is_some_and(|a|
        a.role == "viewer" || a.rotating != 0 || bootstrap["sharedWritesPaused"] == true)
        || parent_head.is_some_and(|h| sharing::owes_key(bootstrap, h)) {
        outcome.state = "queued";
        return Ok(());
    }
    if let Some(phase) = access.hold() {
        outcome.state = phase;
        if access == ContentAccess::ReadOnly {
            outcome.message = Some(t!("Your changes are saved on this device. Renew Sync to upload them."));
        }
        return Ok(());
    }
    if library.lock().lifecycle(&entry.id)?.as_deref() != Some("active") {
        outcome.state = "queued";
        return Ok(());
    }
    // Leave a fresh change dirty and coalescible until it can be published.
    // Only an already allocated delivery slot needs a receipt probe.
    if prepare_backoff(bootstrap).is_some() {
        outcome.state = "queued";
        return Ok(());
    }
    if library.lock().pending_delivery(account)?.is_some() {
        return Err(t!("Sync is still checking an earlier upload. Your changes are saved on this device."));
    }
    let shared = parent_head.filter(|h| h.access.is_some());
    let resource = shared.map(|h| Ok::<_, String>((
        h.budget_uid.as_deref().ok_or("Missing resource UID")?,
        sharing::Keys::open(key, bootstrap)?,
        sharing::content(key, bootstrap, h)?,
        sharing::scope(h)?,
    ))).transpose()?;
    let seal = |first: bool| library_api::with_store(db, library, &entry.id, |store| {
        // Check while holding the store lock, before sealing a new revision.
        if transport.auth.cloud.live.pending(store.folder()) {
            return Ok(Sealed::Nothing);
        }
        if let Some(intent) = store.pending_request()? {
            return Ok(Sealed::Upload(intent));
        }
        let status = store.status()?;
        let binding = store.sync_binding()?;
        let own = store.own_record()?;
        if let Some((desired, hint)) = route {
            let head = parent_head.ok_or("Missing routed budget head.")?;
            // An acknowledged personal push may advance the stamp. Always
            // check the new snapshot again before resolving the budget.
            if !binding.as_ref().is_some_and(|b| b.identity == *desired
                && b.writers.gap.is_none() && up_to_date(b, &own, head))
                || !upload_hint(store, desired, head)?.is_some_and(|now| !first || &now == hint)
                || store.status()?.token != status.token
            {
                return Ok(Sealed::Reconcile);
            }
        }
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
        let mut context = json!({"format":"v2","accountId":account,"keyGeneration":identity.key_generation,"budgetId":remote,"incarnation":incarnation,"operationId":operation,"parentVersion":expected});
        // A user save (including the first save) may need a new format.
        // Restores and maintenance must not upgrade a budget as a side effect.
        let plan = publish::Plan::select(bootstrap, parent_head, expected, true)?;
        if plan == publish::Plan::Deferred { return Ok(Sealed::WaitingForServer); }
        // What says who wrote an edit, and what seals the page.
        let (proves, named, seals) = match &resource {
            Some((uid, keys, secret, scope)) => {
                sharing::context(&mut context, uid, scope["epoch"].as_u64().unwrap_or_default());
                (&*keys.proof, *uid, &**secret)
            }
            None => (key, remote, key),
        };
        let mut local_revision = status.revision;
        let mut receipts = None;
        let publication = if let Some(binding) = binding.as_ref().filter(|_| expected != "0") {
            let (cut, actions, resolved) = store.resolve_pending(
                &status, binding, plan.delta(), resource.is_some().then_some(&own.view),
            )?;
            let list = actions.as_array().filter(|a| !a.is_empty()).ok_or("ACTION_MISMATCH: No edits for this revision.")?;
            let ids = json!(list.iter().map(|a| &a["actionId"]).collect::<Vec<_>>());
            let proofs = json!(list.iter().map(|a| edit_proof(proves, named, incarnation, a)).collect::<Vec<_>>());
            receipts = Some((ids, proofs));
            local_revision = cut;
            if cut == status.revision {
                let (saved, observed) = store.publication_view()?;
                if observed.token != status.token {
                    return Err("The budget changed during sync.".into());
                }
                if resolved.budget() != saved.as_ref() {
                    return Err(DIVERGED.into());
                }
            }
            resolved
        } else {
            urbudget_core::sync_storage::Publication::initial(store.publication_view()?.0.into_owned())
        };
        if let Some(binding) = binding.as_ref().filter(|_| resource.is_some()) {
            let next = urbudget_core::audience::settle(&own.view, &own.known, &binding.base, publication.budget());
            if next != own.known {
                return Ok(Sealed::Own(own, next));
            }
        }
        let (budget, writers) = publication.wire();
        let Some((bytes, payload)) = plan.seal(seals, &mut context, budget, writers, publication.page())? else {
            return Ok(Sealed::FormatHold(publish::format_hold(bootstrap, budget)));
        };
        #[cfg(feature = "test-support")]
        if std::env::var_os("SYNC_QA_COMPARE_MEMO").is_some() && resource.is_none() {
            if let (Some((_, hint)), Some((_, proofs))) = (route, &receipts) {
                if let Some(check) = store.compare_private_memo(hint, local_revision, &publication, plan.delta())? {
                    memo_comparison::verify(key, &context, &bytes, &proofs[0], check, plan.delta())?;
                    eprintln!("private memo comparison passed");
                }
            }
        }
        // Compare only after the ordinary trust chain has opened the
        // resource envelope and personal-first settlement has succeeded.
        #[cfg(feature = "test-support")]
        if std::env::var_os("SYNC_QA_COMPARE_POSTING").is_some() {
            if let (Some((desired, _)), Some((_, proofs)), Some(head)) = (route, &receipts, parent_head) {
                if let Some(hint) = upload_hint(store, desired, head)? {
                    let access = head.access.as_ref().map(|a|
                        (a.grant.as_str(), a.write_revision, a.role.as_str(), a.personal));
                    if let Some((kind, check)) = store.compare_posting(
                        &hint, local_revision, &publication, plan.delta(), access,
                    )? {
                        memo_comparison::verify_for(proves, seals, &context, &bytes, &proofs[0], &check, plan.delta())?;
                        eprintln!("posting audit passed for {kind}");
                    }
                }
            }
        }
        let mut manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":operation,"kind":if expected=="0" {"create"}else{"update"},"keyGeneration":identity.key_generation,"catalogEpoch":identity.catalog_epoch,"budgetId":remote,"expectedVersion":expected,"payload":payload});
        if let Some((_, _, _, scope)) = &resource { manifest["resource"] = scope.clone(); }
        if let Some((ids, proofs)) = receipts {
            manifest["editIds"] = ids;
            manifest["editProofs"] = proofs;
        }
        manifest[if expected == "0" {
            "newIncarnation"
        } else {
            "incarnation"
        }] = json!(incarnation);
        let intent = UploadIntent {
            operation_id: operation,
            identity,
            expected_version: expected.into(),
            local_revision,
            candidate: publication,
            digest: hash(canonical(&manifest).as_bytes()),
            manifest,
            payload: bytes,
            metadata: payload.meta,
        };
        store.prepare_publication(intent, &status.token).map(|saved| Sealed::Upload(saved.into_request()))
    });
    // The person's own fields go first, to their own devices. If the budget's turn never comes,
    // what they say about a record that isn't there yet waits for it.
    let mut tries = 0;
    let intent = loop {
        match seal(tries == 0)? {
            Sealed::Reconcile => {
                outcome.state = "queued";
                super::live::signal(transport.auth.cloud);
                return Ok(());
            }
            Sealed::Upload(intent) => break intent,
            Sealed::Own(own, next) if tries < 3 => {
                tries += 1;
                let (uid, ..) = resource.as_ref().ok_or("Missing resource UID")?;
                match sharing::personal::push(transport, bootstrap, key, uid, own, next).await {
                    Ok(own) => library_api::with_store(db, library, &entry.id, |store| store.set_own_record(&own))?,
                    Err(error) if sharing::personal::changed_elsewhere(&error) => tries = 3,
                    Err(error) => return Err(error),
                }
                if tries < 3 { continue; }
                outcome.state = "queued";
                super::live::signal(transport.auth.cloud);
                return Ok(());
            }
            Sealed::WaitingForServer => {
                outcome.state = "queued";
                outcome.message = Some(t!("The new sync isn't available for this account yet. Try again later."));
                return Ok(());
            }
            Sealed::FormatHold(reason) => {
                outcome.state = "queued";
                outcome.message = Some(reason);
                return Ok(());
            }
            Sealed::Own(..) | Sealed::Nothing => {
                outcome.state = "queued";
                return Ok(());
            }
        }
    };
    // SQLite now owns the frozen candidate. Delivery verifies the durable
    // request, then reads its own slot before touching the network.
    library.lock().prepare_delivery(
        account,
        &intent.operation_id,
        Some(&entry.id),
        &intent.manifest,
        &intent.payload,
        &intent.metadata,
        &intent.digest,
    )?;
    drop(intent.payload);
    let receipt = deliver(transport, db, library, account)
        .await?
        .ok_or("The upload was not queued.")?;
    if receipt["outcome"] == "accepted" && intent.manifest["resource"].is_object(){
        super::live::signal(transport.auth.cloud);
        outcome.state="queued";
        return Ok(());
    }
    if receipt["outcome"] == "accepted" {
        let head: Head =
            serde_json::from_value(receipt["budget"].clone()).map_err(|e| e.to_string())?;
        observe(library, account, bootstrap, Some(key), &head)?;
        if library_api::with_store(db, library, &entry.id, |store| store.has_pending_edits())?
            || matches!(intent.manifest["payload"]["context"]["writer"].as_str(),Some("effects-1"))
                && head.version.parse::<u64>().ok()
                    != intent
                        .expected_version
                        .parse::<u64>()
                        .ok()
                        .and_then(|v| v.checked_add(1))
        {
            outcome.state = "queued";
            super::live::signal(transport.auth.cloud);
            return Ok(());
        }
        if let (Some(epoch), Ok(seq)) = (
            bootstrap["catalogEpoch"].as_str(),
            head.updated_sequence.parse(),
        ) {
            transport.auth.cloud.live.published(account, epoch, seq);
        }
    }
    if receipt["outcome"] == "rejected" && receipt["code"] == "subscription_required" {
        outcome.state = "subscription_required";
        outcome.message = Some(if parent_head.and_then(|h| h.access.as_ref()).is_some_and(|a| a.role != "owner") {
            t!("Your changes are saved on this device. They will sync when the budget owner renews Sync.")
        } else {
            t!("Your changes are saved on this device. Renew Sync to upload them.")
        });
        return Ok(());
    }
    // Another writer advanced the head or has the next turn. Delivery retired
    // only this attempt. Keep the revision dirty and reconcile even if the
    // socket hint is lost. The next pass checks the head, incarnation and key.
    if receipt["kind"] == "update"
        && receipt["outcome"] == "rejected"
        && matches!(receipt["code"].as_str(),Some("conflict"|"access_changed"|"rotation_required"|"shared_writes_paused"))
    {
        outcome.state = "queued";
        if receipt["code"] == "conflict" {
            super::live::contested(transport.auth.cloud);
        } else {
            super::live::signal(transport.auth.cloud);
        }
        return Ok(());
    }
    // A device with an older app joined the account since this pass asked what it may upload. The
    // next pass is told so, and keeps the changes here until that device is updated.
    if receipt["code"] == "activation_disabled" && !intent.manifest["resource"].is_object() {
        outcome.state = "queued";
        return Ok(());
    }
    accepted(&receipt)?;
    Ok(())
}

/// Recovery before ancestry advances. A merge that replaces this device's decisions keeps a
/// backup first, and one that displaced or relabeled incoming values keeps the cloud's version
/// as a recovery copy. A failed copy aborts this budget only; the next pass reuses a complete
/// identical copy and rechecks the revision in the store commit.
fn protect_projection(store: &crate::store::Store, local: &Budget, remote: &Budget, merged: &urbudget_core::projection::Projection) -> Result<Option<String>> {
    let replaced = merged.budget != *local && (!local.accounts.is_empty() || !local.transactions.is_empty());
    // Clean catch-up has no local decisions to displace. The store
    // owns format adoption, including reuse after interrupted receives.
    if replaced && store.has_pending_edits()? {
        store.backup_before_merge()?;
    }
    let note = merged.needs_recovery_copy().then(|| merged.recovery_note()).flatten();
    if !merged.displaced.is_empty() || note.is_some() {
        store.sync_recovery_copy(remote)?;
    }
    Ok(note)
}

const DIVERGED: &str = "ACTION_MISMATCH: Resolved page differs from saved projection.";

/// Never publish an inferred edit or overwrite a discrepancy with an incoming
/// merge. Recheck the mismatch and both delivery records under the usual lock
/// order. Keep the original file, edits and drafts in account-scoped recovery.
/// The catalog can discover a separate cloud copy even after a restart.
fn preserve_divergence(
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    entry: &budgets::Listing,
    report: &mut super::sync::Report,
) -> Result<super::sync::BudgetSync> {
    let remote = entry.remote_id.as_deref().ok_or(DIVERGED)?;
    let head = head_for(library, account, remote)?.ok_or(DIVERGED)?;
    let expected = identity(account, bootstrap, &head)?;
    library_api::with_catalog_store(db, library, &entry.id, |s, catalog| {
        if catalog.lifecycle(&entry.id)?.as_deref() != Some("active")
            || catalog.pending_delivery(account)?.is_some() || s.pending_request()?.is_some() {
            return Err(DIVERGED.into());
        }
        let binding = s.sync_binding()?.ok_or(DIVERGED)?;
        let (saved, status) = s.publication_view()?;
        let saved = saved.into_owned();
        if binding.identity != expected || s.pending_matches_saved(&binding, &saved, &status.token)? {
            return Err(DIVERGED.into());
        }
        s.set_sync_blocked(true)?;
        catalog.quarantine_binding(&entry.id, &json!({
            "reason":"projection_mismatch", "oldIdentity":binding.identity,
            "localRevision":status.revision
        }))
    })?;
    report.open_changed |= close_removed(db, library, &entry.id)?;
    observe(library, account, bootstrap, Some(key), &head)?;
    Ok(report_entry(entry, "recovery", Some(t!("We couldn't verify all the edits in this budget. Recover this device's copy from the budget library to review them."))))
}

// Check the entire read scope. A lifecycle, access or key change belongs to
// catalog reconciliation, not to a content retry. Never trust the 409 body
// as the new head, or let a missing page at a stable version loop forever.
fn newer_read_version(before: &Head, after: &Head) -> Result<bool> {
    use urbudget_core::sync_storage::decimal;
    Ok(before.state == "active" && after.state == "active"
        && before.budget_id == after.budget_id && before.budget_uid == after.budget_uid
        && before.key_generation == after.key_generation && before.incarnation == after.incarnation
        && before.access == after.access && after.payload.is_some()
        && decimal(&after.version)? > decimal(&before.version)?)
}

async fn process_budget(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    entry: &budgets::Listing,
    access: ContentAccess,
    clean: Option<&(RemoteIdentity, String)>,
    open_clean: bool,
    report: &mut super::sync::Report,
) -> Result<super::sync::BudgetSync> {
    // Restart this budget's normal read/merge, never a whole sync pass or
    // an individual stream page. Re-open local state on each retry so edits
    // made during the read still participate in the normal merge and CAS.
    let mut retries = 0;
    loop {
        let result = process_budget_once(transport, db, library, account, bootstrap, key, entry,
            access, if retries == 0 { clean } else { None }, open_clean, report).await;
        if !matches!(&result, Err(e) if e == urbudget_sync_transport::READ_VERSION_CHANGED) {
            return result;
        }
        let Some(id) = entry.remote_id.as_deref() else { return result };
        let Some(before) = head_for(library, account, id)? else { return result };
        let value = scoped_head(transport, bootstrap, &json!(id)).await?;
        if value.is_null() { return result; }
        let after: Head = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if !newer_read_version(&before, &after)? || bootstrap["keyGeneration"] != after.key_generation {
            return result;
        }
        observe(library, account, bootstrap, Some(key), &after)?;
        if retries == 2 {
            // A continuously advancing writer can win every race. The
            // verified base is unchanged. Resume from the observed head.
            super::live::contested(transport.auth.cloud);
            return Ok(report_entry(entry, "queued", None));
        }
        retries += 1;
    }
}

async fn process_budget_once(
    transport: &Transport<'_>,
    db: &Database,
    library: &Library,
    account: &str,
    bootstrap: &Value,
    key: &crypto::Key,
    entry: &budgets::Listing,
    access: ContentAccess,
    clean: Option<&(RemoteIdentity, String)>,
    open_clean: bool,
    report: &mut super::sync::Report,
) -> Result<super::sync::BudgetSync> {
    if let Some(slot) = library.lock().pending_delivery(account)? {
        if slot.local_budget_id.as_deref() == Some(&entry.id) {
            if let Some(phase) = access.hold() {
                return Ok(report_entry(entry, phase, None));
            }
            if report.message.as_deref().is_some_and(rate_limited) {
                return Ok(report_entry(entry, "queued", None));
            }
            return Ok(report_entry(entry, "error", Some(t!("Sync is still checking an earlier upload. Your changes are saved on this device."))));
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
        if access == ContentAccess::Paused {
            return Ok(report_entry(entry, "paused", None));
        }
        let known =
            library_api::with_store(db, library, &entry.id, |s| Ok(s.sync_binding()?.is_some()))?;
        if known {
            return Err("RECOVERY_REQUIRED: The account no longer recognizes this budget identity. Your local copy is preserved.".into());
        }
        let mut result = report_entry(entry, "uploaded", None);
        send_saved(transport, db, library, account, bootstrap, key, entry, None, None, &mut result).await?;
        return Ok(result);
    };
    if head.key_generation != string(bootstrap, "keyGeneration")? {
        library
            .lock()
            .quarantine_binding(&entry.id, &json!({"reason":"key_changed","head":head}))?;
        if !entry.missing {
            report.open_changed |= close_removed(db, library, &entry.id)?;
        }
        return Ok(report_entry(entry,"recovery",Some(t!("This budget was changed or reset in your account. This device's copy is kept: recover it from the budget library if it has anything you need."))));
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
            Some(t!("Removed from this account. What was saved on this device is kept.")),
        ));
    }
    // Normal active files have no lifecycle work. Inspect cancellation
    // markers only where needed, including those from an older client.
    let jobs = if entry.pending || entry.lifecycle == "trashed" {
        library.lock().jobs()?
    } else {
        Vec::new()
    };
    if jobs.iter().any(|j| j.local_budget_id.as_deref() == Some(&entry.id)
        && matches!(j.kind.as_str(), "trash" | "restore" | "purge"))
    {
        return Ok(report_entry(entry, "queued", None));
    }
    // A delete only authorizes the exact version seen by its author. If
    // another device saved first, cancel the stale operation and continue
    // normal sync. The durable marker also covers a crash after a rejected CAS.
    let refreshed;
    let entry = if jobs.iter().any(|j| j.payload["accountId"] == account &&
        j.local_budget_id.as_deref() == Some(&entry.id) && deletion_conflict_applies(j, &head)) {
        resume_newer_budget(db, library, entry, account, bootstrap, &head)?;
        refreshed = library.lock().sync_entry(&entry.id)?.ok_or_else(|| t!("That budget no longer exists."))?;
        &refreshed
    } else { entry };
    let desired = identity(account, bootstrap, &head)?;
    if entry.availability == "evicted" {
        if (entry.lifecycle != "active" || entry.incarnation.as_deref() != Some(&head.incarnation))
            && !library.lock().follow_evicted(&entry.id, &desired)? {
            return Ok(report_entry(entry, "queued", None));
        }
        return Ok(report_entry(entry, "evicted", None));
    }
    // Content starts only after lifecycle changes have settled. A successful
    // cancellation can reactivate a file but never enables publication.
    if access == ContentAccess::Paused {
        return Ok(report_entry(entry, "paused", None));
    }
    if entry.availability == "unavailable" {
        return Err(t!("This budget's file is missing from this device. Download its copy from your account."));
    }
    if entry.missing || entry.availability == "remote" {
        let received = transport.receive(bootstrap, key, account, &head, None, OwnRecord::default(), library, entry, read::Downloaded::new()).await?;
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
            return Err(t!("Save or discard what you're editing in this budget, so changes from your other devices can come in."));
        }
        let status = store.status()?;
        if !status.saved_at.is_empty() && store.sync_binding()?.is_none() {
            return Err("A local file appeared during download without verified ancestry. Preserve it for recovery.".into());
        }
        // Before anything of the budget is in it: from here on the file says whose it is.
        if let Some(a) = &head.access { store.set_resource_access(account, &a.grant, a.write_revision, &a.role)?; }
        let binding = Binding {
            identity: desired,
            remote_version: head.version.clone(),
            writers: WriterState { confirmed: received.writers, gap:None },
            acknowledged_local_revision: status.revision,
            base: received.budget,
        };
        store.install_download(&binding, &status.token, effects_stream(&head), false, received.own.as_ref())?;
        drop(store);
        let mut catalog = library.lock();
        catalog.activate_binding(&entry.id, account, remote_id, &head.incarnation)?;
        drop(catalog);
        return Ok(report_entry(entry, "downloaded", None));
    }
    // Only a read-only no-op may use preflight metadata. Never use it to
    // prepare an upload, apply an edit, recover a receipt or change identity.
    if entry.lifecycle == "active" && !entry.pending
        && entry.incarnation.as_deref() == Some(head.incarnation.as_str())
        && clean.is_some_and(|(id, at)| id == &desired && *at == position(&head))
        // An upgraded app must re-open a previously unsupported file and
        // validate any cloud hold before the library can enable editing.
        && !library.lock().update_required(&entry.id)?
    {
        if let Some(folder) = std::path::Path::new(&entry.path).parent() {
            transport.auth.cloud.live.editor_blocked(folder, false);
        }
        return Ok(report_entry(entry, "synced", None));
    }
    // A contiguous range of resolved effects can commit in one revision.
    // Any lost precondition sends the same bytes through normal replay.
    let mut downloaded = read::Downloaded::new();
    if entry.current && open_clean && entry.lifecycle == "active" && !entry.pending
        && entry.incarnation.as_deref() == Some(&head.incarnation)
        && head.payload.as_ref().is_some_and(|p| p.context["writer"] == "effects-1")
        && !library.lock().update_required(&entry.id)?
    {
        let applied = transport.receive_register(
            bootstrap, key, account, &head, db, library, entry, &desired, &mut downloaded,
        ).await;
        if applied.as_ref().is_err_and(|e| crate::format::is_update_required(e)) {
            library.lock().set_update_required(&entry.id, true)?;
        }
        if applied? {
            forget_newer_cloud_copy(library, &entry.id)?;
            report.open_changed |= db.store().is_ok_and(|s| s.id() == entry.id);
            return Ok(report_entry(entry, "downloaded", None));
        }
    }
    // A dirty, already-current file used to load the full ledger here,
    // drop it, then immediately read it again inside send_saved.
    if entry.current && entry.lifecycle == "active"
        && !jobs.iter().any(|j| j.local_budget_id.as_deref() == Some(&entry.id))
        && entry.incarnation.as_deref() == Some(&head.incarnation)
        && !library.lock().update_required(&entry.id)?
    {
        let hint = library_api::with_store(db, library, &entry.id, |store| {
            let hint = upload_hint(store, &desired, &head)?;
            if hint.is_some() && (store.read_recovery()?.is_some() || !store.editor_checkpoints()?.is_empty()) {
                return Ok(None);
            }
            if hint.is_some() {
                transport.auth.cloud.live.editor_blocked(store.folder(), false);
            }
            Ok(hint)
        })?;
        if let Some(hint) = hint {
            let mut result = report_entry(entry, "uploaded", None);
            send_saved(transport, db, library, account, bootstrap, key, entry, Some(&head),
                Some((&desired, &hint)), &mut result).await?;
            return Ok(result);
        }
    }
    // `drafts`: anything unsaved kept in this file, which another incarnation must not replace.
    // `unsafe_editor`: what incoming changes to the same budget wait for, which leaves out a
    // checkpoint whose process has died. That one is a draft to recover, not an open form, and
    // waiting on it would hold this budget's sync in both directions until someone found it.
    let (binding, own, dirty, drafts, unsafe_editor, open, coalescing) =
        library_api::with_store(db, library, &entry.id, |s| {
            let unsaved = s.read_recovery()?.is_some();
            let binding = s.sync_binding()?;
            let own = s.own_record()?;
            let held = !s.live_editor_checkpoints()?.is_empty();
            transport.auth.cloud.live.editor_blocked(s.folder(), held && binding.as_ref()
                .is_some_and(|b| b.identity == desired && !up_to_date(b, &own, &head)));
            Ok((
                binding,
                own,
                s.sync_dirty()?,
                unsaved || !s.editor_checkpoints()?.is_empty(),
                unsaved || held,
                entry.current,
                transport.auth.cloud.live.pending(s.folder()),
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
        return Ok(report_entry(entry,"recovery",Some(t!("This budget was changed or reset in your account. This device's copy is kept: recover it from the budget library if it has anything you need."))));
    }
    if up_to_date(&binding, &own, &head) && !incarnation_changed {
        // The cloud's copy is the one this device last synced, so it is no newer than this build.
        forget_newer_cloud_copy(library, &entry.id)?;
        if dirty {
            // Publication reloads its own authoritative parent under lock.
            drop(binding);
            drop(own);
            let mut result = report_entry(entry, "uploaded", None);
            send_saved(transport, db, library, account, bootstrap, key, entry, Some(&head), None, &mut result).await?;
            return Ok(result);
        }
        return Ok(report_entry(entry, "synced", None));
    }
    if unsafe_editor || (open && !open_clean) {
        return Ok(report_entry(
            entry,
            "waiting",
            Some(t!("Save or discard what you're editing in this budget, so changes from your other devices can come in.")),
        ));
    }
    // Avoid fetching pages that cannot be applied during a pending batch.
    // The check inside the receive lock still covers edits during the fetch.
    if dirty && coalescing {
        return Ok(report_entry(entry, "queued", None));
    }
    let received = transport.receive(bootstrap, key, account, &head, (!incarnation_changed).then_some(&binding), own, library, entry, downloaded).await?;
    let remote = received.budget;
    let (mut delivered,checked_tail) = if dirty && !incarnation_changed && bootstrap["editProofs"] == 1 {
        let pending=library_api::with_store(db,library,&entry.id,|s|s.ordered_publication())?;
        let tail = pending.as_array().and_then(|rows| match rows.as_slice(){
            [..,original,undo] if original["reverseOf"].is_null() &&
                undo["reverseOf"].is_string() && undo["reverseOf"]==original["actionId"] =>
                Some((original["actionId"].as_str()?.to_owned(),undo["actionId"].as_str()?.to_owned())),
            _=>None,
        });
        (covered_edits(transport,key,&head,bootstrap,pending).await?,tail)
    } else {(vec![],None)};
    let mut outcome = report_entry(entry, "downloaded", None);
    let mut changed = false;
    let mut upload = false;
    library_api::with_store(db, library, &entry.id, |store| {
        // Checked again under the store's lock, by the same rule as above: another incarnation
        // waits for every draft, incoming changes only for editors that may still be open.
        let held = if incarnation_changed {
            store.editor_checkpoints()?
        } else {
            store.live_editor_checkpoints()?
        };
        if !incarnation_changed && !held.is_empty() {
            transport.auth.cloud.live.editor_blocked(store.folder(), true);
            outcome.state = "waiting";
            return Ok(());
        }
        if store.read_recovery()?.is_some() || !held.is_empty() {
            return Err(t!("Save or discard what you're editing in this budget, so changes from your other devices can come in."));
        }
        // Coalesce edits until this file's batch is due. A due batch stays
        // eligible while bootstrap and the download are in flight.
        if transport.auth.cloud.live.pending(store.folder()) && store.sync_dirty()? {
            outcome.state = "queued";
            return Ok(());
        }
        let (saved, status) = store.saved_light()?;
        let local = if saved == &binding.base {
            std::borrow::Cow::Borrowed(&binding.base)
        } else {
            std::borrow::Cow::Owned(saved.clone())
        };
        if !store.matches_sync_binding(&binding)? {
            return Err("The local sync ancestry changed during download; retry sync.".into());
        }
        let new_binding = Binding {
            identity: desired.clone(),
            remote_version: head.version.clone(),
            writers: WriterState { confirmed: received.writers, gap:None },
            acknowledged_local_revision: status.revision,
            base: remote,
        };
        if incarnation_changed {
            let saved = store.install_download(&new_binding, &status.token, effects_stream(&head), true, received.own.as_ref())?;
            changed = saved.token != status.token;
            return Ok(());
        }
        let receipts = effects_stream(&head) || bootstrap["editProofs"] == 1;
        let mut new_binding = new_binding;
        if !effects_stream(&head) && dirty && new_binding.writers.confirmed.is_empty() {
            new_binding.writers.confirmed = store.checkpoint_guards(
                &binding.base, &new_binding.base, &head.version, binding.writers.confirmed.clone(),
            )?;
        }
        // An uncertain attempt must have resolved first. A verified absent
        // adjacent tail can disappear without publishing two phantom movements.
        let mut withdrawn = None;
        if let Some((original,undo))=&checked_tail {
            if !delivered.contains(original) && !delivered.contains(undo) && binding.writers.gap.is_none() {
                let current=store.ordered_publication()?;
                if current.as_array().is_some_and(|r| matches!(r.as_slice(),[..,a,b] if a["actionId"]==*original && b["actionId"]==*undo)) {
                    delivered.extend([original.clone(),undo.clone()]);
                    withdrawn=Some(undo.as_str());
                }
            }
        }
        if !store.pending_matches_saved(&binding, &local, &status.token)? {
            return Err(DIVERGED.into());
        }
        let mut merged = store.project_pending(&status.token, Some(&binding.base), &local, &new_binding.base,
            Some(new_binding.writers.confirmed.clone()), &delivered)?;
        // The merged budget keeps this file's floor, the cloud copy's schema and what its content
        // needs. A pending merge is sealed by send_saved just like every other edit.
        crate::format::raise_to_floor(&mut merged.budget, local.schema_version.max(new_binding.base.schema_version));
        upload = merged.budget != new_binding.base || (receipts && store.has_undelivered(&delivered)?);
        let recovery = protect_projection(store, &local, &new_binding.base, &merged)?;
        drop(local);
        drop(binding);
        let saved = store.receive_after_lookup(merged.budget, &status.token, &new_binding, &merged.notes,
            receipts, &delivered, withdrawn, received.own.as_ref())?;
        // Another writer may have chosen the same value. Every open host
        // still needs its new revision and updated Undo availability.
        changed = saved.token != status.token;
        upload |= store.sync_dirty()?;
        outcome.notes = merged.notes;
        outcome.notes.extend(recovery);
        outcome.state = if upload { "merged" } else { "downloaded" };
        Ok(())
    })?;
    report.open_changed |= changed && db.store().is_ok_and(|s| s.id() == entry.id);
    if incarnation_changed {
        let mut catalog = library.lock();
        catalog.activate_binding(&entry.id, account, remote_id, &head.incarnation)?;
    }
    if upload {
        send_saved(transport, db, library, account, bootstrap, key, entry, Some(&head), None, &mut outcome).await?;
    }
    Ok(outcome)
}

fn deletion_conflict_applies(job: &budgets::LifecycleJob, head: &Head) -> bool {
    job.kind == "deletion_conflict"
        && job.payload["newHead"]["incarnation"] == head.incarnation
        && job.payload["newHead"]["keyGeneration"] == head.key_generation
}
fn deletion_matches_parent(job: &budgets::LifecycleJob, head: &Head, bootstrap: &Value) -> bool {
    let reviewed = &job.payload["reviewedHead"];
    // Older trash jobs predate budgetId and are already bound by local ID.
    reviewed.get("budgetId").is_none_or(|id| *id == head.budget_id)
        && reviewed["version"] == head.version
        && reviewed["incarnation"] == head.incarnation
        && reviewed["keyGeneration"] == head.key_generation
        && reviewed["catalogEpoch"] == bootstrap["catalogEpoch"]
}

// Only the original deletion may be restored. Re-encryption of a legacy
// tombstone changes its version but retains the deletion time and incarnation.
fn restore_matches(
    catalog: &budgets::Budgets, job: &budgets::LifecycleJob, head: &Head, bootstrap: &Value,
) -> Result<bool> {
    if job.payload["budgetId"] != head.budget_id || head.state != "trashed" {
        return Ok(false);
    }
    let deletion = head.deleted_at.as_deref();
    let matches = |source: &Value, epoch: &Value| {
        epoch.is_string() && *epoch == bootstrap["catalogEpoch"]
            && source["keyGeneration"] == head.key_generation
            && source["incarnation"] == head.incarnation
            && (source["version"] == head.version
                || deletion.is_some() && source["deletedAt"].as_str() == deletion)
    };
    if let Some(operation) = job.payload["undoTrash"].as_str() {
        let Some(trash) = catalog.job(operation)? else { return Ok(false) };
        let Some(receipt) = trash.receipt else { return Ok(false) };
        return Ok(trash.kind == "trash" && trash.local_budget_id == job.local_budget_id
            && trash.payload["accountId"] == job.payload["accountId"]
            && receipt["operationId"] == operation && receipt["outcome"] == "accepted"
            && receipt["budget"]["budgetId"] == head.budget_id
            && receipt["budget"]["state"] == "trashed"
            && matches(&receipt["budget"], &receipt["catalogEpoch"]));
    }
    let reviewed = &job.payload["reviewedHead"];
    Ok(matches(reviewed, &reviewed["catalogEpoch"]))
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
    catalog.set_entry_status(local, "waiting")
}
fn interrupted_cancellation(library: &Library, entry: &budgets::Listing, head: &Head) -> Result<Option<budgets::LifecycleJob>> {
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
    access: ContentAccess,
) -> Result<()> {
    // A rejected deletion stays cancelled after a crash. Never replay it
    // against a newer version that the original request did not target.
    let pending = library.lock().jobs()?;
    let entries = library.lock().sync_entries()?;
    for entry in entries.iter().filter(|e| e.account_id.as_deref() == Some(account) && e.lifecycle == "trashed") {
        if pending.iter().any(|j| j.local_budget_id.as_deref() == Some(&entry.id)
            && matches!(j.kind.as_str(), "trash" | "restore" | "purge" | "deletion_conflict")) { continue; }
        let Some(remote) = entry.remote_id.as_deref() else { continue; };
        let Some(head) = head_for(library, account, remote)? else { continue; };
        let Some(prior) = interrupted_cancellation(library, entry, &head)? else { continue; };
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
    // Jobs already live in SQLite. Do not allocate a delivery slot for a
    // fresh lifecycle request during backoff. Receipt recovery runs first.
    if let Some(until) = prepare_backoff(bootstrap) {
        if jobs.iter().any(|job| job.payload["accountId"] == account
            && matches!(job.kind.as_str(), "trash" | "restore" | "purge")) {
            return Err(format!("rate_limited: Saved changes will retry after {until}."));
        }
    }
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
            .sync_entry(local)?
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
        // Older unbound restore jobs also fail closed. Consume the stale
        // intent without touching the newer deletion or prompting the user.
        if job.kind == "restore" && !restore_matches(&library.lock(), &job, &head, bootstrap)? {
            library.lock().finish_job(&job.operation_id,
                &json!({"outcome":"cancelled","code":"superseded_deletion"}))?;
            return Ok(());
        }
        if job.kind == "trash" && !deletion_matches_parent(&job, &head, bootstrap) {
            record_deletion_conflict(library, &job, &head)?;
            return Ok(());
        }
        let mut manifest = json!({"accountId":account,"installationId":transport.installation,"operationId":job.operation_id,"kind":job.kind,
            "keyGeneration":bootstrap["keyGeneration"],"catalogEpoch":bootstrap["catalogEpoch"],"budgetId":remote,"incarnation":head.incarnation,"expectedVersion":head.version});
        if effects_stream(&head) && matches!(job.kind.as_str(), "trash" | "purge") {
            manifest["writer"] = json!("effects-1");
        }
        if let Some(a)=&head.access {
            if a.role!="owner"{library.lock().finish_job(&job.operation_id,&json!({"outcome":"rejected","code":"owner_required"}))?;return Ok(())}
            manifest["resource"]=sharing::scope(&head)?;
        }
        let mut bytes = vec![];
        let mut meta = String::new();
        if job.kind == "restore" {
            if let Some(phase) = access.hold() {
                library.lock().set_entry_status(local, phase)?;
                return Ok(());
            }
            if head.state != "trashed" {
                return Err("Only a retained trashed budget can be restored.".into());
            }
            let Some(key) = key else {
                library.lock().set_entry_status(local, "locked")?;
                return Ok(());
            };
            let plan = publish::Plan::select(bootstrap, Some(&head), &head.version, false)?;
            if plan == publish::Plan::Deferred {
                library.lock().set_entry_status(local,"queued")?;
                return Ok(());
            }
            let (budget,_)=transport.read_stream(bootstrap,key,account,&head,None).await?;
            let incarnation = budgets::new_id();
            let mut context = json!({"format":"v2","accountId":account,"keyGeneration":bootstrap["keyGeneration"],"budgetId":remote,"incarnation":incarnation,"operationId":job.operation_id,"parentVersion":head.version});
            // A shared budget comes back under a new key, for whoever is in it now.
            let fresh = if head.access.is_some() {
                let Some(house) = sharing::House::open(transport, library, bootstrap, key, &head, &sharing::scope(&head)?).await? else {
                    library.lock().set_entry_status(local, "queued")?;
                    return Ok(());
                };
                let (secret, resource) = house.rekey(&mut context)?;
                manifest["resource"] = resource;
                Some(secret)
            } else { None };
            let Some((sealed, payload)) = plan.seal(fresh.as_deref().unwrap_or(key), &mut context, &budget, &Writers::new(), None)? else {
                library.lock().set_entry_status(local, "queued")?;
                return Ok(());
            };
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
        let receipt = deliver(transport, db, library, account)
            .await?
            .ok_or("Lifecycle delivery disappeared.")?;
        if manifest["resource"].is_object(){super::live::signal(transport.auth.cloud);return Ok(())}
        if let Ok(head) = serde_json::from_value::<Head>(receipt["budget"].clone()) {
            observe(library, account, bootstrap, key, &head)?;
        }
        if receipt["outcome"] != "accepted" && receipt["code"] == "conflict" && job.kind == "restore" {
            // A racing restore may already have succeeded on another device.
            // The receipt is terminal and must not be replayed against new trash.
            return Ok(());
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
            if installation_replaced(error) || failure_state(error) != "attention" {
                return Err(error.clone());
            }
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

pub(super) async fn run(
    cloud: &Cloud,
    db: &Database,
    library: &Library,
    open_clean: bool,
) -> Result<(super::sync::Report, Option<device_list::Completion>)> {
    let mut report = super::sync::Report::new("ok", None);
    let mut result = run_inner(cloud, db, library, open_clean, &mut report).await;
    if result.as_ref().is_err_and(|error| installation_replaced(error)) {
        // The new identity is in place and the old one's unanswered request is gone. The pass
        // starts over once, so this wake still uploads what was waiting.
        report.state = "ok";
        report.message = None;
        report.budgets.clear();
        result = run_inner(cloud, db, library, open_clean, &mut report).await;
    }
    let completion = match result {
        Ok(completion) => completion,
        Err(error) => {
            report.state = if error.starts_with("OFFLINE:") {
                "offline"
            } else if cloud.token().is_none() {
                "signed_out"
            } else {
                "error"
            };
            report.message = Some(error);
            None
        }
    };
    Ok((report, completion))
}
pub async fn discover_active(cloud: &Cloud, library: &Library) -> Result<bool> {
    if is_active(cloud, library)? {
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
) -> Result<Option<device_list::Completion>> {
    if cloud.token().is_none() {
        report.state = "signed_out";
        return Ok(None);
    }
    let ticket = cloud.live.refresh_ticket();
    let (account, transport, mut bootstrap) = connect(cloud, library).await?;
    save_bootstrap(library, &account, &bootstrap)?;
    if bootstrap["protocol"] != 2 {
        return Err(t!("Unlock sync on this device first."));
    }
    // Receipt repair does not require a current content key or an active subscription.
    let repaired = match resolve_delivery(&transport, db, library, &account, Delivery::Resume).await {
        Ok(receipt) => receipt,
        Err(error) if installation_replaced(&error) => return Err(error),
        Err(error) => {
            report_failure(report, error);
            None
        }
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
    // The account may have a new key this device hasn't been given.
    report.open_changed |= close_unreadable(db, library)?;
    if let Some(key) = &key {
        if let Err(error) = sharing::ensure(&transport, library, &mut bootstrap, key).await {
            report_failure(report, error);
        }
        turn_on_when_held(library, &account)?;
    }
    let mut entry_errors = BTreeMap::new();
    // Before anything reads the catalog: a budget this device is to enroll again must not be
    // judged first by the identity the reset deleted.
    let after_reset = reenroll_after_reset(db, library, &account, &generation, &mut entry_errors)?;
    if !entry_errors.is_empty() { report.state = "attention"; }
    adopt_legacy_bindings(&transport, db, library, &account, &bootstrap, key.is_some()).await?;
    report.open_changed |= reconcile_catalog(&transport, db, library, &account, &bootstrap, key.as_ref()).await?;
    // A 401 from HTTP expires only this session through Auth::failure.
    // An older in-flight pass cannot clear a newer socket rejection.
    cloud.live.refreshed(ticket, &account, transport.auth.session.epoch);
    // Deletion is catalog metadata: it must invalidate editors even while content is locked.
    let observed = library.lock().sync_entries()?;
    for entry in observed
        .iter()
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
                Err(error) => { library.lock().set_entry_status(&entry.id,"error")?; entry_errors.insert(entry.id.clone(), error); report.state="attention"; }
            }
        }
    }
    let access = ContentAccess::for_account(&library.lock().account_state(&account)?, &bootstrap, key.is_some());
    // This pass alone may reuse a clean read. A save after this point
    // schedules another pass, just as a save after processing a budget does.
    let mut clean = BTreeMap::new();
    // A recovered acceptance changes the same head a normal publication
    // observes. Shared receipts have no full head, so refresh the catalog
    // before comparing any bindings against the pre-delivery snapshot.
    let mut refresh_after_delivery = false;
    for entry in &observed {
        if entry.account_id.as_deref() != Some(&account) || entry.missing {
            continue;
        }
        match Store::sync_probe(std::path::Path::new(&entry.path)) {
            Ok(SyncProbe::Clean(id, version)) => {
                if entry.lifecycle == "active" && entry.availability == "local" && !entry.pending {
                    clean.insert(entry.id.clone(), (id, version));
                }
                continue;
            }
            Ok(SyncProbe::Changed) => continue,
            Ok(SyncProbe::Terminal) => {}
            // Normal open handles upgrades and reports unsupported or unreadable files.
            Ok(SyncProbe::Prepared) | Err(_) => {}
        }
        let pending = match library_api::with_catalog_store(db, library, &entry.id, |s, _catalog| {
            // The account sequence may have advanced just before exit.
            _catalog.recover_unslotted(&account, s)?;
            s.pending_request()
        }) {
            Ok(pending) => pending,
            Err(error) => { library.lock().set_entry_status(&entry.id,"error")?; entry_errors.insert(entry.id.clone(),error); report.state="attention"; continue; }
        };
        if let Some(intent) = pending {
            if library.lock().pending_delivery(&account)?.is_some() { continue; }
            if access != ContentAccess::Publish && !(access==ContentAccess::ReadOnly && intent.manifest["resource"].is_object()) {
                continue;
            }
            let recovered = async {
                library.lock().prepare_delivery(&account, &intent.operation_id, Some(&entry.id), &intent.manifest, &intent.payload, &intent.metadata, &intent.digest)?;
                drop(intent.payload);
                deliver(&transport, db, library, &account).await
            }.await;
            match recovered {
                Ok(Some(receipt)) if receipt["outcome"] == "accepted" => refresh_after_delivery = true,
                Ok(_) => {}
                Err(error) => {
                    if installation_replaced(&error) { return Err(error); }
                    report_failure(report, error);
                }
            }
        }
    }
    if refresh_after_delivery {
        report.open_changed |= reconcile_catalog(&transport, db, library, &account, &bootstrap, key.as_ref()).await?;
    }
    // Trash/purge contain no financial plaintext and remain available with a locked key.
    // Unknown content outcomes above are settled before any lifecycle sequence is allocated;
    // restore alone waits for a key because it must authenticate and re-seal retained content.
    if let Err(error) = drain_lifecycle(&transport, db, library, &account, &bootstrap, key.as_ref(), access).await {
        if installation_replaced(&error) { return Err(error); }
        report_failure(report, error);
    }
    if key.is_none() {
        if report.state != "attention" { report.state = "locked"; }
        return Ok(None);
    }
    let key = key.unwrap();
    if access!=ContentAccess::Paused {
        if let Err(error)=sharing::maintain(&transport,db,library,&bootstrap,&key).await{
            report_failure(report, error);
        }
    }
    // Catalog cursors also advance while locked. Decode cached metadata after unlocking,
    // even when an evicted budget has no subsequent event or download.
    let cached = library.lock().catalog_heads(&account)?;
    let mapped = library.lock().mapped_remote_ids(&account)?;
    let has_legacy = cached.iter().any(|row| row.metadata["payload"]["format"] == "legacy-v1");
    let account_budgets = account_budget_ids(&cached, &generation);
    for cached in cached {
        let head: Head = serde_json::from_value(cached.metadata).map_err(|e| e.to_string())?;
        if head.key_generation == generation {
            if let Some((name, currency)) = sharing::content(&key,&bootstrap,&head).ok().and_then(|k|metadata(&k,&head)) {
                if name != cached.name
                    || currency != cached.currency
                    || !mapped.contains(&head.budget_id)
                {
                    observe(library, &account, &bootstrap, Some(&key), &head)?;
                }
            }
        }
    }
    // Budgets sync unless someone says otherwise. Without a plan nothing could upload, so
    // nothing is given an identity it can't use (`takes_private`).
    if access == ContentAccess::Publish {
        enroll_local(library, &account, &account_budgets)?;
    }
    let entries = library.lock().sync_entries()?;
    let state = library.lock().account_state(&account)?;
    let lifecycle_errors = state["lifecycleErrors"].clone();
    // In these someone else's device has to send this account the present key.
    let waiting_for_key = |entry: &budgets::Listing| entry.account_id.as_deref() == Some(&account)
        && state["resourceHolds"].as_array().is_some_and(|held| held.iter().any(|id| id.as_str() == entry.remote_id.as_deref()));
    for entry in entries.into_iter().filter(|entry| !someone_elses(entry, &account)) {
        let mut outcome = if let Some(error) = entry_errors.remove(&entry.id) {
            report_entry(&entry,"error",Some(error))
        } else if entry.account_id.is_none() {
            report_entry(&entry, "local_only", unlinked_legacy_copy(&entry, &account_budgets))
        } else if entry.account_id.as_deref() != Some(&account) {
            report_entry(
                &entry,
                "signed_out",
                Some(t!("This budget belongs to another account.")),
            )
        } else if after_reset.contains(&entry.id) {
            // Left as it is for this pass (`reenroll_after_reset`).
            report_entry(&entry, "queued", None)
        } else if waiting_for_key(&entry) {
            report_entry(&entry, "waiting", Some("SHARING_HOLD: The present key isn't here yet.".into()))
        } else {
            match process_budget(
                &transport, db, library, &account, &bootstrap, &key, &entry, access, clean.get(&entry.id), open_clean, report,
            )
            .await
            {
                Ok(outcome) => outcome,
                Err(error) if error == DIVERGED => {
                    report.state = "attention";
                    preserve_divergence(db, library, &account, &bootstrap, &key, &entry, report)
                        .unwrap_or_else(|error| report_entry(&entry, "error", Some(error)))
                }
                Err(error) if installation_replaced(&error) => return Err(error),
                Err(error) if failure_state(&error) != "attention" => {
                    report_failure(report, error.clone());
                    report_entry(&entry, "queued", Some(error))
                }
                // A newer UrBudget made the cloud copy or the file: remembered where it was found
                // (`decrypt_entry`, `library_api::open_store`), never written.
                Err(error) if crate::format::is_update_required(&error) => {
                    report.state = "attention";
                    report_entry(&entry, "update_app", Some(error))
                }
                Err(error) => {
                    report.state = "attention";
                    report_entry(&entry, "error", Some(error))
                }
            }
        };
        if let Some(error) = lifecycle_errors.as_object().into_iter().flat_map(|e| e.values()).find(|e| e["localBudgetId"] == entry.id) {
            outcome.state = "error";
            outcome.message = error["message"].as_str().map(str::to_owned);
        }
        if matches!(outcome.state, "recovery" | "error" | "subscription_required") {
            report.state = "attention";
        }
        if entry.account_id.as_deref() == Some(&account) && entry.availability == "local"
            && !entry.missing && entry.lifecycle == "active"
            && !(outcome.state == "synced" && clean.contains_key(&entry.id))
            && matches!(outcome.state, "merged"|"uploaded"|"downloaded"|"synced"|"queued"|"waiting") {
            match library_api::with_store(db, library, &entry.id, |store| store.sync_notices(&account)) {
                Ok(Some((token, notes))) => {
                    for note in notes {
                        if !outcome.notes.contains(&note) { outcome.notes.push(note); }
                    }
                    outcome.notice_token = Some(token);
                }
                Ok(None) => {}
                Err(error) => {
                    report.state = "attention";
                    outcome.state = "error";
                    outcome.message = Some(error);
                }
            }
        }
        library.lock().set_entry_status(&entry.id, outcome.state)?;
        report.budgets.push(outcome);
    }
    // Edits and lifecycle requests take priority over maintenance. A durable
    // conversion uses the same delivery slot and retry protocol as an edit.
    if !crate::format::COMPATIBILITY_RELEASE && has_legacy && access == ContentAccess::Publish && bootstrap["convertLegacy"] == true
        && prepare_backoff(&bootstrap).is_none() && library.lock().pending_delivery(&account)?.is_none() {
        conversion::run(&transport,db,library,&account,&bootstrap,&key).await?;
    }
    // Invited households may sync under the owner's subscription. Evaluate
    // the budgets actually processed before reporting a successful pass.
    let active = access == ContentAccess::Publish
        || (access == ContentAccess::ReadOnly && report.budgets.iter().any(|b| {
            matches!(b.state, "synced" | "downloaded" | "uploaded" | "merged")
        }));
    Ok(if active && bootstrap["deviceReports"] == 1
        && library.lock().pending_delivery(&account).is_ok_and(|p| p.is_none())
    {
        device_list::Completion::capture(&transport, &bootstrap)
    } else {
        None
    })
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
    let ledger_path = library.lock().data_dir().join(super::sync::LEDGER);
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
    if tracked.is_empty() { return Ok(()); }
    let candidates: Vec<_> = library
        .lock()
        .sync_entries()?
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
                    writers: Default::default(),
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
/// (`create_owned`, `enable`), so a budget kept only here that has the id of one of these is
/// this device's v1 copy of it, and the account's own budget is in the library beside it. That
/// includes copies a device forked before linking could follow a rewritten head.
fn account_budget_ids(heads: &[budgets::CatalogHead], generation: &str) -> std::collections::BTreeSet<String> {
    heads.iter()
        .filter(|h| h.state == "active" && h.key_generation == generation)
        .map(|h| h.budget_id.clone())
        .collect()
}
/// What a budget kept only on this device says on its row when it is a v1 copy of one of the
/// account's budgets that couldn't be linked to it (`adopt_legacy_bindings`).
fn unlinked_legacy_copy(entry: &budgets::Listing, account_budgets: &std::collections::BTreeSet<String>) -> Option<String> {
    (entry.account_id.is_none() && entry.lifecycle == "active" && account_budgets.contains(&entry.id)).then(|| {
        t!("Kept on this device only. This copy's history couldn't be matched to the same budget in your account, which is in the library too. Compare the two and keep the one you want.")
    })
}

pub fn dismiss_notes(cloud: &Cloud, db: &Database, library: &Library, id:&str, token:&str) -> Result<()> {
    let account = cloud.selected_account().ok_or_else(|| t!("Sign in to your UrBudget account first."))?;
    library_api::with_store(db,library,id,|store|store.dismiss_notices(&account,token))
}

fn resume_newer_budget(
    db: &Database, library: &Library, entry: &budgets::Listing,
    account: &str, bootstrap: &Value, head: &Head,
) -> Result<()> {
    let id = &entry.id;
    if entry.account_id.as_deref() != Some(account) || head.state != "active"
        || entry.incarnation.as_deref() != Some(&head.incarnation)
        || bootstrap["keyGeneration"] != head.key_generation {
        return Err(t!("This budget was changed or reset in your account. This device's copy is kept: recover it from the budget library if it has anything you need."));
    }
    if !entry.missing {
        let desired = identity(account, bootstrap, head)?;
        library_api::with_store(db, library, id, |store| {
            if store.sync_binding()?.is_some_and(|b| b.identity != desired) {
                return Err(t!("This budget was changed or reset in your account. This device's copy is kept: recover it from the budget library if it has anything you need."));
            }
            store.set_sync_blocked(false)
        })?;
    }
    library.lock().resume_cancelled_deletion(id)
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
        .sync_entry(id)?
        .ok_or_else(|| t!("That budget no longer exists."))?;
    if entry.lifecycle != "active" {
        return Err(t!("Restore this budget or recover it as a copy before opening it."));
    }
    if entry.closed.is_some() {
        return Err(format!("ACCESS_CHANGED: {}", t!("Unlock sync on this device first.")));
    }
    if entry.missing || entry.availability == "evicted" {
        let _operation = cloud.sync.operation().await?;
        let (account, transport, mut bootstrap) = connect(cloud, library).await?;
        if entry.account_id.as_deref() != Some(&account) {
            return Err(t!("Sign in to the account that owns this budget."));
        }
        let key = held_key(cloud, &account, &bootstrap)
            .ok_or_else(|| t!("Unlock sync on this device first."))?;
        sharing::ensure(&transport, library, &mut bootstrap, &key).await?;
        reconcile_catalog(&transport, db, library, &account, &bootstrap, Some(&key)).await?;
        let access = ContentAccess::for_account(&library.lock().account_state(&account)?, &bootstrap, true);
        entry = library.lock().sync_entry(id)?.ok_or_else(|| t!("That budget no longer exists."))?;
        if !entry.missing { return Err("The local file changed during download.".into()); }
        entry.availability = "remote".into();
        let mut report = super::sync::Report::new("ok", None);
        let outcome = process_budget(
            &transport,
            db,
            library,
            &account,
            &bootstrap,
            &key,
            &entry,
            access,
            None,
            true,
            &mut report,
        )
        .await?;
        if !matches!(outcome.state, "downloaded" | "synced" | "uploaded") {
            return Err(outcome
                .message
                .unwrap_or_else(|| t!("This budget isn't ready to open yet. Sync, then try again.")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod deletion_review_tests {
    use super::*;
    #[test]
    fn authenticated_parents_and_unknown_effect_formats_are_distinct() {
        let first = json!({"parentVersion":"0"});
        assert!(check_parent(&first, 1).is_ok());
        assert!(check_parent(&first, 32).is_err());
        assert!(check_parent(&first, 0).is_err());
        assert!(check_parent(&json!({"parentVersion":"31"}), 32).is_ok());
        assert!(crate::format::is_update_required(&check_effect_format(Some(11)).unwrap_err()));
        assert!(check_effect_format(Some(10)).is_ok());
        assert!(!crate::format::is_update_required(&check_effect_format(None).unwrap_err()));
    }

    #[test]
    fn both_protocols_seal_only_the_changed_field_alongside_the_recovery_checkpoint() {
        use urbudget_core::{domain::Cleared, test_support};
        let key = [7; 32];
        let mut base = test_support::sample();
        base.transactions.push(test_support::purchase());
        let mut budget = base.clone();
        budget.transactions[0].status = Cleared::Uncleared;
        let context = json!({"format":"v2","accountId":"account","budgetId":"b",
            "incarnation":"i","keyGeneration":"7","parentVersion":"41","operationId":"op"});
        let (bytes, payload) = seal(&key, &context, &budget, Some(&base)).unwrap();
        assert_eq!(payload.context, context);
        assert!(!serde_json::to_string(&payload).unwrap().contains("uncleared"));
        let plain = crypto::open(&key, &aad(&context, false), &bytes).unwrap();
        for data in [plain, super::super::sync::encode_budget(1, &budget, Some(&base)).unwrap()] {
            let raw: Value = serde_json::from_slice(&crypto::decompress(&data).unwrap()).unwrap();
            assert_eq!(raw["format"], super::super::sync::FIELD_FORMAT);
            assert_eq!(raw["changes"]["fields"], json!({"transactions":{"rows":{
                "edit":{"tx":{"status":{"set":"uncleared"}}}
            }}}));
            let checkpoint: Budget = serde_json::from_value(raw["budget"].clone()).unwrap();
            assert_eq!(checkpoint, budget);
        }
    }

    #[test]
    fn retired_preview_envelopes_are_never_opened_as_snapshots() {
        for format in 5..=9 {
            let head: Head = serde_json::from_value(json!({
                "budgetId":"b","incarnation":"i","version":"1","state":"active",
                "keyGeneration":"1","updatedAt":"","updatedSequence":"1","device":"test"
            })).unwrap();
            let error = decode_checkpoint(&head, json!({"format":format,"budget":urbudget_core::test_support::sample()})).unwrap_err();
            assert!(crate::format::is_update_required(&error));
        }
    }

    #[test]
    fn upgraded_envelopes_keep_the_reader_guard_without_a_delta_or_after_undo() {
        let key = [9; 32];
        let context = json!({"format":"v2","accountId":"account","budgetId":"b",
            "incarnation":"i","keyGeneration":"7","parentVersion":"41","operationId":"op"});
        let mut b = urbudget_core::test_support::sample();
        b.schema_version = 4;
        for parent in [None, Some(&b)] {
            let (bytes, _) = seal(&key, &context, &b, parent).unwrap();
            let plain = crypto::open(&key, &aad(&context, false), &bytes).unwrap();
            let raw: Value = serde_json::from_slice(&crypto::decompress(&plain).unwrap()).unwrap();
            assert_eq!(raw["format"], super::super::sync::FACTS_FORMAT);
            assert_eq!(raw["budget"]["schemaVersion"], 4);
        }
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
        let ids = account_budget_ids(&library.lock().catalog_heads("account").unwrap(), "7");
        assert_eq!(ids.iter().map(String::as_str).collect::<Vec<_>>(), [v1_copy.as_str(), "made-on-v2"]);
        let entries = library.lock().list_all();
        let row = |id: &str| unlinked_legacy_copy(entries.iter().find(|e| e.id == id).unwrap(), &ids);
        assert!(row(&v1_copy).is_some_and(|m| m.starts_with("Kept on this device only.")));
        assert_eq!(row(&private), None);
    }
    #[test]
    fn restore_tracks_one_deletion_through_conversion_but_never_another_incarnation() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = budgets::Budgets::load(dir.path()).unwrap();
        let id = catalog.observe_catalog(&budgets::CatalogHead {
            account_id:"account".into(), key_generation:"1".into(), catalog_epoch:"epoch".into(),
            budget_id:"remote".into(), incarnation:"original".into(), version:"2".into(), state:"trashed".into(),
            name:"Budget".into(), currency:"SAR".into(), metadata:json!({"deletedAt":"first"}),
        }).unwrap();
        catalog.queue_restore(&id, "account").unwrap();
        let mut job = catalog.jobs().unwrap().pop().unwrap();
        let bootstrap = json!({"catalogEpoch":"epoch"});
        let mut converted = Head {
            budget_id:"remote".into(), incarnation:"original".into(), version:"3".into(), key_generation:"1".into(),
            state:"trashed".into(), payload:None, updated_sequence:"3".into(),updated_at:super::super::sync::now(),
            deleted_at:Some("first".into()),retained_until:None,device:"peer".into(),legacy:None, budget_uid: None, access: None,
        };
        assert!(restore_matches(&catalog, &job, &converted, &bootstrap).unwrap());
        assert!(!restore_matches(&catalog, &job, &converted, &json!({"catalogEpoch":"reset"})).unwrap());
        converted.incarnation = "another".into();
        assert!(!restore_matches(&catalog, &job, &converted, &bootstrap).unwrap());
        converted.incarnation = "original".into();
        converted.deleted_at = Some("second".into());
        assert!(!restore_matches(&catalog, &job, &converted, &bootstrap).unwrap());
        converted.deleted_at = Some("first".into());
        job.payload = json!({"accountId":"account"});
        assert!(!restore_matches(&catalog, &job, &converted, &bootstrap).unwrap());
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
            state:"active".into(), payload:None, updated_sequence:"3".into(),updated_at:super::super::sync::now(),deleted_at:None,retained_until:None,device:"peer".into(),
            legacy:None, budget_uid: None, access: None,
        };
        assert!(interrupted_cancellation(&library,&entry,&head).unwrap().is_none(), "observed remote tombstones are not local delete intents");
        let job = budgets::LifecycleJob {
            operation_id:"local-trash".into(),local_budget_id:Some(id),kind:"trash".into(),
            payload:json!({"accountId":"account"}),state:"pending".into(),receipt:None,
        };
        library.lock().enqueue_job(&job).unwrap();
        library.lock().finish_job(&job.operation_id,&json!({"outcome":"rejected","code":"conflict"})).unwrap();
        assert_eq!(interrupted_cancellation(&library,&entry,&head).unwrap().unwrap().operation_id,job.operation_id,
            "a crash after rejected local CAS still restores its review marker");
        let conflict = budgets::LifecycleJob {
            kind:"deletion_conflict".into(), payload:json!({"newHead":head}), ..job.clone()
        };
        assert!(deletion_conflict_applies(&conflict,&head));
        head.incarnation="restored".into();
        assert!(!deletion_conflict_applies(&conflict,&head), "a persisted review marker cannot block a later restore");
        assert!(interrupted_cancellation(&library,&entry,&head).unwrap().is_none(),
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
            let (bytes, payload) = seal(&key, &context, budget, None).unwrap();
            let head = Head {
                budget_id: "remote".into(), incarnation: "first".into(), version: "9".into(), key_generation: "7".into(),
                state: "active".into(), payload: Some(payload), updated_sequence: "9".into(), updated_at: super::super::sync::now(),
                deleted_at: None, retained_until: None, device: "newer-phone".into(), legacy: None, budget_uid: None, access: None,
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

    #[test]
    fn signing_in_after_a_preview_does_not_queue_its_newer_local_file() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        let id = {
            let mut catalog = runtime.library.lock();
            let id = catalog.create().unwrap();
            let preview = Budget { schema_version: 5, ..Budget::default() };
            crate::library_api::fill_new(&mut catalog, &id, &preview).unwrap();
            catalog.set_account_state("test", &json!({"enabled":true,"protocol":2})).unwrap();
            id
        };
        let joined = enroll_local(&runtime.library, "test", &Default::default()).unwrap();
        assert_eq!(joined, usize::from(!crate::format::COMPATIBILITY_RELEASE));
        let entry = runtime.library.lock().sync_entry(&id).unwrap().unwrap();
        assert_eq!(entry.account_id.is_none(), crate::format::COMPATIBILITY_RELEASE);
    }

    #[test]
    fn a_guests_own_budgets_stay_here_until_there_is_a_plan_for_them() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        let state = |active: bool| json!({"enabled":true,"protocol":2,"bootstrap":{"entitlement":{"active":active,"available":true}}});
        let id = {
            let mut catalog = runtime.library.lock();
            let id = catalog.create().unwrap();
            crate::library_api::fill_new(&mut catalog, &id, &Budget::default()).unwrap();
            catalog.set_account_state("lina", &state(false)).unwrap();
            id
        };
        let account = || runtime.library.lock().list_all().into_iter().find(|entry| entry.id == id).unwrap().account_id;
        assert_eq!(enroll_local(&runtime.library, "lina", &Default::default()).unwrap(), 0);
        assert_eq!(account(), None);
        assert!(!runtime.library.lock().device_only(&id).unwrap(), "nobody chose to keep it here");
        runtime.library.lock().set_account_state("lina", &state(true)).unwrap();
        assert_eq!(enroll_local(&runtime.library, "lina", &Default::default()).unwrap(), 1);
        assert_eq!(account().as_deref(), Some("lina"));
    }

    #[test]
    fn sync_says_nothing_of_a_budget_shared_with_someone_who_was_signed_in_here_before() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        urbudget_core::gate::install(folder.path(), std::sync::Arc::new(|account| if account == "sam" { urbudget_core::gate::Answer::Open } else { urbudget_core::gate::Answer::SignIn }));
        let mut catalog = runtime.library.lock();
        for (account, remote, name, metadata) in [("sam", "own", "Home", json!({"access": {"role": "owner"}})),
            ("lina", "grant_1", "Home, as shared with Lina", json!({"access": {"role": "viewer"}})), ("lina", "hers", "Lina's own", json!({}))] {
            catalog.observe_catalog(&budgets::CatalogHead {
                account_id: account.into(), key_generation: "1".into(), catalog_epoch: "epoch".into(), budget_id: remote.into(), incarnation: "first".into(),
                version: "1".into(), state: "active".into(), name: name.into(), currency: "SAR".into(), metadata,
            }).unwrap();
        }
        // Her own private budget keeps its line: the library lists it, and it isn't syncing.
        let mut said: Vec<_> = catalog.sync_entries().unwrap().into_iter().filter(|entry| !someone_elses(entry, "sam")).map(|entry| entry.name).collect();
        said.sort();
        assert_eq!(said, ["Home", "Lina's own"]);
    }
}
