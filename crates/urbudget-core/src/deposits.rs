//! Term deposits are agreements backed by regular ledger entries. Only actual
//! transactions affect balances. A rollover links two terms and never invents
//! an intervening transfer through checking.
use crate::{budgets::new_id, domain::*, i18n::tr, ledger, t};
use chrono::{Months, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
pub(crate) mod views;
pub use views::{form, reclassification};
pub(crate) mod report;
pub(crate) use report::forecast_events;
pub use report::report;
#[cfg(test)]
mod tests;

mod budgeting;
pub(crate) use budgeting::{category_usage, move_finer_rates, replace_category};
pub mod liquidity;
pub const KEY: &str = "termDeposits";
pub fn budget_label(included: bool) -> &'static str {
    if included {
        tr("On budget · Locked")
    } else {
        tr("Off budget · Locked")
    }
}
pub fn is_account(a: &Account) -> bool {
    a.kind == AccountKind::Tracking
        && a.extra.get("accountType").and_then(Value::as_str) == Some("termDeposit")
}
pub fn has_open(extra: &Map<String, Value>, account: &str) -> bool {
    extra
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|d| d["accountId"] == account && d["closed"].is_null())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Term {
    id: String,
    account_id: String,
    reference: String,
    start: String,
    maturity: String,
    principal: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profit_destination: Option<String>,
    destination: String,
    category_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    links: Vec<budgeting::Link>,
    plan: String,
    // A quoted amount for the term, or simple annual rate in basis points (actual/365).
    quoted: Option<i64>,
    rate: Option<i64>,
    // The same rate in millionths where the bank quotes more than two decimals (4.125%). `rate`
    // stays its nearest basis point, all an earlier version reads; one that changed `rate` since
    // drops this or leaves it apart, and `rate` is right again (`rate_ppm`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate_ppm: Option<i64>,
    interval: u32,
    funding_id: Option<String>,
    previous_id: Option<String>,
    closed: Option<String>,
    #[serde(default)]
    paid_before: i64,
    #[serde(default)]
    payments: Vec<Payment>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payment {
    id: String,
    date: String,
    mode: String,
    principal: i64,
    profit: i64,
    fee: i64,
    destination: String,
    transaction_id: Option<String>,
    legs: Vec<String>,
}
impl Term {
    fn profit_account(&self) -> &str {
        self.profit_destination
            .as_deref()
            .unwrap_or(&self.destination)
    }
    fn receipts(&self, date: &str, profit: i64, cash: i64) -> Vec<(&str, i64, i64)> {
        let principal = if date == self.maturity && self.plan == "redeem" {
            self.remaining()
        } else {
            0
        };
        if cash <= 0 {
            return Vec::new();
        }
        if principal == 0 {
            return vec![(self.profit_account(), cash, cash)];
        }
        if profit == 0 || self.profit_account() == self.destination {
            return vec![(&self.destination, cash, profit)];
        }
        vec![
            (&self.destination, principal, 0),
            (self.profit_account(), profit, profit),
        ]
    }
    fn remaining(&self) -> i64 {
        self.principal - self.payments.iter().map(|p| p.principal).sum::<i64>()
    }
    fn paid(&self) -> i64 {
        self.paid_before + self.payments.iter().map(|p| p.profit).sum::<i64>()
    }
    fn rate_ppm(&self) -> Option<i64> {
        let rate = self.rate?;
        Some(self.rate_ppm.filter(|ppm| basis_points(*ppm) == rate).unwrap_or(rate * 100))
    }
    /// The whole term's profit: as quoted, or at its rate on the principal that was there each day.
    /// A withdrawal before maturity stops earning from its day on.
    fn estimate(&self) -> Option<i64> {
        self.quoted.or_else(|| {
            let (mut from, end) = (day(&self.start).ok()?, day(&self.maturity).ok()?);
            let (mut left, mut earning) = (self.principal, 0i128);
            for p in self.payments.iter().filter(|p| p.mode == "partial") {
                let on = day(&p.date).ok()?.clamp(from, end);
                earning += i128::from(left) * i128::from((on - from).num_days());
                left -= p.principal;
                from = on;
            }
            earning += i128::from(left) * i128::from((end - from).num_days());
            earned(earning, self.rate_ppm()?)
        })
    }
    fn outstanding(&self) -> Option<i64> {
        self.estimate().map(|v| (v - self.paid()).max(0))
    }
    /// When as long a term as this one, begun on `from`, matures: the same day some months on where
    /// this one ran in whole months.
    fn matures_from(&self, from: &str) -> Option<String> {
        let (start, end, from) = (day(&self.start).ok()?, day(&self.maturity).ok()?, day(from).ok()?);
        let months = (1..=1200).find(|&n| start.checked_add_months(Months::new(n)).is_none_or(|d| d >= end))?;
        let next = if start.checked_add_months(Months::new(months)) == Some(end) {
            from.checked_add_months(Months::new(months))?
        } else {
            from.checked_add_signed(end - start)?
        };
        Some(next.to_string())
    }
    fn pending(&self) -> bool {
        self.closed.is_none()
    }
    fn projections(&self) -> Vec<(String, i64, i64)> {
        if !self.pending() {
            return vec![];
        }
        let mut dates = vec![];
        if self.interval > 0 {
            let start = day(&self.start).unwrap();
            for i in 1..=1200 {
                let Some(d) = start.checked_add_months(Months::new(self.interval * i)) else {
                    break;
                };
                if d.to_string() >= self.maturity {
                    break;
                }
                dates.push(d.to_string());
            }
        }
        let total = self.estimate().unwrap_or(0);
        self.settle_dates(&mut dates, total);
        dates.push(self.maturity.clone());
        // What is still to come, evenly over the dates it's still to come on.
        let n = dates.len() as i128;
        let left = (total - self.paid()).max(0);
        let mut given = 0;
        let mut rows = vec![];
        for (i, date) in dates.into_iter().enumerate() {
            let last = date == self.maturity;
            let target = (left as i128 * (i as i128 + 1) / n) as i64;
            let profit = target - given;
            given = target;
            let cash = if last {
                match self.plan.as_str() {
                    "redeem" => self.remaining() + profit,
                    "renewPrincipal" => profit,
                    _ => 0,
                }
            } else {
                profit
            };
            if last || profit > 0 {
                rows.push((date, profit, cash))
            }
        }
        rows
    }
    /// Match credits against the original calendar. Splitting one month's payment into
    /// several credits must not make the next credit settle an older, missed month.
    fn settle_dates(&self, dates: &mut Vec<String>, total: i64) {
        const EARLY: i64 = 7;
        if dates.is_empty() {
            return;
        }
        let periods = dates.len() as i128 + 1; // Includes the final payment at maturity.
        let shares = |paid: i128| {
            let total = i128::from(total);
            if total <= 0 { 0 } else { ((2 * paid * periods + total) / (2 * total)).min(periods) as usize }
        };
        let before = shares(i128::from(self.paid_before)).min(dates.len());
        dates.drain(..before);
        if dates.is_empty() {
            return;
        }
        // Slot zero holds credits before the first due date. The other slots are
        // numbered by how many payments have come due, allowing a week for early credits.
        let mut credits = vec![(0i128, false); dates.len() + 1];
        for payment in self.payments.iter().filter(|p| p.profit > 0) {
            let Ok(on) = day(&payment.date) else { continue };
            let by = on + chrono::Duration::days(EARLY);
            let period = dates.partition_point(|d| day(d).is_ok_and(|due| due <= by));
            credits[period].0 += i128::from(payment.profit);
            credits[period].1 |= payment.mode == "payout";
        }

        // A regular payout settles its own date even for a short month. Only a
        // combined amount covering multiple periods also settles earlier arrears.
        // Early and withdrawal credits count by amount alone.
        let prepaid = shares(credits[0].0);
        let mut outstanding = Vec::with_capacity(dates.len());
        for (i, date) in dates.drain(..).enumerate() {
            if i < prepaid {
                continue;
            }
            outstanding.push(date);
            let (paid, payout) = credits[i + 1];
            let settled = shares(paid).max(usize::from(payout));
            outstanding.truncate(outstanding.len().saturating_sub(settled));
        }
        *dates = outstanding;
    }
}
/// The nearest basis point to a rate in millionths.
fn basis_points(ppm: i64) -> i64 {
    (ppm + 50) / 100
}
/// Simple interest (actual/365) on cents times days, at a rate in millionths.
fn earned(cent_days: i128, ppm: i64) -> Option<i64> {
    const YEAR: i128 = 365_000_000;
    i64::try_from((cent_days * i128::from(ppm) + YEAR / 2) / YEAR).ok().filter(|&n| valid_money(n))
}
pub(crate) fn day(s: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|_| valid_date(s))
        .ok_or_else(|| t!("Enter a date as YYYY-MM-DD."))
}
fn terms(b: &Budget) -> Result<Vec<Term>, String> {
    match b.extra.get(KEY) {
        Some(v) => {
            serde_json::from_value(v.clone()).map_err(|_| t!("Cannot read term deposits."))
        }
        None => Ok(vec![]),
    }
}
fn save(b: &mut Budget, rows: &[Term]) {
    b.extra.insert(KEY.into(), json!(rows));
}
pub(crate) fn profit_ids(b: &Budget) -> HashSet<String> {
    b.extra
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|t| t["payments"].as_array().into_iter().flatten())
        .filter(|p| p["profit"].as_i64().unwrap_or(0) > 0)
        .filter_map(|p| p["transactionId"].as_str().map(str::to_owned))
        .collect()
}
pub(crate) fn text<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or_default().trim()
}
pub(crate) fn optional(p: &Value, k: &str) -> Option<String> {
    Some(text(p, k))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}
