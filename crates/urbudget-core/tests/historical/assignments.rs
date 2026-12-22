//! Join independent edits within a month. A movement and all of its legs
//! must travel together, even when it overlaps another movement.
use super::*;

fn amounts(plan: Option<&Value>) -> Option<BTreeMap<&str, &Value>> {
    let mut map = BTreeMap::new();
    if let Some(plan) = plan {
        for row in plan["assignments"].as_array()? {
            if map.insert(row["categoryId"].as_str()?, row).is_some() {
                return None;
            }
        }
    }
    Some(map)
}

fn history(plan: Option<&Value>) -> &[Value] {
    plan.and_then(|p| p["moves"].as_array())
        .map_or(&[], Vec::as_slice)
}

fn legs(movement: &Value) -> Option<Vec<&str>> {
    let changes = movement["changes"].as_array()?;
    if changes.is_empty() {
        return None;
    }
    changes.iter().map(|c| c["categoryId"].as_str()).collect()
}

/// The normalized blocks have already failed the one-sided comparison.
/// Only split histories that extend their common prefix. Rewritten or
/// unrecognized histories keep the existing whole-month fallback.
pub(super) fn combine(
    base: Option<&Value>,
    pending: Option<&Value>,
    accepted: Option<&Value>,
) -> Option<(Value, bool)> {
    let before = amounts(base)?;
    let local = amounts(pending)?;
    let remote = amounts(accepted)?;
    let prior = history(base);
    let writes = history(pending).strip_prefix(prior)?;
    let received = history(accepted).strip_prefix(prior)?;
    let mut selected = HashSet::new();
    for &id in before.keys().chain(local.keys()) {
        if before.get(id) != local.get(id) {
            selected.insert(id);
        }
    }
    for movement in writes {
        selected.extend(legs(movement)?);
    }
    // Propagate overlaps through the earlier writer's movements. Index
    // each leg once instead of repeatedly scanning the month's history.
    let mut adjacent = HashMap::<_, Vec<_>>::new();
    let mut groups = Vec::new();
    for (i, movement) in received.iter().enumerate() {
        let ids = legs(movement)?;
        for &id in &ids {
            adjacent.entry(id).or_default().push(i);
        }
        groups.push(ids);
    }
    let mut stack = selected.iter().copied().collect::<Vec<_>>();
    let mut excluded = HashSet::new();
    while let Some(id) = stack.pop() {
        for &index in adjacent.get(id).into_iter().flatten() {
            if excluded.insert(index) {
                for &other in &groups[index] {
                    if selected.insert(other) {
                        stack.push(other);
                    }
                }
            }
        }
    }
    let mut replaced = !excluded.is_empty();
    let mut joined = BTreeMap::new();
    for &id in before.keys().chain(local.keys()).chain(remote.keys()) {
        let value = if selected.contains(id) {
            replaced |= remote.get(id) != before.get(id) && remote.get(id) != local.get(id);
            local.get(id)
        } else {
            remote.get(id)
        };
        if let Some(row) = value {
            joined.insert(id, *row);
        }
    }
    let mut moves = prior.to_vec();
    moves.extend(
        received
            .iter()
            .enumerate()
            .filter(|(i, _)| !excluded.contains(i))
            .map(|(_, v)| v.clone()),
    );
    moves.extend_from_slice(writes);
    Some((
        json!({"assignments":joined.into_values().collect::<Vec<_>>(), "moves":moves}),
        replaced,
    ))
}
