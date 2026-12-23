//! The read set of a resolved register page is explicit. It consists of its
//! target rows, the account/category reference tables and the ledger limits
//! outside the targets. Conditional writes were resolved by the author.
use super::*;
use crate::domain::{validate_part, Transaction, Usage};
use crate::sync_storage::OwnRecord;

pub(crate) struct RegisterPage {
    pages: Vec<Vec<Save>>,
    pub ids: BTreeSet<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct WriterChanges {
    // Keep the original order. Replacing an ancestor retires its descendants.
    groups: Vec<(String, BTreeSet<String>)>,
    learned: Option<BTreeSet<String>>,
}

impl WriterChanges {
    pub(crate) fn check_history(&self) -> Result<()> {
        if self.groups.is_empty() || self.groups.iter().any(|(id, paths)| {
            id.is_empty() || paths.iter().any(String::is_empty)
        }) {
            return Err("Incomplete register writer evidence.".into());
        }
        Ok(())
    }

    pub fn extend(&mut self, more: Self) -> Result<()> {
        if more.learned != self.learned {
            return Err("Changed visibility across a sync suffix.".into());
        }
        self.groups.extend(more.groups);
        Ok(())
    }

    pub fn apply(self, current: &mut Writers) {
        let view = self.learned.map(|learned| View { learned });
        let mut next = match &view {
            Some(v) => v.shared_writers(current),
            None => std::mem::take(current),
        };
        for (id, paths) in self.groups {
            actions::record_writers(&mut next, &id, &paths);
        }
        *current = match view {
            Some(v) => v.join_writers(next, current),
            None => next,
        };
    }
}

pub(crate) struct Applied {
    pub before: Budget,
    pub after: Budget,
    pub patch: Patch,
    pub writers: WriterChanges,
    pub usage: Usage,
}

pub(crate) fn verified_usage(parent: &Budget) -> Result<Usage> {
    let usage = validate_part(parent, Usage::default())?;
    crate::format::check_checkpoint(parent, 10)?;
    Ok(usage)
}

pub(super) fn projection(saved: &Budget, selected: Vec<Transaction>) -> Budget {
    Budget {
        schema_version: saved.schema_version,
        name: saved.name.clone(),
        currency: saved.currency.clone(),
        accounts: saved.accounts.clone(),
        categories: saved.categories.clone(),
        transactions: selected,
        ..Default::default()
    }
}

impl RegisterPage {
    pub fn parse(input: Vec<Value>, schema: u32) -> Result<Option<Self>> {
        let pages: Vec<Vec<Save>> = input
            .into_iter()
            .map(|page| serde_json::from_value(page).map_err(error))
            .collect::<Result<_>>()?;
        let mut ids = BTreeSet::new();
        for group in pages.iter().flatten().flat_map(|s| &s.groups) {
            let p = &group.structural;
            // Order and deletion can change unrelated rows and recovery
            // decisions. Keep those and all format changes on full replay.
            if p.name.is_some()
                || p.currency.is_some()
                || p.accounts.is_some()
                || p.categories.is_some()
                || p.extras.is_some()
                || p.assignments.is_some()
                || p.schema_version.is_some_and(|n| n != schema)
                || !group.accounts.is_empty()
                || !group.categories.is_empty()
                || !group.extras.is_empty()
            {
                return Ok(None);
            }
            if let Some(rows) = &p.transactions {
                if !rows.delete.is_empty() || rows.order.is_some() {
                    return Ok(None);
                }
                ids.extend(rows.upsert.iter().map(|r| r.id.clone()));
            }
            ids.extend(group.transactions.keys().cloned());
        }
        Ok(Some(Self { pages, ids }))
    }

    pub fn apply(
        self,
        saved: &Budget,
        selected: Vec<Transaction>,
        usage: Usage,
        own: Option<&OwnRecord>,
    ) -> Result<Option<Applied>> {
        let before = projection(saved, selected);
        let Some(rest) = usage.excluding(validate_part(&before, Usage::default())?) else {
            return Ok(None);
        };
        let writers = WriterChanges {
            groups: self
                .pages
                .iter()
                .flatten()
                .flat_map(|s| s.groups.iter().map(|g| (s.id.clone(), g.writes.clone())))
                .collect(),
            learned: own.map(|o| o.view.learned.clone()),
        };
        let mut after = match own {
            Some(o) => o.view.shared(&before).into_owned(),
            None => before.clone(),
        };
        // Run the same ownership, shape and per-save checks as full replay.
        let mut writers_in_page = Writers::new();
        for saves in self.pages {
            install_saves(&mut after, saves, &mut writers_in_page, rest)?;
        }
        if let Some(o) = own {
            let mut view = o.view.clone();
            view.learn(&after);
            if view != o.view {
                return Ok(None);
            }
            let personal = after
                .transactions
                .iter()
                .filter_map(|t| {
                    let name = format!("t/{}", t.id);
                    o.known.get(&name).map(|v| (name, v.clone()))
                })
                .collect();
            let visible = view.shared(&after);
            let mut joined = crate::audience::join(visible.into_owned(), &personal);
            after = before.clone();
            after.transactions = std::mem::take(&mut joined.transactions);
        }
        let usage = validate_part(&after, rest)?;
        crate::format::check_checkpoint(&after, 10)?;
        let patch = Patch::diff(&before, &after);
        if crate::format::required_by_patch(&patch).schema > saved.schema_version {
            return Ok(None);
        }
        Ok(Some(Applied {
            before,
            after,
            patch,
            writers,
            usage,
        }))
    }
}
