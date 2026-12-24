//! Savings stay on budget. Settings describe estimates and category links, never
//! balances. Only a real cash credit (new or matched) can be reported as earned.
use crate::deposits::{
    cash, day, money, optional,
    report::{includes, month_range, today},
    text,
};
use crate::{calendar, domain::*, ledger};
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
mod forecast;
mod report;
mod views;
pub(crate) use forecast::project;
pub use forecast::Estimate;
pub use report::{csv, report};
pub use views::{form, page};
#[cfg(test)]
mod tests;

pub const KEY: &str = "savingsPlans";
const LINK:&str="This interest credit changed. Unlink it in Savings before editing its date, amount, category or receiving account.";
const STALE: &str = "The savings account changed. Review it again.";
pub fn is_account(a: &Account) -> bool {
    a.kind == AccountKind::Cash && a.on_budget() && crate::accounts::account_type(a, 0) == "savings"
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Plan {
    id: String,
    #[serde(default)]
    terms: Vec<Terms>,
    #[serde(default)]
    goals: Vec<Goal>,
    #[serde(default)]
    credits: Vec<Credit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    carry: Option<forecast::Accrual>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Terms {
    // Effective day is the stable key. Rates use millionths of principal
    // (four fractional places of the quoted annual percentage).
    id: String,
    rate_ppm: i64,
    method: String,
    frequency: u32,
    pay_day: u32,
    destination: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Goal {
    id: String,
    target: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credit {
    id: String,
    transaction_id: String,
    date: String,
    destination: String,
    amount: i64,
}
impl Plan {
    fn terms_on(&self, d: &str) -> Option<&Terms> {
        let n = self.terms.partition_point(|t| t.id.as_str() <= d);
        n.checked_sub(1).map(|i| &self.terms[i])
    }
    fn revision(&self) -> String {
        crate::financial::operation_id(&json!(self))
    }
}
fn read(b: &Budget) -> Result<Vec<Plan>, String> {
    let Some(v) = b.extra.get(KEY) else {
        return Ok(vec![]);
    };
    let mut plans: Vec<Plan> =
        serde_json::from_value(v.clone()).map_err(|_| "Invalid savings settings.")?;
    for p in &mut plans {
        p.terms.sort_by(|a, b| a.id.cmp(&b.id));
        p.credits.sort_by(|a, b| a.id.cmp(&b.id));
    }
    Ok(plans)
}
fn save(b: &mut Budget, mut plans: Vec<Plan>) {
    plans.retain(|p| !p.goals.is_empty() || !p.credits.is_empty() || !p.terms.is_empty());
    if plans.is_empty() {
        b.extra.remove(KEY);
    } else {
        b.extra.insert(KEY.into(), json!(plans));
    }
}
pub(crate) fn interest_and_deposit_ids(b: &Budget) -> HashSet<String> {
    let mut ids = crate::deposits::profit_ids(b);
    for p in b
        .extra
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for c in p["credits"].as_array().into_iter().flatten() {
            if let Some(id) = c["transactionId"].as_str() {
                ids.insert(id.to_owned());
            }
        }
    }
    ids
}
fn eligible(x: &Transaction) -> bool {
    x.amount > 0
        && x.transfer_account_id.is_none()
        && !ledger::starting_balance(x)
        && x.splits.len() == 1
        && x.splits[0].category_id.is_none()
        && ledger::transfer(&x.splits[0]).is_none()
        && !["investment", "loanCharge", "reimbursementDeposit"]
            .iter()
            .any(|k| x.extra.contains_key(*k))
        && !x.splits[0].extra.contains_key("reimburses")
}
pub(crate) fn validate(b: &Budget) -> Result<(), String> {
    if !b.extra.contains_key(KEY) {
        return Ok(());
    }
    let plans = read(b)?;
    let accounts: HashMap<_, _> = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    let ledger: HashMap<_, _> = b.transactions.iter().map(|x| (x.id.as_str(), x)).collect();
    let mut claimed = crate::deposits::profit_ids(b);
    let mut ids = HashSet::new();
    let mut goals = HashSet::new();
    for p in &plans {
        if !ids.insert(&p.id) || !accounts.get(p.id.as_str()).is_some_and(|a| is_account(a)) {
            return Err(
                "Keep savings settings and interest history on their savings account.".into(),
            );
        }
        if let Some(c) = &p.carry {
            c.validate()?
        }
        let mut dates = HashSet::new();
        for t in &p.terms {
            if !dates.insert(&t.id)
                || day(&t.id).is_err()
                || !(0..=1000000).contains(&t.rate_ppm)
                || !matches!(t.method.as_str(), "daily365" | "daily360" | "minimum365")
                || !matches!(t.frequency, 1 | 3 | 6 | 12)
                || t.pay_day > 31
                || !valid_id(&t.destination)
            {
                return Err(
                    "Check the effective date, rate, calculation method and payment schedule."
                        .into(),
                );
            }
        }
        for g in &p.goals {
            if !valid_id(&g.id)
                || !goals.insert(&g.id)
                || g.target.is_some_and(|n| n <= 0 || !valid_money(n))
            {
                return Err(
                    "Link each category to one savings account and choose a positive goal amount."
                        .into(),
                );
            }
        }
        dates.clear();
        for c in &p.credits {
            let x = ledger.get(c.transaction_id.as_str()).ok_or(LINK)?;
            if !dates.insert(&c.id)
                || day(&c.id).is_err()
                || c.id > c.date
                || !claimed.insert(c.transaction_id.clone())
                || !eligible(x)
                || x.amount != c.amount
                || x.account_id != c.destination
                || x.date != c.date
                || !accounts
                    .get(c.destination.as_str())
                    .is_some_and(|a| a.kind == AccountKind::Cash && a.on_budget())
            {
                return Err(LINK.into());
            }
        }
    }
    Ok(())
}
fn rate(s: &str) -> Result<i64, String> {
    let raw: String = s
        .chars()
        .map(|c| match c {
            ',' | '٫' => '.',
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            c => c,
        })
        .collect();
    let (whole, frac) = raw.split_once('.').unwrap_or((&raw, ""));
    let err = "Enter an annual percentage from 0 to 100 with up to four decimal places.";
    if whole.is_empty()
        || frac.len() > 4
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return Err(err.into());
    }
    format!("{whole}{frac:0<4}")
        .parse::<i64>()
        .ok()
        .filter(|n| *n <= 1000000)
        .ok_or_else(|| err.into())
}
fn percent(ppm: i64) -> String {
    format!("{}.{:04}", ppm / 10000, ppm % 10000)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
fn credit(b: &mut Budget, plan: &mut Plan, p: &Value) -> Result<(), String> {
    let date = text(p, "date");
    let through = optional(p, "through").unwrap_or_else(|| date.into());
    if day(date)? > day(&calendar::local_today())? || day(&through)? > day(date)? {
        return Err("Use the posted date and the last day covered by that payment.".into());
    }
    if plan.credits.iter().any(|c| c.id == through) {
        return Err("Interest for this period is already recorded.".into());
    }
    let destination = optional(p, "destination")
        .or_else(|| plan.terms_on(&through).map(|t| t.destination.clone()))
        .unwrap_or_else(|| plan.id.clone());
    if !cash(b, &destination) {
        return Err("Choose an open savings or checking account.".into());
    }
    let amount = money(p, "amount")?
        .filter(|n| *n > 0)
        .ok_or("Enter the actual amount credited by the bank.")?;
    let tx = if let Some(id) = optional(p, "transactionId") {
        let x = b.transactions.iter().find(|x| x.id == id).ok_or(LINK)?;
        if !eligible(x) || x.date != date || x.account_id != destination || x.amount != amount {
            return Err(LINK.into());
        }
        id
    } else {
        let id = format!(
            "si-{}",
            crate::financial::operation_id(&json!([plan.id, through]))
        );
        let claimed = interest_and_deposit_ids(b);
        if b.transactions.iter().any(|x| {
            x.id == id
                || x.date == date
                    && x.account_id == destination
                    && x.amount == amount
                    && eligible(x)
                    && !claimed.contains(&x.id)
        }) {
            return Err("A credit with this date and amount already exists. Review it and match it before adding another.".into());
        }
        let account = b.accounts.iter().find(|a| a.id == plan.id).ok_or(STALE)?;
        let payee = interest_name(account);
        let split = crate::deposits::split(&id, amount, None, None, &payee);
        b.transactions.push(Transaction {
            id: id.clone(),
            account_id: destination.clone(),
            date: date.into(),
            amount,
            payee,
            memo: String::new(),
            status: Cleared::Uncleared,
            splits: vec![split],
            extra: Default::default(),
            transfer_account_id: None,
            transfer_status: None,
        });
        id
    };
    plan.credits.push(Credit {
        id: through,
        date: date.into(),
        destination,
        amount,
        transaction_id: tx,
    });
    plan.credits.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(())
}
fn interest_name(a: &Account) -> String {
    format!(
        "{} · {}",
        crate::deposits::views::l("Savings interest", "أرباح الادخار"),
        a.name
    )
    .chars()
    .take(200)
    .collect()
}
/// Runs inside the same command/undo boundary as all other register edits.
/// Matched statements remain unchanged, including clearance and bank metadata.
pub fn apply(b: &mut Budget, p: &Value) -> Result<(), String> {
    let account = text(p, "accountId");
    let mode = text(p, "mode");
    if !b.accounts.iter().any(|a| {
        a.id == account
            && is_account(a)
            && (!a.archived || matches!(mode, "unlinkCredit" | "unlinkGoal" | "removeRate"))
    }) {
        return Err("Choose a savings account.".into());
    }
    let mut plans = read(b)?;
    if !plans.iter().any(|v| v.id == account) {
        plans.push(Plan {
            id: account.into(),
            ..Default::default()
        })
    }
    let plan = plans.iter_mut().find(|v| v.id == account).ok_or(STALE)?;
    if optional(p, "revision").is_some_and(|r| r != plan.revision()) {
        return Err(STALE.into());
    }
    match mode {
        "configure" => {
            let date = text(p, "date");
            day(date)?;
            let destination = optional(p, "destination").unwrap_or_else(|| account.into());
            if !cash(b, &destination) {
                return Err("Choose an open receiving account.".into());
            }
            let terms = Terms {
                id: date.into(),
                destination,
                rate_ppm: rate(text(p, "rate"))?,
                method: optional(p, "method").unwrap_or_else(|| "daily365".into()),
                frequency: optional(p, "frequency")
                    .unwrap_or_else(|| "1".into())
                    .parse()
                    .map_err(|_| "Choose a payment frequency.")?,
                pay_day: optional(p, "payDay")
                    .unwrap_or_else(|| "0".into())
                    .parse()
                    .map_err(|_| "Choose a payment day.")?,
            };
            plan.terms.retain(|v| v.id != date);
            plan.terms.push(terms);
            plan.terms.sort_by(|a, b| a.id.cmp(&b.id));
        }
        "removeRate" => {
            let id = text(p, "id");
            plan.terms
                .remove(plan.terms.iter().position(|t| t.id == id).ok_or(STALE)?);
            if plan.terms.is_empty() {
                plan.carry = None;
            }
        }
        "goal" => {
            let id = text(p, "categoryId");
            if !b
                .categories
                .iter()
                .any(|v| v.id == id && v.payment_account().is_none() && v.eligible_for_attention())
            {
                return Err("Choose a current budget category.".into());
            }
            let target = money(p, "target")?;
            plan.goals.retain(|v| v.id != id);
            plan.goals.push(Goal {
                id: id.into(),
                target,
            });
        }
        "unlinkGoal" => {
            let id = text(p, "id");
            plan.goals
                .remove(plan.goals.iter().position(|t| t.id == id).ok_or(STALE)?);
        }
        "credit" => credit(b, plan, p)?,
        "unlinkCredit" => {
            let id = text(p, "id");
            plan.credits
                .remove(plan.credits.iter().position(|t| t.id == id).ok_or(STALE)?);
        }
        _ => return Err("Choose a savings action.".into()),
    }
    save(b, plans);
    validate(b)
}
pub(crate) fn fresh_start(source: &Budget, next: &mut Budget, as_of: &str) -> Result<(), String> {
    if !source.extra.contains_key(KEY) {
        return Ok(());
    }
    let mut plans = read(source)?;
    let kept: HashSet<_> = next.transactions.iter().map(|t| t.id.as_str()).collect();
    let accrued = forecast::historical(source, &plans, day(as_of)?)?;
    for plan in &mut plans {
        plan.carry = accrued.get(&plan.id).cloned();
        plan.credits
            .retain(|c| kept.contains(c.transaction_id.as_str()));
    }
    save(next, plans);
    Ok(())
}
