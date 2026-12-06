//! What the phones' home-screen widgets show (iPhone's WidgetKit, Android's Glance): one picture of
//! the open budget on a day, worked out here so both phones show the same figures, the same share
//! of a category for each day left, and the same nudges. The apps put the amounts and words in the
//! budget's format and language; this decides what they are.
use crate::domain::{AccountKind, Budget, CategorySummary, Summary, Transaction};
use crate::schedules::Schedule;
use crate::{engine, ledger, schedules, t};
use chrono::{Datelike, Duration, Months, NaiveDate};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// How far ahead Coming up looks, and how near a bill must be to become a nudge.
const UPCOMING_DAYS: i64 = 14;
const BILL_NUDGE_DAYS: i64 = 7;
/// Most bills Coming up lists, and occurrences of one schedule inside the window.
const MOST_BILLS: usize = 8;
const MOST_OCCURRENCES: usize = 4;
/// How far back Quick add looks for the payees used most, and how many it offers.
const PAYEE_DAYS: i64 = 90;
const MOST_PAYEES: usize = 4;
/// Nudges of one kind, at most.
const MOST_OVERSPENT: usize = 3;
const MOST_BILL_NUDGES: usize = 3;
const MOST_RUNNING_OUT: usize = 2;
/// A category's pace says something only once there's enough of the month and of its spending.
const PACE_FROM_DAY: u32 = 5;
const PACE_FROM_COUNT: usize = 3;
/// A new month's money to assign is a nudge for its first days.
const NEW_MONTH_DAYS: u32 = 3;
/// How far back an average day's spending, and an everyday category's purchases, look.
const AVERAGE_DAYS: i64 = 30;
/// A category bought from at least this often in those days is one for everyday spending.
const EVERYDAY_FROM_COUNT: usize = 3;
/// Most transactions Recent lists.
const MOST_RECENT: usize = 8;
/// How far ahead the bill calendar looks (five weeks, today included), and the most it marks.
const AGENDA_DAYS: i64 = 35;
const MOST_AGENDA: usize = 60;
/// A purchase made at least this often for the same amount, inside this many days of Quick add's,
/// is a usual one: a bill paid once a month isn't.
const USUAL_FROM_COUNT: usize = 3;
const USUAL_WITHIN_DAYS: i64 = 30;
const MOST_USUALS: usize = 4;
/// With no income scheduled, how far back a payday is looked for, and how near two months' days
/// must be to be the same payday.
const INCOME_DAYS: i64 = 100;
const INCOME_DAY_SPREAD: i64 = 4;

/// The budget on `today`, as widgets draw it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub today: String,
    pub month: String,
    pub days_in_month: u32,
    /// Days left in the month, today included.
    pub days_left: u32,
    pub name: String,
    pub currency: String,
    /// The budget's own number and date formats, as saved (`numberFormat`, `dateFormat`), so a
    /// widget writes amounts as the app does even when the app hasn't shown the budget yet.
    pub number_format: Value,
    pub date_format: String,
    pub ready_to_assign: i64,
    /// Entered transactions that spend money with no category, as Budget's "Needs a category".
    pub needs_category: usize,
    /// The month's totals across every category.
    pub assigned: i64,
    pub activity: i64,
    pub available: i64,
    /// Spending this month in every category but card payments, as a running total by day.
    pub spending: Spending,
    pub categories: Vec<WidgetCategory>,
    pub upcoming: Vec<Bill>,
    pub payees: Vec<QuickPayee>,
    pub nudges: Vec<Nudge>,
    /// The accounts that aren't archived, in the budget's order, with the balances Accounts shows.
    pub accounts: Vec<WidgetAccount>,
    /// The budget's own accounts added up: its cash, less what its cards owe.
    pub cash: i64,
    pub net_worth: i64,
    /// How many days `cash` lasts at an average day's spending, when there's some of each.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runway: Option<u32>,
    /// The last transactions entered, newest first.
    pub recent: Vec<Recent>,
    /// The next money coming in: scheduled, or else worked out from the last paydays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub income: Option<Income>,
    /// What's scheduled for each day of the next five weeks, for the bill calendar.
    pub agenda: Vec<Due>,
    /// Purchases made again and again for the same amount, for logging in one tap.
    pub usuals: Vec<Usual>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Spending {
    /// What's assigned to those categories this month.
    pub assigned: i64,
    /// Spent so far (positive), and the running total after each day from the 1st to today.
    pub spent: i64,
    pub days: Vec<i64>,
    /// Spent today alone (positive), less today's refunds; 0 when they're more.
    pub today: i64,
    /// Spent a day on average over the last 30 days, or since the first transaction if that's less.
    pub average: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WidgetCategory {
    pub id: String,
    pub name: String,
    pub group: String,
    pub hidden: bool,
    /// A credit card's payment category.
    pub payment: bool,
    pub assigned: i64,
    pub activity: i64,
    pub available: i64,
    /// credit, negative, underfunded, positive or zero, as the Available pill (CategoryStatus).
    pub status: String,
    /// What it still needs this month (underfunded), 0 otherwise.
    pub needed: i64,
    /// 0–100 when it has a target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// Available shared over the days left, today included, rounded down; only when there's some.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<i64>,
    /// Spent this month and in the last seven days (positive), and how many purchases this month.
    pub spent: i64,
    pub spent_week: i64,
    pub purchases: usize,
    /// When it runs out at this month's pace, if that's before the month ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runs_out: Option<String>,
    /// Spent from it today (positive), less today's refunds.
    pub spent_today: i64,
    /// Bought from several times lately, with no bill of its own and no saving target: one of the
    /// categories Safe to spend adds up when none are chosen.
    pub everyday: bool,
    /// What its target asks for and what it has of that, like for like (0 with no target).
    pub target_required: i64,
    pub target_funded: i64,
}

/// An account and its balance.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WidgetAccount {
    pub id: String,
    pub name: String,
    /// cash, credit or tracking.
    pub kind: String,
    /// One of the budget's own, whose money categories hold.
    pub on_budget: bool,
    pub balance: i64,
}

/// A transaction as Recent lists it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub id: String,
    pub date: String,
    pub payee: String,
    /// As its account sees it: negative out, positive in.
    pub amount: i64,
    pub account_id: String,
    pub account_name: String,
    /// Its one category's name; none for a split, a transfer or money left for Unassigned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    /// The other account's name, when it moves money between two.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_account: Option<String>,
    pub split: bool,
}

/// The next money coming in.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Income {
    pub date: String,
    pub payee: String,
    pub amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    /// Not scheduled: the same payee paid in on about this day of earlier months.
    pub estimated: bool,
}

/// Something scheduled on a day: a payment, or money coming in.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    pub date: String,
    pub payee: String,
    /// Positive either way.
    pub amount: i64,
    pub income: bool,
    /// A payment whose category doesn't hold its money (as Coming up's).
    pub short: bool,
}

/// A purchase made again and again for the same amount.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Usual {
    pub payee: String,
    /// What it costs (positive).
    pub amount: i64,
    pub account_id: String,
    pub category_id: String,
    pub category_name: String,
    pub count: usize,
}

/// A scheduled payment due soon.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    pub schedule_id: String,
    pub date: String,
    pub payee: String,
    /// What it takes (positive).
    pub amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    /// funded, short (by `short`), later (due next month, from next month's money) or none
    /// (no single category, so nothing to check).
    pub status: String,
    pub short: i64,
}

/// A payee for Quick add: the one most used lately, with what it usually is.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuickPayee {
    pub payee: String,
    pub account_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    /// The last purchase's amount (positive).
    pub amount: i64,
    pub count: usize,
}

