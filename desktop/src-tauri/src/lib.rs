// Desktop commands use the same accounting implementation as the native phone apps.
pub use urbudget_core::{domain, edit_review, engine, ledger, targets, schedules, workflows, reports, loans, patch, store, sync_merge, bank_csv, bank_import, bank_statement, ynab, ynab_files, fresh_start, import_sync, budgets};
pub mod assistant;
mod cloud;
mod library;
mod credentials;
mod save;
mod search;
mod holdings;
mod ibkr;
mod simplefin;
mod updates;
mod vault;
mod ynab_capture;
use domain::{Budget, Summary};
use patch::Patch;
use urbudget_core::search::register::RegisterReads;
use std::sync::Mutex;
use store::{Applied, Snapshot, Status, Store};
use tauri::{Manager, State, WebviewWindow};

// The window keeps a copy of the budget and sends only what changed. Commands that
// read the budget take an optional `patch`: the window's version relative to the
// draft held here (empty when they match). Commands that change it return a patch.
pub use urbudget_services::{Database, Library};

/// The language of the engine's messages from now on, "ar" or "en" (docs/LOCALIZATION.md).
#[tauri::command]
fn set_language(language: String) {
    urbudget_services::i18n::set_language(&language);
}

/// The category templates a new budget can start with, in the engine's language.
#[tauri::command(async)]
fn budget_templates() -> Vec<urbudget_core::budget_templates::BudgetTemplate> {
    urbudget_core::budget_templates::list()
}

/// The method in five cards, for How it works (guide.rs), in the engine's language.
#[tauri::command(async)]
fn guide_lesson() -> Vec<urbudget_core::guide::LessonCard> {
    urbudget_core::guide::lesson()
}

/// Learn's lessons, glossary, tours and practice tasks, for the desktop (guide/content.rs).
#[tauri::command]
fn guide_learn() -> urbudget_core::guide::content::Learn {
    urbudget_core::guide::content::learn(urbudget_core::guide::content::Platform::Desktop)
}

/// The practice budget: the sample, named Practice (guide/practice.rs). Nothing is saved.
#[tauri::command]
fn practice_budget(month: String, today: String, currency: Option<String>) -> Result<urbudget_core::domain::Budget, String> {
    urbudget_core::guide::practice::practice_budget(&month, &today, currency)
}

/// How Unassigned or a category's Available adds up (guide/explain.rs), seen on `as_of_date`
/// (today) as Budget's figures are, for day rules such as a loan minimum past due.
#[tauri::command]
fn guide_explain(db: State<'_, Database>, patch: Option<Patch>, month: String, subject: urbudget_core::guide::explain::Subject,
    as_of_date: Option<String>) -> Result<urbudget_core::guide::explain::Explanation, String> {
    let day = as_of_date.unwrap_or_else(urbudget_core::calendar::local_today);
    urbudget_core::guide::explain::explain(&db.snapshot(patch)?, &urbudget_core::calendar::CalculationContext::new(&month, &day)?, &subject)
}

/// Which practice tasks the budget shows done (guide/practice.rs). `month` is today's.
#[tauri::command]
fn guide_tasks(db: State<'_, Database>, patch: Option<Patch>, month: String) -> Result<Vec<urbudget_core::guide::practice::TaskState>, String> {
    urbudget_core::guide::practice::tasks(&db.snapshot(patch)?, &month)
}

/// The first month's milestones, or none on a budget that isn't new (guide/journey.rs).
#[tauri::command]
fn guide_journey(db: State<'_, Database>, patch: Option<Patch>, today: String, ticks: Vec<String>) -> Result<Option<urbudget_core::guide::journey::Journey>, String> {
    urbudget_core::guide::journey::journey(&db.snapshot(patch)?, &today, &ticks)
}

/// The weekly check-in's steps (guide/journey.rs).
#[tauri::command]
fn guide_checkin(db: State<'_, Database>, patch: Option<Patch>, today: String) -> Result<urbudget_core::guide::journey::Checkin, String> {
    urbudget_core::guide::journey::checkin(&db.snapshot(patch)?, &today)
}

/// Every transaction that needs a category through `as_of_date` (the local day), with its lines
/// and budget-side accounts: the one set every count and list uses (attention.rs).
#[tauri::command(async)]
fn needs_category(db: State<'_, Database>, patch: Option<Patch>, as_of_date: String) -> Result<urbudget_core::attention::NeedsCategory, String> {
    urbudget_core::attention::needs_category(&db.snapshot(patch)?, &as_of_date)
}

/// What needs attention on `as_of_date`, in separate groups (attention.rs). `params` are the
/// read's own: `horizonDays`, `client` and `budgetId`.
#[tauri::command(async)]
fn attention(db: State<'_, Database>, patch: Option<Patch>, as_of_date: String, params: Option<serde_json::Value>) -> Result<urbudget_core::attention::Attention, String> {
    let mut p = params.unwrap_or_else(|| serde_json::json!({}));
    p["asOfDate"] = serde_json::json!(as_of_date);
    urbudget_core::attention::attention_request(&db.snapshot(patch)?, &p)
}

/// The tip a new budget is at today, for the card on Budget (guide.rs). `seen` are the tips this
/// device has shown already.
#[tauri::command(async)]
fn guide_tip(db: State<'_, Database>, patch: Option<Patch>, month: String, today: String, seen: Vec<String>) -> Result<Option<urbudget_core::guide::Tip>, String> {
    urbudget_core::guide::tip(&db.snapshot(patch)?, &month, &today, &seen)
}

/// The budget a setup walkthrough's answers describe, in the engine's language. Nothing is saved
/// or assigned: the window creates it when the walkthrough gets there.
#[tauri::command(async)]
fn setup_budget(answers: urbudget_core::setup::Answers) -> Result<Budget, String> {
    urbudget_core::setup::build(&answers)
}

/// What Quick assign › Underfunded would give a budget that isn't in the library yet.
#[tauri::command(async)]
fn setup_preview(budget: Budget, month: String) -> Result<urbudget_core::setup::Preview, String> {
    urbudget_core::setup::preview(&budget, &month)
}

