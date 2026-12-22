//! The setup walkthrough on a budget that exists: what the budget answers already (`status`,
//! `page`), what giving its money jobs would do (`plan`), and each step as edits to it
//! (`edits`). The apps keep the screens, and what the person chose about the walkthrough itself
//! on the device: whether the setup card shows, and the last step's choice.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{chosen, AccountAnswer, AmountAnswer, CARD_PAYMENTS};
use crate::accounts;
use crate::budget_templates;
use crate::budgets::new_id;
use crate::domain::{self, valid_month, AccountKind, Budget, Category};
use crate::i18n::{tr, tr_in, Language};
use crate::{category_replace, quick_assign, t, workflows};

// ---------- What is left to set up ----------

/// What the device knows of the walkthrough, with Unassigned as Budget shows it.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Known {
    pub unassigned: i64,
    /// The money was given jobs in the walkthrough: what comes in later doesn't bring that step back.
    pub assigned: bool,
    /// How the budget is kept up to date was chosen on the last step.
    pub kept: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The steps the budget doesn't answer yet, in order: no accounts (1), no categories of its
    /// own (2), no targets (3), money still unassigned (4), no way chosen to keep it up to date (5).
    pub left: Vec<u8>,
    /// Setup can be offered at all: a sample or an import was set up somewhere else.
    pub offered: bool,
    /// A budget the device knows nothing about yet is taken into setup: it isn't in use
    /// (nothing spent or received in it) and lacks one of the first four steps. What made it
    /// doesn't matter: a new budget, another device, or a start that was left.
    pub take_in: bool,
}

pub fn status(b: &Budget, known: Known) -> Status {
    let own: Vec<&Category> = own(b).collect();
    let answered = [
        !b.accounts.is_empty(),
        !own.is_empty(),
        own.iter().any(|c| c.target > 0 || has_goal(c)),
        known.unassigned <= 0 || known.assigned,
        known.kept,
    ];
    let left: Vec<u8> = (1..).zip(answered).filter(|(_, done)| !done).map(|(step, _)| step).collect();
    let said = |key: &str| b.extra.get(key).is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false)));
    let offered = !["sample", "importedFrom", "ynabPlanId"].into_iter().any(said);
    let take_in = offered && b.transactions.is_empty()
        && (left.iter().any(|step| *step < 4) || known.unassigned > 0);
    Status { left, offered, take_in }
}

/// Categories that are the person's own: every one but a card's payment category.
fn own(b: &Budget) -> impl Iterator<Item = &Category> {
    b.categories.iter().filter(|c| c.payment_account().is_none())
}
fn has_goal(c: &Category) -> bool {
    c.extra.get("goal").is_some_and(|goal| !goal.is_null())
}

// ---------- What the steps show of an open budget ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// Its open accounts with money in the budget.
    pub accounts: Vec<PageAccount>,
    /// Its own categories by group, as Budget lists them, without hidden ones.
    pub groups: Vec<PageGroup>,
    /// The income expected each month; 0 for none.
    pub expected_income: i64,
}
#[derive(Debug, Serialize)]
pub struct PageAccount {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Owed rather than had.
    pub card: bool,
    pub balance: i64,
}
#[derive(Debug, Serialize)]
pub struct PageGroup {
    pub name: String,
    pub categories: Vec<PageCategory>,
}
#[derive(Debug, Serialize)]
pub struct PageCategory {
    pub id: String,
    pub name: String,
    /// Nothing uses it yet, so it can still be left out (`category_replace`, check A14).
    pub unused: bool,
    /// It takes a plain amount a month. One with a target of another kind keeps it: the target
    /// editor sets those.
    pub plain: bool,
    /// That amount; 0 for none.
    pub target: i64,
}

