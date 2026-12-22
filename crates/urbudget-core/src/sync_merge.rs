//! Test-only API for the historical merger fixtures.
pub use crate::projection::{Projection as Merged, LabelLoss};
use crate::{domain::Budget, t};
use serde::Serialize;
use serde_json::Value;

/// The person's answers to conflicts: a conflict's key → "local" or "cloud". The key "*"
/// chooses a device for other unanswered fields. Transfer count needs an
/// explicit answer because the alternatives mean one or two transfers.
pub type Choices = std::collections::BTreeMap<String, String>;
#[derive(Clone, Debug, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewedChoice {
    pub side: String,
    pub fingerprint: String,
}
pub type ReviewedChoices = std::collections::BTreeMap<String, ReviewedChoice>;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// Stable address; a reviewed answer additionally requires an identical input fingerprint.
    pub key: String,
    pub fingerprint: String,
    /// "account", "category", "transaction", "assignment", "schedule", "payee", "payeeRule",
    /// "monthNote", "loan", "budget" or "setting".
    pub kind: &'static str,
    /// The record's name as both sides last synced it: a category's or account's name, a
    /// transaction's payee.
    pub label: String,
    /// What else tells the record apart: a transaction's date, account and amount, an
    /// assignment's month, a category's group.
    pub about: Value,
    /// The field both sides changed; none when one side deleted the record and the other edited it.
    pub field: Option<String>,
    /// Each side's value, with account and category ids given as names. When one side deleted
    /// the record: null for that side and `{ "changed": [fields] }` for the side that edited it.
    pub local: Value,
    pub remote: Value,
}

pub fn funding_notes(budget: &Budget) -> Vec<String> {
    // Reporting is informational and cannot reject a valid posting.
    crate::financial::limited_shortfalls(budget)
        .unwrap_or_default()
        .iter()
        .map(|m| t!("The budget is short for {month}.", month = month_name(m)))
        .collect()
}

fn month_name(month: &str) -> String {
    chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map(crate::i18n::month_year)
        .unwrap_or_else(|_| month.to_owned())
}

#[path = "../tests/historical/fixtures.rs"]
mod fixtures;
pub use fixtures::{merge, merge_automatic, merge_publication, merge_reviewed};
