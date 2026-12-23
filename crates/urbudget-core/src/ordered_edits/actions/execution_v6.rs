//! Historical conflict resolution for action versions 1 through 6.
//! Used for older queues and a changed parent. New command validation
//! belongs to the author. Keep these transitions stable across upgrades.
use super::*;

pub(super) fn apply(
    b: &mut Budget,
    writers: &Writers,
    operation: Operation,
    version: u8,
    written: &mut BTreeSet<String>,
    index: &mut HashMap<String, usize>,
    displaced: &mut BTreeSet<(String, &'static str)>,
    scope: &recording::Scope,
) -> Result<Option<&'static str>> {
    let mut action = match operation {
        Operation::Records(rows) => *rows,
        Operation::ReplaceCategory { request, schema } => {
            let Some(mut next) = request.execute(b, version)? else {
                return Ok(Some("category replacement unavailable"));
            };
            next.assignments
                .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
            crate::format::raise_to_floor(
                &mut next,
                schema.unwrap_or(b.schema_version).max(b.schema_version),
            );
            // A replacement can affect references added since it was authored.
            // Own exactly the changed references, cells and history on this base.
            written.extend(Action::record(b, &next)?.paths());
            *b = next;
            index.clear();
            return Ok(None);
        }
    };
    if !action.same_lifetimes(writers) {
        return Ok(Some("posting replaced"));
    }
    if let Some(link) = action.bank.take() {
        return link.execute(b, written);
    }
    if version >= DECISIONS && !action.valid_settings(b) {
        return Ok(Some("number format changed"));
    }
    action.resolve_structural(b, writers)?;
    if version >= DECISIONS && !action.after_delete.is_empty() {
        for t in action.patch.transactions.iter().flat_map(|r| &r.upsert) {
            if action
                .after_delete
                .contains_key(&owners::child("transactions", &t.id))
            {
                written.insert(decisions::lifetime(&t.id));
            }
        }
    }
    let mut claims = Vec::new();
    let mut staged = BTreeMap::new();
    // v1/v2 inferred ownership from the original request. Current writes
    // start empty and accumulate only accepted fields and side effects.
    let mut effects = if version < 3 {
        action.clone()
    } else {
        RowWrites::default()
    };
    if !action.transactions.is_empty() && index.is_empty() {
        index.extend(
            b.transactions
                .iter()
                .enumerate()
                .map(|(n, t)| (t.id.clone(), n)),
        );
    }
    for (id, fields) in std::mem::take(&mut action.transactions) {
        let Some(&n) = index.get(&id) else {
            effects.transactions.remove(&id);
            effects.legs.remove(&id);
            continue;
        };
        let prior = &b.transactions[n];
        let mut next = prior.clone();
        let guards = action.legs.remove(&id).unwrap_or_default();
        let Some((added, accepted, evidence)) = write_posting(&mut next, fields, guards, version)?
        else {
            return Ok(Some("posting route changed"));
        };
        for key in added {
            claims.push((id.clone(), key));
        }
        // A valid endpoint change and a valid conversion can compose into
        // an invalid route. Keep the preceding posting intact in that case.
        if version >= 4 && next.splits.is_empty() {
            if let Some(to) = &next.transfer_account_id {
                let on_budget = |id: &str| {
                    b.accounts
                        .iter()
                        .chain(action.required_accounts.iter())
                        .find(|account| account.id == id)
                        .map(|account| account.on_budget())
                };
                if matches!((on_budget(&next.account_id), on_budget(to)), (Some(x), Some(y)) if x != y)
                {
                    return Ok(Some("posting route changed"));
                }
            }
        }
        if version >= 4
            && next.transfer_account_id.is_some()
            && next
                .splits
                .iter()
                .any(|s| crate::ledger::transfer(s).is_some())
        {
            return Ok(Some("posting form changed"));
        }
        if next.transfer_account_id.is_none() && next.splits.is_empty() && !prior.splits.is_empty()
        {
            return Ok(Some("last required split"));
        }
        if next.splits.len() > 100 && prior.splits.len() <= 100 {
            return Ok(Some("split capacity"));
        }
        if version >= 3 {
            // Keep explicit writes that passed the guards, even if another
            // device already set that value. Also own derived changes.
            effects.transactions.insert(id.clone(), accepted);
            if !evidence.is_empty() {
                effects.legs.entry(id.clone()).or_default().evidence = evidence;
            }
            if *prior != next {
                let (fields, legs) = posting(prior, &next)?;
                let mut derived = RowWrites::default();
                derived.transactions.insert(id.clone(), fields);
                derived.legs.insert(id.clone(), legs);
                written.extend(derived.paths());
            }
        } else if *prior != next {
            let (writes, legs) = posting(prior, &next)?;
            effects.transactions.insert(id.clone(), writes);
            effects.legs.insert(id.clone(), legs);
        } else if effects.legs.get(&id).is_some_and(|l| {
            !l.status.is_empty() || l.reconciliation.is_some() || !l.evidence.is_empty()
        }) {
            effects.transactions.remove(&id);
            effects.legs.remove(&id);
        }
        staged.insert(id, next);
    }
    let exists = |id: &str| {
        b.categories.iter().any(|c| c.id == id)
            || action
                .patch
                .categories
                .iter()
                .flat_map(|c| &c.upsert)
                .any(|c| c.id == id)
    };
    if action
        .patch
        .assignments
        .iter()
        .flat_map(|c| &c.upsert)
        .any(|a| !exists(&a.category_id))
    {
        return Ok(Some("retired category"));
    }
    let deletes = |rows: Option<&Vec<String>>| rows.is_some_and(|ids| !ids.is_empty());
    let scheduled = if deletes(action.patch.accounts.as_ref().map(|c| &c.delete))
        || deletes(action.patch.categories.as_ref().map(|c| &c.delete))
    {
        schedules::others(b, &action.extras)?
    } else {
        vec![]
    };
    // Evaluate deletions against the proposed membership of the entire
    // save, including removals later in the same command.
    let removed = |id: &String| {
        action
            .patch
            .transactions
            .as_ref()
            .is_some_and(|rows| rows.delete.contains(id))
    };
    if let Some(accounts) = action
        .patch
        .accounts
        .as_ref()
        .filter(|c| !c.delete.is_empty())
    {
        let used = b
            .transactions
            .iter()
            .filter(|t| !removed(&t.id))
            .map(|t| staged.get(&t.id).unwrap_or(t))
            .chain(action.patch.transactions.iter().flat_map(|r| &r.upsert))
            .flat_map(accounts_used)
            .chain(scheduled.iter().flat_map(|s| accounts_used(&s.transaction)));
        let retiring: BTreeSet<_> = accounts.delete.iter().map(String::as_str).collect();
        if used.into_iter().any(|id| retiring.contains(id)) {
            return Ok(Some("account still referenced"));
        }
    }
    let in_use = |id: &String| {
        b.transactions
            .iter()
            .filter(|t| !removed(&t.id))
            .map(|t| staged.get(&t.id).unwrap_or(t))
            .chain(action.patch.transactions.iter().flat_map(|r| &r.upsert))
            .flat_map(|t| &t.splits)
            .chain(scheduled.iter().flat_map(|s| &s.transaction.splits))
            .any(|l| l.category_id.as_ref() == Some(id))
            || b.assignments.iter().any(|row| {
                &row.category_id == id
                    && !action
                        .patch
                        .assignments
                        .iter()
                        .flat_map(|r| &r.delete)
                        .any(|k| &k.category_id == id && k.month == row.month)
            })
    };
    if action
        .patch
        .categories
        .iter()
        .flat_map(|c| &c.delete)
        .any(in_use)
    {
        return Ok(Some("category still referenced"));
    }
    // Funding commands are explicit, including sums that happen to be equal.
    // Stage the command after applying structural inserts where necessary.
    if action
        .funding
        .iter()
        .flat_map(|f| f.targets())
        .any(|(_, id)| !exists(id))
    {
        return Ok(Some("retired funding target"));
    }
    let templates = schedules::apply(b, &mut action.extras, version)?;
    let own_schedules = action.extras.remove("schedules");
    // Only supply definitions still required by an actual resulting posting.
    // A stale edit to a removed transaction must never recreate its account.
    let posting_rows = || {
        staged
            .values()
            .chain(action.patch.transactions.iter().flat_map(|r| &r.upsert))
            .chain(&templates)
    };
    for account in std::mem::take(&mut action.required_accounts) {
        if !b.accounts.iter().any(|c| c.id == account.id)
            && posting_rows()
                .flat_map(accounts_used)
                .any(|id| id == account.id)
        {
            effects
                .patch
                .accounts
                .get_or_insert_with(|| Collection {
                    upsert: vec![],
                    delete: vec![],
                    order: None,
                })
                .upsert
                .push(account.clone());
            b.accounts.push(account);
        }
    }
    for category in std::mem::take(&mut action.required_categories) {
        let payment_needed = category.payment_account().is_some_and(|id| {
            posting_rows()
                .flat_map(accounts_used)
                .any(|account| account == id)
                && !b.categories.iter().any(|c| c.payment_account() == Some(id))
                && !action
                    .patch
                    .categories
                    .iter()
                    .flat_map(|r| &r.upsert)
                    .any(|c| c.payment_account() == Some(id))
        });
        if !b.categories.iter().any(|c| c.id == category.id)
            && (payment_needed
                || posting_rows()
                    .flat_map(|t| &t.splits)
                    .any(|s| s.category_id.as_ref() == Some(&category.id)))
        {
            effects
                .patch
                .categories
                .get_or_insert_with(|| Collection {
                    upsert: vec![],
                    delete: vec![],
                    order: None,
                })
                .upsert
                .push(category.clone());
            b.categories.push(category);
        }
    }
    if rules::replace_installments(b, &action.installments, displaced) {
        index.clear();
    }
    for expense in std::mem::take(&mut action.required_expenses) {
        if !b.transactions.iter().any(|t| t.id == expense.id) {
            if version >= 4 {
                written.insert(owners::child("transactions", &expense.id));
            }
            b.transactions.push(expense);
            index.clear();
        }
    }
    if let Some(change) = &mut action.patch.transactions {
        if !change.delete.is_empty() && !action.unlinked_deletes.is_empty() {
            let requested = change
                .delete
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>();
            let linked = linked_expenses(
                b.transactions
                    .iter()
                    .filter(|t| !requested.contains(t.id.as_str()))
                    .map(|t| staged.get(&t.id).unwrap_or(t)),
            );
            change.delete.retain(|id| {
                !action.unlinked_deletes.contains(id) || !linked.contains(id.as_str())
            });
        }
        if let Some(legacy) = &mut effects.patch.transactions {
            legacy.delete.clone_from(&change.delete);
        }
        for t in &change.upsert {
            for id in legacy::claims(t)?.into_values() {
                claims.push((t.id.clone(), id));
            }
        }
    }
    rules::payment_links(b, &action.patch, displaced);
    if version == 1 {
        rules::assignments(b, &action.patch, &action.assignment_guards, displaced);
    }
    change_records(&mut b.accounts, &mut action.accounts, version)?;
    change_records(&mut b.categories, &mut action.categories, version)?;
    rules::distinct_payees(b, &mut action.extras);
    update(&mut b.extra, &mut action.extras, version)?;
    action
        .extras
        .extend(own_schedules.map(|write| ("schedules".to_owned(), write)));
    if version >= DECISIONS
        && action.extras.contains_key("flagNames")
        && b.extra
            .get("flagNames")
            .and_then(Value::as_object)
            .is_some_and(Map::is_empty)
    {
        b.extra.remove("flagNames");
    }
    if version >= 3 {
        // These collections have been narrowed in place. All transaction
        // writes were consumed above, so only structural rows remain here.
        action.legs.clear();
        written.extend(action.paths());
    }
    for (id, t) in staged {
        if let Some(&n) = index.get(&id) {
            b.transactions[n] = t;
        } else if let Some(row) = b.transactions.iter_mut().find(|r| r.id == id) {
            *row = t;
        }
    }
    let postings = action.patch.transactions.is_some() || !effects.transactions.is_empty();
    if action.patch.transactions.is_some() {
        index.clear();
    }
    let assignments = action.patch.assignments.is_some() || !action.funding.is_empty();
    let has_schema = action.patch.schema_version.is_some();
    let movements = action
        .movement
        .take()
        .into_iter()
        .chain(action.compensations)
        .map(|row| -> Result<_> {
            let month = row["month"]
                .as_str()
                .ok_or("Invalid movement month")?
                .to_owned();
            let prior = crate::workflows::assigned_in(b, &month);
            Ok((row, month, prior))
        })
        .collect::<Result<Vec<_>>>()?;
    action.patch.apply(b);
    if !crate::commands::Funding::apply_all(b, &action.funding)? {
        return Err("Missing funding target after structural writes".into());
    }
    for (mut row, month, prior) in movements {
        let changes = crate::workflows::movement_changes(b, &month, &prior);
        // Quick Assign can explicitly approve an unchanged allocation.
        // Retain that approval even when this parent needs zero cents.
        if !changes.is_empty() || row["kind"] == "quickAssign" {
            row["changes"] = Value::Array(changes);
            let id = row["operationId"]
                .as_str()
                .ok_or("Missing movement identity")?;
            let moves = b
                .extra
                .entry("moneyMoves")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or("Invalid movement history")?;
            if !moves.iter().any(|r| r["operationId"] == id) {
                written.insert(owners::child("extras/moneyMoves", id));
                // Appending elsewhere cannot block a guarded reversal.
                moves.push(row);
            }
        }
    }
    if assignments {
        b.assignments
            .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
    }
    rules::apply_funding(
        b,
        if version >= 3 {
            &action.categories
        } else {
            &effects.categories
        },
    );
    if scope.is_local() {
        written.extend(effects.paths());
        return Ok(written.is_empty().then_some("target unavailable"));
    }
    if postings {
        let prior = b.transactions.len();
        ownership(b, &claims, displaced)?;
        if prior != b.transactions.len() {
            index.clear();
        }
        facts::resume(b)?;
    }
    let floor = b.schema_version;
    crate::format::raise_to_floor(b, floor);
    written.extend(effects.paths());
    Ok((version >= 3 && written.is_empty() && !has_schema).then_some("target unavailable"))
}
