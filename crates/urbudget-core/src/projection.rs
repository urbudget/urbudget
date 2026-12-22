//! Result of replaying pending edits over an accepted parent. Recovery
//! evidence is local and cannot influence the accepted writes.
use crate::{domain::Budget, t};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

pub struct Projection {
    /// An incoming value was superseded by a concurrent local change. Preserve
    /// the server version before committing, even if the local file is unchanged.
    #[cfg(any(test, feature = "test-support"))]
    pub superseded_remote: bool,
    /// Affected record and decision. Values stay in the encrypted budget and
    /// local recovery copy, never in telemetry or the host-facing report.
    pub displaced: BTreeSet<(String, &'static str)>,
    pub budget: Budget,
    /// Historical fixtures only.
    #[cfg(any(test, feature = "test-support"))]
    pub conflicts: Vec<crate::sync_merge::Conflict>,
    /// Nonblocking delivery notes.
    pub notes: Vec<String>,
    /// Competing labels and names the merge settled for this device's version without asking.
    /// Not empty: before the result is saved or uploaded, the incoming version must be kept as a
    /// restorable copy.
    pub recovery: Vec<LabelLoss>,
}

/// One competing value the other device chose that this device's choice replaced.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelLoss {
    /// "transaction", "schedule", "payee", "payeeRule" or "subcategory".
    pub kind: &'static str,
    pub id: String,
    /// `subcategoryId` for a label, `name` for a definition's name.
    pub field: &'static str,
    /// The kept value and the replaced one; null is no label (an explicit clear).
    pub local: Value,
    pub remote: Value,
}
impl Projection {
    /// The nonblocking note shown after a merge that kept this device's labels or names, once
    /// the other version's recovery copy is in Backups.
    pub fn recovery_note(&self) -> Option<String> {
        let count = self.recovery.len();
        (count > 0).then(|| t!("Two devices chose different subcategories or names for {count|# item|# items}. This device's choice was kept; the other device's is in a backup you can open from Backups.", count))
    }
    /// Whether the incoming version must be kept before this result is saved.
    pub fn needs_recovery_copy(&self) -> bool {
        #[cfg(any(test, feature = "test-support"))]
        if !self.conflicts.is_empty() { return false; }
        !self.recovery.is_empty()
    }
}
