//! Local-only results. The edit, inverse and result share a sync_authored
//! row and therefore a transaction, a lifetime and the same undo boundary.
//! Reuse only on the input the author saw. Concurrent work still goes
//! through the recorded version's conflict rules.
use super::*;
use crate::ordered_edits::effects::{Group, Save};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::ordered_edits) struct Saved {
    version: u8,
    parent: String,
    check: String,
    groups: Vec<Group>,
}

pub(super) fn fingerprint(b: &Budget) -> Result<String> {
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, b).map_err(error)?;
    Ok(format!("{:x}", digest.finalize()))
}

impl Saved {
    // Include the final authored instruction, after binding lifetimes.
    // A torn or mismatched cache must never determine the published writes.
    fn digest(&self, action: &Action) -> Result<String> {
        let mut digest = Sha256::new();
        serde_json::to_writer(
            &mut digest,
            &(self.version, &self.parent, action, &self.groups),
        )
        .map_err(error)?;
        Ok(format!("{:x}", digest.finalize()))
    }

    pub(in crate::ordered_edits) fn bind(&mut self, action: &Action) -> Result<()> {
        self.check = self.digest(action)?;
        Ok(())
    }

    pub(in crate::ordered_edits) fn validate(&self, action: &Action) -> Result<()> {
        if self.version != 1 {
            return Err(crate::format::update_required());
        }
        if self.digest(action)? != self.check {
            return Err(
                "RECOVERY_REQUIRED: The saved edit result does not match its instruction.".into(),
            );
        }
        Ok(())
    }

    pub(super) fn new(action: &Action, parent: String, mut save: Save) -> Option<Self> {
        let n = action.operations().count();
        // A trailing schema floor is applied by the action loop.
        save.groups.truncate(n);
        (action.version == DECISIONS
            && action.requires.is_none()
            && action.reverse_of.is_none()
            && save.id == action.action_id
            && save.groups.len() == n
            && save.groups.iter().all(Group::accepted))
        .then_some(Self {
            version: 1,
            check: String::new(),
            parent,
            groups: save.groups,
        })
    }

    pub(in crate::ordered_edits) fn posting(
        action: &Action,
        schema_version: u32,
        old: &Transaction,
        new: &Transaction,
    ) -> Result<Option<Self>> {
        let make = |row: &Transaction| Budget {
            schema_version,
            transactions: vec![row.clone()],
            ..Budget::default()
        };
        let before = make(old);
        let after = make(new);
        if !action.read_set(&before, &mut HashMap::new()).is_local() {
            return Ok(None);
        }
        let mut paths = action.paths();
        let mut group = Group::capture(
            &before,
            &after,
            Patch::capture(&before, &after, None),
            paths.clone(),
            None,
            None,
        )?;
        group.complete(&mut paths);
        Ok(Some(Self {
            version: 1,
            check: String::new(),
            parent: fingerprint(&before)?,
            groups: vec![group],
        }))
    }
}

impl Action {
    pub(super) fn read_set(
        &self,
        budget: &Budget,
        index: &mut HashMap<String, usize>,
    ) -> recording::Scope {
        if self.then.is_empty() {
            recording::Scope::for_operation(budget, &self.first, self.version, index)
        } else {
            recording::Scope::Ledger
        }
    }

    pub(super) fn results_for<'a>(
        &'a self,
        budget: &Budget,
        index: &mut HashMap<String, usize>,
        writers: &Writers,
    ) -> Result<Option<&'a [Group]>> {
        let Some(saved) = &self.saved else {
            return Ok(None);
        };
        if self.version != DECISIONS
            || self.requires.is_some()
            || self.reverse_of.is_some()
            || self.unproven_predecessor
            || self.operations().count() != saved.groups.len()
        {
            return Ok(None);
        }
        // Row equality alone cannot authorize applying to a replacement
        // with a reused ID, or satisfy a conditional structural operation.
        if self.operations().any(|op| {
            op.rows().is_some_and(|row| {
                !row.same_lifetimes(writers)
                    || !row.after_delete.is_empty()
                    || !row.compensations.is_empty()
            })
        }) {
            return Ok(None);
        }
        let parent = match self.read_set(budget, index) {
            recording::Scope::Ledger => fingerprint(budget)?,
            scope => fingerprint(&scope.snapshot(budget))?,
        };
        Ok((parent == saved.parent).then_some(&saved.groups))
    }
}
