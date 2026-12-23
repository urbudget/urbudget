//! The native engine's durable write interface. A caller resolves one user
//! command (possibly many steps) or a replacement, then records its writes
//! before SQLite is allowed to save it. UI patches are never the action input.
use super::*;
use crate::patch::Extras;

impl Action {
    // A v6 journal retained only the rows it touched. Compile those rows
    // once through the same writer. Its explicit order includes untouched IDs.
    pub(in crate::ordered_edits) fn upgrade(seen: &Patch, forward: Patch) -> Result<Self> {
        let mut before = Budget::default();
        seen.clone().apply(&mut before);
        let mut after = before.clone();
        forward.clone().apply(&mut after);
        let mut edit = Self::record(&before, &after)?;
        fn order<T>(rows: &mut Option<Collection<T>>, source: Option<Collection<T>>) {
            let order = source.and_then(|s| s.order);
            if order.is_some() || rows.is_some() {
                rows.get_or_insert_with(|| Collection {
                    upsert: vec![],
                    delete: vec![],
                    order: None,
                })
                .order = order;
            }
        }
        let patch = &mut edit.first.edit()?.patch;
        order(&mut patch.accounts, forward.accounts);
        order(&mut patch.categories, forward.categories);
        order(&mut patch.transactions, forward.transactions);
        patch.schema_version = forward.schema_version;
        patch.name = forward.name;
        patch.currency = forward.currency;
        Ok(edit)
    }

    pub(super) fn start() -> Self {
        Self {
            version: CURRENT,
            action_id: crate::budgets::new_id(),
            ..Self::default()
        }
    }
}

impl RowWrites {
    // A sparse editor declares its targets even when a scalar equals the
    // current value. Never claim an omitted property. Structural writes and
    // evidence are already resolved by posting() against the validated row.
    fn declare_fields(
        &mut self,
        before: &Budget,
        id: &str,
        properties: Vec<crate::commands::TransactionProperty>,
    ) -> Result<()> {
        use crate::commands::TransactionProperty;
        let Some(row) = before.transactions.iter().find(|t| t.id == id) else {
            return Err("Unknown transaction edit".into());
        };
        if self
            .patch
            .transactions
            .iter()
            .any(|r| r.delete.iter().any(|key| key == id))
        {
            return Ok(());
        }
        for property in properties {
            let (key, write) = match property {
                TransactionProperty::Memo(text) => ("memo".into(), Write::Set(Value::String(text))),
                TransactionProperty::Payee(text) => {
                    ("payee".into(), Write::Set(Value::String(text)))
                }
                TransactionProperty::Date(date) => ("date".into(), Write::Set(Value::String(date))),
                TransactionProperty::Flag(name, value) => (name, Write::Set(Value::Bool(value))),
                TransactionProperty::RemoveFlag(name) => (name, Write::Remove),
                TransactionProperty::Status(status) => {
                    if self.transactions.get(id).is_some_and(|fields| {
                        fields.contains_key("accountId") || fields.contains_key("status")
                    }) || row.status == crate::domain::Cleared::Reconciled
                    {
                        continue;
                    }
                    let generation = row.extra.get(facts::SOURCE_GENERATION).cloned();
                    self.legs
                        .entry(id.to_owned())
                        .or_default()
                        .status
                        .insert(SRC.into(), (row.account_id.clone(), generation));
                    ("status".into(), Write::Set(json!(status)))
                }
            };
            // A normalized field produced by the engine takes precedence.
            self.transactions
                .entry(id.to_owned())
                .or_default()
                .entry(key)
                .or_insert(write);
        }
        Ok(())
    }

    fn transaction(&mut self, old: &Transaction, next: &Transaction) -> Result<()> {
        let (mut fields, guards) = posting(old, next)?;
        structural::conversion(old, next, &mut fields)?;
        // A companion endpoint is a prerequisite, never a replacement value.
        let mut guards = guards;
        guards.route.clear();
        if guards != Legs::default() {
            self.legs.insert(next.id.clone(), guards);
        }
        self.transactions.insert(next.id.clone(), fields);
        Ok(())
    }

