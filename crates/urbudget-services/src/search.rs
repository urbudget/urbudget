//! Search sessions (Request 57; plan section 5, "Snapshot and query lifecycle").
//!
//! 1. **Prepare once.** `open` takes the copy the host read under its store lock (desktop:
//!    `Store::snapshot_draft(patch)` through the bridge queue; phones: `Store::working_copy`
//!    on the runtime's private read path). The lock is already released: indexing runs on its
//!    own thread and is published only if the session still wants that budget identity.
//! 2. **Read independently.** `query` reads the prepared index and never touches the store or
//!    copies the ledger. A newer request in the session supersedes an older one: the older stops
//!    at its next check and comes back `superseded`, and an older number arriving late is refused.
//! 3. **Refresh selectively.** `refresh` applies the changed records to the index when they are
//!    relative to the prepared token, and rebuilds once from a new copy otherwise.
//! 4. **Language.** A new language bumps the session's language epoch: replies from before are
//!    refused even after switching back.
//!
//! Nothing here writes, upgrades or logs: queries and arguments stay out of errors and logs.
/// The wire types, for the hosts and their tests.
pub use urbudget_core::search::contract;
use urbudget_core::domain::Budget;
use urbudget_core::patch::Patch;
use urbudget_core::search::answers::Caches;
use urbudget_core::search::contract::*;
use urbudget_core::search::index::BudgetIndex;
use urbudget_core::search::run::{self, Binding, BudgetSource, Sources};
use urbudget_core::search::{learn, registry};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub session: String,
    pub context_key: String,
    pub language_epoch: u32,
    pub budget: SourceState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcesSet {
    /// The context key of the session's last open or refresh, as `Opened` gave it.
    pub context_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub valid: bool,
    pub destination: SearchDestination,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The budget a session wants, and what it has.
#[derive(Default)]
struct Prepared {
    /// The identity the session was opened or refreshed for.
    wanted: Option<BudgetIdentity>,
    /// Whether that budget has no private rows to show (no budget, update required).
    closed: bool,
    index: Option<Arc<BudgetIndex>>,
    caches: Arc<Caches>,
    /// Bumped by every prepare and refresh: a build for an older one is dropped.
    generation: u64,
    failed: bool,
    // At most one active build and one replacement per session.
    building: bool,
    pending: Option<(u64, Box<dyn FnOnce() -> Option<BudgetIndex> + Send>)>,
}

struct Session {
    id: String,
    scene: String,
    prepared: Mutex<Prepared>,
    ready: Condvar,
    sources: Mutex<ClientSources>,
    latest: AtomicU64,
    language: Mutex<(String, u32)>,
    /// The context key of the last open or refresh (`search_sources` returns it).
    context_key: Mutex<String>,
}

impl Session {
    fn lock(&self) -> std::sync::MutexGuard<'_, Prepared> {
        self.prepared.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn retire(&self) {
        self.latest.store(u64::MAX, Ordering::SeqCst);
        let mut p = self.lock();
        p.generation += 1;
        p.closed = true;
        p.pending = None;
        p.index = None;
        p.caches = Arc::new(Caches::default());
        self.ready.notify_all();
    }
    fn state(p: &Prepared) -> SourceState {
        if p.closed {
            SourceState::Unavailable
        } else if p.index.as_ref().is_some_and(|i| Some(&i.identity) == p.wanted.as_ref()) {
            SourceState::Complete
        } else if p.failed {
            SourceState::Unavailable
        } else {
            SourceState::Loading
        }
    }
    /// The language epoch for `language`: a change starts a new one.
    fn epoch(&self, language: &str) -> u32 {
        let mut l = self.language.lock().unwrap_or_else(|e| e.into_inner());
        if l.0 != language {
            l.0 = language.to_owned();
            l.1 += 1;
        }
        l.1
    }
}

/// Refuses a client attention summary that fails `ClientAttentionState::validate`.
fn checked(sources: &ClientSources) -> Result<(), String> {
    sources.attention.as_ref().map_or(Ok(()), |a| a.validate())
}

/// Every open search session, one per scene or window.
#[derive(Default)]
pub struct Sessions {
    shared: Mutex<Option<String>>,
    pub register: Arc<urbudget_core::search::register::RegisterReads>,
    list: Mutex<HashMap<String, Arc<Session>>>,
    counter: AtomicU64,
}

fn no_session() -> String {
    format!("{} Open search again.", errors::NO_SESSION)
}

impl Sessions {
    // These indexes outlive the store lock. Once a shared file has supplied
    // data, every cached read must still have access to that same file.
    pub(crate) fn checked(&self, db: &crate::Database, preparing: bool) -> Result<(), String> {
        let previous = self.shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if !preparing && previous.is_none() { return Ok(()); }
        let current = {
            let store = db.store();
            match store {
                Ok(s) if s.is_shared()? && s.require_resource_reader().is_ok() => Some(s.id().to_owned()),
                _ => None,
            }
        };
        if previous.is_some() && previous != current {
            for (_, session) in self.list.lock().unwrap_or_else(|e|e.into_inner()).drain() {
                session.retire();
            }
            self.register.invalidate();
        }
        if preparing {
            *self.shared.lock().unwrap_or_else(|e| e.into_inner()) = current;
        } else if previous != current { return Err(no_session()); }
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Arc<Session>, String> {
        self.list.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned().ok_or_else(no_session)
    }

    /// Starts building `copy` for the session's current generation on a worker thread.
    fn build(&self, session: &Arc<Session>, generation: u64, work: impl FnOnce() -> Option<BudgetIndex> + Send + 'static) {
        let mut p = session.lock();
        if generation != p.generation || p.closed { return }
        p.pending = Some((generation, Box::new(work)));
        if p.building { return }
        p.building = true;
        drop(p);
        let session = session.clone();
        let register = self.register.clone();
        std::thread::spawn(move || loop {
            let mut p = session.lock();
            let Some((generation, work)) = p.pending.take() else {
                p.building = false;
                break;
            };
            drop(p);
            // A build that panics fails this generation instead of leaving `building` set,
            // which would leave every later refresh queued behind a worker that is gone.
            let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work().map(|mut index| {
                index.register = register.share(index.register);
                index
            })))
            .unwrap_or(None);
            let mut p = session.lock();
            if p.generation == generation && !p.closed {
                match built {
                    Some(index) if Some(&index.identity) == p.wanted.as_ref() => {
                        p.index = Some(Arc::new(index));
                        p.caches = Arc::new(Caches::default());
                        p.failed = false;
                    }
                    _ => p.failed = true,
                }
                session.ready.notify_all();
            }
        });
    }

    /// Prepares a session for `context.scene`, replacing that scene's earlier one. `copy` is the
    /// budget the host read for `context.budget` (None with no budget open or no access).
    pub fn open(&self, context: &SearchContext, sources: ClientSources, copy: Option<Budget>) -> Result<Opened, String> {
        checked(&sources)?;
        let n = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("{}-{n}", context.scene.replace('.', "_"));
        let closed = !context.access.private_rows() || copy.is_none() || context.budget.is_none();
        let session = Arc::new(Session {
            id: id.clone(),
            scene: context.scene.clone(),
            prepared: Mutex::new(Prepared { wanted: context.budget.clone(), closed, generation: 1, ..Default::default() }),
            ready: Condvar::new(),
            sources: Mutex::new(sources),
            latest: AtomicU64::new(0),
            language: Mutex::new((context.language.clone(), 1)),
            context_key: Mutex::new(context.key()),
        });
        {
            let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
            list.retain(|_, s| {
                if s.scene != context.scene { return true }
                s.retire();
                false
            });
            list.insert(id.clone(), session.clone());
        }
        if let (false, Some(copy), Some(identity)) = (closed, copy, context.budget.clone()) {
            self.build(&session, 1, move || Some(BudgetIndex::build(Arc::new(copy), identity)));
        }
        let state = Session::state(&session.lock());
        Ok(Opened { session: id, context_key: context.key(), language_epoch: 1, budget: state })
    }

    /// Waits up to `timeout` for the session's budget index (tests and benchmarks; clients
    /// get `loading` and ask again).
    pub fn wait(&self, session: &str, timeout: std::time::Duration) -> Result<SourceState, String> {
        let s = self.get(session)?;
        let p = s.lock();
        let (p, _) = s.ready.wait_timeout_while(p, timeout, |p| Session::state(p) == SourceState::Loading).unwrap_or_else(|e| e.into_inner());
        Ok(Session::state(&p))
    }

    /// One query against the prepared index.
    pub fn query(&self, context: &SearchContext, request: &SearchRequest) -> Result<SearchPage, String> {
        let s = self.get(&request.session)?;
        let previous = s.latest.fetch_max(request.request, Ordering::SeqCst);
        if previous >= request.request {
            return Err(format!("{} A newer search replaced this one.", errors::STALE_REQUEST));
        }
        let epoch = s.epoch(&context.language);
        let (index, caches, state) = {
            let p = s.lock();
            if context.budget != p.wanted && !(p.closed && !context.access.private_rows()) {
                return Err(format!("{} The budget changed: refresh search.", errors::STALE_CONTEXT));
            }
            (p.index.clone(), p.caches.clone(), Session::state(&p))
        };
        let sources = s.sources.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let learn = learn::index(context.platform, context.language());
        let budget = match (&index, state) {
            (Some(i), SourceState::Complete) => BudgetSource::Ready(i, &caches),
            (_, SourceState::Loading) => BudgetSource::Loading,
            _ => BudgetSource::Unavailable,
        };
        // The attention read leaves out, and never calls all clear, a summary of another budget.
        let src = Sources { budget, learn: &learn, saved_views: Some(&sources.saved_views), attention: sources.attention.as_ref() };
        let binding = Binding { session: s.id.clone(), request: request.request, context_key: context.key(), language_epoch: epoch };
        let latest = &s.latest;
        let wanted = request.request;
        let mut page = run::search(context, request, &src, &binding, &|| latest.load(Ordering::Relaxed) != wanted)?;
        page.superseded |= latest.load(Ordering::SeqCst) != wanted;
        Ok(page)
    }

    /// After an edit, undo, import or sync: the changed records applied to the index when they
    /// are relative to its token and draft generation; otherwise `rebuild` reads a new copy once, and the index takes
    /// what differs from it (the whole index again only for another budget or renamed records).
    pub fn refresh(&self, session: &str, context: &SearchContext, patch: Option<Patch>, base: Option<(&str, u64)>, rebuild: impl FnOnce() -> Result<Option<Budget>, String>) -> Result<Opened, String> {
        let s = self.get(session)?;
        let (generation, current, patchable) = {
            let mut p = s.lock();
            if p.wanted.as_ref().map(|b| &b.id) != context.budget.as_ref().map(|b| &b.id) {
                p.index = None;
            }
            // A patch follows the last requested draft, which may still be building, so it applies
            // only to an index that is that draft. An older index of the same budget still
            // serves as what a fresh copy is compared with, instead of indexing it all again.
            let patchable = (Session::state(&p) == SourceState::Complete).then(|| p.index.clone()).flatten();
            p.pending = None;
            p.generation += 1;
            p.wanted = context.budget.clone();
            p.closed = !context.access.private_rows() || context.budget.is_none();
            p.caches = Arc::new(Caches::default());
            p.failed = false;
            if p.closed {
                p.index = None;
                s.ready.notify_all();
            }
            (p.generation, p.index.clone(), patchable.filter(|_| !p.closed))
        };
        let identity = context.budget.clone();
        match (patchable, patch, identity) {
            (Some(index), Some(patch), Some(identity)) if base == Some((index.identity.token.as_str(), index.identity.draft_generation)) => {
                self.build(&s, generation, move || Some(index.refreshed(patch, identity)));
            }
            (_, _, Some(identity)) if context.access.private_rows() => match rebuild().inspect_err(|_| {
                let mut p = s.lock();
                if p.generation == generation { p.failed = true; p.index = None; s.ready.notify_all(); }
            })? {
                // The same budget: what changed since the index, found off the caller's thread.
                Some(copy) => self.build(&s, generation, move || Some(match current.filter(|i| i.identity.id == identity.id) {
                    Some(index) => index.refreshed(Patch::diff(&index.budget, &copy), identity),
                    None => BudgetIndex::build(Arc::new(copy), identity),
                })),
                None => {
                    let mut p = s.lock();
                    if p.generation == generation {
                        p.closed = true;
                        p.index = None;
                        s.ready.notify_all();
                    }
                }
            },
            _ => {}
        }
        let p = s.lock();
        if p.generation != generation { return Err(format!("{} Newer refresh", errors::STALE_CONTEXT)); }
        let state = Session::state(&p);
        let epoch = s.epoch(&context.language);
        *s.context_key.lock().unwrap_or_else(|e| e.into_inner()) = context.key();
        Ok(Opened { session: s.id.clone(), context_key: context.key(), language_epoch: epoch, budget: state })
    }

    /// The client's saved views and attention summary. A summary that isn't typed as promised
    /// is refused, never read as all clear; the session keeps what it had.
    pub fn set_sources(&self, session: &str, sources: ClientSources) -> Result<SourcesSet, String> {
        checked(&sources)?;
        let s = self.get(session)?;
        *s.sources.lock().unwrap_or_else(|e| e.into_inner()) = sources;
        let context_key = s.context_key.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Ok(SourcesSet { context_key })
    }

    /// Revalidates a destination at selection against the current budget: access, identity,
    /// capability and every record id it names.
    pub fn resolve(&self, session: &str, context: &SearchContext, d: SearchDestination) -> Result<Resolved, String> {
        let spec = registry::check(&d).map_err(|_| format!("{} Unknown destination.", errors::BAD_DESTINATION))?;
        let s = self.get(session)?;
        let invalid = |reason: &str| Ok(Resolved { valid: false, destination: d.clone(), reason: Some(reason.into()) });
        if !spec.offered(context.platform, |c| context.has(c)) || !spec.complete_on(context.platform, &d) {
            return invalid("capability");
        }
        if !context.access.private_rows() && spec.needs_budget(context.platform) {
            return invalid("access");
        }
        let a = &d.args;
        let names_records = a.account_id.is_some() || a.category_id.is_some() || a.subcategory_id.is_some() || a.transaction_id.is_some() || a.transaction_ids.is_some()
            || a.schedule_id.is_some() || a.payee.is_some() || a.symbol.is_some() || !a.line_keys.is_empty() || a.group.is_some();
        if !names_records && a.saved_view_id.is_none() {
            return Ok(Resolved { valid: true, destination: d, reason: None });
        }
        if !context.access.private_rows() {
            return invalid("access");
        }
        if let Some(id) = &a.saved_view_id {
            let known = s.sources.lock().unwrap_or_else(|e| e.into_inner()).saved_views.iter().any(|v| &v.id == id);
            if !known {
                return invalid("missing");
            }
        }
        if !names_records {
            return Ok(Resolved { valid: true, destination: d, reason: None });
        }
        let p = s.lock();
        if context.budget != p.wanted {
            return invalid("budget");
        }
        let Some(ix) = p.index.clone().filter(|i| Some(&i.identity) == p.wanted.as_ref()) else { return invalid("stale") };
        drop(p);
        if a.revision.as_ref().is_some_and(|r| *r != ix.identity.token) {
            return invalid("stale");
        }
        let line_ok = |key: &String| {
            key.rsplit_once(':').and_then(|(id, n)| Some((ix.transaction(id)?, n.parse::<usize>().ok()?))).is_some_and(|(t, n)| n < t.splits.len())
        };
        let ok = a.account_id.as_ref().is_none_or(|id| ix.account(id).is_some())
            && a.category_id.as_ref().is_none_or(|id| ix.category(id).is_some())
            && a.subcategory_id.as_ref().is_none_or(|id| ix.children.iter().any(|c| &c.id == id))
            && a.group.as_ref().is_none_or(|g| ix.groups.iter().any(|x| &x.name == g))
            && a.transaction_id.as_ref().is_none_or(|id| ix.transaction(id).is_some())
            && a.transaction_ids.as_ref().is_none_or(|ids| ids.iter().all(|id| ix.transaction(id).is_some()))
            && a.schedule_id.as_ref().is_none_or(|id| ix.schedules.iter().any(|x| &x.id == id))
            && a.symbol.as_ref().is_none_or(|sym| ix.holdings.iter().any(|h| &h.symbol == sym && a.account_id.as_ref().is_none_or(|acc| &h.account_id == acc)))
            && a.line_keys.iter().all(line_ok);
        // A payee is valid while any record or the saved list spells it exactly so.
        let payee_ok = a.payee.as_ref().is_none_or(|name| ix.payees.iter().any(|p| &p.name == name) || ix.schedules.iter().any(|x| &x.payee == name));
        if !ok || !payee_ok {
            return invalid("missing");
        }
        Ok(Resolved { valid: true, destination: d, reason: None })
    }

    /// Releases the index and every private thing the session held.
    pub fn close(&self, session: &str) {
        if let Some(s) = self.list.lock().unwrap_or_else(|e| e.into_inner()).remove(session) {
            s.retire();
        }
    }
}

