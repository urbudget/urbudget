//! Immutable actions. This engine has one input state. The author resolves
//! IDs, dates and command parameters once, before committing an action.
use super::*;
mod decisions;
mod history;
mod recording;
// Preserve older queue semantics even when the private codec advances.
pub(super) const DECISIONS: u8 = 6;
const CURRENT: u8 = DECISIONS;
pub(crate) mod legacy;
mod owners;
pub(super) use owners::{mechanical_paths, record as record_writers};
mod rules;
mod schedules;
mod structural;
mod writer;
use crate::{domain::Transaction, posting_facts as facts, projection::Projection};
use serde_json::json;
use std::collections::{BTreeSet, HashMap};

type Object = Map<String, Value>;
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Legs {
    // A clear is for one account generation, including generation zero.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    status: BTreeMap<String, (String, Option<Value>)>,
    // Older action versions carried the authored companion for replay.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    route: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    evidence: Vec<facts::EvidenceEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    legacy_lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reconciliation: Option<(String, i64)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    release_invalid_lock: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    imports: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Action {
    pub(super) version: u8,
    pub(super) action_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) requires: Option<Writers>,
    // Stable reference. If both saves are pending, execution binds the
    // reversal to the actual predecessor in this pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) reverse_of: Option<String>,
    // An accepted copy elsewhere proves identity, not the previous values.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) unproven_predecessor: bool,
    // Local proof for consecutive Undo/Redo. Never sent in effect pages.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) restores: Writers,
    // The first operation retains the original flat wire representation.
    // Successive operations have one identity (save ID, zero-based ordinal).
    #[serde(flatten)]
    first: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    then: Vec<Operation>,
}

// Only the codec knows the flat v1-v4 shape. A category replacement and
// ordinary row writes cannot coexist inside an executable operation.
#[derive(Clone, Debug, PartialEq)]
enum Operation {
    Records(Box<RowWrites>),
    ReplaceCategory {
        request: crate::category_replace::Request,
        schema: Option<u32>,
    },
}

impl Default for Operation {
    fn default() -> Self {
        Self::Records(Box::default())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireOperation<T> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replace_category: Option<crate::category_replace::Request>,
    #[serde(flatten)]
    rows: T,
}

impl Serialize for Operation {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::Records(rows) => WireOperation {
                replace_category: None,
                rows,
            }
            .serialize(serializer),
            Self::ReplaceCategory { request, schema } => {
                let mut rows = RowWrites::default();
                rows.patch.schema_version = *schema;
                WireOperation {
                    replace_category: Some(request.clone()),
                    rows,
                }
                .serialize(serializer)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Operation {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let WireOperation {
            replace_category,
            mut rows,
        } = WireOperation::<Box<RowWrites>>::deserialize(deserializer)?;
        let Some(request) = replace_category else {
            return Ok(Self::Records(rows));
        };
        let schema = rows.patch.schema_version.take();
        if *rows != RowWrites::default() {
            return Err(serde::de::Error::custom(
                "Invalid combined category operation",
            ));
        }
        Ok(Self::ReplaceCategory { request, schema })
    }
}

impl Operation {
    fn rows(&self) -> Option<&RowWrites> {
        match self {
            Self::Records(rows) => Some(rows),
            Self::ReplaceCategory { .. } => None,
        }
    }
    fn edit(&mut self) -> Result<&mut RowWrites> {
        match self {
            Self::Records(rows) => Ok(rows),
            Self::ReplaceCategory { .. } => Err("Cannot append row writes to a replacement".into()),
        }
    }
    fn empty(&self) -> bool {
        self.rows().is_some_and(RowWrites::empty)
    }
    fn kind(&self) -> &'static str {
        self.rows().map_or("replaceCategory", RowWrites::kind)
    }
    fn has_structural_command(&self) -> bool {
        self.rows().is_none_or(RowWrites::has_structural_command)
    }
    fn schema(&self) -> Option<u32> {
        match self {
            Self::Records(rows) => rows.patch.schema_version,
            Self::ReplaceCategory { schema, .. } => *schema,
        }
    }
    fn set_schema(&mut self, value: Option<u32>) {
        match self {
            Self::Records(rows) => rows.patch.schema_version = value,
            Self::ReplaceCategory { schema, .. } => *schema = value,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RowWrites {
    // None means this is a legacy or not-yet-bound operation. An empty
    // checkpoint means the original lifetime, including duplicate imports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lifetimes: Option<Writers>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bank: Option<decisions::Bank>,
    // Undo depends on the assignment of each affected feed, even when
    // a subsequent link writes an entirely different account.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    bank_links: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    compensations: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    create: Vec<Transaction>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    after_delete: Writers,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    advances: BTreeMap<String, structural::Advance>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    funding: Vec<crate::commands::Funding>,
    // Metadata chosen once by the author. Amounts are calculated at execution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    movement: Option<Value>,
    patch: Patch,
    accounts: Records,
    categories: Records,
    transactions: Records,
    legs: BTreeMap<String, Legs>,
    extras: Fields,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    assignment_guards: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    required_expenses: Vec<Transaction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    required_categories: Vec<crate::domain::Category>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    required_accounts: Vec<crate::domain::Account>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    installments: Vec<rules::Installment>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unlinked_deletes: BTreeSet<String>,
}

fn named(t: &mut Transaction) {
    for (n, line) in t.splits.iter_mut().enumerate() {
        let value = json!(line);
        if crate::sync_changes::split_key(&value).is_none() {
            line.extra.insert(
                "legId".into(),
                json!(crate::split_identity::legacy_id(&t.id, n, &value)),
            );
        }
    }
}
fn object(t: &Transaction) -> Result<Object> {
    serde_json::to_value(t)
        .map_err(error)?
        .as_object()
        .cloned()
        .ok_or_else(|| "Invalid transaction".into())
}

const SRC: &str = "source";
const DST: &str = "destination";
fn location(key: &str) -> (&'static str, &'static str, &'static str) {
    if key == SRC {
        ("accountId", "status", facts::SOURCE_GENERATION)
    } else {
        (
            "transferAccountId",
            "transferStatus",
            facts::DESTINATION_GENERATION,
        )
    }
}
fn routes(row: &Object) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for key in [SRC, DST] {
        if let Some(id) = row.get(location(key).0).and_then(Value::as_str) {
            out.insert(key.into(), id.into());
        }
    }
    for line in row["splits"].as_array().into_iter().flatten() {
        if let (Some(id), Some(account)) = (
            crate::sync_changes::split_key(line),
            line["transferAccountId"].as_str(),
        ) {
            out.insert(id.into(), account.into());
        }
    }
    out
}
fn target<'a>(row: &'a mut Object, key: &str) -> Option<&'a mut Object> {
    match key {
        SRC | DST => Some(row),
        _ => row
            .get_mut("splits")?
            .as_array_mut()?
            .iter_mut()
            .find(|line| crate::sync_changes::split_key(line) == Some(key))?
            .as_object_mut(),
    }
}
fn field_set<'a>(fields: &'a mut Fields, key: &str) -> Option<&'a mut Fields> {
    if matches!(key, SRC | DST) {
        return Some(fields);
    }
    let Write::Rows { edits, .. } = fields.get_mut("splits")? else {
        return None;
    };
    let Write::Object(data) = edits.get_mut(key)? else {
        return None;
    };
    Some(data)
}

