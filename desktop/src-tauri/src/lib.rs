// Desktop commands use the same accounting implementation as the native phone apps.
pub use urbudget_core::{domain, edit_review, engine, ledger, targets, schedules, workflows, reports, loans, patch, store, bank_csv, bank_import, bank_statement, ynab, ynab_files, fresh_start, import_sync, budgets};
pub mod assistant;
mod save;
mod updates;
use patch::Patch;
use serde_json::Value;
use tauri::{Manager, State, WebviewWindow};
pub use urbudget_services::{runtime::Runtime, Database, Library};

// The window reaches the budget, its library, the account and sync, the bank connections, the
// assistant and the engine through one command, `engine_call`: the phones' dispatcher
// (`Runtime::answer`), with the same method names, parameters and replies, over the one `Runtime`
// this process keeps. The commands beside it are the desktop's own: saving files where you choose,
// showing them, the assistant's files and printing, updates and feedback. Reads of the open budget
// take an optional `patch`: the window's version relative to the saved budget (empty when they match).

/// One of the runtime's methods (runtime.rs `Runtime::dispatch`), by the name the phones send, with
/// its parameters, answered as the phones are answered: in the envelope (`runtime::envelope`), its
/// reply under `ok` or its refusal under `error`, with what became of the open budget.
#[tauri::command]
async fn engine_call(runtime: State<'_, Runtime>, method: String, params: Option<Value>) -> Result<Value, String> {
    let params = params.filter(Value::is_object).unwrap_or_else(|| Value::Object(Default::default()));
    Ok(runtime.answer(&method, params).await)
}

/// Settings' Send feedback: a new email to support in the computer's mail app, saying only which
/// app and version it's from. The destination is fixed; the window supplies nothing.
#[tauri::command]
fn feedback_open(app: tauri::AppHandle) -> Result<(), String> {
    let system = match std::env::consts::OS { "windows" => "Windows", "macos" => "macOS", _ => "Linux" };
    urbudget_services::host::open_mail(&format!("UrBudget feedback ({system} {})", app.package_info().version))
}

/// What protects saved secrets here, or None where they aren't kept. Off the main thread: on
/// Linux the first call asks the session bus whether a keyring is running.
#[tauri::command(async)]
fn secret_store() -> Option<&'static str> {
    urbudget_services::vault::store()
}