/// Something that needs the person, in the order to show them. Which fields it has depends on
/// `kind`: overAssigned (amount), overspent (category, amount, coverable from Unassigned),
/// billShort (schedule, category, payee, date, amount short), needsCategory (count, payees),
/// runningOut (category, date, pace a day, daily share), newMonth (month, amount).
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Nudge {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payee: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub payees: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pace: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<i64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub coverable: bool,
}

fn parse(date: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| t!("Invalid date"))
}

fn text<'a>(extra: &'a serde_json::Map<String, Value>, key: &str) -> Option<&'a str> {
    extra.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// The budget on `today` (YYYY-MM-DD), in that day's month.
pub fn snapshot(b: &Budget, today: &str) -> Result<Snapshot, String> {
    let day = parse(today)?;
    let month = today[..7].to_owned();
    let first = day.with_day(1).ok_or_else(|| t!("Invalid date"))?;
    let next_month = first.checked_add_months(Months::new(1)).ok_or_else(|| t!("Invalid date"))?;
    let days_in_month = (next_month - first).num_days() as u32;
    let days_left = days_in_month - day.day() + 1;
    let summary = engine::calculate_at(b, &month, &month)?;
    let totals: HashMap<&str, &CategorySummary> = summary.categories.iter().map(|c| (c.id.as_str(), c)).collect();
    let sides = Sides::new(b);

    // This month's spending by category and day, and the last week's, from entered transactions.
    let week_from = (day - Duration::days(6)).to_string();
    let mut spent: HashMap<&str, i64> = HashMap::new();
    let mut spent_week: HashMap<&str, i64> = HashMap::new();
    let mut spent_today: HashMap<&str, i64> = HashMap::new();
    let mut purchases: HashMap<&str, Vec<i64>> = HashMap::new();
    let payment: HashSet<&str> = b.categories.iter().filter(|c| text(&c.extra, "paymentAccountId").is_some()).map(|c| c.id.as_str()).collect();
    let mut by_day = vec![0i64; day.day() as usize];
    for t in b.transactions.iter().filter(|t| t.date.as_str() <= today && t.date.starts_with(&month)) {
        let Ok(date) = parse(&t.date) else { continue };
        for s in &t.splits {
            let Some(category) = s.category_id.as_deref().filter(|c| !c.is_empty() && !payment.contains(c)) else { continue };
            let Some(amount) = sides.budget_amount(t, &s.extra, s.amount) else { continue };
            *spent.entry(category).or_default() -= amount;
            by_day[date.day() as usize - 1] -= amount;
            if t.date >= week_from {
                *spent_week.entry(category).or_default() -= amount;
            }
            if t.date == today {
                *spent_today.entry(category).or_default() -= amount;
            }
            if amount < 0 {
                purchases.entry(category).or_default().push(-amount);
            }
        }
    }
    let mut running = 0;
    let days: Vec<i64> = by_day.iter().map(|amount| { running += amount; running.max(0) }).collect();

    // The last 30 days' spending, for an average day's, and how often each category was bought from.
    let lately_from = (day - Duration::days(AVERAGE_DAYS - 1)).to_string();
    let mut lately = 0i64;
    let mut bought_lately: HashMap<&str, usize> = HashMap::new();
    for t in b.transactions.iter().filter(|t| t.date.as_str() <= today && t.date >= lately_from) {
        for s in &t.splits {
            let Some(category) = s.category_id.as_deref().filter(|c| !c.is_empty() && !payment.contains(c)) else { continue };
            let Some(amount) = sides.budget_amount(t, &s.extra, s.amount) else { continue };
            lately -= amount;
            if amount < 0 {
                *bought_lately.entry(category).or_default() += 1;
            }
        }
    }
    let began = b.transactions.iter().map(|t| t.date.as_str()).filter(|d| *d <= today).min().and_then(|d| parse(d).ok());
    let span = began.map_or(1, |first| ((day - first).num_days() + 1).clamp(1, AVERAGE_DAYS));
    let average = lately.max(0) / span;

    let scheduled = schedules::read(b)?;
    // Categories a scheduled payment draws from: their money is spoken for, not for the day.
    let billed: HashSet<&str> = scheduled
        .iter()
        .filter(|s| !s.paused && s.transaction.amount < 0)
        .filter_map(|s| match s.transaction.splits.as_slice() {
            [only] => only.category_id.as_deref().filter(|c| !c.is_empty()),
            _ => None,
        })
        .collect();

    let mut categories = Vec::with_capacity(b.categories.len());
    for c in &b.categories {
        let total = totals.get(c.id.as_str()).copied();
        let state = Status::of(c.target, &c.extra, total, &month);
        let available = total.map_or(0, |s| s.available);
        let spent_month = spent.get(c.id.as_str()).copied().unwrap_or(0).max(0);
        let bought = purchases.get(c.id.as_str()).map_or(&[][..], Vec::as_slice);
        let runs_out = (!payment.contains(c.id.as_str()))
            .then(|| running_out(day, days_in_month, available, spent_month, bought))
            .flatten();
        let hidden = c.extra.get("hidden").and_then(Value::as_bool).unwrap_or(false);
        let saving = c.extra.get("goal").and_then(|g| g.get("goal_type")).and_then(Value::as_str).is_some_and(|kind| kind == "TB" || kind == "TBD");
        let everyday = !hidden
            && !payment.contains(c.id.as_str())
            && !billed.contains(c.id.as_str())
            && !saving
            && bought_lately.get(c.id.as_str()).copied().unwrap_or(0) >= EVERYDAY_FROM_COUNT;
        categories.push(WidgetCategory {
            id: c.id.clone(),
            name: c.name.clone(),
            group: c.group.clone(),
            hidden,
            payment: payment.contains(c.id.as_str()),
            assigned: total.map_or(0, |s| s.assigned),
            activity: total.map_or(0, |s| s.activity),
            available,
            status: state.status.into(),
            needed: if state.status == "underfunded" { state.needed } else { 0 },
            progress: state.progress,
            daily: (available > 0 && !payment.contains(c.id.as_str())).then(|| available / i64::from(days_left)),
            spent: spent_month,
            spent_week: spent_week.get(c.id.as_str()).copied().unwrap_or(0).max(0),
            purchases: bought.len(),
            runs_out: runs_out.map(|d| d.to_string()),
            spent_today: spent_today.get(c.id.as_str()).copied().unwrap_or(0).max(0),
            everyday,
            target_required: if c.target > 0 { total.map_or(0, |s| s.target_funding_required) } else { 0 },
            target_funded: if c.target > 0 { total.map_or(0, |s| s.target_funding_funded.max(0)) } else { 0 },
        });
    }

    let names: HashMap<&str, &str> = b.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
    let upcoming = bills(&scheduled, day, &month, &categories, &names)?;
    let payees = quick_payees(b, day, &sides, &names);
    let needs = sides.needs_category(b, today);
    let spending = Spending {
        assigned: categories.iter().filter(|c| !c.payment).map(|c| c.assigned).sum(),
        spent: days.last().copied().unwrap_or(0),
        days,
        today: by_day.last().copied().unwrap_or(0).max(0),
        average,
    };
    let nudges = nudges(summary.ready_to_assign, &month, day, &categories, &upcoming, &needs);
    let (accounts, cash) = accounts(b, &summary, &sides);
    let income = income(b, &scheduled, day, &sides);
    let agenda = agenda(&scheduled, day, &upcoming, income.as_ref())?;
    Ok(Snapshot {
        today: today.into(),
        month,
        days_in_month,
        days_left,
        name: b.name.clone(),
        currency: b.currency.clone(),
        number_format: b.extra.get("numberFormat").cloned().unwrap_or(Value::Null),
        date_format: text(&b.extra, "dateFormat").unwrap_or("iso").to_owned(),
        ready_to_assign: summary.ready_to_assign,
        needs_category: needs.len(),
        assigned: summary.assigned,
        activity: summary.activity,
        available: summary.available,
        spending,
        categories,
        upcoming,
        payees,
        nudges,
        accounts,
        cash,
        net_worth: summary.net_worth,
        runway: (cash > 0 && average > 0).then(|| (cash / average).min(999) as u32),
        recent: recent(b, today, &names),
        income,
        agenda,
        usuals: usuals(b, day, &sides, &names),
    })
}

