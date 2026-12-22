//! Resolve financial dependencies before the final, read-only validation.
use super::*;
use crate::{domain::Cleared, financial};

pub(super) fn finish(
    cx: &mut Cx,
    base: Option<&Budget>,
    sides: [&Budget; 2],
    out: &mut Budget,
) -> Result<(), String> {
    let [l, r] = sides;
    if base != Some(l) && base != Some(r) {
        ledger_review::review_imports(cx, base, l, r, out)?;
        // Exact bank claims are handled above. Two different bank rows
        // with compatible dates and amounts are not proof of one transfer.
        // Keep both posted rows, including large groups with many candidates.
        if !cx.automatic {
            transfers(cx, base, sides, out)?;
        }
        // A second independently recorded deposit remains a real posting
        // even when their total exceeds the original reimbursable expense.
        if !cx.automatic {
            review_repayments(cx, base, l, r, out)?;
        }
        // A confirmed adjustment is an ordinary posting. A backdated
        // transaction must never silently reverse that posting.
        if !cx.automatic && cx.conflicts.is_empty() {
            review_adjustments(cx, base, sides, out)?;
        }
    }
    // A provisional choice is not a save candidate.
    if !cx.conflicts.is_empty() {
        return Ok(());
    }
    financial::merged(base, sides, out)?;
    // Live balances are reported from the saved result on every recipient.
    // Do not persist old review instructions or a stale reconciliation note.
    if cx.automatic {
        return Ok(());
    }
    // Sync is no stricter than a local edit. A local edit may leave a month short or change what
    // was reconciled, so a combination that does either is kept, with a note.
    for month in financial::new_shortfalls(base, sides, out)?.keys() {
        let month = month_name(month);
        cx.notes.push(t!(
            "Combining both devices' changes left {month} short. Check that month's budget.",
            month
        ));
    }
    if base != Some(l) && base != Some(r) {
        let [left, right, after] = [l, r, &*out].map(crate::ledger::reconciled);
        for a in &out.accounts {
            let now = after.get(&a.id);
            let differs =
                |side: &HashMap<String, i64>| side.get(&a.id).is_some_and(|n| Some(n) != now);
            if differs(&left) && differs(&right) {
                cx.notes.push(t!("Combining both devices' entries changed what is reconciled in “{name}”. Check it the next time you reconcile.", name = a.name));
            }
        }
    }
    Ok(())
}

/// A generated adjustment records the cleared balance at a statement cutoff.
/// Only examine new, unmodified adjustment records from one side. Ordinary
/// purchases (even equal amounts on the same day) are never candidates.
fn review_adjustments(
    cx: &mut Cx,
    base: Option<&Budget>,
    sides: [&Budget; 2],
    out: &mut Budget,
) -> Result<(), String> {
    let Some(base) = base else { return Ok(()) };
    let old: HashSet<_> = base.transactions.iter().map(|t| &t.id).collect();
    let source = sides.map(|b| {
        b.transactions
            .iter()
            .map(|t| (&t.id, t))
            .collect::<HashMap<_, _>>()
    });
    let mut adjustments = vec![];
    for tx in &out.transactions {
        let Some(r) = tx.extra.get("reconciliation") else {
            continue;
        };
        let (Some(before), Some(balance)) = (r["before"].as_i64(), r["balance"].as_i64()) else {
            continue;
        };
        if old.contains(&tx.id)
            || r["accountId"] != tx.account_id
            || r["date"] != tx.date
            || balance.checked_sub(before) != Some(tx.amount)
            || tx.status != Cleared::Reconciled
            || tx.transfer_account_id.is_some()
            || tx.splits.len() != 1
            || tx.splits[0].category_id.is_some()
            || tx.payee != "Reconciliation adjustment"
        {
            continue;
        }
        let side = match (source[0].get(&tx.id), source[1].get(&tx.id)) {
            (Some(t), None) if *t == tx => 0,
            (None, Some(t)) if *t == tx => 1,
            _ => continue,
        };
        adjustments.push((tx.clone(), balance, side));
    }
    adjustments.sort_by(|a, b| (&a.0.date, &a.0.id).cmp(&(&b.0.date, &b.0.id)));
    for (tx, balance, side) in adjustments {
        let dates = HashMap::from([(tx.account_id.as_str(), tx.date.as_str())]);
        let total = |b: &Budget| {
            crate::ledger::cleared_through(b, &dates)
                .get(&tx.account_id)
                .copied()
        };
        let Some(combined) = total(out) else { continue };
        if combined == balance || total(sides[side]) != Some(balance) {
            continue;
        }
        let key = format!("reconciliation/{}", tx.id);
        let account = cx.names.account(&tx.account_id);
        let date = &tx.date;
        let conflict = Conflict {
            fingerprint: fingerprint(&key, &json!([tx, combined, balance])),
            key, kind:"transaction", field:Some("amount".into()),
            label: t!("The cleared balance for “{account}” on {date} changed. Keep this reconciliation adjustment?", account, date),
            about: json!({"adjustment":true, "one":t!("Keep adjustment"), "both":t!("Remove adjustment")}),
            local: json!({"account":account,"date":date,"amount":tx.amount,"lines":[]}),
            remote: json!({"account":account,"date":date,"amount":0,"lines":[]}),
        };
        if cx.decide(conflict, &["keepAdjustment", "removeAdjustment"]) == Side::Remote {
            out.transactions.retain(|t| t.id != tx.id);
        }
        // Recompute any subsequent decision against the actual preceding answer.
        if !cx.conflicts.is_empty() {
            break;
        }
    }
    Ok(())
}