    fn property(&mut self, key: &str, prior: Option<&Value>, next: Option<&Value>) {
        if HEAVY_EXTRAS.contains(&key) || prior == next {
            return;
        }
        let write = if key == "flagNames" && prior.into_iter().chain(next).all(Value::is_object) {
            let empty = Object::new();
            Write::Object(writes(
                prior.and_then(Value::as_object).unwrap_or(&empty),
                next.and_then(Value::as_object).unwrap_or(&empty),
            ))
        } else {
            atomic_change(key, prior, next)
        };
        if matches!(write, Write::Remove) {
            self.patch
                .extras
                .get_or_insert_with(Extras::default)
                .delete
                .push(key.to_owned());
        } else {
            self.extras.insert(key.to_owned(), write);
        }
    }
}

impl Action {
    // Author named text decisions even when they leave the row unchanged.
    pub(in crate::ordered_edits) fn posting(field: crate::store::PostingField, old: &Transaction, new: &Transaction) -> Result<Self> {
        Self::start().populate_posting(field, old, new)
    }

    pub(super) fn populate_posting(
        mut self, field: crate::store::PostingField, old: &Transaction, new: &Transaction,
    ) -> Result<Self> {
        let rows = self.first.edit()?;
        use crate::store::PostingField;
        match field {
            PostingField::Status => rows.transaction(old, new)?,
            PostingField::Memo | PostingField::Payee => {
                let (name,text) = if matches!(field,PostingField::Memo) { ("memo",&new.memo) } else { ("payee",&new.payee) };
                rows.transactions.entry(new.id.clone()).or_default()
                    .insert(name.into(), Write::Set(Value::String(text.clone())));
            }
        }
        let mut applied = old.clone();
        write_posting(
            &mut applied,
            rows.transactions[&new.id].clone(),
            rows.legs.get(&new.id).cloned().unwrap_or_default(),
        )?
        .ok_or("Invalid posting route")?;
        if applied != *new {
            return Err("ACTION_MISMATCH: Posting write did not reproduce its local row.".into());
        }
        Ok(self)
    }

    // Only snapshot migration and recovery enter through this adapter.
    pub(in crate::ordered_edits) fn record(before: &Budget, next: &Budget) -> Result<Self> {
        let mut action = Self::build(
            false,
            before,
            Patch::diff(before, next),
            &Patch::diff(next, before),
            vec![],
        )?;
        // Snapshot imports have no command intent. Record the original
        // assignment amounts, including the absence of a prior amount.
        let rows = action.first.edit()?;
        if let Some(changes) = &rows.patch.assignments {
            let guards = rows.assignment_guards.get_or_insert_with(BTreeMap::new);
            for row in &before.assignments {
                if changes
                    .upsert
                    .iter()
                    .any(|a| a.month == row.month && a.category_id == row.category_id)
                {
                    guards
                        .insert(format!("{}:{}", row.month, row.category_id), row.amount);
                }
            }
        }
        Ok(action)
    }

