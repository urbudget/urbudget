//! Differential oracle only. This module has no freeze, receipt or transport
//! interface. In particular its output cannot be used as a Publication.
use super::*;
use crate::sync_storage::{OwnRecord, PublicationHint};
use crate::test_support::sync_metrics::{count, span};

pub struct MemoComparison {
    pub budget: Budget,
    pub writers: Writers,
    pub page: Value,
    pub action: Value,
}

fn skip(reason: &'static str) -> Result<Option<MemoComparison>> {
    count(reason, 1);
    Ok(None)
}

impl Store {
    /// Compare the exact input consumed by the production interpreter with
    /// a one-row execution. A race or mismatch is a failed comparison, never
    /// an unsupported edit. Only the reference may be frozen by the caller.
    pub fn compare_private_memo(
        &mut self,
        hint: &PublicationHint,
        cut: i64,
        reference: &Publication<'_>,
        delta: bool,
    ) -> Result<Option<MemoComparison>> {
        let setup = span("comparison_setup");
        let Evidence {
            binding,
            queue,
            frozen,
        } = &reference.evidence;
        let Some(parent) = binding else {
            return skip("skip_initial");
        };
        if reference.shared.is_some()
            || self.resource_access()?.is_some()
            || self.own_record()? != OwnRecord::default()
        {
            return skip("skip_visibility");
        }
        if parent.writers.gap.is_some() || self.pending_request()?.is_some() {
            return skip("skip_recovery");
        }
        if !self.editor_checkpoints()?.is_empty() || self.read_recovery()?.is_some() {
            return skip("skip_draft");
        }
        let current = |s: &Self| -> Result<bool> {
            Ok(
                s.publication_hint(&parent.identity, &parent.remote_version, None)?
                    .as_ref()
                    == Some(hint),
            )
        };
        if !current(self)? {
            return Err("Stale memo comparison input.".into());
        }
        let [action] = queue.as_slice() else {
            return skip("skip_batch");
        };
        if self.status()?.revision != cut {
            return skip("skip_partial");
        }
        let owners = &parent.writers.confirmed;
        let Some(id) = action.plain_memo(owners) else {
            return skip("skip_operation");
        };
        let durable = through(&self.connection, cut)?;
        if !self.matches_sync_binding(parent)? || durable != *queue {
            return Err("Changed comparison parent or queue.".into());
        }
        // Existing storage has no verified row/writer index. Charge the full
        // decode, validation and target search outside the limited calculation.
        let base = &parent.base;
        let usage = verified_usage(base)?;
        let Some(row) = base.transactions.iter().find(|t| t.id == id) else {
            return skip("skip_missing");
        };
        if row.transfer_account_id.is_some()
            || row.splits.len() != 1
            || crate::ledger::transfer(&row.splits[0]).is_some()
            || !row.extra.is_empty()
            || !row.splits[0].extra.is_empty()
        {
            return skip("skip_complex_row");
        }
        drop(setup);

        let limited = span("limited_calculation");
        // Only after exact operation and lifetime admission is it safe to
        // run the normal interpreter on a projection. Include all inherited
        // owners and displaced descendants, even for same-text writes.
        let dependencies = action.observed(owners);
        count("writer_dependencies", dependencies.len());
        let small = register::projection(base, vec![row.clone()]);
        let Recorded {
            next,
            frozen: execution,
            page,
            ..
        } = Self::record_page(&small, &dependencies, queue, true, None)?;
        let page = page.ok_or("Missing limited effects.")?;
        let replay = RegisterPage::parse(vec![page.clone()], base.schema_version)?
            .ok_or("Unexpected structural memo effect.")?;
        if replay.ids.iter().any(|target| target != id) {
            return Err("Unexpected memo write set.".into());
        }
        let applied = replay
            .apply(base, vec![row.clone()], usage, None)?
            .ok_or("Invalid limited recipient replay.")?;
        if applied.after != next
            || applied.usage != usage
            || next.schema_version != base.schema_version
        {
            return Err("Limited execution and recipient disagree.".into());
        }
        let mut checked = dependencies;
        // Replay the writer mutations independently on both the dependency
        // set and the untouched full map in the audit below.
        let changes = serde_json::to_value(&applied.writers).map_err(error)?;
        applied.writers.apply(&mut checked);
        if execution.writers != checked {
            return Err("Limited writer replay disagrees.".into());
        }
        let proof_input = serde_json::to_value(&durable[0]).map_err(error)?;
        drop(limited);

        let _audit = span("full_comparison");
        count("audit_clone_rows", base.transactions.len());
        let mut budget = base.clone();
        applied.patch.apply(&mut budget);
        let mut writers = owners.clone();
        serde_json::from_value::<WriterChanges>(changes)
            .map_err(error)?
            .apply(&mut writers);
        let notices = |result: &FrozenExecution, after: &Budget| {
            result
                .results
                .iter()
                .filter_map(|r| action.lost_note(&r.trace, [after, base]))
                .collect::<Vec<_>>()
        };
        let (saved, _) = self.publication_view()?;
        if reference.page() != delta.then_some(&page)
            || reference.budget() != &budget
            || saved.as_ref() != &budget
            || reference.writers() != &writers
            || serde_json::to_value(&execution.results).map_err(error)?
                != serde_json::to_value(&frozen.results).map_err(error)?
            || notices(&execution, &budget) != notices(frozen, reference.budget())
        {
            return Err("Limited memo differs from full publication or saved state.".into());
        }
        if !current(self)? {
            return Err("Memo input changed during comparison.".into());
        }
        count("compared", 1);
        Ok(Some(MemoComparison {
            budget,
            writers,
            page,
            action: proof_input,
        }))
    }
}
