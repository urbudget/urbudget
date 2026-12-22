//! A schedule as the apps and the assistant change it: saved whole from its editor, changed in
//! part (amount, payee, category, how often, next date), paused or deleted. The budget's own check
//! (`schedules::validate_schedules`, through `domain::validate`) runs after each, as for every workflow.
use crate::domain::Budget;
use crate::stored::{self, Kept, StoredSchedule};
use crate::t;
use serde_json::{Map, Value};

/// Changes the schedule the action names (`id`), every record kept as stored around it.
fn change_one(b: &mut Budget, action: &Value, change: impl FnOnce(&mut StoredSchedule) -> Result<(), String>) -> Result<(), String> {
    let id = action["id"].as_str().ok_or_else(|| t!("Schedule not found."))?;
    let mut list = stored::schedules(b)?.unwrap_or_default();
    change(list.iter_mut().find(|s| s.id == id).ok_or_else(|| t!("Schedule not found."))?)?;
    stored::put_schedules(b, &list);
    Ok(())
}

/// `saveSchedule {schedule}`: the editor's record. Its fields replace the stored schedule's of the
/// same id, and the fields it doesn't name stay (one a newer app wrote); a new id is added.
pub(crate) fn save(b: &mut Budget, action: &Value) -> Result<(), String> {
    let record = action["schedule"].as_object().ok_or_else(|| t!("Invalid scheduled transaction details."))?;
    let id = record.get("id").and_then(Value::as_str).filter(|id| !id.is_empty())
        .ok_or_else(|| t!("Invalid or duplicate schedule ID."))?;
    let mut list = stored::schedules(b)?.unwrap_or_default();
    // The editor names whole fields, so its record goes over the stored one field by field.
    match list.iter_mut().find(|s| s.id == id) {
        Some(schedule) => {
            let mut fields = match serde_json::to_value(&*schedule) {
                Ok(Value::Object(fields)) => fields,
                _ => Map::new(),
            };
            fields.extend(record.clone());
            *schedule = read(fields)?;
        }
        None => list.push(read(record.clone())?),
    }
    stored::put_schedules(b, &list);
    Ok(())
}

fn read(fields: Map<String, Value>) -> Result<StoredSchedule, String> {
    serde_json::from_value(Value::Object(fields)).map_err(|e| t!("Invalid schedules: {error}", error = e))
}

/// `changeSchedule {id, amount?, payee?, category?, frequency?, nextDate?}`: what's given changes.
/// `category` null is Ready to Assign. A schedule split between categories has no one amount or
/// category to change, and a transfer inside the budget has no category.
pub(crate) fn change(b: &mut Budget, action: &Value) -> Result<(), String> {
    change_one(b, action, |s| {
        let amount = match action.get("amount").filter(|v| !v.is_null()) {
            Some(value) => Some(value.as_i64().ok_or_else(|| t!("Invalid scheduled transaction details."))?),
            None => None,
        };
        let category = action.get("category").map(|v| v.as_str());
        let t = &mut s.transaction;
        // A transfer inside the budget has no parts: its amount is its own, and it has no category.
        let whole = t.splits.is_empty() && t.transfer_account_id.get().is_some();
        if category.is_some() && whole {
            return Err(t!("A scheduled transfer inside the budget has no category."));
        }
        if (amount.is_some() || category.is_some()) && t.splits.len() != 1 && !whole {
            return Err(t!("{payee} is split between categories. Change it in Scheduled.", payee = t.payee));
        }
        if let Some(amount) = amount {
            if amount == 0 {
                return Err(t!("Enter an amount other than zero."));
            }
            t.amount = amount;
            if !whole {
                t.splits[0].amount = amount;
            }
        }
        if let Some(category) = category {
            // Ready to Assign chosen is marked, as `ledger::set_category` marks it.
            t.splits[0].restate(category);
            t.splits[0].set_category(category);
        }
        if let Some(payee) = action.get("payee").and_then(Value::as_str) {
            t.payee = payee.to_owned();
        }
        if let Some(frequency) = action.get("frequency").and_then(Value::as_str) {
            s.frequency = frequency.to_owned();
        }
        if let Some(date) = action.get("nextDate").and_then(Value::as_str) {
            s.next_date = Kept::Set(date.to_owned());
            s.transaction.date = date.to_owned();
        }
        Ok(())
    })
}