    // Resolve independent edits before the journal is frozen. Structural
    // changes retain their dependencies. History uses the accepted groups.
    pub(crate) fn command(
        before: &Budget,
        patch: Patch,
        inverse: &Patch,
        writes: crate::commands::CommandWrites,
    ) -> Result<Self> {
        use crate::commands::CommandWrites;
        let mut save = match writes {
            CommandWrites::ReplaceCategory(request) => {
                let mut save = Self::start();
                save.first = Operation::ReplaceCategory {
                    request,
                    schema: None,
                };
                return Ok(save);
            }
            CommandWrites::EditTransaction { id, properties } => {
                let mut save = Self::author(before, patch, inverse, vec![])?;
                save.first.edit()?.declare_fields(before, &id, properties)?;
                save.first.edit()?.creations();
                save.separate_fields()?;
                return Ok(save);
            }
            CommandWrites::Posting => {
                let mut save = Self::author(before, patch, inverse, vec![])?;
                save.first.edit()?.creations();
                save.separate_fields()?;
                return Ok(save);
            }
            CommandWrites::Advance => {
                let mut save = Self::author(before, patch, inverse, vec![])?;
                save.first.edit()?.record_advances(before)?;
                save
            }
            CommandWrites::Unclassified => return Err("Missing budget writer".into()),
            CommandWrites::Categories
            | CommandWrites::Planning
            | CommandWrites::Payees
            | CommandWrites::Schedule
            | CommandWrites::Settings
            | CommandWrites::Account
            | CommandWrites::Loan
            | CommandWrites::LinkedPosting
            | CommandWrites::Reconciliation
            | CommandWrites::Replacement => Self::author(before, patch, inverse, vec![])?,
            CommandWrites::BankLink(input) => {
                let mut save = Self::start();
                save.first.edit()?.bank = Some(decisions::Bank::author(before, &input)?);
                return Ok(save);
            }
            CommandWrites::Header {
                settings,
                name,
                currency,
                date_format,
            } => {
                let mut save = Self::author(before, patch, inverse, vec![])?;
                let op = save.first.edit()?;
                op.patch.name = name;
                op.patch.currency = currency;
                if let Some(value) = date_format {
                    op.extras.insert("dateFormat".into(), Write::Set(value));
                }
                for (key, values) in settings {
                    op.extras.remove(&key);
                    if let Some(extra) = op.patch.extras.as_mut() {
                        extra.delete.retain(|k| k != &key);
                        if extra.delete.is_empty() && extra.set.is_empty() {
                            op.patch.extras = None;
                        }
                    }
                    let mut marks = Fields::new();
                    for (name, value) in values {
                        let write = value.map_or(Write::Remove, Write::Set);
                        if key == "numberFormat" && name != "symbol" {
                            marks.insert(name, write);
                        } else {
                            save.then
                                .push(decisions::setting(&key, Fields::from([(name, write)])));
                        }
                    }
                    if !marks.is_empty() {
                        save.then.push(decisions::setting(&key, marks));
                    }
                }
                return Ok(save);
            }
            CommandWrites::Keyed {
                owner,
                collection,
                id,
                field,
                value,
                income,
            } => {
                use crate::commands::FieldOwner;
                let mut save = Self::author(before, patch, inverse, vec![])?;
                let op = save.first.edit()?;
                if let Some(value) = income {
                    op.extras.insert("expectedIncome".into(), Write::Set(value));
                }
                let fields = match owner {
                    FieldOwner::Budget => &mut op.extras,
                    FieldOwner::Category(id) => op.categories.entry(id).or_default(),
                    FieldOwner::Account(id) => op.accounts.entry(id).or_default(),
                };
                let cell = fields
                    .entry(collection.into())
                    .or_insert_with(|| Write::Rows {
                        edits: Fields::new(),
                        order: None,
                        remove_empty: field.is_none(),
                    });
                if let Write::Rows { edits, .. } = cell {
                    let value = value.map_or(Write::Remove, Write::Set);
                    if let Some(name) = field {
                        let row = edits
                            .entry(id)
                            .or_insert_with(|| Write::Object(Fields::new()));
                        if let Write::Object(fields) = row {
                            fields.insert(name.into(), value);
                        }
                    } else {
                        edits.insert(id, value);
                    }
                }
                save
            }
            CommandWrites::Controls { owner, values } => {
                use crate::commands::FieldOwner;
                let mut save = Self::author(before, patch, inverse, vec![])?;
                let op = save.first.edit()?;
                let fields = match owner {
                    FieldOwner::Account(id) if before.accounts.iter().any(|a| a.id == id) => {
                        Some(op.accounts.entry(id).or_default())
                    }
                    FieldOwner::Category(id) if before.categories.iter().any(|a| a.id == id) => {
                        Some(op.categories.entry(id).or_default())
                    }
                    FieldOwner::Budget => Some(&mut op.extras),
                    _ => None, // New records already contain every initial field.
                };
                if let Some(fields) = fields {
                    for (k, v) in values {
                        fields
                            .entry(k)
                            .or_insert_with(|| v.map_or(Write::Remove, Write::Set));
                    }
                }
                op.accounts.retain(|_, v| !v.is_empty());
                op.categories.retain(|_, v| !v.is_empty());
                save
            }
            CommandWrites::Bulk {
                account,
                ids,
                field,
                value,
            } => {
                let mut save = Self::author(before, patch, inverse, vec![])?;
                if field == "status" {
                    save.declare_statuses(
                        before,
                        &account,
                        ids,
                        serde_json::from_value(value).map_err(error)?,
                    )?;
                    return Ok(save);
                }
                for id in ids {
                    // Selection was resolved once by the command. No per-ID
                    // scan of the original ledger is necessary for labels.
                    if !matches!(field.as_str(), "memo" | "payee") || !value.is_string() {
                        return Err("Invalid bulk property".into());
                    }
                    save.first
                        .edit()?
                        .transactions
                        .entry(id)
                        .or_default()
                        .entry(field.clone())
                        .or_insert_with(|| Write::Set(value.clone()));
                }
                save.separate_fields()?;
                save
            }
            CommandWrites::Funding(group) => {
                // Only a funding workflow creates history. A raw cell import
                // or a legacy action must not generate a second movement.
                let authored = patch
                    .extras
                    .as_ref()
                    .and_then(|e| e.set.get("moneyMoves"))
                    .and_then(Value::as_array)
                    .and_then(|v| v.last())
                    .cloned();
                let mut save = Self::author(before, patch, inverse, group)?;
                let id = save.action_id.clone();
                let rows = save.first.edit()?;
                rows.extras.remove("moneyMoves");
                rows.movement = match (authored, rows.funding.as_slice()) {
                    (Some(mut row), _) => {
                        row.as_object_mut()
                            .ok_or("Invalid funding history")?
                            .remove("changes");
                        Some(row)
                    }
                    (
                        None,
                        [crate::commands::Funding::Set {
                            month, category, ..
                        }],
                    ) => {
                        let name = &before
                            .categories
                            .iter()
                            .find(|c| c.id == *category)
                            .ok_or("Unknown funding category")?
                            .name;
                        Some(
                            json!({"at":chrono::Utc::now().to_rfc3339(), "operationId":id,
                            "description":format!("Updated assigned amount for {name}"), "kind":"assign", "month":month}),
                        )
                    }
                    _ => None,
                };
                save
            }
            CommandWrites::Patch(cells) => {
                let mut save = Self::author(before, patch, inverse, cells)?;
                save.separate_cells()?;
                save
            }
        };
        save.first.edit()?.creations();
        if save
            .first
            .edit()?
            .transactions
            .values()
            .any(|fields| fields.contains_key("splits"))
        {
            save.separate_fields()?;
        }
        Ok(save)
    }

