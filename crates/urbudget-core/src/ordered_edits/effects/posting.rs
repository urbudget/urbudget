//! A single existing register row, with complete local ownership and an
//! independently checked recipient replay. Used only by qualification.
use super::*;
use crate::{
    audience::{self, View},
    domain::{Cleared, Transaction, Usage},
    store::PostingField,
    sync_storage::OwnRecord,
    test_support::sync_metrics::span,
};

pub(crate) fn project(saved: &Budget, index: usize) -> Budget {
    register::projection(saved, vec![saved.transactions[index].clone()])
}

pub(crate) fn target(patch: &Patch) -> Option<&Transaction> {
    let t = patch.transactions.as_ref()?;
    let [row] = t.upsert.as_slice() else {
        return None;
    };
    if !t.delete.is_empty()
        || t.order.is_some()
        || patch.name.is_some()
        || patch.schema_version.is_some()
        || patch.currency.is_some()
        || patch.accounts.is_some()
        || patch.categories.is_some()
        || patch.assignments.is_some()
        || patch.extras.is_some()
    {
        return None;
    }
    Some(row)
}

// Only a manual source decision the regular status editor could have
// produced. An explicit un-clear can create posting evidence. Reconstruct
// it from scratch so a preexisting import or lock cannot be mistaken for it.
fn manual(old: &Transaction, new: &Transaction, schema: u32) -> Result<bool> {
    if old.status == new.status || [old.status, new.status].contains(&Cleared::Reconciled) {
        return Ok(false);
    }
    let mut plain = old.clone();
    plain.extra.clear();
    crate::posting_facts::manual(&mut plain, &old.account_id, Cleared::Uncleared, schema)?;
    crate::posting_facts::manual(&mut plain, &old.account_id, old.status, schema)?;
    if !old.extra.is_empty() && &plain != old {
        return Ok(false);
    }
    let mut expected = old.clone();
    crate::posting_facts::manual(&mut expected, &old.account_id, new.status, schema)?;
    expected.status = new.status;
    Ok(&expected == new)
}

pub(crate) fn classify(
    before: &Budget,
    patch: &Patch,
    action: &Action,
    owners: &Writers,
    shared: bool,
) -> Result<Option<PostingField>> {
    let [row] = before.transactions.as_slice() else {
        return Ok(None);
    };
    let Some(next) = target(patch) else {
        return Ok(None);
    };
    if row.id != next.id
        || row.transfer_account_id.is_some()
        || row.transfer_status.is_some()
        || row.splits.len() != 1
        || crate::ledger::transfer(&row.splits[0]).is_some()
        || !row.splits[0].extra.is_empty()
    {
        return Ok(None);
    }
    use PostingField::*;
    if action.plain_memo(owners) == Some(row.id.as_str()) {
        let mut changed = row.clone();
        changed.memo.clone_from(&next.memo);
        if &changed == next && (shared || row.extra.is_empty()) {
            return Ok(Some(Memo));
        }
    }
    if shared {
        return Ok(None);
    }
    if row.extra.is_empty() && action.matches_posting(Payee, row, next, owners) {
        return Ok(Some(Payee));
    }
    if manual(row, next, before.schema_version)?
        && action.matches_posting(Status, row, next, owners)
    {
        return Ok(Some(Status));
    }
    Ok(None)
}

pub(crate) fn resolve(
    before: &Budget,
    patch: &Patch,
    usage: Usage,
    owners: &Writers,
    action: &Action,
    view: Option<&View>,
) -> Result<Option<(FrozenExecution, WriterChanges, Value)>> {
    let Some(_) = classify(before, patch, action, owners, view.is_some())? else {
        return Ok(None);
    };
    let row = &before.transactions[0];
    let mut dependencies = action.observed(owners);
    let Recorded {
        next,
        mut frozen,
        page,
        ..
    } = Store::record_page(
        before,
        &dependencies,
        std::slice::from_ref(action),
        true,
        None,
    )?;
    let Some(page) = page else { return Ok(None) };
    let parse = || RegisterPage::parse(vec![page.clone()], before.schema_version);
    let Some(plan) = parse()? else {
        return Ok(None);
    };
    if plan.ids.iter().any(|key| key != &row.id) {
        return Ok(None);
    }
    let Some(applied) = plan.apply(before, vec![row.clone()], usage, None)? else {
        return Ok(None);
    };
    if let Some(view) = view {
        // Construct the wire page independently. This whitelist admits
        // only public writes whose page is identical under filtering.
        // record_page also checks replay against the recipient's parent,
        // budget and writers. Never use that replay for local promotion.
        let visible = Store::record_page(
            before,
            &dependencies,
            std::slice::from_ref(action),
            true,
            Some(view),
        )?;
        if visible.page.as_ref() != Some(&page)
            || visible.next != next
            || visible.frozen.writers != frozen.writers
            || serde_json::to_value(&visible.frozen.results).map_err(error)?
                != serde_json::to_value(&frozen.results).map_err(error)?
        {
            return Ok(None);
        }
        let own = {
            let _time = span("posting_personal");
            let known = view.personal(before);
            if audience::settle(view, &known, before, &next) != known {
                return Ok(None);
            }
            OwnRecord {
                stamp: 0,
                known,
                view: view.clone(),
            }
        };
        let _time = span("posting_join");
        let Some(recipient) = parse()? else {
            return Ok(None);
        };
        let Some(receiver) = recipient.apply(before, vec![row.clone()], usage, Some(&own))? else {
            return Ok(None);
        };
        let mut joined = dependencies.clone();
        receiver.writers.apply(&mut joined);
        if receiver.after != next || receiver.usage != usage || joined != frozen.writers {
            return Ok(None);
        }
    }
    // Same-value text saves can have an empty recipient patch. Check
    // the exact resulting row, usage and owners, including displaced paths.
    let mut saved = before.clone();
    patch.clone().apply(&mut saved);
    applied.writers.clone().apply(&mut dependencies);
    if applied.after != next
        || saved != next
        || applied.usage != usage
        || dependencies != frozen.writers
        || frozen.needs_before()
    {
        return Err("Frozen posting differs from its saved result.".into());
    }
    frozen.writers.clear();
    Ok(Some((frozen, applied.writers, page)))
}
