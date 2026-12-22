//! The assistant's desktop commands. Its methods (assistant/dispatch.rs) go through `engine_call`
//! as the phones send them, with the window's budget as `patch` among their parameters (bridge.ts
//! `engineAsk`). These are the desktop's own: saving where the person chooses, printing and the
//! error log.
pub use urbudget_services::assistant::{Assistant, attachments, history, llm, mcp, prompt, proposals, tools, workbook, new_id, now, money, parse_money, open_browser};
use urbudget_services::assistant as shared;
use crate::{patch::Patch, save, Runtime};
use tauri::{Emitter, State, WebviewWindow};

#[tauri::command(async)]
pub(crate) fn assistant_log_error(runtime: State<'_, Runtime>, message: String) -> Result<(), String> {
    shared::assistant_log_error(&runtime.assistant, message)
}

/// Saves the converted rows where you choose; `None` when cancelled.
#[tauri::command(async)]
pub(crate) fn assistant_save_import(window: WebviewWindow, runtime: State<'_, Runtime>, thread_id: String, proposal_id: String) -> Result<Option<String>, String> {
    let (name, csv) = shared::import_file(&runtime.db, &runtime.assistant, &thread_id, &proposal_id)?;
    save::file(&window, &name, save::Kind::Csv, csv.as_bytes())
}

/// With `open`, opens the card's spreadsheet (a copy in the budget's folder); otherwise saves it
/// where you choose, `None` when cancelled.
#[tauri::command(async)]
pub(crate) fn assistant_spreadsheet(
    window: WebviewWindow,
    runtime: State<'_, Runtime>,
    patch: Option<Patch>,
    thread_id: String,
    proposal_id: String,
    open: bool,
) -> Result<Option<String>, String> {
    let (db, assistant) = (&runtime.db, &runtime.assistant);
    if open {
        return shared::assistant_spreadsheet(db, assistant, patch, thread_id, proposal_id, true).map(Some);
    }
    let (title, bytes) = shared::spreadsheet_file(db, assistant, patch, &thread_id, &proposal_id)?;
    let Some(path) = save::file(&window, &workbook::file_name(&title), save::Kind::Workbook, &bytes)? else {
        return Ok(None);
    };
    shared::spreadsheet_saved(db, assistant, &thread_id, &proposal_id, &path)?;
    Ok(Some(path))
}

#[tauri::command(async)]
pub(crate) fn assistant_print(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| format!("Couldn't open the print dialog: {e}"))
}

/// The services' events (an assistant job's progress, sync) go to the window.
pub fn listen(app: &tauri::App) {
    let handle = app.handle().clone();
    urbudget_services::host::set_listener(move |event, payload| {
        let _ = handle.emit(event, payload);
    });
}
