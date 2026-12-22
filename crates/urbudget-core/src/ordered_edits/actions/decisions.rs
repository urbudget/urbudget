//! Decisions that must survive a change of parent. Never infer a selection
//! from the rows whose serialized values happened to change.
use super::*;
use crate::domain::Cleared;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Bank {
    feed: String,
    account: Option<String>,
    // A settings edit only applies while this exact account still has this feed.
    existing: bool,
    // Unlink is a decision about the observed endpoints, not a standing
    // instruction to remove this feed wherever it turns up later.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unlink_from: BTreeSet<String>,
    options: Object,
}

impl Bank {
    pub(super) fn author(before: &Budget, input: &Value) -> Result<Self> {
        let feed = input["bankId"]
            .as_str()
            .ok_or("Missing bank feed")?
            .to_owned();
        let account = if input["type"] == "unlinkBank" {
            None
        } else {
            Some(
                input["accountId"]
                    .as_str()
                    .ok_or("Missing bank account")?
                    .to_owned(),
            )
        };
        let existing = before.accounts.iter().any(|a| {
            Some(&a.id) == account.as_ref()
                && a.extra.get("simplefin").is_some_and(|v| v["id"] == feed)
        });
        let options = ["from", "name", "org", "flipSigns"]
            .into_iter()
            .filter_map(|k| {
                input
                    .get(k)
                    .filter(|v| !v.is_null())
                    .map(|v| (k.to_owned(), v.clone()))
            })
            .collect();
        let unlink_from = if account.is_none() {
            Self::linked_accounts(before, &feed)
        } else {
            BTreeSet::new()
        };
        Ok(Self {
            unlink_from,
            feed,
            account,
            existing,
            options,
        })
    }

    fn linked_accounts(b: &Budget, feed: &str) -> BTreeSet<String> {
        b.accounts
            .iter()
            .filter(|a| Self::feed(a) == Some(feed))
            .map(|a| a.id.clone())
            .collect()
    }

    pub(super) fn feed(a: &crate::domain::Account) -> Option<&str> {
        a.extra.get("simplefin")?.get("id")?.as_str()
    }

    pub(super) fn execute(
        self,
        b: &mut Budget,
        written: &mut BTreeSet<String>,
    ) -> Result<Option<&'static str>> {
        if self.account.is_none() && self.unlink_from != Self::linked_accounts(b, &self.feed) {
            return Ok(Some("bank link changed"));
        }
        let linked = |a: &crate::domain::Account| Self::feed(a) == Some(self.feed.as_str());
        let path = |id: &str| owners::child(&owners::child("accounts", id), "simplefin");
        if let Some(id) = &self.account {
            let Some(target) = b.accounts.iter().find(|a| a.id == *id && !a.archived) else {
                return Ok(Some("bank account unavailable"));
            };
            if self.existing && !linked(target) {
                return Ok(Some("bank link changed"));
            }
            if linked(target) {
                for name in self.options.keys() {
                    written.insert(owners::child(&path(id), name));
                }
            } else {
                written.insert(path(id));
            }
        }
        for a in b
            .accounts
            .iter()
            .filter(|a| linked(a) && Some(&a.id) != self.account.as_ref())
        {
            written.insert(path(&a.id));
        }
        if let Some(id) = self.account {
            let mut input = self.options;
            input.insert("bankId".into(), json!(self.feed));
            input.insert("accountId".into(), json!(id));
            crate::budget_settings::set_bank_link(b, &Value::Object(input))?;
        } else {
            if written.is_empty() {
                return Ok(Some("bank link changed"));
            }
            crate::budget_settings::unlink_bank(b, &self.feed);
        }
        Ok(None)
    }
}

pub(super) fn setting(key: &str, fields: Fields) -> Operation {
    Operation::Records(Box::new(RowWrites {
        extras: Fields::from([(key.into(), Write::Object(fields))]),
        ..Default::default()
    }))
}

// Two clients can independently import the same occurrence. Their first
// creation shares a lifetime. Only deliberate re-entry after a tombstone
// introduces a new one. The marker is covered by normal row ownership.
pub(super) fn lifetime(id: &str) -> String {
    format!("{}/~generation", owners::child("transactions", id))
}

impl RowWrites {
    pub(super) fn valid_settings(&self, b: &Budget) -> bool {
        let Some(Write::Object(fields)) = self.extras.get("numberFormat") else {
            return true;
        };
        if !fields.contains_key("decimal") && !fields.contains_key("group") {
            return true;
        }
        let mut staged = Budget::default();
        if let Some(old) = b.extra.get("numberFormat") {
            staged.extra.insert("numberFormat".into(), old.clone());
        }
        let mut changes = Object::new();
        for (k, op) in fields {
            if let Write::Set(value) = op {
                changes.insert(k.clone(), value.clone());
            }
        }
        crate::budget_settings::set_number_format(&mut staged, &Value::Object(changes)).is_ok()
    }
    fn reentries(&self) -> impl Iterator<Item = &Transaction> {
        self.create.iter().filter(|t| {
            self.after_delete
                .contains_key(&owners::child("transactions", &t.id))
        })
    }

