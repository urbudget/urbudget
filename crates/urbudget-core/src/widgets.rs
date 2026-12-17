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

/// How far ahead Coming up looks, whatever the phone's warning window.
const UPCOMING_DAYS: i64 = 14;
/// How near a short bill must be to become a nudge: each phone's choice (Settings › Widgets), 7
/// for a caller that doesn't say.
pub const BILL_NUDGE_CHOICES: [u32; 3] = [3, 7, 14];
pub const DEFAULT_BILL_NUDGE_DAYS: u32 = 7;
/// Most bills Coming up lists, and occurrences of one schedule it lists.
const MOST_BILLS: usize = 8;
const MOST_OCCURRENCES: usize = 4;
/// Most occurrences of one schedule worked out, missed ones included: a bound on the work, far
/// past what the window holds (a daily bill's 15) so a year of missed days still counts.
const MOST_OCCURRENCE_WORK: usize = 400;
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
    /// The warning window the nudges were worked out with (3, 7 or 14 days), so a phone can tell
    /// a file written before its setting changed.
    pub bill_nudge_days: u32,
    /// Bills due in Coming up's two weeks that `upcoming` doesn't list (past its eight, or past
    /// four of one schedule), and short bills inside the warning window past the three nudges.
    /// Counted from every eligible bill before any limit; 0 in a file an earlier app wrote.
    pub more_bills: usize,
    pub more_bill_warnings: usize,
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

/// A scheduled payment due soon: one occurrence of it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    /// The schedule it's an occurrence of; none for an obligation with no schedule (a loan's).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    /// The day it sorts by: its due date, or today for one that's late (legacy, clamped).
    pub date: String,
    /// The day it was due, which `date` moves to today once it's late: overdue when it's before
    /// the snapshot's `today` (B08).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    pub payee: String,
    /// What it takes (positive).
    pub amount: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    /// Legacy: funded, short (by `short`), later (due next month, its money not known yet) or
    /// none (no single category, or its money otherwise unknown). Unknown is never short.
    pub status: String,
    pub short: i64,
    /// funded, short or unknown (`Funding`).
    pub funding_status: String,
    /// What it's short of (0 when funded); none when that isn't known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortfall: Option<i64>,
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
/// billShort (schedule, category, payee, date, due date, amount short), needsCategory (count, payees),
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
    /// A billShort's own due date, which `date` moves to today once it's late.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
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

/// What a phone asks the snapshot to follow: its own settings, never the budget's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// How near a short bill must be to become a nudge: 3, 7 or 14 days, the day itself included.
    pub bill_nudge_days: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { bill_nudge_days: DEFAULT_BILL_NUDGE_DAYS }
    }
}

impl Options {
    /// The window a phone asked for: 7 when it didn't say, and an error for any but 3, 7 or 14.
    pub fn with_bill_nudge_days(days: Option<i64>) -> Result<Self, String> {
        match days {
            None => Ok(Options::default()),
            Some(days) => BILL_NUDGE_CHOICES
                .iter()
                .copied()
                .find(|choice| i64::from(*choice) == days)
                .map(|bill_nudge_days| Options { bill_nudge_days })
                .ok_or_else(|| format!("Invalid billNudgeDays: {days}")),
        }
    }
}

/// `widgetSnapshot`: `today`, and the phone's `billNudgeDays` (3, 7 or 14; 7 when it's missing).
pub fn snapshot_request(b: &Budget, p: &Value) -> Result<Snapshot, String> {
    let today: String = crate::commands::required(p, "today")?;
    let options = Options::with_bill_nudge_days(crate::commands::optional(p, "billNudgeDays")?)?;
    snapshot_with(b, &today, options)
}

/// The budget on `today` (YYYY-MM-DD), in that day's month, with a week's warning window.
pub fn snapshot(b: &Budget, today: &str) -> Result<Snapshot, String> {
    snapshot_with(b, today, Options::default())
}

