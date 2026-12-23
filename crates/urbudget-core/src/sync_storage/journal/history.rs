//! Journal 2 pins a verified format-six tip. Request bytes stay in the
//! ordinary prepared slot. Only the local execution is stored here.
use super::*;
use crate::ordered_edits::effects::WriterChanges;
use confirmed::{Head, Proof};

#[cfg(test)]
pub(crate) mod delivery;

pub(super) const FORMAT: &str =
    "Finish syncing in the newer UrBudget before downgrading. urbudget-upload/2/";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct History {
    format: u32,
    parent: Head,
    prefix: [u8; 32],
    change: Change,
    execution: FrozenExecution,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Change {
    Register {
        patch: Patch,
        writers: WriterChanges,
    },
    Checkpoint(Budget),
}

fn require(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(BROKEN.into())
    }
}

// A missing request must not look like an empty queue. A terminal
// receipt pins the file until account completion, without an execution.
pub(crate) fn check_pair(db: &Connection) -> Result<()> {
    if !confirmed::active(db)? {
        return Ok(());
    }
    let ok: bool=db.query_row(
        "SELECT (SELECT count(*) FROM sync_upload_v2)<=1
        AND (SELECT count(*) FROM sync_execution)=(SELECT count(*) FROM sync_upload_v2 WHERE state='prepared')
        AND NOT EXISTS(SELECT 1 FROM sync_upload_v2 u WHERE
          state NOT IN ('prepared','terminal') OR (state='prepared')<>(receipt IS NULL)
          OR (state='prepared' AND NOT EXISTS(SELECT 1 FROM sync_execution e WHERE e.operation_id=u.operation_id)))",
        [],|r|r.get(0)).map_err(err)?;
    require(ok)
}

impl History {
    fn validate(&self, db: &Connection, request: &UploadIntent<()>) -> Result<()> {
        if self.format != 2 {
            return Err(crate::format::update_required());
        }
        let m = &request.manifest;
        let payload = &m["payload"];
        let context = &payload["context"];
        let h = &self.parent;
        let ids = m["editIds"].as_array().ok_or(BROKEN)?;
        let proofs = m["editProofs"].as_array().ok_or(BROKEN)?;
        let saved: i64 = db
            .query_row("SELECT revision FROM metadata WHERE id=1", [], |r| r.get(0))
            .map_err(err)?;
        let (_, schema) = crate::store::versions(db)?;
        crate::format::check_schema(schema)?;
        require(
            h.identity == request.identity
                && h.version == request.expected_version
                && request.local_revision > h.revision
                && request.local_revision <= saved
                && !request.operation_id.is_empty()
                && !request.digest.is_empty()
                && m["installationId"].as_str().is_some_and(|s| !s.is_empty())
                && m["operationId"] == request.operation_id
                && m["accountId"] == h.identity.account_id
                && m["keyGeneration"] == h.identity.key_generation
                && m["catalogEpoch"] == h.identity.catalog_epoch
                && m["budgetId"] == h.identity.budget_id
                && m["incarnation"] == h.identity.incarnation
                && m["expectedVersion"] == h.version
                && m["kind"] == "update"
                && payload["format"] == "v2"
                && payload["meta"] == request.metadata
                && payload["length"] == request.payload.len()
                && payload["sha256"] == format!("{:x}", Sha256::digest(&request.payload))
                && context["format"] == "v2"
                && context["accountId"] == h.identity.account_id
                && context["budgetId"] == h.identity.budget_id
                && context["keyGeneration"] == h.identity.key_generation
                && context["incarnation"] == h.identity.incarnation
                && context["operationId"] == request.operation_id
                && context["parentVersion"] == h.version
                && m.get("resource").is_none()
                && matches!(
                    m["payload"]["context"]["writer"].as_str(),
                    Some("effects-1" | "effects-base-1")
                )
                && (1..=512).contains(&ids.len())
                && ids.len() == proofs.len()
                && proofs
                    .iter()
                    .all(|p| p.as_str().is_some_and(|s| !s.is_empty()))
                && self.execution.matches_ids(ids)
                && prefix(db, request.local_revision)? == self.prefix
                && confirmed::gap(db)?.is_none(),
        )?;
        // Validate the exact frozen prefix even after a later local save.
        let mut q=db.prepare("SELECT json_extract(CAST(body AS TEXT),'$.action.actionId') FROM sync_authored WHERE revision<=?1 ORDER BY revision LIMIT 513").map_err(err)?;
        let actual = q
            .query_map([request.local_revision], |r| r.get::<_, String>(0))
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?;
        require(actual.len() == ids.len() && actual.iter().zip(ids).all(|(a, id)| id == a))?;
        match &self.change {
            Change::Register { patch, writers } => {
                require(
                    m["payload"]["context"]["writer"] == "effects-1"
                        && self.execution.writers.is_empty()
                        && patch.name.is_none()
                        && patch.currency.is_none()
                        && patch.accounts.is_none()
                        && patch.categories.is_none()
                        && patch.assignments.is_none()
                        && patch.extras.is_none()
                        && patch.schema_version.is_none()
                        && patch
                            .transactions
                            .as_ref()
                            .is_none_or(|t| t.order.is_none() && t.delete.is_empty()),
                )?;
                writers.check_history()?;
            }
            Change::Checkpoint(b) => {
                crate::domain::validate(b)?;
                crate::format::check_checkpoint(b, 10)?;
            }
        }
        Ok(())
    }

    // A warm proof comes only from the owning connection, rechecked
    // inside its transaction. All ordinary readers verify full ancestry.
    pub(super) fn load(
        db: &Connection,
        request: &UploadIntent<()>,
        expected: &str,
        warm: Option<&Head>,
    ) -> Result<(Self, Option<(Binding, Proof)>)> {
        require(!db.is_autocommit() && confirmed::active(db)?)?;
        let body: Vec<u8> = db
            .query_row(
                "SELECT body FROM sync_execution WHERE operation_id=?1 AND digest=?2",
                params![request.operation_id, request.digest],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?
            .ok_or(BROKEN)?;
        require(tag_for(FORMAT, request, &body)? == expected)?;
        let journal: Self = serde_json::from_slice(&body).map_err(err)?;
        journal.validate(db, request)?;
        let parent = match warm {
            Some(head) => {
                require(head == &journal.parent && confirmed::head(db)? == *head)?;
                None
            }
            None => {
                let (b, p) = confirmed::read(db)?;
                require(journal.parent == p.head)?;
                Some((b, p))
            }
        };
        Ok((journal, parent))
    }

    pub(super) fn restore(self, mut parent: Binding) -> Result<(Budget, FrozenExecution)> {
        let mut execution = self.execution;
        let candidate = match self.change {
            Change::Register { patch, writers } => {
                patch.apply(&mut parent.base);
                writers.apply(&mut parent.writers.confirmed);
                execution.writers = parent.writers.confirmed;
                parent.base
            }
            Change::Checkpoint(b) => b,
        };
        crate::domain::validate(&candidate)?;
        crate::format::check_checkpoint(&candidate, 10)?;
        Ok((candidate, execution))
    }
}
