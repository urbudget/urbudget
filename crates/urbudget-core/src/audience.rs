//! Who a field is for, once a budget has more than one person in it.
//!
//! A budget file always holds everything its owner's devices know. What leaves it is decided here
//! and nowhere else: [`View::shared`] is what the other people in the budget receive,
//! [`personal`](View::personal) is the rest, which only this person's own devices exchange, and
//! [`join`] puts the two back together. For any budget, joining the two halves gives it back.
//!
//! The rule behind the table: what describes a shared record is shared, and what describes one
//! person's connection, device or conversation is theirs. A hash that stops the same bank row
//! from arriving twice is a fact about the record. The bank's own wording, an import's copy of a
//! record and the notes someone gave the assistant are not.
//!
//! A new field must be added to [`audience`]. `every_field_the_engine_names_has_an_audience`
//! reads the source and fails for one that isn't, and until then it is never sent to anyone else.
use crate::domain::{Budget, Extra};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    /// Everyone in the budget.
    Shared,
    /// The person's own devices.
    Personal,
    /// This device. Never uploaded, in a shared budget or a private one.
    Device,
}

/// Fields kept for audit and export, and never uploaded (`store::HEAVY_EXTRAS`).
pub const DEVICE: &[&str] = &["sourceExport"];

/// `None` for a name this build doesn't know: a newer app's field. See [`View`].
pub fn audience(name: &str) -> Option<Audience> {
    Some(match name {
        // What a record is made of.
        "id" | "name" | "kind" | "openingBalance" | "archived" | "group" | "target" | "date" | "accountId"
        | "payee" | "memo" | "amount" | "status" | "splits" | "transferAccountId" | "transferStatus"
        | "categoryId" | "month" | "nextDate" | "anchorDate" | "frequency" | "paused" | "transaction"
        // The budget.
        | "schedules" | "moneyMoves" | "payees" | "payeeRules" | "categoryGroups" | "groupOrder"
        | "categoryOrder" | "ynabMonths" | "expectedIncome" | "expectedIncomeChanges" | "targetChanges" | crate::snooze::KEY
        | "payday" | "flagNames" | "numberFormat" | "dateFormat" | "currencyFormat" | "forecastEveryday"
        | "confirmReconciledChanges" | "calculationAsOfMonth" | "calculationAsOfDate" | "freshStartHistory"
        | "loans" | "loanPeriods" | "payoffPlan" | "periodAdjustments" | "investments"
        | crate::deposits::KEY | crate::savings::KEY | "pendingBankClaims"
        // Accounts and categories.
        | "accountType" | "onBudget" | "closed" | "creditLimit" | "netWorth" | "lastReconciliation"
        | "note" | "goal" | "hidden" | "hiddenUntil" | "subcategories" | "paymentAccountId"
        | "forecastTreatment" | "loanAccountIds"
        // Transactions and their lines.
        | "flag" | "approved" | "createdAt" | "startingBalance" | "unassigned" | "subcategoryId"
        | "scheduleId" | "scheduledDate" | "legId" | "parentId" | "parentPayee" | "keepCategory"
        | "reimburses" | "reimbursementDeposit" | "investment" | "loanAllocations" | "loanCharge"
        | "loanInterest" | "loanPauseReason" | "transferSource"
        | "deleted" | "transfer_account_id"
        // Which bank rows a record already stands for, as hashes. Without them another person's
        // import of the same account would add every row again.
        | "bankImportIds" | "bankImportMatches" | "bankImportRows" | "postingFacts" | "bankManualClears"
        | "sourceLegGeneration" | "transferLegGeneration" => Audience::Shared,

        // A person's own connections and how their files are read.
        "simplefin" | "fileImport" | "smsImportedMessageIds"
        // The bank's wording, before anyone tidied it.
        | "importedPayee" | "transferImportedPayee"
        // An import's own copy of what it read, and its report.
        | "source" | "importAudit" | "importCounts" | "importedAt" | "importedFrom" | "sourceSha256"
        | "ynabPlanId" | "scheduledTransactions" | "scheduledSubtransactions" | "sample"
        // What someone told the assistant.
        | "assistantNotes" => Audience::Personal,

        // `hasImportSource` marks what a window is shown (`store::hide`); no file keeps it.
        "sourceExport" | "hasImportSource" => Audience::Device,
        _ => return None,
    })
}