/// Settings' Send feedback: a new email to support in the computer's mail app, saying only which
/// app and version it's from. The destination is fixed; the window supplies nothing.
#[tauri::command]
fn feedback_open(app: tauri::AppHandle) -> Result<(), String> {
    let system = match std::env::consts::OS { "windows" => "Windows", "macos" => "macOS", _ => "Linux" };
    urbudget_services::host::open_mail(&format!("UrBudget feedback ({system} {})", app.package_info().version))
}

#[tauri::command(async)]
fn load_budget(db: State<'_, Database>, legacy_backup_keep: Option<usize>) -> Result<serde_json::Value, String> {
    if !db.is_open(){return Ok(urbudget_services::library_api::empty_snapshot());}
    let mut store = db.store()?;
    store.initialize_backup_retention(legacy_backup_keep.unwrap_or(0))?;
    serde_json::to_value(store.load_light()?).map_err(|e|e.to_string())
}
#[tauri::command(async)]
fn apply_patch(db: State<'_, Database>, patch: Patch) -> Result<Applied, String> {
    db.store()?.apply_patch(patch)
}
#[tauri::command(async)]
fn replace_draft(db: State<'_, Database>, budget: Budget) -> Result<Applied, String> {
    db.store()?.replace_draft(budget)
}
/// Commits the window's draft. `approval` is the key of the review the person saw, for an edit
/// that needs one (`edit_review`); without it such an edit is refused and nothing changes.
/// `history` says the draft is the window's own Undo or Redo (`Store::commit_history`).
#[tauri::command(async)]
fn commit_budget(db: State<'_, Database>, expected_token: String, approval: Option<edit_review::Approval>, history: Option<bool>) -> Result<Status, String> {
    db.store()?.approved(approval, |s| if history == Some(true) { s.commit_history(&expected_token) } else { s.commit(&expected_token) })
}
/// The review of committing the window's draft with `patch` applied to it, without committing.
#[tauri::command(async)]
fn edit_preview(db: State<'_, Database>, expected_token: String, patch: Option<Patch>) -> Result<edit_review::Review, String> {
    db.store()?.preview_patch(&expected_token, patch.unwrap_or_default(), true)
}
#[tauri::command(async)]
fn database_status(db: State<'_, Database>) -> Result<Status, String> {
    db.store()?.status()
}
#[tauri::command(async)]
fn calculate_budget(db: State<'_, Database>, patch: Option<Patch>, month: String, as_of_month: Option<String>,
    as_of_date: Option<String>) -> Result<Summary, String> {
    let mut b = db.snapshot(patch)?;
    calculation_context(&mut b, as_of_month.as_deref())?;
    // The day, for day rules such as a loan minimum past due (funding.rs); never saved.
    if let Some(day) = as_of_date.filter(|d| as_of_month.as_deref().is_some_and(|m| d.starts_with(m))) {
        b.extra.insert("calculationAsOfDate".into(), serde_json::json!(day));
    }
    domain::calculate(&b, &month)
}

// The window's reference month is ephemeral calculation context, never a saved budget edit.
// In this month, today's day comes with it, for day rules such as a loan minimum past due
// (funding.rs), so previews and the budget screen agree.
fn calculation_context(b: &mut Budget, as_of_month: Option<&str>) -> Result<(), String> {
    if let Some(month) = as_of_month {
        if !domain::valid_month(month) {
            return Err("Invalid calculation reference month.".into());
        }
        b.extra.insert("calculationAsOfMonth".into(), serde_json::json!(month));
        let today = urbudget_core::calendar::local_today();
        if today.starts_with(month) {
            b.extra.insert("calculationAsOfDate".into(), serde_json::json!(today));
        }
    }
    Ok(())
}
#[tauri::command(async)]
fn validate_budget(db: State<'_, Database>, patch: Option<Patch>) -> Result<(), String> {
    db.read(patch, domain::validate)
}
#[tauri::command(async)]
fn backup_database(db: State<'_, Database>) -> Result<String, String> {
    db.store()?.backup()
}
#[tauri::command(async)]
fn backup_retention(db: State<'_, Database>) -> Result<usize, String> {
    db.store()?.backup_retention()
}
#[tauri::command(async)]
fn set_backup_retention(db: State<'_, Database>, keep: usize) -> Result<(), String> {
    db.store()?.set_backup_retention(keep)
}
#[tauri::command(async)]
fn restore_budget(db: State<'_, Database>, budget: Budget, expected_token: String) -> Result<Snapshot, String> {
    db.store()?.restore_backup(&budget, &expected_token)
}
#[tauri::command(async)]
fn prune_backups(db: State<'_, Database>, keep: usize) -> Result<usize, String> {
    db.store()?.prune_backups(keep)
}
/// Saves the budget as JSON where you choose and returns the path (`None` when cancelled). The
/// budget is read before the panel opens, so it doesn't hold up saving while you choose.
#[tauri::command(async)]
fn export_budget(window: WebviewWindow, db: State<'_, Database>, patch: Option<Patch>, recovery: Option<bool>) -> Result<Option<String>, String> {
    let (name, data) = {
        let budget = db.store()?.full_draft(patch)?;
        if recovery == Some(true) {
            (save::dated(&format!("{} recovery draft", budget.name), "json"), store::export_recovery_draft(&budget)?)
        } else {
            (save::dated(&budget.name, "json"), store::export(&budget)?)
        }
    };
    save::file(&window, &name, save::Kind::Json, &data)
}
#[tauri::command(async)]
fn reconcile_budget(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account_id: String,
    balance: i64,
    date: String,
    adjustment_id: String,
) -> Result<Patch, String> {
    db.change(patch, |b| {
        domain::reconcile(b, &account_id, balance, &date, &adjustment_id)
    })
}