fn action_fields(a: &Object, b: &Object) -> Fields {
    let mut fields = writes(a, b);
    for (key, write) in &mut fields {
        *write = if matches!(key.as_str(), "targetChanges" | "expectedIncomeChanges") {
            atomic_change(key, a.get(key), b.get(key))
        } else {
            action_change(key, a.get(key), b.get(key))
        };
    }
    if fields.contains_key("categoryId") || fields.contains_key("subcategoryId") {
        for key in [
            "categoryId",
            "subcategoryId",
            "reimburses",
            "reimbursementDeposit",
            "unassigned",
        ] {
            fields.insert(key.to_string(), change(key, a.get(key), b.get(key)));
        }
    }
    fields
}
fn atomic_change(key: &str, old: Option<&Value>, new: Option<&Value>) -> Write {
    let mut op = action_change(key, old, new);
    if let Write::Rows { edits, .. } = &mut op {
        if let (Some((_, before)), Some((_, after))) = (
            old.and_then(Value::as_array).and_then(|l| rows(key, l)),
            new.and_then(Value::as_array).and_then(|l| rows(key, l)),
        ) {
            for (id, edit) in edits {
                if matches!(key, "targetChanges" | "expectedIncomeChanges") {
                    *edit = after.get(id).cloned().map_or(Write::Remove, Write::Set);
                } else if let Write::Object(fields) = edit {
                    *fields = action_fields(
                        before[id].as_object().unwrap(),
                        after[id].as_object().unwrap(),
                    );
                    if key == "schedules" {
                        schedules::narrow(fields, &before[id], &after[id]);
                    }
                }
            }
        }
    }
    op
}

fn posting(old: &Transaction, new: &Transaction) -> Result<(Fields, Legs)> {
    let (mut before, mut after) = (old.clone(), new.clone());
    if before.splits != after.splits {
        crate::split_identity::inherit_legacy(&mut after, &before.splits);
        named(&mut before);
        named(&mut after);
    }
    let (mut a, mut b) = (object(&before)?, object(&after)?);
    let imports = legacy::read(&b)
        .into_iter()
        .filter(|pair| !legacy::read(&a).contains(pair))
        .filter_map(|(id, leg)| Some((id, leg.read(&b)?.get("amount")?.clone())))
        .collect();
    let mut guards = Legs {
        imports,
        evidence: facts::evidence_edits(&mut a, &mut b)?,
        ..Default::default()
    };
    let mut fields = action_fields(&a, &b);
    if old.amount != new.amount
        && old.status == crate::domain::Cleared::Cleared
        && new.status == old.status
    {
        guards.release_invalid_lock = true;
    }
    if new.status == crate::domain::Cleared::Reconciled && old.status != new.status {
        guards.reconciliation = Some((new.date.clone(), new.amount));
    }

    if fields.contains_key("splits") {
        fields.insert(
            "splits".into(),
            atomic_change("splits", a.get("splits"), b.get("splits")),
        );
    }
    if fields.contains_key("splits") {
        for (current, original) in after.splits.iter().zip(&new.splits) {
            if crate::sync_changes::split_key(&json!(original)).is_none() {
                if let Some(k) = crate::sync_changes::split_key(&json!(current)) {
                    guards.legacy_lines.push(k.to_owned());
                }
            }
        }
    }
    if !after.splits.is_empty() {
        fields.remove("amount");
    }
    let route = routes(&b);
    if routes(&a) != route && route.len() > 1 {
        guards.route = route.clone();
    }
    for (key, account) in route {
        let (owner, status, generation) = location(&key);
        let Some(changes) = field_set(&mut fields, &key) else {
            continue;
        };
        if changes.contains_key(status) && !changes.contains_key(owner) {
            let g = target(&mut b, &key).and_then(|r| r.get(generation).cloned());
            guards.status.insert(key, (account, g));
        }
    }
    Ok((fields, guards))
}

// Build the reimbursement index once for a batch, including the inverse of a bulk insert.
fn linked_expenses<'a>(transactions: impl Iterator<Item = &'a Transaction>) -> BTreeSet<&'a str> {
    transactions.flat_map(|t| &t.splits).filter_map(crate::reimburse::link).collect()
}

fn accounts_used(t: &Transaction) -> impl Iterator<Item = &str> {
    std::iter::once(t.account_id.as_str())
        .chain(t.transfer_account_id.as_deref())
        .chain(t.splits.iter().filter_map(crate::ledger::transfer))
}

impl Action {
    fn operations(&self) -> impl Iterator<Item = &Operation> {
        std::iter::once(&self.first).chain(&self.then)
    }

    // Exact whitelist. Even an additional guard, secondary command or
    // empty legacy lifetime field changes what the interpreter may read.
    #[cfg(feature = "test-support")]
    pub(crate) fn plain_memo<'a>(&'a self, writers: &Writers) -> Option<&'a str> {
        let rows = self.first.rows()?;
        let (id, fields) = rows.transactions.first_key_value()?;
        let Write::Set(Value::String(_)) = fields.get("memo")? else { return None };
        if fields.len() != 1 || writers.contains_key(&decisions::lifetime(id)) {
            return None;
        }
        let expected = Self {
            version: CURRENT,
            action_id: self.action_id.clone(),
            first: Operation::Records(Box::new(RowWrites {
                lifetimes: Some(Writers::new()),
                transactions: BTreeMap::from([(id.clone(), fields.clone())]),
                ..Default::default()
            })),
            ..Default::default()
        };
        (self == &expected).then_some(id)
    }

    #[cfg(feature = "test-support")]
    pub(in crate::ordered_edits) fn posting_target(&self) -> Option<&str> {
        self.first.rows()?.transactions.first_key_value()
            .map(|(id, _)| id.as_str())
    }

    // Recreate exactly the decision made by the one-command posting
    // editor. An extra guard, a reversal or a second step changes equality.
    #[cfg(feature = "test-support")]
    pub(in crate::ordered_edits) fn matches_posting(
        &self,
        field: crate::store::PostingField,
        before: &Transaction,
        after: &Transaction,
        owners: &Writers,
    ) -> bool {
        if self.version != CURRENT
            || self.action_id.is_empty()
            || owners.contains_key(&decisions::lifetime(&before.id))
        {
            return false;
        }
        let template = Self {
            version: CURRENT,
            action_id: self.action_id.clone(),
            ..Default::default()
        };
        let Ok(mut exact) = template.populate_posting(field, before, after) else {
            return false;
        };
        exact.bind_lifetimes(owners);
        *self == exact
    }

    pub(crate) fn is_unproven(&self) -> bool {
        self.unproven_predecessor
    }
    pub(crate) fn empty(&self) -> bool {
        self.operations().all(Operation::empty)
    }

    pub(crate) fn compose(mut parts: Vec<Self>) -> Option<Self> {
        for part in &mut parts {
            part.then.retain(|op| !op.empty());
            if part.first.empty() && !part.then.is_empty() {
                part.first = part.then.remove(0);
            }
        }
        parts.retain(|p| !p.empty());
        let mut parts = parts.into_iter();
        let mut save = parts.next()?;
        for part in parts {
            save.version = save.version.max(part.version);
            save.then.push(part.first);
            save.then.extend(part.then);
        }
        // A delete followed by intentional re-entry in this same save sees
        // the first operation's identity even during local verification.
        if !save.then.is_empty() && save.creates_rows() {
            save.remember_deletes(&Writers::default());
        }
        Some(save)
    }

    pub(super) fn edits_transactions(&self) -> bool {
        self.operations().filter_map(Operation::rows).any(|op| {
            !op.transactions.is_empty()
                || !op.legs.is_empty()
                || !op.create.is_empty()
                || op.patch.transactions.is_some()
        })
    }

    pub(crate) fn set_schema(&mut self, schema: Option<u32>) {
        self.first.set_schema(schema);
    }
}

