//! Restrict comparison to a single posting for independent scalar groups.
//! The eligibility check positively matches the entire operation. New fields
//! fall back to full recording until their complete write set is known.
use super::*;

pub(in crate::ordered_edits) enum Scope {
    Ledger,
    Posting(Option<usize>),
}
impl Scope {
    pub(super) fn for_operation(
        b: &Budget,
        op: &Operation,
        version: u8,
        index: &mut HashMap<String, usize>,
    ) -> Self {
        let Some(row) = op.rows() else {
            return Self::Ledger;
        };
        if version < DECISIONS || row.transactions.len() != 1 {
            return Self::Ledger;
        }
        let (id, fields) = row.transactions.first_key_value().unwrap();
        if fields.is_empty() {
            return Self::Ledger;
        }
        let labels = fields
            .keys()
            .all(|k| matches!(k.as_str(), "memo" | "payee"));
        let status = fields
            .keys()
            .all(|k| matches!(k.as_str(), "status" | "transferStatus"))
            && b.schema_version >= 4
            && !b.extra.contains_key(facts::WAITING)
            && row.legs.get(id).is_some_and(|l| {
                !l.status.is_empty()
                    && l.imports.is_empty()
                    && l.reconciliation.is_none()
                    && l.route.is_empty()
                    && l.evidence.iter().all(facts::EvidenceEdit::manual_only)
            });
        if !labels && !status {
            return Self::Ledger;
        }
        let simple = RowWrites {
            transactions: row.transactions.clone(),
            lifetimes: row.lifetimes.clone(),
            legs: if status {
                row.legs.clone()
            } else {
                Default::default()
            },
            ..Default::default()
        };
        if *row != simple {
            return Self::Ledger;
        }
        if index.is_empty() {
            index.extend(
                b.transactions
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (t.id.clone(), i)),
            );
        }
        Self::Posting(index.get(id).copied())
    }
    pub(super) fn is_local(&self) -> bool {
        matches!(self, Self::Posting(_))
    }
    pub(in crate::ordered_edits) fn snapshot(&self, b: &Budget) -> Budget {
        match self {
            Self::Ledger => b.clone(),
            Self::Posting(n) => Budget {
                schema_version: b.schema_version,
                transactions: n.iter().map(|&n| b.transactions[n].clone()).collect(),
                ..Budget::default()
            },
        }
    }
}

// Assignment is a two-sided relationship. Derive its identities from the
// accepted account rows, including inserts and deletes. This runs once for
// the forward record and supplies exactly the same dependencies to Undo.
pub(super) fn changed_links(before: &Budget, after: &Budget) -> BTreeSet<String> {
    fn links(b: &Budget) -> BTreeSet<(&str, &str)> {
        b.accounts
            .iter()
            .filter_map(|account| Some((decisions::Bank::feed(account)?, account.id.as_str())))
            .collect()
    }
    links(before)
        .symmetric_difference(&links(after))
        .map(|(id, _)| (*id).to_owned())
        .collect()
}

impl Action {
    // Only movements appended by the executed group are compensable. Keep
    // the immutable originals, including every month in a category merge.
    pub(super) fn compensate(
        &mut self,
        op: &Operation,
        before: &Budget,
        after: &Budget,
    ) -> Result<()> {
        if op
            .rows()
            .is_some_and(|r| r.movement.is_none() && r.compensations.is_empty())
        {
            return Ok(());
        }
        let history = |b: &Budget| {
            b.extra
                .get("moneyMoves")
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
        };
        let count = history(before);
        if history(after) <= count {
            return Ok(());
        }
        let row = self.first.edit()?;
        let appended = &after.extra["moneyMoves"].as_array().unwrap()[count..];
        row.extras.remove("moneyMoves");
        if let Some(extra) = row.patch.extras.as_mut() {
            extra.delete.retain(|k| k != "moneyMoves");
            if extra.set.is_empty() && extra.delete.is_empty() {
                row.patch.extras = None;
            }
        }
        for entry in appended {
            let mut metadata = entry.clone();
            metadata
                .as_object_mut()
                .ok_or("Invalid movement")?
                .remove("changes");
            row.compensations.push(metadata);
        }
        Ok(())
    }
}
