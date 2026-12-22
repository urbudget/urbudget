//! Search UrBudget (Request 57): one read-only search for every client, from typed words, chips
//! and related links to typed destinations (docs/plans/2026-12-17-app-wide-search.md, section 5).
//!
//! - `contract`: the wire types (context, request, page, hit, destination).
//! - `registry`: every destination key, its platforms, capabilities and arguments.
//! - `intents` and `catalog/*.json`: the offline phrase catalog and question recognition.
//! - `query`, `normalize`, `matcher`: the transaction query (text, chips, dates), folding and
//!   amount reading, the one register matcher with its prepared index, and `register`, its reads
//!   behind handles
//!   (docs/plans/2026-12-17-search-review/register-contract.md). Global search's Transactions
//!   group and See all are this matcher's (`run`), and every name, phrase and Learn text is
//!   folded by `normalize::discovery`.
//! - `text`: the words names are matched by (units, prefixes, typo distance).
//! - `views`: what stops a saved view opening as saved in a budget (`saved_view_problems`).
//!
//! The matcher agent owns `query`, `normalize` and `matcher` (transaction membership, amounts,
//! saved views); the shared-reads agent owns the Needs-a-category and attention reads.
pub mod answers;
pub mod contract;
pub mod index;
pub mod intents;
pub mod learn;
pub mod matcher;
pub mod moves;
pub mod normalize;
pub mod query;
pub mod register;
pub mod registry;
pub mod run;
pub mod text;
pub mod views;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod checks;
