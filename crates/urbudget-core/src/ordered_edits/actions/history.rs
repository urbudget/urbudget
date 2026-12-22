//! A UI history entry is a single save. A guard belongs to the smallest
//! independently accepted operation. Older entries have no group proof.
use super::*;

pub(super) fn overlaps(a: &str, b: &str) -> bool {
    fn parent(a: &str, b: &str) -> bool {
        b.strip_prefix(a).is_some_and(|s| s.starts_with('/'))
    }
    a == b || parent(a, b) || parent(b, a)
}

impl Action {
    pub(in crate::ordered_edits) fn unproven() -> Self {
        let mut plan = Self::start();
        plan.unproven_predecessor = true;
        plan.requires = Some(Writers::new());
        plan
    }

    // The captured operations already have their exact boundaries. Never
    // split a funding movement into assignment cells or match by value.
    pub(super) fn reversal(target: &str, mut parts: Vec<Self>, writers: &Writers) -> Self {
        parts.reverse();
        let mut action = Self::compose(parts).unwrap_or_default();
        action.version = CURRENT;
        action.action_id.clear();
        action.requires = Some(action.observed(writers));
        action.reverse_of = Some(target.to_owned());
        action
    }

    pub(in crate::ordered_edits) fn with_id(&self, id: String) -> Self {
        let mut out = self.clone();
        out.action_id = id;
        if out.reverse_of.is_some() {
            for (i, op) in std::iter::once(&mut out.first)
                .chain(out.then.iter_mut())
                .enumerate()
            {
                if let Operation::Records(rows) = op {
                    for (n, row) in rows
                        .movement
                        .iter_mut()
                        .chain(&mut rows.compensations)
                        .enumerate()
                    {
                        row["operationId"] = json!(if n == 0 {
                            format!("{}-{i}", out.action_id)
                        } else {
                            format!("{}-{i}-{n}", out.action_id)
                        });
                        row["reversalOf"] = json!(out.reverse_of);
                    }
                }
            }
        }
        out
    }
}

impl Action {
    // An earlier local change becomes eligible again only when we can prove
    // each more recent writer was an exact reversal back to that owner.
    pub(in crate::ordered_edits) fn follow_reversals(
        &mut self,
        owners: &Writers,
        lineage: &BTreeMap<String, Writers>,
    ) {
        let Some(expected) = self.requires.as_mut() else {
            return;
        };
        for (path, previous) in expected.iter_mut() {
            let Some(latest) = owners.get(path) else {
                continue;
            };
            let mut cursor = latest;
            for _ in 0..lineage.len() {
                let Some(predecessor) = lineage.get(cursor).and_then(|links| links.get(path))
                else {
                    break;
                };
                if predecessor == previous {
                    *previous = latest.clone();
                    break;
                }
                cursor = predecessor;
            }
        }
    }
}
