//! Helpers used by historical decision fixtures only.
use super::*;
// Only named local actions can mutate a record. Presence in the working
// register alone never resurrects a remotely deleted row.
pub(super) fn records<T: Record>(
    cx: &mut Cx,
    kind: &Kind,
    seen: &[T],
    written: &[T],
    head: &[T],
    seed: impl Fn(&T) -> Option<T>,
    removed: impl Fn(&T, Side) -> Option<T>,
) -> Result<Vec<T>, String> {
    let ids = |items: &[T]| items.iter().map(Record::id).collect::<Vec<_>>();
    let index = |items: &[T]| {
        items
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id(), i))
            .collect::<HashMap<_, _>>()
    };
    let (b, l, r) = (index(seen), index(written), index(head));
    let mut out = Vec::with_capacity(head.len());
    for id in order(&ids(seen), &ids(written), &ids(head), kind.append) {
        let (old, change, current) = (
            b.get(&id).map(|i| &seen[*i]),
            l.get(&id).map(|i| &written[*i]),
            r.get(&id).map(|i| &head[*i]),
        );
        if old.is_none() && kind.name == "transaction" && change.is_some() != current.is_some() {
            cx.added.insert(
                id.clone(),
                if change.is_some() {
                    Side::Local
                } else {
                    Side::Remote
                },
            );
        }
        let occurrence = match (old, change, current) {
            (None, Some(x), Some(_)) => seed(x),
            (None, Some(x), None) => removed(x, Side::Remote),
            (None, None, Some(x)) => removed(x, Side::Local),
            _ => None,
        };
        let old = old.or(occurrence.as_ref());
        if change == old || change == current {
            out.extend(current.cloned());
            continue;
        }
        if current == old {
            out.extend(change.cloned());
            continue;
        }
        cx.record = format!("{}/{id}", kind.name);
        match (change, current) {
            (Some(row), Some(target)) if kind.name == "transaction" => {
                out.push(T::parse(
                    &id,
                    posting(
                        cx,
                        &id,
                        old.map(Record::json).unwrap_or_default(),
                        row.json(),
                        target.json(),
                    )?,
                )?);
            }
            (Some(row), Some(target)) => out.push(fields(cx, kind, &id, old, row, target)?),
            _ => {
                cx.displaced_here("record membership");
                out.extend(change.cloned())
            }
        }
    }
    Ok(out)
}

type Object = Map<String, Value>;

pub(super) fn posting(
    cx: &mut Cx,
    id: &str,
    mut seen: Object,
    mut authored: Object,
    mut head: Object,
) -> Result<Object, String> {
    let mut facts = if [&seen, &authored, &head]
        .iter()
        .any(|r| r.contains_key(crate::posting_facts::KEY))
    {
        use crate::posting_facts::take;
        Some([take(&mut seen)?, take(&mut authored)?, take(&mut head)?])
    } else {
        None
    };
    crate::posting_facts::guard_generations(&seen, &mut authored, &head, facts.as_mut());
    // Eligibility of legacy matches is checked against the signed amount
    // on the original matching leg, before normalizing amounts or status.
    let legacy = [&authored, &head]
        .iter()
        .any(|m| m.contains_key("bankImportIds") || m.contains_key("bankImportMatches"))
        .then(|| (seen.clone(), authored.clone(), head.clone()));
    let mut clearing = vec![];
    let loan = [&seen, &authored, &head]
        .iter()
        .any(|r| funding::loan_evidence(r));
    if !seen.is_empty() {
        clearing = edits::clearing(cx, &mut seen, &mut authored, &mut head);
        if !loan {
            edits::distribution(cx, id, &mut seen, &mut authored, &mut head);
        }
    }
    let mut result = head.clone();
    // Only a linked loan allocation, or an incompatible structural change
    // to a distribution, requires the complete signed amounts together.
    let mut effects: BTreeSet<_> = seen
        .keys()
        .chain(authored.keys())
        .filter(|k| seen.get(*k) != authored.get(*k))
        .cloned()
        .collect();
    if loan
        && LOAN_TRANSACTION.groups[0]
            .iter()
            .any(|k| effects.contains(*k))
    {
        for k in LOAN_TRANSACTION.groups[0] {
            effects.insert(k.to_string());
        }
    }
    for key in effects {
        let (old, new, accepted) = (seen.get(&key), authored.get(&key), head.get(&key));
        if accepted == new {
            continue;
        }
        if accepted != old {
            if key == "bankImportIds" {
                if let Some(v) = id_list(old, new, accepted) {
                    result.insert(key, v);
                    continue;
                }
            }
            if let Some(v) = edits::object(cx, old, new, accepted) {
                result.insert(key, v);
                continue;
            }
            if key == "createdAt"
                && accepted.and_then(Value::as_str) < new.and_then(Value::as_str)
                && accepted.is_some()
            {
                continue;
            }
            if seen.is_empty()
                && funding::same_generated_charge(
                    id,
                    std::slice::from_ref(&key),
                    &[new.cloned()],
                    &[accepted.cloned()],
                )
            {
                if let Some(Some(v)) =
                    funding::earlier(&[key.clone()], vec![new.cloned()], vec![accepted.cloned()])
                        .into_iter()
                        .next()
                {
                    result.insert(key, v);
                    continue;
                }
            }
            if !QUIET.contains(&key.as_str()) {
                cx.displaced_here("field");
            }
        }
        match new {
            Some(v) => {
                result.insert(key, v.clone());
            }
            None => {
                result.remove(&key);
            }
        }
    }
    for c in clearing {
        c.apply(&mut result);
    }
    if let Some((prior, local, remote)) = legacy {
        edits::check_matches(cx, &prior, &local, &remote, &mut result);
    }
    if let Some(evidence) = facts {
        if crate::posting_facts::merge(evidence, &mut result) {
            cx.displaced_here("posting evidence");
        }
    }
    Ok(result)
}
