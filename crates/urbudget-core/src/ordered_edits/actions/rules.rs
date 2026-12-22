//! Constraints on linked actions. Called from the budget engine only.
use super::*;
use crate::loan_writes;

pub(super) fn apply_funding(b: &mut Budget, touched: &Records) {
    // A confirmed set of funding members owns that category. Losing links
    // return to the funding category recorded by that loan's move.
    let mut restore = Vec::new();
    let Some(loans) = b.extra.get_mut("loans").and_then(Value::as_array_mut) else {
        return;
    };
    for loan in loans {
        let (Some(id), Some(category)) = (loan["accountId"].as_str(), loan["categoryId"].as_str())
        else {
            continue;
        };
        if !touched
            .get(category)
            .is_some_and(|w| w.contains_key("goal"))
        {
            continue;
        }
        let Some(c) = b.categories.iter().find(|c| c.id == category) else {
            continue;
        };
        let Some(members) = loan_writes::goal_members(c) else {
            continue;
        };
        if !members.contains(id) {
            if let Some(old) = loan
                .get("previousFundingCategory")
                .and_then(Value::as_str)
                .map(str::to_owned)
            {
                if !b.categories.iter().any(|c| c.id == old) {
                    continue;
                }
                if loan["previousFunded"] == false {
                    loan["payoffPlan"]["fundFromCategory"] = json!(false);
                } else {
                    restore.push((old.clone(), id.to_owned()));
                }
                loan.as_object_mut().unwrap().remove("previousFunded");
                loan["categoryId"] = json!(old);
                loan.as_object_mut()
                    .unwrap()
                    .remove("previousFundingCategory");
            }
        }
    }
    for (id, member) in restore {
        if let Some(c) = b.categories.iter_mut().find(|c| c.id == id) {
            let mut ids = loan_writes::goal_members(c).unwrap_or_default();
            ids.insert(member);
            let goal = c
                .extra
                .entry("goal")
                .or_insert_with(|| json!({"goal_type":crate::loan_records::keys::GOAL_TYPE_LOAN}));
            goal["loanAccountIds"] = json!(ids);
        }
    }
}

pub(super) fn payment_links(
    b: &mut Budget,
    patch: &Patch,
    displaced: &mut BTreeSet<(String, &'static str)>,
) {
    let Some(categories) = &patch.categories else {
        return;
    };
    for new in &categories.upsert {
        let Some(card) = new.payment_account() else {
            continue;
        };
        let Some(old) = b
            .categories
            .iter()
            .find(|c| c.payment_account() == Some(card) && c.id != new.id)
            .map(|c| c.id.clone())
        else {
            continue;
        };
        if categories.delete.contains(&old) {
            continue;
        }
        displaced.insert((old.clone(), "payment category"));
        b.categories.retain(|c| c.id != old);
        for a in &mut b.assignments {
            if a.category_id == old {
                a.category_id.clone_from(&new.id);
            }
        }
        if let Some(history) = b.extra.get_mut("moneyMoves").and_then(Value::as_array_mut) {
            for item in history {
                for leg in item
                    .get_mut("changes")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    if leg["categoryId"] == old {
                        leg["categoryId"] = json!(new.id)
                    }
                }
            }
        }
    }
}

// A transfer of already assigned funds is indivisible. Replacing one of its
// amounts also removes the dependent amount, never an unrelated allocation.
pub(super) fn assignments(
    b: &mut Budget,
    patch: &Patch,
    guards: &BTreeMap<String, i64>,
    displaced: &mut BTreeSet<(String, &'static str)>,
) {
    let Some(changes) = patch.assignments.as_ref() else {
        return;
    };
    let Some(moves) = b.extra.get_mut("moneyMoves").and_then(Value::as_array_mut) else {
        return;
    };
    for next in &changes.upsert {
        let Some(current) = b
            .assignments
            .iter()
            .find(|a| a.month == next.month && a.category_id == next.category_id)
        else {
            continue;
        };
        if current.amount == next.amount
            || guards.get(&format!("{}:{}", next.month, next.category_id)) == Some(&current.amount)
        {
            continue;
        }
        moves.retain(|movement| {
            if movement["month"] != next.month {
                return true;
            }
            let Some(legs) = movement["changes"].as_array() else {
                return true;
            };
            if !legs.iter().any(|l| l["categoryId"] == next.category_id) {
                return true;
            }
            displaced.insert((next.category_id.clone(), "funding move"));
            for leg in legs {
                if let Some(amount) = leg["amount"].as_i64() {
                    b.assignments.retain_mut(|a| {
                        if a.month == next.month && leg["categoryId"] == a.category_id {
                            if let Some(n) = a.amount.checked_sub(amount) {
                                a.amount = n;
                                return n != 0;
                            }
                        }
                        true
                    });
                }
            }
            false
        });
    }
    if moves.is_empty() {
        b.extra.remove("moneyMoves");
    }
}

// For independently-created payees, a name already having a default
// must not be shadowed by a blank suggestion.
pub(super) fn distinct_payees(b: &Budget, extras: &mut Fields) {
    let Some(Write::Rows { edits, .. }) = extras.get_mut("payees") else {
        return;
    };
    let Some(rows) = b.extra.get("payees").and_then(Value::as_array) else {
        return;
    };
    edits.retain(|_, write| {
        let Write::Set(v) = write else { return true };
        let Some(name) = v["name"].as_str() else {
            return true;
        };
        !rows.iter().any(|p| {
            p["id"] != v["id"]
                && p["name"]
                    .as_str()
                    .is_some_and(|n| n.trim().to_lowercase() == name.trim().to_lowercase())
                && (p["categoryId"].is_string() || !v["categoryId"].is_string())
        })
    });
}

// A waiver and the required portion of a payment occupy the same
// installment. The author's loan timeline identifies that installment.
// Two ordinary payments are never substitutes for each other.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) struct Installment {
    loan: String,
    due: String,
    amount: i64,
    waiver: bool,
    known: Vec<String>,
}
type Credits = BTreeMap<(String, String), Vec<(String, i64, bool)>>;
fn credits(b: &Budget) -> Credits {
    let mut map = Credits::new();
    for entry in crate::loan_records::read_loans(b) {
        let (Some(plan), Some(record), Some(id)) = (
            entry.plan(),
            entry.record.as_ref(),
            entry.raw["accountId"].as_str(),
        ) else {
            continue;
        };
        let horizon = b
            .transactions
            .iter()
            .filter(|t| {
                t.account_id == id
                    || t.transfer_account_id.as_deref() == Some(id)
                    || t.splits
                        .iter()
                        .any(|s| crate::ledger::transfer(s) == Some(id))
            })
            .map(|t| t.date.as_str())
            .chain(
                record
                    .period_adjustments
                    .iter()
                    .map(|a| a.due_date.as_str()),
            )
            .chain([plan.first_due_date.as_str()])
            .max()
            .unwrap();
        let Ok(timeline) = crate::loan_timeline::build(b, record, plan, horizon) else {
            continue;
        };
        for payment in timeline.applied {
            for (due, (required, _)) in payment.installments {
                if required > 0 {
                    map.entry((id.to_owned(), due)).or_default().push((
                        payment.transaction_id.clone(),
                        required,
                        false,
                    ));
                }
            }
        }
        for a in &record.period_adjustments {
            if a.component == crate::loan_records::AdjustmentComponent::Installment {
                map.entry((id.to_owned(), a.due_date.clone()))
                    .or_default()
                    .push((a.id.clone(), a.amount, true));
            }
        }
    }
    map
}

