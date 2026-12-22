//! Historical review fixtures only. Production sync uses the action interpreter.
use super::*;
/// Merges this device's budget and the cloud's against the version both last synced, if known.
/// All three are without heavy extras.
pub fn merge(
    base: Option<&Budget>,
    local: &Budget,
    remote: &Budget,
    choices: &Choices,
) -> Result<Merged, String> {
    historical_projection(base, local, remote, choices, None)
}

/// V2 conflict answers are valid only while the actual underlying inputs remain unchanged.
/// Account/incarnation/version guards are additionally enforced by the service command.
pub fn merge_reviewed(
    base: Option<&Budget>,
    local: &Budget,
    remote: &Budget,
    choices: &ReviewedChoices,
) -> Result<Merged, String> {
    historical_projection(base, local, remote, &Choices::new(), Some(choices))
}

fn historical_projection(
    base: Option<&Budget>,
    local: &Budget,
    remote: &Budget,
    choices: &Choices,
    reviewed: Option<&ReviewedChoices>,
) -> Result<Merged, String> {
    if local == remote {
        return Ok(Merged {
            superseded_remote: false,
            displaced: BTreeSet::new(),
            budget: local.clone(),
            conflicts: vec![],
            notes: vec![],
            recovery: vec![],
        });
    }
    let (original_local, original_remote) = (local, remote);
    let mut cx = Cx {
        automatic: false,
        incoming: None,
        displaced: BTreeSet::new(),
        record: "budget".into(),
        choices,
        reviewed,
        answered: vec![],
        names: Names::new(base, local, remote),
        conflicts: vec![],
        notes: vec![],
        losses: vec![],
        definitions: Default::default(),
        added: HashMap::new(),
    };
    let original_base = base;
    let (ancestor, pending, accepted) = dependencies::payments(&mut cx, base, local, remote);
    let (base, local, remote) = (ancestor.as_deref(), pending.as_ref(), accepted.as_ref());
    // A category's loan funding membership is chosen as a whole before any record merges.
    let aligned = funding::membership(&mut cx, base, local, remote);
    let (local, remote) = match &aligned {
        Some((l, r)) => (l, r),
        None => (local, remote),
    };
    let name = scalar(
        &mut cx,
        "name",
        &local.name,
        base.map(|b| b.name.as_str()),
        &local.name,
        &remote.name,
    );
    let currency = scalar(
        &mut cx,
        "currency",
        &local.name,
        base.map(|b| b.currency.as_str()),
        &local.currency,
        &remote.currency,
    );
    let (assignments, history) = monetary(&mut cx, base, local, remote)?;
    let mut extra = extras(&mut cx, base, local, remote)?;
    cx.definitions = crate::subcategories::Index::from_list(
        extra
            .get(crate::subcategories::KEY)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| serde_json::from_value(d.clone()).ok())
            .collect(),
    );
    if let Some(history) = history {
        extra.insert("moneyMoves".into(), history);
    }
    let mut budget = Budget {
        schema_version: local.schema_version.max(remote.schema_version),
        name,
        currency,
        accounts: merge_list(
            &mut cx,
            &ACCOUNT,
            base.map(|b| &b.accounts[..]),
            &local.accounts,
            &remote.accounts,
            |_| None,
            |_, _| None,
        )?,
        categories: merge_list(
            &mut cx,
            &CATEGORY,
            base.map(|b| &b.categories[..]),
            &local.categories,
            &remote.categories,
            |_| None,
            |_, _| None,
        )?,
        transactions: merge_list(
            &mut cx,
            &TRANSACTION,
            base.map(|b| &b.transactions[..]),
            &local.transactions,
            &remote.transactions,
            |t| posted(base, t),
            |t, without| {
                removed_occurrence(
                    base,
                    if without == Side::Remote {
                        remote
                    } else {
                        local
                    },
                    t,
                )
            },
        )?,
        assignments,
        extra,
    };
    dependencies::repayments(&mut cx, base, local, remote, &mut budget);
    restore(&mut cx, &mut budget, local, remote);
    periods::coverage(&mut cx, base, local, remote, &mut budget);
    crate::forecast_treatment::after_merge(
        &mut budget.categories,
        &local.categories,
        &remote.categories,
        &mut cx.notes,
    );
    // A broker account's balance follows the holdings that won and the deposits both sides
    // entered, whichever side wrote its market changes last.
    for held in crate::investments::read(&budget) {
        crate::investments::revalue(&mut budget, &held.account_id)?;
    }
    // Preserve the chosen representation exactly on one-sided updates after reference repair.
    // Regrouping assignment order or adding an empty history is not a user edit to echo-upload.
    if cx.conflicts.is_empty() && cx.notes.is_empty() && cx.losses.is_empty() {
        if base == Some(local) {
            budget = remote.clone();
        } else if base == Some(remote) {
            budget = local.clone();
        }
    }
    // Distinct feature additions on two plain copies meet at the schema both need. Whatever the
    // result, it never says less than the newer of the two versions (plan 5.2: no downgrade
    // through a merge). At the newest schema already, the content can't raise it.
    let floor = |budget: &Budget| {
        let at = crate::format::floor(
            original_local
                .schema_version
                .max(original_remote.schema_version),
            budget.schema_version,
            crate::format::DEFAULT_BUDGET_SCHEMA,
        );
        if at >= crate::format::MAX_BUDGET_SCHEMA {
            at
        } else {
            at.max(crate::format::required_schema(budget))
        }
    };
    budget.schema_version = floor(&budget);
    if cx.conflicts.is_empty() {
        let validation = financial_review::finish(
            &mut cx,
            original_base,
            [original_local, original_remote],
            &mut budget,
        );
        if let Err(error) = validation {
            let (local, remote) = (original_local, original_remote);
            // Valid inputs can violate a cross-record invariant only after combining. Keep both
            // versions reviewable instead of permanently failing every future sync attempt.
            crate::domain::validate(local)?;
            crate::domain::validate(remote)?;
            // The repaired combination is being discarded, so its preservation notes and the
            // labels it settled no longer describe the selected complete version.
            cx.notes.clear();
            cx.losses.clear();
            cx.conflicts.clear();
            let key = "budget/validation";
            let shown = |b: &Budget| json!({"name":b.name,"accounts":b.accounts.len(),"categories":b.categories.len(),"transactions":b.transactions.len(),"reason":t!("The two versions couldn't be combined: {error}", error = error)});
            let conflict = Conflict {
                key: key.into(),
                fingerprint: fingerprint(key, &json!([base, local, remote])),
                kind: "budget",
                label: local.name.clone(),
                about: json!({"validation":error,"wholeBudget":true}),
                field: Some("budgetVersion".into()),
                local: shown(local),
                remote: shown(remote),
            };
            budget = if cx.pick(conflict) == Side::Remote {
                remote.clone()
            } else {
                local.clone()
            };
            // The version kept whole keeps the floor too: this device's plain copy chosen over an
            // upgraded cloud copy is saved and uploaded at the cloud's schema.
            budget.schema_version = floor(&budget);
        }
    }
    // Replay earlier decisions to reach the same question. A whole-budget
    // choice is meaningful only inside the validation failure that asked it.
    if !cx.conflicts.is_empty() {
        cx.conflicts.extend(cx.answered);
    }
    Ok(Merged {
        superseded_remote: !cx.displaced.is_empty(),
        displaced: cx.displaced,
        budget,
        conflicts: cx.conflicts,
        notes: cx.notes,
        recovery: cx.losses,
    })
}
