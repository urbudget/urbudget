//! Cross-record checks for transactions entered independently on two devices.
use super::*;

// These IDs are already scoped to the bank account. Never compare the entire
// bankImportIds list: it also contains shared receipt groups and batch aliases.
fn claims(b: &Budget) -> Result<BTreeMap<String, BTreeSet<&str>>, String> {
    let mut owners = BTreeMap::<String, BTreeSet<&str>>::new();
    for t in &b.transactions {
        if t.id.starts_with("bank:manual:") {
            continue;
        }
        let mut claim = |key: &str| {
            owners.entry(key.to_owned()).or_default().insert(&t.id);
        };
        for key in crate::posting_facts::claim_rows(t)?.keys() {
            claim(key);
        }
        if t.id.starts_with("bank:") {
            claim(t.id.as_str());
        }
        for id in t
            .extra
            .get("bankImportMatches")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|m| m.values())
            .filter_map(Value::as_str)
        {
            claim(id);
        }
        for (id, key) in t
            .extra
            .get("bankImportRows")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            claim(id.as_str());
            if let Some(key) = key.as_str() {
                claim(key);
            }
        }
        for part in &t.splits {
            for id in part
                .extra
                .get("bankImportIds")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                claim(id);
            }
        }
    }
    Ok(owners)
}

