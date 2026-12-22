//! Apply just the changed properties. Array positions are not stable across peers.
//! In particular, clearing belongs to an account leg, not to the monetary posting.
use super::{id_list, three, Cx};
use crate::sync_changes::{fields, split_key as line_key};
use serde_json::{Map, Value};

type Object = Map<String, Value>;

/// Both devices edited the same ordinary object. Start with the accepted copy
/// and replay the pending fields, including explicit removals. Only a collision
/// on the same leaf displaces an accepted value.
pub(super) fn object(
    cx: &mut Cx,
    base: Option<&Value>,
    local: Option<&Value>,
    remote: Option<&Value>,
) -> Option<Value> {
    let empty = Object::new();
    let b = match base {
        None => &empty,
        Some(v) => v.as_object()?,
    };
    let (l, r) = (local?.as_object()?, remote?.as_object()?);
    let mut out = r.clone();
    for k in fields(b, l).into_keys() {
        let (before, pending, accepted) = (b.get(&k), l.get(&k), r.get(&k));
        let value = match three(before, pending, accepted) {
            Some(v) => v.cloned(),
            None => object(cx, before, pending, accepted).or_else(|| {
                cx.displaced_here("field");
                pending.cloned()
            }),
        };
        if let Some(v) = value {
            out.insert(k, v);
        } else {
            out.remove(&k);
        }
    }
    Some(Value::Object(out))
}

/// An effective month is an independently editable record. Its target and
/// cadence form a unit. Missing property means the last row was removed.
/// Malformed historical lists remain intact via the caller's opaque fallback.
pub(super) fn timeline(
    cx: &mut Cx,
    name: &str,
    base: Option<&Value>,
    local: Option<&Value>,
    remote: Option<&Value>,
) -> Option<Option<Value>> {
    use std::collections::{BTreeMap, BTreeSet};
    fn index<'a>(name: &str, v: Option<&'a Value>) -> Option<BTreeMap<&'a str, &'a Value>> {
        let mut m = BTreeMap::new();
        if let Some(rows) = v {
            for row in rows.as_array()? {
                let key = row[crate::sync_changes::row_key(name)].as_str()?;
                if m.insert(key, row).is_some() {
                    return None;
                }
            }
        }
        Some(m)
    }
    let (b, l, r) = (
        index(name, base)?,
        index(name, local)?,
        index(name, remote)?,
    );
    let keys: BTreeSet<_> = l.keys().chain(r.keys()).copied().collect();
    let mut result = Vec::new();
    for k in keys {
        let (before, pending, accepted) = (b.get(k).copied(), l.get(k).copied(), r.get(k).copied());
        let selected = three(before, pending, accepted).unwrap_or_else(|| {
            cx.displaced_here("dated value");
            pending
        });
        result.extend(selected.cloned());
    }
    Some((!result.is_empty()).then_some(Value::Array(result)))
}

use crate::posting_facts::Leg;

pub(super) struct Clearing {
    leg: Leg,
    key: &'static str,
    value: Option<Value>,
    // A reconciliation is proof about a specific posting. Classification
    // changes leave that proof intact. A moved or corrected posting does not.
    proof: Option<(Vec<(Value, Value)>, Option<Value>)>,
}
fn put(row: &mut Object, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        row.insert(key.to_owned(), value);
    } else {
        row.remove(key);
    }
}
impl Clearing {
    pub(super) fn apply(self, row: &mut Object) {
        let date = row.get("date").cloned().unwrap_or_default();
        if let Some(target) = self.leg.locate(row) {
            if let Some((proofs, before)) = self.proof {
                if !proofs
                    .iter()
                    .any(|(amount, day)| target.get("amount") == Some(amount) && &date == day)
                {
                    put(target, self.key, before);
                    return;
                }
            }
            put(target, self.key, self.value);
        }
    }
}

