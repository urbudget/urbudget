//! Search (Request 57): the same sessions as the phones' (urbudget-services/src/search.rs).
//!
//! `search_open` and `search_refresh` go through the window's bridge queue with its `patch`, so
//! the copy they index is the window's draft (`snapshot_draft`); the store lock ends before
//! indexing starts. `search_query` and the rest are invoked directly: a query never waits behind
//! an edit or a save, and never touches the store.
use crate::{Database, Library};
use tauri::State;
use urbudget_core::domain::Budget;
use urbudget_core::patch::Patch;
use urbudget_core::search::contract::{errors, ClientSources, SearchContext, SearchDestination, SearchPage, SearchRequest, CONTRACT_VERSION};
use urbudget_services::search::{copy_for, Opened, Resolved, Sessions};

#[tauri::command(async)]
pub fn search_open(db: State<'_, Database>, library: State<'_, Library>, sessions: State<'_, Sessions>, contract: u32,
    context: SearchContext, sources: Option<ClientSources>, patch: Option<Patch>, budget: Option<Budget>) -> Result<Opened, String> {
    if contract != CONTRACT_VERSION {
        return Err(format!("{} This version of search expects contract {CONTRACT_VERSION}.", errors::VERSION));
    }
    let copy = copy_for(&db, &library, &context, budget, |s| s.snapshot_draft(patch))?;
    sessions.open(&context, sources.unwrap_or_default(), copy)
}

#[tauri::command(async)]
pub fn search_query(sessions: State<'_, Sessions>, context: SearchContext, request: SearchRequest) -> Result<SearchPage, String> {
    sessions.query(&context, &request)
}

#[tauri::command(async)]
pub fn search_refresh(db: State<'_, Database>, library: State<'_, Library>, sessions: State<'_, Sessions>, session: String,
    context: SearchContext, patch: Option<Patch>, budget: Option<Budget>) -> Result<Opened, String> {
    // The window's patch is relative to the draft, not to the index: the index takes what
    // differs from the new copy.
    sessions.refresh(&session, &context, None, None, || copy_for(&db, &library, &context, budget, |s| s.snapshot_draft(patch)))
}

#[tauri::command(async)]
pub fn search_sources(sessions: State<'_, Sessions>, session: String, sources: ClientSources) -> Result<(), String> {
    sessions.set_sources(&session, sources)
}

#[tauri::command(async)]
pub fn search_resolve(sessions: State<'_, Sessions>, session: String, context: SearchContext, destination: SearchDestination) -> Result<Resolved, String> {
    sessions.resolve(&session, &context, destination)
}

#[tauri::command]
pub fn search_close(sessions: State<'_, Sessions>, session: String) {
    sessions.close(&session)
}

#[tauri::command]
pub fn search_registry() -> urbudget_core::search::registry::Export {
    urbudget_services::search::registry_export()
}