pub(crate) fn money(p: &Value, key: &str) -> Result<Option<i64>, String> {
    if p[key].is_null() || p[key] == "" {
        return Ok(None);
    }
    // Commands use decimal strings, never binary floats.
    let raw: String = text(p, key)
        .chars()
        .filter(|&c| c != '٬')
        .map(|c| match c {
            '٫' | ',' => '.',
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            c => c,
        })
        .collect();
    let (whole, frac) = raw.split_once('.').unwrap_or((&raw, ""));
    if frac.len() > 2
        || whole.is_empty()
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return Err(t!("Enter an amount with up to two decimal places."));
    }
    format!("{whole}{frac:0<2}")
        .parse::<i64>()
        .ok()
        .filter(|&v| valid_money(v))
        .map(Some)
        .ok_or_else(|| t!("Invalid amount."))
}
pub(crate) fn cash(b: &Budget, id: &str) -> bool {
    b.accounts
        .iter()
        .any(|a| a.id == id && a.kind == AccountKind::Cash && a.on_budget() && !a.archived)
}
pub(crate) fn category(b: &Budget, id: &Option<String>) -> bool {
    id.as_ref().is_none_or(|id| {
        b.categories
            .iter()
            .any(|c| c.id == *id && c.payment_account().is_none())
    })
}
fn validate_terms(t: &Term) -> Result<(), String> {
    let duration = (day(&t.maturity)? - day(&t.start)?).num_days();
    if !valid_id(&t.id)
        || t.reference.trim().is_empty()
        || t.reference.len() > 64
        || duration <= 0
        || duration > 36525
        || !valid_money(t.principal)
        || t.principal <= 0
        || !matches!(t.interval, 0 | 1 | 3 | 6 | 12)
        || !matches!(
            t.plan.as_str(),
            "redeem" | "renewPrincipal" | "renewAll" | "review"
        )
        || t.rate.is_some_and(|r| !(0..=10000).contains(&r))
        || t.quoted.is_some_and(|v| v < 0 || !valid_money(v))
        || t.paid_before < 0
        || !valid_money(t.paid_before)
        || t.rate_ppm.is_some_and(|r| !(0..=1_000_000).contains(&r))
        || t.quoted.is_none()
            && t.rate_ppm().is_some_and(|r| earned(i128::from(t.principal) * i128::from(duration), r).is_none())
    {
        return Err(t!("Check the reference, dates, principal, annual rate and payout terms."));
    }
    Ok(())
}
fn link_error() -> String {
    t!("A linked deposit transaction changed. Undo or reverse the certificate event before changing its amounts, accounts or date.")
}
fn validate_payment(t: &Term, p: &Payment, x: &Transaction) -> bool {
    let retained = p.mode == "renewAll";
    let expected = if retained {
        &t.account_id
    } else {
        &p.destination
    };
    if x.account_id != *expected
        || x.date != p.date
        || p.legs.is_empty()
        || x.transfer_account_id.is_some()
    {
        return false;
    }
    let mut totals = (0, 0, 0);
    for s in &x.splits {
        let Some(id) = s.extra.get("legId").and_then(Value::as_str) else {
            return false;
        };
        if !p.legs.iter().any(|l| l == id) {
            continue;
        }
        match ledger::transfer(s) {
            Some(a) if a == t.account_id && s.amount > 0 => totals.0 += s.amount,
            None if s.amount > 0 && s.category_id.is_none() => totals.1 += s.amount,
            None if s.amount < 0 && (s.category_id.is_some() || retained) => totals.2 -= s.amount,
            _ => return false,
        }
    }
    totals == (p.principal, p.profit, p.fee)
}
pub(crate) fn validate(b: &Budget) -> Result<(), String> {
    if !b.extra.contains_key(KEY) {
        return Ok(());
    }
    let rows = terms(b)?;
    if rows.len() > 50000 {
        return Err(t!("Too many certificates."));
    }
    let accounts: HashMap<_, _> = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    let ledger: HashMap<_, _> = b.transactions.iter().map(|x| (x.id.as_str(), x)).collect();
    let mut ids = HashSet::new();
    let mut claimed = HashSet::new();
    let mut allocated: HashMap<&str, (HashSet<&str>, i64)> = HashMap::new();
    let mut renewals = HashMap::new();
    let mut successors = HashMap::new();
    let mut active = HashSet::new();
    let mut capacity = 0_i128;
    let mut projections = 0;
    for t in &rows {
        validate_terms(t)?;
        budgeting::validate_links(t)?;
        if t.pending() {
            projections += if t.interval > 0 {
                1 + (day(&t.maturity)? - day(&t.start)?).num_days() / (28 * t.interval as i64)
            } else {
                1
            };
            if projections > 100000 {
                return Err(t!("Too many upcoming deposit payments."));
            }
        }
        capacity += t.principal as i128 + t.estimate().unwrap_or(0) as i128;
        if capacity > MAX_SAFE_TOTAL as i128 / 2
            || !ids.insert(&t.id)
            || !accounts
                .get(t.account_id.as_str())
                .is_some_and(|a| is_account(a))
            || t.pending()
                && (accounts[t.account_id.as_str()].archived
                    || !active.insert((&t.account_id, &t.reference)))
            || t.funding_id.is_some() && t.previous_id.is_some()
        {
            return Err(t!(
                "Each active certificate needs a unique reference in its term deposit account."
            ));
        }
        if let Some(prev) = &t.previous_id {
            if successors
                .insert(prev, (&t.account_id, &t.start, t.principal))
                .is_some()
            {
                return Err(link_error());
            }
        }
        if let Some(id) = &t.funding_id {
            let x = ledger.get(id.as_str()).ok_or_else(link_error)?;
            if !claimed.insert(id)
                || x.date != t.start
                || !((x.transfer_account_id.as_ref() == Some(&t.account_id)
                    && x.amount == -t.principal)
                    || (x.account_id == t.account_id
                        && x.transfer_account_id.is_some()
                        && x.amount == t.principal))
            {
                return Err(link_error());
            }
        }
        let mut left = t.principal;
        let mut last = &t.start;
        let mut paid = t.paid_before as i128;
        let mut closed = None;
        for p in &t.payments {
            paid += p.profit as i128;
            if paid > MAX_SAFE_TOTAL as i128
                || closed.is_some()
                || !valid_date(&p.date)
                || p.date < *last
                || p.principal < 0
                || p.principal > left
                || p.profit < 0
                || p.fee < 0
                || !valid_money(p.profit)
                || !valid_money(p.fee)
                || !matches!(
                    p.mode.as_str(),
                    "payout" | "partial" | "redeem" | "renewPrincipal" | "renewAll"
                )
            {
                return Err(link_error());
            }
            if p.mode == "redeem" && p.principal != left
                || p.mode == "partial" && (p.principal == 0 || p.principal == left)
                || !matches!(p.mode.as_str(), "redeem" | "partial") && p.principal != 0
            {
                return Err(link_error());
            }
            left -= p.principal;
            if matches!(p.mode.as_str(), "renewAll" | "renewPrincipal") {
                let next = left
                    + if p.mode == "renewAll" {
                        p.profit - p.fee
                    } else {
                        0
                    };
                renewals.insert(&t.id, (&t.account_id, &p.date, next));
            }
            if !matches!(p.mode.as_str(), "payout" | "partial") {
                closed = Some(&p.date)
            }
            if let Some(id) = &p.transaction_id {
                let x = ledger.get(id.as_str()).ok_or_else(link_error)?;
                let (legs, total) = allocated.entry(id).or_default();
                if !validate_payment(t, p, x) || !p.legs.iter().all(|leg| legs.insert(leg)) {
                    return Err(link_error());
                }
                *total += p.principal + p.profit - p.fee;
            } else if p.principal != 0
                || p.profit != 0
                || p.fee != 0
                || !p.mode.starts_with("renew")
            {
                return Err(link_error());
            }
            last = &p.date;
        }
        if closed != t.closed.as_ref() {
            return Err(link_error());
        }
    }
    for (id, (legs, total)) in allocated {
        let x = ledger[id];
        if claimed.iter().any(|k| k.as_str() == id)
            || x.amount != total
            || x.splits.len() != legs.len()
            || !x.splits.iter().all(|s| {
                s.extra
                    .get("legId")
                    .and_then(Value::as_str)
                    .is_some_and(|key| legs.contains(key))
            })
        {
            return Err(link_error());
        }
    }
    if renewals != successors {
        return Err(t!("A renewal must link exactly two consecutive terms."));
    }
    Ok(())
}
pub(crate) fn fresh_start(source: &Budget, next: &mut Budget) -> Result<(), String> {
    if !source.extra.contains_key(KEY) {
        return Ok(());
    }
    let kept: HashSet<_> = next.transactions.iter().map(|x| x.id.as_str()).collect();
    let mut rows = terms(source)?;
    rows.retain(|t| {
        t.pending()
            || t.payments.iter().any(|p| {
                p.transaction_id
                    .as_deref()
                    .is_some_and(|id| kept.contains(id))
            })
    });
    let retained: HashSet<_> = rows.iter().map(|t| t.id.clone()).collect();
    for t in &mut rows {
        // A closed certificate may survive Fresh Start solely for a retained
        // payment. Its links now belong to the successor, if any.
        if !t.pending() {
            t.links.clear();
        }
        t.previous_id = t.previous_id.take().filter(|id| retained.contains(id));
        t.funding_id = t.funding_id.take().filter(|id| kept.contains(id.as_str()));
        let mut events = vec![];
        for p in t.payments.drain(..) {
            if p.transaction_id
                .as_deref()
                .is_some_and(|id| !kept.contains(id))
            {
                t.principal -= p.principal;
                t.paid_before += p.profit;
            } else {
                events.push(p)
            }
        }
        t.payments = events;
    }
    save(next, &rows);
    Ok(())
}

