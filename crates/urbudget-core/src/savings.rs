//! Savings stay on budget. Settings describe estimates and category links, never
//! balances. Only a real cash credit (new or matched) can be reported as earned.
use crate::deposits::{
    cash, day, money, optional,
    report::{includes, month_range, today},
    text,
};
use crate::{calendar, domain::*, i18n::tr, ledger, t};
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
mod forecast;
mod report;
mod views;
pub(crate) use forecast::{closed_payouts, project, unmatched_interest};
pub use forecast::Estimate;
pub use report::{csv, report};
pub use views::form;
#[cfg(test)]
mod tests;

pub const KEY: &str = "savingsPlans";
fn link_changed() -> String {
    t!("This interest credit changed. Unlink it in Savings before editing its date, amount, category or receiving account.")
}
fn stale() -> String {
    t!("The savings account changed. Review it again.")
}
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
        serde_json::from_value(v.clone()).map_err(|_| t!("Invalid savings settings."))?;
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
/// The income that isn't part of what the budget usually earns: certificates' profit and savings
/// interest, matched or not, which are forecast from their own rates.
pub(crate) fn income_apart(b: &Budget) -> HashSet<String> {
    let mut ids = interest_and_deposit_ids(b);
    ids.extend(unmatched_interest(b).unwrap_or_default());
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
                t!("Keep savings settings and interest history on their savings account."),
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
                return Err(t!(
                    "Check the effective date, rate, calculation method and payment schedule."
                ));
            }
        }
        for g in &p.goals {
            if !valid_id(&g.id)
                || !goals.insert(&g.id)
                || g.target.is_some_and(|n| n <= 0 || !valid_money(n))
            {
                return Err(t!(
                    "Link each category to one savings account and choose a positive goal amount."
                ));
            }
        }
        dates.clear();
        for c in &p.credits {
            let x = ledger.get(c.transaction_id.as_str()).ok_or_else(link_changed)?;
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
                return Err(link_changed());
            }
        }
    }
    Ok(())
}
/// A yearly percentage as typed, in millionths: up to four decimals, in any of the digits the apps show.
pub(crate) fn rate(s: &str) -> Result<i64, String> {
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
    let err = || t!("Enter an annual percentage from 0 to 100 with up to four decimal places.");
    if whole.is_empty()
        || frac.len() > 4
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return Err(err());
    }
    format!("{whole}{frac:0<4}")
        .parse::<i64>()
        .ok()
        .filter(|n| *n <= 1000000)
        .ok_or_else(err)
}
pub(crate) fn percent(ppm: i64) -> String {
    format!("{}.{:04}", ppm / 10000, ppm % 10000)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
fn credit(b: &mut Budget, plan: &mut Plan, p: &Value) -> Result<(), String> {
    let date = text(p, "date");
    let through = optional(p, "through").unwrap_or_else(|| date.into());
    if day(date)? > day(&calendar::local_today())? || day(&through)? > day(date)? {
        return Err(t!("Use the posted date and the last day covered by that payment."));
    }
    if plan.credits.iter().any(|c| c.id == through) {
        return Err(t!("Interest for this period is already recorded."));
    }
    let destination = optional(p, "destination")
        .or_else(|| plan.terms_on(&through).map(|t| t.destination.clone()))
        .unwrap_or_else(|| plan.id.clone());
    if !cash(b, &destination) {
        return Err(t!("Choose an open savings or checking account."));
    }
    let amount = money(p, "amount")?
        .filter(|n| *n > 0)
        .ok_or_else(|| t!("Enter the actual amount credited by the bank."))?;
    let tx = if let Some(id) = optional(p, "transactionId") {
        let x = b.transactions.iter().find(|x| x.id == id).ok_or_else(link_changed)?;
        if !eligible(x) || x.date != date || x.account_id != destination || x.amount != amount {
            return Err(link_changed());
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
            return Err(t!("A credit with this date and amount already exists. Review it and match it before adding another."));
        }
        let account = b.accounts.iter().find(|a| a.id == plan.id).ok_or_else(stale)?;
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
/// The savings goals set on a category.
pub(crate) fn category_usage(b: &Budget, id: &str) -> usize {
    b.extra.get(KEY).and_then(Value::as_array).into_iter().flatten()
        .flat_map(|p| p["goals"].as_array().into_iter().flatten()).filter(|g| g["id"] == id).count()
}
/// Its goals go to `replacement` with its money, amount included, unless that one has a goal of its
/// own, which stays as it is. Money that goes to Unassigned has no goal.
pub(crate) fn replace_category(b: &mut Budget, id: &str, replacement: Option<&str>) -> Result<(), String> {
    let mut plans = read(b)?;
    let to = replacement.filter(|to| !plans.iter().any(|p| p.goals.iter().any(|g| g.id == *to)));
    for p in &mut plans {
        match to {
            Some(to) => p.goals.iter_mut().filter(|g| g.id == id).for_each(|g| g.id = to.to_owned()),
            None => p.goals.retain(|g| g.id != id),
        }
    }
    save(b, plans);
    Ok(())
}
/// The savings account whose interest is paid into another account, `account`, by its name.
pub(crate) fn paying_into(b: &Budget, account: &str) -> Result<Option<String>, String> {
    Ok(read(b)?.iter().filter(|p| p.id != account && p.terms.last().is_some_and(|t| t.destination == account && t.rate_ppm > 0))
        .find_map(|p| b.accounts.iter().find(|a| a.id == p.id && !a.archived)).map(|a| a.name.clone()))
}
/// Drops an account's goals whose category is gone, which a version before this one left behind
/// when it was deleted: nothing shows them, and they'd keep the account from changing its type.
pub(crate) fn drop_gone_goals(b: &mut Budget, account: &str) -> Result<(), String> {
    let mut plans = read(b)?;
    let Some(p) = plans.iter_mut().find(|p| p.id == account) else { return Ok(()) };
    let all = p.goals.len();
    p.goals.retain(|g| b.categories.iter().any(|c| c.id == g.id));
    if p.goals.len() < all { save(b, plans); }
    Ok(())
}
fn interest_name(a: &Account) -> String {
    format!(
        "{} · {}",
        tr("Savings interest"),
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
        return Err(t!("Choose a savings account."));
    }
    let mut plans = read(b)?;
    if !plans.iter().any(|v| v.id == account) {
        plans.push(Plan {
            id: account.into(),
            ..Default::default()
        })
    }
    let plan = plans.iter_mut().find(|v| v.id == account).ok_or_else(stale)?;
    if optional(p, "revision").is_some_and(|r| r != plan.revision()) {
        return Err(stale());
    }
    match mode {
        "configure" => {
            let date = text(p, "date");
            day(date)?;
            let destination = optional(p, "destination").unwrap_or_else(|| account.into());
            if !cash(b, &destination) {
                return Err(t!("Choose an open receiving account."));
            }
            let terms = Terms {
                id: date.into(),
                destination,
                rate_ppm: rate(text(p, "rate"))?,
                method: optional(p, "method").unwrap_or_else(|| "daily365".into()),
                frequency: optional(p, "frequency")
                    .unwrap_or_else(|| "1".into())
                    .parse()
                    .map_err(|_| t!("Choose a payment frequency."))?,
                pay_day: optional(p, "payDay")
                    .unwrap_or_else(|| "0".into())
                    .parse()
                    .map_err(|_| t!("Choose a payment day."))?,
            };
            plan.terms.retain(|v| v.id != date);
            plan.terms.push(terms);
            plan.terms.sort_by(|a, b| a.id.cmp(&b.id));
        }
        "removeRate" => {
            let id = text(p, "id");
            plan.terms
                .remove(plan.terms.iter().position(|t| t.id == id).ok_or_else(stale)?);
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
                return Err(t!("Choose a current budget category."));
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
                .remove(plan.goals.iter().position(|t| t.id == id).ok_or_else(stale)?);
        }
        "credit" => credit(b, plan, p)?,
        "unlinkCredit" => {
            let id = text(p, "id");
            plan.credits
                .remove(plan.credits.iter().position(|t| t.id == id).ok_or_else(stale)?);
        }
        _ => return Err(t!("Choose a savings action.")),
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
