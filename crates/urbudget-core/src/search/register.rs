//! The register's reads (docs/plans/2026-12-17-search-review/register-contract.md, section 3): one
//! prepared [`RegisterIndex`] per budget revision, kept behind a handle, and a query per keystroke
//! that reads it without the store, its lock or a copy of the ledger.
//!
//! Phones reach these through `Runtime::dispatch` (`register_prepare`, `register_query`,
//! `register_release`, all independent of the command lock); the desktop through Tauri commands of
//! the same names. Errors start with an untranslated prefix a client matches:
//! `REGISTER_NO_INDEX:` (prepare again) and `REGISTER_BAD_QUERY:` (a bug).
use super::matcher::{Matches, RegisterIndex};
use super::query::{Query, ResolvedQuery};
use crate::domain::Budget;
use crate::gate::Permit;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

/// How many prepared indexes stay open: a register queries the last revision's while the next
/// prepares, and an iPad or a second window has its own.
pub const KEEP: usize = 4;

/// The open register indexes, newest last.
#[derive(Default)]
pub struct RegisterReads {
    open: Mutex<Open>,
    recent: Mutex<Weak<RegisterIndex>>,
}
#[derive(Default)]
struct Open {
    next: u64,
    indexes: VecDeque<(String, Arc<RegisterIndex>, Permit)>,
}

impl RegisterReads {
    /// Search and the register can display the same draft. A save token alone can't
    /// identify it. Share only identical, immutable matcher contents, and keep no
    /// private rows alive once both callers have released them. This comparison
    /// runs during preparation, outside the handle and query locks.
    pub fn share(&self, index: Arc<RegisterIndex>) -> Arc<RegisterIndex> {
        let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(current) = recent.upgrade().filter(|other| **other == *index) {
            return current;
        }
        *recent = Arc::downgrade(&index);
        index
    }

    /// Indexes `budget` (read at `revision`, the store's token) and keeps it under a new handle;
    /// the oldest goes once more than [`KEEP`] are open. The reply's `ids` and `schedules` are
    /// what every query's bitsets are over. `permit` is the budget file's (`Store::permit`).
    pub fn prepare(&self, budget: &Budget, revision: &str, permit: Permit) -> Value {
        let index = self.share(Arc::new(RegisterIndex::prepare(budget)));
        let reply = json!({
            "revision": revision,
            "count": index.len(),
            "ids": index.ids(),
            "schedules": index.schedule_ids(),
        });
        let handle = {
            let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
            open.next += 1;
            let handle = format!("register-{}", open.next);
            open.indexes.push_back((handle.clone(), index, permit));
            while open.indexes.len() > KEEP {
                open.indexes.pop_front();
            }
            handle
        };
        let mut reply = reply;
        reply["handle"] = json!(handle);
        reply
    }

    /// The index behind `handle`, marked as the most recently used. One whose budget can't be read
    /// here any more is dropped: preparing again says why.
    pub fn index(&self, handle: &str) -> Result<Arc<RegisterIndex>, String> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        let at = open.indexes.iter().position(|(h, ..)| h == handle).ok_or_else(|| format!("REGISTER_NO_INDEX: {handle}"))?;
        let entry = open.indexes.remove(at).expect("found");
        if entry.2.check().is_err() { return Err(format!("REGISTER_NO_INDEX: {handle}")) }
        let index = entry.1.clone();
        open.indexes.push_back(entry);
        Ok(index)
    }

    /// `register_query`: `{handle, query, account, today}`.
    pub fn query(&self, params: &Value) -> Result<Value, String> {
        let text = |key: &str| params.get(key).and_then(Value::as_str);
        let handle = text("handle").ok_or("REGISTER_BAD_QUERY: handle")?;
        let today = text("today").ok_or("REGISTER_BAD_QUERY: today")?;
        let account = text("account").unwrap_or("");
        let query: Query = serde_json::from_value(params.get("query").cloned().unwrap_or_else(|| json!({})))
            .map_err(|e| format!("REGISTER_BAD_QUERY: {e}"))?;
        let index = self.index(handle)?;
        let resolved = ResolvedQuery::resolve(&query, account, today, index.format()).map_err(|e| format!("REGISTER_BAD_QUERY: {e}"))?;
        let matches = index.query(&resolved);
        Ok(reply(handle, &index, &matches))
    }

    /// `register_release`: `{handle}`, or `{all: true}` when the budget closes, the app locks or
    /// the profile changes.
    pub fn release(&self, params: &Value) {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if params.get("all").and_then(Value::as_bool) == Some(true) {
            open.indexes.clear();
        } else if let Some(handle) = params.get("handle").and_then(Value::as_str) {
            open.indexes.retain(|(h, ..)| h != handle);
        }
    }

    pub fn open_handles(&self) -> usize {
        self.open.lock().unwrap_or_else(|e| e.into_inner()).indexes.len()
    }
}

