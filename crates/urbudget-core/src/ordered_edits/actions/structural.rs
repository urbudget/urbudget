//! Typed structural operations. Only the author chooses the operation. The
//! receiver checks its dependencies against the state at its server position.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Advance {
    from: String,
    anchor: String,
    template_date: String,
    frequency: String,
}

impl Advance {
    fn covers(&self, current: &crate::schedules::Schedule, to: Option<&str>) -> Result<bool> {
        let Some(date) = current.next_date.as_ref() else {
            return Ok(false);
        };
        if current.frequency != self.frequency
            || current.anchor_date != self.anchor
            || current.transaction.date != self.template_date
            || date < &self.from
            || to.is_some_and(|end| date.as_str() >= end)
        {
            return Ok(false);
        }
        // A shorter run may already have covered a prefix. Never treat
        // an independently rescheduled day as part of that prefix.
        let mut due = self.from.clone();
        for _ in 0..10_000 {
            if due == *date {
                return Ok(true);
            }
            if due > *date {
                break;
            }
            let Some(next) = crate::schedules::next(&due, &self.anchor, &self.frequency)? else {
                break;
            };
            due = next;
        }
        Ok(false)
    }
}

impl Action {
    /// The newer format this edit needs, if it was the first to need one.
    pub(in crate::ordered_edits) fn schema(&self) -> Option<u32> {
        self.operations().filter_map(Operation::schema).max()
    }

    pub(in crate::ordered_edits) fn creates_rows(&self) -> bool {
        self.operations()
            .filter_map(Operation::rows)
            .any(|op| !op.create.is_empty())
    }

    pub(in crate::ordered_edits) fn deleted_transactions(&self) -> Vec<String> {
        self.operations()
            .filter_map(Operation::rows)
            .flat_map(|op| &op.patch.transactions)
            .flat_map(|rows| rows.delete.iter().cloned())
            .collect()
    }
    pub(in crate::ordered_edits) fn created_ids(&self) -> Vec<&str> {
        self.operations()
            .filter_map(Operation::rows)
            .flat_map(|op| &op.create)
            .map(|t| t.id.as_str())
            .collect()
    }

    // A deliberate re-entry after a known delete is distinct from an
    // offline creation racing an unseen delete of that same stable ID.
    pub(in crate::ordered_edits) fn remember_deletes(&mut self, writers: &Writers) {
        let mut removed = BTreeSet::new();
        for op in std::iter::once(&mut self.first).chain(&mut self.then) {
            let Operation::Records(op) = op else { continue };
            for row in &op.create {
                let path = owners::child("transactions", &row.id);
                if removed.contains(&row.id) {
                    op.after_delete.insert(path, self.action_id.clone());
                } else if let Some(previous) = writers.get(&path) {
                    op.after_delete.insert(path, previous.clone());
                }
            }
            removed.extend(
                op.patch
                    .transactions
                    .iter()
                    .flat_map(|r| r.delete.iter().cloned()),
            );
        }
    }
}

impl RowWrites {
    pub(super) fn has_structural_command(&self) -> bool {
        !self.advances.is_empty() || !self.create.is_empty() || !self.after_delete.is_empty()
    }

    pub(super) fn creations(&mut self) {
        if let Some(rows) = &mut self.patch.transactions {
            self.create = std::mem::take(&mut rows.upsert);
            if rows.delete.is_empty() && rows.order.is_none() {
                self.patch.transactions = None;
            }
        }
    }

    pub(super) fn record_advances(&mut self, before: &Budget) -> Result<()> {
        let Some(Write::Rows { edits, .. }) = self.extras.get("schedules") else {
            return Ok(());
        };
        for schedule in crate::schedules::read(before)? {
            let Some(from) = schedule.next_date else {
                continue;
            };
            match edits.get(&schedule.id) {
                Some(Write::Object(fields)) if fields.contains_key("nextDate") => (),
                Some(Write::Remove) => (),
                _ => continue,
            }
            self.advances.insert(
                schedule.id,
                Advance {
                    from,
                    anchor: schedule.anchor_date,
                    frequency: schedule.frequency,
                    template_date: schedule.transaction.date,
                },
            );
        }
        Ok(())
    }

    pub(super) fn resolve_structural(&mut self, b: &Budget, writers: &Writers) -> Result<()> {
        if !self.create.is_empty() {
            let mut ids: BTreeSet<_> = b.transactions.iter().map(|t| t.id.as_str()).collect();
            let mut inserts = std::mem::take(&mut self.create);
            inserts.retain(|row| {
                let path = owners::child("transactions", &row.id);
                !ids.contains(row.id.as_str())
                    && writers
                        .get(&path)
                        .is_none_or(|id| self.after_delete.get(&path) == Some(id))
            });
            for t in &inserts {
                if !ids.insert(&t.id) {
                    return Err("Duplicate create in operation".into());
                }
            }
            if !inserts.is_empty() {
                let rows = self.patch.transactions.get_or_insert_with(|| Collection {
                    upsert: vec![],
                    delete: vec![],
                    order: None,
                });
                rows.upsert.extend(inserts);
            }
        }
        if self.advances.is_empty() {
            return Ok(());
        }
        let current = crate::schedules::read(b)?;
        let Some(Write::Rows { edits, order, .. }) = self.extras.get_mut("schedules") else {
            return Err("Missing schedule writes".into());
        };
        for (id, advance) in &self.advances {
            let to = match edits.get(id) {
                Some(Write::Object(fields)) => match fields.get("nextDate") {
                    Some(Write::Set(Value::String(date))) => Some(date.as_str()),
                    _ => return Err("Invalid schedule advance".into()),
                },
                Some(Write::Remove) => None,
                _ => return Err("Missing schedule advance".into()),
            };
            if let Some(s) = current.iter().find(|s| s.id == *id) {
                if advance.covers(s, to)? {
                    continue;
                }
            }
            // Do not give a stale run ownership of the current cursor.
            if let Some(Write::Object(fields)) = edits.get_mut(id) {
                fields.remove("nextDate");
                if !fields.is_empty() {
                    continue;
                }
            }
            edits.remove(id);
        }
        if edits.is_empty() {
            self.extras.remove("schedules");
        } else if edits.values().all(|op| !matches!(op, Write::Set(_))) {
            *order = None;
        }
        Ok(())
    }
}

fn form(t: &Transaction) -> (bool, bool) {
    (
        t.transfer_account_id.is_some(),
        t.splits
            .iter()
            .any(|s| crate::ledger::transfer(s).is_some()),
    )
}

// Changing form replaces the mutually exclusive parts together. A same-form
// edit keeps keyed line writes and independent leg ownership.
pub(super) fn conversion(old: &Transaction, next: &Transaction, fields: &mut Fields) -> Result<()> {
    if form(old) == form(next) {
        return Ok(());
    }
    // A match may display a cleared leg while its underlying manual
    // status is uncleared. Record the underlying form just as posting()
    // does. The evidence operation will project the displayed status.
    let mut row = object(next)?;
    facts::take(&mut row)?;
    for key in [
        "splits",
        "transferAccountId",
        "transferStatus",
        facts::DESTINATION_GENERATION,
    ] {
        fields.insert(
            key.into(),
            row.get(key).cloned().map_or(Write::Remove, Write::Set),
        );
    }
    if next.splits.is_empty() {
        fields.insert("amount".into(), Write::Set(json!(next.amount)));
    }
    Ok(())
}
