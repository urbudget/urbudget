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

// Schemas 2/3 cannot carry postingFacts. Keep the independent decision in
// an optional transaction extension, keyed by the claim and bound to its
// original leg. An import by itself never creates a manual decision.
pub(crate) const CLEARS: &str = "bankManualClears";

pub(crate) fn manual(t: &mut Transaction, account: &str, cleared: bool) -> Result<()> {
    if !t.extra.contains_key("bankImportIds") || t.extra.contains_key(facts::KEY) {
        return Ok(());
    }
    update_marks(t, |_, leg| {
        (leg.account() == account || account == "all" && matches!(leg, Leg::Source(_))).then_some(cleared)
    })
}

pub(crate) fn matched(t: &mut Transaction, claim: &str) -> Result<()> {
    update_marks(t, |id, _| (id == claim).then_some(true))
}

// A form can edit a posting without going through the bulk status action.
// Neither a memo change nor a new leg at the old position inherits a decision.
pub(crate) fn edited(before: &Transaction, after: &mut Transaction) -> Result<()> {
    if !before.extra.contains_key("bankImportIds") || before.extra.contains_key(facts::KEY) {
        return Ok(());
    }
    let old = object(before)?;
    let new = object(after)?;
    update_marks(after, |_, leg| {
        let a = leg.read(&old).and_then(|r| r.get(leg.status()));
        let b = leg.read(&new).and_then(|r| r.get(leg.status()));
        (a != b).then_some(a.is_some() && b.is_some_and(|v| v == "cleared"))
    })
}

fn update_marks(t: &mut Transaction, decision: impl Fn(&str, &Leg) -> Option<bool>) -> Result<()> {
    let mut map = t.extra.get(CLEARS).and_then(Value::as_object).cloned().unwrap_or_default();
    let active = matches(&object(t)?);
    map.retain(|key, value| active.iter().any(|(id,leg)| id == key && *value == json!(leg)));
    for (id, leg) in active {
        match decision(&id, &leg) {
            Some(true) => { map.insert(id, json!(leg)); }
            Some(false) => { map.remove(&id); }
            None => {}
        }
    }
    if map.is_empty() { t.extra.remove(CLEARS); }
    else { t.extra.insert(CLEARS.into(), Value::Object(map)); }
    Ok(())
}

// 1.1.1 preserves unknown extension fields but removes a clear when a
// competing writer takes the claim. Only repair a transition witnessed by
// this replica: same marked leg and posting, old claim gone, another owner
// present. Do not infer clearances from amounts or legacy imports alone.
pub(crate) fn displaced(before: &Budget, received: &Budget) -> Result<Option<Budget>> {
    if facts::enabled(received.schema_version)
        || !received.transactions.iter().any(|t| t.extra.contains_key(CLEARS)) {
        return Ok(None);
    }
    let mut changes = vec![];
    let mut owners = None;
    let mut previous = None;
    for (i, t) in received.transactions.iter().enumerate() {
        let Some(map) = t.extra.get(CLEARS).and_then(Value::as_object) else { continue };
        if t.extra.contains_key(facts::KEY) { continue; }
        let mut row = object(t)?;
        let active = matches(&row);
        for (id, mark) in map {
            if active.iter().any(|(key, _)| key == id) { continue; }
            let Ok(leg) = serde_json::from_value::<Leg>(mark.clone()) else { continue };
            let index = previous.get_or_insert_with(|| before.transactions.iter()
                .map(|x| (&x.id,x)).collect::<HashMap<_,_>>());
            let Some(old) = index.get(&t.id) else { continue };
            let old = object(*old)?;
            if old.get(CLEARS).and_then(|m| m.get(id)) != Some(mark)
                || !matches(&old).iter().any(|(k,l)| k == id && *l == leg)
                || !leg.read(&old).and_then(|r|r.get(leg.status())).is_some_and(|s| s == "cleared")
                || !leg.read(&row).and_then(|r|r.get(leg.status())).is_some_and(|s| s == "uncleared")
                || active.iter().any(|(_,l)| *l == leg) { continue; }
            if owners.is_none() {
                let mut by_id = HashMap::new();
                for other in &received.transactions {
                    if other.extra.contains_key("bankImportIds") {
                        for (key, _) in matches(&object(other)?) { by_id.insert(key,&other.id); }
                    }
                }
                owners = Some(by_id);
            }
            if !owners.as_ref().and_then(|m| m.get(id)).is_some_and(|owner| *owner != &t.id) { continue; }
            if let Some(line) = leg.locate(&mut row) {
                line.insert(leg.status().into(), json!("cleared"));
                let marks = row.get_mut(CLEARS).and_then(Value::as_object_mut).unwrap();
                marks.remove(id);
                if marks.is_empty() { row.remove(CLEARS); }
            }
        }
        if row.get(CLEARS) != t.extra.get(CLEARS) {
            changes.push((i,serde_json::from_value(Value::Object(row)).map_err(error)?));
        }
    }
    if changes.is_empty() { return Ok(None); }
    let mut repaired = received.clone();
    for (i, row) in changes { repaired.transactions[i] = row; }
    Ok(Some(repaired))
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
    let explicit = out.get_mut(CLEARS).and_then(Value::as_object_mut)
        .and_then(|m| m.remove(id)).is_some_and(|value| value == json!(leg));
    if out.get(CLEARS).and_then(Value::as_object).is_some_and(Object::is_empty) {
        out.remove(CLEARS);
    }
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
    if !explicit && !remaining.iter().any(|(_, a)| a == &leg) {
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
    prior.remove("importedPayee");
    prior.remove("transferImportedPayee");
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
