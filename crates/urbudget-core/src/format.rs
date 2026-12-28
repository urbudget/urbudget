//! Which UrBudget can open a budget. Two versions, independent of each other and of the cloud
//! sync protocols:
//!
//! - The **budget schema** says what the content needs from the app that writes it. Schema 2 is
//!   what every budget had before this release; schema 3 marks content an older app would
//!   misread or lose on its next save (subcategories, loan plans, reconciled-entry protection).
//! - The **SQLite storage protocol** is `PRAGMA user_version` of a budget's file. Protocol 4 is a
//!   protocol-3 file with a schema and writer fences. Schema 4 needs protocol 5 so older
//!   writers cannot overwrite the evidence behind a displayed status. Schema 5 requires
//!   protocol 7 for term deposits and savings plans. Protocol 6 was a retired local experiment.
//!
//! A budget's schema is its *floor*: the largest of what the file already says, what an incoming
//! copy says and what its content requires. It never goes down, through a patch, a merge, a
//! backup, an undo or by removing the last record that needed it.
//!
//! A budget the app makes from nothing starts at [`NEW_BUDGET_SCHEMA`] (a blank or template
//! budget, setup's, an import from YNAB, a fresh start). A file or copy that doesn't say its schema
//! is at [`DEFAULT_BUDGET_SCHEMA`]. The compatibility release refuses to raise the floor
//! on a normal save. Later feature writers can raise it after a verified backup.
use crate::domain::{Account, Budget, Category, Split, Transaction};
use crate::patch::Patch;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// The schema of a budget that doesn't say one (a file without the metadata column), of every
/// budget before this release, and what content that needs nothing newer requires.
pub const DEFAULT_BUDGET_SCHEMA: u32 = 2;
#[cfg(all(feature = "compatibility-release", feature = "feature-release"))]
compile_error!("Conflicting UrBudget writer modes. Check adapter dependency defaults.");

/// Compatibility releases preserve the existing floor and never opt into a newer one.
pub const COMPATIBILITY_RELEASE: bool = cfg!(feature = "compatibility-release");
/// A new budget needs no extra capabilities until its content does.
pub const NEW_BUDGET_SCHEMA: u32 = DEFAULT_BUDGET_SCHEMA;
/// The newest schema this build reads and writes.
pub const MAX_BUDGET_SCHEMA: u32 = 5;
/// The storage protocol of a file whose budget needs nothing newer.
pub const DEFAULT_STORAGE_PROTOCOL: u32 = 3;
/// The newest storage protocol this build reads and writes.
pub const MAX_STORAGE_PROTOCOL: u32 = 7;
/// Never open the experimental confirmed-history layout with the ordinary journal reader.
const RETIRED_HISTORY_STORAGE: u32 = 6;
/// Ordered journals require a newer writer even on a schema 2 or 3 file.
/// Do not widen the on-disk formats accepted by the reader.
pub(crate) const ORDERED_WRITER: u32 = 14;
/// The stable code that starts every error about a budget this build is too old to change.
pub const UPDATE_REQUIRED: &str = "UPDATE_REQUIRED:";

/// The storage protocol a file holding a budget of `schema` uses.
pub fn storage_protocol_for(schema: u32) -> u32 {
    match schema {
        0..=2 => DEFAULT_STORAGE_PROTOCOL,
        3 => 4,
        4 => 5,
        _ => 7,
    }
}

/// Why a budget needs a newer schema. Serialized for the edit review's upgrade reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// `subcategories`, or a `subcategoryId` on a split, schedule split, payee or payee rule.
    Subcategories,
    /// A loan's `payoffPlan`, or a category goal of type `LOAN`.
    LoanPlans,
    /// `loanAllocations` or `loanCharge` on a transaction or split.
    LoanPayments,
    /// A loan's `periodAdjustments`, or `loanPeriods` in the fresh-start history.
    LoanHistory,
    /// A schedule's `loanPauseReason`.
    LoanPauses,
    /// An account's `confirmReconciledChanges`.
    ReconciledProtection,
    /// Independent manual decisions, bank claims and reconciliation evidence.
    PostingFacts,
    /// Linked certificates require a writer that protects their ledger entries.
    TermDeposits,
    /// Savings plans link goals and interest credits to their savings account.
    SavingsPlans,
}

impl Reason {
    fn schema(self) -> u32 {
        match self {
            Self::TermDeposits | Self::SavingsPlans => 5,
            Self::PostingFacts => 4,
            _ => 3,
        }
    }

    /// Use the same schema floor when offering an action and committing its result.
    pub fn check_authoring(self, budget: &Budget) -> Result<(), String> {
        check_authoring(budget.schema_version, self.schema())
    }
}

/// The schema some content needs, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    pub schema: u32,
    pub reasons: BTreeSet<Reason>,
}
impl Default for Requirement {
    fn default() -> Self {
        Self { schema: DEFAULT_BUDGET_SCHEMA, reasons: BTreeSet::new() }
    }
}
impl Requirement {
    fn add(&mut self, reason: Reason) {
        self.schema = self.schema.max(reason.schema());
        self.reasons.insert(reason);
    }
    /// Both requirements at once.
    pub fn union(mut self, other: &Requirement) -> Self {
        self.schema = self.schema.max(other.schema);
        self.reasons.extend(other.reasons.iter().copied());
        self
    }
}

/// Null, an empty list, an empty string or no value at all says nothing; anything else counts.
fn present(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn has_subcategory(extra: &Map<String, Value>) -> bool {
    present(extra.get("subcategoryId"))
}
fn has_loan_payment(extra: &Map<String, Value>) -> bool {
    present(extra.get("loanAllocations")) || present(extra.get("loanCharge"))
}
fn rows<'a>(value: Option<&'a Value>) -> impl Iterator<Item = &'a Map<String, Value>> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}