/// Factor independent changes out of the old money unit. A moved or deleted
/// leg cannot inherit the previous account's status. Reconciliation is evidence
/// of a balance, so transitions involving it stay attached to the posting.
pub(super) fn clearing(
    cx: &mut Cx,
    base: &mut Object,
    local: &mut Object,
    remote: &mut Object,
) -> Vec<Clearing> {
    let mut legs = vec![];
    if let Some(id) = base.get("accountId").and_then(Value::as_str) {
        legs.push(Leg::Source(id.into()));
    }
    if let Some(id) = base.get("transferAccountId").and_then(Value::as_str) {
        legs.push(Leg::Destination(id.into()));
    }
    for s in base
        .get("splits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(id) = s["transferAccountId"].as_str() {
            legs.push(Leg::Split(id.into(), line_key(s).map(str::to_owned)));
        }
    }
    let mut edits = vec![];
    let dates = [local.get("date").cloned(), remote.get("date").cloned()];
    for leg in legs {
        let Some(b) = leg.locate(base) else { continue };
        let mut l = leg.locate(local);
        let mut r = leg.locate(remote);
        let status = leg.status();
        for key in [status, "bankImportIds"] {
            if key == "bankImportIds" && !matches!(leg, Leg::Split(..)) {
                continue;
            }
            let before = b.get(key);
            let pending = l.as_ref().map_or(before, |m| m.get(key));
            let accepted = r.as_ref().map_or(before, |m| m.get(key));
            if pending == before && accepted == before {
                continue;
            }
            let value = match three(before, pending, accepted) {
                Some(v) => v.cloned(),
                None if key == "bankImportIds" => id_list(before, pending, accepted),
                None => {
                    cx.displaced_here("clearing");
                    pending.cloned()
                }
            };
            let proof = if key == status && value.as_ref().is_some_and(|v| v == "reconciled") {
                let proofs = [l.as_deref(), r.as_deref()]
                    .into_iter()
                    .zip(&dates)
                    .filter_map(|(side, date)| {
                        let side = side?;
                        (side.get(key) == value.as_ref())
                            .then(|| (side["amount"].clone(), date.clone().unwrap_or_default()))
                    })
                    .collect();
                Some((proofs, before.cloned()))
            } else {
                None
            };
            if let Some(row) = l.as_deref_mut() {
                put(row, key, before.cloned());
            }
            if let Some(row) = r.as_deref_mut() {
                put(row, key, before.cloned());
            }
            edits.push(Clearing {
                leg: leg.clone(),
                key,
                value,
                proof,
            });
        }
    }
    edits
}

// Map each original line to its position after an edit. Durable IDs take
// priority. For old unkeyed splits accept only a unique unchanged line or a
// unique match along the unchanged dimension. A position alone proves nothing.
fn alignment(base: &[Value], side: &[Value]) -> Option<Vec<usize>> {
    use std::collections::HashMap;
    if base.len() != side.len() {
        return None;
    }
    let mut keyed = HashMap::new();
    let mut free = Vec::new();
    for (i, line) in side.iter().enumerate() {
        if let Some(k) = line_key(line) {
            if keyed.insert(k, i).is_some() {
                return None;
            }
        } else {
            free.push(i);
        }
    }
    let mut matched = vec![None; base.len()];
    for (i, line) in base.iter().enumerate() {
        if let Some(k) = line_key(line) {
            matched[i] = Some(keyed.remove(&k)?);
        }
    }
    if !keyed.is_empty() {
        return None;
    }
    if base.len() == 1 {
        return Some(vec![0]);
    }
    // Exact matches first so an edit cannot steal an untouched line.
    for exact in [true, false] {
        let mut proposals = Vec::new();
        let mut uses = vec![0; side.len()];
        for (i, line) in base
            .iter()
            .enumerate()
            .filter(|(i, _)| matched[*i].is_none())
        {
            let mut possible = free.iter().copied().filter(|&j| {
                let other = &side[j];
                if exact {
                    return line == other;
                }
                line["transferAccountId"] == other["transferAccountId"]
                    && (line["amount"] == other["amount"]
                        || line["categoryId"] == other["categoryId"])
            });
            if let Some(j) = possible.next() {
                if possible.next().is_none() {
                    proposals.push((i, j));
                    uses[j] += 1;
                }
            }
        }
        for (i, j) in proposals {
            if uses[j] == 1 {
                matched[i] = Some(j);
            }
        }
        free.retain(|&j| uses[j] != 1);
    }
    matched.into_iter().collect()
}

