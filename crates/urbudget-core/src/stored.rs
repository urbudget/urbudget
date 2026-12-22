//! Schedules and loans as `Budget.extra` keeps them, for writing: a record read typed, its typed
//! fields changed, and written back with everything else as it was. A field this version doesn't
//! know (one a newer app wrote) stays in `extra`; a field left out stays left out and a null stays
//! null ([`Kept`]), so an unchanged record saves byte for byte as it was read, and a change
//! touches only the fields it sets.
//!
//! The readers stay where they were: [`crate::schedules::read`] and
//! [`crate::loan_records::read_loans`]. Their shapes fill in defaults (`paused: false`, a null
//! transfer, `rateHistory: []`) and a loan reader leaves out a plan it can't use, so writing one of
//! them back as it is would change records nobody touched; schedules changed in the reader's
//! shape are written with [`save_read`].
use crate::domain::{Budget, Cleared, Split, Transaction};
use crate::schedules::Schedule;
use crate::t;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// A field as stored: left out, null, or a value. Written back the way it was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Kept<T> {
    #[default]
    Absent,
    Null,
    Set(T),
}

impl<T> Kept<T> {
    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }
    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Set(v) => Some(v),
            _ => None,
        }
    }
}

impl<T> From<Option<T>> for Kept<T> {
    /// `None` is written as null.
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Self::Set)
    }
}

impl<T: Serialize> Serialize for Kept<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.get().serialize(s)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Kept<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Option::<T>::deserialize(d).map(Self::from)
    }
}

// ---------- Schedules ----------

/// `schedules[]`: the fields of [`crate::schedules::Schedule`], none filled in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSchedule {
    #[serde(flatten)]
    pub extra: Map<String, Value>,
    pub id: String,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub next_date: Kept<String>,
    pub anchor_date: String,
    pub frequency: String,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub paused: Kept<bool>,
    pub transaction: StoredTemplate,
}

/// A schedule's `transaction`: the fields of [`crate::domain::Transaction`], none filled in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredTemplate {
    #[serde(flatten)]
    pub extra: Map<String, Value>,
    pub id: String,
    pub date: String,
    pub account_id: String,
    pub payee: String,
    pub memo: String,
    pub amount: i64,
    pub status: Cleared,
    pub splits: Vec<StoredLine>,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub transfer_account_id: Kept<String>,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub transfer_status: Kept<Cleared>,
}

/// One line of a template: the fields of [`crate::domain::Split`], none filled in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredLine {
    #[serde(flatten)]
    pub extra: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub category_id: Kept<String>,
    pub amount: i64,
}

impl StoredLine {
    pub fn category(&self) -> Option<&str> {
        self.category_id.get().map(String::as_str)
    }
    /// The category as a template keeps it: null with `unassigned: true` for Ready to Assign,
    /// `unassigned: false` otherwise.
    pub fn set_category(&mut self, category: Option<&str>) {
        self.category_id = category.map(str::to_owned).into();
        self.extra.insert("unassigned".into(), json!(category.is_none()));
    }
    /// The line's subcategory, when it's a string.
    pub fn child(&self) -> Option<&str> {
        self.extra.get(crate::subcategories::REFERENCE).and_then(Value::as_str)
    }
    pub fn set_child(&mut self, child: Option<&str>) {
        match child {
            Some(child) => self.extra.insert(crate::subcategories::REFERENCE.into(), json!(child)),
            None => self.extra.remove(crate::subcategories::REFERENCE),
        };
    }
    /// As [`crate::subcategories::restate`]: before the category changes, a child of another
    /// parent comes off.
    pub fn restate(&mut self, category: Option<&str>) {
        if self.category() != category {
            self.set_child(None);
        }
    }
}

/// `schedules` for a change, each record typed; `None` when the budget keeps none. A record that
/// doesn't read refuses the change, as the budget's own check (`schedules::validate_schedules`)
/// would refuse saving it.
pub fn schedules(b: &Budget) -> Result<Option<Vec<StoredSchedule>>, String> {
    let Some(value) = b.extra.get("schedules") else { return Ok(None) };
    crate::schedules::within_limits(value)?;
    Vec::<StoredSchedule>::deserialize(value).map(Some).map_err(|e| t!("Invalid schedules: {error}", error = e))
}

/// Puts `list` back as `schedules`.
pub fn put_schedules(b: &mut Budget, list: &[StoredSchedule]) {
    b.extra.insert("schedules".into(), json!(list));
}

/// Writes `list`, schedules read with [`crate::schedules::read`] and changed, over what's stored:
/// each record matched by id keeps the stored form of every field its change left as it was, and
/// a new one is written whole. `list` gives the order and which records stay.
pub fn save_read(b: &mut Budget, list: &[Schedule]) {
    let mut stored: HashMap<String, StoredSchedule> =
        schedules(b).ok().flatten().into_iter().flatten().map(|s| (s.id.clone(), s)).collect();
    let records: Vec<Value> = list.iter().map(|s| match stored.remove(&s.id) {
        Some(mut record) => {
            record.take(s);
            json!(record)
        }
        None => json!(s),
    }).collect();
    b.extra.insert("schedules".into(), Value::Array(records));
}