/// What a field's value holds, where that isn't simply its own.
enum Inside {
    /// The value goes where the field goes.
    Whole,
    /// Another record, with fields of its own.
    Record,
    /// A list of records.
    Records,
    /// An object an import filled with its copy of a record. These of its fields are shown.
    Showing(&'static [&'static str]),
}
fn inside(name: &str) -> Inside {
    match name {
        "transaction" => Inside::Record,
        "schedules" | "splits" | "categoryGroups" | "ynabMonths" | "payees" => Inside::Records,
        // The other side of a transfer: its memo and flag are on screen and in search.
        "transferSource" => Inside::Showing(&["memo", "flag_color"]),
        _ => Inside::Whole,
    }
}
// A compound financial value (e.g. loan history) may contain library extensions.
// Keep connector material private at any depth, even within a shared field.
fn restricted(name: &str) -> bool {
    matches!(name, "raw" | "attachment" | "credentials" | "token" | "secret" | "accessToken"
        | "draft" | "simplefin" | "fileImport" | "smsImportedMessageIds" | "assistantNotes"
        | "importAudit" | "importedPayee" | "transferImportedPayee" | "sourceExport")
}
fn split_nested(value: &Value) -> Option<(Value, Value)> {
    let mut own = Map::new();
    let mut public = None;
    match value {
        Value::Object(fields) => {
            for (k, v) in fields {
                if restricted(k) {
                    public.get_or_insert_with(|| value.clone()).as_object_mut()?.remove(k);
                    if audience(k) != Some(Audience::Device) { own.insert(k.clone(), v.clone()); }
                } else if let Some((shared, hidden)) = split_nested(v) {
                    public.get_or_insert_with(|| value.clone())[k] = shared;
                    own.insert(k.clone(), hidden);
                }
            }
        }
        Value::Array(rows) => {
            for (i, row) in rows.iter().enumerate() {
                if let Some((shared, hidden)) = split_nested(row) {
                    public.get_or_insert_with(|| value.clone())[i] = shared;
                    own.insert(row_name("", i, row), hidden);
                }
            }
        }
        _ => {}
    }
    public.map(|v| (v, Value::Object(own)))
}
fn restore_nested(shared: &mut Value, own: &Value) {
    let Some(own) = own.as_object() else { return };
    match shared {
        Value::Object(fields) => {
            for (name, value) in own {
                if restricted(name) {
                    fields.insert(name.clone(), value.clone());
                } else if let Some(child) = fields.get_mut(name) {
                    restore_nested(child, value);
                }
            }
        }
        Value::Array(rows) => {
            for (i, row) in rows.iter_mut().enumerate() {
                if let Some(hidden) = own.get(&row_name("", i, row)) { restore_nested(row, hidden); }
            }
        }
        _ => {}
    }
}
fn row_name(name: &str, index: usize, row: &Value) -> String {
    let id = if name == "ynabMonths" { row["month"].as_str() } else if name == "splits" { crate::sync_changes::split_key(row) } else { row["id"].as_str() };
    id.map_or_else(|| format!("#{index}"), str::to_owned)
}
fn line_name(index: usize, extra: &Extra) -> String {
    [crate::split_identity::LEG, "id"].iter()
        .find_map(|k| extra.get(*k).and_then(Value::as_str).filter(|id| !id.is_empty()))
        .map_or_else(|| format!("#{index}"), str::to_owned)
}

/// The fields of a budget that are one person's own, by record: `t/<transaction>`,
/// `a/<account>`, `c/<category>`, `m/<month>/<category>`, `s/<schedule>` and `b/<field>`.
pub type Personal = BTreeMap<String, Value>;