/// The budget on `today` (YYYY-MM-DD), in that day's month, as `options` ask.
pub fn snapshot_with(b: &Budget, today: &str, options: Options) -> Result<Snapshot, String> {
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
        let period = total.and_then(|s| s.target_period);
        let available = total.map_or(0, |s| s.available);
        let needed = total.map_or(0, |s| s.needed);
        let status = if available < 0 {
            if total.is_some_and(|s| s.credit_overspending >= -available) { "credit" } else { "negative" }
        } else if needed > 0 { "underfunded" } else if available > 0 { "positive" } else { "zero" };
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
            status: status.into(),
            needed: if status == "underfunded" { needed } else { 0 },
            progress: total.and_then(|s| s.target_progress),
            daily: (available > 0 && !payment.contains(c.id.as_str())).then(|| available / i64::from(days_left)),
            spent: spent_month,
            spent_week: spent_week.get(c.id.as_str()).copied().unwrap_or(0).max(0),
            purchases: bought.len(),
            runs_out: runs_out.map(|d| d.to_string()),
            spent_today: spent_today.get(c.id.as_str()).copied().unwrap_or(0).max(0),
            everyday,
            target_required: period.map_or(0, |p| p.total),
            target_funded: period.map_or(0, |p| p.funded),
        });
    }

    let names: HashMap<&str, &str> = b.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
    // Every bill of the fortnight with its money worked out, then what Coming up and the nudges
    // show of them, each counting what it leaves out.
    let due = bills(&scheduled, day, &month, &categories, &names)?;
    let (upcoming, more_bills) = coming_up(&due);
    let warnings = bill_warnings(&due, day, options.bill_nudge_days);
    let payees = quick_payees(b, day, &sides, &names);
    let needs = sides.needs_category(b, today);
    let spending = Spending {
        assigned: categories.iter().filter(|c| !c.payment).map(|c| c.assigned).sum(),
        spent: days.last().copied().unwrap_or(0),
        days,
        today: by_day.last().copied().unwrap_or(0).max(0),
        average,
    };
    let nudges = nudges(summary.ready_to_assign, &month, day, &categories, &warnings, &needs);
    let (accounts, cash) = accounts(b, &summary, &sides);
    let income = income(b, &scheduled, day, &sides);
    let agenda = agenda(&scheduled, day, &due, income.as_ref())?;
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
        bill_nudge_days: options.bill_nudge_days,
        more_bills,
        more_bill_warnings: warnings.len().saturating_sub(MOST_BILL_NUDGES),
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
            // The occurrence by its schedule and its own due date: several late ones all sort to today.
            let short = s.transaction.amount < 0
                && bills.iter().any(|b| b.schedule_id.as_deref() == Some(s.id.as_str()) && b.due_date.as_deref() == Some(date.as_str()) && b.funding_status == "short");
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

/// Every scheduled payment due in the next two weeks, earliest first, and how each one's money
/// stands: missed ones too (from today, with the day they were due), and every occurrence of a
/// schedule, not only the four Coming up lists, since the fifth may be the one that's short.
/// Nothing here is cut for display: `coming_up` and `bill_warnings` take theirs from all of it.
fn bills(scheduled: &[Schedule], day: NaiveDate, month: &str, categories: &[WidgetCategory], names: &HashMap<&str, &str>) -> Result<Vec<Bill>, String> {
    let through = (day + Duration::days(UPCOMING_DAYS)).to_string();
    let today = day.to_string();
    let mut found = Vec::new();
    for s in scheduled {
        if s.paused || s.transaction.amount >= 0 || moves_between_accounts(&s.transaction) {
            continue;
        }
        let Some(mut date) = s.next_date.clone() else { continue };
        let category = match s.transaction.splits.as_slice() {
            [only] => only.category_id.clone().filter(|c| !c.is_empty()),
            _ => None,
        };
        let mut worked = 0;
        // A missed occurrence is still due: it sorts from today, and keeps the day it was due.
        while date.as_str() <= through.as_str() && worked < MOST_OCCURRENCE_WORK {
            found.push(Bill {
                schedule_id: Some(s.id.clone()),
                date: date.clone().max(today.clone()),
                due_date: Some(date.clone()),
                payee: s.transaction.payee.clone(),
                amount: -s.transaction.amount,
                category_name: category.as_deref().and_then(|c| names.get(c)).map(|n| (*n).to_owned()),
                category_id: category.clone(),
                status: String::new(),
                short: 0,
                funding_status: String::new(),
                shortfall: None,
            });
            worked += 1;
            match schedules::next(&date, &s.anchor_date, &s.frequency)? {
                Some(next) => date = next,
                None => break,
            }
        }
    }
    // Earliest first; of one day's, the one due longest ago, then the largest, then by schedule.
    found.sort_by(|a, b| {
        a.date.cmp(&b.date).then(a.due_date.cmp(&b.due_date)).then(b.amount.cmp(&a.amount)).then(a.schedule_id.cmp(&b.schedule_id))
    });
    let funded = funding(&found, month, categories);
    for (bill, funding) in found.iter_mut().zip(funded) {
        bill.set_funding(funding, month);
    }
    Ok(found)
}

