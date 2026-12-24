//! What people read when sync can't do something: plain sentences in the app's language.
//!
//! urbudget.app, the sync transport and the store lead some errors with a code (`rate_limited: …`,
//! `OFFLINE: …`), and sync reads those codes. A person never does. Every message sync shows goes
//! through here on its way out: a pass's report (`Report::told`) and the answer to a call
//! (`answer`). Telling a told message again changes nothing.
use crate::{i18n, t};

/// An error's code and its text. `Note: rent` has none.
fn split(error: &str) -> (Option<&str>, &str) {
    match error.split_once(": ") {
        Some((code, text)) if code.len() > 1 && (code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            || code.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')) => (Some(code), text),
        _ => (None, error),
    }
}

pub(super) fn offline() -> String {
    t!("Couldn't reach urbudget.app. Check your internet connection and try again.")
}
/// A pass runs again by itself, so there's nothing to try.
pub(super) fn offline_pass() -> String {
    t!("You're offline. Your changes are saved on this device and will sync when you're back online.")
}

/// `error` for the person who asked for something.
pub(super) fn told(error: String) -> String {
    let (code, text) = split(&error);
    match code {
        Some("OFFLINE") => offline(),
        Some("UPDATE_REQUIRED") if !i18n::is_message(text) => t!("Update UrBudget to open this budget."),
        Some("RECOVERY_REQUIRED") => t!("This budget was changed or reset in your account. This device's copy is kept: recover it from the budget library if it has anything you need."),
        Some("PAYLOAD_TOO_LARGE" | "too_large") => t!("This budget is too large to sync. The limit is 50 MB. Your changes are saved on this device."),
        Some("rate_limited" | "publication_paused" | "storage_unavailable") => t!("Sync is busy right now. Your changes are saved on this device and will sync soon."),
        Some("invitation_unavailable") => t!("Check the account and invitation. It may have expired or been withdrawn."),
        Some("activation_disabled") => t!("New invitations are paused for now. Try again later."),
        Some("access_changed") => t!("Access changed. Refresh and try again."),
        Some("SHARING_KEY" | "SHARING_HOLD") => t!("This shared budget is waiting for its owner's device. It syncs again once they open UrBudget."),
        Some("UNREADABLE") => t!("The last change to this shared budget can't be opened. Its owner can fix that in Shared budgets. Your changes are saved on this device."),
        Some("sync_key_changed") => t!("Sync was reset on another device. Unlock sync on this device again."),
        _ => {
            let text = i18n::translate(text);
            // What only an engineer would write is in English alone. In English it stays, to be
            // quoted to support; in another language it says what matters.
            if i18n::language() == i18n::Language::English || i18n::is_message(&text) {
                text
            } else {
                t!("Sync couldn't finish. Your changes are saved on this device. Try again in a moment.")
            }
        }
    }
}

/// `error` as a pass reports it.
pub(super) fn in_pass(error: String) -> String {
    if split(&error).0 == Some("OFFLINE") { offline_pass() } else { told(error) }
}

/// `error` as a call's answer. The engine's own code stays in front for the app, which takes it
/// off before showing the rest (`runtime::failure`).
pub(crate) fn answer(error: String) -> String {
    let code = split(&error).0.filter(|code| code.starts_with(|c: char| c.is_ascii_uppercase())).map(str::to_owned);
    let text = told(error);
    match code {
        Some(code) => format!("{code}: {text}"),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::Language;

    /// Everything sync can lead with a code, and some of what it can't explain.
    const RAW: [&str; 15] = [
        "OFFLINE: Sync will retry when a connection is available.",
        "UPDATE_REQUIRED: This budget uses a newer encrypted format.",
        "RECOVERY_REQUIRED: The account no longer recognizes this budget identity. Your local copy is preserved.",
        "PAYLOAD_TOO_LARGE: The recovery checkpoint exceeds the reader limit.",
        "EDIT_INTEGRITY: Cannot prove the previously accepted edit. Journal retained.",
        "SHARING_KEY: Unable to authenticate the resource key.",
        "UNREADABLE: expected value at line 1 column 1",
        "personal_changed: Another of your devices saved first.",
        "ACTION_MISMATCH: Resolved page differs from saved projection.",
        "rate_limited: Saved changes will retry after 2026-12-22T10:00:00Z.",
        "sequence_gap: Resolve the earlier installation mutation first.",
        "sync_key_changed: Sync was reset on another device. Unlock sync with the current passphrase.",
        "publication_paused: Cloud publication is temporarily paused.",
        "error: urbudget.app answered with an error (502). Try again later.",
        "The receipt does not match the immutable request.",
    ];

    #[test]
    fn nobody_reads_a_code_and_a_told_message_stays_as_it_is() {
        for language in std::iter::once(Language::English).chain(Language::ALL_TRANSLATED) {
            i18n::with_language(language, || {
                for raw in RAW {
                    for say in [told, in_pass] {
                        let said = say(raw.into());
                        assert_eq!(split(&said).0, None, "{language:?}: {said}");
                        assert!(!said.contains('_'), "{language:?}: {said}");
                        assert_eq!(told(said.clone()), said, "{language:?}");
                        assert_eq!(in_pass(said.clone()), said, "{language:?}");
                        // Not a word of the English in another language.
                        if language != Language::English {
                            assert_ne!(said, i18n::with_language(Language::English, || say(raw.into())), "{language:?}");
                            assert!(i18n::is_message(&said), "{language:?}: {said}");
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn a_pass_waits_out_a_lost_connection_and_a_call_asks_to_try_again() {
        let offline = "OFFLINE: Sync will retry when a connection is available.";
        assert_eq!(in_pass(offline.into()), "You're offline. Your changes are saved on this device and will sync when you're back online.");
        assert_eq!(told(offline.into()), "Couldn't reach urbudget.app. Check your internet connection and try again.");
        assert_eq!(told("UPDATE_REQUIRED: Unknown action page.".into()), "Update UrBudget to open this budget.");
        // One that already says what to do keeps its own sentence.
        assert_eq!(told(crate::format::newer_cloud_copy()), "A newer UrBudget changed this budget on another device. Update UrBudget on this device to edit it.");
    }

    #[test]
    fn an_answer_keeps_the_code_the_app_reads_and_drops_the_servers() {
        assert_eq!(answer("OFFLINE: Sync will retry when a connection is available.".into()),
            "OFFLINE: Couldn't reach urbudget.app. Check your internet connection and try again.");
        assert_eq!(answer("pairing_not_found: That code has expired or was already used. Make a new one on the other device.".into()),
            "That code has expired or was already used. Make a new one on the other device.");
        assert_eq!(answer("Something without a code".into()), "Something without a code");
        assert_eq!(answer("Note: rent".into()), "Note: rent");
    }
}