impl RowWrites {
    fn kind(&self) -> &'static str {
        if self.bank.is_some() {
            return "bankLink";
        }
        if !self.advances.is_empty() {
            return "advanceSchedule";
        }
        if !self.funding.is_empty() {
            return "funding";
        }
        if !self.create.is_empty() {
            return "createTransaction";
        }
        if self
            .patch
            .transactions
            .as_ref()
            .is_some_and(|rows| !rows.delete.is_empty())
        {
            return "deleteTransaction";
        }
        if !self.transactions.is_empty() || !self.legs.is_empty() {
            return "editTransaction";
        }
        "records"
    }

    fn empty(&self) -> bool {
        self.bank.is_none()
            && self.create.is_empty()
            && self.funding.is_empty()
            && self.patch.is_empty()
            && self.accounts.is_empty()
            && self.categories.is_empty()
            && self.extras.is_empty()
            && self.transactions.is_empty()
    }
    pub(super) fn dependencies(mut self, before: &Budget, next: &Patch) -> Result<Self> {
        self.installments = rules::installments(before, next);
        // A purchase or a schedule independently created under a retired category
        // keeps the category definition. Never replay its prior funding.
        let templates = schedules::templates(&self.extras, next)?;
        let postings = || next.transactions.iter().flat_map(|change| &change.upsert);
        let needed: BTreeSet<_> = postings()
            .filter(|t| {
                self.transactions
                    .get(&t.id)
                    .is_none_or(|fields| fields.contains_key("splits"))
            })
            .chain(&templates)
            .flat_map(|t| &t.splits)
            .filter_map(|s| s.category_id.as_deref())
            .collect();
        let used: BTreeSet<_> = postings()
            .filter(|t| {
                self.transactions.get(&t.id).is_none_or(|fields| {
                    fields.keys().any(|k| {
                        matches!(k.as_str(), "accountId" | "transferAccountId" | "splits")
                    })
                })
            })
            .chain(&templates)
            .flat_map(accounts_used)
            .collect();
        self.required_accounts = before
            .accounts
            .iter()
            .filter(|row| used.contains(row.id.as_str()))
            .cloned()
            .collect();
        self.required_categories = before
            .categories
            .iter()
            .filter(|c| {
                needed.contains(c.id.as_str())
                    || c.payment_account().is_some_and(|id| used.contains(id))
            })
            .cloned()
            .collect();
        if let Some(change) = &next.transactions {
            for t in &change.upsert {
                for id in t.splits.iter().filter_map(crate::reimburse::link) {
                    if !before
                        .transactions
                        .iter()
                        .filter(|old| old.id == t.id)
                        .flat_map(|old| &old.splits)
                        .any(|s| crate::reimburse::link(s) == Some(id))
                    {
                        if let Some(expense) = before.transactions.iter().find(|old| old.id == id) {
                            self.required_expenses.push(expense.clone());
                        }
                    }
                }
            }
            if !change.delete.is_empty() {
                let linked = linked_expenses(before.transactions.iter());
                self.unlinked_deletes.extend(
                    change.delete.iter().filter(|id| !linked.contains(id.as_str())).cloned(),
                );
            }
        }
        Ok(self)
    }
}

// Apply only the named fields. Concurrent insertions are never removed by
// an order hint and a write to a deleted record cannot resurrect it.
// Narrow the operation in place to the fields that actually passed their
// guards. Never infer acceptance from a value comparison after the write.
fn update(row: &mut Object, fields: &mut Fields, version: u8) -> Result<()> {
    let mut skipped = Vec::new();
    for (key, write) in fields.iter_mut() {
        match write {
            Write::Set(v) => {
                row.insert(key.clone(), v.clone());
            }
            Write::Remove => {
                row.remove(key);
            }
            Write::Object(child) => {
                let missing = !row.contains_key(key);
                if let Some(object) = row
                    .entry(key.clone())
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                {
                    let requested = !child.is_empty();
                    update(object, child, version)?;
                    if requested && child.is_empty() {
                        if missing && version >= DECISIONS {
                            row.remove(key);
                        }
                        skipped.push(key.clone());
                    }
                } else {
                    skipped.push(key.clone());
                }
            }
            Write::Rows {
                edits,
                order,
                remove_empty,
            } => {
                let missing = !row.contains_key(key);
                let Some(list) = row
                    .entry(key.clone())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                else {
                    skipped.push(key.clone());
                    continue;
                };
                let (prior, mut items) = rows(key, list).ok_or("Expected durable row IDs")?;
                edits.retain(|key, op| items.contains_key(key) || !matches!(op, Write::Object(_)));
                update(&mut items, edits, version)?;
                if edits.is_empty() && order.is_none() && !*remove_empty {
                    // A stale child edit must not materialize its missing list.
                    if missing && version >= DECISIONS {
                        row.remove(key);
                    }
                    skipped.push(key.clone());
                    continue;
                }
                let mut result = Vec::with_capacity(items.len());
                for id in order.iter().flatten().chain(&prior) {
                    if let Some(v) = items.remove(id) {
                        result.push(v)
                    }
                }
                result.extend(items.into_values());
                if matches!(key.as_str(), "targetChanges" | "expectedIncomeChanges") {
                    result.sort_by(|a, b| a["from"].as_str().cmp(&b["from"].as_str()));
                }
                if key == "smsImportedMessageIds" {
                    result.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
                }
                if result.is_empty() && *remove_empty {
                    row.remove(key);
                } else {
                    *list = result;
                }
            }
        }
    }
    for key in skipped {
        fields.remove(&key);
    }
    Ok(())
}

fn change_records<T: Keyed + Serialize + serde::de::DeserializeOwned>(
    rows: &mut [T],
    fields: &mut Records,
    version: u8,
) -> Result<()> {
    if fields.is_empty() {
        return Ok(());
    }
    let mut pending = std::mem::take(fields);
    for row in rows {
        if let Some(mut edits) = pending.remove(row.key()) {
            let mut original = serde_json::to_value(&*row).map_err(error)?;
            update(
                original.as_object_mut().ok_or("Expected record")?,
                &mut edits,
                version,
            )?;
            if !edits.is_empty() {
                fields.insert(row.key().to_owned(), edits);
            }
            *row = serde_json::from_value(original).map_err(error)?;
        }
    }
    Ok(())
}