/// How a bill's money stands (plan 8.5): known to be there, known to be short by a positive
/// amount (partly funded included), or not known from what the budget says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Funding {
    Funded,
    Short(i64),
    Unknown,
}

/// How each of `bills` (in due order) is funded, one result per bill. The one place the widgets
/// decide it, so the shared reservation result (brief 07: a later month's own assignments, carry
/// and earlier claims, B07) can take this function's place without changing what reads it.
///
/// For now: this month's bills share their category's Available in due order, each unit once. A
/// bill due in a later month can't be judged from this month's money (B07), and one with no single
/// category, or a category the budget doesn't have, has nothing to check: both are unknown, which
/// is never a shortfall.
fn funding(bills: &[Bill], month: &str, categories: &[WidgetCategory]) -> Vec<Funding> {
    let mut left: HashMap<&str, i64> = categories.iter().map(|c| (c.id.as_str(), c.available.max(0))).collect();
    bills
        .iter()
        .map(|bill| {
            let Some(have) = bill.category_id.as_deref().and_then(|c| left.get_mut(c)) else { return Funding::Unknown };
            if !bill.date.starts_with(month) {
                return Funding::Unknown;
            }
            let gap = bill.amount - *have;
            *have = (*have - bill.amount).max(0);
            if gap > 0 { Funding::Short(gap) } else { Funding::Funded }
        })
        .collect()
}

impl Bill {
    /// Its funding as the new fields say it, and the legacy `status` and `short` an earlier
    /// widget reads: unknown is `later` for a later month's bill and `none` otherwise, never short.
    fn set_funding(&mut self, funding: Funding, month: &str) {
        let (status, short, known, shortfall) = match funding {
            Funding::Funded => ("funded", 0, "funded", Some(0)),
            Funding::Short(gap) => ("short", gap, "short", Some(gap)),
            Funding::Unknown if self.category_id.is_some() && !self.date.starts_with(month) => ("later", 0, "unknown", None),
            Funding::Unknown => ("none", 0, "unknown", None),
        };
        self.status = status.into();
        self.short = short;
        self.funding_status = known.into();
        self.shortfall = shortfall;
    }
}

/// What Coming up lists of `bills`: the first eight, at most four of any one schedule; and how
/// many bills of the fortnight that leaves out.
fn coming_up(bills: &[Bill]) -> (Vec<Bill>, usize) {
    let mut per_schedule: HashMap<Option<&str>, usize> = HashMap::new();
    let mut shown = Vec::new();
    for bill in bills {
        if shown.len() == MOST_BILLS {
            break;
        }
        let count = per_schedule.entry(bill.schedule_id.as_deref()).or_default();
        // An obligation with no schedule is its own.
        if bill.schedule_id.is_some() && *count >= MOST_OCCURRENCES {
            continue;
        }
        *count += 1;
        shown.push(bill.clone());
    }
    let more = bills.len() - shown.len();
    (shown, more)
}

