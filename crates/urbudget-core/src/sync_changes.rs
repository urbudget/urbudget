//! Stable identity shared by current edits and historical input.
use serde_json::Value;

/// Use the same identity for publication, replay and rebasing across skipped versions.
pub(crate) fn row_key(name: &str) -> &'static str {
    match name {
        "ynabMonths" | "snapshots" => "month",
        "loans" | "investments" => "accountId",
        crate::target_changes::KEY | crate::ahead::INCOME_CHANGES => "from",
        _ => "id",
    }
}

pub(crate) fn split_key(line: &Value) -> Option<&str> {
    line["legId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| line["id"].as_str().filter(|id| !id.is_empty()))
}

#[cfg(any(test,feature = "test-support"))]
#[path = "../tests/historical/changes.rs"]
mod historical;
#[cfg(any(test,feature = "test-support"))]
pub use historical::describe;
#[cfg(any(test,feature = "test-support"))]
pub(crate) use historical::{changed_keys, fields};