    fn separate_cells(&mut self) -> Result<()> {
        let op = self.first.edit()?;
        if !op.funding.is_empty() && op.patch.categories.is_none() {
            let mut assignments = RowWrites::default();
            assignments.funding = std::mem::take(&mut op.funding);
            assignments.patch.assignments = op.patch.assignments.take();
            if let Some(history) = op.extras.remove("moneyMoves") {
                assignments.extras.insert("moneyMoves".into(), history);
            }
            if assignments.extras.is_empty() && assignments.patch.assignments.is_none() {
                for cell in assignments.funding {
                    self.then.push(Operation::Records(Box::new(RowWrites {
                        funding: vec![cell],
                        ..Default::default()
                    })));
                }
            } else {
                self.then.push(Operation::Records(Box::new(assignments)));
            }
        }
        Ok(())
    }

    // Keep labels and an explicitly manual clear independent. Imported facts,
    // reconciliation and changes of route stay with their posting.
    pub(super) fn separate_fields(&mut self) -> Result<()> {
        let op = self.first.edit()?;
        for (id, fields) in &mut op.transactions {
            for key in ["memo", "payee", "status"] {
                let mut part = RowWrites::default();
                if key == "status" {
                    let Some(legs) = op.legs.get_mut(id) else {
                        continue;
                    };
                    if legs.reconciliation.is_some()
                        || !legs.imports.is_empty()
                        || !legs.evidence.iter().all(facts::EvidenceEdit::manual_source)
                        || !fields.contains_key(key)
                    {
                        continue;
                    }
                    let Some(status) = legs.status.remove(SRC) else {
                        continue;
                    };
                    let leg = part.legs.entry(id.clone()).or_default();
                    leg.status.insert(SRC.into(), status);
                    leg.evidence = std::mem::take(&mut legs.evidence);
                }
                if let Some(write) = fields.remove(key) {
                    part.transactions
                        .entry(id.clone())
                        .or_default()
                        .insert(key.into(), write);
                    self.then.push(Operation::Records(Box::new(part)));
                }
            }
        }
        op.legs.retain(|_, leg| *leg != Legs::default());
        op.transactions
            .retain(|id, fields| !fields.is_empty() || op.legs.contains_key(id));
        let schema = op.patch.schema_version.take();
        if op.empty() && !self.then.is_empty() {
            self.first = self.then.remove(0);
        }
        self.first.set_schema(schema);
        Ok(())
    }