// Merge classification and metadata only. The caller supplies the complete
// distribution, including the chosen line amount.
fn merge_line(cx: &mut Cx, id: &str, x: &Value, y: &Value, z: &Value) -> Option<Value> {
    let line = match three(Some(x), Some(y), Some(z)) {
        Some(Some(chosen)) => chosen.clone(),
        _ => {
            // Compare non-monetary properties separately. A category
            // and its dependent labels must always remain compatible.
            let mut a = y.clone();
            let mut d = z.clone();
            a["amount"] = x["amount"].clone();
            d["amount"] = x["amount"].clone();
            let label = crate::subcategories::REFERENCE;
            let mut merged = object(cx, Some(x), Some(&a), Some(&d))?;
            if a["categoryId"] == d["categoryId"] && a.get(label) != d.get(label) {
                let selected = super::labels::label(
                    cx,
                    ("transaction", id),
                    a["categoryId"].as_str(),
                    (a["categoryId"] == x["categoryId"]).then(|| x.get(label)),
                    a.get(label),
                    d.get(label),
                );
                put(merged.as_object_mut()?, label, selected);
            } else if a["categoryId"] != d["categoryId"] {
                let source = if a["categoryId"] != x["categoryId"] {
                    &a
                } else {
                    &d
                };
                for key in ["categoryId", crate::subcategories::REFERENCE, "unassigned"] {
                    put(merged.as_object_mut()?, key, source.get(key).cloned());
                }
            }
            merged
        }
    };

    Some(line)
}

// A new distribution may insert or remove rows. Apply independent edits to
// surviving keyed lines, retaining that distribution's membership and order.
// A competing deletion of the very line edited requires the posting policy.
fn by_id(lines: &[Value]) -> Option<std::collections::BTreeMap<&str, &Value>> {
    let mut result = std::collections::BTreeMap::new();
    for line in lines {
        if result.insert(line_key(line)?, line).is_some() {
            return None;
        }
    }
    Some(result)
}

