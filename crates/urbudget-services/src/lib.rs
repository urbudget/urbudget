//! Application behavior shared by desktop's Tauri adapter and native Android's JNI adapter.
//! UI frameworks belong in those adapters; accounting, persistence and remote protocols live here.
pub use urbudget_core::{commands, domain, format, edit_review, reconciled, engine, ledger, targets, schedules, workflows, reports, loans, patch, store, bank_import, bank_statement, ynab, ynab_files, fresh_start, import_sync, budgets, flex, investments, positions_file};
/// The language of the messages people see (`i18n::set_language("ar" | "en")`), shared with the core.
pub use urbudget_core::{i18n, t};
pub mod cloud;
pub mod vault;
pub mod host;
pub mod runtime;
pub mod engine_calls;
pub mod edit_history;
pub mod library_api;
pub mod billing;
pub mod assistant;
pub mod simplefin;
pub mod ibkr;
pub mod ynab_capture;
pub mod credentials;
pub mod usage;
mod reporting;
pub mod search;
#[cfg(target_os = "android")]
pub mod keystore;

use domain::Budget;
use patch::Patch;
use store::Store;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The open budget. SQL commits, draft tokens and sync bases use the same Store on every host.
pub struct Database(pub Mutex<Option<Store>>);
/// A checked open-store guard. An empty library never opens a placeholder financial database.
pub struct StoreGuard<'a>(MutexGuard<'a, Option<Store>>);
impl std::ops::Deref for StoreGuard<'_> {
    type Target = Store;
    fn deref(&self) -> &Store { self.0.as_ref().expect("checked open budget") }
}
impl std::ops::DerefMut for StoreGuard<'_> {
    fn deref_mut(&mut self) -> &mut Store { self.0.as_mut().expect("checked open budget") }
}
/// Lock the library before the database when a command needs both.
pub struct Library(pub Mutex<budgets::Budgets>);
impl Library {
    pub fn lock(&self) -> MutexGuard<'_, budgets::Budgets> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
impl Database {
    pub fn new(store: Option<Store>) -> Self { Self(Mutex::new(store)) }
    pub fn is_open(&self) -> bool { self.0.lock().unwrap_or_else(|e| e.into_inner()).is_some() }
    pub fn replace(&self, store: Option<Store>) { *self.0.lock().unwrap_or_else(|e| e.into_inner()) = store; }
    /// Pair the persistent selection and the open store under the same lock
    /// order as open_local. An independent sync can finish after a switch.
    pub(crate) fn close_matching(
        &self,
        catalog: &mut budgets::Budgets,
        should_close: impl FnOnce(&mut Store) -> Result<bool, String>,
    ) -> Result<bool, String> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(store) = slot.as_mut() else { return Ok(false) };
        if !should_close(store)? { return Ok(false) }
        if catalog.current() == store.id() {
            catalog.clear_current()?;
        }
        *slot = None;
        Ok(true)
    }
    pub(crate) fn close_if_open(&self, catalog: &mut budgets::Budgets, id: &str) -> Result<bool, String> {
        self.close_matching(catalog, |store| Ok(store.id() == id))
    }
    pub fn store(&self) -> Result<StoreGuard<'_>, String> {
        let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() { return Err("Open or create a budget first.".into()); }
        Ok(StoreGuard(guard))
    }
    /// `store` without waiting: `None` while another call holds the store, else what `store` gives.
    pub fn try_store(&self) -> Option<Result<StoreGuard<'_>, String>> {
        let guard = match self.0.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        if guard.is_none() { return Some(Err("Open or create a budget first.".into())); }
        Some(Ok(StoreGuard(guard)))
    }
    pub fn read<T>(&self, patch: Option<Patch>, f: impl FnOnce(&Budget) -> Result<T, String>) -> Result<T, String> {
        f(&self.snapshot(patch)?)
    }
    pub fn snapshot(&self, patch: Option<Patch>) -> Result<Budget, String> {
        self.store()?.snapshot_draft(patch)
    }
    pub fn change(&self, patch: Option<Patch>, f: impl FnOnce(Budget) -> Result<Budget, String>) -> Result<Patch, String> {
        self.store()?.change_draft(patch, f)
    }
}

/// A request's `patch`: the desktop window's copy relative to the saved budget, which a read or an
/// import works on. The phones keep no copy of their own and send none.
pub(crate) fn window_patch(p: &serde_json::Value) -> Result<Option<Patch>, String> {
    p.get("patch").filter(|v| !v.is_null())
        .map(|v| serde_json::from_value(v.clone()).map_err(|e| format!("Invalid patch: {e}"))).transpose()
}

/// One Tokio runtime keeps background assistant jobs alive after the JNI call returns.
pub fn executor() -> &'static tokio::runtime::Runtime {
    static EXECUTOR: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    EXECUTOR.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("service runtime"))
}
pub fn block_on<F: std::future::Future>(future: F) -> F::Output { executor().block_on(future) }