    /// Consume the exact row writes prepared for SQLite. The inverse supplies
    /// only touched before-images. Structural inserts alone carry full rows.
    pub(crate) fn author(
        before: &Budget,
        patch: Patch,
        inverse: &Patch,
        funding: Vec<crate::commands::Funding>,
    ) -> Result<Self> {
        Self::build(true, before, patch, inverse, funding)
    }

    fn build(
        current: bool,
        before: &Budget,
        mut patch: Patch,
        inverse: &Patch,
        funding: Vec<crate::commands::Funding>,
    ) -> Result<Self> {
        strip(&mut patch);
        let mut save = Self::start();
        let edit = save.first.edit()?;
        let touched: BTreeSet<_> = funding.iter().flat_map(|f| f.targets()).collect();
        if let Some(changes) = &mut patch.assignments {
            changes.upsert.retain(|a| {
                let key = (a.month.as_str(), a.category_id.as_str());
                // Keep explicitly written extension properties alongside a set.
                !touched.contains(&key)
                    || before
                        .assignments
                        .iter()
                        .find(|old| (old.month.as_str(), old.category_id.as_str()) == key)
                        .map_or(!a.extra.is_empty(), |old| old.extra != a.extra)
            });
            if changes.upsert.is_empty() && changes.delete.is_empty() {
                patch.assignments = None;
            }
        }
        edit.funding = funding;
        split_updates(&mut patch.accounts, &inverse.accounts, |a, b| {
            let mut fields = writes(json!(a).as_object().unwrap(), json!(b).as_object().unwrap());
            if current && decisions::Bank::feed(a) != decisions::Bank::feed(b) {
                // A replacement owns the entire provider object. A settings
                // change to the same relationship still owns only its keys.
                if let Some(link) = b.extra.get("simplefin") {
                    fields.insert("simplefin".into(), Write::Set(link.clone()));
                }
            }
            edit.accounts.insert(b.id.clone(), fields);
            Ok(())
        })?;
        split_updates(&mut patch.categories, &inverse.categories, |a, b| {
            edit.categories.insert(
                b.id.clone(),
                action_fields(json!(a).as_object().unwrap(), json!(b).as_object().unwrap()),
            );
            Ok(())
        })?;
        let linked = patch.clone();
        split_updates(&mut patch.transactions, &inverse.transactions, |a, b| {
            if current {
                return edit.transaction(a, b);
            }
            let (fields, guards) = posting(a, b)?;
            if guards != Legs::default() {
                edit.legs.insert(b.id.clone(), guards);
            }
            edit.transactions.insert(b.id.clone(), fields);
            Ok(())
        })?;
        if let Some(properties) = patch.extras.take() {
            for (key, value) in &properties.set {
                edit.property(key, before.extra.get(key), Some(value));
            }
            for key in &properties.delete {
                edit.property(key, before.extra.get(key), None);
            }
        }
        patch.extras = edit.patch.extras.take();
        edit.patch = patch;
        *edit = std::mem::take(edit).dependencies(before, &linked)?;
        Ok(save)
    }
}

fn split_updates<T: Keyed>(
    forward: &mut Option<Collection<T>>,
    inverse: &Option<Collection<T>>,
    mut emit: impl FnMut(&T, &T) -> Result<()>,
) -> Result<()> {
    let Some(rows) = forward else { return Ok(()) };
    let old: HashMap<_, _> = inverse
        .iter()
        .flat_map(|r| &r.upsert)
        .map(|r| (r.key(), r))
        .collect();
    for row in std::mem::take(&mut rows.upsert) {
        if let Some(prior) = old.get(row.key()) {
            emit(prior, &row)?;
        } else {
            rows.upsert.push(row);
        }
    }
    if rows.upsert.is_empty() && rows.delete.is_empty() && rows.order.is_none() {
        *forward = None;
    }
    Ok(())
}