/// The short bills a nudge warns about: known to be short and due within `days` (the last day
/// included; a late one counts from today), earliest first. Funded and unknown ones never are.
fn bill_warnings(bills: &[Bill], day: NaiveDate, days: u32) -> Vec<&Bill> {
    let soon = (day + Duration::days(i64::from(days))).to_string();
    bills.iter().filter(|b| b.funding_status == "short" && b.date <= soon).collect()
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
/// due within the warning window without their money, transactions without a category, a
/// category running out early, and a new month's money to assign.
fn nudges(ready: i64, month: &str, day: NaiveDate, categories: &[WidgetCategory], warnings: &[&Bill], needs: &[String]) -> Vec<Nudge> {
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
    for bill in warnings.iter().take(MOST_BILL_NUDGES) {
        out.push(Nudge {
            kind: "billShort".into(),
            category_id: bill.category_id.clone(),
            name: bill.category_name.clone(),
            payee: Some(bill.payee.clone()),
            schedule_id: bill.schedule_id.clone(),
            date: Some(bill.date.clone()),
            due_date: bill.due_date.clone(),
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
        let ids: Vec<&str> = s.upcoming.iter().filter_map(|b| b.schedule_id.as_deref()).collect();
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
        let rent = s.upcoming.iter().find(|b| b.schedule_id.as_deref() == Some("s-rent")).unwrap();
        assert_eq!((rent.status.as_str(), rent.short), ("later", 0));
        // Next month's money isn't known from this month's: unknown, never short.
        assert_eq!((rent.funding_status.as_str(), rent.shortfall), ("unknown", None));
        // A missed occurrence is still due: from today, with the day it was due.
        assert_eq!(s.upcoming[0].date, "2026-12-25");
        assert_eq!(s.upcoming[0].due_date.as_deref(), Some("2026-12-20"));
        assert_eq!(s.upcoming[0].schedule_id.as_deref(), Some("s-phone"));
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
    fn widget_progress_matches_the_full_goal_even_when_this_month_is_paid() {
        let mut value = base();
        value["schedules"] = json!([]);
        value["categories"][3]["target"] = json!(20_000);
        value["categories"][3]["goal"] = json!({"goal_type":"TBD","goal_creation_month":"2026-12-01","goal_target_date":"2027-03-31"});
        let s = snapshot(&budget(value.clone()), "2026-12-17").unwrap();
        let phone = category(&s, "phone");
        assert_eq!((phone.needed, phone.target_funded, phone.target_required, phone.progress), (0, 5_000, 20_000, Some(25)));
        value["categories"][3]["goal"]["goal_snoozed_at"] = json!("2026-12-01");
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        let phone = category(&s, "phone");
        assert_eq!((phone.target_funded, phone.target_required, phone.progress), (0, 0, None));
    }

    #[test]
    fn a_target_comes_with_what_it_asks_for() {
        let s = snapshot(&budget(base()), "2026-12-17").unwrap();
        let phone = category(&s, "phone");
        assert_eq!((phone.target_required, phone.target_funded, phone.progress), (6500, 5000, Some(76)));
        assert_eq!((category(&s, "gifts").target_required, category(&s, "gifts").progress), (0, None));
    }

    /// A budget with one cash account and a category for bills holding `available`, and these
    /// one-off payments from it: (id, due date, amount, category).
    fn billed(available: i64, payments: &[(&str, &str, i64, &str)]) -> Value {
        let schedules: Vec<Value> = payments
            .iter()
            .map(|(id, date, amount, category)| {
                json!({"id":id,"nextDate":date,"anchorDate":date,"frequency":"never","paused":false,
                       "transaction": tx(&format!("t-{id}"), date, "checking", &format!("Payee {id}"), -amount, Some(category))})
            })
            .collect();
        json!({
            "schemaVersion": 2, "name": "Bills", "currency": "SAR",
            "accounts": [{"id":"checking","name":"Checking","kind":"cash","openingBalance":30000,"archived":false}],
            "categories": [
                {"id":"bills","name":"Bills","group":"Bills","target":0},
                {"id":"other","name":"Other","group":"Bills","target":0}
            ],
            "assignments": [{"month":"2026-12","categoryId":"bills","amount":available}],
            "transactions": [],
            "schedules": schedules
        })
    }

    fn warned(s: &Snapshot) -> Vec<&str> {
        s.nudges.iter().filter(|n| n.kind == "billShort").filter_map(|n| n.schedule_id.as_deref()).collect()
    }

    fn with_days(value: &Value, today: &str, days: u32) -> Snapshot {
        snapshot_with(&budget(value.clone()), today, Options { bill_nudge_days: days }).unwrap()
    }

    #[test]
    fn the_warning_window_takes_its_last_day_and_not_the_next() {
        // From 1 December: a short bill due exactly 3, 7 or 14 days ahead, and one a day later.
        let value = billed(0, &[
            ("d3", "2026-12-04", 1000, "bills"), ("d4", "2026-12-05", 1000, "bills"),
            ("d7", "2026-12-08", 1000, "bills"), ("d8", "2026-12-09", 1000, "bills"),
            ("d14", "2026-12-15", 1000, "bills"), ("d15", "2026-12-16", 1000, "bills"),
        ]);
        let three = with_days(&value, "2026-12-01", 3);
        assert_eq!(warned(&three), vec!["d3"]);
        assert_eq!((three.bill_nudge_days, three.more_bill_warnings), (3, 0));
        let seven = with_days(&value, "2026-12-01", 7);
        assert_eq!(warned(&seven), vec!["d3", "d4", "d7"]);
        assert_eq!(seven.more_bill_warnings, 0);
        let fourteen = with_days(&value, "2026-12-01", 14);
        // Three nudges at most; d8 and d14 are the two more, and d15 is past the window (and Coming up's).
        assert_eq!(warned(&fourteen), vec!["d3", "d4", "d7"]);
        assert_eq!(fourteen.more_bill_warnings, 2);
        assert!(fourteen.upcoming.iter().all(|b| b.schedule_id.as_deref() != Some("d15")));
        // Coming up's fortnight is the same whatever the window.
        assert_eq!(three.upcoming, fourteen.upcoming);
        assert_eq!(three.more_bills, fourteen.more_bills);
        // Only the window changes: an older caller's week is the same as asking for seven days.
        assert_eq!(snapshot(&budget(value.clone()), "2026-12-01").unwrap(), seven);
        // One day past each window, with only that bill: no warning.
        for (days, beyond) in [(3, "d4"), (7, "d8"), (14, "d15")] {
            let date = ["2026-12-05", "2026-12-09", "2026-12-16"][[3, 7, 14].iter().position(|d| *d == days).unwrap()];
            let alone = billed(0, &[(beyond, date, 1000, "bills")]);
            assert!(warned(&with_days(&alone, "2026-12-01", days)).is_empty(), "{days} days");
        }
    }

    #[test]
    fn nine_short_bills_on_one_day_show_three_and_count_six_more() {
        let ids = ["b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9"];
        let payments: Vec<(&str, &str, i64, &str)> = ids.iter().map(|id| (*id, "2026-12-20", 1000, "bills")).collect();
        let s = with_days(&billed(0, &payments), "2026-12-17", 7);
        assert!(s.upcoming.iter().all(|b| b.funding_status == "short"));
        assert_eq!((s.upcoming.len(), s.more_bills), (8, 1));
        assert_eq!(warned(&s).len(), 3);
        assert_eq!(s.more_bill_warnings, 6);
    }

    #[test]
    fn two_bills_share_one_envelope_once() {
        let s = with_days(&billed(1500, &[("a", "2026-12-18", 1000, "bills"), ("b", "2026-12-19", 1000, "bills")]), "2026-12-17", 7);
        let standing: Vec<(&str, Option<i64>)> = s.upcoming.iter().map(|b| (b.funding_status.as_str(), b.shortfall)).collect();
        // The first takes 1,000 of the 1,500; the second has the 500 left, 500 short.
        assert_eq!(standing, vec![("funded", Some(0)), ("short", Some(500))]);
        assert_eq!(warned(&s), vec!["b"]);
    }

    #[test]
    fn a_short_bill_after_eight_funded_ones_still_warns() {
        let mut payments: Vec<(String, String, i64, &str)> =
            (18..=25).map(|d| (format!("f{d}"), format!("2026-12-{d}"), 1000, "bills")).collect();
        // Day 12 from the 17th, from a category with nothing in it.
        payments.push(("late".into(), "2026-12-29".into(), 2500, "other"));
        let borrowed: Vec<(&str, &str, i64, &str)> = payments.iter().map(|(i, d, a, c)| (i.as_str(), d.as_str(), *a, *c)).collect();
        let value = billed(8000, &borrowed);
        let fortnight = with_days(&value, "2026-12-17", 14);
        // Coming up lists the eight funded ones; the short one is the one more.
        assert_eq!(fortnight.upcoming.len(), 8);
        assert!(fortnight.upcoming.iter().all(|b| b.funding_status == "funded"));
        assert_eq!(fortnight.more_bills, 1);
        assert_eq!(warned(&fortnight), vec!["late"]);
        let nudge = fortnight.nudges.iter().find(|n| n.kind == "billShort").unwrap();
        assert_eq!((nudge.amount, nudge.date.as_deref(), nudge.due_date.as_deref()), (Some(2500), Some("2026-12-29"), Some("2026-12-29")));
        // A week's window doesn't reach day 12.
        let week = with_days(&value, "2026-12-17", 7);
        assert!(warned(&week).is_empty());
        assert_eq!(week.more_bill_warnings, 0);
    }

    #[test]
    fn a_fifth_occurrence_after_four_funded_ones_is_short() {
        let mut value = billed(4000, &[]);
        value["schedules"] = json!([{"id":"daily","nextDate":"2026-12-17","anchorDate":"2026-12-17","frequency":"daily","paused":false,
            "transaction": tx("td", "2026-12-17", "checking", "Lunch", -1000, Some("bills"))}]);
        let s = with_days(&value, "2026-12-17", 7);
        // Coming up lists four of the schedule; the other eleven of the fortnight are more.
        assert_eq!(s.upcoming.len(), 4);
        assert!(s.upcoming.iter().all(|b| b.funding_status == "funded"));
        assert_eq!(s.more_bills, 11);
        // The fifth, on the 21st, is the first short one; the 21st to the 24th are four warnings.
        let nudges: Vec<(Option<&str>, Option<i64>)> =
            s.nudges.iter().filter(|n| n.kind == "billShort").map(|n| (n.due_date.as_deref(), n.amount)).collect();
        assert_eq!(nudges, vec![(Some("2026-12-21"), Some(1000)), (Some("2026-12-22"), Some(1000)), (Some("2026-12-23"), Some(1000))]);
        assert_eq!(s.more_bill_warnings, 1);
    }

    #[test]
    fn a_missed_bill_keeps_the_day_it_was_due() {
        // 90 SAR due 18 December, never entered (automatic entry off): 300 SAR in the account.
        let value = billed(0, &[("s90", "2026-12-18", 9000, "bills")]);
        for (today, date, overdue) in [("2026-12-17", "2026-12-18", false), ("2026-12-18", "2026-12-18", false), ("2026-12-19", "2026-12-19", true)] {
            let s = with_days(&value, today, 7);
            let bill = &s.upcoming[0];
            assert_eq!(bill.date, date, "{today}");
            assert_eq!(bill.due_date.as_deref(), Some("2026-12-18"), "{today}");
            assert_eq!(bill.due_date.as_deref().unwrap() < s.today.as_str(), overdue, "{today}");
            // Reading never enters it: the account still has its 300.
            assert_eq!(s.cash, 30000);
            assert_eq!(s.accounts[0].balance, 30000);
            let nudge = s.nudges.iter().find(|n| n.kind == "billShort").unwrap();
            assert_eq!((nudge.date.as_deref(), nudge.due_date.as_deref()), (Some(date), Some("2026-12-18")));
        }
        // On the 19th the calendar marks it on today, short, for its own occurrence.
        let s = with_days(&value, "2026-12-19", 7);
        assert_eq!(s.agenda.first().map(|d| (d.date.as_str(), d.short)), Some(("2026-12-19", true)));
        // Two missed occurrences of one schedule are two bills, each with its own day.
        let mut monthly = billed(0, &[]);
        monthly["schedules"] = json!([{"id":"m","nextDate":"2026-11-18","anchorDate":"2026-01-18","frequency":"monthly","paused":false,
            "transaction": tx("tm", "2026-11-18", "checking", "Rent", -9000, Some("bills"))}]);
        let s = with_days(&monthly, "2026-12-19", 7);
        let due: Vec<(&str, Option<&str>)> = s.upcoming.iter().map(|b| (b.date.as_str(), b.due_date.as_deref())).collect();
        assert_eq!(due, vec![("2026-12-19", Some("2026-11-18")), ("2026-12-19", Some("2026-12-18"))]);
    }

    #[test]
    fn next_months_bill_is_unknown_and_never_short() {
        // B07 before the shared reservations: on 30 December a 1 January bill from an empty
        // category is unknown, not short, and no nudge says so from December's money alone.
        let value = billed(0, &[("jan", "2027-01-01", 9000, "bills")]);
        let s = with_days(&value, "2026-12-30", 7);
        let bill = &s.upcoming[0];
        assert_eq!((bill.status.as_str(), bill.short, bill.funding_status.as_str(), bill.shortfall), ("later", 0, "unknown", None));
        assert!(warned(&s).is_empty());
        assert_eq!(s.more_bill_warnings, 0);
    }

    #[test]
    fn legacy_fields_stay_as_earlier_widgets_read_them() {
        let mut value = billed(1000, &[("ok", "2026-12-18", 1000, "bills"), ("short", "2026-12-19", 700, "bills")]);
        let mut split = tx("ts", "2026-12-21", "checking", "Split bill", -400, Some("bills"));
        split["splits"] = json!([{"categoryId":"bills","amount":-200},{"categoryId":"other","amount":-200}]);
        value["schedules"].as_array_mut().unwrap().push(json!({"id":"split","nextDate":"2026-12-21","anchorDate":"2026-12-21",
            "frequency":"never","paused":false,"transaction": split}));
        let s = with_days(&value, "2026-12-17", 7);
        let json = serde_json::to_value(&s).unwrap();
        let rows: Vec<(String, String, i64, String, Option<i64>)> = json["upcoming"].as_array().unwrap().iter().map(|b| (
            b["scheduleId"].as_str().unwrap().to_owned(), b["status"].as_str().unwrap().to_owned(), b["short"].as_i64().unwrap(),
            b["fundingStatus"].as_str().unwrap().to_owned(), b.get("shortfall").and_then(Value::as_i64),
        )).collect();
        assert_eq!(rows, vec![
            ("ok".into(), "funded".into(), 0, "funded".into(), Some(0)),
            ("short".into(), "short".into(), 700, "short".into(), Some(700)),
            // A split has no one category to check: unknown, never short.
            ("split".into(), "none".into(), 0, "unknown".into(), None),
        ]);
        let first = &json["upcoming"][0];
        assert_eq!((first["date"].as_str(), first["dueDate"].as_str()), (Some("2026-12-18"), Some("2026-12-18")));
        assert!(json["upcoming"][2].get("shortfall").is_none());
        assert_eq!((json["billNudgeDays"].as_u64(), json["moreBills"].as_u64(), json["moreBillWarnings"].as_u64()), (Some(7), Some(0), Some(0)));
        let nudge = json["nudges"].as_array().unwrap().iter().find(|n| n["kind"] == "billShort").unwrap();
        assert_eq!((nudge["scheduleId"].as_str(), nudge["date"].as_str(), nudge["dueDate"].as_str()), (Some("short"), Some("2026-12-19"), Some("2026-12-19")));
    }

    #[test]
    fn the_command_takes_the_phones_window() {
        let b = budget(billed(0, &[("d10", "2026-12-11", 1000, "bills")]));
        let ask = |params: Value| crate::commands::read(&b, "widgetSnapshot", &params);
        let days = |params: Value| ask(params).unwrap()["billNudgeDays"].as_u64();
        assert_eq!(days(json!({"today":"2026-12-01"})), Some(7));
        assert_eq!(days(json!({"today":"2026-12-01","billNudgeDays":null})), Some(7));
        for choice in [3, 7, 14] {
            assert_eq!(days(json!({"today":"2026-12-01","billNudgeDays":choice})), Some(choice));
        }
        let fourteen = ask(json!({"today":"2026-12-01","billNudgeDays":14})).unwrap();
        assert!(fourteen["nudges"].as_array().unwrap().iter().any(|n| n["kind"] == "billShort"));
        for wrong in [json!(5), json!(0), json!(-7), json!("7"), json!(7.5)] {
            let error = ask(json!({"today":"2026-12-01","billNudgeDays":wrong})).unwrap_err();
            assert!(error.contains("billNudgeDays"), "{error}");
        }
    }
}
