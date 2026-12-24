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

// The parent is private evidence, covered by Saved::digest. Existing
// readers compare this opaque string with their own fingerprint and fall
// back to v6 execution on a miss. Unmarked inserts keep the original
// whole-parent check, including across an interrupted app upgrade.
const APPEND_PARENT: &str = "append-1:";
impl recording::Scope {
    pub(super) fn parent(&self, budget: &Budget) -> Result<String> {
        match self {
            Self::Ledger => fingerprint(budget),
            Self::Posting(_) => fingerprint(&self.snapshot(budget)),
            Self::Append { inputs, .. } => Ok(format!("{APPEND_PARENT}{}", fingerprint(inputs)?)),
        }
    }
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
        (action.version == CURRENT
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
        if !matches!(
            action.read_set(&before, &mut HashMap::new(), &Writers::new()),
            recording::Scope::Posting(_)
        ) {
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
        writers: &Writers,
    ) -> recording::Scope {
        if self.then.is_empty() {
            recording::Scope::for_operation(budget, &self.first, index, writers)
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
        if self.version != CURRENT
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
                    || row
                        .create
                        .iter()
                        .any(|t| writers.contains_key(&owners::child("transactions", &t.id)))
            })
        }) {
            return Ok(None);
        }
        let scope = self.read_set(budget, index, writers);
        let parent = match (&scope, saved.parent.starts_with(APPEND_PARENT)) {
            (recording::Scope::Append { .. }, false) => fingerprint(budget)?,
            (recording::Scope::Append { .. }, true) | (_, false) => scope.parent(budget)?,
            (_, true) => return Ok(None),
        };
        Ok((parent == saved.parent).then_some(&saved.groups))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{purchase, sample};
    use std::sync::Arc;

    fn insert(b: &Budget, ids: &[&str]) -> Action {
        let mut next = b.clone();
        for id in ids {
            next.transactions.push(Transaction {
                id: id.to_string(),
                ..purchase()
            });
        }
        let mut a = Action::record(b, &next).unwrap();
        a.first.edit().unwrap().creations();
        a
    }

    fn recorded(b: &Budget, ids: &[&str]) -> Action {
        let mut a = insert(b, ids);
        let (_, saved) = author(b.clone(), &a, &mut Writers::new(), &mut vec![]).unwrap();
        let mut saved = saved.unwrap();
        assert!(saved.parent.starts_with(APPEND_PARENT));
        saved.bind(&a).unwrap();
        a.saved = Some(Arc::new(saved));
        a
    }

    fn reusable(a: &Action, b: &Budget, w: &Writers) -> bool {
        a.results_for(b, &mut HashMap::new(), w).unwrap().is_some()
    }

    #[test]
    fn insert_dependencies_are_independent_of_unrelated_rows_but_guard_identity_and_references() {
        let b = sample();
        let a = recorded(&b, &["first", "second"]);
        let mut remote = b.clone();
        remote.transactions.push(purchase());
        let w = Writers::new();
        assert!(reusable(&a, &remote, &w));
        let mut tombstone = w.clone();
        tombstone.insert(owners::child("transactions", "first"), "deleted".into());
        assert!(!reusable(&a, &remote, &tombstone));
        let out = replay(
            remote.clone(),
            std::slice::from_ref(&a),
            &mut tombstone,
            None,
        )
        .unwrap();
        assert_eq!(
            out.budget
                .transactions
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["tx", "second"]
        );
        let mut altered = remote.clone();
        altered.accounts[1].archived = true;
        assert!(!reusable(&a, &altered, &w));
        altered.categories.clear();
        assert!(matches!(
            a.read_set(&altered, &mut HashMap::new(), &w),
            recording::Scope::Ledger
        ));
        remote.transactions.push(Transaction {
            id: "first".into(),
            memo: "from peer".into(),
            ..purchase()
        });
        assert!(!reusable(&a, &remote, &w));
        let out = replay(remote, std::slice::from_ref(&a), &mut Writers::new(), None).unwrap();
        assert_eq!(out.budget.transactions[1].memo, "from peer");
        assert_eq!(out.budget.transactions.len(), 3);
    }

    #[test]
    fn scoped_append_matches_full_v6_with_or_without_saved_effects_and_preserves_the_index() {
        let b = sample();
        let mut full = b.clone();
        full.transactions.push(purchase());
        let mut previous = full.clone();
        let mut actions = Vec::new();
        let mut writers = Writers::new();
        for i in 0..24 {
            let id = format!("added-{i}");
            let a = recorded(&b, &[&id]);
            let mut written = BTreeSet::new();
            let why = execution_v6::apply(
                &mut full,
                &writers,
                a.first.clone(),
                &mut written,
                &mut HashMap::new(),
                &mut BTreeSet::new(),
                &recording::Scope::Ledger,
            )
            .unwrap();
            assert_eq!(why, None);
            owners::record(&mut writers, &a.action_id, &written);
            actions.push(a);
        }
        let mut edit = Action::start();
        edit.first.edit().unwrap().transactions.insert(
            "added-10".into(),
            Fields::from([("memo".into(), Write::Set(json!("edited")))]),
        );
        let mut duplicate = actions[0].clone();
        duplicate.action_id = "duplicate".into();
        duplicate.saved = None;
        actions.extend([duplicate, edit]);
        full.transactions[11].memo = "edited".into();
        for use_cache in [true, false] {
            if !use_cache {
                for a in &mut actions {
                    a.saved = None;
                }
            }
            let mut w = Writers::new();
            let out = replay(previous.clone(), &actions, &mut w, None).unwrap();
            assert_eq!(out.budget, full);
            for (k, v) in &writers {
                assert_eq!(w.get(k), Some(v));
            }
        }
        previous.extra.insert(facts::WAITING.into(), json!([]));
        assert!(matches!(
            actions[0].read_set(&previous, &mut HashMap::new(), &Writers::new()),
            recording::Scope::Ledger
        ));
        let mut bank = actions[0].clone();
        bank.first.edit().unwrap().create[0]
            .extra
            .insert("bankImportIds".into(), json!(["claim"]));
        bank.first.edit().unwrap().create[0]
            .extra
            .insert("bankImportMatches".into(), json!({"card":"claim"}));
        assert!(matches!(
            bank.read_set(&b, &mut HashMap::new(), &Writers::new()),
            recording::Scope::Ledger
        ));
    }

    #[test]
    fn legacy_insert_result_survives_reopen_and_new_scope_is_opaque_to_old_readers() {
        let b = sample();
        let mut a = recorded(&b, &["added"]);
        let mut saved = a.saved.take().unwrap().as_ref().clone();
        assert_ne!(saved.parent, fingerprint(&b).unwrap());
        let wire = serde_json::to_value(&a).unwrap();
        // An earlier client misses the scoped result and executes the same wire action.
        let old: Action = serde_json::from_value(wire.clone()).unwrap();
        let original = replay(b.clone(), &[old], &mut Writers::new(), None).unwrap();
        saved.parent = fingerprint(&b).unwrap();
        saved.bind(&a).unwrap();
        let reopened: Saved = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        reopened.validate(&a).unwrap();
        a.saved = Some(Arc::new(reopened));
        assert_eq!(serde_json::to_value(&a).unwrap(), wire);
        assert!(reusable(&a, &b, &Writers::new()));
        assert_eq!(
            replay(
                b.clone(),
                std::slice::from_ref(&a),
                &mut Writers::new(),
                None
            )
            .unwrap()
            .budget,
            original.budget
        );
        let mut changed = b;
        changed.transactions.push(purchase());
        assert!(!reusable(&a, &changed, &Writers::new()));
        Arc::make_mut(a.saved.as_mut().unwrap()).parent = "append-1:changed".into();
        assert!(a.saved.as_ref().unwrap().validate(&a).is_err());
    }
}