fn write_posting(
    t: &mut Transaction,
    mut fields: Fields,
    guards: Legs,
    version: u8,
) -> Result<Option<(BTreeSet<String>, Fields, Vec<facts::EvidenceEdit>)>> {
    if fields.contains_key("splits") {
        named(t);
    }
    let mut row = object(t)?;
    let legacy = (!guards.imports.is_empty()
        || (!row.contains_key(facts::KEY) && row.contains_key("bankImportIds")))
    .then(|| row.clone());
    let proof = facts::take(&mut row)?;
    let mut manual = BTreeSet::new();
    for (key, (account, g)) in guards.status {
        let (owner, status, generation) = location(&key);
        let Some(data) = target(&mut row, &key) else {
            continue;
        };
        if data.get(owner).and_then(Value::as_str) != Some(&account)
            || data.get(generation) != g.as_ref()
        {
            if let Some(w) = field_set(&mut fields, &key) {
                w.remove(status);
            }
        } else {
            manual.insert(match key.as_str() {
                SRC => facts::Leg::Source(account),
                DST => facts::Leg::Destination(account),
                _ => facts::Leg::Split(account, Some(key)),
            });
        }
    }
    // A move initializes its new leg once. Repeating that move must not
    // initialize an already-cleared destination again.
    let prior = routes(&row);
    for (key, account) in &prior {
        let (owner, status, generation) = location(key);
        let Some(changes) = field_set(&mut fields, key) else {
            continue;
        };
        if let Some(Write::Set(next)) = changes.get(owner) {
            if next == account {
                changes.remove(status);
                changes.remove(generation);
            } else if !next.is_null() {
                if let Some(data) = target(&mut row, key) {
                    data.insert(status.into(), json!("uncleared"));
                }
            }
        }
    }
    if guards.release_invalid_lock && row["status"] == "reconciled" {
        row.insert("status".into(), json!("cleared"));
    }
    if let Some((date, amount)) = &guards.reconciliation {
        if (date != &t.date && !fields.contains_key("date"))
            || (*amount != t.amount
                && !fields.contains_key("splits")
                && !fields.contains_key("amount"))
        {
            fields.remove("status");
        }
    }
    update(&mut row, &mut fields, version)?;
    let combined = routes(&row);
    if let Some(source) = combined.get(SRC) {
        for (key, dest) in &combined {
            if key == SRC || dest != source {
                continue;
            }
            // A route precondition failed. The stale companion is not a
            // write. Historical pages retain their original replay semantics.
            if version >= DECISIONS {
                return Ok(None);
            }
            let companion = if guards.route.get(SRC) == Some(source) {
                key.as_str()
            } else {
                SRC
            };
            let Some(valid) = guards.route.get(companion).or_else(|| prior.get(companion)) else {
                continue;
            };
            let (owner, status, generation) = location(companion);
            if let Some(data) = target(&mut row, companion) {
                data.insert(owner.into(), json!(valid));
                data.insert(status.into(), json!("uncleared"));
                data.insert(
                    generation.into(),
                    json!(crate::financial::operation_id(&json!([
                        &t.id,
                        companion,
                        data.get(generation),
                        source,
                        valid
                    ]))),
                );
            }
        }
    }
    if let Some(lines) = row
        .get("splits")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    {
        let sum = lines
            .iter()
            .try_fold(0i64, |v, l| v.checked_add(l["amount"].as_i64()?))
            .ok_or("Invalid split amount")?;
        row.insert("amount".into(), json!(sum));
    }
    // Evidence and its ownership pass through the same generation and proof guards.
    let (mut added, accepted) = proof.apply_decisions(&mut row, &guards.evidence, &manual);
    if let Some(prior) = legacy {
        added.extend(legacy::validate(&mut row, &prior, &guards.imports, &manual));
    }
    *t = serde_json::from_value(Value::Object(row)).map_err(error)?;
    for line in &mut t.splits {
        if line
            .extra
            .get("legId")
            .and_then(Value::as_str)
            .is_some_and(|id| guards.legacy_lines.iter().any(|x| x == id))
        {
            line.extra.remove("legId");
        }
    }
    Ok(Some((added, fields, accepted)))
}

