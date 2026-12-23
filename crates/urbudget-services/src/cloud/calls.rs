//! Every account and sync method by the name the apps send, its parameters an object, answered
//! as JSON. One entry for both hosts: the phones' runtime (`runtime::Runtime::dispatch`) and the
//! desktop's single host command (`cloud_call` in desktop/src-tauri).
use super::{live, pairing, recovery, sync, v2, Cloud};
use crate::{Database, Library};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

/// The methods `dispatch` answers. Not every `sync_` method is sync's: `sync_ynab` is YNAB's.
pub const METHODS: &[&str] = &[
    "cloud_status", "account_start", "account_verify", "account_overview", "account_sign_out", "account_open",
    "account_delete", "sync_household", "sync_resources", "sync_membership", "sync_now", "sync_enable", "sync_signal", "sync_wait", "sync_stop_wait", "sync_dismiss_notes",
    "sync_key_info", "sync_devices", "sync_remove_device", "sync_setup", "sync_unlock", "sync_upgrade", "sync_reset", "sync_recovery_create",
    "sync_recovery_unsaved", "sync_recovery_saved", "sync_pair_offer", "sync_pair_state", "sync_pair_cancel",
    "sync_pair_approve", "sync_pair_request", "sync_pair_wait", "sync_download", "sync_lock",
];

/// Whether `method` is one of `dispatch`'s.
pub fn handles(method: &str) -> bool {
    METHODS.contains(&method)
}

fn value<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}
fn field<T: DeserializeOwned>(p: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(p.get(key).cloned().ok_or_else(|| format!("Missing {key}."))?).map_err(|e| format!("Invalid {key}: {e}"))
}
fn optional<T: DeserializeOwned>(p: &Value, key: &str) -> Result<Option<T>, String> {
    match p.get(key).filter(|v| !v.is_null()) {
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|e| format!("Invalid {key}: {e}")),
        None => Ok(None),
    }
}
fn done(result: Result<(), String>) -> Result<Value, String> {
    result.map(|_| Value::Null)
}