    fn targets(&self) -> impl Iterator<Item = &String> {
        self.transactions
            .keys()
            .chain(self.patch.transactions.iter().flat_map(|r| &r.delete))
    }
    pub(super) fn same_lifetimes(&self, owners: &Writers) -> bool {
        self.lifetimes.as_ref().is_none_or(|seen| {
            self.targets()
                .all(|id| seen.get(id) == owners.get(&lifetime(id)))
        })
    }

    // The domain workflow has already checked the selected account and
    // protected reconciled legs. Preserve equal writes to any eligible leg.
    fn status_decision(&mut self, t: &Transaction, account: &str, value: Cleared) -> Result<()> {
        let mut row = t.clone();
        named(&mut row);
        let mut data = object(&row)?;
        for (leg, owner) in routes(&data) {
            if !(owner == account || (leg == SRC && account == "all")) {
                continue;
            }
            let (_, field, generation) = location(&leg);
            let current = target(&mut data, &leg).ok_or("Missing selected leg")?;
            if current.get(field).is_some_and(|v| v == "reconciled") {
                continue;
            }
            let fields = self.transactions.entry(t.id.clone()).or_default();
            let guards = self.legs.entry(t.id.clone()).or_default();
            if leg != SRC && leg != DST {
                let Write::Rows { edits, .. } =
                    fields
                        .entry("splits".into())
                        .or_insert_with(|| Write::Rows {
                            edits: Fields::new(),
                            order: None,
                            remove_empty: false,
                        })
                else {
                    continue;
                };
                edits
                    .entry(leg.clone())
                    .or_insert_with(|| Write::Object(Fields::new()));
                for (line, original) in row.splits.iter().zip(&t.splits) {
                    if crate::sync_changes::split_key(&json!(original)).is_none() {
                        if let Some(id) = crate::sync_changes::split_key(&json!(line)) {
                            guards.legacy_lines.push(id.into());
                        }
                    }
                }
            }
            if let Some(set) = field_set(fields, &leg) {
                set.entry(field.into())
                    .or_insert_with(|| Write::Set(json!(value)));
                guards
                    .status
                    .insert(leg, (owner, current.get(generation).cloned()));
            }
        }
        Ok(())
    }
}

impl Action {
    pub(in crate::ordered_edits) fn existing_ids(&self) -> BTreeSet<&str> {
        self.operations()
            .filter_map(Operation::rows)
            .flat_map(RowWrites::targets)
            .map(String::as_str)
            .collect()
    }
    pub(in crate::ordered_edits) fn insertions(&self) -> Vec<String> {
        self.operations()
            .filter_map(Operation::rows)
            .flat_map(RowWrites::reentries)
            .map(|t| t.id.clone())
            .collect()
    }
    pub(in crate::ordered_edits) fn bind_lifetimes(&mut self, writers: &Writers) {
        if self.version < DECISIONS {
            return;
        }
        let mut added = BTreeSet::new();
        for op in std::iter::once(&mut self.first).chain(&mut self.then) {
            let Operation::Records(row) = op else {
                continue;
            };
            if row.targets().next().is_some() {
                row.lifetimes = Some(
                    row.targets()
                        .filter_map(|id| {
                            let creator = if added.contains(id) {
                                &self.action_id
                            } else {
                                writers.get(&lifetime(id))?
                            };
                            Some((id.clone(), creator.clone()))
                        })
                        .collect(),
                );
            }
            added.extend(row.reentries().map(|t| t.id.clone()));
        }
    }

    pub(super) fn declare_statuses(
        &mut self,
        before: &Budget,
        account: &str,
        ids: Vec<String>,
        value: Cleared,
    ) -> Result<()> {
        let selected: BTreeSet<_> = ids.into_iter().collect();
        let pending = self.first.edit()?;
        for t in before
            .transactions
            .iter()
            .filter(|t| selected.contains(&t.id))
        {
            pending.status_decision(t, account, value)?;
            if let Some(fields) = pending.transactions.remove(&t.id) {
                let mut row = RowWrites::default();
                row.transactions.insert(t.id.clone(), fields);
                if let Some(guard) = pending.legs.remove(&t.id) {
                    row.legs.insert(t.id.clone(), guard);
                }
                self.then.push(Operation::Records(Box::new(row)));
            }
        }
        Ok(())
    }
}