fn account(a: &Account, r: &mut Requirement) {
    if crate::deposits::is_account(a) { r.add(Reason::TermDeposits); }
    if a.extra.get("confirmReconciledChanges") == Some(&Value::Bool(true)) {
        r.add(Reason::ReconciledProtection);
    }
}
fn category(c: &Category, r: &mut Requirement) {
    // `forecastTreatment` (F11), `targetChanges` (Request 59) and `targetSnoozes` are advisory: every app keeps them
    // and they never raise the schema.
    if c.extra.get("goal").and_then(|g| g.get("goal_type")).and_then(Value::as_str) == Some("LOAN") {
        r.add(Reason::LoanPlans);
    }
}
fn split(s: &Split, r: &mut Requirement) {
    if has_subcategory(&s.extra) {
        r.add(Reason::Subcategories);
    }
    if has_loan_payment(&s.extra) {
        r.add(Reason::LoanPayments);
    }
}
fn transaction(t: &Transaction, r: &mut Requirement) {
    if t.extra.contains_key(crate::posting_facts::KEY) { r.add(Reason::PostingFacts); }
    if has_loan_payment(&t.extra) {
        r.add(Reason::LoanPayments);
    }
    t.splits.iter().for_each(|s| split(s, r));
}
/// The budget-level extras, read through `get`. Only the keys below can raise the schema.
fn extras_in<'a>(get: impl Fn(&str) -> Option<&'a Value>, r: &mut Requirement) {
    if present(get(crate::savings::KEY)) { r.add(Reason::SavingsPlans); }
    if present(get(crate::deposits::KEY)) { r.add(Reason::TermDeposits); }
    // Archived subcategories count: a reference to one must still resolve.
    if present(get("subcategories")) {
        r.add(Reason::Subcategories);
    }
    if rows(get("payees")).chain(rows(get("payeeRules"))).any(has_subcategory) {
        r.add(Reason::Subcategories);
    }
    for schedule in rows(get("schedules")) {
        if present(schedule.get("loanPauseReason")) {
            r.add(Reason::LoanPauses);
        }
        let Some(template) = schedule.get("transaction").and_then(Value::as_object) else { continue };
        if has_loan_payment(template) {
            r.add(Reason::LoanPayments);
        }
        for s in rows(template.get("splits")) {
            if has_subcategory(s) {
                r.add(Reason::Subcategories);
            }
            if has_loan_payment(s) {
                r.add(Reason::LoanPayments);
            }
        }
    }
    for loan in rows(get("loans")) {
        if present(loan.get("payoffPlan")) {
            r.add(Reason::LoanPlans);
        }
        if present(loan.get("periodAdjustments")) {
            r.add(Reason::LoanHistory);
        }
    }
    if present(get("freshStartHistory").and_then(|h| h.get("loanPeriods"))) {
        r.add(Reason::LoanHistory);
    }
}

/// The schema `budget`'s content requires, as [`required`] says, without the reasons: it stops at
/// the first record that needs the newer one, the budget-level extras first.
pub fn required_schema(budget: &Budget) -> u32 {
    let mut r = Requirement::default();
    extras_in(|k| budget.extra.get(k), &mut r);
    let newer = |r: &Requirement| r.schema >= MAX_BUDGET_SCHEMA;
    for a in &budget.accounts {
        if newer(&r) { return r.schema; }
        account(a, &mut r);
    }
    for c in &budget.categories {
        if newer(&r) { return r.schema; }
        category(c, &mut r);
    }
    for t in &budget.transactions {
        if r.schema >= 4 { return r.schema; }
        transaction(t, &mut r);
    }
    r.schema
}

/// The schema `budget`'s content requires, and why. Reads every record: callers keep the answer
/// for a revision rather than asking again for each edit.
pub fn required(budget: &Budget) -> Requirement {
    #[cfg(feature = "test-support")]
    crate::test_support::sync_metrics::count("format_scan_rows", budget.transactions.len());
    let mut r = Requirement::default();
    budget.accounts.iter().for_each(|a| account(a, &mut r));
    budget.categories.iter().for_each(|c| category(c, &mut r));
    budget.transactions.iter().for_each(|t| transaction(t, &mut r));
    extras_in(|k| budget.extra.get(k), &mut r);
    r
}

/// The schema the records a patch adds or changes require. With the schema of the budget it
/// applies to, this is the schema of the result: a floor never goes down, so what a patch
/// deletes can't lower it and only what it writes can raise it.
pub fn required_by_patch(patch: &Patch) -> Requirement {
    let mut r = Requirement::default();
    if let Some(c) = &patch.accounts {
        c.upsert.iter().for_each(|a| account(a, &mut r));
    }
    if let Some(c) = &patch.categories {
        c.upsert.iter().for_each(|c| category(c, &mut r));
    }
    if let Some(c) = &patch.transactions {
        c.upsert.iter().for_each(|t| transaction(t, &mut r));
    }
    if let Some(e) = &patch.extras {
        extras_in(|k| e.set.get(k), &mut r);
    }
    r
}

/// A budget's durable schema: the largest of its current floor, the schema an incoming copy
/// says (when this build supports it) and what its content requires.
pub fn floor(current: u32, incoming: u32, required: u32) -> u32 {
    current.max(if incoming <= MAX_BUDGET_SCHEMA { incoming } else { 0 }).max(required)
}

/// Puts `budget` at its floor over a file at `current`: what a copy that is sealed, uploaded or
/// bound says, so it never says less than its content needs.
pub fn raise_to_floor(budget: &mut Budget, current: u32) {
    budget.schema_version = floor(current, budget.schema_version, required(budget).schema);
}

/// Validate a full encrypted snapshot, including the compatibility fields
/// rendered by the register. A down-level envelope must never hide new facts.
pub fn check_checkpoint(budget: &Budget, envelope: u64) -> Result<(), String> {
    if budget.schema_version >= 4 && envelope < 4 { return Err(update_required()); }
    if (budget.extra.contains_key(crate::savings::KEY) || budget.extra.contains_key(crate::deposits::KEY) || budget.accounts.iter().any(crate::deposits::is_account))
        && (budget.schema_version < 5 || envelope < 5) {return Err(update_required())}
    for t in &budget.transactions {
        if t.extra.contains_key(crate::posting_facts::KEY) {
            if budget.schema_version < 4 { return Err(update_required()); }
            crate::posting_facts::verify(t)?;
        }
    }
    Ok(())
}

/// Whether a budget needs a reader newer than schema 2.
pub fn needs_newer_schema(budget: &Budget) -> bool {
    budget.schema_version > DEFAULT_BUDGET_SCHEMA || required(budget).schema > DEFAULT_BUDGET_SCHEMA
}

