//! What the apps call to sync: turning sync on, unlocking it, a pass, a new key, and the move of
//! an account from the first sync. How budgets sync is in `v2`.
//!
//! Accounts from before the new sync ("protocol 1") no longer sync here. Their budgets stay on
//! this device, readable and editable, each pass says the account needs the move, and the move
//! is offered (`Status::upgrade_available`, `sync_upgrade`). What protocol 1 left on this device
//! is kept only for that move: the key saved when its passphrase was entered here stands in for
//! the passphrase (`v2::verified_key`), and its ledger of what was synced (`LEDGER`) links each
//! budget to its moved cloud copy (`v2::adopt_legacy_bindings`).
use crate::t;
use super::{crypto, service, vault, Cloud};
#[cfg(any(test, feature = "test-support"))]
use crate::domain::Budget;
use crate::{Database, Library};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where protocol 1 saved the account's key on this device.
const KEY_SERVICE: &str = "com.urbudget.sync-key";
/// Protocol 1's ledger in the data folder: `{budgets: {id: {revision, localRevision}}, generation}`,
/// the server revision and this device's saved revision of each budget at its last sync there.
pub(super) const LEDGER: &str = "sync-state.json";
#[cfg(any(test, feature = "test-support"))]
pub(super) const FIELD_FORMAT: u32 = 3;
#[cfg(any(test, feature = "test-support"))]
pub(super) const FACTS_FORMAT: u32 = 4;
pub(super) const ORDERED_FORMAT: u32 = 5;

/// What sync did or needs, budget by budget.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetSync {
    pub id: String,
    pub name: String,
    /// The budget's currency. Absent when this device has no copy to read it from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// "synced", "uploaded", "downloaded", "merged", "cloud_only", "local_only", "waiting",
    /// "queued", "update_app", "error" and the library's own states (`v2::decorate_status`).
    pub state: &'static str,
    pub device: Option<String>,
    pub updated_at: Option<String>,
    pub message: Option<String>,
    /// What a merge decided on its own that the person may want to know.
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice_token: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedBudget {
    pub id: String,
    /// Opaque saved snapshot token; empty when this identity has no readable local content.
    pub revision: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessChange {
    pub id:String,
    pub access_revision:String,
    pub can_read:bool,
    pub can_write:bool,
    pub can_manage:bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all="camelCase")]
pub struct Report {
    #[serde(default)]
    pub access_changes: Vec<AccessChange>,
    pub at: String,
    /// "ok", "signed_out", "locked", "subscription_required", "offline", "waiting", "attention"
    /// or "error".
    pub state: &'static str,
    pub message: Option<String>,
    pub budgets: Vec<BudgetSync>,
    /// The open budget was replaced by a downloaded version: the window reloads it.
    pub open_changed: bool,
    /// V2 consumers target the current local identity; the legacy boolean remains compatible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_budgets: Option<Vec<ChangedBudget>>,
    /// A prior background pass may have already applied the incoming changes.
    /// Let the window compare its displayed revision even after a quiet pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_version: Option<String>,
}
impl Report {
    /// A report made now in `state`, with nothing synced yet.
    pub fn new(state: &'static str, message: Option<String>) -> Self {
        Report { access_changes:vec![], at: now(), state, message, budgets: vec![], open_changed: false, changed_budgets: None, active_revision: None, library_version: None }
    }
    /// The report as people read it: its messages and each budget's (`told`).
    pub(super) fn told(mut self) -> Self {
        for message in self.budgets.iter_mut().map(|budget| &mut budget.message).chain([&mut self.message]) {
            *message = message.take().map(super::told::in_pass);
        }
        self
    }
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// This computer has the sync key (the passphrase was entered here).
    pub unlocked: bool,
    pub protocol: u8,
    pub enabled: bool,
    /// The account still syncs on protocol 1, has a passphrase, and urbudget.app accepts moving
    /// it to the new sync (`sync_upgrade`). From the bootstrap saved by the last sync.
    pub upgrade_available: bool,
    /// Moving needs the passphrase: this device has no saved key that opens the account's key
    /// check. When false, `sync_upgrade` moves it with the key this device already has.
    pub upgrade_needs_passphrase: bool,
    /// What the account's key is made from, as far as this device last heard: `"code"` for a
    /// recovery code the app made, `"passphrase"` for one someone chose. `None` when the
    /// account has no key, or this device hasn't asked yet.
    pub secret: Option<&'static str>,
    /// The server holds a recovery copy of the key: a replacement recovery code was made.
    pub recovery: bool,
    /// This device holds a recovery code the person hasn't confirmed saving
    /// (`sync_recovery_unsaved` shows it, `sync_recovery_saved` lets go of it).
    pub recovery_unsaved: bool,
    /// Sync was reset on another device since this one last synced, and this one hasn't been
    /// added again: the screen says why it asks to unlock.
    pub reset_elsewhere: bool,
    pub last: Option<Report>,
}

