//! Exact-parent wire format. Only values and writer identities cross this
//! boundary. Readers do not execute the originating feature or its undo logic.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Save {
    pub(super) id: String,
    pub(super) groups: Vec<Group>,
}

#[derive(Default, Serialize, Deserialize)]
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

fn separate<T: Keyed + Serialize>(
    before: &[T],
    after: &mut Option<Collection<T>>,
) -> Result<Records> {
    let mut fields = Records::new();
    let Some(rows) = after else { return Ok(fields) };
    let old: BTreeMap<_, _> = before.iter().map(|v| (v.key(), v)).collect();
    for value in std::mem::take(&mut rows.upsert) {
        if let Some(prior) = old.get(value.key()) {
            let a = serde_json::to_value(prior).map_err(error)?;
            let b = serde_json::to_value(&value).map_err(error)?;
            fields.insert(
                value.key().into(),
                writes(
                    a.as_object().ok_or("Invalid record")?,
                    b.as_object().ok_or("Invalid record")?,
                ),
            );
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
        writes: BTreeSet<String>,
        reason: Option<&str>,
    ) -> Result<Self> {
        if reason.is_some() && (!structural.is_empty() || !writes.is_empty()) {
            return Err("Superseded operation changed state".into());
        }
        let accounts = separate(&before.accounts, &mut structural.accounts)?;
        let categories = separate(&before.categories, &mut structural.categories)?;
        let transactions = separate(&before.transactions, &mut structural.transactions)?;
        let mut extras = Fields::new();
        if let Some(updates) = structural.extras.take() {
            for k in updates.set.keys().chain(&updates.delete) {
                extras.insert(
                    k.clone(),
                    change(k, before.extra.get(k), after.extra.get(k)),
                );
            }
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

impl Store {
    /// Bind pending decisions to this parent. Verify the receiver will get
    /// exactly the rows and ownership that were used to prepare the receipt.
    pub fn resolve_page(
        base: &Budget,
        actions: Value,
        owners: &Writers,
    ) -> Result<(Budget, Writers, Value)> {
        let edits: Vec<Action> = serde_json::from_value(actions).map_err(error)?;
        let (next, frozen, page) = Self::record_page(base, owners, &edits, true)?;
        Ok((next, frozen.writers, page.ok_or("Missing effects")?))
    }

    pub fn resolve_upload(
        binding: &crate::sync_storage::Binding,
        actions: Value,
        effects: bool,
    ) -> Result<Publication<'_>> {
        let queue: Vec<Action> = serde_json::from_value(actions).map_err(error)?;
        // Older pending edits keep their historical ownership semantics.
        // They may not describe every secondary effect. Publish the resulting
        // state as a checkpoint instead of minting a partial delta.
        let effects = effects && queue.iter().all(|edit| edit.version >= actions::DECISIONS);
        let (next, frozen, page) =
            Self::record_page(&binding.base, &binding.writers.confirmed, &queue, effects)?;
        Ok(Publication {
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
    ) -> Result<(Budget, FrozenExecution, Option<Value>)> {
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
            effects.then_some(&mut page),
        )?
        .budget;
        let frozen = freeze_results(edits, writers, trace)?;
        if !effects {
            return Ok((next, frozen, None));
        }
        let values = serde_json::to_value(page).map_err(error)?;
        // A reader checks the budget after every save. An edit a later one put right can leave it
        // invalid in between: the finished budget is then sent whole instead.
        let page = match Self::install_page(base.clone(), values.clone(), owners.clone()) {
            Ok((checked, observed)) if checked == next && observed == frozen.writers => Some(values),
            Ok(_) => {
                debug_assert!(false, "Resolved writes do not reproduce their execution");
                None
            }
            Err(_) => None,
        };
        Ok((next, frozen, page))
    }

    pub fn install_page(
        mut base: Budget,
        page: Value,
        mut writers: Writers,
    ) -> Result<(Budget, Writers)> {
        let saves: Vec<Save> = serde_json::from_value(page).map_err(error)?;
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
                group.install(&mut base, &mut writers, &save.id, &mut index)?;
            }
            crate::format::check_schema(base.schema_version)?;
            crate::domain::validate(&base)?;
            crate::format::check_checkpoint(&base, 10)?;
        }
        Ok((base, writers))
    }
}
