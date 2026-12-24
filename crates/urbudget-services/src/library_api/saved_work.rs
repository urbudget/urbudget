//! Draft review is a local operation. The client can select a checkpoint but
//! cannot supply a transaction, choose a different destination or bypass validation.
use super::*;
use sha2::{Digest, Sha256};
use urbudget_core::{budgets::Budgets, domain::Budget, sync_storage::EditorCheckpoint};

pub(super) fn private_copy(catalog: &Budgets, id: &str) -> Result<bool, String> {
    Ok(catalog.recovered_destinations()?.contains_key(id)
        && catalog.device_only(id)?
        && catalog.sync_entry(id)?.is_some_and(|e| {
            e.account_id.is_none() && e.lifecycle == "active" && e.closed.is_none()
        }))
}

fn receipt(d: &EditorCheckpoint) -> (String, String) {
    let key = serde_json::to_vec(&(&d.editor_id, &d.epoch)).unwrap();
    let data = serde_json::to_vec(d).unwrap();
    (
        format!("resume-{:x}", Sha256::digest(key)),
        format!("{:x}", Sha256::digest(data)),
    )
}

// Only typed, new, single-line purchases are resumable. A legacy form, a
// modification or a dead account/category is kept for human review.
fn purchase(d: &EditorCheckpoint, budget: &Budget) -> Option<Value> {
    let desktop = d.draft["purchase"].is_object();
    let v = if desktop {
        &d.draft["purchase"]
    } else {
        &d.draft
    };
    if (d.target != "transaction" && !(desktop && d.target == "inline"))
        || v["draftVersion"] != 1
        || v["splitMode"] != false
        || v["transfer"] != ""
        || v["repeat"] != "never"
        || v["child"] != ""
        || (!desktop && !d.baseline.as_object()?.is_empty())
    {
        return None;
    }
    let account = v["account"].as_str()?;
    if !budget
        .accounts
        .iter()
        .any(|a| !a.archived && a.id == account)
    {
        return None;
    }
    let category = v["category"].as_str()?;
    let unassigned = v["unassigned"].as_bool()?;
    let cat = if category.is_empty() || unassigned {
        None
    } else {
        Some(&budget.categories.iter().find(|c| c.id == category)?.id)
    };
    let id = v["purchaseId"].as_str()?;
    if id.is_empty() || budget.transactions.iter().any(|tx| tx.id == id) {
        return None;
    }
    let date = chrono::NaiveDate::parse_from_str(v["date"].as_str()?, "%Y-%m-%d").ok()?;
    if date > chrono::Local::now().date_naive() {
        return None;
    }
    let cents = v["cents"].as_i64().filter(|n| *n > 0)?;
    let amount = match v["direction"].as_str()? {
        "in" => cents,
        "out" => -cents,
        _ => return None,
    };
    if !matches!(v["status"].as_str()?, "uncleared" | "cleared") {
        return None;
    }
    let flag = v["flag"].as_str()?.trim();
    Some(
        json!({"id":id, "accountId":account, "date":date.to_string(), "amount":amount,
        "status":v["status"],"memo":v["memo"].as_str()?,"payee":v["payee"].as_str()?,
        "flag":(!flag.is_empty()).then_some(flag),"approved":v["approved"].as_bool()?,
        "splits":[{"categoryId":cat,"amount":amount,"unassigned":unassigned}]}),
    )
}

pub(super) fn review(s: &mut Store, private: bool, d: &EditorCheckpoint) -> Result<Value, String> {
    let v = if d.draft["purchase"].is_object() {
        &d.draft["purchase"]
    } else {
        &d.draft
    };
    let mut lines = Vec::new();
    let (key, fingerprint) = receipt(d);
    let completed = private && s.request_receipt(&key, &fingerprint)?.is_some();
    let (budget, status) = s.saved_light()?;
    let can_resume = private && !completed && purchase(d, budget).is_some();
    if let Some(a) = budget.accounts.iter().find(|a| v["account"] == a.id) {
        lines.push(a.name.clone());
    }
    if let Some(c) = budget.categories.iter().find(|c| v["category"] == c.id) {
        lines.push(c.name.clone());
    }
    let amount = v["cents"].as_i64().filter(|n| *n > 0).and_then(|cents| {
        match v["direction"].as_str()? {
            "in" => Some(cents),
            "out" => Some(-cents),
            _ => None,
        }
    });
    if let Some(n) = amount {
        lines.push(format!("{} {}", urbudget_core::domain::decimal(n), budget.currency));
    }
    for field in [
        "name",
        "payee",
        "date",
        "direction",
        "amountExpression",
        "amount",
        "balance",
        "memo",
        "note",
        "month",
        "status",
        "flag",
    ] {
        if amount.is_some() && matches!(field, "amountExpression" | "amount" | "direction") {
            continue;
        }
        if let Some(value) = v[field].as_str().filter(|s| !s.trim().is_empty()) {
            lines.push(value.to_string());
        }
    }
    for field in v["fields"].as_array().into_iter().flatten() {
        if let Some(text) = field["value"].as_str().filter(|s| !s.trim().is_empty()) {
            lines.push(text.to_string());
        }
    }
    let note = if completed {
        t!("This purchase was saved in this copy. You can dismiss the draft.")
    } else if can_resume {
        t!("Review this purchase before saving. It will only be added to this device's copy.")
    } else {
        t!("Check the existing records before entering any missing changes. This draft cannot be applied automatically.")
    };
    Ok(
        json!({"summary":lines.join(" · "), "note":note, "canResume":can_resume,
        "completed":completed, "revision": status.token}),
    )
}

pub(super) fn resume(
    db: &Database,
    library: &Library,
    budget_id: &str,
    id: &str,
    epoch: &str,
    expected: &str,
) -> Result<Value, String> {
    let changed = || t!("The copy or draft changed. Review the saved work again.");
    with_catalog_store(db, library, budget_id, |s, catalog| {
        if !private_copy(catalog, budget_id)? || s.resource_access()?.is_some() {
            return Err(changed());
        }
        let draft = s
            .editor_checkpoints()?
            .into_iter()
            .find(|d| d.editor_id == id && d.epoch == epoch)
            .ok_or_else(changed)?;
        let (key, fingerprint) = receipt(&draft);
        // The ordinary local edit stores its request receipt in the same SQLite
        // commit. A process exit before cleanup must only retry cleanup.
        if s.request_receipt(&key, &fingerprint)?.is_none() {
            let (budget, status) = s.saved_light()?;
            if status.token != expected {
                return Err(changed());
            }
            let tx = purchase(&draft, budget).ok_or_else(changed)?;
            s.with_request(Some((key, fingerprint)), |s| {
                s.edit(
                    expected,
                    |b| {
                        Ok(crate::commands::apply(
                            b,
                            "saveTransaction",
                            &json!({"transaction":tx}),
                        )?
                        .budget)
                    },
                    |_| Ok(()),
                )
            })?;
        }
        s.clear_editor_checkpoint(id, epoch)?;
        Ok(json!({"recoveredId":budget_id}))
    })
}
