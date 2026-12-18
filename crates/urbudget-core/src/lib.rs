//! One accounting engine for desktop and native mobile clients.
//!
//! The platform adapters own UI, credentials, networking, and lifecycle. This
//! crate owns integer money, ledger validation, targets, reporting, imports,
//! portable data formats, merge rules, and SQLite persistence.
pub mod accounts;
pub mod ahead;
pub mod attention;
pub mod bank_csv;
pub mod bank_import;
pub mod bank_statement;
pub mod bank_statements;
pub mod budget_templates;
pub mod budgets;
pub mod calendar;
pub mod category_replace;
pub mod commands;
pub mod domain;
pub mod edit_review;
pub mod engine;
pub mod flex;
pub mod forecast_treatment;
pub mod format;
pub mod funding;
pub mod fresh_start;
pub mod guide;
pub mod i18n;
pub mod import_sync;
pub mod investment_stats;
pub mod investments;
pub mod ledger;
pub mod loan_charges;
pub mod loan_reads;
pub mod loan_records;
pub mod loan_timeline;
pub mod loan_views;
pub mod loan_writes;
pub mod loans;
pub mod occurrences;
pub mod patch;
pub mod reconciled;
pub mod payee_choice;
pub mod payee_rules;
pub mod positions_file;
pub mod quick_assign;
pub mod reimburse;
pub mod reports;
pub mod schedules;
pub mod search;
pub mod setup;
pub mod sms_import;
pub mod sms_templates;
pub mod split_identity;
pub mod spending;
pub mod store;
pub mod subcategories;
pub mod sync_merge;
pub mod sync_storage;
pub mod target_changes;
pub mod targets;
pub mod widgets;
pub mod workflows;
pub mod ynab;
pub mod ynab_files;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

/// Requests 35, 36: the posted-occurrence lookups, checked against the scan they replaced.
#[cfg(test)]
mod posted_lookup_tests;
