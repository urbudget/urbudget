//! The status shown in a register is a projection. Persist the evidence that
//! would otherwise disappear when an import and a manual edit both clear a leg.
use crate::{
    domain::{Cleared, Transaction},
    sync_changes::split_key as line_key,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KEY: &str = "postingFacts";
// A private snapshot for released readers carries the original clearing
// status. Keep writing evidence on any budget that already uses it.
pub(crate) fn enabled(schema: u32) -> bool {
    schema >= 4
}
type Object = Map<String, Value>;
#[derive(Clone, PartialEq, Eq, Debug, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Leg {
    Source(String),
    Destination(String),
    Split(String, Option<String>),
}
impl Leg {
    pub(crate) fn read<'a>(&self, row: &'a Object) -> Option<&'a Object> {
        match self {
            Self::Source(id) => (row.get("accountId")?.as_str()? == id).then_some(row),
            Self::Destination(id) => (row.get("transferAccountId")?.as_str()? == id).then_some(row),
            Self::Split(id, leg) => {
                let mut matches = row.get("splits")?.as_array()?.iter().filter(|line| {
                    line["transferAccountId"].as_str() == Some(id)
                        && line_key(line) == leg.as_deref()
                });
                let target = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                target.as_object()
            }
        }
    }
    pub(crate) fn status(&self) -> &'static str {
        if matches!(self, Self::Source(_)) {
            "status"
        } else {
            "transferStatus"
        }
    }
    pub(crate) fn locate<'a>(&self, row: &'a mut Object) -> Option<&'a mut Object> {
        match self {
            Self::Source(id) => (row.get("accountId")?.as_str()? == id).then_some(row),
            Self::Destination(id) => (row.get("transferAccountId")?.as_str()? == id).then_some(row),
            Self::Split(id, leg) => {
                let lines = row.get_mut("splits")?.as_array_mut()?;
                let mut matches = lines.iter_mut().filter(|line| {
                    line["transferAccountId"].as_str() == Some(id)
                        && line_key(line) == leg.as_deref()
                });
                let line = matches.next()?;
                if matches.next().is_some() {
                    return None;
                }
                line.as_object_mut()
            }
        }
    }
}