// Resolve evidence once the affected postings have their final amounts.
// A transient, already withdrawn claim cannot erase an eligible owner.
fn ownership(
    b: &mut Budget,
    claims: &[(String, String)],
    out: &mut BTreeSet<(String, &'static str)>,
) -> Result<()> {
    if claims.is_empty() {
        return Ok(());
    }
    let mut owners = BTreeMap::new();
    let mut index = BTreeMap::new();
    for t in &b.transactions {
        index.insert(t.id.clone(), legacy::claims(t)?);
    }
    for (post, claim) in claims {
        if let Some(ids) = index.get(post) {
            for (key, id) in ids {
                if id == claim {
                    owners.insert(key, post);
                }
            }
        }
    }
    // A pristine generated bank row is redundant with an explicit link.
    // Independently edited rows remain real purchases.
    for (post, ids) in &index {
        for key in ids.keys() {
            if let Some(&owner) = owners.get(key) {
                if owner != post && owner.starts_with("bank:") && !post.starts_with("bank:") {
                    owners.insert(key, post);
                }
            }
        }
    }
    let mut discard = BTreeSet::new();
    for t in &mut b.transactions {
        let Some(ids) = index.get(&t.id) else {
            continue;
        };
        for (key, claim) in ids {
            let Some(owner) = owners.get(key) else {
                continue;
            };
            if **owner == t.id {
                continue;
            }
            if facts::generated(t, key) || facts::generated(t, claim) {
                discard.insert(t.id.clone());
            } else {
                facts::defer(t, claim, &mut b.extra)?;
                if legacy::revoke(t, claim)? {
                    out.insert((t.id.clone(), "bank ownership"));
                }
            }
        }
    }
    b.transactions.retain(|t| !discard.contains(&t.id));
    Ok(())
}

pub(super) fn execute(budget: Budget, actions: Vec<Action>) -> Result<Projection> {
    tracked(budget, actions, &mut Writers::new())
}
pub(super) fn tracked(
    budget: Budget,
    actions: Vec<Action>,
    writers: &mut Writers,
) -> Result<Projection> {
    run(&budget, &actions, writers, None, false, None)
}

// Kept only on the originating device. A trace observes the same transition
// used for replay. It never decides which writes should take effect.
#[derive(Serialize)]
pub(super) struct Trace {
    source: &'static str,
    paths: BTreeSet<String>,
    before: Writers,
    after: Writers,
    blockers: BTreeSet<String>,
    pub(super) reason: Option<&'static str>,
    operations: Vec<Effect>,
    #[serde(skip)]
    pub(super) reversal: Option<Action>,
    #[serde(skip)]
    pub(super) restored: Writers,
}

/// Accepted writes are independent of changed bytes. Each operation has
/// exactly one result, used for writer history, diagnostics and recovery.
#[derive(Default, Serialize)]
struct Effect {
    ordinal: usize,
    kind: &'static str,
    written: BTreeSet<String>,
    reason: Option<&'static str>,
}

impl Action {
    /// The note for a save the account's order left out, whole or in part, from its recorded
    /// trace: `None` when nothing the person entered was lost. An Undo of something changed since
    /// loses nothing, nor does deleting or entering what another device already did. It names the
    /// first category, account or payee the lost part was about, from `budgets` or the save itself.
    pub(super) fn lost_note(&self, trace: &Value, budgets: [&Budget; 2]) -> Option<String> {
        let mut lost = trace["operations"]
            .as_array()?
            .iter()
            .filter_map(|done| Some((done["reason"].as_str()?, self.operations().nth(done["ordinal"].as_u64()? as usize)?)))
            .filter(|(why, op)| match *why {
                "later writer" | "unproven predecessor" => false,
                "target unavailable" => op.rows().is_some_and(RowWrites::edits),
                _ => true,
            })
            .map(|(_, op)| op)
            .peekable();
        lost.peek()?;
        Some(match lost.find_map(|op| op.subject(budgets)) {
            Some(name) => crate::t!("Your change to “{name}” couldn't be combined with a change from another device, so it wasn't kept. Check it, and make the change again if you still need it.", name),
            None => crate::t!("One of your changes couldn't be combined with a change from another device, so it wasn't kept. Check what you changed last in this budget."),
        })
    }
}

impl RowWrites {
    /// Whether it changes something that was there, rather than only adding or deleting.
    fn edits(&self) -> bool {
        !(self.accounts.is_empty() && self.categories.is_empty() && self.transactions.is_empty())
            || self.advances.is_empty()
                && self.extras.values().any(|write| {
                    matches!(write, Write::Rows { edits, .. } if edits.values().any(|row| matches!(row, Write::Object(_))))
                })
    }
}

impl Operation {
    /// What the person calls the first thing this operation changes, if it has a name.
    fn subject(&self, budgets: [&Budget; 2]) -> Option<String> {
        let added = self.rows().map(|rows| &rows.patch);
        self.paths().iter().find_map(|path| {
            let part = |n| path.split('/').nth(n).map(|p: &str| p.replace("~1", "/").replace("~0", "~"));
            let (kind, id) = match part(0)?.as_str() {
                "assignments" => ("categories".to_owned(), part(2)?),
                "extras" => (part(1)?, part(2)?),
                kind => (kind.to_owned(), part(1)?),
            };
            let name = match kind.as_str() {
                "accounts" => budgets.iter().flat_map(|b| &b.accounts)
                    .chain(added.iter().flat_map(|p| &p.accounts).flat_map(|r| &r.upsert))
                    .find(|a| a.id == id)?.name.as_str(),
                "categories" => budgets.iter().flat_map(|b| &b.categories)
                    .chain(added.iter().flat_map(|p| &p.categories).flat_map(|r| &r.upsert))
                    .find(|c| c.id == id)?.name.as_str(),
                "transactions" => budgets.iter().flat_map(|b| &b.transactions)
                    .chain(added.iter().flat_map(|p| &p.transactions).flat_map(|r| &r.upsert))
                    .chain(self.rows().into_iter().flat_map(|r| &r.create))
                    .find(|t| t.id == id)?.payee.as_str(),
                "schedules" => budgets.iter().filter_map(|b| b.extra.get("schedules")?.as_array()).flatten()
                    .find(|row| row["id"] == *id)?["transaction"]["payee"].as_str()?,
                _ => return None,
            };
            (!name.trim().is_empty()).then(|| name.to_owned())
        })
    }
}

impl Trace {
    pub(super) fn groups(&self) -> Vec<BTreeSet<String>> {
        self.operations
            .iter()
            .filter(|op| !op.written.is_empty())
            .map(|op| op.written.clone())
            .collect()
    }

    pub(super) fn written_count(&self) -> usize {
        self.operations
            .iter()
            .flat_map(|op| &op.written)
            .collect::<BTreeSet<_>>()
            .len()
    }
}

/// A new local save, which has to apply exactly as written or not at all.
pub(super) fn replay(
    budget: Budget,
    actions: &[Action],
    writers: &mut Writers,
    trace: Option<&mut Vec<Trace>>,
) -> Result<Projection> {
    let whole = Attempt { aside: &BTreeSet::new(), check_each: false };
    attempt(budget, actions, writers, trace, false, None, whole, &mut None)
}

/// The recorded reason for a save this parent leaves no way to apply.
const ASIDE: &str = "could not be combined";

/// Saved edits on an accepted parent. One that can't apply there, or that leaves the budget
/// invalid, is set aside as a whole, and the others apply as if it had not been made: a single
/// edit never stops the ones around it. Every device decides from the parent, its writers and
/// the edits alone, so the sender's preview and its upload agree.
pub(super) fn run(
    budget: &Budget,
    actions: &[Action],
    writers: &mut Writers,
    trace: Option<&mut Vec<Trace>>,
    keep_reversals: bool,
    resolved: Option<super::effects::Wire>,
) -> Result<Projection> {
    let view = resolved.as_ref().and_then(|wire| wire.view);
    let mut aside = BTreeSet::new();
    let mut check_each = false;
    loop {
        let mut owners = writers.clone();
        let mut log = Vec::new();
        let mut page = Vec::new();
        let mut at = None;
        #[cfg(feature = "test-support")]
        crate::test_support::sync_metrics::count("interpreter_clone_rows", budget.transactions.len());
        let result = attempt(
            budget.clone(),
            actions,
            &mut owners,
            trace.is_some().then_some(&mut log),
            keep_reversals,
            resolved.is_some().then_some(super::effects::Wire { page: &mut page, view }),
            Attempt { aside: &aside, check_each },
            &mut at,
        );
        let error = match result {
            Ok(done) => {
                *writers = owners;
                if let Some(trace) = trace {
                    trace.append(&mut log);
                }
                if let Some(wire) = resolved {
                    wire.page.append(&mut page);
                }
                return Ok(done);
            }
            Err(error) => error,
        };
        if aside.is_empty() && !check_each {
            // A parent that is already unsound is not the edits' fault. Keep them all.
            crate::domain::validate(budget)?;
        }
        match at {
            Some(save) if aside.insert(save) => {}
            // The result is invalid. Look again for the save that left it so.
            None if !check_each => check_each = true,
            _ => return Err(error),
        }
    }
}

#[derive(Clone, Copy)]
struct Attempt<'a> {
    aside: &'a BTreeSet<usize>,
    /// Validates after each save, to find the one an invalid result came from.
    check_each: bool,
}

