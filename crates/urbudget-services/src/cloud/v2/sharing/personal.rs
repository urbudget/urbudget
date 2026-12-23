//! One person's own part of a shared budget, exchanged between their devices alone.
//!
//! It is kept in cells sealed with the account's key, each written in order: a device replaces
//! cells only when it has seen everything before them. Which fields are whose is the engine's to
//! say (`urbudget_core::audience`).
use super::*;
use urbudget_core::audience::{cell, Personal};
use urbudget_core::sync_storage::OwnRecord;

fn aad(account: &str, uid: &str, cell: &str, version: u64) -> Vec<u8> {
    canonical(&json!(["urbudget/personal/1", account, uid, cell, version])).into_bytes()
}
pub(super) fn seal(key: &crypto::Key, account: &str, uid: &str, cell: &str, version: u64, value: &impl Serialize) -> Result<String> {
    Ok(BASE64.encode(crypto::seal(key, &aad(account, uid, cell, version), &publish::pack(value)?)?))
}
pub(super) fn open<T: serde::de::DeserializeOwned>(key: &crypto::Key, account: &str, uid: &str, cell: &str, version: u64, sealed: &str) -> Result<T> {
    let bytes = BASE64.decode(sealed).map_err(|_| BAD_KEY)?;
    let plain = crypto::open(key, &aad(account, uid, cell, version), &bytes).map_err(|_| BAD_KEY)?;
    serde_json::from_slice(&crypto::decompress(&plain)?).map_err(|e| e.to_string())
}
/// Another of this person's devices wrote first. Its cells arrive with the next pass.
pub(in super::super) fn changed_elsewhere(error: &str) -> bool {
    error.starts_with("personal_changed:")
}
pub(super) async fn post(transport: &Transport<'_>, b: &Value, uid: &str, after: u64, cells: Value) -> Result<u64> {
    let answer: Value = transport.response(transport.scoped(Method::POST, "/sharing/personal", b)?
        .json(&json!({"uid":uid,"after":after,"cells":cells}))).await?.json().await.map_err(|e| e.to_string())?;
    answer["stamp"].as_u64().filter(|stamp| *stamp == after + 1).ok_or_else(|| BAD_KEY.into())
}

/// What the person's devices agree on now, from what this one last knew.
pub(in super::super) async fn pull(transport: &Transport<'_>, b: &Value, key: &crypto::Key, uid: &str, own: OwnRecord) -> Result<OwnRecord> {
    let account = string(b, "accountId")?;
    let mut last = String::new();
    'again: for _ in 0..4 {
        let (mut from, mut stamp, mut cells) = (String::new(), None, BTreeMap::<String, Personal>::new());
        loop {
            let page: Value = transport.response(transport.scoped(Method::GET, &format!("/sharing/personal/{uid}"), b)?
                .query(&[("after", own.stamp.to_string()), ("from", from.clone())])).await?.json().await.map_err(|e| e.to_string())?;
            let now = page["stamp"].as_u64().filter(|now| *now >= own.stamp).ok_or("The server returned an earlier record of this budget.")?;
            if stamp.is_some_and(|before| before != now) {
                last = "personal_changed: The record changed during download.".into();
                continue 'again;
            }
            stamp = Some(now);
            let rows = page["cells"].as_array().ok_or("Invalid personal record.")?;
            if rows.is_empty() && page["more"] == true { return Err("Invalid personal record.".into()); }
            for row in rows {
                let (name, version) = (string(row, "cell")?, row["version"].as_u64().unwrap_or_default());
                let valid = name == "trust" || name.strip_prefix('p').and_then(|s| s.parse::<u64>().ok())
                    .is_some_and(|n| n < urbudget_core::audience::CELLS && name == format!("p{n}"));
                if !valid || version <= own.stamp || version > now || name <= from {
                    return Err("Invalid personal record.".into());
                }
                if name != "trust" {
                    let mut entries: Personal = open(key, &account, uid, &name, version, &string(row, "sealed")?)?;
                    entries.retain(|entry, _| cell(entry) == name);
                    cells.insert(name.clone(), entries);
                }
                from = name;
            }
            if page["more"] != true {
                break;
            }
        }
        let mut own = own;
        if !cells.is_empty() {
            own.known.retain(|entry, _| !cells.contains_key(&cell(entry)));
            own.known.extend(cells.into_values().flatten());
        }
        own.view.protect(&own.known);
        own.stamp = stamp.unwrap_or_default();
        return Ok(own);
    }
    Err(last)
}

