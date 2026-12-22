//! Net edits from the exact publication parent. The encrypted checkpoint supplies the
//! values for inserted records, replacement lists and order. Never address a row in
//! a different version by its position, or treat a missing property as JSON null.
use super::row_key;
use super::split_key;
use crate::domain::Budget;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

pub(crate) type Fields = BTreeMap<String, Change>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Change {
    Set(Value),
    Remove,
    Fields(Fields),
    Rows(Rows),
    // Positions are relative to this exact parent only. Concurrent edits to lists
    // need domain-specific identity (e.g. transfer legs) before combining them.
    Items(BTreeMap<usize, Change>),
    Replace,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct Rows {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    add: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    remove: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    edit: BTreeMap<String, Fields>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    reordered: bool,
}

fn rows<'a, T: PartialEq + Serialize>(
    old: &'a [T],
    new: &'a [T],
    key: impl Fn(&'a T) -> Option<&'a str>,
) -> Option<Rows> {
    let mut before = HashMap::with_capacity(old.len());
    for (i, row) in old.iter().enumerate() {
        if before.insert(key(row)?, (i, row)).is_some() {
            return None;
        }
    }
    let mut result = Rows::default();
    let mut last = None;
    for row in new {
        let id = key(row)?;
        if let Some((position, parent)) = before.remove(id) {
            result.reordered |= !result.add.is_empty() || last.is_some_and(|p| p > position);
            last = Some(position);
            if parent != row {
                let a = serde_json::to_value(parent).ok()?;
                let b = serde_json::to_value(row).ok()?;
                result
                    .edit
                    .insert(id.into(), fields(a.as_object()?, b.as_object()?));
            }
        } else {
            result.add.push(id.into());
        }
    }
    result.remove = before.into_keys().map(str::to_owned).collect();
    result.remove.sort();
    Some(result)
}

fn list<'a>(name: &str, a: &'a [Value], b: &'a [Value]) -> Change {
    if name == crate::posting_facts::KEY {
        // An account leg is a composite key. A claim arriving on another
        // leg must not shift the address of this leg's manual decision.
        let keyed = |rows: &[Value]| -> Option<Map<String, Value>> {
            let mut map = Map::new();
            for row in rows {
                let key = row.get("leg")?.to_string();
                if map.insert(key, row.clone()).is_some() { return None; }
            }
            Some(map)
        };
        return match (keyed(a), keyed(b)) {
            (Some(old), Some(new)) => Change::Fields(fields(&old, &new)),
            _ => Change::Replace,
        };
    }
    // A single transaction can contain both provider lines and new app
    // lines. Use the same priority for the description and replay.
    let key = |row: &'a Value| {
        if name == "splits" {
            split_key(row)
        } else {
            row[row_key(name)].as_str()
        }
    };
    let mut seen = std::collections::HashSet::new();
    if b.iter()
        .all(|v| v.as_str().is_some_and(|id| seen.insert(id)))
    {
        if let Some(r) = rows(a, b, Value::as_str) {
            return Change::Rows(r);
        }
    }
    seen.clear();
    if b.iter().all(|v| key(v).is_some_and(|id| seen.insert(id))) {
        if let Some(r) = rows(a, b, key) {
            return Change::Rows(r);
        }
    }
    if a.len() == b.len() {
        return Change::Items(
            a.iter()
                .zip(b)
                .enumerate()
                .filter_map(|(i, (x, y))| (x != y).then(|| (i, change("", Some(x), y))))
                .collect(),
        );
    }
    Change::Replace
}

fn change(name: &str, old: Option<&Value>, new: &Value) -> Change {
    match (old, new) {
        (Some(Value::Object(a)), Value::Object(b)) => Change::Fields(fields(a, b)),
        (None, Value::Object(b)) => Change::Fields(fields(&Map::new(), b)),
        (Some(Value::Array(a)), Value::Array(b)) => list(name, a, b),
        (None, Value::Array(b)) => list(name, &[], b),
        (_, Value::Object(_) | Value::Array(_)) => Change::Replace,
        (_, Value::String(s)) if s.len() > 256 => Change::Replace,
        _ => Change::Set(new.clone()),
    }
}

pub(crate) fn fields(old: &Map<String, Value>, new: &Map<String, Value>) -> Fields {
    let mut edits = Fields::new();
    for (k, v) in new {
        if old.get(k) != Some(v) {
            edits.insert(k.clone(), change(k, old.get(k), v));
        }
    }
    for k in old.keys().filter(|k| !new.contains_key(*k)) {
        edits.insert(k.clone(), Change::Remove);
    }
    edits
}

/// Use a direct successor's mask for records both sides edited. The checkpoint
/// is authoritative. Verify that replaying those fields covers every difference
/// before using the mask, including after normalization by the ledger.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn changed_keys(
    base: &Map<String, Value>,
    accepted: &Map<String, Value>,
    incoming: Option<&Value>,
    kind: &str,
    id: &str,
) -> std::collections::BTreeSet<String> {
    let list = match kind {
        "monthNote" => "ynabMonths".to_owned(),
        "subcategory" => "subcategories".to_owned(),
        "category" => "categories".to_owned(),
        _ => format!("{kind}s"),
    };
    if let Some(mask) = incoming.and_then(|v| v["fields"][&list]["rows"]["edit"][id].as_object()) {
        if base
            .keys()
            .chain(accepted.keys())
            .all(|k| mask.contains_key(k) || base.get(k) == accepted.get(k))
        {
            return mask
                .keys()
                .filter(|k| base.get(*k) != accepted.get(*k))
                .cloned()
                .collect();
        }
    }
    fields(base, accepted).into_keys().collect()
}

/// A single producer for all save paths. Typed lists avoid materializing two complete
/// JSON budgets for a one-field edit. Assignment identity is the month/category pair.
pub fn describe(parent: Option<&Budget>, next: &Budget) -> Value {
    let Some(base) = parent else {
        return json!({"version":1,"op":"checkpoint"});
    };
    let mut edits = fields(&base.extra, &next.extra);
    macro_rules! scalar {
        ($field:ident, $name:literal) => {
            if base.$field != next.$field {
                edits.insert($name.into(), Change::Set(json!(next.$field)));
            }
        };
    }
    scalar!(schema_version, "schemaVersion");
    scalar!(name, "name");
    scalar!(currency, "currency");
    macro_rules! collection {
        ($field:ident) => {
            if base.$field != next.$field {
                let c = rows(&base.$field, &next.$field, |v| Some(v.id.as_str()));
                edits.insert(
                    stringify!($field).into(),
                    c.map_or(Change::Replace, Change::Rows),
                );
            }
        };
    }
    collection!(accounts);
    collection!(categories);
    collection!(transactions);
    if base.assignments != next.assignments {
        let by_month = |b: &Budget| {
            let mut out = Map::new();
            for x in &b.assignments {
                out.entry(&x.month).or_insert_with(|| json!({}))[&x.category_id] = json!(x);
            }
            out
        };
        let before = by_month(base);
        let mut after = by_month(next);
        // Keep the key of the last assignment removed from a month.
        for month in before.keys() {
            after.entry(month).or_insert_with(|| json!({}));
        }
        let amounts = fields(&before, &after);
        if !amounts.is_empty() {
            edits.insert("assignments".into(), Change::Fields(amounts));
        }
    }
    json!({"version":1,"op":"update","fields":edits})
}