/// `at` is the save an error belongs to. None: these edits can't be read here at all.
#[allow(clippy::too_many_arguments)]
fn attempt(
    mut budget: Budget,
    actions: &[Action],
    writers: &mut Writers,
    mut trace: Option<&mut Vec<Trace>>,
    keep_reversals: bool,
    mut resolved: Option<super::effects::Wire>,
    how: Attempt,
    at: &mut Option<usize>,
) -> Result<Projection> {
    let mut broken = None;
    let view = resolved.as_ref().and_then(|wire| wire.view);
    let targets: BTreeSet<_> = actions
        .iter()
        .filter_map(|a| a.reverse_of.as_deref())
        .collect();
    let mut inverses: HashMap<String, Action> = HashMap::new();
    let mut lineage = BTreeMap::new();
    let mut seen = HashMap::new();
    let mut displaced = BTreeSet::new();
    let mut index = HashMap::new();
    for (position, action) in actions.iter().enumerate() {
        *at = None;
        if !matches!(action.version, 1..=CURRENT)
            || action.action_id.is_empty()
            || (!action.then.is_empty()
                && (action.version < 3 || (action.version < 5 && action.requires.is_some())))
        {
            return Err("UPDATE_REQUIRED: Unknown action format".into());
        }
        if let Some(previous) = seen.insert(&action.action_id, action) {
            if previous != action {
                return Err("Edit ID reused with different content".into());
            }
            continue;
        }
        *at = Some(position);
        let rebound;
        let action =
            if let Some(reverse) = action.reverse_of.as_ref().and_then(|id| inverses.get(id)) {
                let mut next = reverse.with_id(action.action_id.clone());
                next.follow_reversals(writers, &lineage);
                rebound = next;
                &rebound
            } else {
                action
            };
        let capture = keep_reversals || targets.contains(action.action_id.as_str());
        let mut reverse = vec![];
        let mut groups = vec![];
        let mut prior = (capture || trace.is_some()).then(|| action.observed(writers));
        // Evaluate guards against the same parent, before any part of this
        // save writes. Earlier formats only had a single all-or-nothing guard.
        let eligible = action.eligibility(writers);
        let mut operations = vec![];
        for (ordinal, op) in action.operations().enumerate() {
            if (action.version < 4 && op.has_structural_command())
                || (action.version < DECISIONS
                    && op.rows().is_some_and(|r| {
                        r.lifetimes.is_some()
                            || r.bank.is_some()
                            || !r.bank_links.is_empty()
                            || !r.compensations.is_empty()
                    }))
            {
                *at = None;
                return Err("UPDATE_REQUIRED: Invalid operation version".into());
            }
            let scope = recording::Scope::for_operation(&budget, op, action.version, &mut index);
            // Multi-row operations may discover additional writes (e.g.
            // releasing a bank claim restores an earlier posting). Record
            // them during projection too, so page cuts cannot change owners.
            let mechanical = action.version >= DECISIONS
                && (!scope.is_local() || op.rows().is_some_and(|r| !r.legs.is_empty()));
            let before =
                (mechanical || capture || resolved.is_some()).then(|| scope.snapshot(&budget));
            let mut effect = Effect {
                ordinal,
                kind: op.kind(),
                ..Default::default()
            };
            effect.reason = if how.aside.contains(&position) {
                Some(ASIDE)
            } else if action.unproven_predecessor {
                Some("unproven predecessor")
            } else if eligible[ordinal] {
                apply_one(
                    &mut budget,
                    writers,
                    op.clone(),
                    action.version,
                    &mut effect.written,
                    &mut index,
                    &mut displaced,
                    &scope,
                )?
            } else {
                Some("later writer")
            };
            let local_after;
            let after = if before.is_some() && scope.is_local() {
                local_after = scope.snapshot(&budget);
                &local_after
            } else {
                &budget
            };
            if effect.reason.is_some() {
                // Rows accepted before a later one was refused are not written either.
                effect.written.clear();
            }
            // The same footprint feeds both the inverse and the wire group.
            let forward = before
                .as_ref()
                .map(|prior| Patch::capture(prior, after, None));
            if effect.reason.is_none() {
                if let Some(changes) = forward.as_ref().filter(|p| !p.is_empty()) {
                    let preceding = before.as_ref().unwrap();
                    let links = if action.version >= DECISIONS && changes.accounts.is_some() {
                        recording::changed_links(preceding, after)
                    } else {
                        BTreeSet::new()
                    };
                    effect
                        .written
                        .extend(links.iter().map(|id| owners::child("bankLinks", id)));
                    if capture {
                        let back = changes.inverse(preceding, after);
                        let mut undo = Action::author(after, back, changes, vec![])?;
                        undo.first.edit()?.bank_links = links;
                        undo.compensate(op, preceding, after)?;
                        reverse.push(undo);
                    }
                }
            }
            let materialized = if mechanical || resolved.is_some() {
                // The others in a shared budget get their own capture of the same step. What it
                // leaves out isn't in the group, its owners or its reason.
                let theirs = view.map(|view| super::effects::Group::capture(
                    before.as_ref().unwrap(), after, forward.clone().unwrap(),
                    effect.written.clone(), effect.reason, Some(view),
                )).transpose()?;
                let mut group = super::effects::Group::capture(
                    before.as_ref().unwrap(),
                    after,
                    forward.unwrap(),
                    effect.written.clone(),
                    effect.reason,
                    None,
                )?;
                if mechanical {
                    group.complete(&mut effect.written);
                }
                Some(match (theirs, view) {
                    (Some(mut theirs), Some(view)) => {
                        if mechanical { theirs.own(&effect.written, view); }
                        theirs
                    }
                    _ => group,
                })
            } else {
                None
            };
            if let Some(reason) = effect.reason {
                displaced.insert((action.action_id.clone(), reason));
            } else {
                if let Some(before) = prior.as_mut() {
                    for path in &effect.written {
                        if let Some(owner) = owners::effective(writers, path) {
                            if owner != &action.action_id {
                                before.entry(path.clone()).or_insert_with(|| owner.clone());
                            }
                        }
                    }
                }
                owners::record(writers, &action.action_id, &effect.written);
            }
            if resolved.is_some() {
                groups.push(materialized.unwrap());
            }
            operations.push(effect);
        }
        // The file is in this format from the moment the edit was saved, whatever became of it.
        if let Some(schema) = action.operations().filter_map(Operation::schema).max() {
            if schema > budget.schema_version {
                budget.schema_version = schema;
                if resolved.is_some() {
                    groups.push(super::effects::Group::raise(schema));
                }
            }
        }
        if let Some(wire) = resolved.as_mut() {
            wire.page.push(super::effects::Save {
                id: action.action_id.clone(),
                groups,
            });
        }
        let mut restored = Writers::new();
        if action.reverse_of.is_some() {
            for path in operations.iter().flat_map(|op| &op.written) {
                if let Some(prior) = owners::effective(&action.restores, path) {
                    restored.insert(path.clone(), prior.clone());
                }
            }
            lineage.insert(action.action_id.clone(), restored.clone());
        }
        let reversal = capture.then(|| {
            let mut plan = Action::reversal(&action.action_id, reverse, writers);
            plan.restores = prior.clone().unwrap_or_default();
            plan
        });
        if targets.contains(action.action_id.as_str()) {
            inverses.insert(action.action_id.clone(), reversal.clone().unwrap());
        }
        let mut reason = operations.iter().find_map(|op| op.reason);
        if reason.is_some() && operations.iter().any(|op| op.reason.is_none()) {
            reason = Some("partially applied");
        }
        if let (Some(log), Some(before)) = (trace.as_deref_mut(), prior) {
            let blockers = before
                .iter()
                .filter(|(key, id)| {
                    action
                        .requires
                        .as_ref()
                        .is_some_and(|expected| expected.get(*key) != Some(*id))
                })
                .map(|(_, id)| id.clone())
                .collect();
            log.push(Trace {
                reversal,
                restored,
                source: if action.requires.is_some() {
                    "history"
                } else {
                    "local"
                },
                paths: action.paths(),
                before,
                after: operations
                    .iter()
                    .flat_map(|op| &op.written)
                    .filter_map(|path| {
                        owners::effective(writers, path).map(|id| (path.clone(), id.clone()))
                    })
                    .collect(),
                blockers,
                operations,
                reason,
            });
        }
        if how.check_each {
            broken = match crate::domain::validate(&budget) {
                Ok(()) => None,
                Err(_) => broken.or(Some(position)),
            };
        }
    }
    // The page is a transport container. No financial decisions here.
    *at = broken;
    crate::domain::validate(&budget)?;
    Ok(Projection {
        budget,
        #[cfg(any(test, feature = "test-support"))]
        superseded_remote: !displaced.is_empty(),
        displaced,
        #[cfg(any(test, feature = "test-support"))]
        conflicts: vec![],
        notes: vec![],
        recovery: vec![],
    })
}