/// The cells `next` changes, whole.
fn changed(known: &Personal, next: &Personal) -> BTreeMap<String, Personal> {
    let differs = |entry: &String| known.get(entry) != next.get(entry);
    let mut cells: BTreeMap<String, Personal> = known.keys().filter(|e| differs(e)).chain(next.keys().filter(|e| differs(e)))
        .map(|entry| (cell(entry), Personal::new())).collect();
    if !cells.is_empty() {
        for (entry, value) in next {
            if let Some(entries) = cells.get_mut(&cell(entry)) { entries.insert(entry.clone(), value.clone()); }
        }
    }
    cells
}
/// What one request carries, under the server's limit.
const ROOM: usize = 5_500_000;
const MAX_CELL: usize = 1_500_000;
/// Writes `next` in place of what the devices agreed on, and answers with the new agreement.
pub(in super::super) async fn push(transport: &Transport<'_>, b: &Value, key: &crypto::Key, uid: &str, mut own: OwnRecord, next: Personal) -> Result<OwnRecord> {
    let account = string(b, "accountId")?;
    let mut waiting: Vec<_> = changed(&own.known, &next).into_iter().collect();
    while !waiting.is_empty() {
        let (mut batch, mut size) = (serde_json::Map::new(), 0);
        while let Some((name, entries)) = waiting.last() {
            let sealed = seal(key, &account, uid, name, own.stamp + 1, entries)?;
            if sealed.len() > MAX_CELL {
                return Err("PAYLOAD_TOO_LARGE: This budget exceeds the sync limit. Your edits are saved on this device; reduce the budget before syncing it.".into());
            }
            if size + sealed.len() > ROOM {
                break;
            }
            size += sealed.len();
            batch.insert(name.clone(), json!(sealed));
            waiting.pop();
        }
        own.stamp = post(transport, b, uid, own.stamp, Value::Object(batch)).await?;
    }
    own.known = next;
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_sends_the_cells_it_falls_in_whole_and_no_others() {
        let mut known: Personal = (0..200).map(|i| (format!("t/{i}"), json!({"importedPayee":i}))).collect();
        assert!(changed(&known, &known).is_empty());
        let mut next = known.clone();
        next.insert("t/7".into(), json!({"importedPayee":"new"}));
        let cells = changed(&known, &next);
        assert_eq!(cells.keys().collect::<Vec<_>>(), [&cell("t/7")]);
        assert_eq!(cells[&cell("t/7")].len(), known.keys().filter(|e| cell(e) == cell("t/7")).count());
        // The last entry of a cell went: the cell is sent empty, so it goes elsewhere too.
        known = Personal::from([("b/assistantNotes".into(), json!(["a"]))]);
        assert_eq!(changed(&known, &Personal::new())[&cell("b/assistantNotes")], Personal::new());
    }

    #[test]
    fn a_cell_opens_only_as_itself() {
        let sealed = seal(&[1; 32], "a", "uid", "p3", 4, &json!({"t/1":1})).unwrap();
        assert_eq!(open::<Value>(&[1; 32], "a", "uid", "p3", 4, &sealed).unwrap(), json!({"t/1":1}));
        for (key, account, uid, cell, version) in [([2; 32], "a", "uid", "p3", 4), ([1; 32], "b", "uid", "p3", 4),
            ([1; 32], "a", "other", "p3", 4), ([1; 32], "a", "uid", "p4", 4), ([1; 32], "a", "uid", "p3", 3)] {
            assert!(open::<Value>(&key, account, uid, cell, version, &sealed).is_err());
        }
    }
}