pub(super) fn installments(before: &Budget, next: &Patch) -> Vec<Installment> {
    let Some(loans) = before.extra.get("loans").and_then(Value::as_array) else {
        return vec![];
    };
    let touches_loan = next
        .extras
        .as_ref()
        .is_some_and(|p| p.set.contains_key("loans"))
        || next.transactions.iter().flat_map(|p| &p.upsert).any(|t| {
            loans.iter().any(|l| {
                l["accountId"] == t.account_id
                    || t.transfer_account_id
                        .as_ref()
                        .is_some_and(|id| l["accountId"] == *id)
                    || t.splits
                        .iter()
                        .any(|s| crate::ledger::transfer(s).is_some_and(|id| l["accountId"] == id))
            })
        });
    if !touches_loan {
        return vec![];
    }
    let previous = credits(before);
    let mut after = before.clone();
    next.clone().apply(&mut after);
    let mut claims = vec![];
    for ((loan, due), list) in credits(&after) {
        let known: Vec<_> = previous
            .get(&(loan.clone(), due.clone()))
            .into_iter()
            .flatten()
            .map(|p| p.0.clone())
            .collect();
        for (id, amount, waiver) in list {
            if known.contains(&id) {
                continue;
            }
            let new = if waiver {
                !loans.iter().any(|l| {
                    l["periodAdjustments"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v["id"] == id))
                })
            } else {
                !before.transactions.iter().any(|t| t.id == id)
            };
            if new {
                claims.push(Installment {
                    loan: loan.clone(),
                    due: due.clone(),
                    amount,
                    waiver,
                    known: known.clone(),
                });
            }
        }
    }
    claims
}
pub(super) fn replace_installments(
    b: &mut Budget,
    claims: &[Installment],
    displaced: &mut BTreeSet<(String, &'static str)>,
) -> bool {
    if claims.is_empty() {
        return false;
    }
    let previous = credits(b);
    let mut changed = false;
    for claim in claims {
        let Some(items) = previous.get(&(claim.loan.clone(), claim.due.clone())) else {
            continue;
        };
        let Some(loan) = b
            .extra
            .get_mut("loans")
            .and_then(Value::as_array_mut)
            .and_then(|loans| loans.iter_mut().find(|l| l["accountId"] == claim.loan))
        else {
            continue;
        };
        let Some(minimum) = loan["monthlyPayment"].as_i64() else {
            continue;
        };
        let mut total = items
            .iter()
            .fold(claim.amount, |a, p| a.saturating_add(p.1));
        for (id, amount, waiver) in items {
            if *waiver == claim.waiver || claim.known.contains(id) || total <= minimum {
                continue;
            }
            if *waiver {
                if let Some(a) = loan
                    .get_mut("periodAdjustments")
                    .and_then(Value::as_array_mut)
                {
                    a.retain(|adj| adj["id"] != *id);
                    if a.is_empty() {
                        loan.as_object_mut().unwrap().remove("periodAdjustments");
                    }
                }
            } else {
                // Never remove a split or a payment also crediting another period.
                let Some(n) = b.transactions.iter().position(|t| {
                    t.id == *id
                        && t.amount.unsigned_abs() == amount.unsigned_abs()
                        && (t.transfer_account_id.as_ref() == Some(&claim.loan)
                            || t.account_id == claim.loan)
                }) else {
                    continue;
                };
                b.transactions.remove(n);
                changed = true;
            }
            total = total.saturating_sub(*amount);
            displaced.insert((id.clone(), "installment"));
        }
    }
    changed
}