// Plan changes on just the touched rows. A superseded operation has made
// no writes. Unexpected errors invalidate the entire candidate prefix.
fn apply_one(
    b: &mut Budget,
    writers: &Writers,
    operation: Operation,
    version: u8,
    written: &mut BTreeSet<String>,
    index: &mut HashMap<String, usize>,
    displaced: &mut BTreeSet<(String, &'static str)>,
    scope: &recording::Scope,
) -> Result<Option<&'static str>> {
    let mut action = match operation {
        Operation::Records(rows) => *rows,
        Operation::ReplaceCategory { request, schema } => {
            let Some(mut next) = request.execute(b, version)? else {
                return Ok(Some("category replacement unavailable"));
            };
            next.assignments
                .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
            crate::format::raise_to_floor(
                &mut next,
                schema.unwrap_or(b.schema_version).max(b.schema_version),
            );
            // A replacement can affect references added since it was authored.
            // Own exactly the changed references, cells and history on this base.
            written.extend(Action::record(b, &next)?.paths());
            *b = next;
            index.clear();
            return Ok(None);
        }
    };
    if !action.same_lifetimes(writers) {
        return Ok(Some("posting replaced"));
    }
    if let Some(link) = action.bank.take() {
        return link.execute(b, written);
    }
    if version >= DECISIONS && !action.valid_settings(b) {
        return Ok(Some("number format changed"));
    }
    action.resolve_structural(b, writers)?;
    if version >= DECISIONS && !action.after_delete.is_empty() {
        for t in action.patch.transactions.iter().flat_map(|r| &r.upsert) {
            if action
                .after_delete
                .contains_key(&owners::child("transactions", &t.id))
            {
                written.insert(decisions::lifetime(&t.id));
            }
        }
    }
    let mut claims = Vec::new();
    let mut staged = BTreeMap::new();
    // v1/v2 inferred ownership from the original request. Current writes
    // start empty and accumulate only accepted fields and side effects.
    let mut effects = if version < 3 {
        action.clone()
    } else {
        RowWrites::default()
    };
    if !action.transactions.is_empty() && index.is_empty() {
        index.extend(
            b.transactions
                .iter()
                .enumerate()
                .map(|(n, t)| (t.id.clone(), n)),
        );
    }
    for (id, fields) in std::mem::take(&mut action.transactions) {
        let Some(&n) = index.get(&id) else {
            effects.transactions.remove(&id);
            effects.legs.remove(&id);
            continue;
        };
        let prior = &b.transactions[n];
        let mut next = prior.clone();
        let guards = action.legs.remove(&id).unwrap_or_default();
        let Some((added, accepted, evidence)) = write_posting(&mut next, fields, guards, version)?
        else {
            return Ok(Some("posting route changed"));
        };
        for key in added {
            claims.push((id.clone(), key));
        }
        // A valid endpoint change and a valid conversion can compose into
        // an invalid route. Keep the preceding posting intact in that case.
        if version >= 4 && next.splits.is_empty() {
            if let Some(to) = &next.transfer_account_id {
                let on_budget = |id: &str| {
                    b.accounts
                        .iter()
                        .chain(action.required_accounts.iter())
                        .find(|account| account.id == id)
                        .map(|account| account.on_budget())
                };
                if matches!((on_budget(&next.account_id), on_budget(to)), (Some(x), Some(y)) if x != y)
                {
                    return Ok(Some("posting route changed"));
                }
            }
        }
        if version >= 4
            && next.transfer_account_id.is_some()
            && next
                .splits
                .iter()
                .any(|s| crate::ledger::transfer(s).is_some())
        {
            return Ok(Some("posting form changed"));
        }
        if next.transfer_account_id.is_none() && next.splits.is_empty() && !prior.splits.is_empty()
        {
            return Ok(Some("last required split"));
        }
        if next.splits.len() > 100 && prior.splits.len() <= 100 {
            return Ok(Some("split capacity"));
        }
        if version >= 3 {
            // Keep explicit writes that passed the guards, even if another
            // device already set that value. Also own derived changes.
            effects.transactions.insert(id.clone(), accepted);
            if !evidence.is_empty() {
                effects.legs.entry(id.clone()).or_default().evidence = evidence;
            }
            if *prior != next {
                let (fields, legs) = posting(prior, &next)?;
                let mut derived = RowWrites::default();
                derived.transactions.insert(id.clone(), fields);
                derived.legs.insert(id.clone(), legs);
                written.extend(derived.paths());
            }
        } else if *prior != next {
            let (writes, legs) = posting(prior, &next)?;
            effects.transactions.insert(id.clone(), writes);
            effects.legs.insert(id.clone(), legs);
        } else if effects.legs.get(&id).is_some_and(|l| {
            !l.status.is_empty() || l.reconciliation.is_some() || !l.evidence.is_empty()
        }) {
            effects.transactions.remove(&id);
            effects.legs.remove(&id);
        }
        staged.insert(id, next);
    }
    let exists = |id: &str| {
        b.categories.iter().any(|c| c.id == id)
            || action
                .patch
                .categories
                .iter()
                .flat_map(|c| &c.upsert)
                .any(|c| c.id == id)
    };
    if action
        .patch
        .assignments
        .iter()
        .flat_map(|c| &c.upsert)
        .any(|a| !exists(&a.category_id))
    {
        return Ok(Some("retired category"));
    }
    let deletes = |rows: Option<&Vec<String>>| rows.is_some_and(|ids| !ids.is_empty());
    let scheduled = if deletes(action.patch.accounts.as_ref().map(|c| &c.delete))
        || deletes(action.patch.categories.as_ref().map(|c| &c.delete))
    {
        schedules::others(b, &action.extras)?
    } else {
        vec![]
    };
    // Evaluate deletions against the proposed membership of the entire
    // save, including removals later in the same command.
    let removed = |id: &String| {
        action
            .patch
            .transactions
            .as_ref()
            .is_some_and(|rows| rows.delete.contains(id))
    };
    if let Some(accounts) = action
        .patch
        .accounts
        .as_ref()
        .filter(|c| !c.delete.is_empty())
    {
        let used = b
            .transactions
            .iter()
            .filter(|t| !removed(&t.id))
            .map(|t| staged.get(&t.id).unwrap_or(t))
            .chain(action.patch.transactions.iter().flat_map(|r| &r.upsert))
            .flat_map(accounts_used)
            .chain(scheduled.iter().flat_map(|s| accounts_used(&s.transaction)));
        let retiring: BTreeSet<_> = accounts.delete.iter().map(String::as_str).collect();
        if used.into_iter().any(|id| retiring.contains(id)) {
            return Ok(Some("account still referenced"));
        }
    }
    let in_use = |id: &String| {
        b.transactions
            .iter()
            .filter(|t| !removed(&t.id))
            .map(|t| staged.get(&t.id).unwrap_or(t))
            .chain(action.patch.transactions.iter().flat_map(|r| &r.upsert))
            .flat_map(|t| &t.splits)
            .chain(scheduled.iter().flat_map(|s| &s.transaction.splits))
            .any(|l| l.category_id.as_ref() == Some(id))
            || b.assignments.iter().any(|row| {
                &row.category_id == id
                    && !action
                        .patch
                        .assignments
                        .iter()
                        .flat_map(|r| &r.delete)
                        .any(|k| &k.category_id == id && k.month == row.month)
            })
    };
    if action
        .patch
        .categories
        .iter()
        .flat_map(|c| &c.delete)
        .any(in_use)
    {
        return Ok(Some("category still referenced"));
    }
    // Funding commands are explicit, including sums that happen to be equal.
    // Stage the command after applying structural inserts where necessary.
    if action
        .funding
        .iter()
        .flat_map(|f| f.targets())
        .any(|(_, id)| !exists(id))
    {
        return Ok(Some("retired funding target"));
    }
    let templates = schedules::apply(b, &mut action.extras, version)?;
    let own_schedules = action.extras.remove("schedules");
    // Only supply definitions still required by an actual resulting posting.
    // A stale edit to a removed transaction must never recreate its account.
    let posting_rows = || {
        staged
            .values()
            .chain(action.patch.transactions.iter().flat_map(|r| &r.upsert))
            .chain(&templates)
    };
    for account in std::mem::take(&mut action.required_accounts) {
        if !b.accounts.iter().any(|c| c.id == account.id)
            && posting_rows()
                .flat_map(accounts_used)
                .any(|id| id == account.id)
        {
            effects
                .patch
                .accounts
                .get_or_insert_with(|| Collection {
                    upsert: vec![],
                    delete: vec![],
                    order: None,
                })
                .upsert
                .push(account.clone());
            b.accounts.push(account);
        }
    }
    for category in std::mem::take(&mut action.required_categories) {
        let payment_needed = category.payment_account().is_some_and(|id| {
            posting_rows()
                .flat_map(accounts_used)
                .any(|account| account == id)
                && !b.categories.iter().any(|c| c.payment_account() == Some(id))
                && !action
                    .patch
                    .categories
                    .iter()
                    .flat_map(|r| &r.upsert)
                    .any(|c| c.payment_account() == Some(id))
        });
        if !b.categories.iter().any(|c| c.id == category.id)
            && (payment_needed
                || posting_rows()
                    .flat_map(|t| &t.splits)
                    .any(|s| s.category_id.as_ref() == Some(&category.id)))
        {
            effects
                .patch
                .categories
                .get_or_insert_with(|| Collection {
                    upsert: vec![],
                    delete: vec![],
                    order: None,
                })
                .upsert
                .push(category.clone());
            b.categories.push(category);
        }
    }
    if rules::replace_installments(b, &action.installments, displaced) {
        index.clear();
    }
    for expense in std::mem::take(&mut action.required_expenses) {
        if !b.transactions.iter().any(|t| t.id == expense.id) {
            if version >= 4 {
                written.insert(owners::child("transactions", &expense.id));
            }
            b.transactions.push(expense);
            index.clear();
        }
    }
    if let Some(change) = &mut action.patch.transactions {
        if !change.delete.is_empty() && !action.unlinked_deletes.is_empty() {
            let requested = change.delete.iter().map(String::as_str).collect::<BTreeSet<_>>();
            let linked = linked_expenses(
                b.transactions
                    .iter()
                    .filter(|t| !requested.contains(t.id.as_str()))
                    .map(|t| staged.get(&t.id).unwrap_or(t)),
            );
            change.delete.retain(|id| {
                !action.unlinked_deletes.contains(id) || !linked.contains(id.as_str())
            });
        }
        if let Some(legacy) = &mut effects.patch.transactions {
            legacy.delete.clone_from(&change.delete);
        }
        for t in &change.upsert {
            for id in legacy::claims(t)?.into_values() {
                claims.push((t.id.clone(), id));
            }
        }
    }
    rules::payment_links(b, &action.patch, displaced);
    if version == 1 {
        rules::assignments(b, &action.patch, &action.assignment_guards, displaced);
    }
    change_records(&mut b.accounts, &mut action.accounts, version)?;
    change_records(&mut b.categories, &mut action.categories, version)?;
    rules::distinct_payees(b, &mut action.extras);
    update(&mut b.extra, &mut action.extras, version)?;
    action.extras.extend(own_schedules.map(|write| ("schedules".to_owned(), write)));
    if version >= DECISIONS
        && action.extras.contains_key("flagNames")
        && b.extra
            .get("flagNames")
            .and_then(Value::as_object)
            .is_some_and(Map::is_empty)
    {
        b.extra.remove("flagNames");
    }
    if version >= 3 {
        // These collections have been narrowed in place. All transaction
        // writes were consumed above, so only structural rows remain here.
        action.legs.clear();
        written.extend(action.paths());
    }
    for (id, t) in staged {
        if let Some(&n) = index.get(&id) {
            b.transactions[n] = t;
        } else if let Some(row) = b.transactions.iter_mut().find(|r| r.id == id) {
            *row = t;
        }
    }
    let postings = action.patch.transactions.is_some() || !effects.transactions.is_empty();
    if action.patch.transactions.is_some() {
        index.clear();
    }
    let assignments = action.patch.assignments.is_some() || !action.funding.is_empty();
    let has_schema = action.patch.schema_version.is_some();
    let movements = action
        .movement
        .take()
        .into_iter()
        .chain(action.compensations)
        .map(|row| -> Result<_> {
            let month = row["month"]
                .as_str()
                .ok_or("Invalid movement month")?
                .to_owned();
            let prior = crate::workflows::assigned_in(b, &month);
            Ok((row, month, prior))
        })
        .collect::<Result<Vec<_>>>()?;
    action.patch.apply(b);
    if !crate::commands::Funding::apply_all(b, &action.funding)? {
        return Err("Missing funding target after structural writes".into());
    }
    for (mut row, month, prior) in movements {
        let changes = crate::workflows::movement_changes(b, &month, &prior);
        // Quick Assign can explicitly approve an unchanged allocation.
        // Retain that approval even when this parent needs zero cents.
        if !changes.is_empty() || row["kind"] == "quickAssign" {
            row["changes"] = Value::Array(changes);
            let id = row["operationId"]
                .as_str()
                .ok_or("Missing movement identity")?;
            let moves = b
                .extra
                .entry("moneyMoves")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or("Invalid movement history")?;
            if !moves.iter().any(|r| r["operationId"] == id) {
                written.insert(owners::child("extras/moneyMoves", id));
                // Appending elsewhere cannot block a guarded reversal.
                moves.push(row);
            }
        }
    }
    if assignments {
        b.assignments
            .sort_by(|a, b| (&a.month, &a.category_id).cmp(&(&b.month, &b.category_id)));
    }
    rules::apply_funding(
        b,
        if version >= 3 {
            &action.categories
        } else {
            &effects.categories
        },
    );
    if scope.is_local() {
        written.extend(effects.paths());
        return Ok(written.is_empty().then_some("target unavailable"));
    }
    if postings {
        let prior = b.transactions.len();
        ownership(b, &claims, displaced)?;
        if prior != b.transactions.len() {
            index.clear();
        }
        facts::resume(b)?;
    }
    let floor = b.schema_version;
    crate::format::raise_to_floor(b, floor);
    written.extend(effects.paths());
    Ok((version >= 3 && written.is_empty() && !has_schema).then_some("target unavailable"))
}
