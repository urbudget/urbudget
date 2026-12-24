//! Short-lived, display-only history. Every entry spans one committed
//! receive, even when that receive installed several pages. Never persist it.
use super::{hide, Collection, Connection, HashMap, HashSet, Patch, Result, Transaction};
use rusqlite::OptionalExtension;
use std::collections::VecDeque;

const REVISIONS: usize = 16;
const ROWS: usize = 256;
const BYTES: usize = 1024 * 1024;

// Same-connection access writes need not change the content revision.
type Access = Option<(String, String, i64, String)>;
pub(crate) fn access_stamp(db: &Connection) -> Result<Access> {
    if !crate::sync_storage::has_table(db, "resource_access")? {
        return Ok(None);
    }
    db.query_row(
        "SELECT account_id,grant_id,revision,role FROM resource_access WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .optional()
    .map_err(super::error)
}

struct Change {
    from: String,
    to: String,
    rows: Collection<Transaction>,
    bytes: usize,
}

pub(super) struct Incoming {
    pub access: Access,
    changes: VecDeque<Change>,
}

// Avoid allocating a second copy just to enforce the display budget.
#[derive(Default)]
struct Size(usize);
impl std::io::Write for Size {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if buf.len() > BYTES - self.0 {
            return Err(std::io::Error::other("Full refresh required"));
        }
        self.0 += buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Incoming {
    pub fn new(access: Access) -> Self {
        Self {
            access,
            changes: VecDeque::new(),
        }
    }
    pub fn clear(&mut self) {
        self.changes.clear();
    }
    pub fn record(
        &mut self,
        access: Access,
        from: &str,
        to: &str,
        eligible: bool,
        mut patch: Patch,
    ) {
        let unchanged = self.access == access;
        self.access = access;
        let Some(mut rows) = patch.transactions.take() else {
            return self.clear();
        };
        let mut count = rows.upsert.len() + rows.delete.len();
        if !eligible
            || !unchanged
            || from == to
            || !patch.is_empty()
            || rows.order.is_some()
            || count > ROWS
        {
            return self.clear();
        }
        rows.upsert.iter_mut().for_each(hide);
        let mut size = Size::default();
        if serde_json::to_writer(&mut size, &rows).is_err() {
            return self.clear();
        }
        if self.changes.back().is_some_and(|last| last.to != from) {
            self.clear();
        }
        let mut bytes = size.0;
        for old in &self.changes {
            count += old.rows.upsert.len() + old.rows.delete.len();
            bytes += old.bytes;
        }
        while self.changes.len() >= REVISIONS || count > ROWS || bytes > BYTES {
            let old = self.changes.pop_front().expect("one change fits");
            count -= old.rows.upsert.len() + old.rows.delete.len();
            bytes -= old.bytes;
        }
        self.changes.push_back(Change {
            from: from.into(),
            to: to.into(),
            rows,
            bytes: size.0,
        });
    }

    pub fn since(&self, from: &str, to: &str) -> Option<Patch> {
        if self.changes.back()?.to != to || from == to {
            return None;
        }
        let start = self.changes.iter().position(|change| change.from == from)?;
        // Keep first insertion order and the last value. Deleting then
        // reinserting an existing row must move it to the tail on every host.
        let mut gone = HashSet::new();
        let mut delete = Vec::new();
        let mut index = HashMap::<&str, usize>::new();
        let mut writes = Vec::new();
        for change in self.changes.range(start..) {
            for id in &change.rows.delete {
                if gone.insert(id) {
                    delete.push(id.clone());
                }
                if let Some(i) = index.remove(id.as_str()) {
                    writes[i] = None;
                }
            }
            for row in &change.rows.upsert {
                if let Some(&i) = index.get(row.id.as_str()) {
                    writes[i] = Some(row);
                } else {
                    index.insert(&row.id, writes.len());
                    writes.push(Some(row));
                }
            }
        }
        Some(Patch {
            transactions: Some(Collection {
                upsert: writes.into_iter().flatten().cloned().collect(),
                delete,
                order: None,
            }),
            ..Patch::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{purchase, sample};

    fn edit(id: &str, size: usize) -> Patch {
        let mut row = purchase();
        row.id = id.into();
        row.memo = "x".repeat(size);
        Patch {
            transactions: Some(Collection {
                upsert: vec![row],
                delete: vec![],
                order: None,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn replay_every_base_after_updates_deletes_reinserts_and_appends() {
        let mut history = Incoming::new(None);
        let mut versions = vec![sample()];
        for (step, writes, deletes) in [
            (0, "abc", ""),
            (1, "bd", "a"),
            (2, "ace", "b"),
            (3, "bc", "d"),
            (4, "df", "a"),
            (5, "bca", "e"),
        ] {
            let before = versions.last().unwrap();
            let mut next = before.clone();
            next.transactions.retain(|t| !deletes.contains(&t.id));
            for id in writes.chars() {
                let mut update = edit(&id.to_string(), step);
                update.transactions.as_mut().unwrap().upsert[0].payee = step.to_string();
                update.apply(&mut next);
            }
            history.record(
                None,
                &step.to_string(),
                &(step + 1).to_string(),
                true,
                Patch::diff(before, &next),
            );
            for (i, base) in versions.iter().enumerate() {
                let mut replay = base.clone();
                history
                    .since(&i.to_string(), &(step + 1).to_string())
                    .unwrap()
                    .apply(&mut replay);
                assert_eq!(replay, next);
            }
            versions.push(next);
        }
    }

    #[test]
    fn eviction_retains_only_an_exact_bounded_suffix() {
        let mut h = Incoming::new(None);
        for n in 0..=REVISIONS {
            h.record(
                None,
                &n.to_string(),
                &(n + 1).to_string(),
                true,
                edit("id", n),
            );
        }
        let end = (REVISIONS + 1).to_string();
        assert!(h.since("0", &end).is_none());
        assert_eq!(
            h.since("1", &end)
                .unwrap()
                .transactions
                .unwrap()
                .upsert
                .len(),
            1
        );
        h.record(None, &end, "a", true, edit("one", BYTES / 2));
        h.record(None, "a", "b", true, edit("two", BYTES / 2));
        assert!(h.since(&end, "b").is_none());
        assert!(h.since("a", "b").is_some());
        h.record(None, "b", "c", true, edit("three", BYTES));
        assert!(h.since("b", "c").is_none());
        let mut many = Patch::default();
        many.transactions = Some(Collection {
            upsert: vec![],
            delete: (0..ROWS).map(|i| i.to_string()).collect(),
            order: None,
        });
        h.record(None, "c", "d", true, many);
        assert!(h.since("c", "d").is_some());
        h.record(None, "d", "e", true, edit("one", 0));
        assert!(h.since("c", "e").is_none());
        assert!(h.since("d", "e").is_some());
    }

    #[test]
    fn never_cross_a_gap_access_change_or_full_refresh() {
        let mut h = Incoming::new(None);
        h.record(None, "a", "b", true, edit("id", 0));
        h.record(None, "c", "d", true, edit("id", 1));
        assert!(h.since("a", "d").is_none());
        assert!(h.since("c", "d").is_some());
        let grant = Some(("user".into(), "grant".into(), 2, "viewer".into()));
        h.record(grant, "d", "e", true, edit("id", 0));
        assert!(h.since("d", "e").is_none());
        let mut mixed = edit("id", 0);
        mixed.name = Some("new".into());
        let mut ordered = edit("id", 0);
        ordered.transactions.as_mut().unwrap().order = Some(vec!["id".into()]);
        for (eligible, patch) in [
            (true, mixed),
            (true, ordered),
            (false, edit("id", 0)),
            (true, Patch::default()),
        ] {
            let mut h = Incoming::new(None);
            h.record(None, "a", "b", true, edit("id", 0));
            h.record(None, "b", "c", eligible, patch);
            h.record(None, "c", "d", true, edit("id", 1));
            assert!(h.since("a", "d").is_none());
            assert!(h.since("b", "d").is_none());
            assert!(h.since("c", "d").is_some());
        }
    }
}
