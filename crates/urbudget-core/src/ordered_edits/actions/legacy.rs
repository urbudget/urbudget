//! Upgrade pre-evidence bank records at the action boundary.
use super::*;
use crate::{posting_facts::Leg, sync_changes::split_key as line_key};

fn put(row: &mut Object, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        row.insert(key.to_owned(), value);
    } else {
        row.remove(key);
    }
}
pub(crate) fn matches(row: &Object) -> Vec<(String, Leg)> {
    let mut result = Vec::new();
    for (account, id) in row
        .get("bankImportMatches")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if let Some(id) = id.as_str() {
            let leg = if row.get("accountId") == Some(&Value::String(account.clone())) {
                Leg::Source(account.clone())
            } else {
                Leg::Destination(account.clone())
            };
            result.push((id.to_owned(), leg));
        }
    }
    for line in row
        .get("splits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(account) = line["transferAccountId"].as_str() else {
            continue;
        };
        for id in line["bankImportIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            result.push((
                id.into(),
                Leg::Split(account.into(), line_key(line).map(str::to_owned)),
            ));
        }
    }
    result
}

fn remove_id(row: &mut Object, id: &str) {
    if let Some(ids) = row.get_mut("bankImportIds").and_then(Value::as_array_mut) {
        ids.retain(|v| v != id);
        if ids.is_empty() {
            row.remove("bankImportIds");
        }
    }
}

/// Revoke one claim. Other bank rows and any independent explicit clearing
/// belong to their own legs. The untouched writer supplies the pre-match
/// status, including a manual clear made concurrently with the match.
pub(crate) fn unmatch(out: &mut Object, original: &Object, other: &Object, id: &str) -> bool {
    let Some((_, leg)) = matches(original).into_iter().find(|(k, _)| k == id) else {
        return false;
    };
    let status = leg.status();
    let previous = leg.read(other);
    let mut restore_payee = None;
    match &leg {
        Leg::Source(account) | Leg::Destination(account) => {
            if let Some(map) = out
                .get_mut("bankImportMatches")
                .and_then(Value::as_object_mut)
            {
                if map.get(account).is_some_and(|v| v == id) {
                    map.remove(account);
                    if let Some(old) = other
                        .get("bankImportMatches")
                        .and_then(|v| v.get(account))
                        .filter(|v| *v != id)
                    {
                        map.insert(account.clone(), old.clone());
                    }
                    restore_payee = Some(if matches!(leg, Leg::Source(_)) {
                        "importedPayee"
                    } else {
                        "transferImportedPayee"
                    });
                }
                if map.is_empty() {
                    out.remove("bankImportMatches");
                }
            }
        }
        Leg::Split(..) => {
            if let Some(line) = leg.locate(out) {
                remove_id(line, id);
            }
        }
    }
    if let Some(key) = restore_payee {
        if out.get(key) == original.get(key) {
            put(out, key, other.get(key).cloned());
        }
    }
    if let Some(map) = out.get_mut("bankImportRows").and_then(Value::as_object_mut) {
        map.remove(id);
        if map.is_empty() {
            out.remove("bankImportRows");
        }
    }
    remove_id(out, id);
    let remaining = matches(out);
    if !remaining.iter().any(|(_, a)| a == &leg) {
        if let (Some(target), Some(before)) = (leg.locate(out), previous) {
            if target.get(status).is_some_and(|v| v == "cleared")
                && leg
                    .read(original)
                    .and_then(|v| v.get(status))
                    .is_some_and(|v| v == "cleared")
            {
                put(target, status, before.get(status).cloned());
            }
        }
    }
    if remaining.is_empty() && out.get("approved") == Some(&Value::Bool(false)) {
        put(out, "approved", other.get("approved").cloned());
    }
    true
}

pub(super) fn read(row: &Object) -> Vec<(String, Leg)> {
    if row.contains_key(facts::KEY) {
        vec![]
    } else {
        matches(row)
    }
}

pub(crate) fn claims(t: &Transaction) -> Result<BTreeMap<String, String>> {
    let mut ids = facts::claim_rows(t)?;
    if !t.extra.contains_key(facts::KEY) && t.extra.contains_key("bankImportIds") {
        for (id, _) in read(&object(t)?) {
            if let Some(fit) = t
                .extra
                .get("bankImportRows")
                .and_then(|r| r.get(&id))
                .and_then(Value::as_str)
            {
                ids.insert(fit.into(), id.clone());
            }
            ids.insert(id.clone(), id);
        }
    }
    Ok(ids)
}

pub(super) fn revoke(t: &mut Transaction, claim: &str) -> Result<bool> {
    if t.extra.contains_key(facts::KEY) {
        return facts::revoke(t, claim);
    }
    let mut row = object(t)?;
    let original = row.clone();
    let mut prior = row.clone();
    prior.remove("approved");
    prior.remove("bankImportMatches");
    if let Some((_, leg)) = matches(&row).into_iter().find(|(id, _)| id == claim) {
        if let Some(target) = leg.locate(&mut prior) {
            target.insert(leg.status().into(), json!("uncleared"));
        }
    }
    if !unmatch(&mut row, &original, &prior, claim) {
        return Ok(false);
    }
    *t = serde_json::from_value(Value::Object(row)).map_err(error)?;
    Ok(true)
}

pub(super) fn validate(
    row: &mut Object,
    prior: &Object,
    new: &BTreeMap<String, Value>,
    manual: &BTreeSet<Leg>,
) -> BTreeSet<String> {
    let mut active = BTreeSet::new();
    for (id, leg) in read(row) {
        let amount = |o: &Object| leg.read(o).and_then(|v| v.get("amount")).cloned();
        let expected = new.get(&id).cloned().or_else(|| amount(prior));
        if amount(row) != expected {
            let mut original = prior.clone();
            if !new.contains_key(&id) {
                original.remove("approved");
                original.remove("bankImportMatches");
                if let Some(target) = leg.locate(&mut original) {
                    if !manual.contains(&leg) {
                        target.insert(leg.status().into(), json!("uncleared"));
                    }
                }
            }
            unmatch(row, &row.clone(), &original, &id);
        } else if new.contains_key(&id) {
            active.insert(id);
        }
    }
    active
}