/// One budget's reading of the table.
///
/// `learned` are the names this build doesn't know that arrived from the other people in the
/// budget. They are passed on with every checkpoint, so an older app never drops a newer one's
/// field. An unknown name that didn't arrive that way stays with the person whose file has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub learned: BTreeSet<String>,
}

impl View {
    pub fn shows(&self, name: &str) -> bool {
        match audience(name) {
            Some(who) => who == Audience::Shared,
            None => !restricted(name) && self.learned.contains(name),
        }
    }
    fn keeps(&self, name: &str) -> bool {
        !self.shows(name) && audience(name) != Some(Audience::Device)
    }

    /// `None` when the others may see all of it, which is most records.
    pub(crate) fn shown(&self, fields: &Map<String, Value>) -> Option<Map<String, Value>> {
        let mut out: Option<Map<String, Value>> = None;
        for (name, value) in fields {
            if !self.shows(name) {
                out.get_or_insert_with(|| fields.clone()).remove(name);
            } else if let Some(part) = self.shown_value(name, value) {
                out.get_or_insert_with(|| fields.clone()).insert(name.clone(), part);
            }
        }
        out
    }
    pub(crate) fn shown_value(&self, name: &str, value: &Value) -> Option<Value> {
        match (inside(name), value) {
            (Inside::Record, Value::Object(fields)) => self.shown(fields).map(Value::Object),
            (Inside::Records, Value::Array(rows)) => {
                let mut out: Option<Vec<Value>> = None;
                for (i, row) in rows.iter().enumerate() {
                    if let Some(part) = row.as_object().and_then(|fields| self.shown(fields)) {
                        out.get_or_insert_with(|| rows.clone())[i] = Value::Object(part);
                    }
                }
                out.map(Value::Array)
            }
            (Inside::Showing(names), Value::Object(fields)) if fields.keys().any(|k| !names.contains(&k.as_str())) =>
                Some(Value::Object(fields.iter().filter(|(k, _)| names.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone())).collect())),
            (Inside::Whole, _) => split_nested(value).map(|(shared, _)| shared),
            _ => None,
        }
    }
    fn kept(&self, fields: &Map<String, Value>) -> Map<String, Value> {
        let mut out = Map::new();
        for (name, value) in fields {
            if self.keeps(name) {
                out.insert(name.clone(), value.clone());
            } else if self.shows(name) {
                if let Some(part) = self.kept_value(name, value) {
                    out.insert(name.clone(), part);
                }
            }
        }
        out
    }
    fn kept_value(&self, name: &str, value: &Value) -> Option<Value> {
        let part = match (inside(name), value) {
            (Inside::Record, Value::Object(fields)) => self.kept(fields),
            (Inside::Records, Value::Array(rows)) => rows.iter().enumerate().filter_map(|(i, row)| {
                let own = self.kept(row.as_object()?);
                (!own.is_empty()).then(|| (row_name(name, i, row), Value::Object(own)))
            }).collect(),
            (Inside::Showing(names), Value::Object(fields)) => fields.iter()
                .filter(|(k, _)| !names.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
            (Inside::Whole, _) => return split_nested(value).map(|(_, own)| own),
            _ => return None,
        };
        (!part.is_empty()).then_some(Value::Object(part))
    }

    /// What the others in the budget receive.
    pub fn shared<'a>(&self, b: &'a Budget) -> Cow<'a, Budget> {
        #[cfg(feature = "test-support")]
        let _filter = crate::test_support::sync_metrics::span("audience_filter");
        #[cfg(feature = "test-support")]
        crate::test_support::sync_metrics::count("audience_rows", b.transactions.len());
        let mut out: Option<Budget> = None;
        macro_rules! narrow {
            ($rows:ident) => {
                for (i, row) in b.$rows.iter().enumerate() {
                    if let Some(fields) = self.shown(&row.extra) {
                        out.get_or_insert_with(|| b.clone()).$rows[i].extra = fields.into();
                    }
                }
            };
        }
        if let Some(fields) = self.shown(&b.extra) {
            out.get_or_insert_with(|| b.clone()).extra = fields;
        }
        narrow!(accounts);
        narrow!(categories);
        narrow!(assignments);
        narrow!(transactions);
        for (i, t) in b.transactions.iter().enumerate() {
            for (j, line) in t.splits.iter().enumerate() {
                if let Some(fields) = self.shown(&line.extra) {
                    out.get_or_insert_with(|| b.clone()).transactions[i].splits[j].extra = fields.into();
                }
            }
        }
        #[cfg(feature = "test-support")]
        if out.is_some() {
            crate::test_support::sync_metrics::count("filtered_clone_rows", b.transactions.len());
        }
        out.map_or(Cow::Borrowed(b), Cow::Owned)
    }

    /// What only this person's devices exchange.
    pub fn personal(&self, b: &Budget) -> Personal {
        let mut out = Personal::new();
        let mut keep = |entry: String, fields: Map<String, Value>| {
            if !fields.is_empty() {
                out.insert(entry, Value::Object(fields));
            }
        };
        for a in &b.accounts { keep(format!("a/{}", a.id), self.kept(&a.extra)); }
        for c in &b.categories { keep(format!("c/{}", c.id), self.kept(&c.extra)); }
        for m in &b.assignments { keep(format!("m/{}/{}", m.month, m.category_id), self.kept(&m.extra)); }
        for t in &b.transactions {
            let mut own = self.kept(&t.extra);
            let lines: Map<String, Value> = t.splits.iter().enumerate().filter_map(|(i, line)| {
                let own = self.kept(&line.extra);
                (!own.is_empty()).then(|| (line_name(i, &line.extra), Value::Object(own)))
            }).collect();
            if !lines.is_empty() { own.insert("splits".into(), Value::Object(lines)); }
            keep(format!("t/{}", t.id), own);
        }
        for (name, value) in self.kept(&b.extra) {
            match value {
                // One entry for each schedule, so two devices can change two of them.
                Value::Object(rows) if name == "schedules" && self.shows(&name) =>
                    out.extend(rows.into_iter().map(|(id, own)| (format!("s/{id}"), own))),
                value => { out.insert(format!("b/{name}"), value); }
            }
        }
        out
    }

    /// Personal provenance wins over names learned anywhere in a shared
    /// snapshot, including names remembered by an earlier build. Use the
    /// same scope for exclusion as for learning, across all record types.
    pub fn protect(&mut self, personal: &Personal) {
        if self.learned.is_empty() { return; }
        fn exclude(names: &mut BTreeSet<String>, value: &Value) {
            match value {
                Value::Object(fields) => for (name, child) in fields {
                    names.remove(name);
                    exclude(names, child);
                },
                Value::Array(rows) => for row in rows { exclude(names, row); },
                _ => {}
            }
        }
        for (entry, value) in personal {
            if let Some(name) = entry.strip_prefix("b/") { self.learned.remove(name); }
            exclude(&mut self.learned, value);
            if self.learned.is_empty() { break; }
        }
    }

    pub fn learn_shared(&mut self, received: &Budget, personal: &Personal) {
        self.learn(received);
        self.protect(personal);
    }

    /// Unknown names in a budget the others sent: a newer app's fields, to pass on.
    pub fn learn(&mut self, received: &Budget) {
        fn walk(view: &mut View, fields: &Map<String, Value>) {
            for (name, value) in fields {
                if audience(name).is_none() && !restricted(name) {
                    view.learned.insert(name.clone());
                    continue;
                }
                match (inside(name), value) {
                    (Inside::Record, Value::Object(fields)) => walk(view, fields),
                    (Inside::Records, Value::Array(rows)) =>
                        for fields in rows.iter().filter_map(Value::as_object) { walk(view, fields) },
                    _ => {}
                }
            }
        }
        walk(self, &received.extra);
        for a in &received.accounts { walk(self, &a.extra); }
        for c in &received.categories { walk(self, &c.extra); }
        for m in &received.assignments { walk(self, &m.extra); }
        for t in &received.transactions {
            walk(self, &t.extra);
            for line in &t.splits { walk(self, &line.extra); }
        }
    }

    /// Whether the others may know that `path` (as `ordered_edits` names it) was written.
    pub fn shows_path(&self, path: &str) -> bool {
        let parts: Vec<String> = path.split('/').map(|p| p.replace("~1", "/").replace("~0", "~")).collect();
        let below = |n: usize| parts.get(n..).unwrap_or_default();
        match parts[0].as_str() {
            "name" | "currency" => true,
            "accounts" | "categories" | "transactions" => self.shows_field(below(2)),
            "assignments" => self.shows_field(below(3)),
            "extras" => self.shows_field(below(1)),
            // A bank link is its owner's connection, whichever account it points at.
            _ => false,
        }
    }
    fn shows_field(&self, parts: &[String]) -> bool {
        let Some(name) = parts.first() else { return true };
        // An order, or evidence about the record itself.
        if name.starts_with('~') { return true; }
        if !self.shows(name) { return false; }
        match inside(name) {
            Inside::Whole => !parts[1..].iter().any(|name| restricted(name)),
            Inside::Record => self.shows_field(&parts[1..]),
            Inside::Records => self.shows_field(parts.get(2..).unwrap_or_default()),
            Inside::Showing(names) => parts.get(1).is_none_or(|k| names.contains(&k.as_str())),
        }
    }
    pub fn shared_writers(&self, writers: &crate::sync_storage::Writers) -> crate::sync_storage::Writers {
        writers.iter().filter(|(path, _)| self.shows_path(path)).map(|(k, v)| (k.clone(), v.clone())).collect()
    }
    /// The others' writers, with this person's own paths as `previous` had them.
    pub fn join_writers(&self, received: crate::sync_storage::Writers, previous: &crate::sync_storage::Writers) -> crate::sync_storage::Writers {
        let mut out = self.shared_writers(&received);
        out.extend(previous.iter().filter(|(path, _)| !self.shows_path(path)).map(|(k, v)| (k.clone(), v.clone())));
        out
    }
}