/// A posted transfer can be imported independently from either account.
/// The two bank IDs are distinct. Only consider new records exclusive to
/// opposite devices, never two equal payments already present on one device.
fn transfers(
    cx: &mut Cx,
    base: Option<&Budget>,
    [l, r]: [&Budget; 2],
    out: &mut Budget,
) -> Result<(), String> {
    use chrono::{Duration, NaiveDate};
    fn ids(b: &Budget) -> HashSet<&str> {
        b.transactions.iter().map(|t| t.id.as_str()).collect()
    }
    let (old, left, right) = (base.map(ids).unwrap_or_default(), ids(l), ids(r));
    let mut by_leg = HashMap::<(&str, &str, i64, bool), BTreeMap<NaiveDate, Vec<usize>>>::new();
    let mut pairs = vec![];
    let mut used = HashSet::new();
    let mut accepted = vec![];
    let mut unsure = BTreeSet::<(String, String)>::new();
    let window = Duration::days(crate::bank_import::MATCH_WINDOW_DAYS);
    for (i, t) in out.transactions.iter().enumerate() {
        let Some(peer) = t.transfer_account_id.as_deref() else {
            continue;
        };
        let here = left.contains(t.id.as_str());
        if here == right.contains(t.id.as_str())
            || old.contains(t.id.as_str())
            || t.id.starts_with("bank:manual:")
        {
            continue;
        }
        let matches = t.extra.get("bankImportMatches");
        if matches.and_then(|m| m.get(&t.account_id)).is_none() && !t.id.starts_with("bank:") {
            continue;
        }
        if matches.and_then(|m| m.get(peer)).is_some() {
            continue;
        }
        let day = crate::calendar::parse_date(&t.date)?;
        if let Some(days) = by_leg.get(&(peer, t.account_id.as_str(), -t.amount, !here)) {
            for &j in days
                .range(day - window..=day + window)
                .flat_map(|(_, ids)| ids)
            {
                // Linked records cannot be joined safely. Both entries stay,
                // as two imports on one device would, and the note says to check them.
                let other = &out.transactions[j];
                let simple = |tx: &Transaction| {
                    tx.splits.is_empty()
                        && !tx.extra.contains_key("scheduleId")
                        && !tx.extra.contains_key("loanAllocations")
                        && tx.transfer_status == Some(Cleared::Uncleared)
                };
                if !simple(t) || !simple(other) {
                    unsure.insert((t.account_id.clone(), peer.to_owned()));
                    continue;
                }
                // Don't consume a leg before the person has reviewed all possible matches.
                if pairs.len() >= 1024 {
                    return Err(t!(
                        "Too many possible transfer matches. Review the imports before syncing."
                    ));
                }
                pairs.push(if here { (i, j) } else { (j, i) });
            }
        }
        by_leg
            .entry((&t.account_id, peer, t.amount, here))
            .or_default()
            .entry(day)
            .or_default()
            .push(i);
    }
    for (from, to) in unsure {
        let (from, to) = (cx.names.account(&from), cx.names.account(&to));
        cx.notes.push(t!("Both devices imported what may be the same transfer between “{from}” and “{to}”. If it is, delete one of them.", from, to));
    }
    let mut remove = HashSet::new();
    for (i, j) in pairs {
        let (a, b) = (&out.transactions[i], &out.transactions[j]);
        let key = format!("transfer/{}", financial::operation_id(&json!([a.id, b.id])));
        let shown = |t: &Transaction| {
            json!({"account":cx.names.account(&t.account_id),
            "date":t.date,"amount":t.amount,"status":t.status,"lines":[]})
        };
        // The existing review protocol carries two alternatives. For this
        // question the UI names them explicitly and disables bulk answers.
        let conflict = Conflict {
            fingerprint: fingerprint(&key, &json!([a, b])),
            key,
            kind: "transaction",
            field: Some("amount".into()),
            label: t!("Are these two bank entries for the same transfer?"),
            about: json!({"transferPair":true,"one":t!("One transfer"),"both":t!("Two transfers")}),
            local: shown(a),
            remote: shown(b),
        };
        if cx.decide(conflict, &["oneTransfer", "twoTransfers"]) == Side::Remote {
            continue;
        }
        accepted.push((i, j));
    }
    // An unanswered question provisionally picks its first option. Do not apply any
    // such provisional pair, or let one answer silently consume another candidate.
    if !cx.conflicts.is_empty() {
        return Ok(());
    }
    if accepted
        .iter()
        .any(|&(i, j)| !used.insert(i) || !used.insert(j))
    {
        // The selection is inconsistent, not a failure to combine the whole budget.
        cx.notes.push(t!("A bank entry can match only one transfer. Choose one matching pair and keep the others separate."));
        cx.conflicts.append(&mut cx.answered);
        return Ok(());
    }
    for (i, j) in accepted {
        let a = &out.transactions[i];
        // Keep the debit as the canonical record in either merge order.
        let (debit, credit) = if a.amount < 0 { (i, j) } else { (j, i) };
        let incoming = out.transactions[credit].clone();
        remove.insert(incoming.id.clone());
        combine(&mut out.transactions[debit], &incoming)?;
    }
    out.transactions.retain(|t| !remove.contains(&t.id));
    Ok(())
}