/// The copy a session indexes, read by `read` under the store lock, which ends before this
/// returns: the open budget only when the context names it with access to private rows and the
/// library doesn't say a newer UrBudget made it. A practice budget that lives in the client comes
/// with the request (`practice`) and nothing is read from the store; one kept in the library (the
/// desktop's) is the open budget, read as for `Open`.
pub fn copy_for(db: &crate::Database, library: &crate::Library, context: &SearchContext, practice: Option<Budget>,
    read: impl FnOnce(&mut urbudget_core::store::Store) -> Result<Budget, String>) -> Result<Option<Budget>, String> {
    match context.access {
        Access::Practice if practice.is_some() => return Ok(practice),
        Access::Open | Access::Practice => {}
        Access::UpdateRequired | Access::NoBudget => return Ok(None),
    }
    let Some(identity) = context.budget.as_ref() else { return Ok(None) };
    // Library before store; the library's lock ends with this statement.
    if library.lock().update_required(&identity.id).unwrap_or(true) {
        return Ok(None);
    }
    let Ok(mut store) = db.store() else { return Ok(None) };
    if store.id() != identity.id {
        return Ok(None);
    }
    read(&mut store).map(Some)
}

/// The registry and English aliases (`shared/fixtures/search-destinations.json`).
pub fn registry_export() -> registry::Export {
    registry::export()
}

#[cfg(test)]
mod tests;
