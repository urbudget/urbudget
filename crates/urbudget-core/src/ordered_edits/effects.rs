//! Exact-parent wire format. Only values and writer identities cross this
//! boundary. Readers do not execute the originating feature or its undo logic.
use super::*;
use crate::audience::View;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Save {
    pub(super) id: String,
    pub(super) groups: Vec<Group>,
}

/// Where a run puts the page it resolves, and who the page is for: this person's own devices, or
/// with a `view` everyone in a shared budget.
pub(super) struct Wire<'a> {
    pub(super) page: &'a mut Vec<Save>,
    pub(super) view: Option<&'a View>,
}

/// Leaves a record what `view` shows of it.
trait Narrow {
    fn narrow(&mut self, view: &View);
}
macro_rules! narrow {
    ($($record:ty),*) => {$(impl Narrow for $record {
        fn narrow(&mut self, view: &View) {
            if let Some(fields) = view.shown(&self.extra) { self.extra = fields.into(); }
        }
    })*};
}
narrow!(crate::domain::Account, crate::domain::Category, crate::domain::Assignment);
impl Narrow for crate::domain::Transaction {
    fn narrow(&mut self, view: &View) {
        if let Some(fields) = view.shown(&self.extra) { self.extra = fields.into(); }
        for line in &mut self.splits {
            if let Some(fields) = view.shown(&line.extra) { line.extra = fields.into(); }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Group {
    writes: BTreeSet<String>,
    reason: Option<String>,
    structural: Patch,
    accounts: Records,
    categories: Records,
    transactions: Records,
    extras: Fields,
}

fn separate<T: Keyed + Serialize + Clone + Narrow>(
    before: &[T],
    after: &mut Option<Collection<T>>,
    view: Option<&View>,
) -> Result<Records> {
    let mut fields = Records::new();
    let Some(rows) = after else { return Ok(fields) };
    let old: BTreeMap<_, _> = before.iter().map(|v| (v.key(), v)).collect();
    for mut value in std::mem::take(&mut rows.upsert) {
        if let Some(view) = view {
            value.narrow(view);
        }
        if let Some(prior) = old.get(value.key()) {
            let a = match view {
                Some(view) => {
                    let mut prior = (*prior).clone();
                    prior.narrow(view);
                    serde_json::to_value(prior)
                }
                None => serde_json::to_value(prior),
            }.map_err(error)?;
            let b = serde_json::to_value(&value).map_err(error)?;
            let changed = writes(
                a.as_object().ok_or("Invalid record")?,
                b.as_object().ok_or("Invalid record")?,
            );
            if view.is_none() || !changed.is_empty() {
                fields.insert(value.key().into(), changed);
            }
        } else {
            rows.upsert.push(value);
        }
    }
    if rows.upsert.is_empty() && rows.delete.is_empty() && rows.order.is_none() {
        *after = None;
    }
    Ok(fields)
}

fn install<T: Keyed + Serialize + serde::de::DeserializeOwned>(
    rows: &mut [T],
    fields: Records,
    index: &mut BTreeMap<String, usize>,
) -> Result<()> {
    if fields.is_empty() {
        return Ok(());
    }
    if index.is_empty() {
        index.extend(
            rows.iter()
                .enumerate()
                .map(|(i, t)| (t.key().to_owned(), i)),
        );
    }
    for (id, fields) in fields {
        let row = &mut rows[*index.get(&id).ok_or("Missing effect target")?];
        let mut value = serde_json::to_value(&*row).map_err(error)?;
        apply(value.as_object_mut().ok_or("Invalid record")?, &fields)?;
        let changed: T = serde_json::from_value(value).map_err(error)?;
        if changed.key() != row.key() {
            return Err("Effect changed record identity".into());
        }
        *row = changed;
    }
    Ok(())
}

#[derive(Default)]
struct Index {
    accounts: BTreeMap<String, usize>,
    categories: BTreeMap<String, usize>,
    transactions: BTreeMap<String, usize>,
}

impl Group {
    /// Only the budget's format: what an edit that otherwise wrote nothing leaves behind.
    pub(super) fn raise(schema: u32) -> Self {
        let structural = Patch { schema_version: Some(schema), ..Default::default() };
        Self { structural, ..Default::default() }
    }

    pub(super) fn capture(
        before: &Budget,
        after: &Budget,
        mut structural: Patch,
        mut writes: BTreeSet<String>,
        reason: Option<&str>,
        view: Option<&View>,
    ) -> Result<Self> {
        if reason.is_some() && (!structural.is_empty() || !writes.is_empty()) {
            return Err("Superseded operation changed state".into());
        }
        let accounts = separate(&before.accounts, &mut structural.accounts, view)?;
        let categories = separate(&before.categories, &mut structural.categories, view)?;
        let transactions = separate(&before.transactions, &mut structural.transactions, view)?;
        let mut extras = Fields::new();
        if let Some(updates) = structural.extras.take() {
            for k in updates.set.keys().chain(&updates.delete) {
                let (old, new) = (before.extra.get(k), after.extra.get(k));
                let Some(view) = view else {
                    extras.insert(k.clone(), change(k, old, new));
                    continue;
                };
                if !view.shows(k) { continue; }
                let part = |v: Option<&Value>| v.map(|v| view.shown_value(k, v).unwrap_or_else(|| v.clone()));
                let (old, new) = (part(old), part(new));
                if old != new {
                    extras.insert(k.clone(), change(k, old.as_ref(), new.as_ref()));
                }
            }
        }
        if let Some(view) = view {
            for row in structural.assignments.iter_mut().flat_map(|a| &mut a.upsert) { row.narrow(view); }
            writes.retain(|path| view.shows_path(path));
        }
        Ok(Self {
            writes,
            reason: reason.map(String::from),
            structural,
            accounts,
            categories,
            transactions,
            extras,
        })
    }

    // Only the executor can claim secondary effects. Installation verifies
    // this invariant independently and never fills in a missing owner.
    pub(super) fn complete(&mut self, written: &mut BTreeSet<String>) {
        let missing = self.unowned();
        written.extend(missing.iter().cloned());
        self.writes.extend(missing);
    }

    /// The owners a mechanical step added, as far as the others may know them.
    pub(super) fn own(&mut self, written: &BTreeSet<String>, view: &View) {
        self.writes.extend(written.iter().filter(|path| view.shows_path(path)).cloned());
    }

    // Ownership can include equal decisions. Every materialized change must
    // have an owner, even when encoded as a container creation or removal.
    fn unowned(&self) -> BTreeSet<String> {
        let mut missing = BTreeSet::new();
        let paths = actions::mechanical_paths(
            &self.structural,
            &self.accounts,
            &self.categories,
            &self.transactions,
            &self.extras,
        );
        let under = |path: &str| {
            let prefix = format!("{path}/");
            self.writes
                .range(prefix.clone()..)
                .next()
                .is_some_and(|w| w.starts_with(&prefix))
        };
        for path in paths {
            let mut key = path.as_str();
            let mut covered = under(key);
            loop {
                if self.writes.contains(key) {
                    covered = true;
                    break;
                }
                let Some((parent, _)) = key.rsplit_once('/') else {
                    break;
                };
                key = parent;
            }
            if !covered && path.starts_with("transactions/") {
                let mut parts = path.split('/');
                let base = format!("transactions/{}", parts.nth(1).unwrap_or_default());
                covered = match parts.next() {
                    Some("postingFacts") => under(&format!("{base}/~evidence")),
                    Some("amount") => under(&format!("{base}/splits")),
                    _ => false,
                };
            }
            if !covered && path.ends_with("/~order") {
                covered = under(path.trim_end_matches("/~order"));
            }
            if !covered {
                missing.insert(path);
            }
        }
        missing
    }

    pub(super) fn accepted(&self) -> bool { self.reason.is_none() }

    pub(super) fn restore(
        &self,
        budget: &mut Budget,
        scope: &actions::recording::Scope,
        index: &mut std::collections::HashMap<String, usize>,
        written: &mut BTreeSet<String>,
    ) -> Result<()> {
        // The normal execution loop updates the actual writer map, derives
        // inverses, and applies today's audience filter to the restored rows.
        let apply = |b: &mut Budget| self.clone().install(b, &mut Writers::new(), "local", &mut Index::default());
        if let actions::recording::Scope::Posting(Some(i)) = scope {
            let mut one = scope.snapshot(budget);
            apply(&mut one)?;
            if one.transactions.len() != 1 || one.transactions[0].id != budget.transactions[*i].id {
                return Err("Recorded edit changed posting identity".into());
            }
            budget.transactions[*i] = one.transactions.pop().unwrap();
        } else {
            apply(budget)?;
            index.clear();
        }
        written.extend(self.writes.iter().cloned());
        Ok(())
    }

    fn install(
        self,
        b: &mut Budget,
        writers: &mut Writers,
        id: &str,
        index: &mut Index,
    ) -> Result<()> {
        if self.reason.is_some() {
            if !self.structural.is_empty()
                || !self.accounts.is_empty()
                || !self.categories.is_empty()
                || !self.transactions.is_empty()
                || !self.extras.is_empty()
                || !self.writes.is_empty()
            {
                return Err("Superseded operation contains writes".into());
            }
            return Ok(());
        }
        if self.structural.extras.is_some()
            || self
                .structural
                .schema_version
                .is_some_and(|v| v < b.schema_version)
            || self
                .extras
                .keys()
                .any(|k| HEAVY_EXTRAS.contains(&k.as_str()))
        {
            return Err("Invalid structural operation".into());
        }
        if !self.unowned().is_empty() {
            return Err("Effect is missing write ownership".into());
        }
        install(&mut b.accounts, self.accounts, &mut index.accounts)?;
        if self.structural.accounts.is_some() {
            index.accounts.clear();
        }
        install(&mut b.categories, self.categories, &mut index.categories)?;
        if self.structural.categories.is_some() {
            index.categories.clear();
        }
        install(
            &mut b.transactions,
            self.transactions,
            &mut index.transactions,
        )?;
        if self.structural.transactions.is_some() {
            index.transactions.clear();
        }
        apply(&mut b.extra, &self.extras)?;
        let changed = self.structural.assignments.is_some();
        self.structural.apply(b);
        if changed {
            b.assignments
                .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
        }
        actions::record_writers(writers, id, &self.writes);
        Ok(())
    }
}

struct Recorded {
    next: Budget,
    frozen: FrozenExecution,
    page: Option<Value>,
    shared: Option<SharedProjection>,
}

impl Store {
    /// Bind pending decisions to this parent. Verify the receiver will get
    /// exactly the rows and ownership that were used to prepare the receipt.
    pub fn resolve_page(
        base: &Budget,
        actions: Value,
        owners: &Writers,
    ) -> Result<(Budget, Writers, Value)> {
        let edits: Vec<Action> = serde_json::from_value(actions).map_err(error)?;
        let Recorded { next, frozen, page, .. } = Self::record_page(base, owners, &edits, true, None)?;
        Ok((next, frozen.writers, page.ok_or("Missing effects")?))
    }

    pub fn resolve_upload(
        binding: &crate::sync_storage::Binding,
        actions: Value,
        effects: bool,
    ) -> Result<Publication<'_>> {
        Self::resolve_for(binding, actions, effects, None)
    }

    /// `resolve_upload` for a shared budget. The publication's candidate is still everything this
    /// device has; [`Publication::wire`] is what the others get of it.
    pub fn resolve_shared<'b>(
        binding: &'b crate::sync_storage::Binding,
        actions: Value,
        effects: bool,
        view: &View,
    ) -> Result<Publication<'b>> {
        Self::resolve_for(binding, actions, effects, Some(view))
    }

