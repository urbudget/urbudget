//! Automatic label resolution (plan section 5.1, steps 2–5). A subcategory is detail, never money:
//! two devices disagreeing only about it never ask. For lines that correspond under the same
//! parent, equal values win once; a change from the base wins, a clear included; two different
//! changes keep the merging device's (local) value, and the other is listed in
//! `Merged::recovery` so the service keeps the incoming version as a restorable copy first.
//!
//! - **Money and templates.** A transaction's money group, and a schedule's template, are compared
//!   without their lines' `subcategoryId`. When that comparison merges, the labels are
//!   reattached line by line: lines correspond by a unique `legId`, else by an unchanged ordered
//!   structure with distinct lines, else as the one line both have. A line whose parent changed
//!   never inherits the old parent's label. A label change that finds no line (ambiguous
//!   identity, or a move against a relabel of the old parent) leaves the whole unit to review.
//! - **Payees and rules.** The `{categoryId, subcategoryId}` pair, through 03b's `merge_pair` and
//!   `take_pair`: under a shared parent the child settles as above; different parents are one
//!   reviewed choice between complete pairs; the result is always one side's whole pair.
//! - **Definitions.** Competing renames of one subcategory keep this device's name.
//! - **No ancestry.** An absent label is not an intentional clear: a sole label wins, and of two
//!   competing ones a valid one, then this device's.
use super::{three, Cx, LabelLoss};
use crate::subcategories::REFERENCE;
use serde_json::Value;
use std::collections::HashMap;

/// Whether a unit both sides changed differently may settle as labels.
pub(super) fn settles(kind: &str, unit: &[String]) -> bool {
    match kind {
        "transaction" => unit[0] == "amount",
        "schedule" => unit.len() == 1 && unit[0] == "transaction",
        "payee" | "payeeRule" => unit.len() == 2 && unit[0] == "categoryId" && unit[1] == REFERENCE,
        "subcategory" => unit.len() == 1 && unit[0] == "name",
        _ => false,
    }
}

/// The settled unit, or `None` when it still needs the person.
pub(super) fn settle(
    cx: &mut Cx,
    kind: &'static str,
    id: &str,
    unit: &[String],
    bv: Option<&[Option<Value>]>,
    lv: &[Option<Value>],
    rv: &[Option<Value>],
) -> Option<Vec<Option<Value>>> {
    match kind {
        "payee" | "payeeRule" => pair(cx, kind, id, bv, lv, rv),
        "subcategory" => {
            // Competing renames: this device's name; the other one is recoverable.
            cx.losses.push(LabelLoss {
                kind,
                id: id.to_owned(),
                field: "name",
                local: lv[0].clone().unwrap_or(Value::Null),
                remote: rv[0].clone().unwrap_or(Value::Null),
            });
            Some(lv.to_vec())
        }
        _ => lines(cx, kind, id, unit, bv, lv, rv),
    }
}

fn child(line: &Value) -> Option<&Value> {
    line.get(REFERENCE).filter(|v| !v.is_null())
}
fn parent(line: &Value) -> Option<&str> {
    line.get("categoryId").and_then(Value::as_str)
}
fn leg(line: &Value) -> Option<&str> {
    line.get("legId").and_then(Value::as_str)
}
fn strip_line(line: &Value) -> Value {
    let mut line = line.clone();
    if let Some(o) = line.as_object_mut() {
        o.remove(REFERENCE);
    }
    line
}
fn strip_lines(lines: &Value) -> Value {
    match lines.as_array() {
        Some(a) => Value::Array(a.iter().map(strip_line).collect()),
        None => lines.clone(),
    }
}

/// Where a unit keeps its lines: `splits` in a transaction's money, `transaction.splits` in a
/// schedule's template.
fn lines_at(unit: &[String], values: &[Option<Value>]) -> Vec<Value> {
    let at = unit.iter().position(|k| k == "splits" || k == "transaction");
    let value = at.and_then(|i| values[i].as_ref());
    let lines = match unit.get(at.unwrap_or(0)).map(String::as_str) {
        Some("transaction") => value.and_then(|t| t.get("splits")),
        _ => value,
    };
    lines.and_then(Value::as_array).cloned().unwrap_or_default()
}
fn lines_mut<'a>(unit: &[String], values: &'a mut [Option<Value>]) -> Option<&'a mut Vec<Value>> {
    let at = unit.iter().position(|k| k == "splits" || k == "transaction")?;
    let transaction = unit[at] == "transaction";
    let value = values[at].as_mut()?;
    let lines = if transaction { value.get_mut("splits")? } else { value };
    lines.as_array_mut()
}
/// The unit as matching compares it: every line without its label.
fn stripped(unit: &[String], values: &[Option<Value>]) -> Vec<Option<Value>> {
    unit.iter()
        .zip(values)
        .map(|(k, v)| match (k.as_str(), v) {
            ("splits", Some(lines)) => Some(strip_lines(lines)),
            ("transaction", Some(Value::Object(t))) => {
                let mut t = t.clone();
                if let Some(lines) = t.get("splits").map(strip_lines) {
                    t.insert("splits".into(), lines);
                }
                Some(Value::Object(t))
            }
            _ => v.clone(),
        })
        .collect()
}

