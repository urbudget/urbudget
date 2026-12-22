//! A scheduled transaction merges like one already entered: its amount and its lines agree
//! after any two edits, and an account or category it still uses is never lost under it.
use super::*;
use crate::schedules::Schedule;

const KEY: &str = "schedules";
const TEMPLATE: &str = "transaction";

fn rows(value: Option<&Value>) -> impl Iterator<Item = &Value> {
    value.and_then(Value::as_array).into_iter().flatten()
}

/// One line always carries the whole amount. Leaving it out of a change of amount keeps the
/// category another device chose for it meanwhile.
pub(super) fn narrow(fields: &mut Fields, before: &Value, after: &Value) {
    let line = |schedule: &Value| {
        let lines = schedule.get(TEMPLATE)?.get("splits")?.as_array()?;
        let [line] = lines.as_slice() else { return None };
        let mut line = line.as_object()?.clone();
        line.remove("amount");
        Some(line)
    };
    if let Some(Write::Object(template)) = fields.get_mut(TEMPLATE) {
        if line(before).is_some_and(|old| line(after) == Some(old)) {
            template.remove("splits");
        }
    }
}

/// The templates whose accounts or lines this edit writes.
pub(super) fn templates(extras: &Fields, next: &Patch) -> Result<Vec<Transaction>> {
    let writes = |id: &str| match extras.get(KEY) {
        Some(Write::Rows { edits, .. }) => match edits.get(id) {
            Some(Write::Set(_)) => true,
            Some(Write::Object(fields)) => match fields.get(TEMPLATE) {
                Some(Write::Object(fields)) => fields
                    .keys()
                    .any(|k| matches!(k.as_str(), "accountId" | "transferAccountId" | "splits")),
                write => write.is_some(),
            },
            _ => false,
        },
        write => write.is_some(),
    };
    rows(next.extras.as_ref().and_then(|e| e.set.get(KEY)))
        .filter(|row| row["id"].as_str().is_some_and(&writes))
        .map(|row| serde_json::from_value(row[TEMPLATE].clone()).map_err(error))
        .collect()
}

/// The schedules that would still be there after this edit, apart from those it writes itself.
pub(super) fn others(b: &Budget, extras: &Fields) -> Result<Vec<Schedule>> {
    let mut list = crate::schedules::read(b)?;
    match extras.get(KEY) {
        Some(Write::Rows { edits, .. }) => list.retain(|s| !edits.contains_key(&s.id)),
        Some(_) => list.clear(),
        None => {}
    }
    Ok(list)
}

/// Applies the edit's schedules, and returns the templates it leaves behind.
pub(super) fn apply(b: &mut Budget, extras: &mut Fields, version: u8) -> Result<Vec<Transaction>> {
    let Some(write) = extras.remove(KEY) else {
        return Ok(vec![]);
    };
    let mut own = Fields::new();
    own.insert(KEY.into(), write);
    update(&mut b.extra, &mut own, version)?;
    let mut left = vec![];
    if let Some(Write::Rows { edits, .. }) = own.get_mut(KEY) {
        let list = b.extra.get_mut(KEY).and_then(Value::as_array_mut);
        for row in list.into_iter().flatten() {
            let Some(edit) = row["id"].as_str().and_then(|id| edits.get_mut(id)) else {
                continue;
            };
            let template = match edit {
                Write::Object(fields) => match fields.get_mut(TEMPLATE) {
                    Some(Write::Object(fields)) => Some(fields),
                    Some(_) => None,
                    None => continue,
                },
                _ => None,
            };
            let Some(t) = row[TEMPLATE].as_object_mut() else {
                return Err("Invalid schedule".into());
            };
            settle(t, template)?;
            left.push(serde_json::from_value(row[TEMPLATE].clone()).map_err(error)?);
        }
    }
    extras.append(&mut own);
    Ok(left)
}

/// One line takes the schedule's amount; several add up to it.
fn settle(t: &mut Object, written: Option<&mut Fields>) -> Result<()> {
    let amount = t.get("amount").cloned().unwrap_or_default();
    let Some(lines) = t.get_mut("splits").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let (key, value) = match lines.as_mut_slice() {
        [] => return Ok(()),
        [line] if line["amount"] == amount => return Ok(()),
        [line] => {
            line["amount"] = amount;
            ("splits", Value::Array(lines.clone()))
        }
        lines => {
            let sum = lines
                .iter()
                .try_fold(0i64, |v, l| v.checked_add(l["amount"].as_i64()?))
                .ok_or("Invalid split amount")?;
            if amount == json!(sum) {
                return Ok(());
            }
            t.insert("amount".into(), json!(sum));
            ("amount", json!(sum))
        }
    };
    if let Some(fields) = written {
        fields.insert(key.into(), Write::Set(value));
    }
    Ok(())
}