/// Newly added standalone entries can be chosen independently of the rest
/// of the merge. Existing entries and linked records need a complete version.
pub(super) fn review_imports(
    cx: &mut Cx,
    base: Option<&Budget>,
    local: &Budget,
    remote: &Budget,
    merged: &mut Budget,
) -> Result<(), String> {
    let owners = claims(merged)?;
    if owners.values().all(|v| v.len() < 2) {
        return Ok(());
    }
    let left = claims(local)?;
    let right = claims(remote)?;
    // A later rebase may already include the server's current owner in
    // both snapshots. Only newly authored claims compete with that owner.
    let prior = base.map(claims).transpose()?.unwrap_or_default();
    let old: HashSet<_> = base
        .into_iter()
        .flat_map(|b| &b.transactions)
        .map(|t| &t.id)
        .collect();
    let rows: HashMap<_, _> = merged
        .transactions
        .iter()
        .map(|t| (t.id.as_str(), t))
        .collect();
    // Discarding a purchase would orphan a return and bypass overpayment
    // review. A linked pair must be resolved as a complete version.
    let reimbursed: HashSet<_> = merged
        .transactions
        .iter()
        .flat_map(|t| t.splits.iter().filter_map(crate::reimburse::link))
        .collect();
    let mut discard = HashSet::new();
    let mut unmatch = HashMap::<String, BTreeSet<String>>::new();
    let mut used = HashSet::new();
    let mut pairs = BTreeSet::new();
    for (id, set) in owners {
        let id = id.as_str();
        if set.len() < 2 || right.get(id) == Some(&set) {
            continue;
        }
        let reason = || t!("Two entries claim the same bank transaction.");
        let unique = |ids: Option<&BTreeSet<&str>>| {
            ids.filter(|x| x.len() == 1)
                .and_then(|x| x.first())
                .and_then(|id| rows.get(id).copied())
        };
        let mut pending = left.get(id).cloned().unwrap_or_default();
        if pending == set {
            if !cx.automatic { continue; }
            pending.retain(|t| !prior.get(id).is_some_and(|p| p.contains(t)));
            if pending.is_empty() { continue; }
        }
        let (Some(a), Some(b)) = (unique(Some(&pending)), unique(right.get(id))) else {
            return Err(reason());
        };
        if set.len() != 2
            || a.id == b.id
            || !set.contains(a.id.as_str())
            || !set.contains(b.id.as_str())
        {
            return Err(reason());
        }
        // Resolve ownership per imported row, including a collision on its
        // bank-provided FIT key. Leave both independently entered postings
        // and the other legs of either transfer in place.
        if cx.automatic {
            // A bank-created copy and an explicit link to the same row
            // describe one payment. Keep the independently entered record in
            // either publication order. Subsequent edits protect both rows.
            let redundant = |t: &Transaction| {
                !old.contains(&t.id)
                    && !reimbursed.contains(t.id.as_str())
                    && !t.splits.iter().any(|s| crate::reimburse::link(s).is_some())
                    && !t.extra.contains_key("scheduleId")
                    && !t.extra.contains_key("loanAllocations")
                    && crate::posting_facts::generated(t, id)
            };
            if redundant(b) {
                discard.insert(b.id.clone());
                cx.displaced(&b.id, "generated bank copy");
                continue;
            }
            if redundant(a) {
                discard.insert(a.id.clone());
                continue;
            }
            if let Some(row) = crate::posting_facts::claim_rows(b)?.get(id) {
                unmatch.entry(b.id.clone()).or_default().insert(row.clone());
                cx.displaced(&b.id, "bank ownership");
                continue;
            }
            // Pre-evidence files only have the legacy indexes.
            let matches = b.extra.get("bankImportMatches").and_then(Value::as_object);
            let mut evidence = matches
                .into_iter()
                .flat_map(|m| m.values())
                .filter_map(Value::as_str)
                .chain(b.splits.iter().flat_map(|s| {
                    s.extra
                        .get("bankImportIds")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                }));
            if let Some(row) = evidence.find(|&row| {
                row == id
                    || b.extra
                        .get("bankImportRows")
                        .and_then(|m| m.get(row))
                        .is_some_and(|v| v == id)
            }) {
                unmatch.entry(b.id.clone()).or_default().insert(row.into());
                cx.displaced(&b.id, "bank ownership");
                continue;
            }
        }
        if !pairs.insert((&a.id, &b.id)) {
            continue;
        }
        for t in [a, b] {
            if reimbursed.contains(t.id.as_str())
                || t.splits.iter().any(|s| crate::reimburse::link(s).is_some())
                || (old.contains(&t.id)
                    && !(cx.automatic && t.id == a.id && b.id.starts_with("bank:")))
                || !used.insert(&t.id)
                || t.transfer_account_id.is_some()
                || t.extra.contains_key("scheduleId")
                || t.extra.contains_key("loanAllocations")
                || t.splits
                    .iter()
                    .any(|s| crate::ledger::transfer(s).is_some())
            {
                return Err(reason());
            }
        }
        let key = format!("bankImport/{id}");
        let shown = |side, t: &Transaction| {
            let mut value = cx.money(side, Some(&json!(t.amount)), Some(&json!(t.splits)), None);
            value["account"] = json!(cx.names.account(&t.account_id));
            value["date"] = json!(t.date);
            value["status"] = json!(t.status);
            value["payee"] = json!(t.payee);
            value
        };
        let conflict = Conflict {
            fingerprint: fingerprint(&key, &json!([a, b])),
            key,
            kind: "transaction",
            field: Some("amount".into()),
            label: format!("{} · {}", a.payee, reason()),
            about: json!({"date":a.date,"account":cx.names.account(&a.account_id),"amount":a.amount}),
            local: shown(Side::Local, a),
            remote: shown(Side::Remote, b),
        };
        discard.insert(if cx.pick(conflict) == Side::Remote {
            a.id.clone()
        } else {
            b.id.clone()
        });
    }
    for t in &mut merged.transactions {
        let Some(ids) = unmatch.get(&t.id) else {
            continue;
        };
        for id in ids {
            if crate::posting_facts::revoke(t, id)? {
                continue;
            }
            let original = t.json();
            let pending = local
                .transactions
                .iter()
                .find(|x| x.id == t.id)
                .map(|x| x.json());
            let mut updated = original.clone();
            if !edits::unmatch(
                &mut updated,
                &original,
                pending.as_ref().unwrap_or(&original),
                id,
            ) {
                return Err(t!("Two entries claim the same bank transaction."));
            }
            *t = Transaction::parse(&t.id, updated)?;
        }
    }
    merged.transactions.retain(|t| !discard.contains(&t.id));
    Ok(())
}
