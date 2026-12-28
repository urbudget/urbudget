//! Payments that repeat in the register and have no schedule yet, for the apps to offer: the
//! Scheduled page's "Found in your transactions". Reading finds them and changes nothing; adding
//! one is the ordinary schedule form, filled in from what is here.
//!
//! A payment is offered only on good evidence, since a wrong suggestion costs more trust than a
//! missed one: the same payee in the same account, at an even pace up to now, with at least three
//! payments (two for a yearly one). One whose amount varies, as a power bill's does, needs four and
//! a pace of a month or longer: weekly groceries aren't a bill.
use crate::domain::{Account, AccountKind, Budget, Transaction};
use crate::subcategories::REFERENCE;
use crate::{ledger, schedules, t};
use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// How far back it looks: two yearly payments and a little more.
const LOOK_BACK_DAYS: i64 = 800;
/// Most it lists.
const MOST: usize = 20;
/// A changed price is news for this many payments.
const NEWS: usize = 2;

/// A pace a schedule can have: its days between payments, how far one may stray from them, how
/// many payments prove it, and how many fall in twelve years (a whole number for every pace).
struct Pace {
    frequency: &'static str,
    days: (i64, i64),
    least: usize,
    in_twelve_years: i64,
}
impl Pace {
    /// Whether it comes on a day of the month, rather than so many days after the last.
    fn by_month(&self) -> bool {
        self.days.0 >= 25 && self.frequency != "every4Weeks"
    }
}
const PACES: [Pace; 9] = [
    Pace { frequency: "weekly", days: (6, 8), least: 4, in_twelve_years: 626 },
    Pace { frequency: "everyOtherWeek", days: (12, 16), least: 4, in_twelve_years: 313 },
    // Ahead of monthly: three gaps in a row of four weeks are never a month's.
    Pace { frequency: "every4Weeks", days: (27, 29), least: 4, in_twelve_years: 157 },
    Pace { frequency: "monthly", days: (25, 36), least: 3, in_twelve_years: 144 },
    Pace { frequency: "everyOtherMonth", days: (56, 66), least: 3, in_twelve_years: 72 },
    Pace { frequency: "every3Months", days: (85, 97), least: 3, in_twelve_years: 48 },
    Pace { frequency: "every4Months", days: (115, 128), least: 3, in_twelve_years: 36 },
    Pace { frequency: "twiceAYear", days: (174, 192), least: 3, in_twelve_years: 24 },
    Pace { frequency: "yearly", days: (355, 376), least: 2, in_twelve_years: 12 },
];

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Payment {
    /// The same for the same payment from one day to the next, for an app to leave it out.
    pub key: String,
    pub payee: String,
    pub account_id: String,
    pub account_name: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub subcategory_id: Option<String>,
    /// The last one's, positive.
    pub amount: i64,
    /// A schedule's (`schedules::next`).
    pub frequency: String,
    pub next_date: String,
    /// The date a schedule for it repeats from (`anchorDate`): one on the 31st whose next is at the
    /// end of a shorter month goes back to the 31st after it.
    pub anchor_date: String,
    pub last_date: String,
    pub count: usize,
    /// What it cost before, when its price changed lately.
    pub previous_amount: Option<i64>,
    /// A month of it.
    pub monthly: i64,
    pub transaction_id: String,
}

/// `repeatingPayments`: `{today, dismissed}` → `{found, monthlyTotal}`, the dearest a month first.
pub fn request(b: &Budget, p: &Value) -> Result<Value, String> {
    let today: String = crate::commands::required(p, "today")?;
    let dismissed: HashSet<String> = crate::commands::optional::<Vec<String>>(p, "dismissed")?.unwrap_or_default().into_iter().collect();
    let mut found = find(b, &today)?;
    found.retain(|f| !dismissed.contains(&f.key));
    found.truncate(MOST);
    let total = found.iter().map(|f| f.monthly).fold(0i64, i64::saturating_add);
    Ok(json!({"found": found, "monthlyTotal": total}))
}

/// One payment out, as far as its pace goes.
struct Paid<'a> {
    day: NaiveDate,
    amount: i64,
    of: &'a Transaction,
}

