//! A warm clean store can project verified effects on just their read set.
//! The first pass proves the cache is exactly the accepted parent. A changed
//! connection, local edit, role, personal record or foreign commit loses that
//! proof. The caller then uses ordinary verified stream replay.
use super::*;
use crate::ordered_edits::effects::RegisterPage;
use crate::sync_storage::{self as sync, confirmed, suffix, OwnRecord, RemoteIdentity};

pub(super) struct Base {
    cursor: RegisterParent,
    own: Option<OwnRecord>,
    usage: Usage,
    window: Option<Box<Window>>,
}

#[cfg(test)]
impl Base {
    pub(super) fn index_bytes(&self) -> usize {
        self.window
            .as_ref()
            .map_or(0, |w| w.offsets.capacity() * std::mem::size_of::<usize>())
    }
}

// Sorted offsets borrow the existing verified ledger. They store neither
// IDs nor a second copy of the transactions. Selection produces the same
// input order as scanning the ledger, even after insertions.
pub(super) struct Window {
    pub(super) proof: confirmed::Proof,
    offsets: Vec<usize>,
}
impl Window {
    pub(super) fn new(proof: confirmed::Proof, b: &Budget) -> Self {
        let mut offsets = Vec::with_capacity(b.transactions.len() + confirmed::MAX_STEPS);
        offsets.extend(0..b.transactions.len());
        offsets.sort_unstable_by(|a, bpos| b.transactions[*a].id.cmp(&b.transactions[*bpos].id));
        Self { proof, offsets }
    }
    fn find(&self, b: &Budget, id: &str) -> std::result::Result<usize, usize> {
        self.offsets
            .binary_search_by(|&i| b.transactions[i].id.as_str().cmp(id))
    }
    #[cfg(any(test, feature = "history-qa"))]
    pub(super) fn index(&self, b: &Budget, id: &str) -> Option<usize> {
        self.find(b, id).ok().map(|i| self.offsets[i])
    }
    fn select(&self, b: &Budget, plan: &RegisterPage) -> Vec<usize> {
        let mut positions: Vec<_> = plan
            .ids
            .iter()
            .filter_map(|id| self.find(b, id).ok().map(|i| self.offsets[i]))
            .collect();
        positions.sort_unstable();
        positions
    }
    fn inserted(&mut self, b: &Budget, id: &str) {
        if let Err(i) = self.find(b, id) {
            self.offsets.insert(i, b.transactions.len());
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct RegisterParent {
    generation: String,
    token: String,
    changes: u64,
    identity: RemoteIdentity,
    version: String,
    access: Option<(String, String, i64, String)>,
}

impl RegisterParent {
    pub fn version(&self) -> &str {
        &self.version
    }
}

// The two projections contain only selected transactions and their reference
// data. Compare every field, including future fields, except the memo.
pub(super) fn memo_only(mut before: Budget, after: &Budget) -> bool {
    for (old, new) in before.transactions.iter_mut().zip(&after.transactions) {
        old.memo.clone_from(&new.memo);
    }
    before == *after
}

impl Store {
    /// Start a bounded read only with the exact local parent. A closed
    /// budget has no warm ledger to borrow and uses normal reconciliation.
    pub fn register_parent(
        &mut self,
        identity: &RemoteIdentity,
        target: &str,
        personal: Option<u64>,
    ) -> Result<Option<RegisterParent>> {
        sync::valid_identity(identity)?;
        if self.cache.is_none()
            || self.sync_dirty()?
            || self.sync_blocked()?
            || self.read_recovery()?.is_some()
            || !self.live_editor_checkpoints()?.is_empty()
        {
            return Ok(None);
        }
        self.check_resource(false)?;
        self.check_receive()?;
        let access = access_stamp(&self.connection)?;
        if personal.is_some() != access.is_some()
            || access.as_ref().is_some_and(|a| a.0 != identity.account_id)
        {
            return Ok(None);
        }
        let status = self.status()?;
        let cache = self.cache.as_ref().unwrap();
        if cache.token != status.token || cache.schema != cache.persisted.schema_version {
            return Ok(None);
        }
        let changes = self.connection.total_changes();
        if let Some(base) = &cache.register {
            let p = &base.cursor;
            if p.token == status.token
                && p.changes == changes
                && suffix::distance(&p.version, target)?.is_some()
                && p.identity == *identity
                && p.access == access
                && base.own.as_ref().map(|o| o.stamp) == personal
                && match &base.window {
                    Some(w) => confirmed::snapshot(&self.connection, |db| w.proof.current(db))?,
                    None => true,
                }
            {
                return Ok(Some(p.clone()));
            }
        }
        // Keep the cheap indexed preflight on installed formats. A cold
        // confirmed reader verifies the chain once, including the header.
        if !confirmed::active(&self.connection)? {
            let Some((who, v, r)) = sync::binding_header(&self.connection)? else {
                return Ok(None);
            };
            if who != *identity
                || r != status.revision
                || v == "0"
                || suffix::distance(&v, target)?.is_none()
            {
                return Ok(None);
            }
        }
        let (binding, proof) = sync::read_parent(&self.connection)?;
        let Some(binding) = binding else {
            return Ok(None);
        };
        let (who, version, ack) = (
            binding.identity.clone(),
            binding.remote_version.clone(),
            binding.acknowledged_local_revision,
        );
        if who != *identity
            || suffix::distance(&version, target)?.is_none()
            || ack != status.revision
            || version == "0"
        {
            return Ok(None);
        }
        let own = personal.map(|_| self.own_record()).transpose()?;
        if own.as_ref().map(|o| o.stamp) != personal {
            return Ok(None);
        }
        let b = &cache.persisted;
        if binding.writers.gap.is_some() || binding.base != *b {
            return Ok(None);
        }
        drop(binding);
        let usage = crate::ordered_edits::effects::verified_usage(b)?;
        if let Some(o) = &own {
            let shared = o.view.shared(b);
            validate(&shared)?;
            format::check_checkpoint(&shared, 10)?;
            if crate::audience::join(shared.into_owned(), &o.known) != *b {
                return Ok(None);
            }
        }
        if self.status()?.token != status.token {
            return Ok(None);
        }
        let cursor = RegisterParent {
            generation: crate::budgets::new_id(),
            token: status.token,
            changes,
            identity: who,
            version,
            access,
        };
        let window = proof.map(|proof| Box::new(Window::new(proof, b)));
        self.cache.as_mut().unwrap().register = Some(Base {
            window,
            cursor: cursor.clone(),
            own,
            usage,
        });
        Ok(Some(cursor))
    }

    /// False asks the caller to use complete replay. No writes on fallback.
    pub fn receive_register(
        &mut self,
        parent: &RegisterParent,
        version: &str,
        pages: Vec<Value>,
    ) -> Result<bool> {
        self.check_resource(false)?;
        self.check_receive()?;
        if self.read_recovery()?.is_some() || !self.live_editor_checkpoints()?.is_empty() {
            return Ok(false);
        }
        let Some(cache) = self.cache.as_mut() else {
            return Ok(false);
        };
        let Some(base) = cache.register.as_mut() else {
            return Ok(false);
        };
        if base.cursor != *parent
            || parent.token != cache.token
            || parent.changes != self.connection.total_changes()
        {
            return Ok(false);
        }
        if suffix::distance(&parent.version, version)? != Some(pages.len()) {
            return Err("Non-contiguous register pages.".into());
        }
        let Some(plan) = RegisterPage::parse(pages, cache.schema)? else {
            return Ok(false);
        };
        let mut selected = Vec::new();
        let mut positions = HashMap::new();
        if let Some(w) = &base.window {
            for i in w.select(&cache.persisted, &plan) {
                let row = &cache.persisted.transactions[i];
                positions.insert(row.id.clone(), i);
                selected.push(row.clone());
            }
        } else {
            for (i, row) in cache.persisted.transactions.iter().enumerate() {
                if plan.ids.contains(&row.id) {
                    positions.insert(row.id.clone(), i);
                    selected.push(row.clone());
                }
            }
        }
        let Some(result) = plan.apply(&cache.persisted, selected, base.usage, base.own.as_ref())?
        else {
            return Ok(false);
        };
        let patch = result.patch;
        if patch
            .transactions
            .as_ref()
            .is_some_and(|rows| rows.order.is_some() || !rows.delete.is_empty())
        {
            return Ok(false);
        }
        let legacy = if base.window.is_none() {
            let Some(body) = suffix::encode(&self.connection, &patch, &result.writers)? else {
                return Ok(false);
            };
            Some(body)
        } else {
            None
        };
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let current = Self::status_from(&tx, &self.path, &self.id)?;
        check_hold(&self.update_hold)?;
        sync::check_access(&tx, self.path.parent().unwrap_or(Path::new("")))?;
        let (_, schema) = check_versions(&tx)?;
        if current.token != parent.token
            || schema != cache.schema
            || sync::has_local_work(&tx)?
            || tx
                .query_row(
                    "SELECT blocked OR retired FROM sync_local_state WHERE id=1",
                    [],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(error)?
            || parent.access != access_stamp(&tx)?
        {
            return Ok(false);
        }
        if let Some(w) = &base.window {
            if !w.proof.current(&tx)? {
                return Ok(false);
            }
        } else {
            if confirmed::active(&tx)?
                || !sync::binding_header(&tx)?.is_some_and(|(id, v, ack)| {
                    id == parent.identity && v == parent.version && ack == current.revision
                })
            {
                return Ok(false);
            }
            sync::ensure_action_writer(&tx)?;
        }
        // Even a future change to check_versions must not silently save
        // rows without a corresponding confirmed transition.
        #[cfg(not(any(test, feature = "history-qa")))]
        if legacy.is_none() {
            return Err(format::update_required());
        }
        #[cfg(any(test, feature = "history-qa"))]
        let plan = base
            .window
            .as_ref()
            .map(|w| {
                confirmed::writer::prepare(
                    &tx,
                    &w.proof,
                    confirmed::Source::Receive,
                    version,
                    current.revision.checked_add(1).ok_or("Revision overflow")?,
                    &patch,
                    &result.writers,
                )
            })
            .transpose()?;
        if patch.is_empty() {
            tx.execute("UPDATE metadata SET revision=revision+1 WHERE id=1", [])
                .map_err(error)?;
        } else {
            write_changes(
                &tx,
                &result.before,
                &result.after,
                &patch,
                &cache.heavy_json,
            )?;
        }
        let status = Self::status_from(&tx, &self.path, &self.id)?;
        if let Some(body) = legacy {
            suffix::append(&tx, &parent.version, version, status.revision, &body)?;
        }
        #[cfg(any(test, feature = "history-qa"))]
        let next_proof = if let Some(plan) = plan {
            Some(plan.commit(&tx, &|_| {})?)
        } else {
            None
        };
        tx.commit().map_err(error)?;
        // Nothing visible to any window advances before commit.
        #[cfg(any(test, feature = "history-qa"))]
        if let (Some(w), Some(proof)) = (&mut base.window, next_proof) {
            w.proof = proof;
        }
        if let Some(rows) = &patch.transactions {
            for row in &rows.upsert {
                cache.hidden.remove(&row.id);
                if let Some(i) = positions.get(&row.id) {
                    cache.persisted.transactions[*i] = row.clone();
                } else {
                    if let Some(w) = &mut base.window {
                        w.inserted(&cache.persisted, &row.id);
                    }
                    cache.persisted.transactions.push(row.clone());
                }
            }
            keep_hidden(&mut cache.hidden, &rows.upsert);
        }
        cache.content =
            std::mem::take(&mut cache.content).union(&format::required_by_patch(&patch));
        // Compare the actual local result after restoring personal fields.
        // The previous summary covers the untouched rows. Keep its original
        // month, reference month and day so the normal lookup still checks
        // all three. A different field (including hidden data) invalidates it.
        cache.totals = cache.totals.take().filter(|totals| {
            totals.token == parent.token
                && cache.schema == result.after.schema_version
                && memo_only(result.before, &result.after)
        });
        if let Some(totals) = cache.totals.as_mut() {
            totals.token.clone_from(&status.token);
        }
        cache.received.record(
            parent.access.clone(),
            &parent.token,
            &status.token,
            true,
            patch,
        );
        cache.token = status.token.clone();
        base.usage = result.usage;
        base.cursor.token = status.token;
        base.cursor.version = version.into();
        base.cursor.changes = self.connection.total_changes();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{purchase, sample};
    use serde_json::json;

    fn fixture() -> (tempfile::TempDir, Store, RemoteIdentity) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("test.db")).unwrap();
        let mut b = sample();
        b.transactions.push(purchase());
        let token = s.status().unwrap().token;
        let status = s.save(&b, &token).unwrap();
        let identity = RemoteIdentity {
            account_id: "a".into(),
            key_generation: "1".into(),
            catalog_epoch: "e".into(),
            budget_id: "id".into(),
            incarnation: "i".into(),
        };
        s.bind_sync(&sync::Binding {
            identity: identity.clone(),
            remote_version: "1".into(),
            acknowledged_local_revision: status.revision,
            base: b,
            writers: Default::default(),
        })
        .unwrap();
        (dir, s, identity)
    }

    fn local(s: &mut Store, note: &str, month: &str, reference: &str, day: Option<&str>) -> Value {
        let steps = json!([{"method":"saveTransaction","params":{"transaction":{"id":"tx","memo":note},"removeFields":[]}}]);
        let token = s.status().unwrap().token;
        let (_, summary) = s
            .edit_steps(
                &token,
                serde_json::from_value(steps).unwrap(),
                month,
                Some(reference),
                day,
            )
            .unwrap();
        serde_json::to_value(summary).unwrap()
    }

    fn prime(s: &mut Store, day: Option<&str>) {
        let (b, status) = s.saved_light().unwrap();
        let summary = edit_totals(b, "2026-10", Some("2026-10"), day).unwrap();
        s.cache.as_mut().unwrap().totals = Some(EditTotals {
            token: status.token,
            month: "2026-10".into(),
            as_of: "2026-10".into(),
            day: day.map(str::to_owned),
            summary,
        });
    }

    fn page(field: &str, value: Value) -> Value {
        json!([{"id":"peer","groups":[{"writes":[format!("transactions/tx/{field}")],"structural":{},
            "accounts":{},"categories":{},"transactions":{"tx":{(field):{"set":value}}},"extras":{}}]}])
    }

    #[test]
    fn only_committed_memo_changes_carry_the_exact_calculation_context() {
        for (month, reference, day, expected_calls) in [
            ("2026-10", "2026-10", Some("2026-10-01"), 0),
            ("2026-11", "2026-10", Some("2026-10-01"), 1),
            ("2026-10", "2026-11", None, 1),
            ("2026-10", "2026-10", Some("2026-10-02"), 1),
        ] {
            let (_dir, mut s, id) = fixture();
            let primed_day = day.map(|_| "2026-10-01");
            prime(&mut s, primed_day);
            let parent = s.register_parent(&id, "2", None).unwrap().unwrap();
            assert!(s
                .receive_register(&parent, "2", vec![page("memo", json!("remote"))])
                .unwrap());
            let now = s.status().unwrap();
            let totals = s.cache.as_ref().unwrap().totals.as_ref().unwrap();
            assert_eq!(totals.token, now.token);
            assert_eq!(totals.day.as_deref(), primed_day);
            assert_eq!(totals.month, "2026-10");
            crate::test_support::sync_metrics::start(|| 0);
            let actual = local(&mut s, "local", month, reference, day);
            let report = crate::test_support::sync_metrics::finish();
            assert_eq!(report.get("totals").map_or(0, |m| m.calls), expected_calls);
            let b = s.saved_light().unwrap().0;
            let expected = edit_totals(b, month, Some(reference), day).unwrap();
            assert_eq!(actual, serde_json::to_value(expected).unwrap());
            assert_eq!(b.transactions[0].memo, "local");
            assert_eq!(
                s.sync_binding().unwrap().unwrap().base.transactions[0].memo,
                "remote"
            );
        }
    }

    #[test]
    fn rollback_preserves_totals_and_a_non_memo_change_invalidates_them() {
        let (_dir, mut s, id) = fixture();
        prime(&mut s, Some("2026-10-01"));
        s.connection.execute_batch("CREATE TRIGGER stop BEFORE INSERT ON sync_received BEGIN SELECT RAISE(ABORT,'abort receipt'); END;").unwrap();
        let parent = s.register_parent(&id, "2", None).unwrap().unwrap();
        assert!(s
            .receive_register(&parent, "2", vec![page("memo", json!("remote"))])
            .is_err());
        assert_eq!(
            s.cache.as_ref().unwrap().totals.as_ref().unwrap().token,
            parent.token
        );
        s.connection.execute_batch("DROP TRIGGER stop").unwrap();
        let parent = s.register_parent(&id, "2", None).unwrap().unwrap();
        assert!(s
            .receive_register(&parent, "2", vec![page("payee", json!("changed"))])
            .unwrap());
        assert!(s.cache.as_ref().unwrap().totals.is_none());
        let b = sample();
        let mut row = purchase();
        let mut next = b.clone();
        next.transactions.push(row.clone());
        assert!(!memo_only(b, &next));
        let mut other = next.clone();
        row.amount += 1;
        other.transactions[0] = row;
        assert!(!memo_only(next, &other));
    }

    #[test]
    fn a_route_is_only_for_the_current_queue_and_is_invalidated_by_aba() {
        let (dir, mut s, id) = fixture();
        assert!(s.publication_hint(&id, "1", None).unwrap().is_none());
        local(&mut s, "local", "2026-10", "2026-10", Some("2026-10-01"));
        let hint = s.publication_hint(&id, "1", None).unwrap().unwrap();
        let mut other = id.clone();
        other.incarnation = "new".into();
        assert!(s.publication_hint(&other, "1", None).unwrap().is_none());
        assert!(s.publication_hint(&id, "2", None).unwrap().is_none());
        let peer = Store::open(&dir.path().join("test.db")).unwrap();
        peer.set_sync_blocked(true).unwrap();
        assert!(s.publication_hint(&id, "1", None).unwrap().is_none());
        peer.set_sync_blocked(false).unwrap();
        let fresh = s.publication_hint(&id, "1", None).unwrap().unwrap();
        assert_ne!(hint, fresh);
        s.set_sync_blocked(true).unwrap();
        s.set_sync_blocked(false).unwrap();
        assert_ne!(fresh, s.publication_hint(&id, "1", None).unwrap().unwrap());
        s.set_resource_access("a", "g", 1, "editor").unwrap();
        assert!(s.publication_hint(&id, "1", None).unwrap().is_none());
        for grant in [
            ("other", 1, "editor", 0),
            ("g", 2, "editor", 0),
            ("g", 1, "editor", 1),
            ("g", 1, "viewer", 0),
        ] {
            assert!(s.publication_hint(&id, "1", Some(grant)).unwrap().is_none());
        }
        let ok = Some(("g", 1, "editor", 0));
        assert!(s.publication_hint(&id, "1", ok).unwrap().is_some());
        s.connection
            .execute("INSERT INTO sync_catchup VALUES(1,'2')", [])
            .unwrap();
        assert!(s.publication_hint(&id, "1", ok).unwrap().is_none());
    }
}