#[tauri::command(async)]
fn import_ynab_export(export_data: serde_json::Value) -> Result<Budget, String> {
    ynab::import_export(&export_data)
}
/// A new budget from YNAB's own export files (its .zip, or the Register and Plan CSVs), with
/// no API access. The window saves it as a separate budget.
#[tauri::command(async)]
fn import_ynab_files(
    files: Vec<ynab_files::ExportFile>,
    date_order: Option<String>,
    currency: String,
) -> Result<Budget, String> {
    ynab_files::import_files(&files, date_order.as_deref(), &currency)
}
/// Saves YNAB's Register and Plan CSVs, with the full JSON, in a folder you name and returns its
/// path (`None` when cancelled).
#[tauri::command(async)]
fn export_ynab_csv(window: WebviewWindow, db: State<'_, Database>, patch: Option<Patch>) -> Result<Option<String>, String> {
    let (name, files) = {
        let budget = db.store()?.full_draft(patch)?;
        (save::dated(&format!("{} for YNAB", budget.name), ""), store::export_ynab(&budget)?)
    };
    let Some(directory) = save::ask(&window, &name, save::Kind::Folder) else {
        return Ok(None);
    };
    std::fs::create_dir_all(&directory).map_err(|e| urbudget_services::t!("Couldn't make the folder {folder}: {e}", folder = directory.display(), e))?;
    for (file, contents) in files {
        save::write(&directory.join(file), &contents)?;
    }
    Ok(Some(save::saved(&window, &directory)))
}
/// Saves one account's transactions (or the ones listed) as a YNAB-style register CSV, newest
/// first, where you choose, and returns its path (`None` when cancelled).
#[tauri::command(async)]
fn export_transactions(
    window: WebviewWindow,
    db: State<'_, Database>,
    patch: Option<Patch>,
    account_id: Option<String>,
    ids: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let budget = db.store()?.full_draft(patch)?;
    let ids: Option<std::collections::HashSet<String>> = ids.map(|v| v.into_iter().collect());
    let data = ynab::export_register_for(
        &budget,
        |account, id| {
            account_id.as_deref().is_none_or(|a| a == account)
                && ids.as_ref().is_none_or(|set| set.contains(id))
        },
        true,
    )?;
    let name = account_id
        .as_ref()
        .and_then(|id| budget.accounts.iter().find(|a| &a.id == id))
        .map_or("All accounts", |a| a.name.as_str());
    save::file(&window, &save::dated(name, "csv"), save::Kind::Csv, data.as_bytes())
}
/// Saves a small CSV the app made (such as the bank-file template) where you choose, starting
/// with `name`, and returns its path (`None` when cancelled).
#[tauri::command(async)]
fn write_export(window: WebviewWindow, name: String, contents: String) -> Result<Option<String>, String> {
    let plain = name.len() <= 80
        && name.ends_with(".csv")
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c));
    if !plain {
        return Err(urbudget_services::t!("Choose a plain .csv file name."));
    }
    save::file(&window, &name, save::Kind::Csv, contents.as_bytes())
}
#[tauri::command(async)]
fn read_recovery(db: State<'_, Database>) -> Result<Option<serde_json::Value>, String> {
    db.store()?.read_recovery()
}
#[tauri::command(async)]
fn discard_recovery(db: State<'_, Database>) -> Result<(), String> {
    db.store()?.discard_recovery()
}

#[tauri::command(async)]
fn preview_schedules(
    db: State<'_, Database>,
    patch: Option<Patch>,
    through: String,
    selected: Option<String>,
    skip: bool,
) -> Result<Patch, String> {
    db.change(patch, |mut b| {
        schedules::apply(&mut b, &through, selected.as_deref(), None, skip)?;
        Ok(b)
    })
}
#[tauri::command(async)]
fn run_schedules(
    db: State<'_, Database>,
    expected_token: String,
    through: String,
) -> Result<Snapshot, String> {
    db.store()?.run_schedules(&expected_token, &through)
}
#[tauri::command(async)]
fn project_loan(
    balance: i64,
    terms: loans::Terms,
    start: String,
    extra: i64,
    lump: Option<i64>,
) -> Result<loans::Projection, String> {
    loans::project_with(balance, &terms, &start, extra, lump.unwrap_or(0))
}
#[tauri::command(async)]
fn loan_payment_by_date(
    balance: i64,
    terms: loans::Terms,
    start: String,
    due: String,
    lump: Option<i64>,
) -> Result<i64, String> {
    loans::payment_by_date_with(balance, &terms, &start, &due, lump.unwrap_or(0))
}
#[tauri::command(async)]
fn record_loan_payment(
    db: State<'_, Database>,
    patch: Option<Patch>,
    terms: loans::Terms,
    from: String,
    amount: i64,
    date: String,
    id: String,
) -> Result<Patch, String> {
    db.change(patch, |mut b| {
        loans::record(&mut b, &terms, &from, amount, &date, &id)?;
        Ok(b)
    })
}