impl Leg {
    pub(crate) fn account(&self) -> &str {
        match self {
            Self::Source(a) | Self::Destination(a) | Self::Split(a, _) => a,
        }
    }
    fn signed(&self, row: &Object) -> Option<i64> {
        let amount = self.read(row)?.get("amount")?.as_i64()?;
        if matches!(self, Self::Source(_)) {
            Some(amount)
        } else {
            amount.checked_neg()
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
enum PriorApproval {
    Absent,
    Approved,
}

impl Leg {
    fn payee(&self) -> &'static str {
        if matches!(self, Self::Source(_)) {
            "importedPayee"
        } else {
            "transferImportedPayee"
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Claim {
    date: String,
    amount: i64,
    near: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fit: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    aliases: Vec<String>,
    // Undo only metadata supplied by this match. A pre-existing pending
    // approval or a payee entered elsewhere belongs to the transaction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior: Option<PriorApproval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    payee: Option<String>,
    // Only a pristine, bank-created row can be redundant with a match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    generated: Option<String>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Proof {
    date: String,
    amount: i64,
    through: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Decision {
    leg: Leg,
    // None means that only a match supports the displayed clear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    manual: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proof: Option<Proof>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    claims: BTreeMap<String, Claim>,
}
impl Decision {
    fn underlying(&self) -> Cleared {
        if self.manual.unwrap_or(!self.claims.is_empty()) {
            Cleared::Cleared
        } else {
            Cleared::Uncleared
        }
    }
    fn new(leg: Leg, status: Cleared) -> Self {
        Self {
            leg,
            manual: (status != Cleared::Uncleared).then_some(true),
            proof: None,
            claims: BTreeMap::new(),
        }
    }
}
#[derive(Default)]
pub(crate) struct Facts(BTreeMap<Leg, Decision>);
impl Facts {
    fn read(row: &Object) -> Result<Self, String> {
        let Some(v) = row.get(KEY) else {
            return Ok(Self::default());
        };
        let entries: Vec<Decision> =
            serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
        let mut map = BTreeMap::new();
        let mut ids = BTreeSet::new();
        for d in entries {
            if d.claims
                .keys()
                .any(|id| id.is_empty() || !ids.insert(id.clone()))
                || map.insert(d.leg.clone(), d).is_some()
            {
                return Err(crate::t!("Invalid bank identifiers"));
            }
        }
        Ok(Self(map))
    }
    fn write(&self, row: &mut Object) {
        if self.0.is_empty() {
            row.remove(KEY);
        } else {
            row.insert(KEY.into(), json!(self.0.values().collect::<Vec<_>>()));
        }
    }
}
pub(crate) fn validate(t: &Transaction) -> Result<(), String> {
    if t.extra.contains_key(KEY) {
        Facts::read(&t.extra)?;
    }
    Ok(())
}

/// Check materialized values at the encrypted checkpoint boundary, after
/// edits have been projected and before a reader can advance ancestry.
pub(crate) fn verify(t: &Transaction) -> Result<(), String> {
    if !t.extra.contains_key(KEY) {
        return Ok(());
    }
    let row = transaction_object(t);
    let facts = Facts::read(&row)?;
    for (leg, d) in facts.0 {
        let invalid = || crate::t!("Invalid bank identifiers");
        let line = leg.read(&row).ok_or_else(invalid)?;
        let status = line.get(leg.status()).ok_or_else(invalid)?;
        if let Some(proof) = d.proof {
            if !proved(&leg, &proof, &row) || status != "reconciled" {
                return Err(invalid());
            }
        } else if status != "reconciled" && status != &json!(d.underlying()) {
            return Err(invalid());
        }
        for (id, claim) in d.claims {
            let present = |m: &Object| {
                m.get("bankImportIds")
                    .and_then(Value::as_array)
                    .is_some_and(|ids| ids.iter().any(|v| v == &id))
            };
            if !valid(&leg, &claim, &row)
                || !present(&row)
                || (matches!(leg, Leg::Split(..)) && !present(line))
            {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn transaction_object(t: &Transaction) -> Object {
    let Value::Object(row) = json!(t) else {
        unreachable!()
    };
    row
}
fn replace(t: &mut Transaction, row: Object) -> Result<(), String> {
    *t = serde_json::from_value(Value::Object(row)).map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn matched(
    t: &mut Transaction,
    account: &str,
    split: Option<usize>,
    previous: Cleared,
    row: &crate::bank_import::Row,
    aliases: Vec<String>,
) -> Result<(), String> {
    let leg = if let Some(i) = split {
        identify(t);
        let key = line_key(&json!(t.splits[i])).map(str::to_owned);
        Leg::Split(account.to_owned(), key)
    } else if t.account_id == account {
        Leg::Source(account.into())
    } else {
        Leg::Destination(account.into())
    };
    let generated = (row.id == t.id && !t.extra.contains_key("scheduleId")).then(|| fingerprint(t));
    let mut facts = Facts::read(&t.extra)?;
    let prior = match t.extra.get("approved") {
        None => Some(PriorApproval::Absent),
        Some(Value::Bool(true)) => Some(PriorApproval::Approved),
        _ => facts
            .0
            .values()
            .flat_map(|d| d.claims.values())
            .find_map(|c| c.prior.clone()),
    };
    let payee =
        (split.is_none() && !row.payee.trim().is_empty() && !t.extra.contains_key(leg.payee()))
            .then(|| row.payee.clone());
    let d = facts
        .0
        .entry(leg.clone())
        .or_insert_with(|| Decision::new(leg, previous));
    // An intentional later bank match clears an earlier manual un-clear.
    if d.manual == Some(false) {
        d.manual = None;
    }
    d.claims.insert(
        row.id.clone(),
        Claim {
            date: row.date.clone(),
            amount: row.amount,
            near: row.near,
            fit: row.fit_key.clone(),
            aliases,
            prior,
            payee,
            generated,
        },
    );
    facts.write(&mut t.extra);
    if facts.0.values().map(|d| d.claims.len()).sum::<usize>() > 1 {
        let mut obj = transaction_object(t);
        take(&mut obj)?.project(&mut obj);
        replace(t, obj)?;
    }
    Ok(())
}

fn fingerprint(t: &Transaction) -> String {
    let mut row = transaction_object(t);
    row.remove(KEY);
    row.remove("createdAt");
    crate::financial::operation_id(&Value::Object(row))
}

pub(crate) fn generated(t: &Transaction, id: &str) -> bool {
    if !t.extra.contains_key(KEY) || !t.id.starts_with("bank:") {
        return false;
    }
    Facts::read(&t.extra).is_ok_and(|facts| {
        facts.0.len() == 1
            && facts.0.values().any(|d| {
                d.claims.len() == 1
                    && d.manual.is_none()
                    && d.proof.is_none()
                    && d.claims.get(&t.id).is_some_and(|claim| {
                        (t.id == id || claim.fit.as_deref() == Some(id))
                            && claim
                                .generated
                                .as_ref()
                                .is_some_and(|expected| *expected == fingerprint(t))
                    })
            })
    })
}

/// An explicit status action on an already matched posting must survive
/// removal of the match, including a clear with no change on screen.
pub(crate) fn manual(
    t: &mut Transaction,
    account: &str,
    status: Cleared,
    schema: u32,
) -> Result<(), String> {
    if !t.extra.contains_key(KEY) {
        crate::ordered_edits::actions::legacy::manual(t, account, status == Cleared::Cleared)?;
    }
    let explicit_default = status == Cleared::Uncleared && enabled(schema);
    if !t.extra.contains_key(KEY) && !explicit_default {
        return Ok(());
    }
    let mut facts = Facts::read(&t.extra)?;
    // The default and a deliberate un-clear look identical. Record it on
    // the first instruction so repeating the same action is a no-op.
    if explicit_default {
        let mut add = |leg: Leg| {
            facts
                .0
                .entry(leg.clone())
                .or_insert_with(|| Decision::new(leg, status));
        };
        if (account == "all" || account == t.account_id) && t.status != Cleared::Reconciled {
            add(Leg::Source(t.account_id.clone()));
        }
        if t.transfer_account_id.as_deref() == Some(account)
            && t.transfer_status != Some(Cleared::Reconciled)
        {
            add(Leg::Destination(account.into()));
        }
        if t.splits
            .iter()
            .any(|s| crate::ledger::transfer(s) == Some(account))
        {
            identify(t);
            for split in &t.splits {
                if crate::ledger::transfer(split) == Some(account)
                    && crate::ledger::status(split) != Cleared::Reconciled
                {
                    add(Leg::Split(
                        account.into(),
                        line_key(&json!(split)).map(str::to_owned),
                    ));
                }
            }
        }
    }
    for d in facts.0.values_mut() {
        if d.proof.is_none()
            && (d.leg.account() == account || account == "all" && matches!(d.leg, Leg::Source(_)))
        {
            d.manual = Some(status == Cleared::Cleared);
        }
    }
    facts.write(&mut t.extra);
    Ok(())
}

pub(crate) fn reconcile(t: &mut Transaction, account: &str, through: &str) -> Result<(), String> {
    if !((t.account_id == account && t.status == Cleared::Cleared)
        || (t.transfer_account_id.as_deref() == Some(account)
            && t.transfer_status == Some(Cleared::Cleared))
        || t.splits.iter().any(|s| {
            crate::ledger::transfer(s) == Some(account)
                && crate::ledger::status(s) == Cleared::Cleared
        }))
    {
        return Ok(());
    }
    identify(t);
    let mut facts = Facts::read(&t.extra)?;
    let mut lock = |leg: Leg, amount: i64| {
        let d = facts
            .0
            .entry(leg.clone())
            .or_insert_with(|| Decision::new(leg, Cleared::Cleared));
        d.proof = Some(Proof {
            date: t.date.clone(),
            amount,
            through: through.into(),
        });
    };
    if t.account_id == account && t.status == Cleared::Cleared {
        lock(Leg::Source(account.into()), t.amount);
    }
    if t.transfer_account_id.as_deref() == Some(account)
        && t.transfer_status == Some(Cleared::Cleared)
    {
        lock(Leg::Destination(account.into()), -t.amount);
    }
    for s in &t.splits {
        if crate::ledger::transfer(s) == Some(account)
            && crate::ledger::status(s) == Cleared::Cleared
        {
            lock(
                Leg::Split(account.into(), line_key(&json!(s)).map(str::to_owned)),
                -s.amount,
            );
        }
    }
    facts.write(&mut t.extra);
    Ok(())
}

fn remove_ids(row: &mut Object, ids: &BTreeSet<&str>) {
    if let Some(list) = row.get_mut("bankImportIds").and_then(Value::as_array_mut) {
        list.retain(|v| v.as_str().is_none_or(|id| !ids.contains(id)));
        if list.is_empty() {
            row.remove("bankImportIds");
        }
    }
}
fn add_id(row: &mut Object, id: &str) {
    let list = row.entry("bankImportIds").or_insert(json!([]));
    if let Some(list) = list.as_array_mut() {
        if !list.iter().any(|x| x == id) {
            list.push(json!(id));
        }
    }
}

/// Remove generated fields before comparing authored values. Old identifiers
/// outside the known claims (SMS, earlier imports) are kept intact.
pub(crate) fn take(row: &mut Object) -> Result<Facts, String> {
    let mut facts = Facts::read(row)?;
    row.remove(KEY);
    if facts.0.is_empty() {
        return Ok(facts);
    }
    // Remove inferred labels before the ordinary field merger runs.
    // A later explicit approval or payee edit supersedes the projection.
    let pending = row.get("approved") == Some(&Value::Bool(false));
    for (leg, d) in &mut facts.0 {
        for claim in d.claims.values_mut() {
            match (&claim.prior, pending) {
                (Some(PriorApproval::Absent), true) => {
                    row.remove("approved");
                }
                (Some(PriorApproval::Approved), true) => {
                    row.insert("approved".into(), json!(true));
                }
                (_, false) => claim.prior = None,
                _ => {}
            }
            if let Some(payee) = &claim.payee {
                if row.get(leg.payee()).and_then(Value::as_str) == Some(payee) {
                    row.remove(leg.payee());
                } else {
                    claim.payee = None;
                }
            }
        }
    }
    let ids: BTreeSet<_> = facts
        .0
        .values()
        .flat_map(|d| &d.claims)
        .flat_map(|(id, c)| {
            std::iter::once(id.as_str()).chain(c.aliases.iter().map(String::as_str))
        })
        .collect();
    if let Some(lines) = row.get_mut("splits").and_then(Value::as_array_mut) {
        for line in lines.iter_mut().filter_map(Value::as_object_mut) {
            remove_ids(line, &ids);
        }
    }
    for d in facts.0.values() {
        if let Some(target) = d.leg.locate(row) {
            if d.proof.is_none() && target.get(d.leg.status()).is_none_or(|v| v != "reconciled") {
                target.insert(
                    d.leg.status().into(),
                    json!(if d.manual == Some(true) {
                        "cleared"
                    } else {
                        "uncleared"
                    }),
                );
            }
        }
    }
    remove_ids(row, &ids);
    for key in ["bankImportMatches", "bankImportRows"] {
        if let Some(map) = row.get_mut(key).and_then(Value::as_object_mut) {
            map.retain(|k, v| {
                if key == "bankImportRows" {
                    !ids.contains(k.as_str())
                } else {
                    v.as_str().is_none_or(|id| !ids.contains(id))
                }
            });
            if map.is_empty() {
                row.remove(key);
            }
        }
    }
    Ok(facts)
}

fn valid(leg: &Leg, claim: &Claim, row: &Object) -> bool {
    leg.signed(row).is_some_and(|amount| {
        crate::bank_import::eligible(
            amount,
            row.get("date").and_then(Value::as_str).unwrap_or_default(),
            claim.amount,
            &claim.date,
            claim.near,
        )
    })
}
fn proved(leg: &Leg, p: &Proof, row: &Object) -> bool {
    leg.signed(row) == Some(p.amount)
        && row.get("date") == Some(&json!(p.date))
        && p.date <= p.through
}

impl Facts {
    fn project(mut self, row: &mut Object) {
        self.0.retain(|leg, d| {
            if d.proof.is_none() && d.claims.is_empty() && d.manual.is_none() {
                return false;
            }
            let Some(target) = leg.locate(row) else {
                return false;
            };
            let key = leg.status();
            if d.proof.is_some() {
                target.insert(key.into(), json!("reconciled"));
            } else if target.get(key).is_none_or(|v| v != "reconciled") {
                target.insert(key.into(), json!(d.underlying()));
            }
            for (id, c) in &d.claims {
                if c.prior.is_some() {
                    row.insert("approved".into(), json!(false));
                }
                if let Some(payee) = &c.payee {
                    row.entry(leg.payee()).or_insert_with(|| json!(payee));
                }
                if matches!(leg, Leg::Split(..)) {
                    if let Some(target) = leg.locate(row) {
                        add_id(target, id);
                    }
                } else {
                    if let Some(m) = row
                        .entry("bankImportMatches")
                        .or_insert(json!({}))
                        .as_object_mut()
                    {
                        m.insert(leg.account().into(), json!(id));
                    }
                }
                add_id(row, id);
                for alias in &c.aliases {
                    add_id(row, alias);
                }
                if let Some(key) = &c.fit {
                    if let Some(m) = row
                        .entry("bankImportRows")
                        .or_insert(json!({}))
                        .as_object_mut()
                    {
                        m.insert(id.clone(), json!(key));
                    }
                }
            }
            true
        });
        self.write(row);
    }
}

/// Resolve all evidence for each final leg together. Never revoke a valid
/// proof because a stale snapshot claims the same statement identifier.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn merge([base, local, remote]: [Facts; 3], row: &mut Object) -> bool {
    let mut result = Facts::default();
    let mut displaced = false;
    // A bank row can target different receiving legs of the SAME parent
    // on the two devices. The cross-transaction index cannot see that.
    let mut owners = BTreeMap::new();
    for (leg, d) in &local.0 {
        for (id, claim) in &d.claims {
            if valid(leg, claim, row)
                && base.0.get(leg).and_then(|v| v.claims.get(id)) != Some(claim)
            {
                owners.insert(id, leg);
                if let Some(fit) = &claim.fit {
                    owners.insert(fit, leg);
                }
            }
        }
    }
    let legs: BTreeSet<_> = local.0.keys().chain(remote.0.keys()).collect();
    for leg in legs {
        let [b, l, r] = [&base, &local, &remote].map(|x| x.0.get(leg));
        let Some(target) = leg.read(row) else {
            displaced |= r.is_some();
            continue;
        };
        let status = target.get(leg.status()).and_then(Value::as_str);
        let mut d = Decision::new(leg.clone(), Cleared::Uncleared);
        let [bm, lm, rm] = [b, l, r].map(|x| x.and_then(|x| x.manual));
        // An ordinary clear is already encoded by status. Its opponent
        // can be an explicit un-clear of the default (no visible delta).
        // Honor publication order even when only one side needs metadata.
        let pending_default = status == Some("cleared") && lm == Some(false) && lm != bm;
        let accepted_default = status == Some("cleared") && rm == Some(false) && rm != bm;
        let competing_decisions = lm != bm && rm != bm && rm != lm;
        displaced |= competing_decisions || pending_default || accepted_default;
        let manual = if lm == bm { rm } else { lm };
        d.manual = match status {
            _ if pending_default || competing_decisions && lm.is_some() => lm,
            Some("cleared") => Some(true),
            // The ordinary status merger has already applied a competing
            // explicit un-clear over the previous manual clear.
            Some("uncleared") if manual == Some(true) => Some(false),
            _ => manual,
        };
        if status == Some("reconciled") {
            d.proof = [l, r]
                .into_iter()
                .flatten()
                .filter_map(|s| s.proof.as_ref())
                .find(|p| proved(leg, p, row))
                .cloned();
        }
        if let Some(proof) = r.and_then(|d| d.proof.as_ref()) {
            displaced |=
                Some(proof) != d.proof.as_ref() && b.and_then(|d| d.proof.as_ref()) != Some(proof);
        }
        let empty = BTreeMap::new();
        let [old, left, right] = [b, l, r].map(|x| x.map(|v| &v.claims).unwrap_or(&empty));
        let usable = |c: &&Claim| valid(leg, c, row);
        let competing = left
            .iter()
            .any(|(id, c)| !old.contains_key(id) && valid(leg, c, row));
        for (id, c) in right {
            if old.contains_key(id) && !left.contains_key(id) {
                continue;
            }
            let moved = std::iter::once(id)
                .chain(c.fit.iter())
                .any(|key| owners.get(key).is_some_and(|v| *v != leg));
            if moved
                || !valid(leg, c, row)
                || (competing && !old.contains_key(id) && !left.contains_key(id))
            {
                displaced = true;
                continue;
            }
            d.claims.insert(id.clone(), c.clone());
        }
        for (id, c) in left.iter().filter(|(_, c)| usable(c)) {
            if old.get(id) == Some(c) && right.get(id) != Some(c) {
                continue;
            }
            displaced |= d.claims.get(id).is_some_and(|v| v != c);
            d.claims.insert(id.clone(), c.clone());
        }
        if status == Some("reconciled")
            && d.proof.is_none()
            && [b, l, r].into_iter().flatten().any(|v| v.proof.is_some())
        {
            if let Some(target) = leg.locate(row) {
                target.insert(leg.status().into(), json!(d.underlying()));
            }
        }
        result.0.insert(leg.clone(), d);
    }
    result.project(row);
    displaced
}

/// All bank identities point to the claim they name. The register's
/// bankImportMatches is deliberately only a projection of this index.
pub(crate) fn claim_rows(t: &Transaction) -> Result<BTreeMap<String, String>, String> {
    let mut rows = BTreeMap::new();
    for decision in Facts::read(&t.extra)?.0.into_values() {
        for (id, claim) in decision.claims {
            if let Some(fit) = claim.fit {
                rows.insert(fit, id.clone());
            }
            rows.insert(id.clone(), id);
        }
    }
    Ok(rows)
}

// A competing match hides the weaker evidence without withdrawing it.
// Store only the affected claim and leg generation, never a transaction copy.
pub(crate) const WAITING: &str = "pendingBankClaims";
#[derive(Serialize, Deserialize)]
struct Waiting {
    post: String,
    evidence: EvidenceEdit,
}

pub(crate) fn defer(t: &Transaction, id: &str, extra: &mut Object) -> Result<(), String> {
    let row = transaction_object(t);
    for (leg, mut decision) in Facts::read(&row)?.0 {
        let Some(claim) = decision.claims.remove(id) else {
            continue;
        };
        let evidence = EvidenceEdit {
            generation: leg_generation(&leg, &row),
            leg,
            manual: None,
            proof: None,
            clear_proof: false,
            remove: vec![],
            add: BTreeMap::from([(id.to_owned(), claim)]),
        };
        extra
            .entry(WAITING)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or("Invalid competing claims")?
            .push(json!(Waiting {
                post: t.id.clone(),
                evidence
            }));
    }
    Ok(())
}

/// Try the most recently displaced eligible owner first. An explicit manual
/// decision on the leg remains authoritative over inferred clearing.
pub(crate) fn resume(b: &mut crate::domain::Budget) -> Result<(), String> {
    let Some(value) = b.extra.remove(WAITING) else {
        return Ok(());
    };
    let queue: Vec<Waiting> = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let mut used = BTreeSet::new();
    for t in &b.transactions {
        used.extend(crate::ordered_edits::actions::legacy::claims(t)?.into_keys());
    }
    let mut remaining = Vec::new();
    for candidate in queue.into_iter().rev() {
        let e = &candidate.evidence;
        let (id, claim) = e
            .add
            .first_key_value()
            .filter(|_| e.add.len() == 1)
            .ok_or("Invalid pending bank claim")?;
        let Some(t) = b.transactions.iter_mut().find(|t| t.id == candidate.post) else {
            continue;
        };
        let mut row = transaction_object(t);
        if leg_generation(&e.leg, &row) != e.generation || !valid(&e.leg, claim, &row) {
            continue;
        }
        if used.contains(id) || claim.fit.as_ref().is_some_and(|k| used.contains(k)) {
            remaining.push(candidate);
            continue;
        }
        let facts = take(&mut row)?;
        facts.apply_decisions(&mut row, std::slice::from_ref(e), &BTreeSet::new());
        replace(t, row)?;
        used.extend(claim_rows(t)?.into_keys());
    }
    if !remaining.is_empty() {
        remaining.reverse();
        b.extra.insert(WAITING.into(), json!(remaining));
    }
    Ok(())
}

/// Returns false for records written before independent evidence was stored.
pub(crate) fn revoke(t: &mut Transaction, id: &str) -> Result<bool, String> {
    if !t.extra.contains_key(KEY) {
        return Ok(false);
    }
    let mut row = transaction_object(t);
    let mut facts = take(&mut row)?;
    if !facts.0.values_mut().any(|d| d.claims.remove(id).is_some()) {
        return Ok(false);
    }
    facts.project(&mut row);
    replace(t, row)?;
    Ok(true)
}

// A previously unkeyed receiving leg needs a durable name before a claim or
// proof can refer to it. Equal legs are distinct occurrences in this snapshot.
// New user-created splits get ordinary random IDs at commit.
fn identify(t: &mut Transaction) {
    let mut seen = BTreeMap::new();
    for line in &mut t.splits {
        if crate::ledger::transfer(line).is_none() || line_key(&json!(line)).is_some() {
            continue;
        }
        let mut v = json!(line);
        if let Some(m) = v.as_object_mut() {
            m.remove("bankImportIds");
            m.remove("transferStatus");
        }
        let key = crate::financial::operation_id(&json!([t.id, v]));
        let n = seen.entry(key.clone()).or_insert(0);
        *n += 1;
        line.extra
            .insert("legId".into(), json!(format!("lg-adopt-{key}-{n}")));
    }
}

pub(crate) const SOURCE_GENERATION: &str = "sourceLegGeneration";
pub(crate) const DESTINATION_GENERATION: &str = "transferLegGeneration";

// Account IDs can repeat after moving away and back. Equivalent moves from
// the same starting leg get the same identity on every device.
fn generation(
    key: &str,
    id: &str,
    before: &Object,
    after: &mut Object,
    from: Option<&str>,
    to: Option<&str>,
) {
    if from != to {
        let value = crate::financial::operation_id(&json!([id, key, before.get(key), from, to]));
        after.insert(key.into(), json!(value));
    } else if let Some(value) = before.get(key) {
        after.insert(key.into(), value.clone());
    }
}

/// Clear, reconcile and import evidence only applies to the leg on which
/// it was authored. A memo or amount in the same batch remains independent.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn guard_generations(
    before: &Object,
    local: &mut Object,
    remote: &Object,
    evidence: Option<&mut [Facts; 3]>,
) {
    let mut legs = vec![];
    if let Some(id) = before.get("accountId").and_then(Value::as_str) {
        legs.push(Leg::Source(id.into()));
    }
    if let Some(id) = before.get("transferAccountId").and_then(Value::as_str) {
        legs.push(Leg::Destination(id.into()));
    }
    for line in before
        .get("splits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(id) = line["transferAccountId"].as_str() {
            legs.push(Leg::Split(id.into(), line_key(line).map(str::to_owned)));
        }
    }
    let mut evidence = evidence;
    for leg in legs {
        let key = if matches!(leg, Leg::Source(_)) {
            SOURCE_GENERATION
        } else {
            DESTINATION_GENERATION
        };
        let (Some(b), Some(l), Some(r)) = (leg.read(before), leg.locate(local), leg.read(remote))
        else {
            continue;
        };
        if l.get(key) != b.get(key) || r.get(key) == b.get(key) {
            continue;
        }
        if let Some(v) = b.get(leg.status()) {
            l.insert(leg.status().into(), v.clone());
        } else {
            l.remove(leg.status());
        }
        if let Some([prior, pending, _]) = evidence.as_deref_mut() {
            pending.0.remove(&leg);
            if let Some(old) = prior.0.get(&leg) {
                pending.0.insert(leg, old.clone());
            }
        }
    }
}

// A form resubmits what it displayed. Only an actual status edit is an
// instruction to change the manual decision. Undo/redo supply their own facts.
pub(crate) fn edited(before: &Transaction, after: &mut Transaction) -> Result<(), String> {
    generation(
        SOURCE_GENERATION,
        &before.id,
        &before.extra,
        &mut after.extra,
        Some(&before.account_id),
        Some(&after.account_id),
    );
    generation(
        DESTINATION_GENERATION,
        &before.id,
        &before.extra,
        &mut after.extra,
        before.transfer_account_id.as_deref(),
        after.transfer_account_id.as_deref(),
    );
    // A clear describes this leg, including when status is the only
    // evidence available in an older file. A move starts a new leg.
    if before.account_id != after.account_id && before.status == after.status {
        after.status = Cleared::Uncleared;
    }
    if before.transfer_account_id != after.transfer_account_id
        && before.transfer_status == after.transfer_status
        && after.transfer_account_id.is_some()
    {
        after.transfer_status = Some(Cleared::Uncleared);
    }
    if before.splits != after.splits {
        for line in &mut after.splits {
            let Some(key) = line.extra.get("legId").or_else(|| line.extra.get("id")) else {
                continue;
            };
            let Some(old) = before
                .splits
                .iter()
                .find(|old| old.extra.get("legId").or_else(|| old.extra.get("id")) == Some(key))
            else {
                continue;
            };
            let to = crate::ledger::transfer(line).map(str::to_owned);
            let from = crate::ledger::transfer(old);
            let leg_id = key.as_str().unwrap_or(&before.id).to_owned();
            generation(
                DESTINATION_GENERATION,
                &leg_id,
                &old.extra,
                &mut line.extra,
                from,
                to.as_deref(),
            );
            if to.is_some()
                && from != to.as_deref()
                && crate::ledger::status(old) == crate::ledger::status(line)
            {
                line.extra
                    .insert("transferStatus".into(), json!("uncleared"));
            }
        }
    }
    crate::ordered_edits::actions::legacy::edited(before, after)?;
    let Some(saved) = before.extra.get(KEY) else {
        return Ok(());
    };
    if before == after {
        return Ok(());
    }
    after.extra.insert(KEY.into(), saved.clone());
    let old = transaction_object(before);
    let mut row = transaction_object(after);
    let authored = row.clone();
    let mut facts = take(&mut row)?;
    for (leg, d) in &mut facts.0 {
        let locked = d.proof.is_some();
        let key = leg.status();
        let was = leg.read(&old).and_then(|m| m.get(key));
        let Some(current) = leg.read(&authored) else {
            // Moving an account must not carry the old account's clear
            // or reconciliation to the new account.
            let moved = match leg {
                Leg::Source(_) => Some(&mut row),
                Leg::Destination(_) if after.transfer_account_id.is_some() => Some(&mut row),
                Leg::Split(_, Some(id)) => row
                    .get_mut("splits")
                    .and_then(Value::as_array_mut)
                    .and_then(|lines| lines.iter_mut().find(|s| line_key(s) == Some(id)))
                    .and_then(Value::as_object_mut)
                    .filter(|s| s.get("transferAccountId").is_some_and(Value::is_string)),
                _ => None,
            };
            if let Some(target) = moved {
                if target.get(key) == was {
                    target.insert(key.into(), json!("uncleared"));
                }
            }
            continue;
        };
        let now = current.get(key).cloned();
        if now.as_ref() != was && now.as_ref().is_some_and(|s| s != "reconciled") {
            d.manual = Some(now.as_ref().is_some_and(|s| s == "cleared"));
            d.proof = None;
        }
        if d.proof.as_ref().is_some_and(|p| !proved(leg, p, &row)) {
            d.proof = None;
        }
        d.claims.retain(|_, claim| valid(leg, claim, &row));
        if let Some(target) = leg.locate(&mut row) {
            if d.proof.is_none()
                && (was.is_none_or(|v| v != "reconciled") || locked || now.as_ref() != was)
            {
                target.insert(key.into(), json!(d.underlying()));
            }
        }
    }
    facts.project(&mut row);
    replace(after, row)
}

pub(crate) fn local(
    before: &[Transaction],
    rows: &mut [Transaction],
    restore_missing: bool,
) -> Result<(), String> {
    let old: std::collections::HashMap<_, _> = before.iter().map(|t| (t.id.as_str(), t)).collect();
    if old.is_empty() {
        return Ok(());
    }
    for row in rows {
        let Some(prev) = old.get(row.id.as_str()) else {
            continue;
        };
        if *prev == row {
            continue;
        }
        if (restore_missing && !row.extra.contains_key(KEY))
            || row.extra.get(KEY) == prev.extra.get(KEY)
        {
            edited(prev, row)?;
        }
    }
    Ok(())
}

// An edit to one leg cannot replace the other legs' decisions. The withdrawal
// of one import is scoped to the actual claim ID, never to a displayed status.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct EvidenceEdit {
    leg: Leg,
    generation: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    manual: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proof: Option<Proof>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    clear_proof: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    add: BTreeMap<String, Claim>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    remove: Vec<String>,
}

impl EvidenceEdit {
    pub(crate) fn manual_source(&self) -> bool {
        matches!(self.leg, Leg::Source(_)) && self.manual_only()
    }

    pub(crate) fn manual_only(&self) -> bool {
        self.proof.is_none() && self.add.is_empty() && self.remove.is_empty()
    }
}

fn leg_generation(leg: &Leg, row: &Object) -> Option<Value> {
    leg.read(row)?
        .get(if matches!(leg, Leg::Source(_)) {
            SOURCE_GENERATION
        } else {
            DESTINATION_GENERATION
        })
        .cloned()
}

pub(crate) fn evidence_edits(
    before: &mut Object,
    after: &mut Object,
) -> Result<Vec<EvidenceEdit>, String> {
    let old = take(before)?;
    let next = take(after)?;
    let mut out = Vec::new();
    for leg in old.0.keys().chain(next.0.keys()).collect::<BTreeSet<_>>() {
        if leg.read(after).is_none() {
            continue;
        }
        let empty = Decision::new(leg.clone(), Cleared::Uncleared);
        let a = old.0.get(leg).unwrap_or(&empty);
        let b = next.0.get(leg).unwrap_or(&empty);
        if a == b {
            continue;
        }
        out.push(EvidenceEdit {
            leg: leg.clone(),
            generation: leg_generation(leg, after),
            manual: if a.manual != b.manual { b.manual } else { None },
            proof: if a.proof != b.proof {
                b.proof.clone()
            } else {
                None
            },
            clear_proof: a.proof.is_some() && b.proof.is_none(),
            add: b
                .claims
                .iter()
                .filter(|(k, v)| a.claims.get(*k) != Some(v))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            remove: a
                .claims
                .keys()
                .filter(|k| !b.claims.contains_key(*k))
                .cloned()
                .collect(),
        });
    }
    Ok(out)
}

impl Facts {
    pub(crate) fn apply_decisions(
        mut self,
        row: &mut Object,
        edits: &[EvidenceEdit],
        manual: &BTreeSet<Leg>,
    ) -> (BTreeSet<String>, Vec<EvidenceEdit>) {
        let mut added = BTreeSet::new();
        let mut accepted = Vec::new();
        for e in edits {
            let Some(target) = e.leg.read(row) else {
                continue;
            };
            if leg_generation(&e.leg, row) != e.generation {
                continue;
            }
            let status = if target.get(e.leg.status()).is_some_and(|s| s == "cleared") {
                Cleared::Cleared
            } else {
                Cleared::Uncleared
            };
            for (leg, other) in &mut self.0 {
                if leg != &e.leg {
                    other.claims.retain(|id, _| !e.add.contains_key(id));
                }
            }
            let d = self
                .0
                .entry(e.leg.clone())
                .or_insert_with(|| Decision::new(e.leg.clone(), status));
            let mut written = e.manual.is_some() || e.clear_proof || !e.remove.is_empty();
            if let Some(value) = e.manual {
                d.manual = Some(value && (e.add.is_empty() || status == Cleared::Cleared));
            }
            if e.clear_proof {
                d.proof = None;
            }
            if let Some(p) = &e.proof {
                if proved(&e.leg, p, row) {
                    written = true;
                    d.proof = Some(p.clone())
                }
            }
            for id in &e.remove {
                d.claims.remove(id);
            }
            for (id, c) in &e.add {
                if valid(&e.leg, c, row) {
                    written = true;
                    d.claims.insert(id.clone(), c.clone());
                    added.insert(id.clone());
                }
            }
            if written {
                accepted.push(e.clone());
            }
        }
        for (leg, d) in &mut self.0 {
            if manual.contains(leg)
                && leg
                    .read(row)
                    .and_then(|m| m.get(leg.status()))
                    .is_some_and(|v| v != "reconciled")
            {
                d.proof = None;
                d.manual = Some(
                    leg.read(row)
                        .and_then(|m| m.get(leg.status()))
                        .is_some_and(|v| v == "cleared"),
                );
            }
            d.claims.retain(|_, c| valid(leg, c, row));
            if d.proof.as_ref().is_some_and(|p| !proved(leg, p, row)) {
                d.proof = None;
                if let Some(target) = leg.locate(row) {
                    target.insert(leg.status().into(), json!(d.underlying()));
                }
            }
        }
        self.project(row);
        (added, accepted)
    }
}
