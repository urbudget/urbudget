//! One accounting engine for desktop and native mobile clients.
//!
//! The platform adapters own UI, credentials, networking, and lifecycle. This
//! crate owns integer money, ledger validation, targets, reporting, imports,
//! portable data formats, merge rules, and SQLite persistence.
pub mod accounts;
pub mod ahead;
pub mod attention;
pub mod audience;
pub mod bank_csv;
pub mod bank_import;
pub mod filing;
pub mod bank_statement;
pub mod bank_statements;
pub mod budget_settings;
pub mod budget_templates;
pub mod budgets;
pub mod calendar;
pub mod category_activity;
pub mod category_replace;
pub mod commands;
pub mod deposits;
pub mod savings;
pub mod domain;
pub mod edit_review;
pub mod engine;
pub mod flex;
mod financial;
pub mod forecast_past;
pub mod forecast_treatment;
pub mod format;
pub mod funding;
pub mod fresh_start;
pub mod gate;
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
pub mod payee_list;
pub mod plan;
pub mod payee_rules;
pub mod positions_file;
pub mod quick_assign;
pub mod reimburse;
pub mod repeating;
pub mod reports;
pub mod schedule_edits;
pub mod schedules;
pub mod search;
pub mod setup;
pub mod sms_import;
pub mod sms_local;
pub mod sms_templates;
pub mod snooze;
pub mod split_identity;
pub mod spending;
pub mod store;
pub mod stored;
pub mod subcategories;
mod ordered_edits;
mod posting_facts;
pub mod sync_changes;
pub mod projection;
#[cfg(any(test, feature = "test-support"))]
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