/// Brief 06 (Request 36): the payoff screens' reads (`loan_reads`, `loan_views`), one quote for
/// every entry point, read from the draft as the phones read theirs.
#[tauri::command(async)]
fn loan_read(db: State<'_, Database>, patch: Option<Patch>, method: String, params: serde_json::Value) -> Result<serde_json::Value, String> {
    let reads = ["loanSummary", "loanPlanPreview", "loanPaymentPreview", "fundingReservations"];
    if !reads.contains(&method.as_str()) && !urbudget_core::loan_views::METHODS.contains(&method.as_str()) {
        return Err(format!("Unknown engine method: {method}"));
    }
    db.read(patch, |b| urbudget_core::commands::read(b, &method, &params))
}
/// Brief 06: the typed loan writes (`loan_writes::METHODS`), applied to the draft and saved
/// through brief 01's review like any other change.
#[tauri::command(async)]
fn loan_change(db: State<'_, Database>, patch: Option<Patch>, method: String, params: serde_json::Value) -> Result<Patch, String> {
    if !urbudget_core::loan_writes::METHODS.contains(&method.as_str()) {
        return Err(format!("Unknown engine method: {method}"));
    }
    db.change(patch, |b| urbudget_core::commands::apply(b, &method, &params).map(|o| o.budget))
}
/// An expense's reimbursements, what's left to come back, and money in that could be it
/// (`reimburse::details`).
#[tauri::command(async)]
fn reimbursement_details(db: State<'_, Database>, patch: Option<Patch>, expense_id: String) -> Result<urbudget_core::reimburse::Details, String> {
    db.read(patch, |b| urbudget_core::reimburse::details(b, &expense_id))
}
/// Which category each editor fills in for a payee (`payee_choice::projection`; B01, B04).
#[tauri::command(async)]
fn payee_choices(db: State<'_, Database>, patch: Option<Patch>) -> Result<urbudget_core::payee_choice::Projection, String> {
    db.read(patch, |b| Ok(urbudget_core::payee_choice::projection(b)))
}
/// The register's matcher index for the window's draft (search::register, Request 57). The window
/// sends it through its bridge queue, so it reads the draft the register shows; the store's lock
/// is released before indexing.
#[tauri::command(async)]
fn register_prepare(db: State<'_, Database>, reads: State<'_, RegisterReads>, patch: Option<Patch>) -> Result<serde_json::Value, String> {
    let (budget, token) = {
        let mut store = db.store()?;
        let budget = store.snapshot_draft(patch)?;
        (budget, store.status()?.token)
    };
    Ok(reads.prepare(&budget, &token))
}
/// A query on a prepared index: its own invocation, outside the bridge queue and the store, so
/// typing never waits for a save.
#[tauri::command(async)]
fn register_query(reads: State<'_, RegisterReads>, handle: String, query: serde_json::Value, account: Option<String>, today: String) -> Result<serde_json::Value, String> {
    reads.query(&serde_json::json!({"handle": handle, "query": query, "account": account.unwrap_or_default(), "today": today}))
}
#[tauri::command(async)]
fn register_release(reads: State<'_, RegisterReads>, handle: Option<String>, all: Option<bool>) {
    reads.release(&serde_json::json!({"handle": handle, "all": all.unwrap_or(false)}));
}
/// Brief 03b: what `reimburse_transaction` would write for the same request, with the key a
/// confirmation of reduced detail sends back (`reimburse::preview`).
#[tauri::command(async)]
fn reimbursement_preview(db: State<'_, Database>, patch: Option<Patch>, request: urbudget_core::reimburse::Request) -> Result<urbudget_core::reimburse::Preview, String> {
    db.read(patch, |b| urbudget_core::reimburse::preview(b, &request))
}
/// Brief 03b: what a payee rule edit and running the rules again would change
/// (`payee_rules::preview`), and what deleting a category into a replacement would do
/// (`category_replace::preview`).
#[tauri::command(async)]
fn payee_rule_preview(db: State<'_, Database>, patch: Option<Patch>, request: serde_json::Value) -> Result<serde_json::Value, String> {
    db.read(patch, |b| urbudget_core::payee_rules::preview(b, &request))
}
#[tauri::command(async)]
fn category_replacement_preview(db: State<'_, Database>, patch: Option<Patch>, request: serde_json::Value) -> Result<serde_json::Value, String> {
    db.read(patch, |b| urbudget_core::category_replace::preview(b, &request))
}
/// Money back for an expense, as a new deposit or out of one recorded already.
#[tauri::command(async)]
fn reimburse_transaction(db: State<'_, Database>, patch: Option<Patch>, request: urbudget_core::reimburse::Request) -> Result<Patch, String> {
    db.change(patch, |b| urbudget_core::reimburse::reimburse(b, request))
}
/// Brief 02: a card paid from a budget cash account, and an account created or edited with its
/// payment category (`accounts`).
#[tauri::command(async)]
fn card_payment(db: State<'_, Database>, patch: Option<Patch>, payment: urbudget_core::accounts::CardPayment) -> Result<Patch, String> {
    db.change(patch, |b| urbudget_core::accounts::card_payment(b, payment))
}
#[tauri::command(async)]
fn account_create(db: State<'_, Database>, patch: Option<Patch>, account: urbudget_core::accounts::NewAccount) -> Result<Patch, String> {
    db.change(patch, |b| urbudget_core::accounts::create(b, account))
}
#[tauri::command(async)]
fn account_update(db: State<'_, Database>, patch: Option<Patch>, change: urbudget_core::accounts::AccountUpdate) -> Result<Patch, String> {
    db.change(patch, |b| urbudget_core::accounts::update(b, change))
}
/// The card payment form's sources and figures, with the `revision` its payment sends back so a
/// card, source or payment category changed meanwhile is refused (`accounts::card_payment_preview`).
#[tauri::command(async)]
fn card_payment_preview(db: State<'_, Database>, patch: Option<Patch>, card_id: String, from_id: Option<String>, month: Option<String>) -> Result<urbudget_core::accounts::CardPaymentPreview, String> {
    db.read(patch, |b| urbudget_core::accounts::card_payment_preview(b, &card_id, from_id.as_deref(), month.as_deref()))
}
#[tauri::command(async)]
fn account_update_preview(db: State<'_, Database>, patch: Option<Patch>, change: urbudget_core::accounts::AccountUpdate) -> Result<urbudget_core::accounts::Impact, String> {
    db.read(patch, |b| urbudget_core::accounts::update_impact(b, &change))
}
/// Delete a reimbursement deposit or release an existing deposit's linked lines.
#[tauri::command(async)]
fn unreimburse_transaction(db: State<'_, Database>, patch: Option<Patch>, transaction_id: String, expense_id: String, delete_transaction: bool) -> Result<Patch, String> {
    db.change(patch, |b| urbudget_core::reimburse::reverse(b, &transaction_id, &expense_id, Some(delete_transaction)))
}

#[tauri::command(async)]
fn budget_action(
    db: State<'_, Database>,
    patch: Option<Patch>,
    action: serde_json::Value,
) -> Result<Patch, String> {
    db.change(patch, |b| workflows::apply(b, &action))
}
/// What every quick-assign option would change, in one read of the budget (see
/// `workflows::auto_assign_preview`): the inspector shows them all at once.
#[tauri::command(async)]
fn auto_assign_preview(
    db: State<'_, Database>,
    patch: Option<Patch>,
    month: String,
    categories: Vec<String>,
    limit_to_available: bool,
    as_of_month: Option<String>,
) -> Result<std::collections::HashMap<String, Option<Vec<workflows::AssignChange>>>, String> {
    let mut b = db.snapshot(patch)?;
    calculation_context(&mut b, as_of_month.as_deref())?;
    workflows::auto_assign_preview(&b, &month, &categories, limit_to_available)
}