/// The accounts that aren't archived with their balances, and the budget's own added up.
fn accounts(b: &Budget, summary: &Summary, sides: &Sides) -> (Vec<WidgetAccount>, i64) {
    let balances: HashMap<&str, i64> = summary.accounts.iter().map(|a| (a.id.as_str(), a.balance)).collect();
    let mut cash = 0;
    let mut shown = Vec::new();
    for a in &b.accounts {
        let balance = balances.get(a.id.as_str()).copied().unwrap_or(a.opening_balance);
        let on_budget = sides.on_budget.get(&a.id).copied().unwrap_or(false);
        if on_budget {
            cash += balance;
        }
        if a.archived {
            continue;
        }
        let kind = match a.kind {
            AccountKind::Cash => "cash",
            AccountKind::Credit => "credit",
            AccountKind::Tracking => "tracking",
        };
        shown.push(WidgetAccount { id: a.id.clone(), name: a.name.clone(), kind: kind.into(), on_budget, balance });
    }
    (shown, cash)
}

/// The last transactions entered up to today, newest first; of one day's, the one added last.
fn recent(b: &Budget, today: &str, names: &HashMap<&str, &str>) -> Vec<Recent> {
    let accounts: HashMap<&str, &str> = b.accounts.iter().map(|a| (a.id.as_str(), a.name.as_str())).collect();
    let mut found: Vec<(usize, &Transaction)> = b
        .transactions
        .iter()
        .enumerate()
        .filter(|(_, t)| t.date.as_str() <= today && !ledger::starting_balance(t))
        .collect();
    found.sort_by(|a, b| b.1.date.cmp(&a.1.date).then(b.0.cmp(&a.0)));
    found
        .into_iter()
        .take(MOST_RECENT)
        .map(|(_, t)| {
            let peer = t.transfer_account_id.as_deref().filter(|p| !p.is_empty());
            let category = match t.splits.as_slice() {
                [only] if peer.is_none() => only.category_id.as_deref().filter(|c| !c.is_empty()),
                _ => None,
            };
            Recent {
                id: t.id.clone(),
                date: t.date.clone(),
                payee: t.payee.trim().to_owned(),
                amount: t.amount,
                account_id: t.account_id.clone(),
                account_name: accounts.get(t.account_id.as_str()).map(|n| (*n).to_owned()).unwrap_or_default(),
                category_name: category.and_then(|c| names.get(c)).map(|n| (*n).to_owned()),
                transfer_account: peer.and_then(|p| accounts.get(p)).map(|n| (*n).to_owned()),
                split: t.splits.len() > 1,
            }
        })
        .collect()
}

fn moves_between_accounts(t: &Transaction) -> bool {
    t.transfer_account_id.as_deref().is_some_and(|p| !p.is_empty())
}

/// The next money coming in: the earliest scheduled income (one that's late counts from today),
/// or else a payday worked out from the last ones.
fn income(b: &Budget, scheduled: &[Schedule], day: NaiveDate, sides: &Sides) -> Option<Income> {
    let today = day.to_string();
    let next = scheduled
        .iter()
        .filter(|s| !s.paused && s.transaction.amount > 0 && !moves_between_accounts(&s.transaction))
        .filter(|s| sides.on_budget.get(&s.transaction.account_id).copied().unwrap_or(false))
        .filter_map(|s| s.next_date.clone().map(|date| (date.max(today.clone()), s)))
        .min_by(|a, b| a.0.cmp(&b.0).then(b.1.transaction.amount.cmp(&a.1.transaction.amount)));
    if let Some((date, s)) = next {
        return Some(Income {
            date,
            payee: s.transaction.payee.trim().to_owned(),
            amount: s.transaction.amount,
            schedule_id: Some(s.id.clone()),
            estimated: false,
        });
    }
    estimated_income(b, day, sides)
}

/// With no income scheduled: a payee who paid money in for Unassigned on about the same day of two
/// different months lately is expected on that day next. Of several, the one who pays most.
fn estimated_income(b: &Budget, day: NaiveDate, sides: &Sides) -> Option<Income> {
    let from = (day - Duration::days(INCOME_DAYS)).to_string();
    let today = day.to_string();
    let mut by_payee: HashMap<String, Vec<&Transaction>> = HashMap::new();
    for t in &b.transactions {
        if t.date < from || t.date > today || t.amount <= 0 || t.payee.trim().is_empty() || ledger::starting_balance(t) || moves_between_accounts(t) {
            continue;
        }
        if !sides.on_budget.get(&t.account_id).copied().unwrap_or(false) {
            continue;
        }
        // A refund goes back into its category; income has none.
        if t.splits.iter().any(|s| s.category_id.as_deref().is_some_and(|c| !c.is_empty()) || text(&s.extra, "transferAccountId").is_some()) {
            continue;
        }
        by_payee.entry(t.payee.trim().to_lowercase()).or_default().push(t);
    }
    let mut best: Option<(NaiveDate, &Transaction)> = None;
    for paid in by_payee.values_mut() {
        paid.sort_by(|a, b| a.date.cmp(&b.date));
        let Some(last) = paid.last().copied() else { continue };
        let Ok(last_day) = parse(&last.date) else { continue };
        let steady = paid.iter().any(|t| {
            t.date[..7] != last.date[..7]
                && parse(&t.date).is_ok_and(|d| {
                    let apart = (i64::from(d.day()) - i64::from(last_day.day())).abs();
                    // The 30th and the 1st are a day apart.
                    apart <= INCOME_DAY_SPREAD || apart >= 31 - INCOME_DAY_SPREAD
                })
        });
        if !steady {
            continue;
        }
        let Some(next) = (1..=6).filter_map(|months| last_day.checked_add_months(Months::new(months))).find(|d| *d >= day) else { continue };
        let better = best.as_ref().map_or(true, |(_, t)| (last.amount, t.payee.as_str()) > (t.amount, last.payee.as_str()));
        if better {
            best = Some((next, last));
        }
    }
    best.map(|(date, t)| Income { date: date.to_string(), payee: t.payee.trim().to_owned(), amount: t.amount, schedule_id: None, estimated: true })
}

/// What's scheduled for each of the next 35 days, earliest first: payments and money coming in
/// (a payday worked out from earlier ones too), with the payments Coming up found short marked.
fn agenda(scheduled: &[Schedule], day: NaiveDate, bills: &[Bill], income: Option<&Income>) -> Result<Vec<Due>, String> {
    let today = day.to_string();
    let through = (day + Duration::days(AGENDA_DAYS - 1)).to_string();
    let mut found = Vec::new();
    for s in scheduled {
        if s.paused || s.transaction.amount == 0 || moves_between_accounts(&s.transaction) {
            continue;
        }
        let Some(mut date) = s.next_date.clone() else { continue };
        let mut guard = 0;
        while date.as_str() <= through.as_str() && guard < AGENDA_DAYS {
            let on = date.clone().max(today.clone());
            let short = s.transaction.amount < 0 && bills.iter().any(|b| b.schedule_id == s.id && b.date == on && b.status == "short");
            found.push(Due { date: on, payee: s.transaction.payee.trim().to_owned(), amount: s.transaction.amount.abs(), income: s.transaction.amount > 0, short });
            guard += 1;
            match schedules::next(&date, &s.anchor_date, &s.frequency)? {
                Some(next) => date = next,
                None => break,
            }
        }
    }
    if let Some(expected) = income.filter(|i| i.estimated && i.date <= through) {
        found.push(Due { date: expected.date.clone(), payee: expected.payee.clone(), amount: expected.amount, income: true, short: false });
    }
    found.sort_by(|a, b| a.date.cmp(&b.date).then(b.income.cmp(&a.income)).then(b.amount.cmp(&a.amount)).then(a.payee.cmp(&b.payee)));
    found.truncate(MOST_AGENDA);
    Ok(found)
}

