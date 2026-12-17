//! Review area 2 (storage, sync, recovery): tests that demonstrate defects found in review.
//! Each test states the plan rule it checks. They fail until the defect is fixed.
use serde_json::{json, Value};
use urbudget_services::runtime::Runtime;

fn call(runtime: &Runtime, method: &str, params: Value) -> Result<Value, String> {
    urbudget_services::block_on(runtime.dispatch(method, params))
}

/// A budget with a local file this build can open, marked the way `cloud::v2::run` marks it when
/// `process_budget`'s `decrypt` refuses the cloud copy as `UPDATE_REQUIRED` (a newer UrBudget
/// synced it). Returns the runtime and the budget's id.
fn marked_by_newer_cloud_copy(folder: &std::path::Path) -> (Runtime, String) {
    let runtime = Runtime::new(folder).unwrap();
    let budget = urbudget_core::test_support::sample();
    let id = call(&runtime, "create_budget", json!({ "budget": budget })).unwrap();
    call(&runtime, "library_open", json!({ "id": id })).unwrap();
    let id = id.as_str().unwrap().to_owned();
    runtime.library.lock().set_update_required(&id, true).unwrap();
    (runtime, id)
}

/// A2-F1, plan 5.4 "Synced budget": "Remember the update requirement per budget in the library
/// across restarts so a stale local copy cannot become writable." At launch `open_current` opens
/// the stale local file, and `open_store` clears the mark because the file itself is readable.
#[test]
fn a2_f1_a_newer_cloud_copy_mark_survives_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let (runtime, id) = marked_by_newer_cloud_copy(folder.path());
    drop(runtime);

    let runtime = Runtime::new(folder.path()).unwrap();
    let remembered = runtime.library.lock().update_required(&id).unwrap();
    let writable = runtime.db.store().is_ok();
    assert!(
        remembered && !writable,
        "after a restart the library forgot the newer cloud copy (remembered: {remembered}) and \
         the stale local copy is open for writing (writable: {writable})"
    );
}

/// A2-F1, plan 5.4 "All writes": "Enforce access per budget in the shared service and store
/// before mutation and recheck at commit". The budget open when a sync pass finds the newer cloud
/// copy stays writable: nothing checks the library's mark.
#[test]
fn a2_f1_a_budget_marked_as_needing_the_update_refuses_writes() {
    let folder = tempfile::tempdir().unwrap();
    let (runtime, _id) = marked_by_newer_cloud_copy(folder.path());
    let loaded = call(&runtime, "load_budget", json!({})).unwrap();
    let mut budget = loaded["budget"].clone();
    budget["name"] = json!("Edited on a stale copy");
    let saved = call(&runtime, "save_budget", json!({ "budget": budget, "expectedToken": loaded["token"] }));
    assert!(
        saved.as_ref().is_err_and(|e| urbudget_core::format::is_update_required(e)),
        "a save of a budget the library marked as needing a newer UrBudget was accepted: {saved:?}"
    );
}