/// The only update an older reader can keep making on an unconverted
/// schema 2 plan. There is no posting, assignment, or target change.
#[cfg(any(test, feature = "test-support"))]
pub(super) fn advisory_only(base: &Budget, budget: &Budget) -> bool {
    base.schema_version == 2
        && budget.schema_version == 2
        && base.transactions.is_empty()
        && budget.transactions.is_empty()
        && base.assignments.is_empty()
        && budget.assignments.is_empty()
        && base.extra.is_empty()
        && budget.extra.is_empty()
        && base.name == budget.name
        && base.currency == budget.currency
        && base.accounts == budget.accounts
        && base.categories.len() == budget.categories.len()
        && base
            .categories
            .iter()
            .zip(&budget.categories)
            .all(|(a, b)| {
                if a == b {
                    return true;
                }
                let mut prior = a.clone();
                let mut next = b.clone();
                prior.extra.remove(urbudget_core::forecast_treatment::KEY);
                next.extra.remove(urbudget_core::forecast_treatment::KEY);
                prior == next
            })
}

/// The change set and checkpoint share one authenticated ciphertext. The server
/// receives neither field paths nor record identifiers. The envelope gates incompatible mergers.
#[cfg(any(test, feature = "test-support"))]
pub(super) fn encode_budget(
    format: u32,
    budget: &Budget,
    parent: Option<&Budget>,
    authored: Option<&Value>,
) -> Result<Vec<u8>, String> {
    encode_with_writers(format, budget, parent, authored, None)
}

#[cfg(any(test, feature = "test-support"))]
pub(super) fn encode_with_writers(
    format: u32,
    budget: &Budget,
    parent: Option<&Budget>,
    authored: Option<&Value>,
    writers: Option<&urbudget_core::sync_storage::Writers>,
) -> Result<Vec<u8>, String> {
    let format = if authored.is_some() {
        ORDERED_FORMAT
    } else if budget.schema_version >= 4 || parent.is_some_and(|base| base.schema_version >= 4) {
        FACTS_FORMAT
    } else if parent.is_some_and(|base| !advisory_only(base, budget)) {
        FIELD_FORMAT
    } else {
        format
    };
    crate::format::check_checkpoint(budget, format as u64)?;
    #[derive(Serialize)]
    struct Publication<'a> {
        format: u32,
        app: &'static str,
        budget: &'a Budget,
        changes: Value,
        #[serde(skip_serializing_if = "Option::is_none")]
        ordered: Option<&'a Value>,
        // A checkpoint must preserve later identical writes too. Readers that
        // predate writer tracking can still read the same budget.
        #[serde(skip_serializing_if = "Option::is_none")]
        writers: Option<&'a urbudget_core::sync_storage::Writers>,
    }
    let encode = |changes, ordered| {
        let bytes = serde_json::to_vec(&Publication {
            format,
            app: env!("CARGO_PKG_VERSION"),
            budget,
            changes,
            ordered,
            writers,
        })
        .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > crypto::MAX_PLAINTEXT {
            return Ok(None);
        }
        crypto::compress(&bytes).map(Some)
    };
    if let Some(base) = parent {
        if let Some(bytes) = encode(
            urbudget_core::sync_changes::describe(Some(base), budget),
            authored,
        )? {
            // Leave space for the magic, nonce and authentication tag.
            if bytes.len() + 44 <= 50 * 1024 * 1024 {
                return Ok(bytes);
            }
        }
    }
    // A new incarnation has no common parent. A bulk edit at the size limit
    // also uses a checkpoint. Peers can derive its net changes from their base.
    encode(urbudget_core::sync_changes::describe(None, budget), None)?
        .ok_or_else(|| t!("This synced budget is too large to open."))
}

