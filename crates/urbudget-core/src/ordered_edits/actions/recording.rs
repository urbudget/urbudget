//! Restrict comparison and execution to the inputs of independent operations.
//! The eligibility check positively matches the entire operation. New fields
//! fall back to full recording until their complete write set is known.
use super::*;

pub(in crate::ordered_edits) enum Scope {
    Ledger,
    Posting(Option<usize>),
    // Positions before start cannot be read or replaced by this operation.
    Append { start: usize, inputs: Box<Budget> },
}
impl Scope {
    fn index(b: &Budget, index: &mut HashMap<String, usize>) {
        if index.is_empty() {
            index.extend(
                b.transactions
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (t.id.clone(), i)),
            );
        }
    }

    // The v6 insert can restore missing definitions, displace bank claims or
    // resume deferred work. Only an append with none of those dependencies
    // can run on a slice. The immutable action already binds the new rows.
    fn append(
        b: &Budget,
        row: &RowWrites,
        index: &mut HashMap<String, usize>,
        writers: &Writers,
    ) -> Option<Self> {
        if b.extra.contains_key(facts::WAITING)
            || *row
                != (RowWrites {
                    create: row.create.clone(),
                    required_accounts: row.required_accounts.clone(),
                    required_categories: row.required_categories.clone(),
                    lifetimes: row.lifetimes.clone(),
                    ..Default::default()
                })
        {
            return None;
        }
        Self::index(b, index);
        let mut ids = BTreeSet::new();
        let mut accounts = BTreeSet::new();
        let mut categories = BTreeSet::new();
        for t in &row.create {
            if index.contains_key(&t.id)
                || writers.contains_key(&owners::child("transactions", &t.id))
                || !ids.insert(&t.id)
                || !legacy::claims(t).ok()?.is_empty()
            {
                return None;
            }
            accounts.extend(accounts_used(t));
            categories.extend(t.splits.iter().filter_map(|s| s.category_id.as_deref()));
        }
        accounts.extend(row.required_accounts.iter().map(|a| a.id.as_str()));
        categories.extend(row.required_categories.iter().map(|c| c.id.as_str()));
        let mut inputs = Budget {
            schema_version: b.schema_version,
            ..Budget::default()
        };
        for id in accounts {
            inputs
                .accounts
                .push(b.accounts.iter().find(|a| a.id == id)?.clone());
        }
        for id in categories {
            inputs
                .categories
                .push(b.categories.iter().find(|c| c.id == id)?.clone());
        }
        Some(Self::Append {
            start: b.transactions.len(),
            inputs: Box::new(inputs),
        })
    }

    pub(super) fn for_operation(
        b: &Budget,
        op: &Operation,
        index: &mut HashMap<String, usize>,
        writers: &Writers,
    ) -> Self {
        let Some(row) = op.rows() else {
            return Self::Ledger;
        };
        if !row.create.is_empty() {
            return Self::append(b, row, index, writers).unwrap_or(Self::Ledger);
        }
        if row.transactions.len() != 1 {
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
        Self::index(b, index);
        Self::Posting(index.get(id).copied())
    }
    pub(super) fn is_local(&self) -> bool {
        !matches!(self, Self::Ledger)
    }
    pub(in crate::ordered_edits) fn snapshot(&self, b: &Budget) -> Budget {
        match self {
            Self::Ledger => b.clone(),
            Self::Append { start, inputs } => Budget {
                schema_version: b.schema_version,
                transactions: b.transactions[*start..].to_vec(),
                ..inputs.as_ref().clone()
            },
            Self::Posting(n) => Budget {
                schema_version: b.schema_version,
                transactions: n.iter().map(|&n| b.transactions[n].clone()).collect(),
                ..Budget::default()
            },
        }
    }

    // Execute both saved effects and fresh decisions against the very same
    // dependencies. Never install a different footprint under this proof.
    pub(super) fn execute<T>(
        &self,
        b: &mut Budget,
        index: &mut HashMap<String, usize>,
        op: &Operation,
        apply: impl FnOnce(&mut Budget, &mut HashMap<String, usize>, &Self) -> Result<T>,
    ) -> Result<T> {
        let Self::Append { inputs, .. } = self else {
            return apply(b, index, self);
        };
        let mut slice = inputs.as_ref().clone();
        let result = apply(&mut slice, &mut HashMap::new(), &Self::Ledger)?;
        let rows = std::mem::take(&mut slice.transactions);
        let schema = std::mem::replace(&mut slice.schema_version, inputs.schema_version);
        let requested = &op.rows().unwrap().create;
        if slice != **inputs || &rows != requested || schema < inputs.schema_version {
            return Err("Insert changed data outside its declared scope".into());
        }
        b.schema_version = schema;
        for t in rows {
            index.insert(t.id.clone(), b.transactions.len());
            b.transactions.push(t);
        }
        Ok(result)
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