/// For each line of `from`, the line of `to` that is the same line: by a `legId` unique on both,
/// else by an unchanged ordered structure whose lines are distinct, else the one line of each.
/// `None` where identity can't be shown; a label is never moved by position alone.
fn correspond(from: &[Value], to: &[Value]) -> Vec<Option<usize>> {
    fn unique(lines: &[Value]) -> HashMap<&str, Option<usize>> {
        let mut legs: HashMap<&str, Option<usize>> = HashMap::new();
        for (i, l) in lines.iter().enumerate() {
            if let Some(id) = leg(l) {
                legs.entry(id).and_modify(|slot| *slot = None).or_insert(Some(i));
            }
        }
        legs
    }
    let (from_legs, to_legs) = (unique(from), unique(to));
    let key = |l: &Value| (parent(l).map(str::to_owned), l.get("transferAccountId").and_then(Value::as_str).map(str::to_owned));
    let distinct = {
        let mut keys: Vec<_> = from.iter().map(key).collect();
        keys.sort();
        keys.windows(2).all(|w| w[0] != w[1])
    };
    let same_shape = from.len() == to.len()
        && (from.iter().zip(to).all(|(a, b)| strip_line(a) == strip_line(b))
            || (distinct && from.iter().zip(to).all(|(a, b)| key(a) == key(b))));
    from.iter()
        .enumerate()
        .map(|(i, l)| {
            if let Some(id) = leg(l).filter(|id| from_legs.get(id).is_some_and(Option::is_some)) {
                return to_legs.get(id).copied().flatten();
            }
            if same_shape && leg(&to[i]).is_none_or(|id| leg(l) == Some(id)) {
                return Some(i);
            }
            (from.len() == 1 && to.len() == 1 && leg(l).is_none() && leg(&to[0]).is_none()).then_some(0)
        })
        .collect()
}

