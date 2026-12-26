//! Host-neutral library and editor commands. UI adapters must not invent lifecycle semantics.
use crate::{cloud::{self, Cloud}, edit_history::{window_reply, Histories}, store::Store, t, Database, Library};
use serde_json::{json, Value};
mod saved_work;

/// One of the library's methods (`library_*`) or the open editors' recovery copies (`editor_*`),
/// by the name the apps send, for every host. A budget it opens or leaves open comes back with
/// what can be undone and redone there. An editor's copy is the open budget's unless the call
/// names another (`budgetId`). `library_purge` deletes a trashed budget for good, folder and all
/// (the desktop's practice budget replaced by Start over, which never leaves the device).
pub async fn dispatch(cloud: &Cloud, db: &Database, library: &Library, histories: &Histories, method: &str, p: &Value) -> Result<Value, String> {
    let text = |key: &str| p.get(key).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| format!("Missing {key}."));
    let budget = || p.get("budgetId").and_then(Value::as_str).map_or_else(|| library.lock().current().to_owned(), str::to_owned);
    let mut reply = match method {
        "library_snapshot" => {
            cloud::v2::close_unreadable(db, library)?;
            let mut view = snapshot(db, library)?;
            cloud::v2::withdrawal::list(cloud, library, &mut view)?;
            prepare_library_view(&mut view, || cloud.token().is_some());
            return Ok(view);
        }
        "library_open" => {
            let mut active = cloud::v2::open(cloud, db, library, &text("id")?).await.map_err(cloud::told::answer)?;
            histories.mark(db, &mut active);
            return Ok(active);
        }
        "library_empty_trash" => empty_trash(db, library)?,
        "library_trash" | "library_restore" | "library_evict" | "library_recover" | "library_purge" => {
            lifecycle(cloud, db, library, method.trim_start_matches("library_"), &text("id")?, p["previousSecret"].as_str()).await?
        }
        "editor_checkpoint" => {
            checkpoint(db, library, &budget(), text("id")?, text("epoch")?, p["target"].clone(), p["baseline"].clone(), p["values"].clone())?;
            return Ok(Value::Null);
        }
        "editor_discard" => {
            let (budget, id, epoch) = (budget(), text("id")?, text("epoch")?);
            if p["onlyIfActive"] == true {
                discard_checkpoint_if_active(db, library, &budget, &id, &epoch)?;
            } else {
                discard_checkpoint(db, library, &budget, &id, &epoch)?;
            }
            return Ok(Value::Null);
        }
        "editor_recovery" => return editor_recovery(db, library, &budget()),
        "editor_resume" => return saved_work::resume(db, library, &text("budgetId")?, &text("id")?, &text("epoch")?, &text("revision")?),
        _ => return Err(format!("Unknown library method: {method}")),
    };
    if let Some(view) = reply.get_mut("library") {
        cloud::v2::withdrawal::list(cloud, library, view)?;
        prepare_library_view(view, || cloud.token().is_some());
    }
    if let Some(active) = reply.get_mut("active") { histories.mark(db, active); }
    Ok(reply)
}

/// Fresh Start (`fresh_start::create`): a new budget in the library from the open one, with its
/// accounts' settled history as opening balances on `as_of` and its pending activity kept. With
/// `expected`, the open budget must still be at that revision. With `local_only` it stays on this
/// device, as a new budget can. Returns the new budget's id.
pub fn fresh_start(cloud: &Cloud, db: &Database, library: &Library, name: &str, as_of: &str, expected: Option<&str>, local_only: bool) -> Result<String, String> {
    let (source_id, source) = {
        let mut store = db.store()?;
        let id = store.id().to_owned();
        store.require_resource_owner()?;
        let source = match expected { Some(token) => store.fresh_start_source(None, token)?, None => store.full_draft(None)? };
        (id, source)
    };
    let next = crate::fresh_start::create(&source, name, as_of)?;
    if !local_only {
        crate::format::check_new_private(&next)?;
    }
    let mut catalog = library.lock();
    let id = if local_only {
        catalog.create_device_only()?
    } else {
        catalog.create_copy(&source_id, cloud.selected_account().as_deref())?
    };
    fill_new(&mut catalog, &id, &next)?;
    Ok(id)
}

pub fn empty_snapshot() -> Value {
    json!({"budget":null,"token":"","savedAt":"","databasePath":"","isNew":true,
        "undoAvailable":false,"redoAvailable":false})
}
pub(crate) fn process_owner() -> String {
    urbudget_core::sync_storage::process_owner()
}