/// `new` in place of `old`, the stored form kept where they mean the same.
fn keep<T: Clone + PartialEq>(old: &mut Kept<T>, new: Option<&T>) {
    if old.get() != new {
        *old = new.cloned().into();
    }
}

impl StoredSchedule {
    fn take(&mut self, s: &Schedule) {
        self.extra = s.extra.clone();
        keep(&mut self.next_date, s.next_date.as_ref());
        self.anchor_date = s.anchor_date.clone();
        self.frequency = s.frequency.clone();
        if self.paused.get().copied().unwrap_or(false) != s.paused {
            self.paused = Kept::Set(s.paused);
        }
        self.transaction.take(&s.transaction);
    }
}

impl StoredTemplate {
    fn take(&mut self, t: &Transaction) {
        self.extra = Map::clone(&t.extra);
        self.id = t.id.clone();
        self.date = t.date.clone();
        self.account_id = t.account_id.clone();
        self.payee = t.payee.clone();
        self.memo = t.memo.clone();
        self.amount = t.amount;
        self.status = t.status;
        keep(&mut self.transfer_account_id, t.transfer_account_id.as_ref());
        keep(&mut self.transfer_status, t.transfer_status.as_ref());
        if self.splits.len() == t.splits.len() {
            self.splits.iter_mut().zip(&t.splits).for_each(|(line, split)| line.take(split));
        } else {
            self.splits = t.splits.iter().map(|split| StoredLine {
                extra: Map::clone(&split.extra),
                category_id: split.category_id.clone().into(),
                amount: split.amount,
            }).collect();
        }
    }
}

impl StoredLine {
    fn take(&mut self, split: &Split) {
        self.extra = Map::clone(&split.extra);
        keep(&mut self.category_id, split.category_id.as_ref());
        self.amount = split.amount;
    }
}

// ---------- Loans ----------

/// `loans[]`: the terms typed, and the plan and adjustments kept as written. A plan or an
/// adjustment of a newer version, or a damaged one, survives a write that doesn't replace it;
/// a saved plan is the one the person's app sent, as it sent it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredLoan {
    #[serde(flatten)]
    pub extra: Map<String, Value>,
    pub account_id: String,
    pub category_id: String,
    pub annual_rate_basis_points: i64,
    pub monthly_payment: i64,
    pub monthly_fees: i64,
    /// Kept as written: each rate is replaced only with the terms as a whole.
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub rate_history: Kept<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub payoff_plan: Kept<Value>,
    #[serde(default, skip_serializing_if = "Kept::is_absent")]
    pub period_adjustments: Kept<Vec<Value>>,
}

impl StoredLoan {
    /// A loan with no terms set yet, as a plan's first save starts it.
    pub fn new(account_id: &str) -> Self {
        Self {
            extra: Map::new(),
            account_id: account_id.to_owned(),
            category_id: String::new(),
            annual_rate_basis_points: 0,
            monthly_payment: 0,
            monthly_fees: 0,
            rate_history: Kept::Set(vec![]),
            payoff_plan: Kept::Absent,
            period_adjustments: Kept::Absent,
        }
    }

    /// `raw` with `terms` in place of whatever terms it had, damaged ones included.
    pub fn with_terms(raw: &Value, terms: &crate::loan_writes::TermsEdit) -> Option<Self> {
        let mut record = raw.as_object()?.clone();
        if let Ok(Value::Object(fields)) = serde_json::to_value(terms) {
            record.extend(fields);
        }
        serde_json::from_value(Value::Object(record)).ok()
    }

    fn read(raw: &Value) -> Option<Self> {
        Self::deserialize(raw).ok()
    }
}

/// `loans[index]` for a change; `None` when it isn't a record this version reads.
pub fn loan(b: &Budget, index: usize) -> Option<StoredLoan> {
    StoredLoan::read(b.extra.get(crate::loan_records::keys::LOANS)?.get(index)?)
}

/// Puts `loan` back at `loans[index]`; `None` when there's no entry there.
pub fn put_loan(b: &mut Budget, index: usize, loan: &StoredLoan) -> Option<()> {
    *b.extra.get_mut(crate::loan_records::keys::LOANS)?.as_array_mut()?.get_mut(index)? = json!(loan);
    Some(())
}

/// Adds `loan` at the end of `loans`, the list made when there's none; its index. `None` when
/// `loans` isn't a list.
pub fn push_loan(b: &mut Budget, loan: &StoredLoan) -> Option<usize> {
    let list = b.extra.entry(crate::loan_records::keys::LOANS).or_insert_with(|| json!([])).as_array_mut()?;
    list.push(json!(loan));
    Some(list.len() - 1)
}

/// Changes each loan this version reads; an entry it can't read (damaged) stays as it is.
pub fn each_loan(b: &mut Budget, mut change: impl FnMut(&mut StoredLoan)) {
    let entries = b.extra.get_mut(crate::loan_records::keys::LOANS).and_then(Value::as_array_mut).into_iter().flatten();
    for entry in entries {
        if let Some(mut loan) = StoredLoan::read(entry) {
            change(&mut loan);
            *entry = json!(loan);
        }
    }
}

#[cfg(test)]
mod tests;