fn configure(t: &mut Term, p: &Value) -> Result<(), String> {
    t.reference = text(p, "reference").into();
    t.maturity = text(p, "maturity").into();
    t.destination = text(p, "destination").into();
    t.profit_destination = optional(p, "profitDestination").filter(|id| id != &t.destination);
    t.plan = optional(p, "plan").unwrap_or_else(|| "review".into());
    t.quoted = money(p, "quoted")?;
    let ppm = optional(p, "rate").map(|rate| crate::savings::rate(&rate)).transpose()?;
    t.rate = ppm.map(basis_points);
    t.rate_ppm = ppm.filter(|ppm| ppm % 100 != 0);
    t.interval = optional(p, "interval")
        .unwrap_or_else(|| "0".into())
        .parse()
        .map_err(|_| t!("Invalid payment frequency."))?;
    validate_terms(t)
}
pub(crate) fn split(
    seed: &str,
    amount: i64,
    cat: Option<&str>,
    peer: Option<&str>,
    name: &str,
) -> Split {
    let mut s = json!({"amount":amount,"categoryId":cat,"unassigned":cat.is_none(),"legId":format!("lg-{seed}"),"memo":name,"payee":name});
    if let Some(a) = peer {
        s["transferAccountId"] = json!(a);
        s["transferStatus"] = json!("uncleared")
    }
    serde_json::from_value(s).unwrap()
}
fn base_tx(
    id: String,
    account: &str,
    date: &str,
    amount: i64,
    t: &Term,
    parts: Vec<Split>,
) -> Transaction {
    Transaction {
        id,
        extra: Default::default(),
        account_id: account.into(),
        date: date.into(),
        amount,
        payee: format!("Term deposit {}", t.reference),
        memo: t.reference.clone(),
        status: Cleared::Uncleared,
        splits: parts,
        transfer_account_id: None,
        transfer_status: None,
    }
}
fn link_or_create(b: &mut Budget, tx: Transaction, existing: bool) -> Result<(), String> {
    if !existing {
        if b.transactions.iter().any(|x| x.id == tx.id) {
            return Err(t!("This certificate already has an entry."));
        }
        b.transactions.push(tx);
        return Ok(());
    }
    let x = b
        .transactions
        .iter_mut()
        .find(|x| x.id == tx.id)
        .ok_or_else(link_error)?;
    if x.account_id != tx.account_id
        || x.amount != tx.amount
        || x.date != tx.date
        || x.transfer_account_id.as_ref().is_some_and(|a| {
            Some(a) != tx.transfer_account_id.as_ref()
                && !tx.splits.iter().any(|s| ledger::transfer(s) == Some(a))
        })
        || ledger::starting_balance(x)
        || x.extra.contains_key("investment")
        || x.splits
            .iter()
            .any(|s| s.extra.contains_key("reimburses") || s.extra.contains_key("loanAllocations"))
    {
        return Err(t!("The bank transaction no longer matches this deposit."));
    }
    // Preserve imported evidence, memo, clearance and durable line identities.
    let same = x.splits.len() == tx.splits.len()
        && x.splits
            .iter()
            .zip(&tx.splits)
            .all(|(a, b)| a.amount == b.amount && ledger::transfer(a) == ledger::transfer(b));
    if x.status == Cleared::Reconciled
        && (!same
            || x.transfer_account_id != tx.transfer_account_id
            || x.splits
                .iter()
                .zip(&tx.splits)
                .any(|(a, b)| a.category_id != b.category_id))
    {
        return Err(t!("A reconciled entry cannot be reclassified."));
    }
    if !same
        && (x.splits.len() > 1
            || x.transfer_status == Some(Cleared::Reconciled)
            || x.splits.iter().any(|s| ledger::transfer(s).is_some()))
    {
        return Err(t!("Review the existing transfer splits before linking this credit."));
    }
    let mut lines = tx.splits;
    for (old, line) in x.splits.iter().zip(&mut lines) {
        let mut fields = old.extra.clone();
        for (k, v) in line.extra.iter() {
            if !matches!(k.as_str(), "legId" | "transferStatus" | "memo") || !fields.contains_key(k)
            {
                fields.insert(k.clone(), v.clone());
            }
        }
        fields.remove("subcategoryId");
        line.extra = fields;
    }
    if x.transfer_account_id != tx.transfer_account_id {
        if x.transfer_status == Some(Cleared::Reconciled) {
            return Err(link_error());
        }
        x.transfer_account_id = tx.transfer_account_id;
        if x.transfer_account_id.is_none() {
            if let Some(status) = x.transfer_status.take() {
                lines[0]
                    .extra
                    .insert("transferStatus".into(), json!(status));
            }
        } else {
            x.transfer_status = tx.transfer_status
        }
    }
    x.splits = lines;
    Ok(())
}
fn open(seed: &str, b: &mut Budget, rows: &mut Vec<Term>, p: &Value) -> Result<(), String> {
    let start = text(p, "date");
    let principal = money(p, "principal")?.ok_or_else(|| t!("Enter the principal."))?;
    let mut t = Term {
        id: seed.into(),
        account_id: text(p, "accountId").into(),
        reference: String::new(),
        start: start.into(),
        maturity: String::new(),
        principal,
        destination: String::new(),
        profit_destination: None,
        category_id: if budgeting::included(b, text(p, "accountId")) {
            None
        } else {
            optional(p, "categoryId")
        },
        links: vec![],
        plan: String::new(),
        quoted: None,
        rate: None,
        rate_ppm: None,
        interval: 0,
        funding_id: None,
        previous_id: None,
        closed: None,
        paid_before: 0,
        payments: vec![],
    };
    configure(&mut t, p)?;
    if !cash(b, &t.destination) || !category(b, &t.category_id) {
        return Err(t!("Choose a cash account and a valid funding category."));
    }
    if text(p, "mode") == "existing" {
        let balance = crate::accounts::balances(b)?
            .get(&t.account_id)
            .copied()
            .unwrap_or(0);
        let used: i64 = rows
            .iter()
            .filter(|r| r.account_id == t.account_id && r.pending())
            .map(Term::remaining)
            .sum();
        if balance - used < principal {
            return Err(t!("This principal exceeds the unallocated balance. Choose a funding transfer instead."));
        }
    } else {
        let source = optional(p, "source").unwrap_or_else(|| t.destination.clone());
        if !cash(b, &source) {
            return Err(t!("Choose a cash account for funding."));
        }
        let existing = optional(p, "transactionId");
        let id = existing.clone().unwrap_or_else(|| format!("fund-{seed}"));
        let mut tx = base_tx(
            id.clone(),
            &source,
            start,
            -principal,
            &t,
            vec![split(
                seed,
                -principal,
                t.category_id.as_deref(),
                None,
                "Term deposit",
            )],
        );
        tx.transfer_account_id = Some(t.account_id.clone());
        tx.transfer_status = Some(Cleared::Uncleared);
        link_or_create(b, tx, existing.is_some())?;
        t.funding_id = Some(id);
    }
    rows.push(t);
    Ok(())
}
fn settle(seed: &str, b: &mut Budget, t: &mut Term, p: &Value) -> Result<Option<Term>, String> {
    let mode = text(p, "mode");
    let date = text(p, "date");
    day(date)?;
    let left = t.remaining();
    let amount = match mode {
        "redeem" => left,
        "partial" => money(p, "principal")?
            .filter(|v| *v > 0 && *v < left)
            .ok_or_else(|| t!("Enter less than the outstanding principal."))?,
        "payout" | "renewAll" | "renewPrincipal" => 0,
        _ => return Err(t!("Choose a deposit action.")),
    };
    let renewing = mode.starts_with("renew");
    let profit = match money(p, "profit")? {
        Some(n) => n,
        // Its form asks for it (views.rs): left out, nothing would be recorded as what the bank paid.
        None if (renewing || mode == "redeem") && date < t.maturity.as_str() => {
            return Err(t!("Enter the profit the bank paid, or 0 if it paid none."));
        }
        None => 0,
    };
    let fee = money(p, "fee")?.unwrap_or(0);
    let net = amount + profit - fee;
    let mut destination = optional(p, "destination").unwrap_or_else(|| {
        if mode == "payout" {
            t.profit_account().to_owned()
        } else {
            t.destination.clone()
        }
    });
    let profit_account = if p.get("profitDestination").is_some() {
        optional(p, "profitDestination")
    } else {
        t.profit_destination.clone()
    };
    if mode == "renewPrincipal" {
        if let Some(a) = &profit_account {
            destination = a.clone()
        }
    }
    if matches!(mode, "redeem" | "partial") && profit > 0 {
        if let Some(a) = profit_account.filter(|a| *a != destination) {
            // The bank paid principal and income into different accounts. These
            // are two actual receipts within a single reviewed, undoable save.
            let payout = json!({"mode":"payout","profit":decimal(profit),"date":date,"destination":a,"transactionId":p["profitTransactionId"]});
            settle(&format!("{seed}-i"), b, t, &payout)?;
            let mut principal_only = p.clone();
            principal_only["profit"] = json!("0");
            return settle(seed, b, t, &principal_only);
        }
    }
    let on_budget = budgeting::included(b, &t.account_id);
    let cat = if on_budget {
        None
    } else if p.get("categoryId").is_some() {
        optional(p, "categoryId")
    } else {
        t.category_id.clone()
    };
    let fee_cat = optional(p, "feeCategoryId");
    if optional(p, "profitTransactionId").is_some() && profit > 0 {
        return Err(t!("For a separate profit credit, select a different receiving account or record a payout first."));
    }
    if !cash(b, &destination)
        || !category(b, &cat)
        || !category(b, &fee_cat)
        || (fee > 0 && (mode != "renewAll" || on_budget) && fee_cat.is_none())
    {
        return Err(t!("Choose the receiving account and a category for any fee."));
    }
    if !valid_money(net) || net < 0 || net == 0 && (!renewing || profit + fee > 0) {
        return Err(t!("Check the payout and fee amounts."));
    }
    let mut payment = Payment {
        id: seed.into(),
        date: date.into(),
        mode: mode.into(),
        principal: amount,
        profit,
        fee,
        destination: destination.clone(),
        transaction_id: None,
        legs: vec![],
    };
    if net > 0 {
        let mut parts = vec![];
        if amount > 0 {
            parts.push(split(
                &format!("{seed}-p"),
                amount,
                cat.as_deref(),
                Some(&t.account_id),
                "Principal",
            ))
        }
        if profit > 0 {
            parts.push(split(
                &format!("{seed}-i"),
                profit,
                None,
                None,
                "Deposit profit",
            ))
        }
        if fee > 0 {
            parts.push(split(
                &format!("{seed}-f"),
                -fee,
                if mode == "renewAll" && !on_budget {
                    None
                } else {
                    fee_cat.as_deref()
                },
                None,
                "Deposit fee",
            ))
        }
        let existing = optional(p, "transactionId");
        let id = existing.clone().unwrap_or_else(|| {
            if mode == "payout" || mode == "partial" {
                format!("pay-{seed}")
            } else {
                format!("td-{}", t.id)
            }
        });
        let account = if mode == "renewAll" {
            &t.account_id
        } else {
            &destination
        };
        let tx = base_tx(id.clone(), account, date, net, t, parts);
        link_or_create(b, tx, existing.is_some())?;
        let tx = b.transactions.iter().find(|x| x.id == id).unwrap();
        payment.legs = tx
            .splits
            .iter()
            .map(|s| s.extra["legId"].as_str().unwrap_or_default().into())
            .collect();
        payment.transaction_id = Some(id)
    } else if optional(p, "transactionId").is_some() {
        return Err(t!("There is no cash movement to match."));
    }
    if mode == "partial" {
        // After a principal change the old return quote is unreliable.
        t.quoted = None;
        t.rate = None;
        t.rate_ppm = None;
    }
    t.payments.push(payment);
    if mode == "partial" {
        budgeting::resize(t);
    }
    if !matches!(mode, "partial" | "payout") {
        t.closed = Some(date.into())
    }
    if !renewing {
        return Ok(None);
    }
    let mut next = t.clone();
    next.previous_id = Some(t.id.clone());
    next.id = format!("next-{seed}");
    next.start = date.into();
    next.principal = left + if mode == "renewAll" { net } else { 0 };
    next.funding_id = None;
    next.closed = None;
    next.payments.clear();
    next.paid_before = 0;
    budgeting::resize(&mut next);
    configure(&mut next, p)?;
    Ok(Some(next))
}
/// Apply as one ordinary undoable command. All hosts use decimal strings in the
/// budget currency and ISO dates. A reference is display data, never an ID.
pub fn apply(b: &mut Budget, p: &Value) -> Result<(), String> {
    apply_seeded(b, p, &new_id())
}
/// A reviewed proposal uses the same generated ID when previewed and applied.
/// Callers generate this ID locally, independently of the supplied form.
pub fn apply_seeded(b: &mut Budget, p: &Value, seed: &str) -> Result<(), String> {
    if seed.is_empty() || seed.len() > 64 {
        return Err(link_error());
    }
    let mut rows = terms(b)?;
    let mode = text(p, "mode");
    if let Some(a) = optional(p, "profitDestination") {
        if !cash(b, &a) {
            return Err(t!("Choose an open account for the profit."));
        }
    }
    if mode != "edit" && text(p, "date") > crate::calendar::local_today().as_str() {
        return Err(
            t!("Wait for the actual posting date. Future payments belong in the maturity plan."),
        );
    }
    if !b
        .accounts
        .iter()
        .any(|a| a.id == text(p, "accountId") && is_account(a) && !a.archived)
    {
        return Err(t!("Choose an open term deposit account."));
    }
    if matches!(mode, "includeBudget" | "excludeBudget") {
        return budgeting::change(b, p);
    }
    if let Some(v) = optional(p, "budgetStatus") {
        if (v == "on") != budgeting::included(b, text(p, "accountId")) {
            return Err(budgeting::stale());
        }
    }
    if mode == "batch" {
        batch(seed, b, &mut rows, p)?
    } else if matches!(mode, "open" | "existing") {
        open(seed, b, &mut rows, p)?
    } else {
        let t = rows
            .iter_mut()
            .find(|t| t.id == text(p, "id") && t.account_id == text(p, "accountId") && t.pending())
            .ok_or_else(|| t!("This certificate is no longer active."))?;
        if let Some(stamp) = p.get("revision").and_then(Value::as_str) {
            if stamp != revision(t) {
                return Err(t!("This certificate changed. Review it again."));
            }
        }
        if matches!(mode, "link" | "unlink") {
            budgeting::link(b, t, p)?;
        } else if mode == "edit" {
            configure(t, p)?;
            if !cash(b, &t.destination) {
                return Err(t!("Choose an open destination."));
            }
        } else if let Some(next) = settle(seed, b, t, p)? {
            rows.push(next)
        }
    }
    save(b, &rows);
    validate(b)
}
fn revision(t: &Term) -> String {
    crate::financial::operation_id(&json!(t))
}