/// Repair only jobs whose OS lease has been released (including process death). A live
/// creator's empty database is never mistaken for an abandoned financial budget.
pub fn repair_local_catalog(catalog: &mut crate::budgets::Budgets) -> Result<(), String> {
    catalog.repair_local_jobs()?;
    for job in catalog.jobs()? {
        if !matches!(job.kind.as_str(), "initialize" | "download") {
            continue;
        }
        let Some(_lease) = catalog.claim_abandoned_local_job(&job.operation_id)? else {
            continue;
        };
        let Some(id) = job.local_budget_id.as_deref() else {
            continue;
        };
        let repaired = (|| -> Result<(), String> {
            let path = catalog.database(id)?;
            let saved = if path.is_file() {
                let mut store = Store::open_budget(&path, id)?;
                let status = store.status()?;
                if !status.saved_at.is_empty() {
                    crate::domain::validate(&store.saved()?.0)?;
                    if job.kind == "initialize" {
                        // Before recovery had its own publication protocol the
                        // budget could precede its drafts. Only the old sealed
                        // handoff wrote drafts first. Preserve ambiguous files
                        // for review, without publishing or erasing them.
                        job.payload["completeOnSave"] == true || job.payload["withdrawn"].is_object()
                    } else {
                        store.sync_binding()?.is_some()
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if saved {
                catalog.mark_available(id)?;
            } else if job.kind == "initialize" {
                catalog.quarantine_binding(
                    id,
                    &json!({"reason":"interrupted_initialization","operationId":job.operation_id}),
                )?;
                catalog.finish_job(
                    &job.operation_id,
                    &json!({"outcome":"preserved","code":"interrupted_initialization"}),
                )?;
            }
            // An interrupted download remains remote-only and is fetched again by the coordinator.
            Ok(())
        })();
        if let Err(error) = repaired {
            catalog.quarantine_binding(id,&json!({"reason":"local_job_repair_failed","operationId":job.operation_id,"error":error}))?;
            catalog.set_entry_status(id, &format!("Local recovery needed: {error}"))?;
            catalog.finish_job(
                &job.operation_id,
                &json!({"outcome":"preserved","code":"local_job_repair_failed"}),
            )?;
        }
    }
    Ok(())
}

/// Opens a budget's store, remembering in the library whether a newer UrBudget made its file.
/// Such a file is never opened for writing: `Store::read_only` is how it's shown. A budget whose
/// cloud copy a newer UrBudget made opens with the library's hold on it (`Budgets::update_hold`),
/// so sync can still read it but nothing writes it; that mark stays (plan 5.4).
pub fn open_store(library: &mut crate::budgets::Budgets, path: &std::path::Path, id: &str) -> Result<Store, String> {
    match Store::open_budget(path, id) {
        Ok(store) => {
            // This build opens the file, so it isn't newer any more. Only the file's mark goes.
            if library.update_required(id)? {
                library.set_newer_file(id, false)?;
            }
            Ok(store.with_backup_preferences(library.data_dir()).with_update_hold(library.update_hold(id)?))
        }
        Err(error) => {
            if crate::format::is_update_required(&error) {
                library.set_newer_file(id, true)?;
            }
            Err(error)
        }
    }
}

/// Saves `budget` as the first revision of `id`, a budget the library has just made, and lists it
/// as ready. One that can't be saved is forgotten. Its store comes back open.
pub fn fill_new(library: &mut crate::budgets::Budgets, id: &str, budget: &urbudget_core::domain::Budget) -> Result<Store, String> {
    let path = library.database(id)?;
    let saved = open_store(library, &path, id).and_then(|mut store| {
        let token = store.status()?.token;
        store.save(budget, &token)?;
        Ok(store)
    });
    match saved {
        Ok(store) => {
            library.mark_available(id)?;
            Ok(store)
        }
        Err(error) => {
            library.forget_new(id)?;
            Err(error)
        }
    }
}

/// The store of the budget the library had open, at launch. One a newer UrBudget made, its file
/// or its cloud copy, is left closed and remembered as needing the update, so the app still
/// starts and the copy here isn't opened for writing. So is one someone shared that whoever is
/// signed in now can't read.
pub fn open_current(library: &mut crate::budgets::Budgets) -> Result<Option<Store>, String> {
    let id = library.current().to_owned();
    if id.is_empty() {
        return Ok(None);
    }
    let path = library.database(&id)?;
    if !path.is_file() || library.cloud_update_required(&id)? {
        library.clear_current()?;
        return Ok(None);
    }
    match open_store(library, &path, &id) {
        Ok(store) if store.require_resource_reader().is_ok() => Ok(Some(store)),
        Ok(_) => {
            library.clear_current()?;
            Ok(None)
        }
        Err(error) if crate::format::is_update_required(&error) => {
            library.clear_current()?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Lock order is library then Store. No guard escapes into an HTTP request.
pub(crate) fn with_store<T>(
    db: &Database,
    library: &Library,
    id: &str,
    f: impl FnOnce(&mut Store) -> Result<T, String>,
) -> Result<T, String> {
    with_catalog_store(db, library, id, |store, _| f(store))
}

// Keep the existing catalog-before-store lock order for cross-file delivery.
// The callback must not acquire either lock again or perform network I/O.
pub(crate) fn with_catalog_store<T>(
    db: &Database,
    library: &Library,
    id: &str,
    f: impl FnOnce(&mut Store, &mut crate::budgets::Budgets) -> Result<T, String>,
) -> Result<T, String> {
    let mut library = library.lock();
    if let Ok(mut store) = db.store() {
        if store.id() == id {
            return f(&mut store, &mut library);
        }
    }
    let path = library.database(id)?;
    if !path.exists() {
        return Err(t!("Download this budget before opening it."));
    }
    let mut store = open_store(&mut library, &path, id)?;
    f(&mut store, &mut library)
}

pub fn checkpoint(
    db: &Database,
    library: &Library,
    budget_id: &str,
    id: String,
    epoch: String,
    target: Value,
    baseline: Value,
    values: Value,
) -> Result<(), String> {
    // This endpoint is for financial editors only. Credential and account forms never call it.
    let raw = serde_json::to_vec(&json!({"values":values,"baseline":baseline,"target":target}))
        .map_err(|e| e.to_string())?;
    if raw.len() > 16 * 1024 * 1024 {
        return Err("This editor draft is too large to checkpoint.".into());
    }
    with_store(db, library, budget_id, |s| {
        s.keep_open_editor(&urbudget_core::sync_storage::EditorCheckpoint {
            editor_id: id,
            epoch,
            process_owner: process_owner(),
            target,
            baseline,
            draft: values,
        })
    })
}
pub fn discard_checkpoint(
    db: &Database,
    library: &Library,
    budget_id: &str,
    id: &str,
    epoch: &str,
) -> Result<(), String> {
    with_store(db, library, budget_id, |s| {
        s.clear_editor_checkpoint(id, epoch)
    })
}
/// Normal editor unmount discards only the active, live editor. Remote trash/switch keeps recovery.
pub fn discard_checkpoint_if_active(db: &Database, library: &Library, budget_id: &str, id: &str, epoch: &str) -> Result<(), String> {
    let catalog = library.lock();
    if catalog.lifecycle(budget_id)?.as_deref() != Some("active") { return Ok(()); }
    if let Ok(store) = db.store() {
        if store.id() == budget_id && store.resource_access()?.is_none_or(|(_, role)| matches!(role.as_str(), "owner" | "editor")) {
            store.clear_editor_checkpoint(id, epoch)?;
        }
    }
    Ok(())
}
pub fn editor_recovery(db: &Database, library: &Library, budget_id: &str) -> Result<Value, String> {
    if budget_id.is_empty() {
        return Ok(json!([]));
    }
    let mut result = with_catalog_store(db, library, budget_id, |store, catalog| {
        store.require_resource_reader()?;
        let private = saved_work::private_copy(catalog, budget_id)?;
        let mut entries = Vec::new();
        for checkpoint in store.editor_checkpoints()? {
            let mut row = serde_json::to_value(&checkpoint).map_err(|e| e.to_string())?;
            row["review"] = saved_work::review(store, private, &checkpoint)?;
            entries.push(row);
        }
        Ok(Value::Array(entries))
    })?;
    for entry in result.as_array_mut().ok_or("Invalid checkpoint list.")? {
        entry["budgetId"] = json!(budget_id);
    }
    Ok(result)
}

pub fn open_local(db: &Database, library: &Library, id: &str) -> Result<Value, String> {
    let mut library = library.lock();
    let path = library.database(id)?;
    if !path.exists() {
        return Err(t!("Download this budget before opening it."));
    }
    // A newer UrBudget's cloud copy: the copy here isn't opened for editing (plan 5.4).
    if library.cloud_update_required(id)? {
        return Err(crate::format::newer_cloud_copy());
    }
    let mut store = open_store(&mut library, &path, id)?;
    let reply = window_reply(&mut store, None)?;
    library.set_current(id)?;
    db.replace(Some(store));
    // What can be undone is the host's to say (`dispatch`).
    Ok(reply)
}

/// Leaves out the budgets someone shared with an account that isn't signed in here. One that only
/// needs the sync key stays, and says so.
fn prepare_library_view(view: &mut Value, signed_in: impl FnOnce() -> bool) {
    let mut has_work = false;
    if let Some(rows) = view["entries"].as_array_mut() {
        rows.retain(|e| e["closed"] != "signIn");
        for row in rows {
            let group = if row["lifecycle"] == "recovery" {
                has_work = true;
                "attention"
            } else if row["lifecycle"] == "trashed" {
                "trash"
            } else if matches!(row["access"]["role"].as_str(), Some("editor" | "viewer")) {
                "guest"
            } else {
                "mine"
            };
            row["group"] = json!(group);
            row["groupTitle"] = json!(match group {
                "attention" => t!("Saved work"),
                "guest" => t!("Shared with me"),
                "trash" => t!("Trash"),
                _ => t!("My budgets"),
            });
            if row["access"]["role"] == "owner" {
                row["access"]["roleLabel"] = json!(t!("Shared by you"));
            }
        }
    }
    view["hasSavedWork"] = json!(has_work);
    // Handing off or leaving the last budget can empty the catalog. A signed-in
    // person still needs the library, including Join, New budget and Sign out.
    if has_work || (view["firstRun"] == true && signed_in()) { view["firstRun"] = json!(false); }
    if !view["entries"].as_array().is_some_and(|rows| rows.iter().any(|e| e["id"] == view["activeId"])) {
        view["activeId"] = Value::Null;
    }
}

pub fn snapshot(db: &Database, library: &Library) -> Result<Value, String> {
    let library = library.lock();
    let active = db.store().ok().map(|s| s.id().to_owned());
    let copies = library.recovered_destinations()?;
    let mut entries = serde_json::to_value(library.try_list_all()?).map_err(|e| e.to_string())?;
    if let Some(rows) = entries.as_array_mut() {
        for row in rows {
            if let Some(number) = row["id"].as_str().and_then(|id| copies.get(id)) {
                row["recoveryCopy"] = json!(true);
                row["copyLabel"] = json!(t!("Recovered copy {number}", number = *number));
            }
        }
    }
    Ok(json!({"version":library.version()?,"firstRun":library.first_run()?,"activeId":active,"entries":entries}))
}
fn active_snapshot(db: &Database) -> Result<Value, String> {
    if !db.is_open() {
        return Ok(Value::Null);
    }
    window_reply(&mut *db.store()?, None)
}

pub async fn lifecycle(
    cloud: &crate::cloud::Cloud,
    db: &Database,
    library: &Library,
    kind: &str,
    id: &str,
    previous_secret: Option<&str>,
) -> Result<Value, String> {
    if let Some(withdrawn) = id.strip_prefix("withdrawn-") {
        let recovered = cloud::v2::withdrawal::act(cloud, library, withdrawn, kind, previous_secret)?;
        return Ok(json!({"library":snapshot(db,library)?,"active":active_snapshot(db)?,"recoveredId":recovered}));
    }
    let entry = library
        .lock()
        .sync_entry(id)?
        .ok_or_else(|| t!("That budget no longer exists."))?;
    if let Some(closed) = entry.closed {
        let closing = closed == urbudget_core::gate::Answer::Unlock && matches!(kind, "trash" | "purge")
            && entry.access.as_ref().is_some_and(|a| a.can_manage);
        if !closing { return Err(format!("ACCESS_CHANGED: {}", t!("Unlock sync on this device first."))); }
    }
    if kind != "evict" && !(kind == "recover" && entry.lifecycle == "recovery")
        && entry.access.as_ref().is_some_and(|access| !access.can_manage) {
        return Err(format!("OWNER_REQUIRED: {}", t!("Only the owner can manage this shared budget.")));
    }
    let mut recovered = None;
    match kind {
        "trash" => {
            // Logical deletion is durable before editor invalidation or file cleanup.
            library.lock().remove(id)?;
            if !entry.missing {
                with_store(db, library, id, |s| s.set_sync_blocked(true))?;
            }
            db.close_if_open(&mut library.lock(), id)?;
        }
        "restore" => {
            if let Some(account) = entry.account_id.as_deref() {
                if cloud.selected_account().as_deref() != Some(account) {
                    return Err(t!("Sign in to the account that owns this budget."));
                }
                library.lock().queue_restore(id, account)?;
            } else {
                if !entry.missing {
                    with_store(db, library, id, |s| {
                        s.require_resource_owner()?;
                        s.set_sync_blocked(false)
                    })?;
                }
                library.lock().restore_local(id)?;
            }
        }
        "evict" => {
            let mut catalog = library.lock();
            db.close_matching(&mut catalog, |s| {
                if s.id() != id { return Ok(false) }
                if s.sync_dirty()? || s.read_recovery()?.is_some() || !s.editor_checkpoints()?.is_empty() {
                    return Err(t!("Sync this budget and finish what you're editing in it before removing its download."));
                }
                Ok(true)
            })?;
            catalog.evict(id)?;
        }
        "recover" => {
            let selected = cloud.selected_account();
            recovered = Some(with_catalog_store(db, library, id, |store, catalog| {
                catalog.recover_saved(store, selected.as_deref(), || cloud.selected_account() == selected)
            })?);
        }
        "purge" => {
            // For good: the budget's folder goes with its database, backups and chats.
            let mut catalog = library.lock();
            db.close_if_open(&mut catalog, id)?;
            catalog.purge_local(id)?;
        }
        _ => return Err("Unknown budget lifecycle action.".into()),
    }
    Ok(
        json!({"library":snapshot(db,library)?,"active":active_snapshot(db)?,"recoveredId":recovered}),
    )
}

/// Empties Trash of the budgets that live only on this device, each deleted for good
/// ([lifecycle] "purge"). Budgets in an account stay: they are deleted from the account.
pub fn empty_trash(db: &Database, library: &Library) -> Result<Value, String> {
    let trashed: Vec<String> = library
        .lock()
        .sync_entries()?
        .into_iter()
        .filter(|e| e.lifecycle == "trashed" && e.account_id.is_none())
        .map(|e| e.id)
        .collect();
    let mut deleted = 0;
    let mut failed = Vec::new();
    for id in &trashed {
        let mut catalog = library.lock();
        match db.close_if_open(&mut catalog, id).and_then(|_| catalog.purge_local(id)) {
            Ok(()) => deleted += 1,
            Err(error) => failed.push(json!({"id":id,"error":error})),
        }
    }
    Ok(json!({"library":snapshot(db,library)?,"active":active_snapshot(db)?,"deleted":deleted,"failed":failed}))
}

#[cfg(test)]
mod responsiveness_tests {
    use super::*;

    #[test]
    fn an_empty_library_only_welcomes_a_new_signed_out_user() {
        for (signed_in, first_run, expected) in [(true, true, false), (false, true, true), (false, false, false)] {
            let mut view = json!({"firstRun": first_run, "entries": [], "activeId": "former"});
            prepare_library_view(&mut view, || signed_in);
            assert_eq!(view["firstRun"], expected);
            assert!(view["activeId"].is_null());
            assert_eq!(view["hasSavedWork"], false);
        }
        let mut view = json!({"firstRun": true, "entries": [{"lifecycle":"recovery"}]});
        prepare_library_view(&mut view, || false);
        assert_eq!(view["firstRun"], false);
        assert_eq!(view["hasSavedWork"], true);
    }

    #[test]
    fn upgrade_preserves_unverified_old_initializations_without_reclassifying_published_budgets() {
        let folder = tempfile::tempdir().unwrap();
        let mut catalog = crate::budgets::Budgets::load(folder.path()).unwrap();
        let mut ids = Vec::new();
        for _ in 0..3 {
            let id = catalog.create_owned(Some("owner")).unwrap();
            let mut store = Store::open_budget(&catalog.database(&id).unwrap(), &id).unwrap();
            let token = store.status().unwrap().token;
            store.save(&urbudget_core::test_support::sample(), &token).unwrap();
            ids.push(id);
        }
        catalog.mark_available(&ids[0]).unwrap();
        let db = rusqlite::Connection::open(folder.path().join("library.sqlite3")).unwrap();
        db.execute("UPDATE lifecycle_jobs SET data=json_remove(data,'$.payload.completeOnSave')
                   WHERE local_budget_id=?1", [&ids[1]]).unwrap();
        drop(db);
        drop(catalog);
        for _ in 0..2 {
            let mut catalog = crate::budgets::Budgets::load(folder.path()).unwrap();
            repair_local_catalog(&mut catalog).unwrap();
            for (i,id) in ids.iter().enumerate() {
                let row = catalog.sync_entry(id).unwrap().unwrap();
                if i == 1 {
                    assert_eq!(row.lifecycle, "recovery");
                    assert!(row.account_id.is_none() && row.remote_id.is_none());
                    let mut store = Store::open_budget(&catalog.database(id).unwrap(), id).unwrap();
                    assert_eq!(store.saved().unwrap().0.name, urbudget_core::test_support::sample().name);
                } else {
                    assert_eq!(row.lifecycle, "active");
                    assert_eq!(row.account_id.as_deref(), Some("owner"));
                }
            }
        }
    }
    #[test]
    fn library_and_sync_views_keep_import_originals_only_in_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        let mut budget = urbudget_core::test_support::sample();
        let mut row = urbudget_core::test_support::purchase();
        row.extra.insert("source".into(), json!({"original":"receipt"}));
        budget.transactions.push(row);
        let id = runtime.call("create_budget", json!({"budget":budget})).unwrap();
        let opened = runtime.call("library_open", json!({"id":id})).unwrap();
        let light = runtime.call("load_budget", json!({"light":true,"sinceToken":"unknown"})).unwrap();
        assert_eq!(opened["budget"], light["budget"]);
        assert_eq!(active_snapshot(&runtime.db).unwrap()["budget"], light["budget"]);
        let row = &opened["budget"]["transactions"][0];
        assert!(row.get("source").is_none());
        assert_eq!(row["hasImportSource"], true);
        let full = runtime.call("load_budget", json!({})).unwrap();
        assert_eq!(full["budget"]["transactions"][0]["source"]["original"], "receipt");
    }

    #[test]
    fn cached_open_and_local_lifecycle_do_not_wait_for_a_network_operation() {
        let folder=tempfile::tempdir().unwrap();let runtime=crate::runtime::Runtime::new(folder.path()).unwrap();
        crate::block_on(async {
            let id=runtime.dispatch("create_budget",json!({"budget":urbudget_core::test_support::sample()})).await.unwrap();
            let _network=runtime.cloud.sync.operation().await.unwrap();
            tokio::time::timeout(std::time::Duration::from_millis(500),runtime.dispatch("library_open",json!({"id":id}))).await.expect("cached open waited for network lock").unwrap();
            tokio::time::timeout(std::time::Duration::from_millis(500),runtime.dispatch("library_trash",json!({"id":id}))).await.expect("local trash waited for network lock").unwrap();
        });
    }

    /// A budget a newer UrBudget saved: the app still starts, the library remembers it needs the
    /// update and nothing writes it; once this build can open it again, the mark goes.
    #[test]
    fn a_budget_from_a_newer_app_is_remembered_and_never_opened_for_writing() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        call_create(&runtime);
        let (id, path) = {
            let library = runtime.library.lock();
            let id = library.current().to_owned();
            (id.clone(), library.database(&id).unwrap())
        };
        drop(runtime);
        let newer = rusqlite::Connection::open(&path).unwrap();
        newer.pragma_update(None, "user_version", crate::format::MAX_STORAGE_PROTOCOL + 1).unwrap();
        let shape = |c: &rusqlite::Connection| -> Vec<String> {
            let mut q = c.prepare("SELECT COALESCE(sql,name) FROM sqlite_master ORDER BY name").unwrap();
            q.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
        };
        let before = shape(&newer);

        let runtime = crate::runtime::Runtime::new(folder.path()).expect("the app starts");
        assert!(runtime.db.store().is_err(), "nothing is open for writing");
        {
            let library = runtime.library.lock();
            let listing = library.list().into_iter().find(|b| b.id == id).unwrap();
            assert!(listing.update_required);
            assert!(library.update_required(&id).unwrap());
        }
        let refused = runtime.call("library_open", json!({"id": id})).unwrap_err();
        assert!(crate::format::is_update_required(&refused), "{refused}");
        assert_eq!((newer.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)).unwrap(), shape(&newer)), (crate::format::MAX_STORAGE_PROTOCOL + 1, before));
        let access = Store::read_only(&path, &id, true).unwrap();
        assert!(access.update_required && access.budget.is_some());

        // Back at a version this build writes (as after a restore): opened, and the mark goes.
        newer.pragma_update(None, "user_version", 3).unwrap();
        runtime.call("library_open", json!({"id": id})).unwrap();
        assert!(!runtime.library.lock().update_required(&id).unwrap());
    }
    /// Plan 5.4 (review A2-F1): a budget whose cloud copy a newer UrBudget made. Its file here
    /// opens fine, but the library's mark outlives every open and restart: the editor never
    /// opens it, sync can read it, nothing writes it, and its row says it needs the update. Only
    /// sync reading the cloud's copy again (`cloud::v2::decrypt_entry`) lets it go.
    #[test]
    fn a_budget_whose_cloud_copy_is_newer_stays_unwritable_until_sync_reads_it() {
        let folder = tempfile::tempdir().unwrap();
        let runtime = crate::runtime::Runtime::new(folder.path()).unwrap();
        let id = runtime.call("create_budget", json!({"budget": urbudget_core::test_support::sample()})).unwrap();
        let id = id.as_str().unwrap().to_owned();
        runtime.call("library_open", json!({"id": id})).unwrap();
        let path = runtime.library.lock().database(&id).unwrap();
        runtime.library.lock().set_update_required(&id, true).unwrap();
        let listed = |runtime: &crate::runtime::Runtime| runtime.library.lock().list().into_iter().find(|b| b.id == id).unwrap();
        assert!(listed(&runtime).update_required);
        // In this session the open budget is read, not written; upkeep posts nothing.
        let loaded = runtime.call("load_budget", json!({})).unwrap();
        let steps = json!({"expectedToken": loaded["token"], "month": "2026-10", "steps": [{"patch": {"name": "Stale"}}]});
        assert!(crate::format::is_update_required(&runtime.call("edit_budget", steps).unwrap_err()));
        let due = json!({"expectedToken": loaded["token"], "steps": [{"method": "applySchedules", "params": {"through": "2026-10-21"}}]});
        assert!(crate::format::is_update_required(&runtime.call("edit_budget", due).unwrap_err()));
        assert_eq!(runtime.call("native_budget_status", json!({})).unwrap()["token"], loaded["token"]);
        let revision = |path: &std::path::Path| Store::existing_status(path, "").unwrap().revision;
        let saved = revision(&path);
        drop(runtime);

        // Restarted: the app starts with nothing open, and the row still says so.
        let runtime = crate::runtime::Runtime::new(folder.path()).expect("the app starts");
        assert!(runtime.db.store().is_err(), "the stale copy isn't open for writing");
        assert!(runtime.library.lock().current().is_empty());
        assert!(runtime.library.lock().cloud_update_required(&id).unwrap());
        assert!(listed(&runtime).update_required);
        let refused = runtime.call("library_open", json!({"id": id})).unwrap_err();
        assert!(crate::format::is_update_required(&refused), "{refused}");
        // Sync still reads the copy here, which can't be written either.
        let held = with_store(&runtime.db, &runtime.library, &id, |s| {
            let (budget, status) = s.saved()?;
            Ok((s.update_held()?, s.save(&budget, &status.token).unwrap_err()))
        })
        .unwrap();
        assert!(held.0 && crate::format::is_update_required(&held.1), "{held:?}");
        assert!(runtime.library.lock().cloud_update_required(&id).unwrap(), "opening it for sync kept the mark");
        assert_eq!(revision(&path), saved, "nothing was written");

        // Sync reads the cloud's copy: the budget opens and saves again.
        runtime.library.lock().set_update_required(&id, false).unwrap();
        assert!(!listed(&runtime).update_required);
        let opened = runtime.call("library_open", json!({"id": id})).unwrap();
        let steps = json!({"expectedToken": opened["token"], "steps": [{"patch": {"name": "Edited after the update"}}]});
        assert_eq!(runtime.call("edit_budget", steps).unwrap()["undoAvailable"], true);
    }
    fn call_create(runtime: &crate::runtime::Runtime) {
        let budget = urbudget_core::test_support::sample();
        runtime.call("save_budget", json!({"budget": budget, "expectedToken": ""})).unwrap();
    }
}