// Pick one balanced distribution. Then apply annotations and relative order
// independently on the IDs that survived. Insertions keep their selected slots.
fn keyed_distribution(
    cx: &mut Cx,
    id: &str,
    before: &[Value],
    left: &[Value],
    right: &[Value],
) -> Option<(bool, Value)> {
    let (old, l, r) = (by_id(before)?, by_id(left)?, by_id(right)?);
    let money = |a: &std::collections::BTreeMap<&str, &Value>| {
        a.len() != old.len()
            || a.iter()
                .any(|(k, v)| old.get(k).is_none_or(|b| b["amount"] != v["amount"]))
    };
    let pending = money(&l);
    // Independent single-line amount edits are additive. A redistribution
    // touching several lines remains one balanced decision.
    let single = |entries: &std::collections::BTreeMap<&str, &Value>| {
        if entries.keys().ne(old.keys()) {
            return None;
        }
        let mut changed = entries
            .iter()
            .filter(|(k, v)| old[*k]["amount"] != v["amount"]);
        let (key, _) = changed.next()?;
        changed.next().is_none().then(|| (*key).to_owned())
    };
    let independent = matches!((single(&l),single(&r)),(Some(a),Some(b)) if a!=b);
    let (changed, other, selected) = if pending {
        (left, &r, &l)
    } else {
        (right, &l, &r)
    };
    // Deleting the very line the other writer edited is a direct conflict.
    if old
        .iter()
        .any(|(k, v)| !selected.contains_key(k) && other.get(k).is_some_and(|x| x != v))
    {
        return None;
    }
    if pending
        && !independent
        && money(&r)
        && (l.keys().ne(r.keys())
            || l.iter()
                .any(|(k, v)| r.get(k).is_none_or(|x| x["amount"] != v["amount"])))
    {
        cx.displaced_here("allocation");
    }
    let order = |lines: &[Value]| {
        lines
            .iter()
            .filter_map(line_key)
            .filter(|k| old.contains_key(k) && l.contains_key(k) && r.contains_key(k))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let (base_order, local_order, remote_order) = (order(before), order(left), order(right));
    if local_order != base_order && remote_order != base_order && local_order != remote_order {
        cx.displaced_here("split order");
    }
    let mut order = if local_order != base_order {
        local_order
    } else {
        remote_order
    }
    .into_iter();
    let mut result = Vec::with_capacity(changed.len());
    for item in changed {
        let key = line_key(item)?;
        if !(old.contains_key(key) && other.contains_key(key)) {
            result.push(item.clone());
            continue;
        }
        let key = order.next()?;
        let (base, a, b) = (old[key.as_str()], l[key.as_str()], r[key.as_str()]);
        for line in [base, a, b] {
            if !line["reimburses"].is_null()
                || line["transferAccountId"].is_string() != base["transferAccountId"].is_string()
                || line["amount"].as_i64()?.signum() != base["amount"].as_i64()?.signum()
            {
                return None;
            }
        }
        let mut row = merge_line(cx, id, base, a, b)?;
        row["amount"] = if independent && a["amount"] == base["amount"] {
            b["amount"].clone()
        } else {
            selected[key.as_str()]["amount"].clone()
        };
        result.push(row);
    }
    Some((pending, Value::Array(result)))
}

fn endpoints(cx: &mut Cx, b: &mut Object, l: &mut Object, r: &mut Object) {
    if ![&*b, &*l, &*r].iter().all(|m| {
        m.get("transferAccountId").is_some_and(Value::is_string)
            && m.get("splits")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
    }) {
        return;
    }
    let choose = |key: &str| if l[key] != b[key] { &*l } else { &*r };
    let same = choose("accountId")["accountId"] == choose("transferAccountId")["transferAccountId"];
    let values = [
        ("accountId", "status"),
        ("transferAccountId", "transferStatus"),
    ]
    .map(|(key, status)| {
        let owner = if same { &*l } else { choose(key) };
        (key, owner[key].clone(), status, owner.get(status).cloned())
    });
    for (key, account, status, value) in values {
        if r[key] != b[key] && r[key] != account {
            cx.displaced_here("transfer endpoint");
        }
        for m in [&mut *b, &mut *l, &mut *r] {
            m.insert(key.into(), account.clone());
            put(m, status, value.clone());
        }
    }
}

/// An amount and its complete distribution move together. Order, account
/// and per-line edits can vary independently. Normalize before the generic
/// posting comparison so it cannot bring back the other side's stale cents.
pub(super) fn distribution(
    cx: &mut Cx,
    id: &str,
    base: &mut Object,
    local: &mut Object,
    remote: &mut Object,
) {
    fn plan(cx: &mut Cx, id: &str, b: &Object, l: &Object, r: &Object) -> Option<(Value, Value)> {
        // Structural changes to a transfer, a reimbursement or loan need
        // the specialized posting rules. Never splice incompatible layouts.
        for key in ["transferAccountId", "status", "transferStatus"] {
            if b.get(key) != l.get(key) || b.get(key) != r.get(key) {
                return None;
            }
        }
        if b.get("transferAccountId").is_some_and(|v| !v.is_null())
            && (l["accountId"] != b["accountId"] || r["accountId"] != b["accountId"])
        {
            return None;
        }
        let (before, left, right) = (
            b.get("splits")?.as_array()?,
            l.get("splits")?.as_array()?,
            r.get("splits")?.as_array()?,
        );
        if before.is_empty() && left.is_empty() && right.is_empty() {
            let amount = three(Some(&b["amount"]), Some(&l["amount"]), Some(&r["amount"]))
                .unwrap_or_else(|| {
                    cx.displaced_here("amount");
                    Some(&l["amount"])
                })?;
            return Some((amount.clone(), b["splits"].clone()));
        }
        if let Some((pending, lines)) = keyed_distribution(cx, id, before, left, right) {
            let total = lines
                .as_array()?
                .iter()
                .try_fold(0i64, |sum, line| sum.checked_add(line["amount"].as_i64()?))?;
            let amount = if lines.as_array()?.is_empty() {
                (if pending { l } else { r })["amount"].clone()
            } else {
                Value::from(total)
            };
            return Some((amount, lines));
        }
        if before.len() != left.len() || before.len() != right.len() {
            return None;
        }
        let (li, ri) = (alignment(before, left)?, alignment(before, right)?);
        let mut left_money = l["amount"] != b["amount"];
        let mut right_money = r["amount"] != b["amount"];
        let mut differ = l["amount"] != r["amount"];
        for (i, x) in before.iter().enumerate() {
            let (y, z) = (&left[li[i]], &right[ri[i]]);
            for v in [x, y, z] {
                if !v["reimburses"].is_null()
                    || v["transferAccountId"].is_string() != x["transferAccountId"].is_string()
                    || v["amount"].as_i64()?.signum() != x["amount"].as_i64()?.signum()
                {
                    return None;
                }
            }
            left_money |= y["amount"] != x["amount"];
            right_money |= z["amount"] != x["amount"];
            differ |= y["amount"] != z["amount"];
        }
        let moved = |idx: &[usize]| idx.iter().copied().ne(0..idx.len());
        if (left_money && right_money && differ) || (moved(&li) && moved(&ri) && li != ri) {
            cx.displaced_here("split allocation");
        }
        let order = if moved(&li) { &li } else { &ri };
        let mut result = vec![Value::Null; before.len()];
        for (i, x) in before.iter().enumerate() {
            let (y, z) = (&left[li[i]], &right[ri[i]]);
            let mut line = merge_line(cx, id, x, y, z)?;
            line["amount"] = if left_money {
                &y["amount"]
            } else {
                &z["amount"]
            }
            .clone();
            result[order[i]] = line;
        }
        Some((
            if left_money { l } else { r }["amount"].clone(),
            Value::Array(result),
        ))
    }
    // Legacy files never acquire unrelated identities on read. A committed
    // split edit names each attributable survivor from the common snapshot.
    // Use those names on the old image for this replay only.
    if let Some(lines) = base.get_mut("splits").and_then(Value::as_array_mut) {
        let adopted: std::collections::HashSet<_> = [&*local, &*remote]
            .into_iter()
            .filter_map(|m| m.get("splits")?.as_array())
            .flatten()
            .filter_map(line_key)
            .filter(|s| s.starts_with("lg-origin-"))
            .collect();
        if !adopted.is_empty() {
            for (i, line) in lines.iter_mut().enumerate() {
                if line_key(line).is_none() {
                    let key = crate::split_identity::legacy_id(id, i, line);
                    if adopted.contains(key.as_str()) {
                        line["legId"] = Value::String(key);
                    }
                }
            }
        }
    }
    endpoints(cx, base, local, remote);
    // Moving an ordinary purchase (possibly resetting its old account's
    // status) is independent even of a resplit or a change of sign.
    if [&*base, &*local, &*remote].iter().all(|row| {
        row.get("transferAccountId").is_none_or(Value::is_null)
            && row
                .get("splits")
                .and_then(Value::as_array)
                .is_some_and(|lines| {
                    lines
                        .iter()
                        .all(|x| x["transferAccountId"].is_null() && x["reimburses"].is_null())
                })
    }) && (base["accountId"] != local["accountId"] || base["accountId"] != remote["accountId"])
    {
        let chosen = if local["accountId"] != base["accountId"] {
            &*local
        } else {
            &*remote
        };
        let account = chosen["accountId"].clone();
        let status = chosen.get("status").cloned();
        if remote["accountId"] != base["accountId"] && remote["accountId"] != account {
            cx.displaced_here("source account");
        }
        for row in [&mut *base, &mut *local, &mut *remote] {
            row.insert("accountId".into(), account.clone());
            put(row, "status", status.clone());
        }
    }
    if let Some((amount, splits)) = plan(cx, id, base, local, remote) {
        for row in [base, local, remote] {
            row.insert("amount".into(), amount.clone());
            row.insert("splits".into(), splits.clone());
        }
    } else if (local.get("amount") != base.get("amount")
        || local.get("splits") != base.get("splits"))
        && (remote.get("amount") != base.get("amount")
            || remote.get("splits") != base.get("splits"))
    {
        // Ambiguous historical line correspondence or incompatible structures.
        // Do not pair the allocation of one side with the total of the other.
        cx.displaced_here("allocation");
        for key in ["amount", "splits"] {
            put(remote, key, local.get(key).cloned());
        }
    }
}

// Bank row ownership is narrower than a transaction. In particular the
// destination of a split transfer has no parent bankImportMatches entry.
pub(super) use crate::ordered_edits::actions::legacy::{matches,unmatch};

/// Check newly inferred bank evidence against the actual merged posting,
/// including split legs, even when a different leg was already matched.
pub(super) fn check_matches(
    cx: &mut Cx,
    base: &Object,
    local: &Object,
    remote: &Object,
    out: &mut Object,
) {
    let existing = matches(base);
    // Different statement rows matched concurrently to the same leg
    // compete for that leg. Keep prior aliases and sequential explicit
    // matches from other sources, including rows without a bank FIT key.
    let fit = |row: &Object, id: &str| {
        row.get("bankImportRows")
            .and_then(|m| m.get(id))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    for (loser, leg) in matches(remote) {
        if matches!(leg, Leg::Split(..)) || existing.iter().any(|(_, l)| l == &leg) {
            continue;
        }
        let Some(old_fit) = fit(remote, &loser) else {
            continue;
        };
        if matches(local).iter().any(|(winner, l)| {
            l == &leg && winner != &loser && fit(local, winner).is_some_and(|v| v != old_fit)
        }) {
            unmatch(out, remote, local, &loser);
            cx.displaced_here("bank ownership");
        }
    }
    for (source, other) in [(remote, local), (local, remote)] {
        for (id, leg) in matches(source) {
            if existing.iter().any(|(prior, l)| prior == &id && l == &leg) {
                continue;
            }
            let Some(matched) = leg.read(source) else {
                continue;
            };
            let valid = leg
                .read(out)
                .is_some_and(|current| current.get("amount") == matched.get("amount"));
            if !valid {
                unmatch(out, source, other, &id);
                cx.displaced_here("bank eligibility");
            }
        }
    }
}