pub fn find(b: &Budget, today: &str) -> Result<Vec<Payment>, String> {
    let day = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| t!("Invalid date"));
    let now = day(today)?;
    let from = (now - Duration::days(LOOK_BACK_DAYS)).to_string();
    let accounts: HashMap<&str, &Account> = b.accounts.iter()
        .filter(|a| !a.archived && a.on_budget() && matches!(a.kind, AccountKind::Cash | AccountKind::Credit))
        .map(|a| (a.id.as_str(), a)).collect();
    let mut groups: BTreeMap<(String, &str), Vec<Paid>> = BTreeMap::new();
    for x in &b.transactions {
        if x.amount >= 0 || x.date.as_str() > today || x.date < from || !accounts.contains_key(x.account_id.as_str()) || !counts(x) {
            continue;
        }
        let payee = name_of(&x.payee);
        if payee.is_empty() { continue; }
        groups.entry((payee, &x.account_id)).or_default().push(Paid { day: day(&x.date)?, amount: -x.amount, of: x });
    }
    let scheduled = Scheduled::of(b)?;
    let categories: HashMap<&str, &str> = b.categories.iter().filter(|c| c.payment_account().is_none()).map(|c| (c.id.as_str(), c.name.as_str())).collect();
    let mut found = vec![];
    for ((payee, account), mut paid) in groups {
        if scheduled.payees.contains(&payee) { continue; }
        paid.sort_by(|a, b| a.day.cmp(&b.day).then(a.of.id.cmp(&b.of.id)));
        let mut here: Vec<Payment> = vec![];
        // Everything paid to them as one payment, or else each amount paid again and again among
        // other purchases there (a subscription at a shop).
        let runs = match Run::of(&paid.iter().collect::<Vec<_>>(), now, true) {
            Some(run) => vec![run],
            None => {
                let mut same: BTreeMap<i64, Vec<&Paid>> = BTreeMap::new();
                for p in &paid { same.entry(p.amount).or_default().push(p); }
                same.values().filter_map(|paid| Run::of(paid, now, false)).collect()
            }
        };
        for run in runs {
            let last = run.last;
            let Some((next_date, anchor_date)) = run.next(today)? else { continue };
            if scheduled.near(account, last.amount, &next_date) { continue; }
            let line = if let [line] = last.of.splits.as_slice() { Some(line) } else { None };
            let category = line.and_then(|s| s.category_id.as_deref()).filter(|c| categories.contains_key(c));
            here.push(Payment {
                key: format!("{account}|{payee}|{}", run.pace.frequency),
                payee: last.of.payee.trim().to_owned(),
                account_id: account.to_owned(),
                account_name: accounts[account].name.clone(),
                category_id: category.map(str::to_owned),
                category_name: category.map(|c| categories[c].to_owned()),
                subcategory_id: category.and(line).and_then(|s| s.extra.get(REFERENCE)).and_then(Value::as_str).map(str::to_owned),
                amount: last.amount,
                frequency: run.pace.frequency.to_owned(),
                next_date,
                anchor_date,
                last_date: last.of.date.clone(),
                count: run.count,
                previous_amount: run.previous,
                monthly: monthly(last.amount, run.pace),
                transaction_id: last.of.id.clone(),
            });
        }
        // Two at one pace, such as two subscriptions from one shop, are told apart by their price.
        // The one that has gone on longest keeps the plain key: hidden already, it stays hidden.
        here.sort_by(|a, b| b.count.cmp(&a.count).then(a.amount.cmp(&b.amount)));
        let mut seen = HashSet::new();
        for p in &mut here { if !seen.insert(p.key.clone()) { p.key = format!("{}|{}", p.key, p.amount); } }
        found.extend(here);
    }
    found.sort_by(|a, b| b.monthly.cmp(&a.monthly).then_with(|| a.next_date.cmp(&b.next_date)).then_with(|| a.key.cmp(&b.key)));
    Ok(found)
}

fn monthly(amount: i64, pace: &Pace) -> i64 {
    ((i128::from(amount) * i128::from(pace.in_twelve_years) + 72) / 144) as i64
}

/// A purchase a person makes: not a transfer, a starting balance, an entry a schedule made, or one
/// an investment or a loan keeps for itself.
fn counts(x: &Transaction) -> bool {
    x.transfer_account_id.is_none()
        && !ledger::starting_balance(x)
        && !x.splits.iter().any(|s| ledger::transfer(s).is_some() || s.extra.contains_key("reimburses"))
        && !["scheduleId", "investment", "loanCharge", "reimbursementDeposit"].iter().any(|k| x.extra.contains_key(*k))
}

/// A payee as banks repeat it: without the reference numbers that change each time.
fn name_of(payee: &str) -> String {
    let lower = payee.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let plain: Vec<&str> = words.iter().copied().filter(|w| w.chars().filter(char::is_ascii_digit).count() < 3).collect();
    if plain.is_empty() { words.join(" ") } else { plain.join(" ") }
}

/// What the budget schedules already.
struct Scheduled {
    payees: HashSet<String>,
    rows: Vec<(String, i64, NaiveDate)>,
}
impl Scheduled {
    fn of(b: &Budget) -> Result<Self, String> {
        let mut out = Self { payees: HashSet::new(), rows: vec![] };
        for s in schedules::read(b)? {
            out.payees.insert(name_of(&s.transaction.payee));
            if let Some(Ok(day)) = s.next_date.as_deref().map(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d")) {
                out.rows.push((s.transaction.account_id.clone(), s.transaction.amount, day));
            }
        }
        Ok(out)
    }
    /// The same money out of the same account within a few days: the schedule names its payee
    /// another way.
    fn near(&self, account: &str, amount: i64, next: &str) -> bool {
        let Ok(next) = NaiveDate::parse_from_str(next, "%Y-%m-%d") else { return false };
        self.rows.iter().any(|(a, n, day)| a == account && *n == -amount && (*day - next).num_days().abs() <= 5)
    }
}