/// When `available` runs out at the pace spent so far this month, if that's at least two days
/// before the month ends. Only for steady spending: enough of the month gone, a few purchases,
/// and none of them most of it (a bill paid once isn't a pace).
fn running_out(day: NaiveDate, days_in_month: u32, available: i64, spent: i64, purchases: &[i64]) -> Option<NaiveDate> {
    if available <= 0 || spent <= 0 || day.day() < PACE_FROM_DAY || purchases.len() < PACE_FROM_COUNT {
        return None;
    }
    let largest = purchases.iter().copied().max().unwrap_or(0);
    if largest * 2 > spent {
        return None;
    }
    let pace = spent as f64 / f64::from(day.day());
    let lasts = (available as f64 / pace).floor() as i64;
    let out = day + Duration::days(lasts);
    (out.month() == day.month() && out.day() + 2 <= days_in_month).then_some(out)
}

/// What Budget's Available pill says of a category (ios/UrBudget/Core/CategoryStatus.swift and
/// its Android and desktop twins): the same rules, so a widget's colour is the app's.
struct Status {
    status: &'static str,
    needed: i64,
    progress: Option<u8>,
}
impl Status {
    fn of(target: i64, extra: &serde_json::Map<String, Value>, s: Option<&CategorySummary>, month: &str) -> Self {
        let goal = extra.get("goal").filter(|g| g.is_object());
        let snoozed = goal
            .and_then(|g| g.get("goal_snoozed_at"))
            .and_then(Value::as_str)
            .is_some_and(|at| at.starts_with(month));
        let balance_target = goal.and_then(|g| g.get("goal_type")).and_then(Value::as_str) == Some("TB");
        let (available, assigned, upcoming, needed_field, credit_over, required, funded) = s.map_or((0, 0, 0, None, 0, 0, 0), |s| {
            (s.available, s.assigned, s.upcoming, Some(s.needed), s.credit_overspending, s.target_funding_required, s.target_funding_funded)
        });
        let commitments = 0.max(-available).max(upcoming - available);
        let needed = if snoozed || balance_target {
            commitments
        } else {
            commitments.max(needed_field.unwrap_or(target - assigned))
        };
        let credit = credit_over > 0 && credit_over >= -available;
        let progress = (target > 0).then(|| {
            if required > 0 {
                ((funded.max(0) as f64 / required as f64) * 100.0).clamp(0.0, 100.0) as u8
            } else if needed > 0 {
                0
            } else {
                100
            }
        });
        let status = if credit {
            "credit"
        } else if available < 0 {
            "negative"
        } else if needed > 0 {
            "underfunded"
        } else if available > 0 {
            "positive"
        } else {
            "zero"
        };
        Status { status, needed, progress }
    }
}

/// Which accounts are the budget's, for deciding what a line spends (ios/UrBudget/Core/Uncategorized.swift).
struct Sides {
    on_budget: HashMap<String, bool>,
    placeholders: HashSet<String>,
}
impl Sides {
    fn new(b: &Budget) -> Self {
        let on_budget = b
            .accounts
            .iter()
            .map(|a| (a.id.clone(), a.kind != AccountKind::Tracking && a.extra.get("onBudget").and_then(Value::as_bool).unwrap_or(true)))
            .collect();
        let mut placeholders: HashSet<String> = ["local-uncategorized".to_owned()].into();
        for c in &b.categories {
            if c.name == "Uncategorized" || c.name == "Uncategorized Transactions" {
                placeholders.insert(c.id.clone());
            }
        }
        Sides { on_budget, placeholders }
    }

    /// The line's amount seen from the budget, or None when it moves nothing across the budget's
    /// edge: a tracking account's own line, or a move between two accounts on the same side.
    fn budget_amount(&self, t: &Transaction, split: &serde_json::Map<String, Value>, line: i64) -> Option<i64> {
        let own = self.on_budget.get(&t.account_id).copied().unwrap_or(false);
        let peer = text(split, "transferAccountId").or(t.transfer_account_id.as_deref().filter(|p| !p.is_empty()));
        let Some(peer) = peer else { return own.then_some(line) };
        let other = self.on_budget.get(peer).copied().unwrap_or(false);
        if own == other {
            None
        } else if own {
            Some(line)
        } else {
            Some(-line)
        }
    }

    /// Whether a line with no category was left for Unassigned on purpose (income).
    fn left_unassigned(t: &Transaction, split: &serde_json::Map<String, Value>, single: bool) -> bool {
        if let Some(marked) = split.get("unassigned").and_then(Value::as_bool) {
            return marked;
        }
        let source = split
            .get("source")
            .filter(|s| s.is_object())
            .or_else(|| single.then(|| t.extra.get("source")).flatten().filter(|s| s.is_object()));
        let name = source.and_then(|s| s.get("category_name")).and_then(Value::as_str).unwrap_or("");
        name == "Inflow: Ready to Assign" || name == "Inflow: To be Budgeted" || t.payee == "Reconciliation adjustment"
    }

    /// The payees of entered transactions that spend money with no category, newest first.
    fn needs_category(&self, b: &Budget, today: &str) -> Vec<String> {
        let mut found: Vec<(&str, &str)> = b
            .transactions
            .iter()
            .filter(|t| t.date.as_str() <= today)
            .filter(|t| {
                let single = t.splits.len() == 1;
                t.splits.iter().any(|s| {
                    if !self.budget_amount(t, &s.extra, s.amount).is_some_and(|a| a < 0) {
                        return false;
                    }
                    match s.category_id.as_deref().filter(|c| !c.is_empty()) {
                        Some(category) => self.placeholders.contains(category),
                        None => !Self::left_unassigned(t, &s.extra, single),
                    }
                })
            })
            .map(|t| (t.date.as_str(), t.payee.as_str()))
            .collect();
        found.sort_by(|a, b| b.0.cmp(a.0));
        found.into_iter().map(|(_, payee)| payee.to_owned()).collect()
    }
}