/// Selected Underfunded in figures, with or without the limit to free money
/// (`quick_assign::underfunded_preview`).
#[tauri::command(async)]
fn underfunded_preview(
    db: State<'_, Database>, patch: Option<Patch>, month: String, categories: Vec<String>,
    limit_to_available: bool, as_of_month: Option<String>,
) -> Result<urbudget_core::quick_assign::UnderfundedPreview, String> {
    db.read(patch, |b| urbudget_core::quick_assign::underfunded_preview(b, &month, &categories, limit_to_available, as_of_month.as_deref()))
}
/// How the Forecast counts a category's target, for the target editor (`forecast_treatment::read`).
#[tauri::command(async)]
fn forecast_treatment(
    db: State<'_, Database>, patch: Option<Patch>, category_id: String, today: String,
    draft: Option<urbudget_core::forecast_treatment::Draft>,
) -> Result<urbudget_core::forecast_treatment::Read, String> {
    db.read(patch, |b| urbudget_core::forecast_treatment::read(b, &category_id, &today, draft.as_ref()))
}

fn auto_assign_result(mut b: Budget, month: &str, mode: &str, categories: &[String], limit: bool, as_of: Option<&str>) -> Result<Summary, String> {
    calculation_context(&mut b, as_of)?;
    let result = workflows::apply(b, &serde_json::json!({
        "type":"autoAssign", "month":month, "mode":mode, "categories":categories, "limitToAvailable":limit
    }))?;
    domain::calculate(&result, month)
}

/// The actual accounting result for the option being reviewed; no draft is changed.
#[tauri::command(async)]
fn preview_auto_assign_result(
    db: State<'_, Database>, patch: Option<Patch>, month: String, mode: String,
    categories: Vec<String>, limit_to_available: bool, as_of_month: Option<String>,
) -> Result<Summary, String> {
    auto_assign_result(db.snapshot(patch)?, &month, &mode, &categories, limit_to_available, as_of_month.as_deref())
}
#[tauri::command(async)]
fn calculate_reports(
    db: State<'_, Database>,
    patch: Option<Patch>,
    filter: reports::Filter,
) -> Result<reports::Report, String> {
    db.read(patch, |b| reports::calculate(b, &filter))
}
#[tauri::command(async)]
fn forecast(
    db: State<'_, Database>,
    patch: Option<Patch>,
    today: String,
    through: String,
    account_ids: Option<Vec<String>>,
) -> Result<reports::Forecast, String> {
    db.read(patch, |b| reports::forecast_for_accounts(b, &today, &through, &account_ids.unwrap_or_default()))
}
/// Saves the reports as CSV where you choose and returns the path (`None` when cancelled).
#[tauri::command(async)]
fn export_reports(
    window: WebviewWindow,
    db: State<'_, Database>,
    patch: Option<Patch>,
    filter: reports::Filter,
) -> Result<Option<String>, String> {
    let data = db.read(patch, |b| reports::csv(b, &reports::calculate(b, &filter)?))?;
    save::file(&window, &save::dated("Reports", "csv"), save::Kind::Csv, data.as_bytes())
}
/// A category's spending by subcategory (`spending::breakdown`): its rows, its contributing lines
/// and, with a subcategory choice, that choice's subtotal.
#[tauri::command(async)]
fn subcategory_breakdown(
    db: State<'_, Database>,
    patch: Option<Patch>,
    request: serde_json::Value,
) -> Result<urbudget_core::spending::Breakdown, String> {
    db.read(patch, |b| urbudget_core::spending::breakdown(b, &urbudget_core::spending::Request::read(&request)?))
}
/// Saves a category's spending by subcategory as CSV (`spending::csv`) where you choose and
/// returns the path (`None` when cancelled).
#[tauri::command(async)]
fn export_subcategories(
    window: WebviewWindow,
    db: State<'_, Database>,
    patch: Option<Patch>,
    request: serde_json::Value,
) -> Result<Option<String>, String> {
    let data = db.read(patch, |b| urbudget_core::spending::csv(b, &urbudget_core::spending::Request::read(&request)?))?;
    save::file(&window, &save::dated("Subcategories", "csv"), save::Kind::Csv, data.as_bytes())
}
/// An investment account's page: how it did over each period, what it holds, earned and was
/// charged (`investment_stats::page`). None for an account no source fills.
#[tauri::command(async)]
fn investment_page(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account_id: String,
) -> Result<Option<urbudget_core::investment_stats::Page>, String> {
    db.read(patch, |b| Ok(urbudget_core::investment_stats::page(b, &account_id)))
}
/// The investment accounts together over the filter's months, for the Investments reports.
#[tauri::command(async)]
fn investments_report(
    db: State<'_, Database>,
    patch: Option<Patch>,
    filter: reports::Filter,
    today: String,
) -> Result<urbudget_core::investment_stats::Portfolio, String> {
    db.read(patch, |b| urbudget_core::investment_stats::portfolio_on(b, &filter, Some(&today)))
}
/// Saves the investments report as CSV where you choose and returns the path (`None` when cancelled).
#[tauri::command(async)]
fn export_investments(
    window: WebviewWindow,
    db: State<'_, Database>,
    patch: Option<Patch>,
    filter: reports::Filter,
    today: String,
) -> Result<Option<String>, String> {
    let data = db.read(patch, |b| urbudget_core::investment_stats::csv(b, &urbudget_core::investment_stats::portfolio_on(b, &filter, Some(&today))?))?;
    save::file(&window, &save::dated("Investments", "csv"), save::Kind::Csv, data.as_bytes())
}