fn combine(kept: &mut Transaction, other: &Transaction) -> Result<(), String> {
    let invalid = || t!("Invalid bank identifiers");
    for name in ["bankImportRows", "bankImportMatches"] {
        let Some(values) = other.extra.get(name) else {
            continue;
        };
        let dst = kept
            .extra
            .entry(name)
            .or_insert(json!({}))
            .as_object_mut()
            .ok_or_else(invalid)?;
        for (k, v) in values.as_object().ok_or_else(invalid)? {
            if dst
                .insert(k.clone(), v.clone())
                .is_some_and(|old| old != *v)
            {
                return Err(invalid());
            }
        }
    }
    let ids = kept
        .extra
        .entry("bankImportIds")
        .or_insert(json!([]))
        .as_array_mut()
        .ok_or_else(invalid)?;
    let mut seen: HashSet<_> = ids
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    for id in std::iter::once(other.id.as_str()).chain(
        other
            .extra
            .get("bankImportIds")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    ) {
        if seen.insert(id.into()) {
            ids.push(json!(id));
        }
    }
    if let Some(v) = other.extra.get("importedPayee") {
        kept.extra.insert("transferImportedPayee".into(), v.clone());
    }
    if !other.memo.is_empty() {
        kept.extra
            .insert("transferSource".into(), json!({"memo":other.memo}));
    }
    kept.transfer_status = Some(other.status);
    kept.extra.insert(
        "transferImport".into(),
        json!({"id":other.id,"date":other.date,"accountId":other.account_id}),
    );
    kept.extra.insert("approved".into(), json!(false));
    Ok(())
}
