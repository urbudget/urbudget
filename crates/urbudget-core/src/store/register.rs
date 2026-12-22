//! A warm clean store can project verified effects on just their read set.
//! The first pass proves the cache is exactly the accepted parent. A changed
//! connection, local edit, role, personal record or foreign commit loses that
//! proof. The caller then uses ordinary verified stream replay.
use super::*;
use crate::ordered_edits::effects::RegisterPage;
use crate::sync_storage::{self as sync, suffix, OwnRecord, RemoteIdentity};

pub(super) struct Base {
    cursor: RegisterParent,
    own: Option<OwnRecord>,
    usage: Usage,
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
            {
                return Ok(Some(p.clone()));
            }
        }
        let Some((who, version, ack)) = sync::binding_header(&self.connection)? else {
            return Ok(None);
        };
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
        let Some(binding) = self.sync_binding()? else {
            return Ok(None);
        };
        let b = &cache.persisted;
        if binding.writers.gap.is_some() || binding.base != *b {
            return Ok(None);
        }
        drop(binding);
        let usage = validate_part(b, Usage::default())?;
        format::check_checkpoint(b, 10)?;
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
        self.cache.as_mut().unwrap().register = Some(Base {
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
        for (i, row) in cache.persisted.transactions.iter().enumerate() {
            if plan.ids.contains(&row.id) {
                positions.insert(row.id.clone(), i);
                selected.push(row.clone());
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
        let Some(body) = suffix::encode(&self.connection, &patch, &result.writers)? else {
            return Ok(false);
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
            || !sync::binding_header(&tx)?.is_some_and(|(id, v, ack)| {
                id == parent.identity && v == parent.version && ack == current.revision
            })
        {
            return Ok(false);
        }
        sync::ensure_action_writer(&tx)?;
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
        suffix::append(&tx, &parent.version, version, status.revision, &body)?;
        tx.commit().map_err(error)?;
        // Nothing visible to any window advances before commit.
        if let Some(rows) = &patch.transactions {
            for row in &rows.upsert {
                cache.hidden.remove(&row.id);
                if let Some(i) = positions.get(&row.id) {
                    cache.persisted.transactions[*i] = row.clone();
                } else {
                    cache.persisted.transactions.push(row.clone());
                }
            }
            keep_hidden(&mut cache.hidden, &rows.upsert);
        }
        cache.content =
            std::mem::take(&mut cache.content).union(&format::required_by_patch(&patch));
        cache.totals = None;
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