#[tauri::command(async)]
fn preview_bank_file(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    content: String,
    format: String,
    date_format: String,
    flip_signs: bool,
    columns: Option<bank_csv::Columns>,
) -> Result<bank_import::CompactReview, String> {
    db.read(patch, |b| {
        bank_import::preview_compact(b, &account, &content, &format, &date_format, flip_signs, columns.as_ref())
    })
}
/// A statement that isn't UTF-8, sent as ISO-8859-1 so its bytes cross unchanged: its text in the
/// encoding they fit (with `sheet`, a workbook's sheet of that name).
#[tauri::command(async)]
fn decode_statement(latin1: String, sheet: Option<String>) -> Result<bank_csv::Decoded, String> {
    bank_csv::decode_latin1(&latin1, sheet.as_deref())
}
/// An import of a file into an account, read as its last file was (see `bank_statement::start`).
#[tauri::command(async)]
fn bank_session(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    content: String,
    session: String,
    budget: String,
    sheet: Option<String>,
    // A file the assistant wrote the standard way.
    prepared: Option<bool>,
) -> Result<bank_statement::Session, String> {
    if prepared == Some(true) {
        return Ok(bank_statement::start_prepared(&content, &account, &session, &budget));
    }
    db.read(patch, |b| bank_statement::start(b, &account, &content, &session, &budget, sheet))
}
/// The file as lines, each with what became of it.
#[tauri::command(async)]
fn bank_statement(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    content: String,
    session: bank_statement::Session,
) -> Result<bank_statement::Statement, String> {
    db.read(patch, |b| bank_statement::statement(b, &account, &content, &session))
}
/// The statement, and the review of its lines that read.
#[tauri::command(async)]
fn bank_statement_preview(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    content: String,
    session: bank_statement::Session,
) -> Result<bank_statement::StatementPreview, String> {
    db.read(patch, |b| bank_statement::preview_statement(b, &account, &content, &session))
}
/// Changes to an import, where they still fit it.
#[tauri::command(async)]
fn bank_apply_fixes(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    content: String,
    session: bank_statement::Session,
    fixes: bank_statement::Fixes,
) -> Result<bank_statement::Applied, String> {
    db.read(patch, |b| bank_statement::apply_fixes(b, &account, &content, &session, &fixes))
}
/// A CSV's header row, first rows and the columns an import would read, for choosing them.
#[tauri::command(async)]
fn bank_file_columns(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    content: String,
    columns: Option<bank_csv::Columns>,
) -> Result<bank_csv::Layout, String> {
    db.read(patch, |b| bank_csv::layout(b, &account, &content, columns.as_ref()))
}
/// With `remember`, the account keeps how this file read for its next one.
#[tauri::command(async)]
fn import_bank_file(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account: String,
    choices: Vec<bank_import::Choice>,
    remember: Option<bank_csv::FileSettings>,
) -> Result<Patch, String> {
    db.change(patch, |b| {
        let mut b = bank_import::apply(b, &account, choices)?;
        if let Some(settings) = remember {
            bank_csv::remember(&mut b, &account, settings)?;
        }
        Ok(b)
    })
}

#[tauri::command(async)]
fn upsert_transaction(
    db: State<'_, Database>,
    patch: Option<Patch>,
    mut transaction: domain::Transaction,
) -> Result<Patch, String> {
    let mut store = db.store()?;
    store.restore_transaction(&mut transaction)?;
    store.change_draft(patch, |budget| upsert(budget, transaction))
}
/// Use the shared transaction mutation so native Android follows the same rules.
fn upsert(budget: Budget, transaction: domain::Transaction) -> Result<Budget, String> {
    workflows::upsert_transaction(budget, transaction)
}
#[tauri::command(async)]
fn source_loan_terms(
    db: State<'_, Database>,
    patch: Option<Patch>,
    account_id: String,
) -> Result<loans::Terms, String> {
    db.read(patch, |b| loans::source_terms(b, &account_id))
}

/// Saves `budget` as a new budget file and returns its id. The open budget is unchanged.
#[tauri::command(async)]
fn create_budget(library: State<'_, Library>, db: State<'_, Database>, cloud: State<'_, cloud::Cloud>, budget: Budget, fresh_start_token: Option<String>, patch: Option<Patch>, local_only: Option<bool>) -> Result<String, String> {
    domain::validate(&budget)?;
    let mut catalog = library.lock();
    let budget = if let Some(token) = fresh_start_token {
        let source = db.store()?.fresh_start_source(patch, &token)?;
        fresh_start::prepare(budget, &source)?
    } else {
        budget
    };
    let id = urbudget_services::cloud::v2::create_with_scope(&cloud, &mut catalog, &budget, local_only.unwrap_or(false))?;
    let saved = Store::open_budget(&catalog.database(&id)?, &id).and_then(|store| {
        let mut store = store.with_backup_preferences(catalog.data_dir());
        let token = store.status()?.token;
        store.save(&budget, &token)
    });
    if let Err(e) = saved {
        catalog.forget_new(&id)?;
        return Err(e);
    }
    catalog.mark_available(&id)?;drop(catalog);
    Ok(id)
}
/// Shows a file in the system file manager. Only paths inside the app's data folder, and exports
/// saved since it started.
#[tauri::command(async)]
fn reveal_path(library: State<'_, Library>, saved: State<'_, save::Saved>, path: String) -> Result<(), String> {
    let root = library
        .lock()
        .data_dir()
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let target = std::path::PathBuf::from(&path)
        .canonicalize()
        .map_err(|_| urbudget_services::t!("That file no longer exists."))?;
    if !target.starts_with(&root) && !saved.contains(&target) {
        return Err(urbudget_services::t!("Only files in the app's data folder, or ones it just saved, can be shown."));
    }
    let shown = if cfg!(target_os = "windows") {
        // canonicalize returns a verbatim `\\?\` path, which Explorer does not accept.
        let plain = target.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        std::process::Command::new("explorer").arg(format!("/select,{plain}")).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg("-R").arg(&target).spawn()
    } else {
        std::process::Command::new("xdg-open")
            .arg(target.parent().unwrap_or(&target))
            .spawn()
    };
    shown.map(|_| ()).map_err(|e| e.to_string())
}