/// Puts one person's own fields back on what the others see. An entry whose record isn't there is
/// left out: it was deleted, or its creation hasn't arrived yet.
pub fn join(mut b: Budget, personal: &Personal) -> Budget {
    #[cfg(feature = "test-support")]
    let _join = crate::test_support::sync_metrics::span("audience_join");
    if personal.is_empty() { return b; }
    macro_rules! each {
        ($rows:ident, $name:expr) => {
            for row in &mut b.$rows {
                if let Some(Value::Object(own)) = personal.get(&$name(row)) {
                    let own: Map<String, Value> = own.clone();
                    restore(&mut row.extra, &own);
                }
            }
        };
    }
    each!(accounts, |a: &mut crate::domain::Account| format!("a/{}", a.id));
    each!(categories, |c: &mut crate::domain::Category| format!("c/{}", c.id));
    each!(assignments, |m: &mut crate::domain::Assignment| format!("m/{}/{}", m.month, m.category_id));
    for t in &mut b.transactions {
        let Some(Value::Object(own)) = personal.get(&format!("t/{}", t.id)) else { continue };
        for (name, value) in own {
            if name == "splits" {
                for (i, line) in t.splits.iter_mut().enumerate() {
                    if let Some(own) = value.get(line_name(i, &line.extra)).and_then(Value::as_object) {
                        restore(&mut line.extra, own);
                    }
                }
            } else {
                restore_field(&mut t.extra, name, value);
            }
        }
    }
    if let Some(Value::Array(rows)) = b.extra.get_mut("schedules") {
        for (i, row) in rows.iter_mut().enumerate() {
            let entry = format!("s/{}", row_name("schedules", i, row));
            if let (Some(Value::Object(own)), Some(row)) = (personal.get(&entry), row.as_object_mut()) {
                restore(row, own);
            }
        }
    }
    for (name, value) in personal.range("b/".to_owned()..).map_while(|(k, v)| k.strip_prefix("b/").map(|k| (k, v))) {
        restore_field(&mut b.extra, name, value);
    }
    b
}
fn restore(fields: &mut Map<String, Value>, own: &Map<String, Value>) {
    for (name, value) in own { restore_field(fields, name, value); }
}
fn restore_field(fields: &mut Map<String, Value>, name: &str, own: &Value) {
    match (inside(name), own) {
        (Inside::Whole, _) if audience(name) == Some(Audience::Shared) => {
            if let Some(there) = fields.get_mut(name) { restore_nested(there, own); }
        }
        (Inside::Whole, _) => { fields.insert(name.into(), own.clone()); }
        // The rest has a shared part. Without that, the others removed it.
        (Inside::Record | Inside::Showing(_), Value::Object(own)) => {
            if let Some(Value::Object(there)) = fields.get_mut(name) { restore(there, own); }
        }
        (Inside::Records, Value::Object(own)) => {
            if let Some(Value::Array(rows)) = fields.get_mut(name) {
                for (i, row) in rows.iter_mut().enumerate() {
                    if let Some(Value::Object(own)) = own.get(&row_name(name, i, row)) {
                        if let Some(row) = row.as_object_mut() { restore(row, own); }
                    }
                }
            }
        }
        _ => {}
    }
}