/// A new private upload must be readable on released peers, even when an
/// earlier preview or an imported backup understated its declared schema.
pub fn check_new_private(budget: &Budget) -> Result<(), String> {
    if COMPATIBILITY_RELEASE {
        check_authoring(DEFAULT_BUDGET_SCHEMA, budget.schema_version.max(required_schema(budget)))?;
    }
    Ok(())
}

/// Only local authoring is restricted. Downloads, retry journals and recovery copies
/// must retain their floor even when they originated on a newer device.
pub fn check_authoring(current: u32, requested: u32) -> Result<(), String> {
    check_schema(requested)?;
    if COMPATIBILITY_RELEASE && requested > current.max(DEFAULT_BUDGET_SCHEMA) {
        return Err(crate::t!("This change needs a newer version of UrBudget. Nothing was changed."));
    }
    Ok(())
}

/// Refuses a budget schema this build can't read, before anything normalizes the budget.
pub fn check_schema(schema: u32) -> Result<(), String> {
    if schema > MAX_BUDGET_SCHEMA {
        Err(update_required())
    } else {
        Ok(())
    }
}
/// Refuses a storage protocol this build can't read.
pub fn check_storage(protocol: u32) -> Result<(), String> {
    if protocol == RETIRED_HISTORY_STORAGE || protocol > MAX_STORAGE_PROTOCOL {
        Err(update_required())
    } else {
        Ok(())
    }
}
/// `UPDATE_REQUIRED:` and what to do, in the language in use.
pub fn update_required() -> String {
    format!("{UPDATE_REQUIRED} {}", crate::t!("Update UrBudget to open this budget."))
}
/// `UPDATE_REQUIRED:` for a budget whose cloud copy a newer UrBudget made: this device's copy is
/// readable but kept as it is until this build can read the cloud's (plan 5.4).
pub fn newer_cloud_copy() -> String {
    format!(
        "{UPDATE_REQUIRED} {}",
        crate::t!("A newer UrBudget changed this budget on another device. Update UrBudget on this device to edit it.")
    )
}
/// Whether `error` says the budget needs a newer UrBudget.
pub fn is_update_required(error: &str) -> bool {
    error.starts_with(UPDATE_REQUIRED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tests::{purchase, sample};
    use serde_json::json;

    fn reasons(b: &Budget) -> Vec<Reason> {
        required(b).reasons.into_iter().collect()
    }

    #[test]
    fn an_ordinary_budget_needs_nothing_newer() {
        let b = sample();
        assert_eq!(required(&b), Requirement::default());
        assert_eq!(required(&b).schema, 2);
    }

    #[test]
    fn each_schema_3_wire_key_raises_the_requirement() {
        type Edit = fn(&mut Budget);
        let cases: Vec<(&str, Edit, Reason)> = vec![
            ("subcategories", |b| { b.extra.insert("subcategories".into(), json!([{"id":"sc-1","categoryId":"c1","name":"Coffee","archived":true}])); }, Reason::Subcategories),
            ("split subcategoryId", |b| { b.transactions[0].splits[0].extra.insert("subcategoryId".into(), json!("sc-1")); }, Reason::Subcategories),
            ("schedule split", |b| { b.extra.insert("schedules".into(), json!([{"id":"s","transaction":{"splits":[{"subcategoryId":"sc-1"}]}}])); }, Reason::Subcategories),
            ("payee", |b| { b.extra.insert("payees".into(), json!([{"id":"p","name":"Café","subcategoryId":"sc-1"}])); }, Reason::Subcategories),
            ("payee rule", |b| { b.extra.insert("payeeRules".into(), json!([{"id":"r","subcategoryId":"sc-1"}])); }, Reason::Subcategories),
            ("payoff plan", |b| { b.extra.insert("loans".into(), json!([{"accountId":"a1","payoffPlan":{"version":1}}])); }, Reason::LoanPlans),
            ("loan goal", |b| { b.categories[0].extra.insert("goal".into(), json!({"goal_type":"LOAN"})); }, Reason::LoanPlans),
            ("transaction allocation", |b| { b.transactions[0].extra.insert("loanAllocations".into(), json!([{"loanAccountId":"a1"}])); }, Reason::LoanPayments),
            ("split charge", |b| { b.transactions[0].splits[0].extra.insert("loanCharge".into(), json!({"version":1})); }, Reason::LoanPayments),
            ("period adjustments", |b| { b.extra.insert("loans".into(), json!([{"accountId":"a1","periodAdjustments":[{"id":"adj"}]}])); }, Reason::LoanHistory),
            ("fresh-start loan periods", |b| { b.extra.insert("freshStartHistory".into(), json!({"loanPeriods":[{"accountId":"a1"}]})); }, Reason::LoanHistory),
            ("schedule pause reason", |b| { b.extra.insert("schedules".into(), json!([{"id":"s","loanPauseReason":"payoff"}])); }, Reason::LoanPauses),
            ("reconciled protection", |b| { b.accounts[0].extra.insert("confirmReconciledChanges".into(), json!(true)); }, Reason::ReconciledProtection),
        ];
        let plain = || {
            let mut b = sample();
            b.transactions.push(purchase());
            b
        };
        for (name, edit, reason) in cases {
            let mut b = plain();
            edit(&mut b);
            assert_eq!(required(&b).schema, 3, "{name}");
            assert_eq!(required_schema(&b), 3, "{name}: the early answer agrees");
            assert_eq!(reasons(&b), vec![reason], "{name}");
            // The same record written by a patch says the same.
            let patch = Patch::diff(&plain(), &b);
            assert_eq!(required_by_patch(&patch).schema, 3, "{name} as a patch");
            assert_eq!(required_by_patch(&Patch::diff(&b, &plain())).schema, 2, "{name}: removing it raises nothing");
        }
    }

    #[test]
    fn empty_or_off_values_and_forecast_treatment_do_not_raise_it() {
        let mut b = sample();
        b.extra.insert("subcategories".into(), json!([]));
        b.extra.insert("loans".into(), json!([{"accountId":"a1","payoffPlan":null,"periodAdjustments":[]}]));
        b.extra.insert("freshStartHistory".into(), json!({"loanPeriods":[],"loanInterestMonths":{"a1":["2026-01"]}}));
        b.extra.insert("payees".into(), json!([{"id":"p","subcategoryId":""}]));
        b.accounts[0].extra.insert("confirmReconciledChanges".into(), json!(false));
        b.categories[0].extra.insert("forecastTreatment".into(), json!("setAside"));
        b.categories[0].extra.insert("goal".into(), json!({"goal_type":"NEED"}));
        assert_eq!(required(&b), Requirement::default());
        assert_eq!(required_schema(&b), 2);
        assert_eq!(required_by_patch(&Patch::diff(&sample(), &b)), Requirement::default());
    }

    #[test]
    fn the_floor_never_goes_down_and_ignores_unknown_incoming_versions() {
        assert_eq!(floor(2, 2, 2), 2);
        assert_eq!(floor(3, 2, 2), 3, "an older copy can't lower it");
        assert_eq!(floor(2, 3, 2), 3, "a supported incoming schema counts");
        assert_eq!(floor(2, 2, 3), 3);
        assert_eq!(floor(2, 9, 2), 2, "an unknown version is refused elsewhere, never adopted");
        assert_eq!(storage_protocol_for(2), 3);
        assert_eq!(storage_protocol_for(3), 4);
        assert!(check_schema(3).is_ok() && check_schema(1).is_ok());
        assert_eq!(storage_protocol_for(4), 5);
        assert_eq!(storage_protocol_for(5), 7);
        assert!(check_schema(5).is_ok() && check_storage(7).is_ok());
        assert!(is_update_required(&check_storage(6).unwrap_err()));
        assert!(check_schema(4).is_ok() && check_storage(5).is_ok());
        assert!(is_update_required(&check_schema(MAX_BUDGET_SCHEMA + 1).unwrap_err()));
        assert!(is_update_required(&check_storage(MAX_STORAGE_PROTOCOL + 1).unwrap_err()));
        assert!(check_storage(4).is_ok());
    }
}

/// The store's side of the format: opening, adopting and refusing files (Requests 35 and 36).
#[cfg(test)]
mod storage {
    use super::*;
    use crate::commands::Step;
    use crate::domain::tests::sample;
    use crate::edit_review::{Approval, Needs, CONFIRM_RECONCILED};
    use crate::store::Store;
    use rusqlite::{Connection, OpenFlags};
    use serde_json::json;
    use std::path::{Path, PathBuf};

    fn saved(path: &Path, budget: &Budget) -> (Store, String) {
        let mut store = Store::open_budget(path, "b").unwrap();
        let token = store.status().unwrap().token;
        let token = store.save(budget, &token).unwrap().token;
        (store, token)
    }
    /// The file as another app sees it: protocol, schema column, `storage_v4_*` triggers, revision.
    fn file(path: &Path) -> (u32, Option<u32>, i64, i64) {
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let storage = c.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        let schema = c.query_row("SELECT budget_schema FROM metadata WHERE id=1", [], |r| r.get(0)).ok();
        let triggers = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name LIKE 'storage_v4_%'", [], |r| r.get(0)).unwrap();
        let revision = c.query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0)).unwrap();
        (storage, schema, triggers, revision)
    }
    /// Everything in the file's schema, to compare before and after.
    fn layout(path: &Path) -> Vec<(String, String)> {
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut q = c.prepare("SELECT name, COALESCE(sql,'') FROM sqlite_master ORDER BY name").unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    }
    /// Every file in the budget's backups folder: no `-wal` or `-shm` may be left there.
    fn backups(path: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(path.with_file_name("backups")).map(|d| d.map(|e| e.unwrap().path()).collect()).unwrap_or_default();
        files.sort();
        files
    }
    fn protect() -> Vec<Step> {
        vec![Step::Command { method: "workflow".into(), params: json!({"action": {"type": "setReconciledProtection", "accountId": "cash", "enabled": true}}) }]
    }
    fn edit(store: &mut Store, token: &str, steps: Vec<Step>, approval: Option<Approval>) -> Result<crate::store::Edit, String> {
        store.approved(approval, |s| s.edit_steps(token, steps, "2026-10", None, None)).map(|(edit, _)| edit)
    }
    /// A first subcategory under Food.
    fn subcategory() -> Vec<Step> {
        vec![Step::Command { method: "workflow".into(), params: json!({"action": {"type": "createSubcategory", "id": "sc-coffee", "categoryId": "food", "name": "Coffee"}}) }]
    }
    /// Adopts schema 3 by turning on reconciled-entry protection, which needs no approval.
    fn adopt(store: &mut Store, token: &str) -> crate::store::Edit {
        edit(store, token, protect(), None).unwrap()
    }

    #[test]
    fn opening_a_legacy_file_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (store, token) = saved(&path, &sample());
        drop(store);
        let (before, shape) = (file(&path), layout(&path));
        assert_eq!(before, (3, None, 0, 1));
        let mut reopened = Store::open_budget(&path, "b").unwrap();
        let snapshot = reopened.load().unwrap();
        assert_eq!(snapshot.token, token, "no write, not even the header");
        assert_eq!(snapshot.budget.schema_version, 2);
        assert_eq!((file(&path), layout(&path)), (before, shape), "no column, no trigger, same versions");
        assert!(backups(&path).is_empty());
    }

    #[cfg(not(feature = "compatibility-release"))]
    #[test]
    fn first_synced_savings_upgrade_needs_consent_even_when_all_known_readers_are_current() {
        use crate::budgets::Budgets;
        use crate::edit_review::CONFIRM_SYNC;

        let dir = tempfile::tempdir().unwrap();
        let mut library = Budgets::load(dir.path()).unwrap();
        let id = library.create_owned(Some("owner")).unwrap();
        let policy = |allowed, older| json!({"bootstrap": {
            "effects":false, "budgetUpgrades":allowed, "olderReaders":older, "catalogEpoch":"epoch", "keyGeneration":"1"
        }});
        library.set_account_state("owner", &policy(1, false)).unwrap();
        let path = library.database(&id).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut budget = sample();
        budget.accounts.iter_mut().find(|a| a.id == "cash").unwrap()
            .extra.insert("accountType".into(), json!("savings"));
        let mut store = Store::open_budget(&path, &id).unwrap();
        let initial = store.status().unwrap().token;
        let token = store.save(&budget, &initial).unwrap().token;
        let mut store = store.with_update_hold(library.update_hold(&id).unwrap());
        let before = file(&path);
        let steps = vec![Step::Command {
            method: "savings".into(),
            params: json!({"accountId":"cash", "mode":"configure", "rate":"1", "date":"2026-10-01"}),
        }];
        let review = store.preview_steps(&token, steps.clone(), None).unwrap();
        assert_eq!(review.approvals, vec![Needs::SyncChange]);
        assert!(review.sync_warning.is_some());
        assert!(edit(&mut store, &token, steps.clone(), None).err().unwrap().starts_with(CONFIRM_SYNC));
        // Cancellation and process death before approval leave the old file intact.
        drop(store);
        let mut store = Store::open_budget(&path, &id).unwrap()
            .with_update_hold(library.update_hold(&id).unwrap());
        assert_eq!(store.status().unwrap().token, token);
        assert_eq!(file(&path), before);
        assert!(backups(&path).is_empty());

        // A policy change while review is open invalidates the earlier approval.
        let approval = Approval { preview_key: review.preview_key };
        for blocked in [
            policy(0, false),
            json!({}),
            json!({"bootstrap":{"budgetUpgrades":1,"publicationPaused":true}}),
        ] {
            library.set_account_state("owner", &blocked).unwrap();
            let refused = edit(&mut store, &token, steps.clone(), Some(approval.clone())).err().unwrap();
            assert!(refused.contains("isn't available"), "{refused}");
            assert!(store.preview_steps(&token, steps.clone(), None).is_err());
            assert_eq!(store.status().unwrap().token, token);
            assert_eq!(file(&path), before);
            assert!(backups(&path).is_empty());
        }

        library.set_account_state("owner", &policy(1, true)).unwrap();
        let review = store.preview_steps(&token, steps.clone(), None).unwrap();
        assert_eq!(review.approvals, vec![Needs::SyncChange]);
        let approved = Approval { preview_key: review.preview_key };
        let local = library.sync_entry(&id).unwrap().unwrap();
        let mut reservation = crate::sync_storage::RemoteIdentity {
            account_id:"owner".into(), key_generation:"1".into(), catalog_epoch:"epoch".into(),
            budget_id:local.remote_id.unwrap(), incarnation:local.incarnation.unwrap(),
        };
        assert_eq!(edit(&mut store, &token, steps.clone(), Some(approved.clone())).err().unwrap(),
            crate::edit_review::RESERVE_UPGRADE);
        reservation.catalog_epoch = "wrong".into();
        assert!(store.with_reservation(Some(reservation.clone()), |s|
            edit(s, &token, steps.clone(), Some(approved.clone()))).is_err());
        assert!(backups(&path).is_empty());
        reservation.catalog_epoch = "epoch".into();
        store.with_reservation(Some(reservation), |s| edit(s, &token, steps, Some(approved))).unwrap();
        let [backup] = backups(&path).try_into().unwrap();
        assert_eq!(file(&backup), before);
        assert_eq!(file(&path).0, 7);
    }

    #[test]
    fn first_savings_plan_without_a_cd_backs_up_and_protects_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut budget = sample();
        let cash = budget.accounts.iter_mut().find(|a| a.id == "cash").unwrap();
        cash.extra.insert("accountType".into(), json!("savings"));
        let (mut store, token) = saved(&path, &budget);
        let before = file(&path);
        assert_eq!(before.0, 3);
        let steps = vec![Step::Command {
            method: "savings".into(),
            params: json!({"accountId":"cash", "mode":"configure", "rate":"1", "date":"2026-10-01"}),
        }];
        let upgrade = store.preview_steps(&token, steps.clone(), None).unwrap().upgrade.unwrap();
        assert_eq!(upgrade.reasons, vec![Reason::SavingsPlans]);
        assert_eq!((upgrade.to, upgrade.storage_to), (5, 7));
        assert_eq!(file(&path), before);
        assert!(backups(&path).is_empty());
        let adopted = edit(&mut store, &token, steps, None).unwrap();
        assert_eq!(adopted.patch.schema_version, Some(5));
        assert_eq!(adopted.inverse.schema_version, None);
        drop(store);
        let [backup] = backups(&path).try_into().unwrap();
        assert_eq!(file(&backup), before);
        let original = Store::read_only(&backup, "b", true).unwrap().budget.unwrap();
        assert!(!original.extra.contains_key(crate::savings::KEY));
        assert_eq!(file(&path).0, 7);
        let reopened = Store::open_budget(&path, "b").unwrap().saved().unwrap().0;
        assert!(reopened.extra.contains_key(crate::savings::KEY));
        assert!(check_checkpoint(&reopened, 4).is_err());
        check_checkpoint(&reopened, 5).unwrap();
    }

    #[test]
    fn forecast_treatment_alone_keeps_schema_2_and_protocol_3() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut store, token) = saved(&path, &sample());
        let mut category = sample().categories[0].clone();
        category.extra.insert("forecastTreatment".into(), json!("setAside"));
        let patch = crate::patch::Patch { categories: Some(crate::patch::Collection { upsert: vec![category], delete: vec![], order: None }), ..Default::default() };
        let edit = edit(&mut store, &token, vec![Step::Patch { patch }], None).unwrap();
        assert_eq!(edit.patch.schema_version, None);
        assert_eq!(file(&path), (3, None, 0, 2));
        assert_eq!(store.saved().unwrap().0.schema_version, 2);
    }

    /// The owner's decision of 19 December 2026: an old file's first edit that needs the newer
    /// format commits without asking, after a verified backup, in one transaction.
    #[test]
    fn an_old_files_first_subcategory_commits_without_asking_after_a_verified_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut store, token) = saved(&path, &sample());
        assert_eq!(file(&path), (3, None, 0, 1));
        // The review says what it adopts and why, and asks for nothing.
        let review = store.preview_steps(&token, subcategory(), None).unwrap();
        assert!(review.approvals.is_empty());
        let upgrade = review.upgrade.clone().unwrap();
        assert_eq!((upgrade.from, upgrade.to, upgrade.storage_from, upgrade.storage_to), (2, 3, 3, 4));
        assert_eq!(upgrade.reasons, vec![Reason::Subcategories]);
        assert_eq!(file(&path), (3, None, 0, 1), "a preview writes nothing");
        assert!(backups(&path).is_empty());

        let adopted = edit(&mut store, &token, subcategory(), None).unwrap();
        assert_eq!(adopted.patch.schema_version, Some(3), "clients learn the new schema with the change");
        assert_eq!(adopted.inverse.schema_version, None, "undo never lowers it");
        assert_eq!(file(&path), (4, Some(3), 36, 2));
        // The backup is the file as it was, and it opens.
        let [backup] = backups(&path).try_into().unwrap();
        assert_eq!(file(&backup), (3, None, 0, 1));
        let restored = Store::read_only(&backup, "b", true).unwrap();
        assert!(!restored.update_required);
        assert_eq!(restored.budget.unwrap().categories, sample().categories);
        // Reopened, it is the adopted budget, and opening changes nothing more.
        drop(store);
        let shape = layout(&path);
        let reopened = Store::open_budget(&path, "b").unwrap().load().unwrap().budget;
        assert_eq!(reopened.schema_version, 3);
        assert_eq!(reopened.extra["subcategories"][0]["name"], "Coffee");
        assert_eq!(layout(&path), shape);
    }

    /// Protection on, adopted without asking; a change to a reconciled entry it protects still asks.
    #[test]
    fn adopting_by_protection_asks_nothing_but_its_reconciled_entries_still_ask() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut start = sample();
        let mut reconciled = crate::domain::tests::purchase();
        reconciled.account_id = "cash".into();
        reconciled.status = crate::domain::Cleared::Reconciled;
        start.transactions.push(reconciled.clone());
        let (mut store, token) = saved(&path, &start);
        let adopted = edit(&mut store, &token, protect(), None).unwrap();
        assert_eq!(file(&path), (4, Some(3), 36, 2));
        assert_eq!(backups(&path).len(), 1);
        let token = adopted.status.token;
        reconciled.amount = -6_200;
        reconciled.splits[0].amount = -6_200;
        let change = vec![Step::Command { method: "saveTransaction".into(), params: json!({"transaction": reconciled}) }];
        let refused = edit(&mut store, &token, change.clone(), None).unwrap_err();
        assert!(refused.starts_with(CONFIRM_RECONCILED), "{refused}");
        assert_eq!(store.status().unwrap().token, token);
        let review = store.preview_steps(&token, change.clone(), None).unwrap();
        assert_eq!(review.approvals, vec![Needs::Reconciled]);
        assert!(review.upgrade.is_none());
        edit(&mut store, &token, change, Some(Approval { preview_key: review.preview_key })).unwrap();
        assert_eq!(store.saved().unwrap().0.transactions.iter().find(|t| t.id == "tx").unwrap().amount, -6_200);
    }

    #[test]
    fn a_failed_write_or_a_missing_backup_leaves_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut store, token) = saved(&path, &sample());

        // The disk fills while the upgrade is being written: all of it rolls back.
        store.connection.execute_batch("CREATE TEMP TRIGGER disk_full BEFORE UPDATE ON accounts BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END;").unwrap();
        let failed = edit(&mut store, &token, protect(), None).unwrap_err();
        assert!(failed.contains("disk is full"), "{failed}");
        assert_eq!(file(&path), (3, None, 0, 1));
        assert!(Store::open_budget(&path, "b").unwrap().load().unwrap().budget.accounts.iter().all(|a| !crate::reconciled::protected(a)));
        store.connection.execute_batch("DROP TRIGGER temp.disk_full").unwrap();

        // No backup can be made: nothing is upgraded.
        for backup in backups(&path) {
            std::fs::remove_file(backup).unwrap();
        }
        std::fs::remove_dir(path.with_file_name("backups")).unwrap();
        std::fs::write(path.with_file_name("backups"), b"not a folder").unwrap();
        let mut store = Store::open_budget(&path, "b").unwrap();
        let token = store.status().unwrap().token;
        let missing = edit(&mut store, &token, subcategory(), None).unwrap_err();
        assert!(missing.contains("backup"), "{missing}");
        assert_eq!(file(&path), (3, None, 0, 1));
        assert!(Store::open_budget(&path, "b").unwrap().load().unwrap().budget.extra.get("subcategories").is_none());
    }

    #[test]
    fn undo_after_adoption_restores_the_content_and_keeps_the_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut store, token) = saved(&path, &sample());
        let adopted = adopt(&mut store, &token);
        // Undo: no approval, the protection goes, the format stays.
        let undone = store.edit_patch(&adopted.status.token, adopted.inverse).unwrap();
        let budget = store.saved().unwrap().0;
        assert_eq!(budget.accounts, sample().accounts);
        assert_eq!(budget.schema_version, 3);
        assert_eq!(file(&path), (4, Some(3), 36, 3));
        // Redo needs no migration.
        store.edit_patch(&undone.status.token, undone.inverse).unwrap();
        assert!(crate::reconciled::protected(&store.saved().unwrap().0.accounts[0]));
        assert_eq!(file(&path), (4, Some(3), 36, 4));
        assert_eq!(backups(&path).len(), 1, "one upgrade, one backup");
    }

    #[test]
    fn only_the_adopted_budget_of_two_on_a_device_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("one/budget.sqlite3"), dir.path().join("two/budget.sqlite3"));
        let (mut one, token) = saved(&first, &sample());
        let (two, _) = saved(&second, &sample());
        let shape = layout(&second);
        adopt(&mut one, &token);
        assert_eq!(file(&first), (4, Some(3), 36, 2));
        assert_eq!(file(&second), (3, None, 0, 1));
        assert_eq!(layout(&second), shape);
        drop(two);
        assert_eq!(Store::open_budget(&second, "b").unwrap().load().unwrap().budget.schema_version, 2);
    }

    #[test]
    fn an_older_app_holding_the_file_open_is_refused_once_it_is_adopted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut store, _) = saved(&path, &sample());
        // An app of protocol 3, already connected, with a statement already prepared.
        let old = Connection::open(&path).unwrap();
        old.create_scalar_function("urbudget_storage_protocol", 0, rusqlite::functions::FunctionFlags::SQLITE_UTF8, |_| Ok(3i64)).unwrap();
        old.busy_timeout(std::time::Duration::from_secs(3)).unwrap();
        let mut rename = old.prepare("UPDATE metadata SET name=?1 WHERE id=1").unwrap();
        rename.execute(["Old app"]).unwrap();
        // The store's cache is behind now: the review reads the file again.
        let token = store.status().unwrap().token;
        adopt(&mut store, &token);
        let refused = rename.execute(["Old app again"]).unwrap_err().to_string();
        assert!(refused.contains("requires a newer UrBudget storage writer"), "{refused}");
        let account = old.execute("UPDATE accounts SET position=position WHERE id='cash'", []).unwrap_err().to_string();
        assert!(account.contains("requires a newer UrBudget storage writer"), "{account}");
        assert_eq!(file(&path).3, 2, "nothing the old app tried landed");
        drop(rename);
        // This build still writes.
        let mut other = Store::open_budget(&path, "b").unwrap();
        let mut budget = other.load().unwrap();
        budget.budget.name = "This build".into();
        other.edit_whole(&budget.token, budget.budget).unwrap();
    }

    /// Plan 5.4 (review A2-F1): while the library holds a budget because a newer UrBudget made its
    /// cloud copy, the store still reads it, but every write is refused with `UPDATE_REQUIRED:`
    /// and leaves the file as it was, and scheduled posting waits. Once the hold goes, the same
    /// store writes again.
    #[test]
    fn a_budget_held_for_a_newer_cloud_copy_is_read_but_never_written() {
        use crate::budgets::Budgets;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut start = sample();
        // Dated ahead: what scheduled posting would move into a schedule.
        let mut ahead = crate::domain::tests::purchase();
        ahead.id = "ahead".into();
        ahead.date = "2999-01-01".into();
        start.transactions.push(ahead);
        let (store, token) = saved(&path, &start);
        let library_dir = tempfile::tempdir().unwrap();
        let mut library = Budgets::load(library_dir.path()).unwrap();
        let id = library.create().unwrap();
        let mut store = store.with_update_hold(library.update_hold(&id).unwrap());
        let mut other = Budgets::load(library_dir.path()).unwrap();
        other.set_update_required(&id, true).unwrap();
        assert!(store.update_held().unwrap());
        let before = (file(&path), layout(&path));
        let mut renamed = start.clone();
        renamed.name = "Edited on a stale copy".into();
        let rename = crate::patch::Patch::diff(&start, &renamed);
        let refusals: Vec<(&str, Result<(), String>)> = vec![
            ("save", store.save(&renamed, &token).map(drop)),
            ("save_reviewed", store.save_reviewed(&renamed, &token).map(drop)),
            ("save_checked", store.save_checked(&renamed, &token).map(drop)),
            ("edit_whole", store.edit_whole(&token, renamed.clone()).map(drop)),
            ("edit_patch", store.edit_patch(&token, rename.clone()).map(drop)),
            ("edit_steps", edit(&mut store, &token, vec![Step::Patch { patch: rename.clone() }], None).map(drop)),
            ("restore_backup", store.restore_backup(&renamed, &token).map(drop)),
            ("save_synced", store.save_synced(&renamed, &token, 1, &renamed).map(drop)),
        ];
        for (path, refused) in refusals {
            let error = refused.expect_err(path);
            assert_eq!(error, newer_cloud_copy(), "{path}");
            assert!(is_update_required(&error), "{path}");
        }
        // Upkeep posts nothing and says nothing went wrong.
        let posted = store.run_schedules(&token, "2026-10-19").unwrap();
        assert_eq!(posted.token, token);
        assert!(posted.budget.transactions.iter().any(|t| t.id == "ahead"));
        // Read as it was saved, and the file is untouched.
        assert_eq!(store.load().unwrap().budget.name, start.name);
        assert_eq!((file(&path), layout(&path)), before);
        assert_eq!(store.status().unwrap().token, token);

        // This build can read the cloud copy again: the library lets go, and the store writes.
        other.set_update_required(&id, false).unwrap();
        let edited = store.edit_whole(&token, renamed).unwrap();
        assert_eq!(store.load().unwrap().budget.name, "Edited on a stale copy");
        assert_ne!(edited.status.token, token);
    }

    #[test]
    fn a_deposit_raises_the_floor_once_and_keeps_the_previous_file_recoverable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let original = sample();
        let (mut store, token) = saved(&path, &original);
        let before = file(&path);
        let old = Connection::open(&path).unwrap();
        old.create_scalar_function("urbudget_storage_protocol", 0,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8, |_| Ok(5i64)).unwrap();
        let mut change = old.prepare("UPDATE accounts SET position=position WHERE id='cash'").unwrap();
        let mut next = original.clone();
        next.accounts.push(serde_json::from_value(json!({
            "id":"cd", "kind":"tracking", "accountType":"termDeposit",
            "name":"Deposit", "archived":false, "openingBalance":0
        })).unwrap());
        let patch = Patch::diff(&original, &next);
        assert_eq!(required_by_patch(&patch).schema, 5);
        store.edit_patch(&token, patch).unwrap();
        assert_eq!(file(&path).0, 7);
        assert_eq!(file(&path).1, Some(5));
        assert!(change.execute([]).unwrap_err().to_string().contains("requires a newer UrBudget storage writer"));
        let [backup] = backups(&path).try_into().unwrap();
        drop(store);
        let reopened = Store::open_budget(&path, "b").unwrap().load().unwrap().budget;
        assert_eq!(reopened.schema_version, 5);
        assert!(reopened.accounts.iter().any(crate::deposits::is_account));
        // Check the directory before opening the backup can create SQLite sidecars.
        assert_eq!(backups(&path), [backup.clone()]);
        assert_eq!(file(&backup), before);
        let restored = Store::read_only(&backup, "b", true).unwrap();
        assert_eq!(restored.budget.unwrap().accounts, original.accounts);
    }

    #[test]
    fn retired_history_files_stay_closed_without_migration() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut store, _) = saved(&path, &sample());
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 6).unwrap();
        let before = (file(&path), layout(&path));
        assert!(is_update_required(&store.load_light().unwrap_err()));
        drop(store);
        assert!(is_update_required(&Store::open_budget(&path, "b").err().unwrap()));
        assert!(Store::read_only(&path, "b", false).unwrap().update_required);
        assert_eq!((file(&path), layout(&path)), before);
        assert!(backups(&path).is_empty());
    }

    #[test]
    fn a_file_from_a_newer_app_is_only_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let (mut open, _token) = saved(&path, &sample());
        let newer = Connection::open(&path).unwrap();
        newer.create_scalar_function("urbudget_storage_protocol", 0, rusqlite::functions::FunctionFlags::SQLITE_UTF8, |_| Ok(5i64)).unwrap();
        newer.pragma_update(None, "user_version", crate::format::MAX_STORAGE_PROTOCOL + 1).unwrap();
        // A store already open finds out at its next read, and never writes.
        assert!(is_update_required(&open.load_light().unwrap_err()));
        drop(open);
        let shape = layout(&path);
        let refused = Store::open_budget(&path, "b").err().unwrap();
        assert!(is_update_required(&refused), "{refused}");
        assert_eq!((file(&path).0, layout(&path)), (MAX_STORAGE_PROTOCOL + 1, shape));
        let access = Store::read_only(&path, "b", true).unwrap();
        assert!(access.update_required);
        assert_eq!((access.storage, access.schema, access.revision), (MAX_STORAGE_PROTOCOL + 1, 2, 1));
        assert_eq!(access.budget.unwrap().name, sample().name);

        // A schema this build doesn't know, at a protocol it does.
        newer.execute_batch("ALTER TABLE metadata ADD COLUMN budget_schema INTEGER NOT NULL DEFAULT 2; UPDATE metadata SET budget_schema=6;").unwrap();
        newer.pragma_update(None, "user_version", 4).unwrap();
        assert!(is_update_required(&Store::open_budget(&path, "b").err().unwrap()));
        let access = Store::read_only(&path, "b", false).unwrap();
        assert!(access.update_required && access.budget.is_none());
        assert_eq!((access.storage, access.schema), (4, 6));
    }

    #[test]
    fn restores_fresh_starts_and_received_copies_keep_the_floor() {
        let dir = tempfile::tempdir().unwrap();
        let mut adopted = sample();
        crate::reconciled::set(&mut adopted.accounts[0], true);
        adopted.schema_version = 3;
        // A restore into a plain file adopts, after its own pre-restore backup.
        let path = dir.path().join("restore/budget.sqlite3");
        let (mut store, token) = saved(&path, &sample());
        if COMPATIBILITY_RELEASE {
            assert!(store.restore_backup(&adopted, &token).is_err());
            assert_eq!(store.status().unwrap().token, token);
            assert!(backups(&path).is_empty());
            assert_eq!(file(&path).0, 3);
        } else {
            store.restore_backup(&adopted, &token).unwrap();
            assert_eq!(file(&path).0, 4);
            assert_eq!(file(&path).1, Some(3));
            assert_eq!(backups(&path).len(), 1);
        }
        // A fresh start keeps the source's floor, even with nothing left that needs it.
        let mut source = adopted.clone();
        crate::reconciled::set(&mut source.accounts[0], false);
        let next = crate::fresh_start::create(&source, "Next", "2026-12-01").unwrap();
        assert_eq!(next.schema_version, 3);
        let (_, _) = saved(&dir.path().join("fresh/budget.sqlite3"), &next);
        assert_eq!(file(&dir.path().join("fresh/budget.sqlite3")), (4, Some(3), 36, 1));
        // A synced copy with schema-3 content is received at schema 3, with a backup first.
        let path = dir.path().join("synced/budget.sqlite3");
        let (mut store, token) = saved(&path, &sample());
        let mut content = sample();
        crate::reconciled::set(&mut content.accounts[1], true);
        store.save_synced(&content, &token, 1, &content).unwrap();
        assert_eq!(store.saved().unwrap().0.schema_version, 3);
        assert_eq!(file(&path).0, 4);
        assert_eq!(backups(&path).len(), 1);
        // An older copy never lowers it.
        let token = store.status().unwrap().token;
        store.save_synced(&sample(), &token, 2, &sample()).unwrap();
        assert_eq!(store.saved().unwrap().0.schema_version, 3);
    }

    /// A newly created budget starts at the release floor, with nothing to back up.
    #[test]
    fn a_new_budget_starts_at_the_release_floor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        let mut new = Budget::brand_new();
        assert_eq!(new.schema_version, NEW_BUDGET_SCHEMA);
        new.name = "Fresh".into();
        new.accounts = sample().accounts;
        new.categories = sample().categories;
        let (mut store, token) = saved(&path, &new);
        let before = file(&path);
        assert_eq!(before, (3, None, 0, 1));
        assert_eq!(store.saved().unwrap().0.schema_version, 2);
        assert!(backups(&path).is_empty());
        // A later, explicit subcategory edit is the transition point.
        let review = store.preview_steps(&token, subcategory(), None).unwrap();
        let upgrade = review.upgrade.unwrap();
        assert_eq!((upgrade.from, upgrade.to), (2, 3));
        assert_eq!(file(&path), before);
        assert!(backups(&path).is_empty());
        let edit = edit(&mut store, &token, subcategory(), None).unwrap();
        assert_eq!(edit.patch.schema_version, Some(3));
        assert_eq!(file(&path), (4, Some(3), 36, 2));
        let [backup] = backups(&path).try_into().unwrap();
        assert_eq!(file(&backup), before);
        // An older app is refused at its first write.
        let old = Connection::open(&path).unwrap();
        old.create_scalar_function("urbudget_storage_protocol", 0, rusqlite::functions::FunctionFlags::SQLITE_UTF8, |_| Ok(3i64)).unwrap();
        let refused = old.execute("UPDATE metadata SET name='Old app' WHERE id=1", []).unwrap_err().to_string();
        assert!(refused.contains("requires a newer UrBudget storage writer"), "{refused}");
    }

    /// A file that doesn't say its schema, as every file before this release, is schema 2: read,
    /// opened and loaded without a change, and a whole budget value that doesn't say one is too.
    #[test]
    fn a_file_or_budget_without_a_schema_reads_as_schema_2() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("budget.sqlite3");
        drop(saved(&path, &sample()));
        let c = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let columns: Vec<String> = c.prepare("SELECT name FROM pragma_table_info('metadata')").unwrap()
            .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert!(!columns.iter().any(|c| c == "budget_schema"), "{columns:?}");
        drop(c);
        let access = Store::read_only(&path, "b", true).unwrap();
        assert_eq!((access.storage, access.schema), (3, DEFAULT_BUDGET_SCHEMA));
        assert_eq!(access.budget.unwrap().schema_version, 2);
        assert_eq!(Store::open_budget(&path, "b").unwrap().load().unwrap().budget.schema_version, 2);
        assert_eq!(Budget::default().schema_version, crate::domain::ABSENT_BUDGET_SCHEMA);
        assert_eq!(crate::domain::ABSENT_BUDGET_SCHEMA, 2);
        assert_eq!(crate::domain::NEW_BUDGET_SCHEMA, 2);
    }
}