pub fn run() {
    let context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    let context = updates::use_local_server(context);
    let builder = tauri::Builder::default();
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    let builder = builder.plugin(tauri_plugin_dialog::init());
    builder
        .setup(|app| {
            let directory = app.path().app_data_dir()?;
            #[cfg(debug_assertions)]
            let directory = std::env::var_os("LOCAL_BUDGET_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or(directory);
            // Before anything writes there: an empty folder is a copy opened for the first time.
            app.manage(urbudget_services::usage::Usage::open(&directory));
            vault::init(&directory);
            let mut library = budgets::Budgets::load(&directory).map_err(std::io::Error::other)?;
            urbudget_services::library_api::repair_local_catalog(&mut library).map_err(std::io::Error::other)?;
            let store = urbudget_services::library_api::open_current(&mut library).map_err(std::io::Error::other)?;
            app.manage(Database::new(store));
            app.manage(RegisterReads::default());
            app.manage(Library(Mutex::new(library)));
            app.manage(ynab_capture::PendingImport::default());
            app.manage(save::Saved::default());
            app.manage(cloud::Cloud::new(&directory));
            app.manage(simplefin::SimpleFin::new(&directory));
            app.manage(ibkr::Ibkr::new());
            app.manage(urbudget_services::search::Sessions::default());
            assistant::manage(app, directory);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library::library_snapshot,
            library::library_open,
            library::library_trash,
            library::library_purge,
            library::library_restore,
            library::library_review_deletion,
            library::library_evict,
            library::library_recover,
            library::sync_enable,
            library::editor_checkpoint,
            library::editor_discard,
            library::editor_recovery,
            set_language,
            budget_templates,
            guide_lesson,
            guide_tip,
            guide_learn,
            practice_budget,
            guide_explain,
            search::search_open,
            search::search_query,
            search::search_refresh,
            search::search_sources,
            search::search_resolve,
            search::search_close,
            search::search_registry,
            guide_tasks,
            guide_journey,
            guide_checkin,
            needs_category,
            attention,
            setup_budget,
            setup_preview,
            upsert_transaction,
            source_loan_terms,
            preview_bank_file,
            bank_file_columns,
            decode_statement,
            bank_session,
            bank_statement,
            bank_statement_preview,
            bank_apply_fixes,
            import_bank_file,
            budget_action,
            reimbursement_details,
            payee_choices,
            register_prepare,
            register_query,
            register_release,
            reimburse_transaction,
            reimbursement_preview,
            payee_rule_preview,
            category_replacement_preview,
            unreimburse_transaction,
            card_payment,
            account_create,
            account_update,
            account_update_preview,
            card_payment_preview,
            auto_assign_preview,
            preview_auto_assign_result,
            underfunded_preview,
            forecast_treatment,
            calculate_reports,
            forecast,
            export_reports,
            subcategory_breakdown,
            export_subcategories,
            investment_page,
            investments_report,
            export_investments,
            export_transactions,
            write_export,
            load_budget,
            apply_patch,
            replace_draft,
            commit_budget,
            edit_preview,
            database_status,
            calculate_budget,
            validate_budget,
            backup_database,
            backup_retention,
            set_backup_retention,
            restore_budget,
            prune_backups,
            export_budget,
            reconcile_budget,
            ynab_capture::sync_ynab,
            ynab_capture::resolve_ynab,
            ynab_capture::ynab_plans,
            ynab_capture::accept_ynab_import,
            credentials::ynab_tokens,
            credentials::forget_ynab_token,
            credentials::secret_store,
            simplefin::simplefin_status,
            simplefin::simplefin_connect,
            simplefin::simplefin_accounts,
            simplefin::simplefin_disconnect,
            simplefin::simplefin_sync,
            simplefin::simplefin_import,
            simplefin::simplefin_holdings,
            holdings::holdings_file,
            holdings::holdings_record,
            simplefin::simplefin_open,
            ibkr::ibkr_status,
            ibkr::ibkr_connect,
            ibkr::ibkr_fetch,
            ibkr::ibkr_file,
            ibkr::ibkr_disconnect,
            ibkr::ibkr_apply,
            ibkr::ibkr_review,
            ibkr::ibkr_import,
            ibkr::ibkr_open,
            run_schedules,
            preview_schedules,
            project_loan,
            loan_payment_by_date,
            record_loan_payment,
            loan_read,
            loan_change,
            import_ynab_export,
            import_ynab_files,
            export_ynab_csv,
            read_recovery,
            discard_recovery,
            create_budget,
            reveal_path,
            updates::restart_app,
            updates::update_channel,
            updates::update_asks_password,
            updates::check_store_update,
            updates::install_store_update,
            updates::download_store_update,
            updates::apply_store_update,
            updates::open_update_store,
            updates::report_usage,
            feedback_open,
            cloud::cloud_status,
            cloud::account_overview,
            cloud::account_start,
            cloud::account_verify,
            cloud::account_sign_out,
            cloud::account_open,
            cloud::account_delete,
            cloud::sync::sync_now,
            cloud::sync::sync_key_info,
            cloud::sync::sync_devices,
            cloud::sync::sync_setup,
            cloud::sync::sync_unlock,
            cloud::sync::sync_upgrade,
            cloud::sync::sync_reset,
            cloud::sync::sync_recovery_create,
            cloud::sync::sync_recovery_unsaved,
            cloud::sync::sync_recovery_saved,
            cloud::sync::sync_pair_offer,
            cloud::sync::sync_pair_state,
            cloud::sync::sync_pair_cancel,
            cloud::sync::sync_pair_request,
            cloud::sync::sync_pair_wait,
            cloud::sync::sync_pair_approve,
            cloud::sync::sync_track,
            cloud::sync::sync_download,
            cloud::sync::sync_resolve,
            cloud::sync::sync_remove,
            cloud::sync::sync_lock,
            assistant::assistant_status,
            assistant::assistant_sign_in,
            assistant::assistant_cancel_sign_in,
            assistant::assistant_sign_out,
            assistant::assistant_settings,
            assistant::assistant_set_key,
            assistant::assistant_forget_key,
            assistant::assistant_models,
            assistant::assistant_threads,
            assistant::assistant_thread,
            assistant::assistant_delete_thread,
            assistant::assistant_notes,
            assistant::assistant_rename_thread,
            assistant::assistant_continue,
            assistant::assistant_rate,
            assistant::assistant_delete_all,
            assistant::assistant_attach,
            assistant::assistant_detach,
            assistant::assistant_send,
            assistant::assistant_stop,
            assistant::assistant_retry,
            assistant::assistant_open,
            assistant::assistant_report_reply,
            assistant::assistant_report,
            assistant::assistant_print,
            assistant::assistant_spreadsheet,
            assistant::assistant_log_error,
            assistant::assistant_apply,
            assistant::assistant_revise,
            assistant::assistant_mark,
            assistant::assistant_import,
            assistant::assistant_save_import
        ])
        .run(context)
        .expect("Unable to start UrBudget");
}

#[cfg(test)]
mod tests {
    use super::*;
    use urbudget_core::test_support::{purchase, sample};

    #[test]
    fn returning_money_previews_the_remaining_future_deficit_instead_of_free_cash() {
        let mut b = sample();
        b.assignments[0].amount = 50_000;
        b.assignments.push(domain::Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "food".into(), amount: 60_000 });
        let mut t = purchase(); t.account_id = "cash".into(); t.amount = -45_000; t.splits[0].amount = t.amount;
        b.transactions.push(t);
        let original = b.clone();
        let result = auto_assign_result(b, "2026-10", "resetAvailable", &["food".into()], true, Some("2026-10")).unwrap();
        assert_eq!((result.ready_to_assign, result.future_ready_to_assign), (0, -5000));
        assert_eq!(result.future_shortfalls[0].amount, 5000);
        assert_eq!(result.categories[0].available, 0);
        assert!(!original.extra.contains_key("calculationAsOfMonth"));
        assert_eq!(original.assignments[0].amount, 50_000);
    }

    #[test]
    fn derived_reads_release_the_store_lock_and_keep_their_own_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(Some(Store::open(&dir.path().join("budget.db")).unwrap()));
        let original = db.snapshot(None).unwrap();
        let mut window = original.clone(); window.name = "Window preview".into();
        let patch = Patch::diff(&original, &window);
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (resume_tx, resume_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let db_ref = &db;
            let reader = scope.spawn(move || db_ref.read(Some(patch), |b| {
                started_tx.send(()).unwrap();
                resume_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
                Ok(b.name.clone())
            }));
            started_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            {
                let mut guard = db.0.try_lock().expect("derived calculation must not hold the persistence lock");
                let store = guard.as_mut().unwrap();
                assert_eq!(store.snapshot_draft(None).unwrap(), original, "preview patch never becomes a draft edit");
                let mut changed = original.clone(); changed.name = "New draft".into();
                store.apply_patch(Patch::diff(&original, &changed)).unwrap();
            }
            resume_tx.send(()).unwrap();
            assert_eq!(reader.join().unwrap().unwrap(), "Window preview");
        });
        assert_eq!(db.snapshot(None).unwrap().name, "New draft");
    }

    #[test]
    fn a_new_transaction_is_stamped_when_added_and_edits_keep_the_time() {
        let mut copied = purchase();
        copied.set_created_at("2001-01-01T00:00:00.000Z");
        let before = domain::stamp_now();
        let b = upsert(sample(), copied).unwrap();
        let added = b.transactions[0].created_at().unwrap().to_owned();
        assert!(added >= before && added.len() == "2026-10-19T19:11:08.123Z".len(), "{added}");

        // An editor that rebuilds the record leaves the time out; one that sends another can't
        // change it either.
        let mut edited = b.transactions[0].clone();
        edited.memo = "Edited".into();
        edited.extra.remove("createdAt");
        let b = upsert(b, edited.clone()).unwrap();
        assert_eq!((b.transactions[0].memo.as_str(), b.transactions[0].created_at()), ("Edited", Some(added.as_str())));
        edited.set_created_at("2030-01-01T00:00:00.000Z");
        let b = upsert(b, edited).unwrap();
        assert_eq!(b.transactions[0].created_at(), Some(added.as_str()));

        // One from before the app kept the time stays without one.
        let mut old = purchase();
        old.id = "old".into();
        let mut b = b;
        b.transactions.push(old.clone());
        old.set_created_at("2030-01-01T00:00:00.000Z");
        let b = upsert(b, old).unwrap();
        assert_eq!(b.transactions[1].created_at(), None);
    }

    #[test]
    fn invalid_new_loan_payments_return_errors_without_changing_the_store_draft() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("budget.db")).unwrap();
        let token = store.load().unwrap().token;
        let mut b = sample();
        b.accounts[1].id = "loan".into();
        b.accounts[1].kind = domain::AccountKind::Tracking;
        b.accounts[1].opening_balance = -100_000;
        b.categories.retain(|c| c.payment_account().is_none());
        b.extra.insert("loans".into(), serde_json::json!([{
            "accountId":"loan", "categoryId":"food", "annualRateBasisPoints":1200,
            "monthlyPayment":10000, "monthlyFees":0
        }]));
        let saved_token = store.save(&b, &token).unwrap().token;
        let saved = store.snapshot_draft(None).unwrap();
        let mut before = saved.clone();
        before.name = "Unsaved draft to preserve".into();
        store.apply_patch(Patch::diff(&saved, &before)).unwrap();
        let mut payment = purchase();
        payment.account_id = "cash".into();
        payment.transfer_account_id = Some("loan".into());
        payment.transfer_status = Some(domain::Cleared::Uncleared);
        for date in ["x", "2026-1-1", "2026-02-30", "2026-é-01"] {
            payment.date = date.into();
            let error = store.change_draft(None, |b| upsert(b, payment.clone())).unwrap_err();
            assert!(error.contains("invalid date"), "{date}: {error}");
            assert_eq!(store.snapshot_draft(None).unwrap(), before);
            assert_eq!(store.status().unwrap().token, saved_token);
            assert!(store.has_unsaved_draft());
        }
        assert_eq!(store.saved().unwrap().0, b);
        payment.date = "2026-10-15".into();
        let changes = store.change_draft(None, |b| upsert(b, payment)).unwrap();
        let mut valid = before.clone();
        changes.apply(&mut valid);
        assert_eq!(valid.transactions.len(), 2, "a valid payment still adds its monthly interest");
        assert_eq!(valid.transactions.iter().find(|t| t.id == "loan-interest:loan:2026-10").unwrap().amount, -1000);
        assert_eq!(store.snapshot_draft(None).unwrap(), before, "commands return a patch for the caller to apply");
    }
}