/// Runs one account or sync method:
/// - `cloud_status` → `Status`.
/// - `account_start {email}`, `account_verify {email, code}` → `Status`, `account_overview`,
///   `account_sign_out` → `Status`, `account_open {next}`, `account_delete {confirm}` → `Status`.
/// - `sync_now {openClean?, automatic?}` → the pass's `Report`. `openClean` (default true) says
///   the open budget has no unsaved edits; only the desktop window ever has some.
/// - `sync_enable {enabled, ids?}` → `Status`; `sync_signal`, `sync_wait` → `{wake}`,
///   `sync_stop_wait`, `sync_dismiss_notes {id, token}`.
/// - `sync_key_info` → `{exists, secret, recovery, protocol}`; `sync_devices` → `{devices}`.
/// - `sync_setup {passphrase?}`, `sync_unlock {secret}`, `sync_upgrade {passphrase?}`,
///   `sync_reset {passphrase?}` → `{created, protocol, recoveryCode?}`.
/// - `sync_recovery_create` → `{recoveryCode}`, `sync_recovery_unsaved` → `{recoveryCode}` or
///   null, `sync_recovery_saved`.
/// - `sync_pair_offer` and `sync_pair_request` → `{id, code, qr, expiresAt}`,
///   `sync_pair_state {id}` → `{waiting, collected}`, `sync_pair_cancel {id}`,
///   `sync_pair_approve {code}`, `sync_pair_wait {code}` → `{ready, …}`.
/// - `sync_download {id}` → the id; `sync_lock`.
///
/// Methods with no answer answer null.
pub async fn dispatch(cloud: &Cloud, db: &Database, library: &Library, method: &str, p: &Value) -> Result<Value, String> {
    let prior=cloud.selected_account();
    let result = call(cloud, db, library, method, p).await;
    if method=="sync_lock" || cloud.selected_account()!=prior {
        v2::close_unreadable(db,library)?;
    }
    // The account's own answers are already in the app's language (`super::failure`).
    if method.starts_with("sync_") { result.map_err(super::told::answer) } else { result }
}
async fn call(cloud: &Cloud, db: &Database, library: &Library, method: &str, p: &Value) -> Result<Value, String> {
    let text = |key: &str| field::<String>(p, key);
    match method {
        "cloud_status" => value(cloud.status_with_library(library)),
        "account_start" => super::account_start(cloud, text("email")?).await,
        "account_verify" => value(super::account_verify(cloud, text("email")?, text("code")?).await?),
        "account_overview" => super::account_overview(cloud).await,
        "account_sign_out" => value(super::account_sign_out(cloud).await?),
        "account_open" => done(super::account_open(cloud, text("next")?).await),
        "account_delete" => value(super::account_delete(cloud, text("confirm")?,optional(p,"closeOwned")?).await?),
        "sync_household" => v2::household(cloud,db,library,p).await,
        "sync_resources"|"sync_membership"=>v2::resources(cloud,db,library,(method=="sync_membership").then_some(p)).await,
        "sync_now" => {
            let open_clean = optional::<bool>(p, "openClean")?.unwrap_or(true);
            value(sync::sync_pass(cloud, db, library, open_clean, p["automatic"] == true).await?)
        }
        "sync_enable" => {
            // A completed pause fences the next publication across processes.
            let _operation = cloud.sync.operation().await?;
            value(v2::enable(cloud, library, field(p, "enabled")?, &optional::<Vec<String>>(p, "ids")?.unwrap_or_default())?)
        }
        "sync_signal" => {
            live::saved(cloud);
            Ok(Value::Null)
        }
        "sync_wait" => Ok(json!({ "wake": live::wait(cloud, library).await? })),
        "sync_stop_wait" => {
            live::stop(cloud);
            Ok(Value::Null)
        }
        "sync_dismiss_notes" => done(v2::dismiss_notes(cloud, db, library, &text("id")?, &text("token")?)),
        "sync_key_info" => sync::sync_key_info(cloud, library).await,
        "sync_remove_device" => v2::remove_device(cloud, library, &text("id")?).await,
        "sync_devices" => v2::devices(cloud, library).await,
        // Without a passphrase these make a recovery code here and answer with it as `recoveryCode`.
        "sync_setup" => sync::sync_setup(cloud, db, library, optional(p, "passphrase")?).await,
        // Whatever was scanned or typed: a device code, the recovery code or the passphrase.
        "sync_unlock" => sync::sync_unlock(cloud, db, library, text("secret")?).await,
        "sync_upgrade" => sync::sync_upgrade(cloud, db, library, optional(p, "passphrase")?).await,
        "sync_reset" => sync::sync_reset(cloud, db, library, optional(p, "passphrase")?,optional(p,"closeOwned")?).await,
        "sync_recovery_create" => recovery::create(cloud, library).await,
        "sync_recovery_unsaved" => recovery::unsaved_code(cloud, library),
        "sync_recovery_saved" => done(recovery::saved(cloud, library)),
        "sync_pair_offer" => pairing::offer(cloud, library).await,
        "sync_pair_state" => pairing::state(cloud, &text("id")?).await,
        "sync_pair_cancel" => done(pairing::cancel(cloud, &text("id")?).await),
        "sync_pair_approve" => done(pairing::approve(cloud, library, &text("code")?).await),
        "sync_pair_request" => pairing::request(cloud),
        "sync_pair_wait" => pairing::wait(cloud, db, library, &text("code")?).await,
        "sync_download" => value(sync::sync_download(cloud, library, text("id")?).await?),
        "sync_lock" => done(sync::sync_lock(cloud).await),
        _ => Err(format!("Unknown cloud method: {method}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_each_cloud_method_once_and_nothing_else_that_starts_like_one() {
        let unique: std::collections::BTreeSet<_> = METHODS.iter().collect();
        assert_eq!(unique.len(), METHODS.len(), "a method is listed twice");
        assert!(METHODS.iter().all(|m| m.starts_with("sync_") || m.starts_with("account_") || *m == "cloud_status"));
        // YNAB's capture starts like a sync method and isn't one; protocol 1's methods are gone.
        for other in ["sync_ynab", "sync_track", "sync_resolve", "sync_remove", "sync_has_key", "sync_status"] {
            assert!(!handles(other), "{other}");
        }
    }
}