/// The certificate still to pay into `account`, its principal or its profit, by the name it goes by.
pub(crate) fn paying_into(b: &Budget, account: &str) -> Result<Option<String>, String> {
    let pays = |t: &Term| {
        // With no rate or quote, what it will earn isn't known, but it will go somewhere.
        t.estimate().is_none() && t.plan != "renewAll" && t.profit_account() == account
            || t.projections().iter().any(|(date, profit, cash)| t.receipts(date, *profit, *cash).iter().any(|r| r.0 == account && r.1 > 0))
    };
    Ok(terms(b)?.iter().find(|t| t.pending() && pays(t)).map(views::name))
}

pub(crate) use report::{closed, closed_payouts, write_csv, ClosedPayout};
/// Bank-text analysis only needs the masked reference, amount, date and account names.
pub fn sms_context(b: &Budget) -> Vec<Value> {
    let name = |id: &str| {
        b.accounts
            .iter()
            .find(|a| a.id == id && !a.archived)
            .map(|a| a.name.as_str())
    };
    terms(b).unwrap_or_default().iter().filter(|t|t.pending()).take(100)
    .filter_map(|t|Some(json!({"bank":name(&t.account_id)?,"destination":name(&t.destination)?,
        "reference":t.reference.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>(),
        "profitDestination":name(t.profit_account()),"maturity":t.maturity,"principal":decimal(t.remaining())}))).collect()
}