/// How many cells one budget's own fields are kept in on the server. An import touches the cells
/// its records fall in instead of sending everything again.
pub const CELLS: u64 = 32;
pub fn cell(entry: &str) -> String {
    // FNV-1a: stable across builds and platforms, which the standard hasher isn't.
    let hash = entry.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("p{}", hash % CELLS)
}

/// The own fields to keep after this device's edits took `base` to `next`. `known` is what the
/// person's devices agreed on. An entry for a record this device hasn't seen yet stays: another
/// of the person's devices sends a record's own fields before the record itself.
pub fn settle(view: &View, known: &Personal, base: &Budget, next: &Budget) -> Personal {
    #[cfg(feature = "test-support")]
    let _profile = crate::test_support::sync_metrics::span("personal_settle");
    let mut out = view.personal(next);
    let seen = |b: &Budget| -> HashSet<String> {
        known.keys().filter(|k| !out.contains_key(*k)).filter(|entry| {
            let (kind, id) = entry.split_once('/').unwrap_or_default();
            match kind {
                "a" => b.accounts.iter().any(|a| a.id == id),
                "c" => b.categories.iter().any(|c| c.id == id),
                "m" => id.split_once('/').is_some_and(|(month, category)|
                    b.assignments.iter().any(|m| m.month == month && m.category_id == category)),
                "s" => b.extra.get("schedules").and_then(Value::as_array)
                    .is_some_and(|rows| rows.iter().any(|row| row["id"] == *id)),
                "t" => false,
                _ => true,
            }
        }).cloned().collect()
    };
    let mut gone = seen(base);
    gone.extend(seen(next));
    // Transactions are the many. Look each budget through once.
    let mut absent: HashSet<&str> = known.keys().filter_map(|k| k.strip_prefix("t/"))
        .filter(|id| !out.contains_key(&format!("t/{id}"))).collect();
    for t in base.transactions.iter().chain(&next.transactions) { absent.remove(t.id.as_str()); }
    let kept: Vec<_> = known.iter().filter(|(entry, _)| !out.contains_key(*entry) && match entry.strip_prefix("t/") {
        Some(id) => absent.contains(id),
        None => !gone.contains(*entry),
    }).map(|(k, v)| (k.clone(), v.clone())).collect();
    out.extend(kept);
    out
}

#[cfg(test)]
mod tests;
