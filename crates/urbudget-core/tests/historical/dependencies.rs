//! Normalize references before financial validation. These repairs are local
//! to the affected records and never select a replacement snapshot.
use super::*;
use std::borrow::Cow;

/// Two independently created payment categories for one card represent the
/// same envelope. Resolve its identity first, so the ordinary three-way plan
/// merge can compare amounts and whole movements against the right ancestor.
pub(super) fn payments<'a>(
    cx: &mut Cx,
    base: Option<&'a Budget>,
    local: &'a Budget,
    remote: &'a Budget,
) -> (Option<Cow<'a, Budget>>, Cow<'a, Budget>, Cow<'a, Budget>) {
    let unchanged = || {
        (
            base.map(Cow::Borrowed),
            Cow::Borrowed(local),
            Cow::Borrowed(remote),
        )
    };
    if !cx.automatic || base == Some(local) || base == Some(remote) {
        return unchanged();
    }
    fn links(b: &Budget) -> HashMap<&str, &str> {
        b.categories
            .iter()
            .filter_map(|c| Some((c.payment_account()?, c.id.as_str())))
            .collect()
    }
    let before = base.map(links).unwrap_or_default();
    let accepted = links(remote);
    let mut aliases = HashMap::new();
    for (card, id) in links(local) {
        let Some(&other) = accepted.get(card).filter(|&&other| other != id) else {
            continue;
        };
        let old = before.get(card).copied();
        let winner = if old == Some(id) { other } else { id };
        // An ID reused by an unrelated category is not an alias.
        if base.into_iter().chain([local, remote]).any(|b| {
            b.categories.iter().any(|c| {
                (c.id == id || c.id == other || Some(c.id.as_str()) == old)
                    && c.payment_account() != Some(card)
            })
        }) {
            continue;
        }
        if old != Some(id) && old != Some(other) {
            cx.displaced(card, "payment category");
        }
        for key in [Some(id), Some(other), old].into_iter().flatten() {
            if key != winner {
                aliases.insert(key, winner);
            }
        }
    }
    if aliases.is_empty() {
        return unchanged();
    }
    let align = |b: &'a Budget| {
        if !b
            .categories
            .iter()
            .any(|c| aliases.contains_key(c.id.as_str()))
        {
            return Cow::Borrowed(b);
        }
        let mut b = b.clone();
        let rename = |id: &mut String| {
            if let Some(to) = aliases.get(id.as_str()) {
                *id = (*to).to_owned();
            }
        };
        let reference = |row: &mut Value| {
            if let Some(Value::String(id)) = row.get_mut("categoryId") {
                rename(id);
            }
        };
        for category in &mut b.categories {
            rename(&mut category.id);
        }
        for assignment in &mut b.assignments {
            rename(&mut assignment.category_id);
        }
        // Payment categories cannot occur in transaction splits. Remap only
        // known reference fields, preserving operation IDs and opaque metadata.
        for (key, value) in &mut b.extra {
            let Some(rows) = value.as_array_mut() else {
                continue;
            };
            match key.as_str() {
                "moneyMoves" => {
                    for movement in rows {
                        if let Some(legs) =
                            movement.get_mut("changes").and_then(Value::as_array_mut)
                        {
                            for leg in legs {
                                reference(leg);
                            }
                        }
                    }
                }
                "categoryOrder" => {
                    for row in rows {
                        if let Value::String(id) = row {
                            rename(id);
                        }
                    }
                }
                "payees" | "payeeRules" | "loans" | crate::subcategories::KEY => {
                    for row in rows {
                        reference(row);
                    }
                }
                _ => {}
            }
        }
        Cow::Owned(b)
    };
    (base.map(align), align(local), align(remote))
}

/// A new repayment is an independent posting and a live reference to its
/// expense. Restore only a missing parent that was actually repayable on
/// the side supplying that link. Old inert links stay inert.
pub(super) fn repayments(
    cx: &mut Cx,
    base: Option<&Budget>,
    local: &Budget,
    remote: &Budget,
    out: &mut Budget,
) {
    if !cx.automatic || base == Some(local) || base == Some(remote) {
        return;
    }
    fn links(b: &Budget) -> impl Iterator<Item = (&str, &str)> {
        b.transactions.iter().flat_map(|t| {
            t.splits
                .iter()
                .filter_map(crate::reimburse::link)
                .map(move |id| (t.id.as_str(), id))
        })
    }
    let mut edges: HashSet<_> = links(out).collect();
    if edges.is_empty() {
        return;
    }
    if let Some(b) = base {
        for edge in links(b) {
            edges.remove(&edge);
        }
    }
    if edges.is_empty() {
        return;
    }
    // If the expense still exists but was changed into an ineligible
    // posting, retain both amounts and the category of the returned money.
    // Only the new relationship is invalid. Never roll back a corrected
    // amount to make it fit a link to an older version of this expense.
    let mut invalid = HashMap::<String, HashSet<String>>::new();
    {
        let active = crate::reimburse::marks(out);
        let present: HashSet<_> = out.transactions.iter().map(|t| t.id.as_str()).collect();
        edges.retain(|&(deposit, expense)| {
            if !present.contains(expense) {
                return true;
            }
            if !active.reimbursed.contains(expense) {
                invalid.entry(deposit.to_owned()).or_default().insert(expense.to_owned());
            }
            false
        });
    }
    let missing: HashSet<_> = edges.into_iter().map(|(d, e)| (d.to_owned(), e.to_owned())).collect();
    if !invalid.is_empty() {
        for row in &mut out.transactions {
            let Some(targets) = invalid.get(&row.id) else { continue };
            for split in &mut row.splits {
                if let Some(id) = crate::reimburse::link(split) {
                    if split.category_id.is_some() && targets.contains(id) {
                        split.extra.remove(crate::reimburse::LINK);
                        split.extra.remove(crate::reimburse::NEW_DEPOSIT);
                        cx.displaced(&row.id, "reimbursement");
                    }
                }
            }
        }
    }
    if missing.is_empty() {
        return;
    }
    let mut restored = BTreeMap::new();
    for source in [local, remote] {
        let marks = crate::reimburse::marks(source);
        let parents: HashSet<_> = links(source)
            .filter(|&(deposit, expense)| {
                missing.contains(&(deposit.to_owned(), expense.to_owned()))
                    && marks.reimbursement.contains(deposit)
                    && marks.reimbursed.contains(expense)
            })
            .map(|(_, expense)| expense)
            .collect();
        for tx in source
            .transactions
            .iter()
            .filter(|t| parents.contains(t.id.as_str()))
        {
            restored.entry(&tx.id).or_insert(tx);
        }
    }
    if !restored.is_empty() {
        let accepted: HashSet<_> = remote.transactions.iter().map(|t| &t.id).collect();
        for id in restored.keys().filter(|id| !accepted.contains(**id)) { cx.displaced(id, "required parent"); }
        out.transactions.extend(restored.into_values().cloned());
    }
}
