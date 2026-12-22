//! Conditional writes use edit IDs, never the value or a device clock.
//! The map is private to the encrypted checkpoint and the local binding.
use super::*;

pub(super) fn child(parent: &str, id: &str) -> String {
    format!("{parent}/{}", id.replace('~', "~0").replace('/', "~1"))
}
fn fields(out: &mut BTreeSet<String>, parent: &str, fields: &Fields) {
    for (name, op) in fields {
        let path = child(parent, name);
        match op {
            Write::Object(keys) if !keys.is_empty() => self::fields(out, &path, keys),
            Write::Rows { edits, order, .. } => {
                if order.is_some() {
                    out.insert(format!("{path}/~order"));
                }
                self::fields(out, &path, edits);
            }
            _ => {
                out.insert(path);
            }
        }
    }
}
fn records<T: Keyed>(
    out: &mut BTreeSet<String>,
    name: &str,
    rows: &Option<Collection<T>>,
    changes: &Records,
) {
    if let Some(rows) = rows {
        if rows.order.is_some() {
            out.insert(format!("{name}/~order"));
        }
        for id in rows
            .upsert
            .iter()
            .map(Keyed::key)
            .chain(rows.delete.iter().map(String::as_str))
        {
            out.insert(child(name, id));
        }
    }
    for (id, edits) in changes {
        fields(out, &child(name, id), edits);
    }
}

pub(in crate::ordered_edits) fn mechanical_paths(
    p: &Patch,
    accounts: &Records,
    categories: &Records,
    transactions: &Records,
    extras: &Fields,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if p.name.is_some() {
        out.insert("name".into());
    }
    if p.currency.is_some() {
        out.insert("currency".into());
    }
    records(&mut out, "accounts", &p.accounts, accounts);
    records(&mut out, "categories", &p.categories, categories);
    records(&mut out, "transactions", &p.transactions, transactions);
    if let Some(changes) = &p.assignments {
        for (month, id) in changes
            .upsert
            .iter()
            .map(|a| (&a.month, &a.category_id))
            .chain(changes.delete.iter().map(|a| (&a.month, &a.category_id)))
        {
            out.insert(child(&child("assignments", month), id));
        }
    }
    fields(&mut out, "extras", extras);
    if let Some(extras) = &p.extras {
        for key in extras.set.keys().chain(&extras.delete) {
            out.insert(child("extras", key));
        }
    }
    out
}

impl RowWrites {
    pub(in crate::ordered_edits) fn paths(&self) -> BTreeSet<String> {
        let mut out = mechanical_paths(
            &self.patch,
            &self.accounts,
            &self.categories,
            &self.transactions,
            &self.extras,
        );
        out.extend(self.bank_links.iter().map(|id| child("bankLinks", id)));
        out.extend(self.create.iter().map(|t| child("transactions", &t.id)));
        for (id, leg) in &self.legs {
            for evidence in &leg.evidence {
                let path = child("transactions", id);
                out.insert(child(
                    &format!("{path}/~evidence"),
                    &json!(evidence)["leg"].to_string(),
                ));
            }
        }
        for (month, id) in self.funding.iter().flat_map(|f| f.targets()) {
            out.insert(child(&child("assignments", month), id));
        }
        out
    }
}

impl Operation {
    pub(in crate::ordered_edits) fn paths(&self) -> BTreeSet<String> {
        match self {
            Self::Records(rows) => rows.paths(),
            Self::ReplaceCategory { request, .. } => {
                BTreeSet::from([child("categories", request.source())])
            }
        }
    }

    // A field edit also depends on the existence of the same row. Conversely
    // deleting a row must see every newer write anywhere inside that row.
    pub(in crate::ordered_edits) fn observed(&self, writers: &Writers) -> Writers {
        let mut result = Writers::new();
        let mut observed = self.paths();
        // Changing a confirmed amount, date or route can invalidate a later
        // statement. Guard the evidence as a dependency, not as a write.
        for (id, fields) in self.rows().into_iter().flat_map(|row| &row.transactions) {
            if fields.keys().any(|key| {
                matches!(
                    key.as_str(),
                    "date" | "accountId" | "transferAccountId" | "amount" | "splits"
                )
            }) {
                let row = child("transactions", id);
                for k in ["status", "transferStatus", "~evidence"] {
                    observed.insert(format!("{row}/{k}"));
                }
            }
        }
        for path in observed {
            let mut part = path.as_str();
            loop {
                if let Some(id) = writers.get(part) {
                    result.insert(part.to_owned(), id.clone());
                }
                let Some((parent, _)) = part.rsplit_once('/') else {
                    break;
                };
                part = parent;
            }
            let prefix = format!("{path}/");
            for (key, id) in writers
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
            {
                result.insert(key.clone(), id.clone());
            }
        }
        result
    }
}

impl Action {
    pub(in crate::ordered_edits) fn paths(&self) -> BTreeSet<String> {
        self.operations().flat_map(Operation::paths).collect()
    }
    pub(in crate::ordered_edits) fn observed(&self, writers: &Writers) -> Writers {
        self.operations()
            .flat_map(|op| op.observed(writers))
            .collect()
    }
    pub(super) fn eligibility(&self, writers: &Writers) -> Vec<bool> {
        let Some(expected) = &self.requires else {
            return vec![true; 1 + self.then.len()];
        };
        if self.version < 5 {
            return vec![*expected == self.observed(writers)];
        }
        let mut eligible: Vec<_> = self
            .operations()
            .map(|op| op.observed(expected) == op.observed(writers))
            .collect();
        if eligible.len() > 1 && eligible.contains(&false) {
            // Reversing only part of a chain that used the same cell or row
            // can create money. Close the blocked set over actual overlaps.
            let paths: Vec<_> = self.operations().map(Operation::paths).collect();
            let mut blocked: Vec<_> = eligible
                .iter()
                .enumerate()
                .filter_map(|(i, &ok)| (!ok).then_some(i))
                .collect();
            while let Some(i) = blocked.pop() {
                for (j, ok) in eligible.iter_mut().enumerate() {
                    if *ok
                        && paths[i]
                            .iter()
                            .any(|x| paths[j].iter().any(|y| super::history::overlaps(x, y)))
                    {
                        *ok = false;
                        blocked.push(j);
                    }
                }
            }
        }
        eligible
    }

    pub(in crate::ordered_edits) fn record_effects(&self, writers: &mut Writers) {
        record(writers, &self.action_id, &self.paths());
    }
}

pub(in crate::ordered_edits) fn record(writers: &mut Writers, id: &str, paths: &BTreeSet<String>) {
    for path in paths {
        let prefix = format!("{path}/");
        while let Some((key, _)) = writers.range(prefix.clone()..).next() {
            if !key.starts_with(&prefix) {
                break;
            }
            writers.remove(&key.clone());
        }
        writers.insert(path.clone(), id.to_owned());
    }
}

pub(super) fn effective<'w>(writers: &'w Writers, mut path: &str) -> Option<&'w String> {
    loop {
        if let Some(id) = writers.get(path) {
            return Some(id);
        }
        path = path.rsplit_once('/')?.0;
    }
}