/// `setSchedulePaused {id, paused}`.
pub(crate) fn set_paused(b: &mut Budget, action: &Value) -> Result<(), String> {
    let paused = action["paused"].as_bool().ok_or_else(|| t!("Invalid scheduled transaction details."))?;
    change_one(b, action, |s| {
        s.paused = Kept::Set(paused);
        Ok(())
    })
}

/// `deleteSchedule {id}`.
pub(crate) fn delete(b: &mut Budget, action: &Value) -> Result<(), String> {
    let id = action["id"].as_str().ok_or_else(|| t!("Schedule not found."))?;
    let mut list = stored::schedules(b)?.unwrap_or_default();
    let count = list.len();
    list.retain(|s| s.id != id);
    if list.len() == count {
        return Err(t!("Schedule not found."));
    }
    stored::put_schedules(b, &list);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::workflows::apply;
    use serde_json::{json, Value};

    fn budget() -> crate::domain::Budget {
        let mut b = crate::test_support::sample();
        b.extra.insert("schedules".into(), json!([
            {"id":"rent","nextDate":"2026-11-01","anchorDate":"2026-11-01","frequency":"monthly","futureField":7,
             "transaction":{"id":"rent-t","date":"2026-11-01","accountId":"cash","payee":"Landlord","memo":"","amount":-100000,
                            "status":"uncleared","splits":[{"categoryId":"food","amount":-100000}]}},
        ]));
        b
    }

    fn schedule(b: &crate::domain::Budget, id: &str) -> Value {
        b.extra["schedules"].as_array().unwrap().iter().find(|s| s["id"] == id).cloned().unwrap_or(Value::Null)
    }

    #[test]
    fn save_merges_into_the_stored_schedule_and_adds_a_new_one() {
        let b = apply(budget(), &json!({"type":"saveSchedule","schedule":{"id":"rent","frequency":"yearly"}})).unwrap();
        let rent = schedule(&b, "rent");
        assert_eq!(rent["frequency"], "yearly");
        assert_eq!(rent["futureField"], 7, "a field the editor doesn't show stays");
        let mut new = schedule(&b, "rent");
        new["id"] = json!("gym");
        let b = apply(b, &json!({"type":"saveSchedule","schedule":new})).unwrap();
        assert_eq!(schedule(&b, "gym")["frequency"], "yearly");
        assert!(apply(b, &json!({"type":"saveSchedule","schedule":{"id":"bad","frequency":"monthly"}})).is_err(),
            "an incomplete schedule is refused by the budget's own check");
    }

    #[test]
    fn change_pause_and_delete() {
        let b = apply(budget(), &json!({"type":"changeSchedule","id":"rent","amount":-120000,"category":null,"nextDate":"2026-12-01"})).unwrap();
        let rent = schedule(&b, "rent");
        assert_eq!(rent["transaction"]["amount"], -120000);
        assert_eq!(rent["transaction"]["splits"][0]["amount"], -120000);
        assert_eq!(rent["transaction"]["splits"][0]["categoryId"], Value::Null);
        assert_eq!(rent["transaction"]["splits"][0]["unassigned"], true);
        assert_eq!(rent["nextDate"], "2026-12-01");
        assert!(apply(b.clone(), &json!({"type":"changeSchedule","id":"rent","amount":0})).is_err());
        assert!(apply(b.clone(), &json!({"type":"changeSchedule","id":"gone","amount":5})).is_err());
        let b = apply(b, &json!({"type":"setSchedulePaused","id":"rent","paused":true})).unwrap();
        assert_eq!(schedule(&b, "rent")["paused"], true);
        let b = apply(b, &json!({"type":"deleteSchedule","id":"rent"})).unwrap();
        assert_eq!(schedule(&b, "rent"), Value::Null);
        assert!(apply(b, &json!({"type":"deleteSchedule","id":"rent"})).is_err());
    }
}