    fn resolve_for<'b>(
        binding: &'b crate::sync_storage::Binding,
        actions: Value,
        effects: bool,
        view: Option<&View>,
    ) -> Result<Publication<'b>> {
        Self::resolve_queue(binding, serde_json::from_value(actions).map_err(error)?, effects, view)
    }

    /// Keep local result records out of the edit IDs, proofs and network.
    pub fn resolve_pending<'b>(
        &mut self,
        status: &crate::store::Status,
        binding: &'b crate::sync_storage::Binding,
        effects: bool,
        view: Option<&View>,
    ) -> Result<(i64, Value, Publication<'b>)> {
        let (cut, queue) = self.pending_prefix(status, &binding.base)?;
        let actions = serde_json::to_value(&queue).map_err(error)?;
        let published = Self::resolve_queue(binding, queue, effects, view)?;
        Ok((cut, actions, published))
    }

    fn resolve_queue<'b>(
        binding: &'b crate::sync_storage::Binding,
        queue: Vec<Action>,
        effects: bool,
        view: Option<&View>,
    ) -> Result<Publication<'b>> {
        #[cfg(feature = "test-support")]
        let _profile = crate::test_support::sync_metrics::span("resolve");
        // Older pending edits keep their historical ownership semantics.
        // They may not describe every secondary effect. Publish the resulting
        // state as a checkpoint instead of minting a partial delta.
        let effects = effects && queue.iter().all(|edit| edit.version >= actions::DECISIONS);
        let Recorded { next, frozen, page, shared } =
            Self::record_page(&binding.base, &binding.writers.confirmed, &queue, effects, view)?;
        Ok(Publication {
            shared,
            candidate: next,
            page,
            evidence: Evidence { binding: Some(binding), queue, frozen },
        })
    }

    fn record_page(
        base: &Budget,
        owners: &Writers,
        edits: &[Action],
        effects: bool,
        view: Option<&View>,
    ) -> Result<Recorded> {
        if !(1..=512).contains(&edits.len()) {
            return Err("Invalid publication length".into());
        }
        let mut writers = owners.clone();
        let mut trace = vec![];
        let mut page = vec![];
        let next = actions::run(
            base,
            edits,
            &mut writers,
            Some(&mut trace),
            true,
            effects.then_some(Wire { page: &mut page, view }),
        )?
        .budget;
        let frozen = freeze_results(edits, writers, trace)?;
        // Compute the recipient projection once. Reuse exactly what we
        // compare during replay for encoding, including checkpoint fallback.
        let shared = view.map(|view| {
            let filtered = match view.shared(&next) {
                std::borrow::Cow::Owned(b) => Some(b),
                std::borrow::Cow::Borrowed(_) => None,
            };
            (filtered, view.shared_writers(&frozen.writers))
        });
        if !effects {
            return Ok(Recorded { next, frozen, shared, page: None });
        }
        let values = serde_json::to_value(page).map_err(error)?;
        // A reader checks the budget after every save. An edit a later one put right can leave it
        // invalid in between: the finished budget is then sent whole instead.
        // In a shared budget the reader is someone else, who starts from what they were sent.
        #[cfg(feature = "test-support")]
        if view.is_none() {
            crate::test_support::sync_metrics::count("private_replay_clone_rows", base.transactions.len());
        }
        let (parent, owners) = match view {
            Some(view) => (view.shared(base).into_owned(), view.shared_writers(owners)),
            None => (base.clone(), owners.clone()),
        };
        let (end, ended) = publication_wire(&next, &frozen.writers, shared.as_ref());
        let page = match Self::install_page(parent, values.clone(), owners) {
            Ok((checked, observed)) if checked == *end && observed == *ended => Some(values),
            Ok(_) => {
                debug_assert!(false, "Resolved writes do not reproduce their execution");
                None
            }
            Err(_) => None,
        };
        Ok(Recorded { next, frozen, page, shared })
    }

    pub fn install_page(
        mut base: Budget,
        page: Value,
        mut writers: Writers,
    ) -> Result<(Budget, Writers)> {
        let saves: Vec<Save> = serde_json::from_value(page).map_err(error)?;
        install_saves(&mut base, saves, &mut writers, Default::default())?;
        Ok((base, writers))
    }
}

fn install_saves(
    base: &mut Budget,
    saves: Vec<Save>,
    writers: &mut Writers,
    rest: crate::domain::Usage,
) -> Result<()> {
    if !(1..=512).contains(&saves.len()) {
        return Err("Invalid effect page length".into());
    }
    let mut seen = BTreeSet::new();
    let mut index = Index::default();
    for save in saves {
        if save.id.is_empty() || !seen.insert(save.id.clone()) || save.groups.is_empty() {
            return Err("Invalid effect identity".into());
        }
        for group in save.groups {
            group.install(base, writers, &save.id, &mut index)?;
        }
        crate::format::check_schema(base.schema_version)?;
        crate::domain::validate_part(base, rest)?;
        crate::format::check_checkpoint(base, 10)?;
    }
    Ok(())
}

mod register;
#[cfg(feature = "test-support")]
pub(crate) mod posting;

pub(crate) use register::{verified_usage, RegisterPage, WriterChanges};

#[cfg(feature = "test-support")]
pub(crate) mod comparison;