/// Scheduled payments due in the next two weeks, earliest first, and whether each one's category
/// holds its money. Bills share their category's Available in date order.
fn bills(scheduled: &[Schedule], day: NaiveDate, month: &str, categories: &[WidgetCategory], names: &HashMap<&str, &str>) -> Result<Vec<Bill>, String> {
    let through = (day + Duration::days(UPCOMING_DAYS)).to_string();
    let today = day.to_string();
    let mut found = Vec::new();
    for s in scheduled {
        if s.paused || s.transaction.amount >= 0 || moves_between_accounts(&s.transaction) {
            continue;
        }
        let Some(mut date) = s.next_date.clone() else { continue };
        let mut guard = 0;
        // A missed occurrence is still due: it counts from today.
        while date.as_str() <= through.as_str() && guard < MOST_OCCURRENCES {
            let category = match s.transaction.splits.as_slice() {
                [only] => only.category_id.clone().filter(|c| !c.is_empty()),
                _ => None,
            };
            found.push(Bill {
                schedule_id: s.id.clone(),
                date: date.clone().max(today.clone()),
                payee: s.transaction.payee.clone(),
                amount: -s.transaction.amount,
                category_name: category.as_deref().and_then(|c| names.get(c)).map(|n| (*n).to_owned()),
                category_id: category,
                status: String::new(),
                short: 0,
            });
            guard += 1;
            match schedules::next(&date, &s.anchor_date, &s.frequency)? {
                Some(next) => date = next,
                None => break,
            }
        }
    }
    found.sort_by(|a, b| a.date.cmp(&b.date).then(b.amount.cmp(&a.amount)));
    let mut left: HashMap<&str, i64> = categories.iter().map(|c| (c.id.as_str(), c.available.max(0))).collect();
    for bill in &mut found {
        let Some(category) = bill.category_id.as_deref() else {
            bill.status = "none".into();
            continue;
        };
        if !bill.date.starts_with(month) {
            bill.status = "later".into();
            continue;
        }
        let have = left.get(category).copied().unwrap_or(0);
        bill.short = (bill.amount - have).max(0);
        bill.status = if bill.short > 0 { "short" } else { "funded" }.into();
        if let Some(have) = left.get_mut(category) {
            *have = (*have - bill.amount).max(0);
        }
    }
    found.truncate(MOST_BILLS);
    Ok(found)
}

/// The payees bought from most in the last 90 days, with the last purchase's account, category
/// and amount, for Quick add to fill in.
/// Purchases from the budget's accounts in the last 90 days: money out to a named payee.
fn bought<'a>(b: &'a Budget, day: NaiveDate, sides: &Sides) -> Vec<&'a Transaction> {
    let from = (day - Duration::days(PAYEE_DAYS)).to_string();
    let today = day.to_string();
    let skip = ["Starting Balance", "Starting balance", "Reconciliation adjustment"];
    b.transactions
        .iter()
        .filter(|t| t.date >= from && t.date <= today && t.amount < 0 && !t.payee.trim().is_empty() && !skip.contains(&t.payee.as_str()))
        .filter(|t| !moves_between_accounts(t) && sides.on_budget.get(&t.account_id).copied().unwrap_or(false))
        .collect()
}

/// Purchases entered by hand for the same amount three times inside 30 days, in those days: most
/// often first, one for a payee, each with the account and the one category it was last entered
/// with, so it can be entered again as it is. What a schedule entered isn't one (the schedule
/// enters the next), nor is a bill paid once a month; an archived account's, or one with no
/// category, isn't offered.
fn usuals(b: &Budget, day: NaiveDate, sides: &Sides, names: &HashMap<&str, &str>) -> Vec<Usual> {
    let open: HashSet<&str> = b.accounts.iter().filter(|a| !a.archived).map(|a| a.id.as_str()).collect();
    let mut by_purchase: HashMap<(String, i64), (Vec<NaiveDate>, &Transaction)> = HashMap::new();
    for t in bought(b, day, sides) {
        let (false, Ok(date)) = (t.id.starts_with("scheduled:"), parse(&t.date)) else { continue };
        let entry = by_purchase.entry((t.payee.trim().to_lowercase(), t.amount)).or_insert((Vec::new(), t));
        entry.0.push(date);
        if t.date > entry.1.date {
            entry.1 = t;
        }
    }
    let often = |dates: &mut Vec<NaiveDate>| {
        dates.sort();
        dates.windows(USUAL_FROM_COUNT).any(|run| (run[USUAL_FROM_COUNT - 1] - run[0]).num_days() <= USUAL_WITHIN_DAYS)
    };
    let mut ranked: Vec<(usize, &Transaction)> =
        by_purchase.into_values().filter_map(|(mut dates, last)| often(&mut dates).then_some((dates.len(), last))).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.date.cmp(&a.1.date)).then(a.1.payee.cmp(&b.1.payee)).then(a.1.amount.cmp(&b.1.amount)));
    let mut seen: HashSet<String> = HashSet::new();
    let mut found = Vec::new();
    for (count, t) in ranked {
        let category = match t.splits.as_slice() {
            [only] => only.category_id.as_deref().filter(|c| !c.is_empty() && !sides.placeholders.contains(*c)),
            _ => None,
        };
        let (Some(category), true) = (category, open.contains(t.account_id.as_str())) else { continue };
        let Some(name) = names.get(category) else { continue };
        if !seen.insert(t.payee.trim().to_lowercase()) {
            continue;
        }
        found.push(Usual {
            payee: t.payee.trim().to_owned(),
            amount: -t.amount,
            account_id: t.account_id.clone(),
            category_id: category.to_owned(),
            category_name: (*name).to_owned(),
            count,
        });
        if found.len() == MOST_USUALS {
            break;
        }
    }
    found
}

fn quick_payees(b: &Budget, day: NaiveDate, sides: &Sides, names: &HashMap<&str, &str>) -> Vec<QuickPayee> {
    let mut by_payee: HashMap<String, (usize, &Transaction)> = HashMap::new();
    for t in bought(b, day, sides) {
        let key = t.payee.trim().to_lowercase();
        let entry = by_payee.entry(key).or_insert((0, t));
        entry.0 += 1;
        if t.date > entry.1.date {
            entry.1 = t;
        }
    }
    let mut ranked: Vec<(usize, &Transaction)> = by_payee.into_values().collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.date.cmp(&a.1.date)).then(a.1.payee.cmp(&b.1.payee)));
    ranked
        .into_iter()
        .take(MOST_PAYEES)
        .map(|(count, t)| {
            let category = match t.splits.as_slice() {
                [only] => only.category_id.clone().filter(|c| !c.is_empty()),
                _ => None,
            };
            QuickPayee {
                payee: t.payee.trim().to_owned(),
                account_id: t.account_id.clone(),
                category_name: category.as_deref().and_then(|c| names.get(c)).map(|n| (*n).to_owned()),
                category_id: category,
                amount: -t.amount,
                count,
            }
        })
        .collect()
}