/// Step 4's rule for one label. `base`: `Some(value)` when the line has a common ancestor under
/// the same parent (`Some(None)`: it had no label), `None` when it has none.
pub(super) fn label(
    cx: &mut Cx,
    loss: (&'static str, &str),
    category: Option<&str>,
    base: Option<Option<&Value>>,
    local: Option<&Value>,
    remote: Option<&Value>,
) -> Option<Value> {
    let decided = match base {
        Some(b) => three(b, local, remote),
        None if local == remote => Some(local),
        // Absent legacy data is not an intentional clear.
        None if local.is_none() => Some(remote),
        None if remote.is_none() => Some(local),
        None => {
            let valid = |v: &Value| {
                v.as_str().and_then(|id| cx.definitions.get(id)).is_some_and(|d| Some(d.category_id.as_str()) == category)
            };
            match (valid(local.unwrap()), valid(remote.unwrap())) {
                (false, true) => Some(remote),
                (true, false) => Some(local),
                _ => None,
            }
        }
    };
    match decided {
        Some(v) => v.cloned(),
        None => {
            cx.losses.push(LabelLoss {
                kind: loss.0,
                id: loss.1.to_owned(),
                field: "subcategoryId",
                local: local.cloned().unwrap_or(Value::Null),
                remote: remote.cloned().unwrap_or(Value::Null),
            });
            local.cloned()
        }
    }
}

/// A transaction's money group or a schedule's template both sides changed.
fn lines(
    cx: &mut Cx,
    kind: &'static str,
    id: &str,
    unit: &[String],
    bv: Option<&[Option<Value>]>,
    lv: &[Option<Value>],
    rv: &[Option<Value>],
) -> Option<Vec<Option<Value>>> {
    let (sb, sl, sr) = (bv.map(|b| stripped(unit, b)), stripped(unit, lv), stripped(unit, rv));
    // The money itself must merge: one side's change, or the same on both.
    let money = three(sb.as_ref(), Some(&sl), Some(&sr))??;
    let skeleton_is_local = std::ptr::eq(money, &sl) && sl != sr;
    let (skeleton, other) = if skeleton_is_local { (lv, rv) } else { (rv, lv) };
    let s_lines = lines_at(unit, skeleton);
    let o_lines = lines_at(unit, other);
    let b_lines = bv.map(|b| lines_at(unit, b));
    let s_to_o = correspond(&s_lines, &o_lines);
    let s_to_b = b_lines.as_ref().map(|b| correspond(&s_lines, b));
    let o_to_b = b_lines.as_ref().map(|b| correspond(&o_lines, b));
    // Every label the other side changed must land on its own line, under the same parent.
    for (j, o) in o_lines.iter().enumerate() {
        let was = match (&b_lines, &o_to_b) {
            (Some(b), Some(map)) => map[j].map(|k| &b[k]).filter(|w| parent(w) == parent(o)),
            _ => None,
        };
        let changed = match was {
            Some(w) => child(w) != child(o),
            None => child(o).is_some(),
        };
        let placed = s_to_o.iter().enumerate().any(|(i, m)| *m == Some(j) && parent(&s_lines[i]) == parent(o));
        if changed && !placed {
            return None;
        }
    }
    let mut out = skeleton.to_vec();
    let mut settled = s_lines.clone();
    for (i, s) in s_lines.iter().enumerate() {
        let Some(o) = s_to_o[i].map(|j| &o_lines[j]).filter(|o| parent(o) == parent(s)) else { continue };
        let base = match (&b_lines, &s_to_b) {
            (Some(b), Some(map)) => map[i].map(|k| &b[k]).filter(|w| parent(w) == parent(s)).map(child),
            _ => None,
        };
        let (local, remote) = if skeleton_is_local { (child(s), child(o)) } else { (child(o), child(s)) };
        let chosen = label(cx, (kind, id), parent(s), base, local, remote);
        if let Some(line) = settled[i].as_object_mut() {
            match chosen {
                Some(v) => line.insert(REFERENCE.into(), v),
                None => line.remove(REFERENCE),
            };
        }
    }
    if let Some(lines) = lines_mut(unit, &mut out) {
        *lines = settled;
    }
    Some(out)
}

/// A payee's or rule's `[categoryId, subcategoryId]` both sides changed. 03b's
/// [`merge_pair`](crate::payee_rules::merge_pair) chooses between the two whole pairs, and the
/// chosen one is copied whole ([`take_pair`](crate::payee_rules::take_pair)): fields never come
/// from opposite sides. Different categories are one reviewed choice (`None`); within one
/// category step 4 decides whose child stays, this device's on a tie.
fn pair(
    cx: &mut Cx,
    kind: &'static str,
    id: &str,
    bv: Option<&[Option<Value>]>,
    lv: &[Option<Value>],
    rv: &[Option<Value>],
) -> Option<Vec<Option<Value>>> {
    use crate::payee_rules::{merge_pair, take_pair, PairMerge};
    fn record(unit: &[Option<Value>]) -> Value {
        let mut out = serde_json::Map::new();
        for (key, value) in ["categoryId", REFERENCE].iter().zip(unit) {
            if let Some(value) = value {
                out.insert((*key).into(), value.clone());
            }
        }
        Value::Object(out)
    }
    fn present(v: &Option<Value>) -> Option<&Value> {
        v.as_ref().filter(|v| !v.is_null())
    }
    let category = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).map(str::to_owned);
    let take_cloud = match merge_pair(bv.map(record).as_ref(), &record(lv), &record(rv)) {
        PairMerge::Same => false,
        PairMerge::Cloud => true,
        // Different parents, or a move against a relabel of the old parent: one reviewed choice.
        PairMerge::Review => return None,
        // Only this device changed the pair (the other's equals the base): this device's.
        PairMerge::Local if category(&lv[0]) != category(&rv[0]) => false,
        // Both changed within one category: a change from the common base wins, an absent label
        // is no clear without ancestry, and two different children keep this device's (the other
        // is listed for recovery).
        PairMerge::Local => {
            let parent = category(&lv[0]);
            let base = bv.filter(|b| category(&b[0]) == parent).map(|b| present(&b[1]));
            let chosen = label(cx, (kind, id), parent.as_deref(), base, present(&lv[1]), present(&rv[1]));
            chosen.as_ref() != present(&lv[1]) && chosen.as_ref() == present(&rv[1])
        }
    };
    let (side, other) = if take_cloud { (rv, lv) } else { (lv, rv) };
    let mut chosen = record(other);
    take_pair(&mut chosen, &record(side));
    // As the chosen side wrote its category (absent or null), with the child `take_pair` copied.
    Some(vec![side[0].clone(), chosen.get(REFERENCE).cloned()])
}
