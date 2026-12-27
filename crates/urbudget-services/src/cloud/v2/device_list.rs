//! Descriptive installation data. Never use a name or a version for identity,
//! permission, key possession, or admission to a new sync format.
use super::{t, Method, Transport};
use crate::cloud::sync::Report;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PLATFORM: &str = std::env::consts::OS;

pub(super) fn identify(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    request
        .header("X-Sync-Platform", PLATFORM)
        .header("X-Sync-Version", VERSION)
}

fn profile(platform: &str, version: &str) -> Option<String> {
    let name = match platform {
        "android" => "Android",
        "ios" => "iOS",
        "macos" => "macOS",
        "linux" => "Linux",
        "windows" => "Windows",
        _ => return None,
    };
    let valid = version.split('.').count() == 3
        && version
            .split('.')
            .all(|n| !n.is_empty() && n.len() <= 6 && n.bytes().all(|c| c.is_ascii_digit()));
    Some(if valid {
        format!("{name} · UrBudget {version}")
    } else {
        name.into()
    })
}

pub(super) fn row(raw: &Value, mine: &str) -> Value {
    let current = raw["installationId"] == mine;
    let info = if current {
        profile(PLATFORM, VERSION)
    } else {
        profile(
            raw["platform"].as_str().unwrap_or_default(),
            raw["appVersion"].as_str().unwrap_or_default(),
        )
    };
    let pending = raw["pending"] == 1 || raw["pending"] == true;
    let contact = raw["lastSeenAt"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
    let synced = raw["lastSyncedAt"]
        .as_str()
        .filter(|s| chrono::DateTime::parse_from_rfc3339(s).is_ok());
    // An old app only reported catalog contact. Never relabel it as success.
    let contact_note = contact.filter(|_| synced.is_none()).map(|time| {
        let date = time.date_naive().to_string();
        t!("Last contact {date}", date)
    });
    json!({
        "id": raw["installationId"], "name": raw["device"], "addedAt": raw["createdAt"],
        "lastSeenAt": raw["lastSeenAt"], "lastSyncedAt": synced, "current": current,
        "deviceInfo": info, "contactNote": contact_note,
        "pending": pending, "pendingNote": pending.then(|| t!("A sync is still in progress on this device.")),
        "updateNote": (raw["updated"] == 0 && !current)
            .then(|| t!("Open the latest version of UrBudget on this device.")),
    })
}

/// Captured while the pass still holds its own session, installation and key
/// scope. Only the final, post-notification report can authorize sending it.
pub(in crate::cloud) struct Completion {
    request: reqwest::RequestBuilder,
    installation: String,
}

impl Completion {
    pub(super) fn capture(transport: &Transport<'_>, bootstrap: &Value) -> Option<Self> {
        let request = transport
            .scoped(Method::POST, "/installations/synced", bootstrap)
            .ok()?;
        Some(Self {
            request,
            installation: transport.installation.clone(),
        })
    }

    pub(in crate::cloud) fn send(
        self,
        report: &Report,
        automatic: bool,
        engine: &crate::cloud::sync::Engine,
    ) {
        if !completed(report) {
            return;
        }
        let quiet = automatic
            && !report
                .budgets
                .iter()
                .any(|b| matches!(b.state, "uploaded" | "downloaded" | "merged"));
        let mut previous = engine
            .last_device_report
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if quiet
            && previous.as_ref().is_some_and(|(id, at)| {
                id == &self.installation && at.elapsed() < Duration::from_secs(120)
            })
        {
            return;
        }
        *previous = Some((self.installation, Instant::now()));
        // The device list must never hold the delivery slot, delay
        // edits, log a user out, or turn an accepted upload into a retry.
        tokio::spawn(async move {
            let _ = self.request.timeout(Duration::from_secs(3)).send().await;
        });
    }
}

fn completed(report: &Report) -> bool {
    report.state == "ok"
        && report.budgets.iter().all(|row| {
            matches!(
                row.state,
                "synced"
                    | "uploaded"
                    | "downloaded"
                    | "merged"
                    | "local_only"
                    | "evicted"
                    | "cloud_only"
                    | "trashed"
                    | "purged"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_is_not_a_success_and_version_is_not_permission() {
        let mut value = json!({"installationId":"old","lastSeenAt":"2026-12-24T12:34:00Z",
            "appVersion":"9.9.9","platform":"windows","updated":0,"pending":1});
        let old = row(&value, "mine");
        assert!(old["lastSyncedAt"].is_null());
        assert!(old["contactNote"].is_string());
        assert!(old["pendingNote"].is_string());
        assert!(old["updateNote"].is_string());
        assert_eq!(old["deviceInfo"], "Windows · UrBudget 9.9.9");
        value["lastSyncedAt"] = json!("2026-12-22T00:00:00Z");
        let current = row(&value, "old");
        assert!(current["contactNote"].is_null());
        assert!(current["updateNote"].is_null());
        assert_eq!(current["lastSyncedAt"], value["lastSyncedAt"]);
        assert_eq!(profile("macos", "bogus"), Some("macOS".into()));
        assert_eq!(profile("unknown", "1.2.0"), None);
    }

    #[test]
    fn incomplete_passes_cannot_claim_success() {
        for state in [
            "attention",
            "error",
            "waiting",
            "offline",
            "locked",
            "signed_out",
        ] {
            assert!(!completed(&Report::new(state, None)));
        }
        let mut report = Report::new("ok", None);
        let mut row = crate::cloud::sync::BudgetSync {
            id: "a".into(),
            name: "".into(),
            state: "synced",
            currency: None,
            device: None,
            updated_at: None,
            message: None,
            notes: vec![],
            notice_token: None,
        };
        for state in [
            "queued",
            "waiting",
            "recovery",
            "update_app",
            "paused",
            "error",
            "future",
        ] {
            row.state = state;
            report.budgets = vec![row.clone()];
            assert!(!completed(&report));
        }
        row.state = "downloaded";
        report.budgets = vec![row];
        assert!(completed(&report));
    }
}