/// Payments at one pace, up to the last one.
struct Run<'a> {
    pace: &'static Pace,
    last: &'a Paid<'a>,
    count: usize,
    /// The day of the month they usually come on.
    usual_day: u32,
    previous: Option<i64>,
}
impl<'a> Run<'a> {
    /// The latest payments at an even pace, when they prove one that is still going; `varies` lets
    /// amounts differ.
    fn of(paid: &[&'a Paid<'a>], now: NaiveDate, varies: bool) -> Option<Self> {
        let last = *paid.last()?;
        PACES.iter().find_map(|pace| {
            let mut run = vec![last];
            for p in paid.iter().rev().skip(1) {
                let gap = (run[run.len() - 1].day - p.day).num_days();
                if gap < pace.days.0 || gap > pace.days.1 { break; }
                run.push(p);
            }
            // Something else paid to them in between, or before the run at another pace, is
            // evidence against one payment that repeats.
            if varies && run.len() * 2 <= paid.len() { return None; }
            let months = pace.by_month();
            let usual_day = usual_day(&run);
            if months && !run.iter().all(|p| from_day(p.day, usual_day) <= 5) { return None; }
            let steady = steady(&run);
            let least = if steady.is_some() { pace.least } else { pace.least.max(4) };
            if run.len() < least || steady.is_none() && !months { return None; }
            // Late by more than a few days, it has stopped.
            let late = (pace.days.0 / 4).clamp(3, 10);
            if (now - last.day).num_days() > pace.days.1 + late { return None; }
            Some(Run { pace, last, count: run.len(), usual_day, previous: steady.flatten() })
        })
    }
    /// The next one from `today` on, on their usual day, and the date it repeats from.
    fn next(&self, today: &str) -> Result<Option<(String, String)>, String> {
        let last = self.last.day;
        let months = self.pace.by_month();
        let anchor = if months {
            // Any month with that day in it: a schedule reads only its day.
            NaiveDate::from_ymd_opt(last.year(), 1, self.usual_day).unwrap_or(last)
        } else {
            last
        }
        .to_string();
        // One that came a few days into the next month belongs to the month before, and one that came
        // a few days before its month began belongs to that month.
        let mut at = if months && last.day() + 15 < self.usual_day {
            last - Duration::days(i64::from(last.day()))
        } else if months && last.day() > self.usual_day + 15 {
            crate::calendar::month_end(last) + Duration::days(1)
        } else {
            last
        }
        .to_string();
        for _ in 0..200 {
            let Some(next) = schedules::next(&at, &anchor, self.pace.frequency)? else { return Ok(None) };
            if next.as_str() >= today && next > self.last.of.date {
                let short = months && next[8..] != anchor[8..];
                return Ok(Some((next.clone(), if short { anchor } else { next })));
            }
            at = next;
        }
        Ok(None)
    }
}

/// The day most of them came on, the latest's on a tie.
fn usual_day(run: &[&Paid]) -> u32 {
    let mut best = (0, run[0].day.day());
    for p in run {
        let n = run.iter().filter(|q| q.day.day() == p.day.day()).count();
        if n > best.0 { best = (n, p.day.day()); }
    }
    best.1
}
/// How many days a date is from a day of the month, the nearest one either side.
fn from_day(date: NaiveDate, day: u32) -> i64 {
    [-1i32, 0, 1].iter().filter_map(|m| {
        let first = date.with_day(1)?;
        let month = if *m < 0 { first.checked_sub_months(chrono::Months::new(1))? } else { first.checked_add_months(chrono::Months::new(*m as u32))? };
        let there = month.with_day(day.min(crate::calendar::month_end(month).day()))?;
        Some((date - there).num_days().abs())
    }).min().unwrap_or(i64::MAX)
}
/// Whether the payments (the latest first) have a price: one all along (`Some(None)`), or one that
/// changed, with what it was when that's news (`Some(Some(before))`). None when the amounts vary.
fn steady(run: &[&Paid]) -> Option<Option<i64>> {
    let mut prices: Vec<(i64, usize)> = vec![];
    for p in run {
        match prices.last_mut() {
            Some((amount, n)) if close(*amount, p.amount) => *n += 1,
            _ => prices.push((p.amount, 1)),
        }
    }
    match prices.as_slice() {
        [_] => Some(None),
        // The price before held for at least two, and the new one isn't something else altogether.
        [(now, n), (before, held), rest @ ..] if *held >= 2 && *now < before * 2 && *before < now * 2 && rest.iter().all(|(_, n)| *n >= 2) => {
            Some((*n <= NEWS).then_some(*before))
        }
        _ => None,
    }
}
/// The same price: to the cent, or within a hundredth where a foreign one is converted each time.
fn close(a: i64, b: i64) -> bool {
    (a - b).abs() * 100 <= a.max(b)
}

#[cfg(test)]
mod tests;