pub fn page(b: &Budget) -> Result<Page, String> {
    let balances = accounts::balances(b)?;
    Ok(Page {
        accounts: b.accounts.iter().filter(|a| !a.archived && a.kind != AccountKind::Tracking).map(|a| {
            let balance = balances.get(&a.id).copied().unwrap_or(a.opening_balance);
            PageAccount {
                id: a.id.clone(),
                name: a.name.clone(),
                kind: accounts::account_type(a, balance),
                card: a.kind == AccountKind::Credit,
                balance,
            }
        }).collect(),
        groups: grouped(b).into_iter().map(|(name, categories)| PageGroup {
            name,
            categories: categories.into_iter().filter(|c| c.payment_account().is_none() && !c.hidden()).map(|c| PageCategory {
                id: c.id.clone(),
                name: c.name.clone(),
                unused: category_replace::unused(b, &c.id),
                plain: !has_goal(c),
                target: c.target,
            }).collect(),
        }).filter(|group| !group.categories.is_empty()).collect(),
        expected_income: b.extra.get("expectedIncome").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// The budget's groups in order, each with its categories in theirs.
fn grouped(b: &Budget) -> Vec<(String, Vec<&Category>)> {
    let order: Vec<&str> = b.extra.get("categoryOrder").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let mut categories: Vec<&Category> = b.categories.iter().collect();
    categories.sort_by_key(|c| order.iter().position(|id| *id == c.id).unwrap_or(order.len()));
    workflows::full_group_order(b).into_iter().map(|name| {
        let inside = categories.iter().filter(|c| c.group == name).copied().collect();
        (name, inside)
    }).collect()
}

// ---------- Giving the money its jobs ----------

/// What "Assign it" would do in a month: Quick assign's Underfunded for every category, from the
/// money there is, beside what the month asks for.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// Unassigned now.
    pub have: i64,
    /// What it assigns in all, and what that leaves.
    pub total: i64,
    pub left: i64,
    /// How far the month's own categories fall short of what they cost. Categories are funded
    /// before cards, so a card going short isn't the month costing too much.
    pub short: i64,
    /// The cards money is set aside for or owed on: how many, and the name when it's one.
    pub cards: usize,
    pub card: Option<String>,
    /// Set aside for them, owed on them, and how much of that has to wait.
    pub to_cards: i64,
    pub owed: i64,
    pub cards_short: i64,
    /// Where what's left can go instead of waiting: the budget's Emergency fund, when
    /// everything is covered and something is left.
    pub spare: Option<Spare>,
    /// The categories it funds, by group in the budget's order.
    pub groups: Vec<PlanGroup>,
}
#[derive(Debug, Serialize)]
pub struct Spare {
    pub id: String,
    pub name: String,
    /// Its Assigned once the rest of the plan is in, which what's left is added to.
    pub assigned: i64,
}
#[derive(Debug, Serialize)]
pub struct PlanGroup {
    pub name: String,
    pub amount: i64,
    pub categories: Vec<PlanCategory>,
}
#[derive(Debug, Serialize)]
pub struct PlanCategory {
    pub id: String,
    pub name: String,
    pub amount: i64,
}

pub fn plan(b: &Budget, month: &str) -> Result<Plan, String> {
    if !valid_month(month) {
        return Err(t!("Invalid calculation reference month."));
    }
    domain::validate(b)?;
    let ids: Vec<&str> = b.categories.iter().map(|c| c.id.as_str()).collect();
    let underfunded = |limit: bool| quick_assign::auto_assign_preview(b, &json!({
        "month": month, "mode": "underfunded", "categories": ids, "limitToAvailable": limit, "asOfMonth": month,
    }));
    let (have, within, wanted) = if ids.is_empty() {
        (domain::calculate(b, month)?.ready_to_assign, vec![], vec![])
    } else {
        let within = underfunded(true)?;
        (within.unassigned_before, within.changes, underfunded(false)?.changes)
    };
    let gets = |changes: &[quick_assign::CategoryChange], id: &str| changes.iter().find(|c| c.id == id).map_or(0, |c| c.after - c.before);

    let (mut total, mut short, mut to_cards, mut owed, mut cards) = (0, 0, 0, 0, vec![]);
    let mut groups = vec![];
    for (name, categories) in grouped(b) {
        let mut funded = vec![];
        for c in categories {
            let (amount, wants) = (gets(&within, &c.id), gets(&wanted, &c.id));
            if amount == 0 && wants == 0 {
                continue;
            }
            total += amount;
            if c.payment_account().is_some() {
                cards.push(c.name.clone());
                to_cards += amount;
                owed += wants.max(amount);
            } else {
                short += (wants - amount).max(0);
            }
            if amount > 0 {
                funded.push(PlanCategory { id: c.id.clone(), name: c.name.clone(), amount });
            }
        }
        if !funded.is_empty() {
            groups.push(PlanGroup { name, amount: funded.iter().map(|c| c.amount).sum(), categories: funded });
        }
    }
    let (left, cards_short) = (have - total, owed - to_cards);
    Ok(Plan {
        have,
        total,
        left,
        short,
        card: match cards.as_slice() { [one] => Some(one.clone()), _ => None },
        cards: cards.len(),
        to_cards,
        owed,
        cards_short,
        spare: spare(b).filter(|_| left > 0 && short <= 0 && cards_short <= 0).map(|c| {
            let now = b.assignments.iter().find(|a| a.month == month && a.category_id == c.id).map_or(0, |a| a.amount);
            Spare { id: c.id.clone(), name: c.name.clone(), assigned: now + gets(&within, &c.id) }
        }),
        groups,
    })
}

/// The category leftover money is offered to: Emergency fund, by the name any language's template
/// gives it (budget_templates.rs), since the budget may have been made in another one.
fn spare(b: &Budget) -> Option<&Category> {
    const ENGLISH: &str = "Emergency fund";
    own(b).find(|c| !c.hidden() && (c.name == ENGLISH || Language::ALL_TRANSLATED.iter().any(|language| tr_in(*language, ENGLISH) == c.name)))
}

// ---------- Each step as edits ----------

/// One step's answers, in the shapes `super::Answers` takes them. Amounts are by category id.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "step", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Step {
    /// Accounts to add.
    Accounts { accounts: Vec<AccountAnswer> },
    /// Categories to add, from a template (a budget without any of its own) and by name, and
    /// unused ones to leave out.
    Categories {
        #[serde(default)]
        template: Option<String>,
        #[serde(default)]
        left_out: Vec<String>,
        #[serde(default)]
        added: Vec<String>,
        #[serde(default)]
        removed: Vec<String>,
    },
    /// What a month costs: every category listed, with 0 for no amount, and the income expected.
    Amounts {
        amounts: Vec<AmountAnswer>,
        #[serde(default)]
        expected_income: i64,
    },
    /// "Assign it", with what's left put in the plan's `spare` when that was asked for.
    Assign {
        month: String,
        #[serde(default)]
        to_spare: bool,
    },
}

/// An edit's step, as `edit_budget` takes it.
#[derive(Debug, Serialize)]
pub struct Edit {
    pub method: &'static str,
    pub params: Value,
}
fn workflow(action: Value) -> Edit {
    Edit { method: "workflow", params: json!({"action": action}) }
}

/// The edits a step's answers make to an open budget, to save together as one change; none when
/// the budget says so already.
pub fn edits(b: &Budget, step: &Step) -> Result<Vec<Edit>, String> {
    match step {
        Step::Accounts { accounts } => Ok(accounts.iter().filter(|a| !a.name.trim().is_empty()).map(|a| {
            // Without a mode, a card's balance is what is owed, as `super::assemble` reads it.
            let mode = a.balance_mode.map_or_else(|| json!(if a.kind == super::AccountType::CreditCard { "owed" } else { "signed" }), |mode| json!(mode));
            Edit {
                method: "accountCreate",
                params: json!({"id": new_id(), "name": a.name.trim(), "accountType": a.kind.key(), "balance": a.balance, "balanceMode": mode}),
            }
        }).collect()),
        Step::Categories { template, left_out, added, removed } => {
            let new = chosen(template.as_deref(), left_out, added, &budget_templates::list(), tr("Other"))?;
            let leaving: Vec<&Category> = own(b).filter(|c| removed.contains(&c.id) && category_replace::unused(b, &c.id)).collect();
            let mut out: Vec<Edit> = leaving.iter().map(|c| workflow(json!({"type": "deleteCategory", "id": c.id}))).collect();
            // A group left with nothing in it goes too, unless a new category is about to fill it.
            for name in workflows::full_group_order(b) {
                let mut inside = b.categories.iter().filter(|c| c.group == name).peekable();
                if inside.peek().is_some() && inside.all(|c| leaving.iter().any(|gone| gone.id == c.id)) && !new.iter().any(|c| c.group == name) {
                    out.push(workflow(json!({"type": "deleteGroup", "name": name})));
                }
            }
            out.extend(new.iter().map(|c| workflow(json!({"type": "saveCategory", "id": new_id(), "name": c.name, "group": c.group}))));
            // The person's own groups come first: card payments that led only because the card
            // was added before any category go last.
            if new.iter().any(|c| c.group != CARD_PAYMENTS) && !own(b).any(|c| c.group != CARD_PAYMENTS) && b.categories.iter().any(|c| c.group == CARD_PAYMENTS) {
                let mut groups: Vec<&str> = vec![];
                for c in &new {
                    if !groups.contains(&c.group.as_str()) { groups.push(&c.group); }
                }
                out.push(workflow(json!({"type": "arrangeCategories", "groups": groups.iter().map(|name| json!({"name": name, "categories": []})).collect::<Vec<_>>()})));
            }
            Ok(out)
        }
        Step::Amounts { amounts, expected_income } => {
            let mut out = vec![];
            for answer in amounts {
                let Some(c) = own(b).find(|c| c.id == answer.category && !has_goal(c)) else { continue };
                let target = answer.monthly();
                if target == c.target { continue; }
                out.push(workflow(if target > 0 {
                    json!({"type": "setTarget", "categoryId": c.id, "target": target})
                } else {
                    json!({"type": "removeTarget", "categoryId": c.id})
                }));
            }
            let income = (*expected_income).max(0);
            if b.extra.get("expectedIncome").and_then(Value::as_i64).unwrap_or(0) != income {
                out.push(workflow(json!({"type": "setExpectedIncome", "amount": (income > 0).then_some(income)})));
            }
            Ok(out)
        }
        Step::Assign { month, to_spare } => {
            let plan = plan(b, month)?;
            let mut out = vec![];
            if plan.total != 0 {
                let ids: Vec<&str> = b.categories.iter().map(|c| c.id.as_str()).collect();
                out.push(workflow(json!({
                    "type": "autoAssign", "month": month, "mode": "underfunded", "categories": ids,
                    "limitToAvailable": true, "expectedAsOfMonth": month,
                })));
            }
            if let Some(spare) = plan.spare.filter(|_| *to_spare) {
                out.push(workflow(json!({"type": "assignAmount", "month": month, "categoryId": spare.id, "amount": spare.assigned + plan.left})));
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests;
