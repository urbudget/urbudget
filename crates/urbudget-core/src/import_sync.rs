//! A delta is merged into the immutable source snapshot before validation. Local
//! edits then merge against that snapshot; competing edits never silently win.
use crate::i18n::{language, tr, Language};
use crate::{domain::*, t, ynab};
use crate::ynab::cents;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn plan(v: &Value) -> Result<&Value, String> {
    v.pointer("/data/plan")
        .or_else(|| v.pointer("/data/budget"))
        .ok_or_else(|| t!("Missing YNAB plan"))
}
pub fn merge_delta(base: &Value, delta: &Value) -> Result<Value, String> {
    let a = plan(base)?;
    let d = plan(delta)?;
    if a["id"] != d["id"] {
        return Err(t!("The response belongs to a different YNAB plan."));
    }
    fn overlay(a: &Value, d: &Value) -> Value {
        if let (Some(a), Some(d)) = (a.as_object(), d.as_object()) {
            let mut result = a.clone();
            for (k, v) in d {
                result.insert(k.clone(), overlay(result.get(k).unwrap_or(&Value::Null), v));
            }
            Value::Object(result)
        } else if let (Some(a), Some(d)) = (a.as_array(), d.as_array()) {
            let key = if a.iter().chain(d).all(|x| x.get("id").is_some()) {
                "id"
            } else {
                "month"
            };
            let mut result = a.clone();
            for v in d {
                if let Some(i) = result
                    .iter()
                    .position(|x| x.get(key).is_some() && x[key] == v[key])
                {
                    result[i] = overlay(&result[i], v)
                } else {
                    result.push(v.clone())
                }
            }
            Value::Array(result)
        } else {
            d.clone()
        }
    }
    Ok(json!({"data":{"plan":overlay(a,d),"server_knowledge":delta["data"]["server_knowledge"]}}))
}
fn editable(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("source");
        if let Some(t) = o.get_mut("transferSource").and_then(Value::as_object_mut) {
            t.retain(|k, _| k == "memo" || k == "flag_color");
        }
        for child in o.values_mut() {
            *child = editable(child.take());
        }
    } else if let Some(a) = v.as_array_mut() {
        for child in a {
            *child = editable(child.take());
        }
    }
    v
}
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub path: String,
    pub local: Option<Value>,
    pub remote: Option<Value>,
    /// What the conflict is about, in words ("Whole Foods, 2026-10-18, Visa"), and which of its
    /// fields ("memo"), named once the merge has every record (see `describe`).
    pub about: Option<String>,
    pub field: Option<String>,
    /// Each side's value in words where the raw value is a record or a list of split lines
    /// ("Shop, 2026-10-01, Cash, −20.00"; "Food −15.00 · Food −5.00").
    pub local_text: Option<String>,
    pub remote_text: Option<String>,
}
/// A schedule's repeat for the review: the stored key, or its words in Arabic.
fn repeat(key: &str) -> &str {
    let word = match key {
        "never" => tr("never"),
        "daily" => tr("daily"),
        "weekly" => tr("weekly"),
        "everyOtherWeek" => tr("everyOtherWeek"),
        "twiceAMonth" => tr("twiceAMonth"),
        "every4Weeks" => tr("every4Weeks"),
        "monthly" => tr("monthly"),
        "everyOtherMonth" => tr("everyOtherMonth"),
        "every3Months" => tr("every3Months"),
        "every4Months" => tr("every4Months"),
        "twiceAYear" => tr("twiceAYear"),
        "yearly" => tr("yearly"),
        "everyOtherYear" => tr("everyOtherYear"),
        _ => key,
    };
    if language() == Language::English { key } else { word }
}
/// A conflict's value in words, for the records and split lists the review can't show plainly.
fn value_text(path: &str, value: &Value, local: &Budget, remote: &Budget) -> Option<String> {
    let account = |id: &str| local.accounts.iter().chain(&remote.accounts).find(|a| a.id == id).map(|a| a.name.clone()).unwrap_or_default();
    let category = |id: &str| local.categories.iter().chain(&remote.categories).find(|c| c.id == id).map(|c| c.name.clone());
    // Subcategories are this budget's own: YNAB has none.
    let children = crate::subcategories::Index::new(local);
    let lines = |splits: &Value| -> Option<String> {
        let list: Vec<String> = splits.as_array()?.iter().map(|s| {
            let what = if let Some(id) = s["categoryId"].as_str() {
                let parent = category(id).unwrap_or_else(|| t!("Unknown category"));
                match s[crate::subcategories::REFERENCE].as_str().map(|child| children.get(child).filter(|d| d.category_id == id)) {
                    // One localizable path, whose names `t!` isolates in right-to-left languages.
                    Some(Some(d)) => t!("{category} › {subcategory}", category = parent, subcategory = d.name),
                    Some(None) => t!("{category} › {subcategory}", category = parent, subcategory = t!("Subcategory unavailable")),
                    None => parent,
                }
            } else if let Some(id) = s["transferAccountId"].as_str() {
                t!("Transfer: {account}", account = account(id))
            } else if s["unassigned"] == true || s["amount"].as_i64().unwrap_or(0) >= 0 {
                // Money in with no category is Ready to Assign's, marked or not (`ledger::classify`).
                t!("Ready to Assign")
            } else {
                t!("No category")
            };
            let memo = s["memo"].as_str().filter(|m| !m.is_empty()).map(|m| format!(" ({m})")).unwrap_or_default();
            format!("{what} {}{memo}", cents(s["amount"].as_i64().unwrap_or(0)))
        }).collect();
        Some(list.join(" · "))
    };
    let (head, field) = path.split_once('.').map_or((path, None), |(h, f)| (h, Some(f)));
    match (head.split_once(' ').map(|(kind, _)| kind), field) {
        (Some("Transaction" | "Reconciled"), None) => {
            let payee = value["payee"].as_str().filter(|p| !p.is_empty()).unwrap_or(tr("No payee"));
            let amount = cents(value["amount"].as_i64()?);
            Some(t!("{payee}, {date}, {account}, {amount}", payee, date = value["date"].as_str().unwrap_or(""), account = account(value["accountId"].as_str().unwrap_or("")), amount))
        }
        (Some("Transaction"), Some("splits")) | (Some("Reconciled"), Some("splits")) | (Some("Schedule"), Some("transaction.splits")) => lines(value),
        (Some("Subcategories"), None) => {
            let names: Vec<&str> = value["subcategories"].as_array()?.iter().filter_map(Value::as_str).collect();
            let (category, names) = (value["category"].as_str()?, names.join(", "));
            Some(if value["keep"] == true {
                t!("Keep {category} here, with {names}", category, names)
            } else {
                t!("Delete {category} and {names}", category, names)
            })
        }
        (Some("Schedule"), None) => {
            let t = &value["transaction"];
            let payee = t["payee"].as_str().filter(|p| !p.is_empty()).unwrap_or(tr("No payee"));
            let amount = cents(t["amount"].as_i64()?);
            Some(t!("{payee}, {frequency}, next {date}, {amount}", payee, frequency = repeat(value["frequency"].as_str().unwrap_or("")), date = value["nextDate"].as_str().unwrap_or(""), amount))
        }
        _ => None,
    }
}
/// Names a conflict's record and field from its path ("Transaction {id}.memo") for the review.
fn describe(path: &str, local: &Budget, remote: &Budget) -> (Option<String>, Option<String>) {
    let account = |id: &str| local.accounts.iter().chain(&remote.accounts).find(|a| a.id == id).map(|a| a.name.clone());
    let category = |id: &str| local.categories.iter().chain(&remote.categories).find(|c| c.id == id).map(|c| c.name.clone());
    let transaction = |id: &str| {
        local.transactions.iter().chain(&remote.transactions).find(|t| t.id == id).map(|t| {
            let payee = if t.payee.is_empty() { tr("No payee") } else { t.payee.as_str() };
            t!("{payee}, {date}, {account}", payee, date = t.date, account = account(&t.account_id).unwrap_or_default())
        })
    };
    let (head, field) = match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest.replace('.', " › "))),
        None => (path, None),
    };
    let about = if let Some(id) = head.strip_prefix("Transaction ") {
        transaction(id)
    } else if let Some(id) = head.strip_prefix("Reconciled transaction ") {
        return (transaction(id), Some(t!("reconciled entry, protected")));
    } else if let Some(id) = head.strip_prefix("Duplicate scheduled entry ") {
        transaction(id).map(|entry| t!("Scheduled entry: {entry}", entry))
    } else if let Some(id) = head.strip_prefix("Subcategories of category ") {
        return (category(id), Some(t!("subcategories, category deleted in YNAB")));
    } else if let Some(id) = head.strip_prefix("Category ") {
        category(id)
    } else if let Some(id) = head.strip_prefix("Account ") {
        account(id)
    } else if let Some(key) = head.strip_prefix("Assignment ") {
        // Assignments are keyed by their month and category, each as JSON: "2026-10":"food".
        let (month, id) = key.split_once(':').unwrap_or((key, ""));
        let id = id.trim_matches('"');
        Some(t!("{category}, assigned in {month}", category = category(id).unwrap_or_else(|| id.into()), month = month.trim_matches('"')))
    } else if let Some(month) = head.strip_prefix("Month ") {
        Some(t!("Note for {month}", month = month.trim_end_matches(" note").trim_matches('"')))
    } else if head == "name" || head == "currency" {
        return (Some(t!("This budget")), Some(head.into()));
    } else {
        None
    };
    (about, field)
}
#[derive(Default)]
struct Context {
    choices: BTreeMap<String, String>,
    conflicts: Vec<Conflict>,
}
fn field(
    base: Option<&Value>,
    local: Option<&Value>,
    remote: Option<&Value>,
    path: &str,
    context: &mut Context,
) -> Result<Option<Value>, String> {
    // A split choice also chooses its total, even if only one side changed that total.
    // Otherwise the one-sided fast path below can combine one side's amount with the
    // other side's lines and reject an otherwise valid resolved import.
    if path.starts_with("Transaction ") && (path.ends_with(".amount") || path.ends_with(".splits")) {
        match context.choices.get(path).map(String::as_str) {
            Some("local") => return Ok(local.cloned()),
            Some("remote") => return Ok(remote.cloned()),
            Some(_) => return Err(t!("Choose Local or YNAB for each conflict.")),
            None => {}
        }
    }
    if local == base || local == remote {
        return Ok(remote.cloned());
    }
    if remote == base {
        return Ok(local.cloned());
    }
    if let (Some(a), Some(l), Some(r)) = (
        base.and_then(Value::as_object),
        local.and_then(Value::as_object),
        remote.and_then(Value::as_object),
    ) {
        let keys: BTreeSet<_> = a.keys().chain(l.keys()).chain(r.keys()).collect();
        let mut out = serde_json::Map::new();
        // A category's target is its amount and its goal together, one choice: YNAB's new
        // amount with this budget's weekly cadence would ask for it every week.
        let category = path.starts_with("Category ") && !path.contains('.');
        if category {
            // What YNAB works out from the target and the month (how much is funded or left) changes
            // with every refresh and is no part of the choice; YNAB's latest figures are kept.
            const PROGRESS: [&str; 5] = ["goal_under_funded", "goal_overall_funded", "goal_overall_left",
                "goal_percentage_complete", "goal_months_to_budget"];
            let definition = |goal: Option<&Value>| goal.cloned().map(|mut g| {
                if let Some(o) = g.as_object_mut() { o.retain(|k, _| !PROGRESS.contains(&k.as_str())); }
                g
            });
            let pair = |o: &serde_json::Map<String, Value>| (o.get("target").cloned(), definition(o.get("goal")));
            let (pa, pl, pr) = (pair(a), pair(l), pair(r));
            let target = format!("{path}.target");
            let chosen = match context.choices.get(&target).map(String::as_str) {
                Some("local") => pl.clone(),
                Some("remote") => pr.clone(),
                Some(_) => return Err(t!("Choose Local or YNAB for each conflict.")),
                None if pl == pa || pl == pr => pr.clone(),
                None if pr == pa => pl.clone(),
                None => {
                    context.conflicts.push(Conflict {
                        path: target,
                        local: pl.0.clone(),
                        remote: pr.0.clone(),
                        about: None,
                        field: None,
                        local_text: None,
                        remote_text: None,
                    });
                    pl.clone()
                }
            };
            if let Some(v) = chosen.0 { out.insert("target".into(), v); }
            if let Some(mut v) = chosen.1 {
                if let (Some(goal), Some(theirs)) = (v.as_object_mut(), r.get("goal").and_then(Value::as_object)) {
                    goal.extend(theirs.iter().filter(|(k, _)| PROGRESS.contains(&k.as_str())).map(|(k, n)| (k.clone(), n.clone())));
                }
                out.insert("goal".into(), v);
            }
        }
        for k in keys {
            if category && (k == "target" || k == "goal") {
                continue;
            }
            if let Some(v) = field(
                a.get(k),
                l.get(k),
                r.get(k),
                &format!("{path}.{k}"),
                context,
            )? {
                out.insert(k.clone(), v);
            }
        }
        return Ok(Some(Value::Object(out)));
    }
    match context.choices.get(path).map(String::as_str) {
        Some("local") => Ok(local.cloned()),
        Some("remote") => Ok(remote.cloned()),
        Some(_) => Err(t!("Choose Local or YNAB for each conflict.")),
        None => {
            context.conflicts.push(Conflict {
                path: path.into(),
                local: local.cloned(),
                remote: remote.cloned(),
                about: None,
                field: None,
                local_text: None,
                remote_text: None,
            });
            Ok(local.cloned())
        }
    }
}
fn restore_metadata(raw: &Value, edited: &Value) -> Value {
    match (raw, edited) {
        (Value::Object(r), Value::Object(e)) => {
            let mut out = e.clone();
            if let Some(source) = r.get("source") {
                out.insert("source".into(), source.clone());
            }
            for (k, v) in e {
                if k == "transferSource" && v.is_object() {
                    let mut source = r
                        .get(k)
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default();
                    source.extend(v.as_object().unwrap().clone());
                    out.insert(k.clone(), Value::Object(source));
                } else if let Some(original) = r.get(k) {
                    out.insert(k.clone(), restore_metadata(original, v));
                }
            }
            Value::Object(out)
        }
        (Value::Array(r), Value::Array(e)) => Value::Array(
            e.iter()
                .enumerate()
                .map(|(i, v)| {
                    let original = v
                        .get("id")
                        .and_then(|id| r.iter().find(|a| a.get("id") == Some(id)))
                        .or_else(|| r.get(i));
                    original
                        .map(|o| restore_metadata(o, v))
                        .unwrap_or(v.clone())
                })
                .collect(),
        ),
        _ => edited.clone(),
    }
}
fn records_with<T: serde::Serialize + serde::de::DeserializeOwned>(
    base: &[T],
    local: &[T],
    remote: &[T],
    label: &str,
    context: &mut Context,
) -> Result<Vec<T>, String> {
    fn index<T: serde::Serialize>(items: &[T]) -> BTreeMap<String, Value> {
        items
            .iter()
            .map(|x| {
                let v = serde_json::to_value(x).unwrap();
                let id = v["id"]
                    .as_str()
                    .map(String::from)
                    .unwrap_or_else(|| format!("{}:{}", v["month"], v["categoryId"]));
                (id, v)
            })
            .collect()
    }
    let a = index(base);
    let l = index(local);
    let r = index(remote);
    let mut order: Vec<String> = remote
        .iter()
        .chain(local)
        .map(|x| {
            let m = index(std::slice::from_ref(x));
            m.keys().next().unwrap().clone()
        })
        .collect();
    let mut seen = BTreeSet::new();
    order.retain(|k| seen.insert(k.clone()));
    let mut out = vec![];
    for id in order {
        let av = a.get(&id).cloned().map(editable);
        let lv = l.get(&id).cloned().map(editable);
        let rv = r.get(&id).cloned().map(editable);
        if let Some(v) = field(
            av.as_ref(),
            lv.as_ref(),
            rv.as_ref(),
            &format!("{label} {id}"),
            context,
        )? {
            let raw = restore_metadata(r.get(&id).or_else(|| l.get(&id)).unwrap(), &v);
            out.push(serde_json::from_value(raw).map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}
/// The imported budget, keeping the name the user gave this one. The first launch's unnamed
/// budget ("My budget") and a name an earlier import brought take the plan's name instead.
pub fn keep_name(local: &Budget, mut imported: Budget) -> Budget {
    let from_import = local.extra.get("sourceExport").and_then(|s| s["data"]["plan"]["name"].as_str());
    let name = local.name.trim();
    if !name.is_empty() && name != Budget::default().name && Some(name) != from_import {
        imported.name = local.name.clone();
    }
    imported
}
pub fn merge_review(
    local: &Budget,
    mut remote: Budget,
    choices: BTreeMap<String, String>,
) -> Result<(Budget, Vec<Conflict>), String> {
    let mut local = local.clone();
    // A transaction's amount and its split lines hold the same money, so they're one choice:
    // taking one side's amount with the other's lines can't add up.
    let mut choices = choices;
    for (path, choice) in choices.clone() {
        for (from, to) in [(".amount", ".splits"), (".splits", ".amount")] {
            if let Some(head) = path.strip_suffix(from).filter(|h| h.starts_with("Transaction ")) {
                choices.entry(format!("{head}{to}")).or_insert_with(|| choice.clone());
            }
        }
    }
    let mut context = Context {
        choices,
        conflicts: vec![],
    };
    let Some(source) = local.extra.get("sourceExport") else {
        if local.transactions.is_empty() && local.accounts.is_empty() {
            return Ok((keep_name(&local, remote), vec![]));
        }
        return Err(t!("This budget has no YNAB import baseline. Choose Replace from YNAB; a backup is created first."));
    };
    if local.extra.get("ynabPlanId") != remote.extra.get("ynabPlanId") {
        return Err(t!("Different YNAB plan. Select Replace from YNAB to switch plans."));
    }
    // The last import, as it was saved: its totals may differ from YNAB's when the person
    // chose to import anyway, so it's rebuilt without refusing them again.
    let base = ynab::import_unverified(source)?;
    let mut discard_local = std::collections::HashSet::new();
    let mut discard_remote = std::collections::HashSet::new();
    for t in local.transactions.iter().filter(|t| {
        t.extra.contains_key("scheduleId") && !base.transactions.iter().any(|a| a.id == t.id)
    }) {
        for r in remote.transactions.iter().filter(|r| {
            !base.transactions.iter().any(|a| a.id == r.id)
                && r.account_id == t.account_id
                && r.date == t.date
                && r.amount == t.amount
                && r.payee == t.payee
                && r.transfer_account_id == t.transfer_account_id
        }) {
            let path = format!("Duplicate scheduled entry {}", t.id);
            match context.choices.get(&path).map(String::as_str) {
                Some("local") => {
                    discard_remote.insert(r.id.clone());
                }
                Some("remote") => {
                    discard_local.insert(t.id.clone());
                }
                _ => context.conflicts.push(Conflict {
                    path,
                    local: Some(json!(t)),
                    remote: Some(json!(r)),
                    about: None,
                    field: None,
                    local_text: None,
                    remote_text: None,
                }),
            }
        }
    }
    local
        .transactions
        .retain(|t| !discard_local.contains(&t.id));
    remote
        .transactions
        .retain(|t| !discard_remote.contains(&t.id));
    // Subcategory labels are this budget's own and YNAB never has them: lines compare without
    // them, so a YNAB update beside a label isn't a conflict, and they go back afterwards to the
    // same line with the same parent (brief 01, Requests 35 and 36).
    let labeled = local.clone();
    let labels = Labels::take(&mut local);
    let mut merged = remote.clone();
    merged.accounts = records_with(
        &base.accounts,
        &local.accounts,
        &remote.accounts,
        "Account",
        &mut context,
    )?;
    merged.categories = records_with(
        &base.categories,
        &local.categories,
        &remote.categories,
        "Category",
        &mut context,
    )?;
    merged.transactions = records_with(
        &base.transactions,
        &local.transactions,
        &remote.transactions,
        "Transaction",
        &mut context,
    )?;
    merged.assignments = records_with(
        &base.assignments,
        &local.assignments,
        &remote.assignments,
        "Assignment",
        &mut context,
    )?;
    for key in ["name", "currency"] {
        let a = json!(if key == "name" {
            &base.name
        } else {
            &base.currency
        });
        let l = json!(if key == "name" {
            &local.name
        } else {
            &local.currency
        });
        let r = json!(if key == "name" {
            &remote.name
        } else {
            &remote.currency
        });
        let value = field(Some(&a), Some(&l), Some(&r), key, &mut context)?
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned();
        if key == "name" {
            merged.name = value
        } else {
            merged.currency = value
        }
    }
    // Locally configured planning tools are not replaced by absent API fields.
    for (k, v) in &local.extra {
        if !remote.extra.contains_key(k) {
            merged.extra.insert(k.clone(), v.clone());
        }
    }
    let a_months = base
        .extra
        .get("ynabMonths")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let l_months = local
        .extra
        .get("ynabMonths")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(months) = merged
        .extra
        .get_mut("ynabMonths")
        .and_then(Value::as_array_mut)
    {
        for m in months {
            let a = a_months
                .iter()
                .find(|v| v["month"] == m["month"])
                .and_then(|v| v.get("note"));
            let l = l_months
                .iter()
                .find(|v| v["month"] == m["month"])
                .and_then(|v| v.get("note"));
            if let Some(note) = field(
                a,
                l,
                m.get("note"),
                &format!("Month {} note", m["month"]),
                &mut context,
            )? {
                m["note"] = note;
            }
        }
    }
    for (key, label) in [("schedules", "Schedule"), ("payees", "Payee")] {
        let a = base
            .extra
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let l = local
            .extra
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let r = remote
            .extra
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let records: Vec<Value> = records_with(&a, &l, &r, label, &mut context)?;
        merged.extra.insert(key.into(), json!(records));
    }
    // F05: YNAB's change to a reconciled entry in a protected account is reviewed, never taken
    // on its own. Accepting it is an explicit choice; keeping this budget's keeps the record.
    protect_reconciled(&local, &mut merged, &mut context)?;
    labels.reattach(&mut merged);
    orphaned_subcategories(&base, &local, &mut merged, &mut context)?;
    // The refresh keeps this file's format floor and what the merged content needs.
    merged.schema_version = crate::format::floor(local.schema_version, merged.schema_version, crate::format::required(&merged).schema);
    if context.conflicts.is_empty() {
        validate(&merged)?;
    }
    let local = labeled;
    let paths: std::collections::HashSet<String> = context.conflicts.iter().map(|c| c.path.clone()).collect();
    let both = |path: &str| path.starts_with("Transaction ")
        && path.strip_suffix(".amount").is_some_and(|head| paths.contains(&format!("{head}.splits")));
    context.conflicts.retain(|c| !c.path.strip_suffix(".splits").is_some_and(|head| paths.contains(&format!("{head}.amount"))));
    let find = |b: &Budget, path: &str| path.strip_prefix("Transaction ").and_then(|p| p.split_once('.')).and_then(|(id, _)| b.transactions.iter().find(|t| t.id == id)).map(|t| json!(t));
    for c in &mut context.conflicts {
        (c.about, c.field) = describe(&c.path, &local, &remote);
        if both(&c.path) {
            c.field = Some("amount and split lines".into());
            let side = |t: Option<Value>| t.and_then(|t| Some(format!("{}: {}", cents(t["amount"].as_i64()?), value_text("Transaction t.splits", &t["splits"], &local, &remote)?)));
            c.local_text = side(find(&local, &c.path));
            c.remote_text = side(find(&remote, &c.path));
        } else {
            if c.local.is_some() {
                // This budget's side as saved, labels included.
                c.local = labels.original(&local, &c.path).or(c.local.take());
            }
            c.local_text = c.local.as_ref().and_then(|v| value_text(&c.path, v, &local, &remote));
            c.remote_text = c.remote.as_ref().and_then(|v| value_text(&c.path, v, &local, &remote));
        }
    }
    Ok((merged, context.conflicts))
}

/// One record's local-only labels: each labeled line's position, stable ID (YNAB's split ID or a
/// `legId`) and child, with every line's parent as the record had it.
struct Taken {
    parents: Vec<Option<String>>,
    labels: Vec<(usize, Option<String>, Value)>,
}
/// The labels a refresh set aside, by transaction and schedule ID.
struct Labels {
    transactions: BTreeMap<String, Taken>,
    schedules: BTreeMap<String, Taken>,
}
/// A template's lines as the labels above read them, and back.
fn line_values(lines: &[crate::stored::StoredLine]) -> Vec<Value> {
    lines.iter().map(|l| json!(l)).collect()
}
fn stored_lines(lines: Vec<Value>) -> Option<Vec<crate::stored::StoredLine>> {
    lines.into_iter().map(|l| serde_json::from_value(l).ok()).collect()
}
fn line_id(line: &Value) -> Option<String> {
    line.get("id").or_else(|| line.get("legId")).and_then(Value::as_str).map(str::to_owned)
}
fn parent(line: &Value) -> Option<&str> {
    line.get("categoryId").and_then(Value::as_str)
}
impl Taken {
    fn take(lines: &mut [Value]) -> Option<Self> {
        let parents = lines.iter().map(|l| parent(l).map(str::to_owned)).collect();
        let labels: Vec<_> = lines
            .iter_mut()
            .enumerate()
            .filter_map(|(i, l)| {
                let child = l.as_object_mut()?.remove(crate::subcategories::REFERENCE)?;
                Some((i, line_id(l), child))
            })
            .collect();
        (!labels.is_empty()).then_some(Taken { parents, labels })
    }
    /// Back on the line with the same stable ID, or, without one, at the same position when the
    /// lines' parents are unchanged; only where that line still has the label's parent.
    fn reattach(&self, lines: &mut [Value]) {
        let same_shape = lines.len() == self.parents.len()
            && lines.iter().zip(&self.parents).all(|(l, p)| parent(l) == p.as_deref());
        for (i, id, child) in &self.labels {
            let target = match id {
                Some(id) => lines.iter().position(|l| line_id(l).as_deref() == Some(id.as_str())),
                None => same_shape.then_some(*i),
            };
            let Some(line) = target.and_then(|j| lines.get_mut(j)) else { continue };
            if parent(line) == self.parents[*i].as_deref() && line.get(crate::subcategories::REFERENCE).is_none() {
                line[crate::subcategories::REFERENCE] = child.clone();
            }
        }
    }
}
impl Labels {
    fn take(local: &mut Budget) -> Self {
        let mut transactions = BTreeMap::new();
        for t in &mut local.transactions {
            let mut lines: Vec<Value> = t.splits.iter().map(|s| json!(s)).collect();
            if let Some(taken) = Taken::take(&mut lines) {
                t.splits = lines.into_iter().filter_map(|l| serde_json::from_value(l).ok()).collect();
                transactions.insert(t.id.clone(), taken);
            }
        }
        let mut schedules = BTreeMap::new();
        // A list that doesn't read is left for the budget's own check to report.
        if let Ok(Some(mut list)) = crate::stored::schedules(local) {
            for s in &mut list {
                let mut lines = line_values(&s.transaction.splits);
                if let Some(taken) = Taken::take(&mut lines) {
                    if let Some(lines) = stored_lines(lines) {
                        s.transaction.splits = lines;
                        schedules.insert(s.id.clone(), taken);
                    }
                }
            }
            if !schedules.is_empty() {
                crate::stored::put_schedules(local, &list);
            }
        }
        Labels { transactions, schedules }
    }
    fn reattach(&self, merged: &mut Budget) {
        for t in &mut merged.transactions {
            let Some(taken) = self.transactions.get(&t.id) else { continue };
            let mut lines: Vec<Value> = t.splits.iter().map(|s| json!(s)).collect();
            taken.reattach(&mut lines);
            if let Ok(splits) = lines.into_iter().map(serde_json::from_value).collect::<Result<Vec<Split>, _>>() {
                t.splits = splits;
            }
        }
        if self.schedules.is_empty() {
            return;
        }
        if let Ok(Some(mut list)) = crate::stored::schedules(merged) {
            for s in &mut list {
                let Some(taken) = self.schedules.get(&s.id) else { continue };
                let mut lines = line_values(&s.transaction.splits);
                taken.reattach(&mut lines);
                if let Some(lines) = stored_lines(lines) {
                    s.transaction.splits = lines;
                }
            }
            crate::stored::put_schedules(merged, &list);
        }
    }
    /// A conflict's local value from the budget as saved, labels included, for the review.
    fn original(&self, local: &Budget, path: &str) -> Option<Value> {
        let (head, field) = path.split_once('.').map_or((path, None), |(h, f)| (h, Some(f)));
        let record = if let Some(id) = head.strip_prefix("Transaction ").or_else(|| head.strip_prefix("Reconciled transaction ")) {
            self.transactions.contains_key(id).then(|| local.transactions.iter().find(|t| t.id == id).map(|t| json!(t)))??
        } else if let Some(id) = head.strip_prefix("Schedule ") {
            self.schedules.get(id)?;
            local.extra.get("schedules")?.as_array()?.iter().find(|s| s["id"] == id)?.clone()
        } else {
            return None;
        };
        let mut value = editable(record);
        for key in field.into_iter().flat_map(|f| f.split('.')) {
            value = value.get(key)?.clone();
        }
        Some(value)
    }
}

/// Subcategories whose category YNAB deleted (L09): one repair choice per category,
/// `Subcategories of category {id}`, never definitions and labels left silently unavailable.
/// "local" keeps the category here, as this budget had it and without assignments, so its
/// subcategories and labels stay valid; "remote" deletes them with it, and clears their labels on
/// lines, schedule templates, payees and payee rules. Answering YNAB's deletion of a category
/// this budget changed (`Category {id}`, "remote") answers this too.
fn orphaned_subcategories(base: &Budget, local: &Budget, merged: &mut Budget, context: &mut Context) -> Result<(), String> {
    use crate::subcategories::{KEY, REFERENCE};
    let definitions = local.extra.get(KEY).and_then(Value::as_array).cloned().unwrap_or_default();
    let parents: BTreeSet<&str> = definitions.iter().filter_map(|d| d["categoryId"].as_str()).collect();
    for id in parents {
        let Some(category) = local.categories.iter().find(|c| c.id == id) else { continue };
        if merged.categories.iter().any(|c| c.id == id) || !base.categories.iter().any(|c| c.id == id) {
            continue;
        }
        let path = format!("Subcategories of category {id}");
        let deleted = context.choices.get(&format!("Category {id}")).filter(|c| *c == "remote");
        match context.choices.get(&path).or(deleted).map(String::as_str) {
            Some("local") => {
                // After the nearest category before it that's still here.
                let mine = local.categories.iter().position(|c| c.id == id).unwrap_or(0);
                let at = local.categories[..mine].iter().rev()
                    .find_map(|before| merged.categories.iter().position(|c| c.id == before.id))
                    .map_or(0, |i| i + 1);
                merged.categories.insert(at, category.clone());
            }
            Some("remote") => {
                let children: BTreeSet<String> = definitions.iter().filter(|d| d["categoryId"] == id)
                    .filter_map(|d| d["id"].as_str().map(str::to_owned)).collect();
                let named = |v: &Value| v.get(REFERENCE).and_then(Value::as_str).is_some_and(|c| children.contains(c));
                if let Some(list) = merged.extra.get_mut(KEY).and_then(Value::as_array_mut) {
                    list.retain(|d| d["categoryId"] != id);
                }
                for t in &mut merged.transactions {
                    for s in &mut t.splits {
                        if crate::subcategories::child_of(s).is_some_and(|c| children.contains(c)) {
                            crate::subcategories::set_child(s, None);
                        }
                    }
                }
                if let Ok(Some(mut list)) = crate::stored::schedules(merged) {
                    for line in list.iter_mut().flat_map(|s| &mut s.transaction.splits) {
                        if line.child().is_some_and(|c| children.contains(c)) {
                            line.set_child(None);
                        }
                    }
                    crate::stored::put_schedules(merged, &list);
                }
                for key in ["payees", "payeeRules"] {
                    let records = merged.extra.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten();
                    for record in records.filter(|r| named(r)).filter_map(Value::as_object_mut) {
                        record.remove(REFERENCE);
                    }
                }
            }
            Some(_) => return Err(t!("Choose Local or YNAB for each conflict.")),
            None => {
                let names: Vec<&str> = definitions.iter().filter(|d| d["categoryId"] == id).filter_map(|d| d["name"].as_str()).collect();
                let side = |keep: bool| Some(json!({"category": category.name, "subcategories": names, "keep": keep}));
                context.conflicts.push(Conflict {
                    path,
                    local: side(true),
                    remote: side(false),
                    about: None,
                    field: None,
                    local_text: None,
                    remote_text: None,
                });
            }
        }
    }
    Ok(())
}

/// YNAB's changes to reconciled postings in this budget's protected accounts (F05): each such
/// transaction is one choice, `Reconciled transaction {id}`. "local" keeps this budget's record
/// as it is (or keeps it deleted), "remote" takes YNAB's.
fn protect_reconciled(local: &Budget, merged: &mut Budget, context: &mut Context) -> Result<(), String> {
    let Some(impact) = crate::reconciled::impact(local, &crate::patch::Patch::diff(local, merged)) else { return Ok(()) };
    let ids: BTreeSet<String> = impact.changes.iter().map(|c| c.transaction_id.clone()).collect();
    for id in ids {
        let path = format!("Reconciled transaction {id}");
        let mine = local.transactions.iter().find(|t| t.id == id);
        let at = merged.transactions.iter().position(|t| t.id == id);
        match context.choices.get(&path).map(String::as_str) {
            Some("remote") => {}
            Some("local") => match (mine, at) {
                (Some(t), Some(i)) => merged.transactions[i] = t.clone(),
                (Some(t), None) => merged.transactions.push(t.clone()),
                (None, Some(i)) => {
                    merged.transactions.remove(i);
                }
                (None, None) => {}
            },
            Some(_) => return Err(t!("Choose Local or YNAB for each conflict.")),
            None => context.conflicts.push(Conflict {
                path,
                local: mine.map(|t| json!(t)),
                remote: at.map(|i| json!(merged.transactions[i])),
                about: None,
                field: None,
                local_text: None,
                remote_text: None,
            }),
        }
    }
    Ok(())
}

#[cfg(test)]
fn records<T: serde::Serialize + serde::de::DeserializeOwned>(
    base: &[T],
    local: &[T],
    remote: &[T],
    label: &str,
) -> Result<Vec<T>, String> {
    let mut context = Context::default();
    let out = records_with(base, local, remote, label, &mut context)?;
    if context.conflicts.is_empty() {
        Ok(out)
    } else {
        Err("IMPORT CONFLICT".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choosing_split_lines_also_resolves_an_amount_changed_on_only_one_side() {
        let source = json!({"data":{"plan":{
            "id":"plan", "name":"Budget", "currency_format":{"iso_code":"USD"},
            "accounts":[{"id":"cash","name":"Cash","type":"checking","on_budget":true,
                "balance":-10000,"cleared_balance":0,"uncleared_balance":-10000}],
            "category_groups":[{"id":"living","name":"Living"}],
            "categories":[{"id":"income","name":"Inflow: Ready to Assign","internal":true},
                {"id":"food","name":"Food","category_group_id":"living"},
                {"id":"fun","name":"Fun","category_group_id":"living"}],
            "payees":[], "subtransactions":[], "scheduled_transactions":[], "scheduled_subtransactions":[],
            "months":[{"month":"2026-10-01","to_be_budgeted":0,"categories":[]}],
            "transactions":[{"id":"t","account_id":"cash","date":"2026-10-01",
                "amount":-10000,"category_id":"food","memo":"Original","cleared":"uncleared"}]
        }}});
        let base = ynab::import_unverified(&source).unwrap();
        for amount_is_local in [true, false] {
            let mut local = base.clone();
            let mut remote = base.clone();
            let (amount_side, category_side) = if amount_is_local { (&mut local, &mut remote) } else { (&mut remote, &mut local) };
            amount_side.transactions[0].amount = -2000;
            amount_side.transactions[0].splits[0].amount = -2000;
            category_side.transactions[0].splits[0].category_id = Some("fun".into());
            remote.transactions[0].memo = "Independent remote memo".into();
            let (_, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
            assert_eq!(conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["Transaction t.splits"]);
            for choice in ["local", "remote"] {
                let selected = if choice == "local" { &local.transactions[0] } else { &remote.transactions[0] };
                let choices = BTreeMap::from([("Transaction t.splits".into(), choice.into())]);
                let (merged, remaining) = merge_review(&local, remote.clone(), choices).unwrap();
                assert!(remaining.is_empty());
                let t = &merged.transactions[0];
                assert_eq!((t.amount, t.splits[0].amount, &t.splits[0].category_id),
                    (selected.amount, selected.splits[0].amount, &selected.splits[0].category_id));
                assert_eq!(t.memo, "Independent remote memo");
            }
        }
    }
    fn ynab_source() -> Value {
        json!({"data":{"plan":{
            "id":"plan", "name":"Budget", "currency_format":{"iso_code":"USD"},
            "accounts":[{"id":"cash","name":"Cash","type":"checking","on_budget":true,
                "balance":-30000,"cleared_balance":0,"uncleared_balance":-30000}],
            "category_groups":[{"id":"living","name":"Living"}],
            "categories":[{"id":"income","name":"Inflow: Ready to Assign","internal":true},
                {"id":"food","name":"Food","category_group_id":"living"},
                {"id":"fun","name":"Fun","category_group_id":"living"}],
            "payees":[], "scheduled_transactions":[], "scheduled_subtransactions":[],
            "months":[{"month":"2026-10-01","to_be_budgeted":0,"categories":[]}],
            "subtransactions":[
                {"id":"s1","transaction_id":"split","category_id":"food","amount":-15000,"memo":"","deleted":false},
                {"id":"s2","transaction_id":"split","category_id":"food","amount":-5000,"memo":"","deleted":false}],
            "transactions":[
                {"id":"t","account_id":"cash","date":"2026-10-01","amount":-10000,"category_id":"food","memo":"Original","cleared":"cleared"},
                {"id":"split","account_id":"cash","date":"2026-10-02","amount":-20000,"category_id":null,"memo":"","cleared":"cleared"}]
        }}})
    }
    fn labeled(base: &Budget) -> Budget {
        let mut local = base.clone();
        local.extra.insert(crate::subcategories::KEY.into(), json!([
            {"id":"sc-coffee","categoryId":"food","name":"Coffee"},
            {"id":"sc-snacks","categoryId":"food","name":"Snacks"}]));
        crate::subcategories::set_child(&mut local.transactions[0].splits[0], Some("sc-coffee".into()));
        let split = local.transactions.iter_mut().find(|t| t.id == "split").unwrap();
        crate::subcategories::set_child(&mut split.splits[1], Some("sc-snacks".into()));
        crate::format::raise_to_floor(&mut local, 2);
        local
    }
    fn child<'a>(b: &'a Budget, t: &str, line: usize) -> Option<&'a str> {
        crate::subcategories::child_of(&b.transactions.iter().find(|x| x.id == t)?.splits[line])
    }

    /// A12: a YNAB refresh beside local labels is no conflict, and labels stay on their lines.
    #[test]
    fn a_refresh_keeps_local_labels_on_the_same_lines_without_a_conflict() {
        let base = ynab::import_unverified(&ynab_source()).unwrap();
        let local = labeled(&base);
        assert_eq!(local.schema_version, 3);
        let mut remote = base.clone();
        // YNAB: a new amount on the labeled single line, the split's lines resized and reordered.
        remote.transactions[0].amount = -1200;
        remote.transactions[0].splits[0].amount = -1200;
        remote.transactions[0].memo = "From YNAB".into();
        let split = remote.transactions.iter_mut().find(|t| t.id == "split").unwrap();
        split.splits.reverse();
        split.splits[0].amount = -800;
        split.splits[1].amount = -1200;
        let (merged, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert!(conflicts.is_empty(), "{:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>());
        assert_eq!((merged.transactions[0].amount, merged.transactions[0].memo.as_str(), child(&merged, "t", 0)), (-1200, "From YNAB", Some("sc-coffee")));
        // By YNAB's split ID, wherever the line went.
        let lines = &merged.transactions.iter().find(|t| t.id == "split").unwrap().splits;
        assert_eq!((lines[0].extra["id"].as_str(), crate::subcategories::child_of(&lines[0])), (Some("s2"), Some("sc-snacks")));
        assert_eq!(crate::subcategories::child_of(&lines[1]), None);
        // Definitions are this budget's own; the floor stays.
        assert_eq!(merged.extra[crate::subcategories::KEY], local.extra[crate::subcategories::KEY]);
        assert_eq!(merged.schema_version, 3);

        // YNAB moved the line to another category: its label doesn't follow.
        let mut moved = base.clone();
        moved.transactions[0].splits[0].category_id = Some("fun".into());
        let (merged, conflicts) = merge_review(&local, moved, BTreeMap::new()).unwrap();
        assert!(conflicts.is_empty());
        assert_eq!((merged.transactions[0].splits[0].category_id.as_deref(), child(&merged, "t", 0)), (Some("fun"), None));

        // A plain budget stays at schema 2 after a refresh.
        let (plain, _) = merge_review(&base, remote, BTreeMap::new()).unwrap();
        assert_eq!(plain.schema_version, 2);
    }

    /// Request 59: a refresh that brings a new base target from YNAB keeps the changes from later
    /// months made here, without a question, and the budget stays at schema 2.
    #[test]
    fn a_refresh_that_replaces_the_base_target_keeps_later_changes() {
        use crate::target_changes::KEY;
        let with_goal = |milliunits: i64| {
            let mut source = ynab_source();
            let food = &mut source["data"]["plan"]["categories"][1];
            for (k, v) in [("goal_type", json!("NEED")), ("goal_target", json!(milliunits)), ("goal_cadence", json!(1)),
                ("goal_cadence_frequency", json!(1)), ("goal_needs_whole_amount", json!(true)), ("goal_creation_month", json!("2026-01-01"))] {
                food[k] = v;
            }
            source
        };
        let base = ynab::import_unverified(&with_goal(1_500_000)).unwrap();
        let mut local = base.clone();
        let changes = json!([{"from": "2027-01", "target": 165000, "goal": {"goal_type": "NEED", "goal_cadence": 1,
            "goal_cadence_frequency": 1, "goal_needs_whole_amount": true, "goal_creation_month": "2027-01-01"}}]);
        local.categories.iter_mut().find(|c| c.id == "food").unwrap().extra.insert(KEY.into(), changes.clone());
        let remote = ynab::import_unverified(&with_goal(1_550_000)).unwrap();
        let (merged, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert!(conflicts.is_empty(), "{:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>());
        let food = |b: &Budget| b.categories.iter().find(|c| c.id == "food").unwrap().clone();
        let (merged_food, remote_food) = (food(&merged), food(&remote));
        assert_eq!((merged_food.target, &merged_food.extra["goal"]), (155000, &remote_food.extra["goal"]));
        assert_eq!(merged_food.extra[KEY], changes);
        assert_eq!((crate::targets::for_month(&merged_food, "2026-12").target, crate::targets::for_month(&merged_food, "2027-01").target), (155000, 165000));
        assert_eq!(merged.schema_version, 2);
    }

    /// A target's amount and its goal are one choice: YNAB's new monthly amount never lands on
    /// the weekly cadence chosen here.
    #[test]
    fn a_target_changed_on_both_sides_is_one_choice_of_amount_and_kind() {
        let with_goal = |milliunits: i64| {
            let mut source = ynab_source();
            let food = &mut source["data"]["plan"]["categories"][1];
            for (k, v) in [("goal_type", json!("NEED")), ("goal_target", json!(milliunits)), ("goal_cadence", json!(1)),
                ("goal_cadence_frequency", json!(1)), ("goal_needs_whole_amount", json!(true)), ("goal_creation_month", json!("2026-01-01"))] {
                food[k] = v;
            }
            source
        };
        let base = ynab::import_unverified(&with_goal(1_500_000)).unwrap();
        let mut local = base.clone();
        let food = local.categories.iter_mut().find(|c| c.id == "food").unwrap();
        food.target = 30000;
        food.extra["goal"]["goal_cadence"] = json!(2);
        food.extra["goal"]["goal_target"] = json!(300_000);
        let remote = ynab::import_unverified(&with_goal(1_600_000)).unwrap();
        let (_, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert_eq!(conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["Category food.target"]);
        for (choice, target, cadence) in [("remote", 160000, 1), ("local", 30000, 2)] {
            let choices = BTreeMap::from([("Category food.target".to_string(), choice.to_string())]);
            let (merged, conflicts) = merge_review(&local, remote.clone(), choices).unwrap();
            assert!(conflicts.is_empty());
            let food = merged.categories.iter().find(|c| c.id == "food").unwrap();
            assert_eq!((food.target, food.extra["goal"]["goal_cadence"].as_i64()), (target, Some(cadence)), "{choice}");
        }
        // YNAB's progress on an unchanged target is no conflict, and its latest figure is kept
        // with the target changed here.
        let mut progress = with_goal(1_500_000);
        progress["data"]["plan"]["categories"][1]["goal_under_funded"] = json!(0);
        let mut before = with_goal(1_500_000);
        before["data"]["plan"]["categories"][1]["goal_under_funded"] = json!(500_000);
        let base = ynab::import_unverified(&before).unwrap();
        let mut local = base.clone();
        let food = local.categories.iter_mut().find(|c| c.id == "food").unwrap();
        food.target = 30000;
        food.extra["goal"]["goal_target"] = json!(300_000);
        let (merged, conflicts) = merge_review(&local, ynab::import_unverified(&progress).unwrap(), BTreeMap::new()).unwrap();
        assert_eq!(conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), Vec::<&str>::new());
        let food = merged.categories.iter().find(|c| c.id == "food").unwrap();
        assert_eq!((food.target, food.extra["goal"]["goal_under_funded"].as_i64()), (30000, Some(0)));
    }

    /// L09 (brief 01 wave 3): subcategories whose category YNAB deleted are one repair choice,
    /// never left silently unavailable. "Keep" keeps the category here with its subcategories and
    /// labels; "YNAB" deletes them with it and clears their labels. The upgraded format stays.
    #[test]
    fn subcategories_of_a_category_ynab_deleted_are_one_repair_choice() {
        let base = ynab::import_unverified(&ynab_source()).unwrap();
        let mut local = labeled(&base);
        local.extra[crate::subcategories::KEY].as_array_mut().unwrap().extend([
            json!({"id":"sc-games","categoryId":"fun","name":"Games"}),
            json!({"id":"sc-old","categoryId":"fun","name":"Old","archived":true})]);
        local.extra.insert("payees".into(), json!([{"id":"arcade","name":"Arcade","categoryId":"fun","subcategoryId":"sc-games"}]));
        local.extra.insert("payeeRules".into(), json!([{"id":"r1","match":"ARCADE","payee":"Arcade","categoryId":"fun","subcategoryId":"sc-games"}]));
        let mut remote = base.clone();
        remote.categories.retain(|c| c.id != "fun");
        let (merged, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert_eq!(conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["Subcategories of category fun"]);
        let c = &conflicts[0];
        assert_eq!((c.about.as_deref(), c.field.as_deref()), (Some("Fun"), Some("subcategories, category deleted in YNAB")));
        assert_eq!((c.local_text.as_deref(), c.remote_text.as_deref()), (Some("Keep Fun here, with Games, Old"), Some("Delete Fun and Games, Old")));
        assert!(merged.categories.iter().all(|c| c.id != "fun"), "nothing is decided before the answer");
        let path = |answer: &str| BTreeMap::from([("Subcategories of category fun".to_string(), answer.to_string())]);

        // Keep: the category stays where it was, with its subcategories and labels.
        let (kept, conflicts) = merge_review(&local, remote.clone(), path("local")).unwrap();
        assert!(conflicts.is_empty());
        let ids: Vec<&str> = kept.categories.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, local.categories.iter().map(|c| c.id.as_str()).collect::<Vec<_>>());
        assert_eq!(kept.extra[crate::subcategories::KEY], local.extra[crate::subcategories::KEY]);
        assert_eq!(kept.extra["payees"][0]["subcategoryId"], "sc-games");
        assert_eq!(kept.schema_version, 3);
        crate::domain::validate(&kept).unwrap();

        // YNAB: deleted with it, labels cleared, the other category's untouched; still schema 3.
        let (gone, conflicts) = merge_review(&local, remote.clone(), path("remote")).unwrap();
        assert!(conflicts.is_empty());
        assert!(gone.categories.iter().all(|c| c.id != "fun"));
        let left: Vec<&str> = gone.extra[crate::subcategories::KEY].as_array().unwrap().iter().map(|d| d["id"].as_str().unwrap()).collect();
        assert_eq!(left, ["sc-coffee", "sc-snacks"]);
        assert_eq!((gone.extra["payees"][0].get("subcategoryId"), gone.extra["payeeRules"][0].get("subcategoryId")), (None, None));
        assert_eq!(child(&gone, "t", 0), Some("sc-coffee"));
        assert_eq!(gone.schema_version, 3);

        // With no subcategory left at all, a refresh still keeps the upgraded format.
        let mut only_fun = labeled(&base);
        only_fun.extra.insert(crate::subcategories::KEY.into(), json!([{"id":"sc-games","categoryId":"fun","name":"Games"}]));
        for t in &mut only_fun.transactions {
            for line in &mut t.splits {
                crate::subcategories::set_child(line, None);
            }
        }
        let (gone, _) = merge_review(&only_fun, remote.clone(), path("remote")).unwrap();
        assert_eq!((gone.extra[crate::subcategories::KEY].as_array().map(Vec::len), gone.schema_version), (Some(0), 3));

        // A category this budget changed and YNAB deleted is YNAB's ordinary question; deleting
        // it there deletes its subcategories, with no second question.
        local.categories.iter_mut().find(|c| c.id == "fun").unwrap().name = "Fun money".into();
        let (_, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert_eq!(conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["Category fun"]);
        let (gone, conflicts) = merge_review(&local, remote, BTreeMap::from([("Category fun".to_string(), "remote".to_string())])).unwrap();
        assert!(conflicts.is_empty());
        assert!(gone.extra[crate::subcategories::KEY].as_array().unwrap().iter().all(|d| d["categoryId"] != "fun"));
    }

    /// Genuine competing money edits are still reviewed, and the review shows this budget's
    /// line with its subcategory.
    #[test]
    fn a_competing_amount_is_reviewed_with_the_local_path() {
        let base = ynab::import_unverified(&ynab_source()).unwrap();
        let mut local = labeled(&base);
        local.transactions[0].amount = -11000;
        local.transactions[0].splits[0].amount = -11000;
        let mut remote = base.clone();
        remote.transactions[0].amount = -12000;
        remote.transactions[0].splits[0].amount = -12000;
        let (_, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert_eq!(conflicts.len(), 1);
        let c = &conflicts[0];
        assert_eq!(c.path, "Transaction t.amount");
        assert_eq!(c.local_text.as_deref(), Some("−110.00: Food › Coffee −110.00"));
        assert_eq!(c.remote_text.as_deref(), Some("−120.00: Food −120.00"));
        for (choice, amount, label) in [("local", -11000, Some("sc-coffee")), ("remote", -12000, Some("sc-coffee"))] {
            let (merged, rest) = merge_review(&local, remote.clone(), BTreeMap::from([(c.path.clone(), choice.to_string())])).unwrap();
            assert!(rest.is_empty());
            assert_eq!((merged.transactions[0].amount, child(&merged, "t", 0)), (amount, label));
        }
    }

    /// F05 on import matches: YNAB's change to a reconciled entry of a protected account asks.
    #[test]
    fn a_refresh_asks_before_changing_a_protected_reconciled_entry() {
        let base = ynab::import_unverified(&ynab_source()).unwrap();
        let mut local = base.clone();
        crate::reconciled::set(&mut local.accounts[0], true);
        local.transactions[0].status = Cleared::Reconciled;
        crate::format::raise_to_floor(&mut local, 2);
        let mut remote = base.clone();
        remote.transactions[0].amount = -2000;
        remote.transactions[0].splits[0].amount = -2000;
        let (_, conflicts) = merge_review(&local, remote.clone(), BTreeMap::new()).unwrap();
        assert_eq!(conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["Reconciled transaction t"]);
        assert_eq!(conflicts[0].field.as_deref(), Some("reconciled entry, protected"));
        assert_eq!(conflicts[0].local_text.as_deref(), Some("No payee, 2026-10-01, Cash, −10.00"));
        let choose = |side: &str| merge_review(&local, remote.clone(), BTreeMap::from([("Reconciled transaction t".to_string(), side.to_string())])).unwrap();
        let (kept, rest) = choose("local");
        assert!(rest.is_empty());
        assert_eq!((kept.transactions[0].amount, kept.transactions[0].status), (-1000, Cleared::Reconciled));
        assert!(crate::reconciled::protected(&kept.accounts[0]));
        let (taken, _) = choose("remote");
        assert_eq!((taken.transactions[0].amount, taken.transactions[0].status), (-2000, Cleared::Reconciled));
        // A memo from YNAB on the same entry, or any change once protection is off, doesn't ask.
        let mut memo = base.clone();
        memo.transactions[0].memo = "Note".into();
        assert!(merge_review(&local, memo, BTreeMap::new()).unwrap().1.is_empty());
        let mut off = local.clone();
        crate::reconciled::set(&mut off.accounts[0], false);
        assert!(merge_review(&off, remote, BTreeMap::new()).unwrap().1.is_empty());
    }

    #[test]
    fn an_import_keeps_the_name_the_user_gave_the_budget() {
        let plan = Budget { name: "Stress Test".into(), ..Budget::default() };
        let named = |name: &str| Budget { name: name.into(), ..Budget::default() };
        // Into an empty budget: the first launch's takes the plan's name, a named one keeps its own.
        assert_eq!(merge_review(&named("My budget"), plan.clone(), BTreeMap::new()).unwrap().0.name, "Stress Test");
        assert_eq!(merge_review(&named("Household"), plan.clone(), BTreeMap::new()).unwrap().0.name, "Household");
        assert_eq!(keep_name(&named("  "), plan.clone()).name, "Stress Test");
        // Replacing a budget an earlier import named takes the new plan's name.
        let mut earlier = named("Old plan");
        earlier.extra.insert("sourceExport".into(), json!({"data":{"plan":{"name":"Old plan"}}}));
        assert_eq!(keep_name(&earlier, plan.clone()).name, "Stress Test");
        earlier.name = "Renamed here".into();
        assert_eq!(keep_name(&earlier, plan).name, "Renamed here");
    }
    #[test]
    fn conflicts_are_named_by_their_record_and_field() {
        let mut b = crate::domain::tests::sample();
        b.transactions.push(crate::domain::tests::purchase());
        let named = |path: &str| describe(path, &b, &b);
        let field = |s: &str| Some(s.to_string());
        assert_eq!(named("Transaction tx.memo"), (field("Shop, 2026-10-15, Card"), field("memo")));
        assert_eq!(named("Transaction tx.splits"), (field("Shop, 2026-10-15, Card"), field("splits")));
        assert_eq!(named("Category food.name"), (field("Food"), field("name")));
        assert_eq!(named("Account cash"), (field("Cash"), None));
        assert_eq!(named("Assignment \"2026-10\":\"food\""), (field("Food, assigned in 2026-10"), None));
        assert_eq!(named("Month \"2026-10-01\" note"), (field("Note for 2026-10-01"), None));
        assert_eq!(named("name"), (field("This budget"), field("name")));
        assert_eq!(named("Transaction gone.memo"), (None, field("memo")));
    }
    #[test]
    fn delta_keeps_unchanged_entities_and_applies_deletions_and_month_categories() {
        let a = json!({"data":{"plan":{"id":"p","transactions":[{"id":"a","amount":1},{"id":"b","amount":2}],"months":[{"month":"2026-10-01","categories":[{"id":"c","balance":1},{"id":"d","balance":2}]}]}}});
        let d = json!({"data":{"server_knowledge":2,"plan":{"id":"p","transactions":[{"id":"a","deleted":true}],"months":[{"month":"2026-10-01","categories":[{"id":"c","balance":3}]}]}}});
        let out = merge_delta(&a, &d).unwrap();
        assert_eq!(out["data"]["plan"]["transactions"][0]["deleted"], true);
        assert_eq!(
            out["data"]["plan"]["transactions"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            out["data"]["plan"]["months"][0]["categories"][1]["balance"],
            2
        );
    }
    #[test]
    fn independent_edits_merge_and_competing_edits_stop() {
        let a = json!({"id":"a","memo":"old","amount":100,"source":{"x":1}});
        let l = json!({"id":"a","memo":"local","amount":100,"source":{"x":1}});
        let r = json!({"id":"a","memo":"old","amount":200,"source":{"x":2}});
        let merged: Vec<Value> = records(&[a.clone()], &[l.clone()], &[r], "Transaction").unwrap();
        assert_eq!(merged[0]["memo"], "local");
        assert_eq!(merged[0]["amount"], 200);
        let r = json!({"id":"a","memo":"remote","amount":100});
        assert!(records(&[a.clone()], &[l], &[r], "Transaction").is_err());
        assert!(records::<Value>(&[a.clone()], &[], &[a], "Transaction")
            .unwrap()
            .is_empty());
    }
    #[test]
    fn review_resolves_fields_and_preserves_nested_source_metadata() {
        let a = json!({"id":"t","memo":"old","splits":[{"id":"s","memo":"old","source":{"id":"original","extra":"keep"}}]});
        let mut l = a.clone();
        l["memo"] = json!("local");
        l["splits"][0]["memo"] = json!("local split");
        let mut r = a.clone();
        r["memo"] = json!("remote");
        let mut context = Context::default();
        let out: Vec<Value> = records_with(
            &[a.clone()],
            &[l.clone()],
            &[r.clone()],
            "Transaction",
            &mut context,
        )
        .unwrap();
        assert_eq!(context.conflicts.len(), 1);
        assert_eq!(context.conflicts[0].path, "Transaction t.memo");
        assert_eq!(out[0]["splits"][0]["source"]["extra"], "keep");
        context
            .choices
            .insert("Transaction t.memo".into(), "remote".into());
        context.conflicts.clear();
        let out: Vec<Value> = records_with(&[a], &[l], &[r], "Transaction", &mut context).unwrap();
        assert!(context.conflicts.is_empty());
        assert_eq!(out[0]["memo"], "remote");
        assert_eq!(out[0]["splits"][0]["memo"], "local split");
    }
}