/// The one cloud operation at a time, the last pass's report, and what protocol 1 left here.
pub struct Engine {
    /// The data folder: the operation's lock file and protocol 1's ledger are in it.
    dir: PathBuf,
    last: Mutex<Option<Report>>,
    /// Where the system has no credential store, the key lasts until the app closes.
    memory_key: Mutex<Option<crypto::Key>>,
    /// One cloud operation at a time, also coordinated with other app processes.
    running: tokio::sync::Mutex<()>,
}

pub(crate) struct Operation<'a> {
    _local: tokio::sync::MutexGuard<'a, ()>,
    _file: std::fs::File,
}

pub(super) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

impl Engine {
    pub fn load(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.to_owned(),
            last: Mutex::new(None),
            memory_key: Mutex::new(None),
            running: tokio::sync::Mutex::new(()),
        }
    }
    pub(crate) async fn operation(&self) -> Result<Operation<'_>, String> {
        let local = self.running.lock().await;
        let path = self.dir.join("cloud-operation.lock");
        // Waiting on another process must not block the async executor or UI thread.
        let file = tokio::task::spawn_blocking(move || -> Result<std::fs::File, String> {
            let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false)
                .open(path).map_err(|e| e.to_string())?;
            vault::lock_exclusive(&file).map_err(|e| e.to_string())?;
            Ok(file)
        }).await.map_err(|e| e.to_string())??;
        Ok(Operation { _local: local, _file: file })
    }
    /// The key protocol 1 saved here when the passphrase was entered, if any.
    pub(super) fn key(&self) -> Option<crypto::Key> {
        if vault::store().is_some() {
            vault::read(&service(KEY_SERVICE))
                .and_then(|k| URL_SAFE_NO_PAD.decode(k).ok())
                .and_then(|k| k.try_into().ok())
        } else {
            *self.memory_key.lock().unwrap_or_else(|e| e.into_inner())
        }
    }
    pub(super) fn set_key(&self, key: Option<crypto::Key>) -> Result<(), String> {
        match key {
            Some(key) if vault::store().is_some() => vault::save(&service(KEY_SERVICE), &URL_SAFE_NO_PAD.encode(key)),
            other => {
                vault::delete(&service(KEY_SERVICE))?;
                *self.memory_key.lock().unwrap_or_else(|e| e.into_inner()) = other;
                Ok(())
            }
        }
    }
    /// Where protocol 1's ledger is.
    pub(super) fn ledger(&self) -> PathBuf {
        self.dir.join(LEDGER)
    }
    /// Forgets protocol 1's ledger: nothing it synced can be linked to the cloud any more.
    fn forget_ledger(&self) -> Result<(), String> {
        match std::fs::remove_file(self.ledger()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
    /// What an account still on protocol 1 says before `v2::decorate_status` adds the rest:
    /// unlocked where its key was saved here.
    pub fn status(&self) -> Status {
        Status {
            unlocked: self.key().is_some(),
            protocol: 1,
            enabled: self.key().is_some(),
            upgrade_available: false,
            upgrade_needs_passphrase: false,
            secret: None,
            recovery: false,
            recovery_unsaved: false,
            reset_elsewhere: false,
            last: self.last.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }
    /// Forgets the key and what was synced (signing out, or another account).
    pub fn forget(&self) -> Result<(), String> {
        self.forget_with(|| self.set_key(None))
    }
    pub(super) fn forget_with(&self, clear_key: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        clear_key()?;
        self.forget_ledger()?;
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }
    pub(super) fn finish(&self, report: Report) -> Report {
        let report = report.told();
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(report.clone());
        report
    }
}

/// Said when urbudget.app doesn't take this account to the new sync right now, and it isn't
/// there yet: nothing syncs, and nothing is changed.
fn unavailable() -> String {
    t!("The new sync isn't available for this account yet. Try again later.")
}

/// The account as urbudget.app sees it now, read fresh: `(account, bootstrap)`.
async fn probe(cloud: &Cloud, library: &Library) -> Result<(String, Value), String> {
    let _one = cloud.sync.operation().await?;
    super::v2::probe_bootstrap(cloud, library)
        .await
        .map_err(super::told::told)?
        .ok_or_else(super::told::offline)
}

pub async fn sync_now(cloud: &Cloud, db: &Database, library: &Library, open_clean: bool) -> Result<Report, String> {
    sync_pass(cloud, db, library, open_clean, false).await
}

pub async fn sync_pass(cloud: &Cloud, db: &Database, library: &Library, open_clean: bool, automatic: bool) -> Result<Report, String> {
    // Keep the before/after snapshots and publication in the same serialized
    // operation. A second pass cannot publish between the commit and invalidation.
    let _operation = match cloud.sync.operation().await {
        Ok(operation) => operation,
        Err(error) => return Ok(cloud.sync.finish(Report::new("error", Some(error)))),
    };
    let _pass = cloud.live.start(!automatic);
    // Publish only the final report. Even errors after a partial commit
    // must include its changed identities before any host can observe it.
    let result = async {
        if !super::v2::is_active(cloud, library)? {
            if let Some(report) = not_on_v2(cloud, db, library).await {
                return Ok(report);
            }
        }
        let before = super::notifications::capture(db, library)?;
        let result = super::v2::run(cloud, db, library, open_clean).await;
        super::notifications::finish(db, library, before, result)
    }.await;
    let report = result.unwrap_or_else(|error| Report::new("error", Some(error)));
    Ok(cloud.sync.finish(report))
}

/// A pass for an account this device doesn't know to be on the new sync: `None` once
/// urbudget.app says it is (moved on another device), when the pass syncs. An account still on
/// protocol 1 moves here, when the key this device saved for it opens its key check: nobody has
/// to find the move in Sync settings. Otherwise the pass syncs nothing and changes nothing, and
/// the report says why.
async fn not_on_v2(cloud: &Cloud, db: &Database, library: &Library) -> Option<Report> {
    if let Err(failure) = cloud.session() {
        return Some(Report::new("signed_out", Some(failure.message)));
    }
    let probed = super::v2::probe_bootstrap(cloud, library).await;
    match probed {
        Ok(Some((_, bootstrap))) => {
            let held = held_back(&bootstrap)?;
            if held.state == "attention"
                && super::v2::held_key(cloud, "", &bootstrap).is_some()
                && super::v2::move_with_saved_key(cloud, db, library).await.is_ok()
                && super::v2::is_active(cloud, library) == Ok(true)
            {
                return None;
            }
            Some(held)
        }
        Ok(None) => Some(Report::new("offline", Some(super::told::offline_pass()))),
        // As `v2::run` says it.
        Err(error) => {
            let state = if error.starts_with("OFFLINE:") {
                "offline"
            } else if cloud.token().is_none() {
                "signed_out"
            } else {
                "error"
            };
            Some(Report::new(state, Some(error)))
        }
    }
}

/// What a pass says for an account on protocol 1, from its bootstrap; `None` on the new sync.
/// - No key yet: `locked`, as for any account where sync isn't set up.
/// - urbudget.app doesn't take accounts to the new sync now: `error`, `unavailable`.
/// - Otherwise `attention`: the account needs the move. `not_on_v2` makes it with this device's
///   saved key; without one the sync screen asks for the passphrase (`Status::upgrade_available`).
fn held_back(bootstrap: &Value) -> Option<Report> {
    if bootstrap["protocol"] == 2 {
        return None;
    }
    Some(if !bootstrap["keyGeneration"].is_string() {
        Report::new("locked", None)
    } else if bootstrap["activationEnabled"] != true {
        Report::new("error", Some(unavailable()))
    } else {
        Report::new("attention", Some(t!("Move to the new sync in Sync settings to keep syncing. Your budgets are saved on this device.")))
    })
}

/// What the account's sync key is and how this device can get it, for the screen that sets
/// sync up or unlocks it, asked fresh:
/// - `exists`: the account has a key (another device set sync up).
/// - `secret`: what that key is made from, `"code"` (a recovery code) or `"passphrase"`.
/// - `recovery`: a replacement recovery code was made, so the server holds a recovery copy.
/// - `protocol`: 2 on the new sync, 1 for an account still to move there.
pub async fn sync_key_info(cloud: &Cloud, library: &Library) -> Result<Value, String> {
    let (_, bootstrap) = probe(cloud, library).await?;
    Ok(json!({
        "exists": bootstrap["keyGeneration"].is_string(),
        "secret": super::v2::secret_kind(&bootstrap),
        "recovery": bootstrap["recovery"].is_object(),
        "protocol": bootstrap["protocol"],
    }))
}

const WRONG_PASSPHRASE: &str = "That isn't the sync passphrase for this account.";
fn wrong_passphrase(error: &str) -> bool {
    error == WRONG_PASSPHRASE || error == t!("That isn't the sync passphrase for this account.")
}

/// Unlocks sync on this device with the account's `key`, as the right passphrase would. An
/// account still on protocol 1 moves to the new sync with it.
pub(super) async fn install(cloud: &Cloud, db: &Database, library: &Library, key: crypto::Key) -> Result<Value, String> {
    super::v2::try_unlock(cloud, db, library, super::v2::Secret::Key(key), false).await?.ok_or_else(unavailable)
}

/// Unlocks sync on a device that doesn't sync yet, with whatever the person scanned or typed:
/// a device code another device shows, the recovery code, or the passphrase. Never sets sync
/// up: an account with no key is told to turn it on. Answers as `sync_setup` does.
pub async fn sync_unlock(cloud: &Cloud, db: &Database, library: &Library, secret: String) -> Result<Value, String> {
    use super::codes::{self, Entry};
    let entry = codes::read(&secret)?;
    let key = match &entry {
        Entry::Device(code) => Some(super::pairing::accept(cloud, library, code).await?),
        Entry::Request(_) => return Err(super::pairing::belongs_on_a_syncing_device()),
        Entry::Recovery(code) => {
            let (account, bootstrap) = probe(cloud, library).await?;
            if !bootstrap["keyGeneration"].is_string() {
                return Err(super::v2::not_set_up());
            }
            let code = *code;
            let key = tokio::task::spawn_blocking(move || super::recovery::key_from_code(&account, &bootstrap, &code))
                .await
                .map_err(|e| e.to_string())?;
            Some(key.ok_or_else(|| t!("That isn't the recovery code for this account. Check it and try again."))?)
        }
        Entry::Mistyped | Entry::Other => None,
    };
    if let Some(key) = key {
        return install(cloud, db, library, key).await;
    }
    // Only a passphrase could be 24 code characters that aren't a code. Where the account's
    // key is made from a recovery code there is no passphrase, so it is a typo, said at once.
    let made_from_code = cloud
        .selected_account()
        .and_then(|account| library.lock().account_state(&account).ok())
        .is_some_and(|state| super::v2::secret_kind(&state["bootstrap"]) == Some("code"));
    if entry == Entry::Mistyped && made_from_code {
        return Err(codes::typo());
    }
    // Nor is anything else typed there a passphrase. Asked fresh, because another device may
    // since have reset this account with one.
    let info = sync_key_info(cloud, library).await?;
    if info["exists"] != true {
        return Err(super::v2::not_set_up());
    }
    if entry == Entry::Other && made_from_code && info["secret"] == "code" {
        return Err(t!("That isn't a code. Enter the 24 characters your other device shows, or your recovery code."));
    }
    if secret.chars().count() < 8 {
        return Err(t!("That isn't the sync passphrase for this account."));
    }
    sync_setup(cloud, db, library, Some(secret)).await.map_err(|error| match entry {
        Entry::Mistyped if wrong_passphrase(&error) => codes::typo(),
        _ => error,
    })
}

/// Unlocks sync on this device with the passphrase, or sets sync up on the account's first
/// device: with that passphrase, or with `None` and a recovery code made here, which the
/// answer carries as `recoveryCode`. Returns whether it was new (then this device's budgets
/// start syncing). An account still on protocol 1 moves to the new sync with its passphrase.
pub async fn sync_setup(cloud: &Cloud, db: &Database, library: &Library, passphrase: Option<String>) -> Result<Value, String> {
    let passphrase = passphrase.filter(|typed| !typed.is_empty());
    let result = super::v2::try_setup(cloud, db, library, passphrase.as_deref(), false).await?.ok_or_else(unavailable)?;
    // Sync was just turned on for this account, here: the budgets already on this device
    // start syncing.
    if result["created"] == true {
        super::v2::enroll_existing(cloud, library)?;
    }
    Ok(result)
}

/// Moves an account that still syncs on protocol 1 to the new sync (`Status::upgrade_available`).
/// With no passphrase, this device's saved key moves it when it opens the account's key check;
/// otherwise the passphrase is needed (`Status::upgrade_needs_passphrase`). Once moved, apps
/// that only speak protocol 1 are told to update before they sync again.
pub async fn sync_upgrade(cloud: &Cloud, db: &Database, library: &Library, passphrase: Option<String>) -> Result<Value, String> {
    let moved = match passphrase.filter(|p| !p.is_empty()) {
        // A recovery code makes the key from its text as shown, however it was typed here.
        Some(passphrase) => {
            let typed = match super::codes::read(&passphrase) {
                Ok(super::codes::Entry::Recovery(code)) => super::codes::encode(&code),
                _ => passphrase,
            };
            super::v2::try_setup(cloud, db, library, Some(&typed), false).await?
        }
        None => super::v2::try_saved_key(cloud, db, library).await?,
    };
    let moved = moved.ok_or_else(unavailable)?;
    // Recheck once it completes (Requests 35, 36 and 50): budgets needing the new format are
    // published only on protocol 2, so the account this device syncs with must be on it now.
    // Their bindings are made by the next sync pass (`v2::adopt_legacy_bindings`).
    if !super::v2::is_active(cloud, library)? {
        return Err(t!("The move to the new sync didn't finish on this device. Sync again to finish it."));
    }
    Ok(moved)
}

/// A new key: the cloud copies made with the old one are deleted, and this device's budgets
/// upload again. The key is made from `passphrase`, or with `None` from a recovery code made
/// here, which the answer then carries as `recoveryCode`.
///
/// The upload happens before this answers: the reset is followed by a sync pass, which gives
/// each budget that was syncing here a new identity under the new key and uploads it
/// (`v2::reenroll_after_reset`). The reset stands whatever that pass meets. Offline, or with no
/// subscription, the budgets stay in the library waiting to upload, and the next pass takes
/// them up. An imported account moves and resets in the same v2 transaction.
pub async fn sync_reset(cloud: &Cloud, db: &Database, library: &Library, passphrase: Option<String>,close_owned:Option<String>) -> Result<Value, String> {
    let passphrase = passphrase.filter(|typed| !typed.is_empty());
    let reset = super::v2::unlock_confirmed(cloud, db, library, passphrase.as_deref().map_or(super::v2::Secret::Generate,super::v2::Secret::Passphrase),true,close_owned.as_deref())
        .await?.ok_or_else(unavailable)?;
    // Its answer may carry the new recovery code, so nothing after the reset can fail it.
    let _ = sync_now(cloud, db, library, true).await;
    Ok(reset)
}

/// Brings a budget the account has in the cloud onto this device, under the id it has here.
pub async fn sync_download(cloud: &Cloud, library: &Library, id: String) -> Result<String, String> {
    super::v2::download(cloud, library, &id).await?;
    Ok(id)
}

/// Forgets the sync key on this device; the passphrase unlocks it again.
pub async fn sync_lock(cloud: &Cloud) -> Result<(), String> {
    let _one = cloud.sync.operation().await?;
    cloud.check_account()?;
    cloud.live.stop();
    super::v2::forget_keys(cloud, cloud.selected_account().as_deref())?;
    cloud.sync.set_key(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bootstrap(protocol: u8, key: bool, activation: bool) -> Value {
        json!({"protocol":protocol,"keyGeneration":key.then_some("3"),"activationEnabled":activation})
    }

    /// Protocol 1 no longer syncs here, and a pass says why without changing anything.
    #[test]
    fn a_pass_for_an_account_on_protocol_1_syncs_nothing_and_says_why() {
        for (activation, key) in [(true, true), (false, true), (true, false), (false, false)] {
            assert!(held_back(&bootstrap(2, key, activation)).is_none(), "the new sync syncs");
        }
        let unset = held_back(&bootstrap(1, false, true)).unwrap();
        assert_eq!((unset.state, unset.message), ("locked", None), "nothing to move: set sync up");
        assert_eq!(held_back(&bootstrap(1, false, false)).unwrap().state, "locked");
        let off = held_back(&bootstrap(1, true, false)).unwrap();
        assert_eq!(off.state, "error");
        assert_eq!(off.message.unwrap(), unavailable(), "no fallback while the new sync is off");
        let offered = held_back(&bootstrap(1, true, true)).unwrap();
        assert_eq!(offered.state, "attention");
        assert!(offered.message.unwrap().contains("Move to the new sync"));
        assert!(offered.budgets.is_empty());
    }

    /// A pass keeps errors with their codes while it runs; what it reports, and what the screen
    /// asks for later, is a sentence in the app's language.
    #[test]
    fn a_report_is_told_before_anyone_sees_it() {
        use crate::i18n::{with_language, Language};
        let row = |message: &str| BudgetSync {
            id: "home".into(), name: "Home".into(), currency: None, state: "update_app", device: None,
            updated_at: None, message: Some(message.into()), notes: vec![], notice_token: None,
        };
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::load(dir.path());
        with_language(Language::German, || {
            let mut report = Report::new("offline", Some("OFFLINE: Sync will retry when a connection is available.".into()));
            report.budgets = vec![row("UPDATE_REQUIRED: This budget uses a newer encrypted format."), row("rate_limited: Saved changes will retry after 2026-12-22T10:00:00Z.")];
            for shown in [engine.finish(report), engine.status().last.unwrap()] {
                assert_eq!(shown.message.as_deref(), Some("Du bist offline. Deine Änderungen sind auf diesem Gerät gespeichert und werden synchronisiert, sobald du wieder online bist."));
                assert_eq!(shown.budgets[0].message.as_deref(), Some("Aktualisiere UrBudget, um dieses Budget zu öffnen."));
                assert!(shown.budgets[1].message.as_deref().unwrap().starts_with("Die Synchronisierung ist gerade ausgelastet."));
            }
        });
    }

    #[test]
    fn forgetting_clears_the_saved_key_the_ledger_and_the_last_report() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::load(dir.path());
        std::fs::write(engine.ledger(), br#"{"budgets":{"b":{"revision":4,"localRevision":9}},"generation":2}"#).unwrap();
        engine.finish(Report::new("ok", None));
        let cleared = std::cell::Cell::new(false);
        engine.forget_with(|| { cleared.set(true); Ok(()) }).unwrap();
        assert!(cleared.get());
        assert!(!engine.ledger().exists());
        assert!(engine.status().last.is_none());
        // Twice is fine: there is nothing left to forget.
        engine.forget_with(|| Ok(())).unwrap();
        // A key that can't be cleared leaves the ledger, so the move can still link it.
        std::fs::write(engine.ledger(), b"{}").unwrap();
        assert!(engine.forget_with(|| Err("storage unavailable".into())).is_err());
        assert!(engine.ledger().exists());
    }
}