fn batch(seed: &str, b: &mut Budget, rows: &mut [Term], p: &Value) -> Result<(), String> {
    let date = text(p, "date");
    day(date)?;
    let dest = text(p, "destination");
    if !cash(b, dest) {
        return Err(t!("Choose a cash account."));
    }
    let expected = money(p, "total")?.ok_or_else(|| t!("Confirm the full bank credit."))?;
    let mut parts = vec![];
    let mut picked = vec![];
    for (i, t) in rows
        .iter()
        .enumerate()
        .filter(|(_, t)| t.pending() && t.account_id == text(p, "accountId"))
    {
        let Some(profit) = money(p, &format!("profit_{}", t.id))? else {
            continue;
        };
        if p["revisions"][&t.id] != revision(t)
            || (!budgeting::included(b, &t.account_id) && !category(b, &t.category_id))
        {
            return Err(link_error());
        }
        let start = parts.len();
        parts.push(split(
            &format!("{seed}-{i}-p"),
            t.remaining(),
            if budgeting::included(b, &t.account_id) {
                None
            } else {
                t.category_id.as_deref()
            },
            Some(&t.account_id),
            "Principal",
        ));
        if profit > 0 {
            parts.push(split(
                &format!("{seed}-{i}-i"),
                profit,
                None,
                None,
                "Deposit profit",
            ))
        }
        picked.push((i, profit, start..parts.len()));
    }
    if picked.len() < 2 || parts.iter().map(|s| s.amount as i128).sum::<i128>() != expected as i128
    {
        return Err(t!("Select at least two certificates. Principal and actual profit must add up to the full credit."));
    }
    let existing = optional(p, "transactionId");
    let first = &rows[picked[0].0];
    let id = existing
        .clone()
        .unwrap_or_else(|| format!("td-{}", first.id));
    let mut tx = base_tx(id.clone(), dest, date, expected, first, parts);
    tx.payee = "Term deposits".into();
    tx.memo = picked
        .iter()
        .map(|(i, _, _)| rows[*i].reference.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    link_or_create(b, tx, existing.is_some())?;
    let tx = b
        .transactions
        .iter()
        .find(|x| x.id == id)
        .ok_or_else(link_error)?;
    for (i, profit, range) in picked {
        let t = &mut rows[i];
        let legs = tx.splits[range]
            .iter()
            .map(|s| s.extra["legId"].as_str().unwrap_or_default().to_owned())
            .collect();
        t.payments.push(Payment {
            id: format!("{seed}-{i}"),
            mode: "redeem".into(),
            date: date.into(),
            principal: t.remaining(),
            profit,
            fee: 0,
            destination: dest.into(),
            transaction_id: Some(id.clone()),
            legs,
        });
        t.closed = Some(date.into());
    }
    Ok(())
}