/// What needs the person, most pressing first: more assigned than there is, overspending, bills
/// due this week without their money, transactions without a category, a category running out
/// early, and a new month's money to assign.
fn nudges(ready: i64, month: &str, day: NaiveDate, categories: &[WidgetCategory], bills: &[Bill], needs: &[String]) -> Vec<Nudge> {
    let mut out = Vec::new();
    if ready < 0 {
        out.push(Nudge { kind: "overAssigned".into(), amount: Some(-ready), ..Default::default() });
    }
    let shown = |c: &&WidgetCategory| !c.hidden && !c.payment;
    let mut overspent: Vec<&WidgetCategory> = categories.iter().filter(shown).filter(|c| c.status == "negative").collect();
    overspent.sort_by(|a, b| a.available.cmp(&b.available).then(a.name.cmp(&b.name)));
    for c in overspent.into_iter().take(MOST_OVERSPENT) {
        out.push(Nudge {
            kind: "overspent".into(),
            category_id: Some(c.id.clone()),
            name: Some(c.name.clone()),
            amount: Some(-c.available),
            coverable: ready >= -c.available,
            ..Default::default()
        });
    }
    let soon = (day + Duration::days(BILL_NUDGE_DAYS)).to_string();
    for bill in bills.iter().filter(|b| b.status == "short" && b.date <= soon).take(MOST_BILL_NUDGES) {
        out.push(Nudge {
            kind: "billShort".into(),
            category_id: bill.category_id.clone(),
            name: bill.category_name.clone(),
            payee: Some(bill.payee.clone()),
            schedule_id: Some(bill.schedule_id.clone()),
            date: Some(bill.date.clone()),
            amount: Some(bill.short),
            ..Default::default()
        });
    }
    if !needs.is_empty() {
        let mut payees: Vec<String> = Vec::new();
        for payee in needs {
            if !payee.is_empty() && !payees.contains(payee) {
                payees.push(payee.clone());
            }
            if payees.len() == 2 {
                break;
            }
        }
        out.push(Nudge { kind: "needsCategory".into(), count: Some(needs.len()), payees, ..Default::default() });
    }
    let mut running: Vec<&WidgetCategory> = categories.iter().filter(shown).filter(|c| c.runs_out.is_some()).collect();
    running.sort_by(|a, b| a.runs_out.cmp(&b.runs_out).then(a.name.cmp(&b.name)));
    for c in running.into_iter().take(MOST_RUNNING_OUT) {
        out.push(Nudge {
            kind: "runningOut".into(),
            category_id: Some(c.id.clone()),
            name: Some(c.name.clone()),
            date: c.runs_out.clone(),
            pace: Some(c.spent / i64::from(day.day())),
            daily: c.daily,
            ..Default::default()
        });
    }
    if ready > 0 && day.day() <= NEW_MONTH_DAYS {
        out.push(Nudge { kind: "newMonth".into(), amount: Some(ready), date: Some(format!("{month}-01")), ..Default::default() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn budget(value: Value) -> Budget {
        serde_json::from_value(value).unwrap()
    }

    fn base() -> Value {
        json!({
            "schemaVersion": 2, "name": "Home", "currency": "USD",
            "accounts": [
                {"id":"checking","name":"Checking","kind":"cash","openingBalance":500000,"archived":false},
                {"id":"card","name":"Card","kind":"credit","openingBalance":0,"archived":false},
                {"id":"house","name":"House","kind":"tracking","openingBalance":0,"archived":false}
            ],
            "categories": [
                {"id":"groceries","name":"Groceries","group":"Everyday","target":60000},
                {"id":"dining","name":"Dining out","group":"Everyday","target":25000},
                {"id":"coffee","name":"Coffee","group":"Everyday","target":6000},
                {"id":"phone","name":"Mobile plan","group":"Bills","target":6500},
                {"id":"gifts","name":"Gifts","group":"Saving","target":0,"hidden":true},
                {"id":"card-pay","name":"Card","group":"Credit Card Payments","target":0,"paymentAccountId":"card"}
            ],
            "assignments": [
                {"month":"2026-12","categoryId":"groceries","amount":60000},
                {"month":"2026-12","categoryId":"dining","amount":25000},
                {"month":"2026-12","categoryId":"coffee","amount":6000},
                {"month":"2026-12","categoryId":"phone","amount":5000}
            ],
            "transactions": [
                tx("g1", "2026-12-02", "checking", "Fresh Market", -10000, Some("groceries")),
                tx("g2", "2026-12-06", "checking", "Fresh Market", -12000, Some("groceries")),
                tx("g3", "2026-12-10", "checking", "Fresh Market", -9000, Some("groceries")),
                tx("g4", "2026-12-14", "checking", "Corner shop", -10235, Some("groceries")),
                tx("d1", "2026-12-08", "checking", "Noodle bar", -15400, Some("dining")),
                tx("c1", "2026-12-03", "checking", "Corner Café", -2400, Some("coffee")),
                tx("c2", "2026-12-09", "checking", "Corner Café", -3000, Some("coffee")),
                tx("c3", "2026-12-15", "checking", "Corner Café", -1840, Some("coffee")),
                tx("c4", "2026-12-16", "checking", "Corner Café", -1000, Some("coffee")),
                tx("u1", "2026-12-16", "checking", "Fuel stop", -4500, None),
                tx("u2", "2026-12-12", "card", "Hardware store", -2000, None),
                tx("i1", "2026-12-01", "checking", "Employer", 300000, None),
                tx("f1", "2026-12-20", "checking", "Later", -5000, None),
                tx("t1", "2026-12-05", "house", "Paint", -9000, None)
            ],
            "schedules": [
                {"id":"s-phone","nextDate":"2026-12-20","anchorDate":"2026-01-20","frequency":"monthly","paused":false,
                 "transaction": tx("st1", "2026-12-20", "checking", "Mobile plan", -6500, Some("phone"))},
                {"id":"s-music","nextDate":"2026-12-21","anchorDate":"2026-01-21","frequency":"monthly","paused":false,
                 "transaction": tx("st2", "2026-12-21", "checking", "Streaming", -1199, Some("dining"))},
                {"id":"s-paused","nextDate":"2026-12-18","anchorDate":"2026-01-18","frequency":"monthly","paused":true,
                 "transaction": tx("st3", "2026-12-18", "checking", "Gym", -4000, Some("dining"))}
            ]
        })
    }

    fn tx(id: &str, date: &str, account: &str, payee: &str, amount: i64, category: Option<&str>) -> Value {
        json!({"id":id,"date":date,"accountId":account,"payee":payee,"memo":"","amount":amount,"status":"cleared",
               "splits":[{"categoryId":category,"amount":amount}],"transferAccountId":null,"transferStatus":null})
    }

    fn category<'a>(s: &'a Snapshot, id: &str) -> &'a WidgetCategory {
        s.categories.iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn days_and_daily_shares() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        assert_eq!((s.month.as_str(), s.days_in_month, s.days_left), ("2026-12", 31, 15));
        let dining = category(&s, "dining");
        assert_eq!(dining.available, 9600);
        assert_eq!(dining.daily, Some(640));
        assert_eq!(dining.status, "positive");
        let coffee = category(&s, "coffee");
        assert_eq!((coffee.available, coffee.status.as_str(), coffee.daily), (-2240, "negative", None));
        assert_eq!(coffee.spent, 8240);
        assert_eq!(coffee.purchases, 4);
        // 5,000 assigned of a 6,500 target, with nothing spent: underfunded by the rest.
        let phone = category(&s, "phone");
        assert_eq!((phone.status.as_str(), phone.needed), ("underfunded", 1500));
        assert_eq!(category(&s, "card-pay").payment, true);
        assert_eq!(category(&s, "card-pay").daily, None);
        assert_eq!((s.number_format.clone(), s.date_format.as_str()), (Value::Null, "iso"));
    }

    #[test]
    fn spending_by_day_leaves_out_card_payments_and_the_future() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        assert_eq!(s.spending.days.len(), 17);
        assert_eq!(s.spending.days[0], 0);
        assert_eq!(s.spending.days[1], 10000);
        assert_eq!(s.spending.spent, 10000 + 12000 + 9000 + 10235 + 15400 + 2400 + 3000 + 1840 + 1000);
        assert_eq!(s.spending.assigned, 96000);
    }

    #[test]
    fn spending_today_is_the_days_own_less_its_refunds() {
        let mut value = base();
        let transactions = value["transactions"].as_array_mut().unwrap();
        transactions.push(tx("r1", "2026-12-16", "checking", "Corner Café", 400, Some("coffee")));
        transactions.push(tx("r2", "2026-12-17", "checking", "Fresh Market", 500, Some("groceries")));
        // The coffee less its refund, and not the fuel with no category.
        let s = snapshot(&budget(value.clone()), "2026-12-16").unwrap();
        assert_eq!(s.spending.today, 1000 - 400);
        assert_eq!(s.spending.days[15] - s.spending.days[14], s.spending.today);
        // A day of refunds alone spent nothing; the next day has nothing yet.
        assert_eq!(snapshot(&budget(value.clone()), "2026-12-17").unwrap().spending.today, 0);
        assert_eq!(snapshot(&budget(value), "2026-12-18").unwrap().spending.today, 0);
    }

    #[test]
    fn needs_a_category_counts_spending_only() {
        // Fuel stop and Hardware store; not the income, the future one or the tracking account's.
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        assert_eq!(s.needs_category, 2);
        let nudge = s.nudges.iter().find(|n| n.kind == "needsCategory").unwrap();
        assert_eq!(nudge.count, Some(2));
        assert_eq!(nudge.payees, vec!["Fuel stop".to_owned(), "Hardware store".to_owned()]);
    }

    #[test]
    fn bills_share_their_category_in_date_order() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        let ids: Vec<&str> = s.upcoming.iter().map(|b| b.schedule_id.as_str()).collect();
        // The paused one stays out, and the next month's turns fall after the fortnight.
        assert_eq!(ids, vec!["s-phone", "s-music"]);
        let phone = &s.upcoming[0];
        assert_eq!((phone.status.as_str(), phone.short, phone.amount), ("short", 1500, 6500));
        let music = &s.upcoming[1];
        assert_eq!((music.status.as_str(), music.short), ("funded", 0));
    }

    #[test]
    fn bills_next_month_are_from_next_months_money() {
        let mut value = base();
        value["schedules"].as_array_mut().unwrap().push(json!({"id":"s-rent","nextDate":"2027-01-01","anchorDate":"2026-01-01",
            "frequency":"monthly","paused":false,"transaction": tx("st4", "2027-01-01", "checking", "Rent", -145000, Some("phone"))}));
        let s = snapshot(&budget(value), "2026-12-25").unwrap();
        let rent = s.upcoming.iter().find(|b| b.schedule_id == "s-rent").unwrap();
        assert_eq!((rent.status.as_str(), rent.short), ("later", 0));
        // A missed occurrence is still due: from today.
        assert_eq!(s.upcoming[0].date, "2026-12-25");
        assert_eq!(s.upcoming[0].schedule_id, "s-phone");
    }

    #[test]
    fn nudges_come_most_pressing_first() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        let kinds: Vec<&str> = s.nudges.iter().map(|n| n.kind.as_str()).collect();
        assert_eq!(kinds, vec!["overspent", "billShort", "needsCategory", "runningOut"]);
        let over = &s.nudges[0];
        assert_eq!((over.name.as_deref(), over.amount, over.coverable), (Some("Coffee"), Some(2240), true));
        let bill = &s.nudges[1];
        assert_eq!((bill.payee.as_deref(), bill.amount, bill.date.as_deref()), (Some("Mobile plan"), Some(1500), Some("2026-12-20")));
    }

    #[test]
    fn running_out_needs_a_steady_pace() {
        // Groceries: 41,235 spent over 17 days of four purchases, 18,765 left: about seven days.
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        let groceries = category(&s, "groceries");
        assert_eq!(groceries.runs_out.as_deref(), Some("2026-12-24"));
        let nudge = s.nudges.iter().find(|n| n.kind == "runningOut").unwrap();
        assert_eq!(nudge.name.as_deref(), Some("Groceries"));
        assert_eq!(nudge.pace, Some(41235 / 17));
        // One purchase that's most of the month's spending isn't a pace.
        assert_eq!(category(&s, "dining").runs_out, None);
        // Too early in the month to say.
        let early = snapshot(&budget(base()), "2026-12-04").unwrap();
        assert!(early.categories.iter().all(|c| c.runs_out.is_none()));
    }

    #[test]
    fn hidden_categories_never_nudge() {
        let mut value = base();
        value["transactions"].as_array_mut().unwrap().push(tx("x", "2026-12-10", "checking", "Toy shop", -5000, Some("gifts")));
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        assert_eq!(category(&s, "gifts").status, "negative");
        assert!(s.nudges.iter().all(|n| n.category_id.as_deref() != Some("gifts")));
    }

    #[test]
    fn more_assigned_than_there_is_comes_first() {
        let mut value = base();
        value["assignments"].as_array_mut().unwrap().push(json!({"month":"2026-12","categoryId":"gifts","amount":900000}));
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        assert!(s.ready_to_assign < 0);
        assert_eq!(s.nudges[0].kind, "overAssigned");
        assert_eq!(s.nudges[0].amount, Some(-s.ready_to_assign));
        assert!(!s.nudges.iter().find(|n| n.kind == "overspent").unwrap().coverable);
    }

    #[test]
    fn a_new_months_money_in_its_first_days() {
        let s = snapshot(&budget(base()), "2026-12-02").unwrap();
        let new_month = s.nudges.iter().find(|n| n.kind == "newMonth").unwrap();
        assert_eq!(new_month.amount, Some(s.ready_to_assign));
        assert!(snapshot(&budget(base()), "2026-12-17").unwrap().nudges.iter().all(|n| n.kind != "newMonth"));
    }

    #[test]
    fn quick_add_offers_the_payees_used_most() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        let names: Vec<&str> = s.payees.iter().map(|p| p.payee.as_str()).collect();
        assert_eq!(names[..2], ["Corner Café", "Fresh Market"]);
        let cafe = &s.payees[0];
        assert_eq!((cafe.count, cafe.amount, cafe.category_name.as_deref()), (4, 1000, Some("Coffee")));
        assert!(names.len() <= 4);
        assert!(!names.contains(&"Employer"));
    }

    #[test]
    fn a_snoozed_target_asks_for_nothing_but_bills_still_do() {
        let mut value = base();
        value["categories"][3]["goal"] = json!({"goal_type":"NEED","goal_snoozed_at":"2026-12-03"});
        // The scheduled bill still needs its money.
        let s = snapshot(&budget(value.clone()), "2026-12-17").unwrap();
        assert_eq!((category(&s, "phone").status.as_str(), category(&s, "phone").needed), ("underfunded", 1500));
        value["schedules"] = json!([]);
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        assert_eq!(category(&s, "phone").status, "positive");
        let mut unsnoozed = base();
        unsnoozed["schedules"] = json!([]);
        let s = snapshot(&budget(unsnoozed), "2026-12-17").unwrap();
        assert_eq!(category(&s, "phone").status, "underfunded");
    }

    #[test]
    fn accounts_come_with_the_balances_accounts_shows() {
        let mut value = base();
        value["accounts"].as_array_mut().unwrap().push(json!({"id":"old","name":"Old","kind":"cash","openingBalance":700,"archived":true}));
        let b = budget(value);
        let s = snapshot(&b, "2026-12-17").unwrap();
        let shown: Vec<(&str, &str, bool)> = s.accounts.iter().map(|a| (a.name.as_str(), a.kind.as_str(), a.on_budget)).collect();
        // The archived one isn't listed, but its money is still the budget's.
        assert_eq!(shown, vec![("Checking", "cash", true), ("Card", "credit", true), ("House", "tracking", false)]);
        let summary = engine::calculate_at(&b, "2026-12", "2026-12").unwrap();
        let balance = |id: &str| summary.accounts.iter().find(|a| a.id == id).unwrap().balance;
        assert_eq!(s.accounts[0].balance, balance("checking"));
        assert_eq!(s.accounts[1].balance, -2000);
        assert_eq!(s.cash, balance("checking") + balance("card") + 700);
        assert_eq!(s.net_worth, summary.net_worth);
    }

    #[test]
    fn recent_lists_the_last_entered_newest_first() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        assert_eq!(s.recent.len(), 8);
        let ids: Vec<&str> = s.recent.iter().map(|r| r.id.as_str()).collect();
        // Of the 16th's two, the one added last; nothing dated after today.
        assert_eq!(ids[..4], ["u1", "c4", "c3", "g4"]);
        assert!(!ids.contains(&"f1"));
        let cafe = &s.recent[1];
        assert_eq!((cafe.payee.as_str(), cafe.amount, cafe.account_name.as_str(), cafe.category_name.as_deref()), ("Corner Café", -1000, "Checking", Some("Coffee")));
        assert_eq!(s.recent[0].category_name, None);
    }

    #[test]
    fn a_transfer_in_recent_names_the_other_account() {
        let mut value = base();
        let mut moved = tx("m1", "2026-12-17", "checking", "", -30000, None);
        moved["transferAccountId"] = json!("card");
        moved["transferStatus"] = json!("cleared");
        value["transactions"].as_array_mut().unwrap().push(moved);
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        assert_eq!((s.recent[0].id.as_str(), s.recent[0].transfer_account.as_deref(), s.recent[0].category_name.as_deref()), ("m1", Some("Card"), None));
    }

    #[test]
    fn the_next_income_is_the_scheduled_one() {
        let mut value = base();
        value["schedules"].as_array_mut().unwrap().push(json!({"id":"s-pay","nextDate":"2026-12-27","anchorDate":"2026-01-27",
            "frequency":"monthly","paused":false,"transaction": tx("st5", "2026-12-27", "checking", "Employer", 300000, None)}));
        let s = snapshot(&budget(value.clone()), "2026-12-17").unwrap();
        let income = s.income.unwrap();
        assert_eq!((income.date.as_str(), income.payee.as_str(), income.amount, income.estimated), ("2026-12-27", "Employer", 300000, false));
        assert_eq!(income.schedule_id.as_deref(), Some("s-pay"));
        // One that's late is still expected: from today.
        assert_eq!(snapshot(&budget(value), "2026-12-29").unwrap().income.unwrap().date, "2026-12-29");
    }

    #[test]
    fn a_payday_is_worked_out_from_the_last_ones() {
        // One payment alone says nothing of the next.
        assert_eq!(snapshot(&budget(base()), "2026-12-17").unwrap().income, None);
        let mut value = base();
        let transactions = value["transactions"].as_array_mut().unwrap();
        transactions.push(tx("i0", "2026-10-30", "checking", "Employer", 290000, None));
        transactions.push(tx("i2", "2026-11-02", "checking", "employer ", 295000, None));
        // A refund into a category, and money moved in from another account, aren't income.
        transactions.push(tx("r0", "2026-11-01", "checking", "Fresh Market", 900000, Some("groceries")));
        let s = snapshot(&budget(value.clone()), "2026-12-17").unwrap();
        let income = s.income.unwrap();
        assert_eq!((income.date.as_str(), income.payee.as_str(), income.amount, income.estimated), ("2027-01-01", "Employer", 300000, true));
        assert_eq!(income.schedule_id, None);
        // The calendar marks it too.
        assert!(s.agenda.iter().any(|d| d.income && d.date == "2027-01-01" && d.amount == 300000));
        // A scheduled income comes before a guess.
        value["schedules"].as_array_mut().unwrap().push(json!({"id":"s-pay","nextDate":"2026-12-27","anchorDate":"2026-01-27",
            "frequency":"monthly","paused":false,"transaction": tx("st5", "2026-12-27", "checking", "Side job", 5000, None)}));
        assert_eq!(snapshot(&budget(value), "2026-12-17").unwrap().income.unwrap().payee, "Side job");
    }

    #[test]
    fn the_agenda_covers_five_weeks_of_what_is_scheduled() {
        let mut value = base();
        value["schedules"].as_array_mut().unwrap().push(json!({"id":"s-pay","nextDate":"2026-12-27","anchorDate":"2026-01-27",
            "frequency":"monthly","paused":false,"transaction": tx("st5", "2026-12-27", "checking", "Employer", 300000, None)}));
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        let days: Vec<(&str, &str, bool, bool)> = s.agenda.iter().map(|d| (d.date.as_str(), d.payee.as_str(), d.income, d.short)).collect();
        // Through 20 January: the phone bill twice, the paused gym never, the 21 January streaming not yet.
        assert_eq!(days, vec![
            ("2026-12-20", "Mobile plan", false, true),
            ("2026-12-21", "Streaming", false, false),
            ("2026-12-27", "Employer", true, false),
            ("2027-01-20", "Mobile plan", false, false),
        ]);
        assert_eq!(s.agenda[0].amount, 6500);
    }

    #[test]
    fn a_usual_is_bought_three_times_for_the_same_amount() {
        let mut value = base();
        let transactions = value["transactions"].as_array_mut().unwrap();
        for (id, date) in [("b1", "2026-12-01"), ("b2", "2026-12-08"), ("b3", "2026-12-15")] {
            transactions.push(tx(id, date, "card", "Bus pass", -400, Some("dining")));
        }
        // The same amount three times, but with no category to enter it under.
        for (id, date) in [("k1", "2026-12-01"), ("k2", "2026-12-08"), ("k3", "2026-12-15")] {
            transactions.push(tx(id, date, "checking", "Kiosk", -150, None));
        }
        // A bill paid by hand once a month, and a weekly one its schedule enters.
        for (id, date) in [("y1", "2026-10-05"), ("y2", "2026-11-05"), ("y3", "2026-12-05")] {
            transactions.push(tx(id, date, "checking", "Gym", -3000, Some("dining")));
        }
        for date in ["2026-12-01", "2026-12-08", "2026-12-15"] {
            transactions.push(tx(&format!("scheduled:cleaner:{date}"), date, "checking", "Cleaner", -5000, Some("dining")));
        }
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        // The café's four purchases were four amounts.
        assert_eq!(s.usuals.len(), 1);
        let bus = &s.usuals[0];
        assert_eq!((bus.payee.as_str(), bus.amount, bus.count), ("Bus pass", 400, 3));
        assert_eq!((bus.account_id.as_str(), bus.category_id.as_str(), bus.category_name.as_str()), ("card", "dining", "Dining out"));
    }

    #[test]
    fn everyday_categories_are_bought_from_often_and_have_no_bill() {
        let s = snapshot(&budget(base()), "2026-12-16").unwrap();
        let everyday: Vec<&str> = s.categories.iter().filter(|c| c.everyday).map(|c| c.id.as_str()).collect();
        // Dining out was bought from once and pays for the streaming; the phone plan is a bill.
        assert_eq!(everyday, vec!["groceries", "coffee"]);
        assert_eq!(category(&s, "coffee").spent_today, 1000);
        assert_eq!(category(&s, "groceries").spent_today, 0);
        // A saving target's category isn't for the day, however often it's bought from.
        let mut value = base();
        value["categories"][2]["goal"] = json!({"goal_type":"TB"});
        assert!(!category(&snapshot(&budget(value), "2026-12-16").unwrap(), "coffee").everyday);
    }

    #[test]
    fn an_average_day_and_how_long_the_cash_lasts() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        // 17 days since the first transaction: the month's spending over them.
        assert_eq!(s.spending.average, s.spending.spent / 17);
        assert_eq!(s.runway, Some((s.cash / s.spending.average) as u32));
        // With nothing spent there's no pace to tell by.
        let mut value = base();
        value["transactions"] = json!([tx("i1", "2026-12-01", "checking", "Employer", 300000, None)]);
        let quiet = snapshot(&budget(value), "2026-12-17").unwrap();
        assert_eq!((quiet.spending.average, quiet.runway), (0, None));
    }

    #[test]
    fn a_target_comes_with_what_it_asks_for() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        let phone = category(&s, "phone");
        assert_eq!((phone.target_required, phone.target_funded, phone.progress), (6500, 5000, Some(76)));
        assert_eq!((category(&s, "gifts").target_required, category(&s, "gifts").progress), (0, None));
    }
}