/// Saves the budget as JSON where you choose and returns the path (`None` when cancelled). The
/// budget is read before the panel opens, so it doesn't hold up saving while you choose.
#[tauri::command(async)]
fn export_budget(window: WebviewWindow, runtime: State<'_, Runtime>, patch: Option<Patch>, recovery: Option<bool>) -> Result<Option<String>, String> {
    let (name, data) = {
        let mut store = runtime.db.store()?;
        store.require_resource_owner()?;
        let budget = store.full_draft(patch)?;
        if recovery == Some(true) {
            (save::dated(&format!("{} recovery draft", budget.name), "json"), store::export_recovery_draft(&budget)?)
        } else {
            (save::dated(&budget.name, "json"), store::export(&budget)?)
        }
    };
    save::file(&window, &name, save::Kind::Json, &data)
}
/// Saves YNAB's Register and Plan CSVs, with the full JSON, in a folder you name and returns its
/// path (`None` when cancelled).
#[tauri::command(async)]
fn export_ynab_csv(window: WebviewWindow, runtime: State<'_, Runtime>, patch: Option<Patch>) -> Result<Option<String>, String> {
    let (name, files) = {
        let mut store = runtime.db.store()?;
        store.require_resource_owner()?;
        let budget = store.full_draft(patch)?;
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
    runtime: State<'_, Runtime>,
    patch: Option<Patch>,
    account_id: Option<String>,
    ids: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let budget = {
        let mut store = runtime.db.store()?;
        store.require_resource_owner()?;
        store.full_draft(patch)?
    };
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
/// Saves the reports as CSV where you choose and returns the path (`None` when cancelled).
#[tauri::command(async)]
fn export_reports(
    window: WebviewWindow,
    runtime: State<'_, Runtime>,
    patch: Option<Patch>,
    filter: reports::Filter,
) -> Result<Option<String>, String> {
    let data = runtime.db.read(patch, |b| reports::csv(b, &reports::calculate(b, &filter)?))?;
    save::file(&window, &save::dated("Reports", "csv"), save::Kind::Csv, data.as_bytes())
}
/// Saves a category's spending by subcategory as CSV (`spending::csv`) where you choose and
/// returns the path (`None` when cancelled).
#[tauri::command(async)]
fn export_subcategories(
    window: WebviewWindow,
    runtime: State<'_, Runtime>,
    patch: Option<Patch>,
    request: serde_json::Value,
) -> Result<Option<String>, String> {
    let data = runtime.db.read(patch, |b| urbudget_core::spending::csv(b, &urbudget_core::spending::Request::read(&request)?))?;
    save::file(&window, &save::dated("Subcategories", "csv"), save::Kind::Csv, data.as_bytes())
}
/// Saves the investments report as CSV where you choose and returns the path (`None` when cancelled).
#[tauri::command(async)]
fn export_investments(
    window: WebviewWindow,
    runtime: State<'_, Runtime>,
    patch: Option<Patch>,
    filter: reports::Filter,
    today: String,
    savings: Option<bool>,
) -> Result<Option<String>, String> {
    if savings == Some(true) {
        let params = serde_json::json!({"today":today,"from":filter.from,"to":filter.to,"accountIds":filter.account_ids});
        let data = runtime.db.read(patch, |b| urbudget_core::savings::csv(b, &params))?;
        return save::file(&window, &save::dated("Savings and Deposits", "csv"), save::Kind::Csv, data.as_bytes());
    }
    let data = runtime.db.read(patch, |b| urbudget_core::investment_stats::csv(b, &urbudget_core::investment_stats::portfolio_on(b, &filter, Some(&today))?))?;
    save::file(&window, &save::dated("Investments", "csv"), save::Kind::Csv, data.as_bytes())
}

/// Shows a file in the system file manager. Only paths inside the app's data folder, and exports
/// saved since it started.
#[tauri::command(async)]
fn reveal_path(runtime: State<'_, Runtime>, saved: State<'_, save::Saved>, path: String) -> Result<(), String> {
    let root = runtime
        .library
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
            assistant::listen(app);
            // The phones' runtime, over the app's data folder: the open budget, the library, the
            // account and sync, the bank connections, the assistant, search and the undo history.
            app.manage(Runtime::new(&directory).map_err(std::io::Error::other)?);
            app.manage(save::Saved::default());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_call,
            export_reports,
            export_subcategories,
            export_investments,
            export_transactions,
            write_export,
            export_budget,
            export_ynab_csv,
            reveal_path,
            secret_store,
            updates::restart_app,
            updates::update_channel,
            updates::update_asks_password,
            updates::microsoft_store_version,
            updates::check_store_update,
            updates::install_store_update,
            updates::download_store_update,
            updates::apply_store_update,
            updates::open_update_store,
            updates::report_usage,
            feedback_open,
            assistant::assistant_print,
            assistant::assistant_spreadsheet,
            assistant::assistant_log_error,
            assistant::assistant_save_import
        ])
        .run(context)
        .expect("Unable to start UrBudget");
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};
    use store::Store;
    use urbudget_core::test_support::{purchase, sample};

    #[test]
    fn returning_money_previews_the_remaining_future_deficit_instead_of_free_cash() {
        let mut b = sample();
        b.assignments[0].amount = 50_000;
        b.assignments.push(domain::Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "food".into(), amount: 60_000 });
        let mut t = purchase(); t.account_id = "cash".into(); t.amount = -45_000; t.splits[0].amount = t.amount;
        b.transactions.push(t);
        let original = b.clone();
        // The engine's preview, as Quick Assign reads it.
        let result = urbudget_core::commands::read(&b, "autoAssignPreview", &serde_json::json!({
            "month": "2026-10", "mode": "resetAvailable", "categories": ["food"], "limitToAvailable": true, "asOfMonth": "2026-10"
        })).unwrap();
        assert_eq!((result["unassignedAfter"].as_i64(), result["futureReadyToAssign"].as_i64()), (Some(0), Some(-5000)));
        assert_eq!(result["futureShortfalls"][0]["amount"], 5000);
        assert_eq!(result["changes"][0]["availableAfter"], 0);
        assert_eq!(b, original, "a preview changes nothing");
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
                assert_eq!(store.snapshot_draft(None).unwrap(), original, "the window's patch is never saved");
                let mut changed = original.clone(); changed.name = "Saved meanwhile".into();
                let token = store.status().unwrap().token;
                store.save(&changed, &token).unwrap();
            }
            resume_tx.send(()).unwrap();
            assert_eq!(reader.join().unwrap().unwrap(), "Window preview");
        });
        assert_eq!(db.snapshot(None).unwrap().name, "Saved meanwhile");
    }

    #[test]
    fn a_new_transaction_is_stamped_when_added_and_edits_keep_the_time() {
        let mut copied = purchase();
        copied.set_created_at("2001-01-01T00:00:00.000Z");
        let before = domain::stamp_now();
        let upsert = workflows::upsert_transaction;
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

    fn invoke(window: &tauri::WebviewWindow<MockRuntime>, command: &str, body: serde_json::Value) -> Result<serde_json::Value, serde_json::Value> {
        get_ipc_response(window, tauri::webview::InvokeRequest {
            cmd: command.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            // The window's own origin: commands answer only the app's pages.
            url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        }).map(|reply| reply.deserialize::<serde_json::Value>().unwrap())
    }

    /// The window's edits, Undo and Redo and the restores go through `engine_call` as the phones'
    /// calls go (runtime.rs): the same methods and history, with the light patches the window asks
    /// for, each reply in the envelope that says what became of the open budget.
    #[test]
    fn the_window_edits_undoes_and_redoes_through_the_phones_dispatcher() {
        use serde_json::json;
        let folder = tempfile::tempdir().unwrap();
        let runtime = Runtime::new(folder.path()).unwrap();
        let mut budget = sample();
        let mut imported = purchase();
        imported.extra.insert("source".into(), json!({"id":"bank-row"}));
        budget.transactions.push(imported);
        let id = runtime.call("create_budget", json!({"budget":budget})).unwrap();
        runtime.call("library_open", json!({"id":id})).unwrap();
        let app = mock_builder()
            .manage(runtime)
            .invoke_handler(tauri::generate_handler![engine_call])
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
        // The envelope (runtime::envelope): the reply under `ok`, or the refusal under `error`.
        let answer = |method: &str, params: serde_json::Value| invoke(&window, "engine_call", json!({"method":method,"params":params})).unwrap();
        let call = |method: &str, params: serde_json::Value| {
            let answer = answer(method, params);
            answer.get("ok").cloned().ok_or_else(|| answer["error"].clone())
        };
        let stacks = |reply: &serde_json::Value| (reply["undoAvailable"].clone(), reply["redoAvailable"].clone());
        let saved = || {
            let runtime = app.state::<Runtime>();
            let row = runtime.db.store().unwrap().saved().unwrap().0.transactions[0].clone();
            (row.memo, row.extra.get("source").cloned())
        };
        let at = |token: &serde_json::Value| json!({"expectedToken":token,"month":"2026-10","asOfMonth":"2026-10","light":true});

        let status = call("native_budget_status", json!({})).unwrap();
        assert_eq!(stacks(&status), (json!(false), json!(false)));
        let steps = json!([{"method":"workflow","params":{"action":{"type":"bulk","ids":["tx"],"operation":"memo","value":"Edited"}}}]);
        let mut edit = at(&status["token"]);
        edit["steps"] = steps;
        let answered = answer("edit_budget", edit.clone());
        assert_eq!((answered["budget"]["changed"].clone(), answered["budget"]["replaced"].clone()), (json!(true), json!(false)));
        let edited = answered["ok"].clone();
        assert_eq!((stacks(&edited), answered["budget"]["token"].clone()), ((json!(true), json!(false)), edited["token"].clone()));
        let row = &edited["patch"]["transactions"]["upsert"][0];
        assert_eq!(row["memo"], "Edited");
        assert!(row.get("source").is_none(), "the window's copy is light");
        assert_eq!(saved(), ("Edited".into(), Some(json!({"id":"bank-row"}))), "the store keeps what the window doesn't see");
        assert!(edited["summary"]["accounts"].is_array());
        // A stale token is refused, with its code apart from the message, and nothing changes.
        let refused = answer("edit_budget", edit);
        assert_eq!((refused["error"]["code"].clone(), refused["budget"]["changed"].clone()), (json!("CONFLICT"), json!(false)));
        assert!(!refused["error"]["message"].as_str().unwrap().starts_with("CONFLICT"));

        let undone = call("undo_budget", at(&edited["token"])).unwrap();
        assert_eq!(stacks(&undone), (json!(false), json!(true)));
        assert_eq!(undone["patch"]["transactions"]["upsert"][0]["memo"], "");
        assert_eq!(saved(), (String::new(), Some(json!({"id":"bank-row"}))));
        assert_eq!(call("redo_budget", at(&edited["token"])).unwrap_err()["code"], "CONFLICT");

        let redone = call("redo_budget", at(&undone["token"])).unwrap();
        assert_eq!(stacks(&redone), (json!(true), json!(false)));
        assert_eq!(saved(), ("Edited".into(), Some(json!({"id":"bank-row"}))));
        let status = call("native_budget_status", json!({})).unwrap();
        assert_eq!((status["token"].clone(), stacks(&status)), (redone["token"].clone(), (json!(true), json!(false))));

        // With no recovery file, restoring it changes nothing.
        let none = call("restore_recovery", at(&redone["token"])).unwrap();
        assert_eq!(none["token"], redone["token"]);
        // A backup restored is one change Undo takes back; the window gets the light budget.
        let mut backup = sample();
        backup.name = "From the backup".into();
        let restored = answer("restore_budget", json!({"budget":backup,"expectedToken":redone["token"],"light":true}));
        assert_eq!(restored["budget"]["replaced"], json!(true), "a restore replaces the budget's content whole");
        let restored = restored["ok"].clone();
        assert_eq!((restored["budget"]["name"].clone(), stacks(&restored)), (json!("From the backup"), (json!(true), json!(false))));
        assert_eq!(call("restore_budget", json!({"budget":backup,"expectedToken":redone["token"],"light":true})).unwrap_err()["code"], "CONFLICT");
        call("undo_budget", at(&restored["token"])).unwrap();
        assert_eq!(saved(), ("Edited".into(), Some(json!({"id":"bank-row"}))), "Undo brings back what the restore replaced");

        // The desktop's load: the light budget, the backup setting it kept before the store did.
        let loaded = call("load_budget", json!({"light":true,"legacyBackupKeep":10})).unwrap();
        assert_eq!(loaded["budget"]["name"], json!(sample().name));
        assert!(loaded["budget"]["transactions"][0].get("source").is_none());
        assert_eq!(call("backup_retention", json!({})).unwrap(), json!(10));
        call("load_budget", json!({"light":true,"legacyBackupKeep":5})).unwrap();
        assert_eq!(call("backup_retention", json!({})).unwrap(), json!(10), "moved once");
        // Back up now: a copy of the database file.
        let path = call("backup_database", json!({"database":true})).unwrap();
        assert!(path.as_str().unwrap().ends_with(".sqlite3"), "{path}");
    }
}