/// A query's reply, as the contract spells it.
pub fn reply(handle: &str, index: &RegisterIndex, m: &Matches) -> Value {
    let lines = |partial: &[(u32, Vec<u32>)]| -> Value {
        Value::Object(partial.iter().map(|(i, ordinals)| (i.to_string(), json!(ordinals))).collect::<Map<_, _>>())
    };
    json!({
        "handle": handle,
        "count": m.count,
        "receivingRows": m.receiving_rows,
        "members": m.members_base64(index.len()),
        "lines": lines(&m.partial),
        "scheduleCount": m.schedule_count,
        "scheduleMembers": m.schedule_members_base64(index.schedule_ids().len()),
        "scheduleLines": lines(&m.schedule_partial),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Budget {
        let fixture: Value = serde_json::from_str(include_str!("../../../../shared/fixtures/search-register.json")).unwrap();
        serde_json::from_value(fixture["budget"].clone()).unwrap()
    }

    #[test]
    fn prepare_query_and_release() {
        let reads = RegisterReads::default();
        let prepared = reads.prepare(&sample(), "token-1", Permit::default());
        assert_eq!(prepared["ids"], json!(["other", "small", "mixed", "credit", "legs", "dinner", "hotel", "payback"]));
        assert_eq!(prepared["schedules"], json!(["electric"]));
        let handle = prepared["handle"].as_str().unwrap().to_owned();
        let reply = reads.query(&json!({"handle": handle, "query": {"text": "apples"}, "account": "", "today": "2026-12-17"})).unwrap();
        assert_eq!(reply["count"], 1);
        assert_eq!(reply["members"], "BA==", "bit 2: mixed");
        assert_eq!(reply["lines"], json!({"2": [0]}));
        let savings = reads.query(&json!({"handle": handle, "query": {"text": "Reserve"}, "account": "savings", "today": "2026-12-17"})).unwrap();
        assert_eq!((savings["count"].clone(), savings["receivingRows"].clone(), savings["lines"].clone()), (json!(1), json!(1), json!({"4": [1]})));
        let bad = reads.query(&json!({"handle": handle, "query": {"terms": [{"field": "mood", "value": "x"}]}, "today": "2026-12-17"}));
        assert!(bad.unwrap_err().starts_with("REGISTER_BAD_QUERY:"));
        reads.release(&json!({"handle": handle}));
        let gone = reads.query(&json!({"handle": handle, "query": {}, "today": "2026-12-17"}));
        assert!(gone.unwrap_err().starts_with("REGISTER_NO_INDEX:"));
    }

    #[test]
    fn the_oldest_index_goes_first() {
        let reads = RegisterReads::default();
        let b = sample();
        let handles: Vec<String> = (0..KEEP + 1).map(|n| reads.prepare(&b, &format!("t{n}"), Permit::default())["handle"].as_str().unwrap().to_owned()).collect();
        assert_eq!(reads.open_handles(), KEEP);
        assert!(reads.index(&handles[0]).is_err());
        // Using one keeps it: the next prepare drops the least recently used instead.
        reads.index(&handles[1]).unwrap();
        reads.prepare(&b, "t9", Permit::default());
        assert!(reads.index(&handles[1]).is_ok());
        assert!(reads.index(&handles[2]).is_err());
        reads.release(&json!({"all": true}));
        assert_eq!(reads.open_handles(), 0);
    }
}
