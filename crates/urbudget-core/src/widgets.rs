//! What the phones' home-screen widgets show (iPhone's WidgetKit, Android's Glance): one picture of
//! the open budget on a day, worked out here so both phones show the same figures, the same share
//! of a category for each day left, and the same nudges. The apps put the amounts and words in the
//! budget's format and language; this decides what they are.
//!
//! Bills come from the engine's one timeline (plan 8.5): `occurrences::read` lists what is due
//! (schedules' occurrences, missed ones included, and planned loan installments) and
//! `funding::reserve` allocates each category's money to them once, in due order, with later
//! months' carry, assignments and earlier claims. Coming up, Next bill, the short-bill nudges and
//! the bill calendar all read that one result.
use crate::calendar::CalculationContext;
use crate::domain::{AccountKind, Budget, CategorySummary, Summary, Transaction};
use crate::funding::{self, Reservation, Status};
use crate::occurrences::{Key, Source};
use crate::schedules::Schedule;
use crate::subcategories::{Index, Lines};
use crate::{engine, ledger, payee_rules, schedules, t};
use chrono::{Datelike, Duration, Months, NaiveDate};
use serde::Serialize;
use serde_json::{json, Value};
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
/// Most bills of one schedule or loan, missed ones included, the earliest first: a bound on the
/// work, far past what the window holds (a daily bill's 15) so a year of missed days still counts.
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
    /// Envelopes' order, the ids of the categories that aren't hidden or a card's payment
    /// (`attention_order`). Absent from a file an earlier app wrote.
    pub attention: Vec<String>,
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
    /// What its target asks for and what it has of that, like for like (0 with no target). A
    /// linked loan goal's are its effective target's (funding.rs), as Budget shows them.
    pub target_required: i64,
    pub target_funded: i64,
    /// A linked loan goal's envelope (plan 9.9): its money is held for the loan's payments, so it
    /// has no share for the day and isn't everyday spending. Absent when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loan: bool,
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
    /// That line's subcategory, as saved (archived too), for the row to show the path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_name: Option<String>,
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
    /// A projection from the user's payday or earlier receipts.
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
    /// The category it was last entered with: the parent, whatever subcategory that purchase had.
    pub category_id: String,
    pub category_name: String,
    /// The subcategory the payee's explicit rule or saved default gives under exactly that
    /// category, when it's active (plan 3.6, A22): never one learned from earlier purchases. A tap
    /// checks it again (`usual_child_request`) and saves the category alone if it changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_name: Option<String>,
    pub count: usize,
}

/// A payment due soon: one occurrence of a schedule, or a planned loan installment's payment.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bill {
    /// The schedule it's an occurrence of; none for an obligation with no schedule (a loan
    /// plan's payment outside any schedule, opened in the loan's account).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    /// The loan it pays: a plan's own payment, or a schedule linked to the plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_account_id: Option<String>,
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
    /// Of `amount`, what is only a voluntary extra (a loan plan's unscheduled extra): a shortfall
    /// within it isn't a short bill to warn about, since only required amounts can fall behind.
    #[serde(skip)]
    optional: i64,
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
    snapshot_from(b, today, options, Walk::Shared)
}

/// How the snapshot reads the budget's history: once, shared by this month's figures and the
/// bills' reservations, or (only for the test that proves the two agree) once for each.
#[derive(Clone, Copy)]
enum Walk {
    Shared,
    #[cfg(test)]
    Separate,
}

fn snapshot_from(b: &Budget, today: &str, options: Options, walk: Walk) -> Result<Snapshot, String> {
    let day = parse(today)?;
    let month = today[..7].to_owned();
    let first = day.with_day(1).ok_or_else(|| t!("Invalid date"))?;
    let next_month = first.checked_add_months(Months::new(1)).ok_or_else(|| t!("Invalid date"))?;
    let days_in_month = (next_month - first).num_days() as u32;
    let days_left = days_in_month - day.day() + 1;
    // With the day, as Budget calculates: a linked loan goal's effective target knows what's overdue.
    let context = CalculationContext::new(&month, today)?;
    // The calendar's last day. The bills' reservations read every month's summary through it, and
    // this month's figures come from the same walk of the budget's history (plan 10: index once).
    let calendar_end = day + Duration::days(AGENDA_DAYS - 1);
    // The next payday estimate can fall in the following month. Include all
    // its occurrences, even those beyond the visible five-week agenda.
    let through = day.with_day(1).and_then(|first| first.checked_add_months(Months::new(2)))
        .and_then(|end| end.pred_opt()).unwrap_or(calendar_end).max(calendar_end).to_string();
    let history = match walk {
        Walk::Shared => Some(funding::History::read(b, &context, &through)?),
        #[cfg(test)]
        Walk::Separate => None,
    };
    let summary = match &history {
        Some(history) => history.summary(&month)?,
        None => engine::calculate_in(b, &month, &context)?,
    };
    let totals: HashMap<&str, &CategorySummary> = summary.categories.iter().map(|c| (c.id.as_str(), c)).collect();
    let sides = Sides::new(b);

    // This month's spending by category and day, and the last week's, from entered transactions.
    let week_from = (day - Duration::days(6)).to_string();
    let mut spent: HashMap<&str, i64> = HashMap::new();
    let mut spent_week: HashMap<&str, i64> = HashMap::new();
    let mut spent_today: HashMap<&str, i64> = HashMap::new();
    let mut purchases: HashMap<&str, Vec<i64>> = HashMap::new();
    let payment: HashSet<&str> = b.categories.iter().filter(|c| c.payment_account().is_some()).map(|c| c.id.as_str()).collect();
    let mut by_day = vec![0i64; day.day() as usize];
    let lately_from = (day - Duration::days(AVERAGE_DAYS - 1)).to_string();
    let mut lately = 0i64;
    let mut bought_lately: HashMap<&str, usize> = HashMap::new();
    let filter = crate::reports::Filter {
        from: month.clone(), to: month.clone(), account_ids: vec![], category_ids: vec![],
    };
    let scope = crate::spending::Scope::new(b, &filter)?;
    let entries = ledger::transactions(b);
    let mut receipts = HashMap::<String, i64>::new();
    let mut next_entered: Option<Income> = None;
    for t in entries.iter().filter(|t| t.date >= lately_from || t.date.starts_with(&month)) {
        let Some(side) = scope.side(t) else { continue };
        let this_month = t.date.starts_with(&month);
        let mut received = 0;
        for s in &t.splits {
            let (category, amount) = match scope.part(t, &side, s) {
                crate::spending::Part::Income(n) if this_month || t.date.as_str() > today => { received += n; continue; }
                // The category widgets keep uncategorized purchases in the separate inbox.
                crate::spending::Part::Spending { category, amount }
                    if category != ledger::UNCATEGORIZED_CATEGORY => (category, amount),
                _ => continue,
            };
            if t.date.as_str() > today { continue; }
            if t.date >= lately_from {
                lately += amount;
                if amount > 0 { *bought_lately.entry(category).or_default() += 1; }
            }
            if !this_month { continue; }
            let Ok(date) = parse(&t.date) else { continue };
            *spent.entry(category).or_default() += amount;
            by_day[date.day() as usize - 1] += amount;
            if t.date >= week_from { *spent_week.entry(category).or_default() += amount; }
            if t.date == today { *spent_today.entry(category).or_default() += amount; }
            if amount > 0 { purchases.entry(category).or_default().push(amount); }
        }
        if received != 0 {
            *receipts.entry(t.date[..7].to_owned()).or_default() += received;
            if received > 0 && t.date.as_str() > today && next_entered.as_ref()
                .is_none_or(|i| (&t.date, -received) < (&i.date, -i.amount)) {
                next_entered = Some(Income { date: t.date.clone(), payee: t.payee.trim().to_owned(),
                    amount: received, schedule_id: None, estimated: false });
            }
        }
    }
    let mut running = 0;
    let days: Vec<i64> = by_day.iter().map(|amount| { running += amount; running.max(0) }).collect();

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
        // The row's own pill state (domain.rs `CategoryStatus`).
        let status = total.map_or(crate::domain::CategoryStatus::Zero, |s| s.status).as_str();
        let spent_month = spent.get(c.id.as_str()).copied().unwrap_or(0).max(0);
        let bought = purchases.get(c.id.as_str()).map_or(&[][..], Vec::as_slice);
        let runs_out = (!payment.contains(c.id.as_str()))
            .then(|| running_out(day, days_in_month, available, spent_month, bought))
            .flatten();
        let hidden = !c.eligible_for_attention();
        // This month's target: the base, or a change from a later month (target_changes.rs).
        let saving = crate::targets::for_month(c, &month).extra.get("goal").and_then(|g| g.get("goal_type"))
            .and_then(Value::as_str).is_some_and(|kind| kind == "TB" || kind == "TBD");
        let loan = funding::is_linked(c);
        let everyday = !hidden
            && !payment.contains(c.id.as_str())
            && !billed.contains(c.id.as_str())
            && !loan
            && match crate::forecast_treatment::saved(c) {
                Some(crate::forecast_treatment::Treatment::SetAside) => false,
                Some(crate::forecast_treatment::Treatment::Everyday) => true,
                None => !saving && bought_lately.get(c.id.as_str()).copied().unwrap_or(0) >= EVERYDAY_FROM_COUNT,
            };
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
            daily: (available > 0 && !payment.contains(c.id.as_str()) && !loan).then(|| available / i64::from(days_left)),
            spent: spent_month,
            spent_week: spent_week.get(c.id.as_str()).copied().unwrap_or(0).max(0),
            purchases: bought.len(),
            runs_out: runs_out.map(|d| d.to_string()),
            spent_today: spent_today.get(c.id.as_str()).copied().unwrap_or(0).max(0),
            everyday,
            target_required: period.map_or(0, |p| p.total),
            target_funded: period.map_or(0, |p| p.funded),
            loan,
        });
    }

    let names: HashMap<&str, &str> = b.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
    // What's due through the calendar's last day, funded once by the shared reservations; then
    // every bill of the fortnight, and what Coming up and the nudges show of them, each counting
    // what it leaves out.
    let owed = owed(b, &scheduled, &context, history.as_ref(), &through)?;
    let due = bills(&owed, day, &month, &names);
    let (upcoming, more_bills) = coming_up(&due);
    let warnings = bill_warnings(&due, day, options.bill_nudge_days);
    let payees = quick_payees(b, day, &sides, &names);
    // The one Needs-a-category set (attention.rs): its payees, newest first.
    let needs = needs_payees(b, &crate::attention::needs_category(b, today)?);
    let spending = Spending {
        assigned: categories.iter().filter(|c| !c.payment).map(|c| c.assigned).sum(),
        spent: days.last().copied().unwrap_or(0),
        days,
        today: by_day.last().copied().unwrap_or(0).max(0),
        average,
    };
    let nudges = nudges(summary.ready_to_assign, &month, day, &categories, &warnings, &needs);
    let (accounts, cash) = accounts(b, &summary, &sides);
    let pending = pending_income(&scheduled, &owed, &sides, today, &through);
    let income = income(b, day, &sides, &receipts, next_entered, &pending);
    let agenda = agenda(&owed, day, income.as_ref());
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
        attention: attention_order(&categories),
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

/// What needs attention first: overspent (in cash or on a card), most overspent first; then
/// underfunded, what needs most first; then the ones with money left; and last the ones spent to
/// nothing or never given any. Within each, spent from most this week, then this month, then
/// assigned most, then by name. Hidden categories and card payments aren't in it.
fn attention_order(categories: &[WidgetCategory]) -> Vec<String> {
    let rank = |c: &WidgetCategory| match c.status.as_str() {
        "negative" | "credit" => 0,
        "underfunded" => 1,
        "positive" => 2,
        _ => 3,
    };
    let mut shown: Vec<&WidgetCategory> = categories.iter().filter(|c| !c.hidden && !c.payment).collect();
    shown.sort_by(|a, b| {
        let key = |c: &WidgetCategory| {
            let r = rank(c);
            (r, if r == 0 { c.available } else { 0 }, std::cmp::Reverse(if r == 1 { c.needed } else { 0 }),
             std::cmp::Reverse(c.spent_week), std::cmp::Reverse(c.spent), std::cmp::Reverse(c.assigned))
        };
        key(a).cmp(&key(b)).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id))
    });
    shown.into_iter().map(|c| c.id.clone()).collect()
}

/// The payee of each transaction in the Needs-a-category set, in the set's order (Request 57,
/// review 7 A7-F3). One pass over the transactions finds them all: a search per entry read the
/// whole budget once for each, so the widget grew with transactions × entries. An id saved twice
/// gives its first transaction's payee, as that search did.
fn needs_payees(b: &Budget, needs: &crate::attention::NeedsCategory) -> Vec<String> {
    let mut payees: HashMap<&str, Option<&str>> = needs.transactions.iter().map(|n| (n.transaction_id.as_str(), None)).collect();
    let mut left = payees.len();
    for t in &b.transactions {
        if left == 0 {
            break;
        }
        if let Some(payee @ None) = payees.get_mut(t.id.as_str()) {
            *payee = Some(t.payee.as_str());
            left -= 1;
        }
    }
    needs.transactions.iter().filter_map(|n| payees.get(n.transaction_id.as_str()).copied().flatten().map(str::to_owned)).collect()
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
    let (index, lines) = (Index::new(b), Lines::new(b));
    found
        .into_iter()
        .take(MOST_RECENT)
        .map(|(_, t)| {
            let peer = t.transfer_account_id.as_deref().filter(|p| !p.is_empty());
            let line = match t.splits.as_slice() {
                [only] if peer.is_none() => Some(only).filter(|s| s.category_id.as_deref().is_some_and(|c| !c.is_empty())),
                _ => None,
            };
            let category = line.and_then(|s| s.category_id.as_deref());
            Recent {
                id: t.id.clone(),
                date: t.date.clone(),
                payee: t.payee.trim().to_owned(),
                amount: t.amount,
                account_id: t.account_id.clone(),
                account_name: accounts.get(t.account_id.as_str()).map(|n| (*n).to_owned()).unwrap_or_default(),
                category_name: category.and_then(|c| names.get(c)).map(|n| (*n).to_owned()),
                subcategory_name: line.and_then(|s| index.line_child(&lines, t, s)).map(|d| d.name.clone()),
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
fn pending_income(scheduled: &[Schedule], owed: &[Owed], sides: &Sides, today: &str, through: &str) -> Vec<Income> {
    // Use the same open occurrences as the agenda, so posted occurrences
    // cannot reserve income twice and every scheduled receipt counts.
    let eligible: HashSet<_> = scheduled.iter().filter(|s| {
        !s.paused && s.transaction.amount > 0 && !moves_between_accounts(&s.transaction)
            && sides.on_budget.get(&s.transaction.account_id).copied().unwrap_or(false)
            && s.transaction.splits.iter().any(|part| matches!(
                ledger::classify(&s.transaction, part, part.amount), ledger::Flow::Income))
    }).map(|s| s.id.as_str()).collect();
    let mut pending: Vec<_> = owed.iter().filter(|o| o.income
        && o.schedule_id.as_deref().is_some_and(|id| eligible.contains(id)))
        .map(|o| Income {
            date: o.due_date.as_str().max(today).to_owned(), amount: o.amount,
            payee: o.payee.trim().to_owned(), schedule_id: o.schedule_id.clone(), estimated: false,
        }).collect();
    // A known next date can also lie beyond the two projection months.
    for s in scheduled.iter().filter(|s| eligible.contains(s.id.as_str())) {
        if let Some(date) = s.next_date.as_deref().filter(|d| *d > through) {
            pending.push(Income { date: date.to_owned(), amount: s.transaction.amount,
                payee: s.transaction.payee.trim().to_owned(), schedule_id: Some(s.id.clone()), estimated: false });
        }
    }
    pending
}

fn income(b: &Budget, day: NaiveDate, sides: &Sides, receipts: &HashMap<String, i64>, entered: Option<Income>, pending: &[Income]) -> Option<Income> {
    let known = entered.iter().chain(pending).min_by(|a, b|
        a.date.cmp(&b.date).then(b.amount.cmp(&a.amount))).cloned();
    let typed = crate::ahead::typed_payday(b);
    if typed == Some(0) { return known; }
    let learned = estimated_income(b, day, sides);
    let inferred = learned.as_ref().and_then(|i| parse(&i.date).ok());
    let Some(payday) = typed.or_else(|| inferred.map(|d| d.day())) else { return known };
    let first = day.with_day(1)?;
    for offset in 0..=1 {
        let month = first.checked_add_months(Months::new(offset))?;
        let key = month.format("%Y-%m").to_string();
        if typed.is_none() && inferred.is_some_and(|d| d.with_day(1) > Some(month)) { continue; }
        let projection = crate::ahead::IncomeProjection {
            month,
            expected: crate::ahead::expected_income_in(b, &key)
                .or_else(|| learned.as_ref().map(|i| i.amount)).unwrap_or(0),
            entered: receipts.get(&key).copied().unwrap_or(0),
            scheduled: pending.iter().filter(|i| i.date.starts_with(&key)).map(|i| i.amount).sum(),
        };
        if let Some((date, amount)) = projection.payday(payday, day) {
            if known.as_ref().is_some_and(|i| i.date <= date.to_string()) { return known; }
            let payee = learned.as_ref().filter(|_| typed.is_none()).map(|i| i.payee.clone()).unwrap_or_default();
            return Some(Income { date: date.to_string(), payee, amount, schedule_id: None, estimated: true });
        }
    }
    known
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

/// What's scheduled for each of the next 35 days, earliest first: payments (a loan plan's too) and
/// money coming in (a payday worked out from earlier ones too), each missed one on today, and the
/// payments the reservations find short marked. At most 35 of one schedule or loan, the earliest.
fn agenda(owed: &[Owed], day: NaiveDate, income: Option<&Income>) -> Vec<Due> {
    let today = day.to_string();
    let through = (day + Duration::days(AGENDA_DAYS - 1)).to_string();
    let mut per_source: HashMap<(Option<&str>, Option<&str>), usize> = HashMap::new();
    let mut found = Vec::new();
    for o in owed.iter().filter(|o| o.due_date <= through) {
        let count = per_source.entry((o.schedule_id.as_deref(), o.loan_account_id.as_deref())).or_default();
        if *count == AGENDA_DAYS as usize {
            continue;
        }
        *count += 1;
        found.push(Due {
            date: o.due_date.clone().max(today.clone()),
            payee: o.payee.trim().to_owned(),
            amount: o.amount,
            income: o.income,
            short: matches!(o.funding, Funding::Short(_)),
        });
    }
    if let Some(expected) = income.filter(|i| i.schedule_id.is_none() && i.date <= through) {
        found.push(Due { date: expected.date.clone(), payee: expected.payee.clone(), amount: expected.amount, income: true, short: false });
    }
    found.sort_by(|a, b| a.date.cmp(&b.date).then(b.income.cmp(&a.income)).then(b.amount.cmp(&a.amount)).then(a.payee.cmp(&b.payee)));
    found.truncate(MOST_AGENDA);
    found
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
            .map(|a| (a.id.clone(), a.on_budget()))
            .collect();
        let mut placeholders: HashSet<String> = [crate::domain::PLACEHOLDER_ID.to_owned()].into();
        placeholders.extend(b.categories.iter().filter(|c| c.placeholder()).map(|c| c.id.clone()));
        Sides { on_budget, placeholders }
    }


}

/// One occurrence the bill widgets show, with its money as the shared reservations decide it.
struct Owed {
    schedule_id: Option<String>,
    loan_account_id: Option<String>,
    /// The day it was due: a missed one's own, never today's.
    due_date: String,
    payee: String,
    /// What's still to pay, or to come in (positive): a partly paid occurrence's rest.
    amount: i64,
    income: bool,
    /// The one category it's paid from; none for a split or an uncategorized one.
    category_id: Option<String>,
    funding: Funding,
    /// Of `amount`, what is only a voluntary extra.
    optional: i64,
}

/// What an occurrence is of: the schedule's template, or the loan.
struct Of {
    schedule_id: Option<String>,
    loan_account_id: Option<String>,
    payee: String,
    category_id: Option<String>,
    income: bool,
}

impl Of {
    /// A schedule's occurrence. A direct transfer between two accounts isn't a bill; a schedule
    /// linked to a loan plan is: it pays that loan.
    fn schedule(s: &Schedule, source: Source, accounts: &HashMap<&str, &str>) -> Option<Of> {
        let linked = source == Source::LoanSchedule;
        if !linked && moves_between_accounts(&s.transaction) {
            return None;
        }
        let loan = s.transaction.transfer_account_id.clone().filter(|l| linked && !l.is_empty());
        let category = match s.transaction.splits.as_slice() {
            [only] => only.category_id.clone().filter(|c| !c.is_empty()),
            _ => None,
        };
        Some(Of {
            schedule_id: Some(s.id.clone()),
            payee: payee_or_loan(&s.transaction.payee, loan.as_deref(), accounts),
            loan_account_id: loan,
            category_id: category,
            income: !linked && s.transaction.amount > 0,
        })
    }

    /// A planned loan installment's payment outside any schedule, from the loan's category.
    fn loan(loan: &str, category: Option<&str>, accounts: &HashMap<&str, &str>) -> Of {
        Of {
            schedule_id: None,
            loan_account_id: Some(loan.to_owned()),
            payee: payee_or_loan("", Some(loan), accounts),
            category_id: category.filter(|c| !c.is_empty()).map(str::to_owned),
            income: false,
        }
    }

    fn owed(&self, due_date: &str, amount: i64, funding: Funding, optional: i64) -> Owed {
        Owed {
            schedule_id: self.schedule_id.clone(),
            loan_account_id: self.loan_account_id.clone(),
            due_date: due_date.to_owned(),
            payee: self.payee.clone(),
            amount,
            income: self.income,
            category_id: self.category_id.clone(),
            // Money in, or out of no one category (a split, none), has nothing to check: unknown.
            funding: if self.income || self.category_id.is_none() { Funding::Unknown } else { funding },
            optional,
        }
    }
}

/// A payment's payee as written, or the loan's name when it has none.
fn payee_or_loan(payee: &str, loan: Option<&str>, accounts: &HashMap<&str, &str>) -> String {
    match loan.and_then(|l| accounts.get(l)) {
        Some(name) if payee.trim().is_empty() => (*name).to_owned(),
        _ => payee.to_owned(),
    }
}

/// Everything due from the day's missed occurrences through `through`, as one walk of the
/// schedules and loan plans (`occurrences::read`) and one allocation of each category's money
/// (`funding::reserve`, plan 8.5): due order, a later month's carry, assignments and postings,
/// earlier claims once. Nothing is posted or reserved by reading.
///
/// - A missed occurrence stays a bill of its own on its own due date; the money its group's
///   reservation holds goes to the oldest first.
/// - A schedule linked to a loan plan is a payment of that loan; a planned installment's part
///   outside any schedule is one too, with no schedule. A missed installment's voluntary extra,
///   which stays open until its month ends, joins that installment's missed minimum as one bill:
///   it can't fall behind, so a shortfall within it never warns.
/// - Money in is listed (the calendar shows it) and never funded.
///
/// `history` is the one this month's figures came from ([`funding::History::read`] through the
/// same day); without one, the reservations read their own.
fn owed(b: &Budget, scheduled: &[Schedule], context: &CalculationContext, history: Option<&funding::History>, through: &str)
    -> Result<Vec<Owed>, String> {
    let own;
    let history = match history {
        Some(history) => history,
        None => { own = funding::History::read(b,context,through)?; &own },
    };
    let occ = history.occurrences();
    let funded = history.reserve()?;
    let schedules: HashMap<&str, &Schedule> = scheduled.iter().map(|s| (s.id.as_str(), s)).collect();
    let accounts: HashMap<&str, &str> = b.accounts.iter().map(|a| (a.id.as_str(), a.name.as_str())).collect();
    let of = |source: Source, schedule: Option<&str>, loan: Option<&str>, category: Option<&str>| match (schedule, loan) {
        (Some(id), _) => schedules.get(id).and_then(|s| Of::schedule(s, source, &accounts)),
        (None, Some(loan)) => Some(Of::loan(loan, category, &accounts)),
        (None, None) => None,
    };
    let mut out: Vec<Owed> = Vec::new();
    // A missed installment's bill, by loan and due date, for its extra to join.
    let mut missed_installments: HashMap<(String, String), usize> = HashMap::new();
    for group in &funded.arrears {
        let a = &group.arrears;
        let Some(what) = of(a.source, a.schedule_id.as_deref(), a.loan_account_id.as_deref(), a.category_id.as_deref()) else { continue };
        let mut held = group.reserved;
        for missed in &a.missed {
            let funding = match group.status {
                Status::Unknown => Funding::Unknown,
                _ => {
                    let take = missed.remaining.min(held);
                    held -= take;
                    if take >= missed.remaining { Funding::Funded } else { Funding::Short(missed.remaining - take) }
                }
            };
            if let (Source::LoanPlan, Some(loan)) = (a.source, &a.loan_account_id) {
                missed_installments.insert((loan.clone(), missed.due_date.clone()), out.len());
            }
            out.push(what.owed(&missed.due_date, missed.remaining, funding, 0));
        }
    }
    let reserved: HashMap<&Key, &Reservation> = funded.items.iter().map(|r| (&r.key, r)).collect();
    for item in occ.items.iter().filter(|i| i.remaining > 0) {
        let (schedule, loan) = match &item.key {
            Key::Schedule { schedule_id, .. } => (Some(schedule_id.as_str()), None),
            Key::Loan { loan_account_id, .. } => (None, Some(loan_account_id.as_str())),
        };
        let optional = if item.source == Source::LoanPlan { (item.remaining - item.required).max(0) } else { 0 };
        let Some(what) = of(item.source, schedule, loan, item.category_id.as_deref()) else { continue };
        let funding = match reserved.get(&item.key) {
            Some(r) if r.status == Status::Funded => Funding::Funded,
            Some(r) if r.status == Status::Short => Funding::Short(r.shortfall.unwrap_or(r.remaining - r.reserved)),
            _ => Funding::Unknown,
        };
        let owed = what.owed(&item.due_date, item.remaining, funding, optional);
        let joins = loan.filter(|_| item.source == Source::LoanPlan && item.due_date < context.as_of_date)
            .and_then(|l| missed_installments.get(&(l.to_owned(), item.due_date.clone())));
        match joins {
            Some(&at) => {
                let bill = &mut out[at];
                bill.amount += owed.amount;
                bill.optional += owed.optional;
                bill.funding = bill.funding.and(owed.funding);
            }
            None => out.push(owed),
        }
    }
    Ok(out)
}

/// Every payment due in the next two weeks, earliest first, and how each one's money stands:
/// missed ones too (from today, with the day they were due), and every occurrence of a schedule,
/// not only the four Coming up lists, since the fifth may be the one that's short. Nothing here is
/// cut for display: `coming_up` and `bill_warnings` take theirs from all of it. At most 400 of one
/// schedule or loan, the earliest.
fn bills(owed: &[Owed], day: NaiveDate, month: &str, names: &HashMap<&str, &str>) -> Vec<Bill> {
    bills_within(owed, day, UPCOMING_DAYS, month, names)
}
fn bills_within(owed: &[Owed], day: NaiveDate, days: i64, month: &str, names: &HashMap<&str, &str>) -> Vec<Bill> {
    let through = (day + Duration::days(days)).to_string();
    let today = day.to_string();
    let mut per_source: HashMap<(Option<&str>, Option<&str>), usize> = HashMap::new();
    let mut found = Vec::new();
    for o in owed.iter().filter(|o| !o.income && o.due_date <= through) {
        let count = per_source.entry((o.schedule_id.as_deref(), o.loan_account_id.as_deref())).or_default();
        if *count == MOST_OCCURRENCE_WORK {
            continue;
        }
        *count += 1;
        let mut bill = Bill {
            schedule_id: o.schedule_id.clone(),
            loan_account_id: o.loan_account_id.clone(),
            // A missed occurrence is still due: it sorts from today, and keeps the day it was due.
            date: o.due_date.clone().max(today.clone()),
            due_date: Some(o.due_date.clone()),
            payee: o.payee.clone(),
            amount: o.amount,
            category_name: o.category_id.as_deref().and_then(|c| names.get(c)).map(|n| (*n).to_owned()),
            category_id: o.category_id.clone(),
            status: String::new(),
            short: 0,
            funding_status: String::new(),
            shortfall: None,
            optional: o.optional,
        };
        bill.set_funding(o.funding, month);
        found.push(bill);
    }
    // Earliest first; of one day's, the one due longest ago, then the largest, then by schedule and loan.
    found.sort_by(|a, b| {
        a.date.cmp(&b.date).then(a.due_date.cmp(&b.due_date)).then(b.amount.cmp(&a.amount))
            .then(a.schedule_id.cmp(&b.schedule_id)).then(a.loan_account_id.cmp(&b.loan_account_id))
    });
    found
}

/// How a bill's money stands (plan 8.5): known to be there, known to be short by a positive
/// amount (partly funded included), or not known from what the budget says. Decided by the
/// shared reservations (`funding::reserve`), never here: a bill whose month has no funding
/// evidence yet, one with no single category or a category the budget doesn't have, and money
/// coming in are unknown, which is never a shortfall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Funding {
    Funded,
    Short(i64),
    Unknown,
}

impl Funding {
    /// Two parts of one bill: short by what either is short of, else unknown if either is.
    fn and(self, other: Funding) -> Funding {
        match (self, other) {
            (Funding::Short(a), Funding::Short(b)) => Funding::Short(a.saturating_add(b)),
            (Funding::Short(a), _) | (_, Funding::Short(a)) => Funding::Short(a),
            (Funding::Unknown, _) | (_, Funding::Unknown) => Funding::Unknown,
            _ => Funding::Funded,
        }
    }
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
/// included; a late one counts from today), earliest first. Funded and unknown ones never are,
/// nor a loan payment short only of its voluntary extra.
fn bill_warnings(bills: &[Bill], day: NaiveDate, days: u32) -> Vec<&Bill> {
    let soon = (day + Duration::days(i64::from(days))).to_string();
    bills.iter().filter(|b| b.funding_status == "short" && b.date <= soon && b.short > b.optional).collect()
}

/// Every bill a short-bill nudge would warn about on `today` within `days` (3, 7 or 14), before
/// the nudges' display limit: Search's "Which bills are short?" reads this same list (Request
/// 57). With it, whether the read was complete (no bill's funding unknown).
pub fn short_bills(b: &Budget, today: &str, days: u32) -> Result<(Vec<Bill>, bool), String> {
    let day = parse(today)?;
    let month = today[..7].to_owned();
    let context = CalculationContext::new(&month, today)?;
    let scheduled = schedules::read(b)?;
    let names: HashMap<&str, &str> = b.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
    let owed = owed(b, &scheduled, &context, None, &(day + Duration::days(AGENDA_DAYS - 1)).to_string())?;
    let due = bills(&owed, day, &month, &names);
    let soon = (day + Duration::days(i64::from(days))).to_string();
    let complete = !due.iter().any(|b| b.date <= soon && b.funding_status == "unknown");
    Ok((bill_warnings(&due, day, days).into_iter().cloned().collect(), complete))
}

/// How many days of reminders a phone is given at once: past what it needs until it's next opened.
const REMINDER_DAYS: i64 = 30;

/// A day's bill reminder: when it's shown, the day its bills are due, and what they come to.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReminderDay {
    pub day: String,
    pub due: String,
    pub total: i64,
    /// What the bills known to be short are short of between them.
    pub short: i64,
    pub bills: Vec<ReminderBill>,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReminderBill {
    pub payee: String,
    pub amount: i64,
    /// What it still needs, 0 when it's all there; none when that isn't known.
    pub short: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_account_id: Option<String>,
}

/// `billReminders`: the reminders a phone plans, `{today, lead}` with `lead` days' notice. One for
/// each day bills are due, on the day that many days before, from `today` on; one whose day has
/// gone has been shown. The bills and what they're short of are Coming up's.
pub fn reminders_request(b: &Budget, p: &Value) -> Result<Value, String> {
    let today: String = crate::commands::required(p, "today")?;
    let lead: u32 = crate::commands::optional(p, "lead")?.unwrap_or(0);
    let lead = i64::from(lead.min(7));
    let day = parse(&today)?;
    let month = today[..7].to_owned();
    let context = CalculationContext::new(&month, &today)?;
    let names: HashMap<&str, &str> = b.categories.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect();
    let within = REMINDER_DAYS + lead;
    let owed = owed(b, &schedules::read(b)?, &context, None, &(day + Duration::days(within)).to_string())?;
    let mut days: Vec<ReminderDay> = vec![];
    for bill in bills_within(&owed, day, within, &month, &names) {
        let due = bill.due_date.clone().unwrap_or_else(|| bill.date.clone());
        let shown = parse(&due)? - Duration::days(lead);
        if shown < day { continue; }
        if days.last().is_none_or(|d| d.due != due) {
            days.push(ReminderDay { day: shown.to_string(), due, total: 0, short: 0, bills: vec![] });
        }
        let Some(on) = days.last_mut() else { continue };
        on.total = on.total.saturating_add(bill.amount);
        on.short = on.short.saturating_add(bill.shortfall.unwrap_or(0));
        on.bills.push(ReminderBill {
            payee: bill.payee, amount: bill.amount, short: bill.shortfall,
            category_id: bill.category_id, category_name: bill.category_name,
            schedule_id: bill.schedule_id, loan_account_id: bill.loan_account_id,
        });
    }
    Ok(json!({"days": days}))
}

/// `widgetUsualChild`: whether The usual's subcategory, as the widget showed it, still holds when
/// it's tapped (plan 3.6, A22). Params `{payee, categoryId, accountId, subcategoryId?}`; the answer
/// is `{"subcategoryId": id}` when the payee's explicit rule or saved default still gives exactly
/// that active child under that category on a line in that account, and `{"subcategoryId": null}`
/// otherwise, when the purchase is saved under the category alone and never under another child.
pub fn usual_child_request(b: &Budget, p: &Value) -> Result<Value, String> {
    let payee: String = crate::commands::required(p, "payee")?;
    let category: String = crate::commands::required(p, "categoryId")?;
    let account: String = crate::commands::required(p, "accountId")?;
    let intended: Option<String> = crate::commands::optional(p, "subcategoryId")?;
    Ok(json!({"subcategoryId": usual_child(b, &payee, &category, &account, intended.as_deref())}))
}

/// The child The usual saves: the one the widget showed (`intended`), only while the payee's
/// configured pair still gives it under `category`.
pub fn usual_child(b: &Budget, payee: &str, category: &str, account: &str, intended: Option<&str>) -> Option<String> {
    let intended = intended.filter(|i| !i.is_empty())?;
    (payee_rules::usual_child(b, payee.trim(), category, account).as_deref() == Some(intended)).then(|| intended.to_owned())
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
    let index = Index::new(b);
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
        // Only an explicit rule's or saved default's child for exactly this category: never the
        // child the purchases themselves had.
        let child = payee_rules::usual_child(b, t.payee.trim(), category, &t.account_id);
        found.push(Usual {
            payee: t.payee.trim().to_owned(),
            amount: -t.amount,
            account_id: t.account_id.clone(),
            category_id: category.to_owned(),
            category_name: (*name).to_owned(),
            subcategory_name: child.as_deref().and_then(|id| index.get(id)).map(|d| d.name.clone()),
            subcategory_id: child,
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

    #[test]
    fn envelopes_put_what_needs_attention_first_on_every_phone() {
        let c = |id: &str, status: &str, available: i64, needed: i64, spent_week: i64, spent: i64| WidgetCategory {
            id: id.into(), name: id.into(), group: "G".into(), hidden: id == "hidden", payment: id == "card",
            assigned: 0, activity: 0, available, status: status.into(), needed, progress: None, daily: None,
            spent, spent_week, purchases: 0, runs_out: None, spent_today: 0, everyday: false,
            target_required: 0, target_funded: 0, loan: false,
        };
        let categories = [
            c("rent", "zero", 0, 0, 90_000, 90_000),
            c("dining", "positive", 3_000, 0, 2_000, 4_000),
            c("groceries", "positive", 8_000, 0, 0, 6_000),
            c("phone", "underfunded", 0, 4_000, 0, 0),
            c("gym", "underfunded", 0, 1_000, 0, 0),
            c("coffee", "negative", -500, 0, 500, 700),
            c("travel", "credit", -2_000, 0, 0, 2_000),
            c("hidden", "negative", -9_000, 0, 0, 0),
            c("card", "negative", -9_000, 0, 0, 0),
        ];
        // Overspent on a card counts as overspent: most overspent first. Underfunded by what it
        // needs; then money left, spent from most this week; last, spent to nothing.
        assert_eq!(attention_order(&categories), ["travel", "coffee", "phone", "gym", "dining", "groceries", "rent"]);
    }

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

    /// Every budget in shared/fixtures (needs-category.json's cases and the search sample among
    /// them), by name.
    fn shared_budgets() -> Vec<(String, Budget)> {
        fn walk(v: &Value, path: String, out: &mut Vec<(String, Budget)>) {
            match v {
                Value::Object(o) => {
                    if ["transactions", "categories", "accounts"].iter().all(|k| o.get(*k).is_some_and(Value::is_array)) {
                        if let Ok(b) = serde_json::from_value::<Budget>(v.clone()) {
                            out.push((path.clone(), b));
                        }
                    }
                    for (k, x) in o {
                        walk(x, format!("{path}/{k}"), out);
                    }
                }
                Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| walk(x, format!("{path}/{i}"), out)),
                _ => {}
            }
        }
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let mut files: Vec<_> = std::fs::read_dir(format!("{root}/shared/fixtures")).unwrap()
            .map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        let mut out = Vec::new();
        for file in files {
            let value: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            walk(&value, file.file_name().unwrap().to_string_lossy().into_owned(), &mut out);
        }
        out
    }

    /// Request 57 (review 7, A7-F3): the payees come from one pass over the transactions, and
    /// the snapshot says exactly what a search of the transactions for each entry said: on every
    /// shared fixture and on a larger budget kept out of date order. An id saved twice (which the
    /// snapshot refuses) still gives its first transaction's payee, as that search did.
    #[test]
    fn needs_a_category_payees_match_a_search_per_entry_on_the_shared_fixtures() {
        // The widget's lookup before the fix.
        let searched = |b: &Budget, needs: &crate::attention::NeedsCategory| -> Vec<String> {
            needs.transactions.iter()
                .filter_map(|n| b.transactions.iter().find(|t| t.id == n.transaction_id).map(|t| t.payee.clone()))
                .collect()
        };
        let mut budgets = shared_budgets();
        let fixture_cases = budgets.iter().filter(|(name, _)| name.starts_with("needs-category.json/cases/")).count();
        assert_eq!(fixture_cases, 11, "needs-category.json's cases are all read");
        let mut twice = base();
        twice["transactions"][10]["id"] = json!("u1");
        budgets.push(("one id saved twice".into(), budget(twice)));
        let mut larger = base();
        let rows = larger["transactions"].as_array_mut().unwrap();
        for n in 0..600 {
            let category = (n % 3 != 0).then_some("groceries");
            rows.push(tx(&format!("x{n}"), &format!("2026-{:02}-{:02}", 1 + n % 12, 1 + (n * 7) % 28), "checking", &format!("Payee {}", n % 7), -100 - n as i64, category));
        }
        budgets.push(("600 more, out of date order".into(), budget(larger)));

        let (mut read, mut cases, mut entries) = (0, 0, 0);
        for (name, b) in &budgets {
            let mut days = vec!["2026-12-17".to_owned()];
            days.extend(b.transactions.iter().map(|t| t.date.clone()).max().filter(|d| d != "2026-12-17"));
            for day in &days {
                let needs = crate::attention::needs_category(b, day).unwrap();
                let expected = searched(b, &needs);
                assert_eq!(needs_payees(b, &needs), expected, "{name} on {day}");
                let Ok(s) = snapshot(b, day) else { continue };
                read += 1;
                assert_eq!(s.needs_category, expected.len(), "{name} on {day}");
                let nudge = |all: &[Nudge]| all.iter().find(|n| n.kind == "needsCategory").cloned();
                let before = nudges(0, &s.month, parse(day).unwrap(), &[], &[], &expected);
                assert_eq!(nudge(&s.nudges), nudge(&before), "{name} on {day}");
                if name.starts_with("needs-category.json/") && day == "2026-12-17" {
                    cases += 1;
                }
                entries += expected.len();
            }
        }
        assert_eq!(cases, fixture_cases, "every needs-category.json case has a snapshot");
        assert!(read > fixture_cases && entries > 300, "{read} snapshots, {entries} entries");
        let (_, twice) = &budgets[budgets.len() - 2];
        assert!(snapshot(twice, "2026-12-17").is_err());
        assert_eq!(needs_payees(twice, &crate::attention::needs_category(twice, "2026-12-17").unwrap()), ["Fuel stop", "Fuel stop"]);
    }

    #[test]
    fn a_reminder_a_day_says_what_its_bills_still_need() {
        let bill = |id: &str, date: &str, payee: &str, amount: i64, category: Option<&str>| json!({"id":id,"nextDate":date,"anchorDate":date,"frequency":"never",
            "transaction":{"id":format!("{id}-t"),"date":date,"accountId":"cash","payee":payee,"memo":"","amount":-amount,"status":"uncleared","splits":[{"amount":-amount,"categoryId":category}]}});
        let b: Budget = serde_json::from_value(json!({"name":"Home","currency":"USD","schemaVersion":3,
            "accounts":[{"id":"cash","name":"Cash","kind":"cash","openingBalance":500000,"archived":false}],
            "categories":[{"id":"rent","group":"Bills","name":"Rent","target":0},{"id":"net","group":"Bills","name":"Internet","target":0}],
            "assignments":[{"month":"2026-12","categoryId":"rent","amount":160000},{"month":"2026-12","categoryId":"net","amount":5500}],"transactions":[],
            "schedules":[bill("a","2026-12-20","Landlord",180000,Some("rent")),bill("b","2026-12-20","Fibre",5500,Some("net")),bill("c","2026-12-18","Mystery",1000,None),
                bill("d","2027-01-10","Later",700,Some("net")),bill("e","2027-01-17","Too far",700,Some("net"))]})).unwrap();
        let days = |lead: u32, today: &str| crate::commands::read(&b, "billReminders", &json!({"today":today,"lead":lead})).unwrap()["days"].clone();
        let when = |days: &Value| days.as_array().unwrap().iter().map(|d| format!("{} {}", d["day"].as_str().unwrap(), d["due"].as_str().unwrap())).collect::<Vec<_>>();
        let found = days(1, "2026-12-17");
        assert_eq!(when(&found), ["2026-12-17 2026-12-18", "2026-12-19 2026-12-20", "2027-01-09 2027-01-10", "2027-01-16 2027-01-17"]);
        assert_eq!((&found[1]["total"], &found[1]["short"]), (&json!(185500), &json!(20000)));
        assert_eq!(found[1]["bills"], json!([
            {"payee":"Landlord","amount":180000,"short":20000,"categoryId":"rent","categoryName":"Rent","scheduleId":"a"},
            {"payee":"Fibre","amount":5500,"short":0,"categoryId":"net","categoryName":"Internet","scheduleId":"b"}]));
        assert_eq!((&found[0]["bills"][0]["short"], &found[0]["short"]), (&Value::Null, &json!(0)), "no category: not known, never short");
        // A reminder whose day has gone isn't moved to a later one, and a month is as far as it looks.
        assert_eq!(when(&days(3, "2026-12-17")), ["2026-12-17 2026-12-20", "2027-01-07 2027-01-10", "2027-01-14 2027-01-17"]);
        assert_eq!(when(&days(0, "2026-12-17")), ["2026-12-18 2026-12-18", "2026-12-20 2026-12-20", "2027-01-10 2027-01-10"]);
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
    fn a_placeholder_keeps_its_spending_without_an_overspending_prompt() {
        let mut value = base();
        value["categories"].as_array_mut().unwrap().push(json!({
            "id":"holding","name":"Uncategorized","group":"Other","target":0
        }));
        value["transactions"].as_array_mut().unwrap().push(tx("held","2026-12-10","checking","Cafe",-500,Some("holding")));
        let s = snapshot(&budget(value), "2026-12-17").unwrap();
        assert_eq!(category(&s, "holding").available, -500);
        assert!(category(&s, "holding").hidden);
        assert!(s.nudges.iter().all(|n| n.category_id.as_deref() != Some("holding")));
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

    /// `billed`, with December's 100.00 for bills and these schedules added: (id, due date, amount, category).
    fn with_january(december: i64, january: Option<i64>, payments: &[(&str, &str, i64, &str)]) -> Value {
        let mut value = billed(december, payments);
        if let Some(amount) = january {
            value["assignments"].as_array_mut().unwrap().push(json!({"month":"2027-01","categoryId":"bills","amount":amount}));
        }
        value
    }

    fn standing<'a>(s: &'a Snapshot, id: &str) -> (&'a str, &'a str, i64, Option<i64>) {
        let b = s.upcoming.iter().find(|b| b.schedule_id.as_deref() == Some(id)).unwrap();
        (b.status.as_str(), b.funding_status.as_str(), b.short, b.shortfall)
    }

    #[test]
    fn b07_a_january_bill_seen_on_december_30_is_known_partial_or_unknown() {
        // Plan 8.5: 100 left in December, a pending 70 December claim (due the 31st, not
        // entered) and a 90 bill due 1 January, all from Bills, seen on 30 December.
        let payments = [("dec", "2026-12-31", 7000, "bills"), ("jan", "2027-01-01", 9000, "bills")];
        // No January funding yet: the 30 left after December's claim is held, but whether January
        // has the rest isn't known. Unknown, no shortfall, no nudge.
        let value = with_january(10000, None, &payments);
        let b = budget(value.clone());
        let s = with_days(&value, "2026-12-30", 7);
        assert_eq!(standing(&s, "dec"), ("funded", "funded", 0, Some(0)));
        assert_eq!(standing(&s, "jan"), ("later", "unknown", 0, None));
        assert!(warned(&s).is_empty());
        let context = CalculationContext::new("2026-12", "2026-12-30").unwrap();
        let shared = funding::reservations(&b, &context, "2027-01-31").unwrap();
        let jan = shared.schedule("jan", "2027-01-01").unwrap();
        assert_eq!((jan.reserved, jan.status), (3000, Status::Unknown));
        // January assigns 20: 100 carried plus 20, less the 70 claim, leaves 50 for the bill: 40 short.
        let s = with_days(&with_january(10000, Some(2000), &payments), "2026-12-30", 7);
        assert_eq!(standing(&s, "jan"), ("short", "short", 4000, Some(4000)));
        let nudge = s.nudges.iter().find(|n| n.kind == "billShort").unwrap();
        assert_eq!((nudge.schedule_id.as_deref(), nudge.amount, nudge.due_date.as_deref()), (Some("jan"), Some(4000), Some("2027-01-01")));
        // An assignment of 60 instead covers it.
        let s = with_days(&with_january(10000, Some(6000), &payments), "2026-12-30", 7);
        assert_eq!(standing(&s, "jan"), ("funded", "funded", 0, Some(0)));
        assert!(warned(&s).is_empty());
        // Carry alone covering it is funded with no January evidence: 200 less 70 leaves 130.
        let s = with_days(&with_january(20000, None, &payments), "2026-12-30", 7);
        assert_eq!(standing(&s, "jan"), ("funded", "funded", 0, Some(0)));
        // Reading enters nothing and reserves nothing.
        let before = budget(with_january(10000, Some(2000), &payments));
        let after = before.clone();
        snapshot(&after, "2026-12-30").unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn x17_on_december_30_warnings_and_counts_follow_the_shared_funding() {
        // December: 100 for Bills, a 70 claim on the 31st. January: 20 more for Bills and 5 for
        // Other. A 90 Bills bill on 1 January, five bills from Spare (no January money yet) on the
        // 2nd, and nine 10 bills from Other on the 5th.
        let mut payments: Vec<(String, String, i64, &str)> = vec![
            ("dec".into(), "2026-12-31".into(), 7000, "bills"), ("jan".into(), "2027-01-01".into(), 9000, "bills"),
        ];
        payments.extend((1..=5).map(|i| (format!("spare{i}"), "2027-01-02".into(), 1000, "spare")));
        payments.extend((1..=9).map(|i| (format!("other{i}"), "2027-01-05".into(), 1000, "other")));
        let borrowed: Vec<(&str, &str, i64, &str)> = payments.iter().map(|(i, d, a, c)| (i.as_str(), d.as_str(), *a, *c)).collect();
        let mut value = with_january(10000, Some(2000), &borrowed);
        value["categories"].as_array_mut().unwrap().push(json!({"id":"spare","name":"Spare","group":"Bills","target":0}));
        value["assignments"].as_array_mut().unwrap().push(json!({"month":"2027-01","categoryId":"other","amount":500}));
        let three = with_days(&value, "2026-12-30", 3);
        let seven = with_days(&value, "2026-12-30", 7);
        let fourteen = with_days(&value, "2026-12-30", 14);
        // The five unknown bills on the 2nd come before the shortfalls and never crowd them out.
        assert!(seven.upcoming.iter().filter(|b| b.category_id.as_deref() == Some("spare")).all(|b| b.funding_status == "unknown"));
        // Through 2 January: the 40 short January bill alone.
        assert_eq!((warned(&three), three.more_bill_warnings), (vec!["jan"], 0));
        // Through 6 January: it and the nine Other bills (5 of the first, 10 of each other).
        assert_eq!((warned(&seven), seven.more_bill_warnings), (vec!["jan", "other1", "other2"], 7));
        let amounts: Vec<Option<i64>> = seven.nudges.iter().filter(|n| n.kind == "billShort").map(|n| n.amount).collect();
        assert_eq!(amounts, vec![Some(4000), Some(500), Some(1000)]);
        assert_eq!((warned(&fourteen), fourteen.more_bill_warnings), (vec!["jan", "other1", "other2"], 7));
        // Coming up is the same fortnight whatever the window: 16 bills, 8 listed and 8 more.
        for s in [&three, &seven, &fourteen] {
            assert_eq!((s.upcoming.len(), s.more_bills), (8, 8));
            assert_eq!(s.upcoming, seven.upcoming);
        }
    }

    #[test]
    fn missed_occurrences_share_their_groups_money_oldest_first() {
        // November's and December's 90 rent were never entered; Bills holds 120.
        let mut value = billed(12000, &[]);
        value["schedules"] = json!([{"id":"m","nextDate":"2026-11-18","anchorDate":"2026-01-18","frequency":"monthly","paused":false,
            "transaction": tx("tm", "2026-11-18", "checking", "Rent", -9000, Some("bills"))}]);
        let s = with_days(&value, "2026-12-19", 7);
        let rows: Vec<(Option<&str>, &str, Option<i64>)> = s.upcoming.iter().map(|b| (b.due_date.as_deref(), b.funding_status.as_str(), b.shortfall)).collect();
        assert_eq!(rows, vec![(Some("2026-11-18"), "funded", Some(0)), (Some("2026-12-18"), "short", Some(6000))]);
        // The calendar shows both today, the second short.
        let days: Vec<(&str, bool)> = s.agenda.iter().filter(|d| d.payee == "Rent").map(|d| (d.date.as_str(), d.short)).collect();
        assert_eq!(days[..2], [("2026-12-19", false), ("2026-12-19", true)]);
    }

    /// The car loan of `loan_records::tests` (12,000.00 at 6%, a 350.00 minimum on the 20th from
    /// January 2027, a 450.00 plan funded from Auto), with `january` assigned to Auto.
    fn car(january: i64) -> Budget {
        let mut b = crate::loan_records::tests::planned(crate::loan_records::tests::plan());
        b.categories.retain(|c| c.id != "food");
        b.assignments = vec![crate::domain::Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "auto".into(), amount: january }];
        b
    }

    #[test]
    fn a_planned_loan_payment_is_a_bill_with_its_planned_amount_and_due_date() {
        let s = snapshot_with(&car(40000), "2027-01-15", Options { bill_nudge_days: 7 }).unwrap();
        let loan: Vec<&Bill> = s.upcoming.iter().filter(|b| b.loan_account_id.is_some()).collect();
        assert_eq!(loan.len(), 1);
        let bill = loan[0];
        // No schedule: it opens in the loan's account. Its payee is the loan's name.
        assert_eq!((bill.schedule_id.as_deref(), bill.loan_account_id.as_deref(), bill.payee.as_str()), (None, Some("car"), "Car loan"));
        assert_eq!((bill.date.as_str(), bill.due_date.as_deref(), bill.amount), ("2027-01-20", Some("2027-01-20"), 45000));
        assert_eq!((bill.category_id.as_deref(), bill.category_name.as_deref()), (Some("auto"), Some("Auto")));
        // 400 of the 450: short 50, all of it the voluntary extra, so no nudge.
        assert_eq!((bill.funding_status.as_str(), bill.shortfall), ("short", Some(5000)));
        assert!(warned(&s).is_empty() && s.nudges.iter().all(|n| n.kind != "billShort"));
        // 300 leaves the minimum 50 short as well: a nudge for the whole 150.
        let s = snapshot_with(&car(30000), "2027-01-15", Options { bill_nudge_days: 7 }).unwrap();
        let nudge = s.nudges.iter().find(|n| n.kind == "billShort").unwrap();
        assert_eq!((nudge.payee.as_deref(), nudge.amount, nudge.due_date.as_deref(), nudge.schedule_id.as_deref()), (Some("Car loan"), Some(15000), Some("2027-01-20"), None));
        // The calendar has it once, short (February's is past its five weeks).
        let days: Vec<(&str, &str, i64, bool)> = s.agenda.iter().map(|d| (d.date.as_str(), d.payee.as_str(), d.amount, d.short)).collect();
        assert_eq!(days.iter().filter(|d| d.1 == "Car loan").count(), 1);
        assert_eq!(days[0], ("2027-01-20", "Car loan", 45000, true));
        // The loan's envelope is held for it: no share for the day, not everyday spending.
        let auto = category(&s, "auto");
        assert_eq!((auto.loan, auto.daily, auto.everyday), (true, None, false));
        let json = serde_json::to_value(&s).unwrap();
        let auto = json["categories"].as_array().unwrap().iter().find(|c| c["id"] == "auto").unwrap();
        assert_eq!(auto["loan"], json!(true));
        assert!(json["categories"].as_array().unwrap().iter().filter(|c| c["id"] != "auto").all(|c| c.get("loan").is_none()));
    }

    #[test]
    fn a_missed_installment_is_one_bill_with_its_open_extra() {
        // The 20 January payment wasn't made; on the 25th Auto has 400. The missed 350 minimum is
        // held first and is funded; the 100 extra, open until January ends, has 50: one 450 bill,
        // short 50, all of it the extra, so no nudge.
        let s = snapshot_with(&car(40000), "2027-01-25", Options { bill_nudge_days: 7 }).unwrap();
        let rows: Vec<(&str, Option<&str>, i64, &str, Option<i64>)> = s.upcoming.iter().filter(|b| b.loan_account_id.is_some())
            .map(|b| (b.date.as_str(), b.due_date.as_deref(), b.amount, b.funding_status.as_str(), b.shortfall)).collect();
        assert_eq!(rows, vec![("2027-01-25", Some("2027-01-20"), 45000, "short", Some(5000))]);
        assert!(warned(&s).is_empty());
        // With 300 the minimum is 50 short too: a nudge for 150.
        let s = snapshot_with(&car(30000), "2027-01-25", Options { bill_nudge_days: 7 }).unwrap();
        let nudge = s.nudges.iter().find(|n| n.kind == "billShort").unwrap();
        assert_eq!((nudge.amount, nudge.due_date.as_deref()), (Some(15000), Some("2027-01-20")));
    }

    #[test]
    fn a_linked_schedule_and_the_plans_extra_are_each_one_bill() {
        // A 350 schedule on the 18th linked to the 450 plan: the schedule's 350, and the 100 extra
        // outside it, once each; a direct transfer to savings still isn't a bill.
        let mut b = car(40000);
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["linkedScheduleId"] = json!("car-transfer");
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"]["firstScheduleDate"] = json!("2027-01-18");
        let mut saving = crate::loan_records::tests::transfer("save", "2027-01-17", 5000);
        saving.transfer_account_id = Some("card".into());
        saving.splits[0].category_id = None;
        b.extra.insert("schedules".into(), json!([
            {"id": "car-transfer", "nextDate": "2027-01-18", "anchorDate": "2027-01-18", "frequency": "monthly", "paused": false,
             "transaction": crate::loan_records::tests::transfer("template", "2027-01-18", 35000)},
            {"id": "save", "nextDate": "2027-01-17", "anchorDate": "2027-01-17", "frequency": "monthly", "paused": false, "transaction": saving},
        ]));
        let s = snapshot_with(&b, "2027-01-15", Options { bill_nudge_days: 7 }).unwrap();
        let rows: Vec<(Option<&str>, Option<&str>, &str, Option<&str>, i64, &str, Option<i64>)> = s.upcoming.iter()
            .map(|b| (b.schedule_id.as_deref(), b.loan_account_id.as_deref(), b.payee.as_str(), b.due_date.as_deref(), b.amount, b.funding_status.as_str(), b.shortfall))
            .collect();
        assert_eq!(rows, vec![
            // The schedule's 350 comes first from Auto's 400, being scheduled; the extra has 50 of its 100.
            (Some("car-transfer"), Some("car"), "Car loan", Some("2027-01-18"), 35000, "funded", Some(0)),
            (None, Some("car"), "Car loan", Some("2027-01-20"), 10000, "short", Some(5000)),
        ]);
        assert!(warned(&s).is_empty());
        assert!(s.agenda.iter().all(|d| d.payee != "" && d.amount != 5000));
    }

    #[test]
    fn x06_a_missed_december_bill_and_loan_payment_agree_with_the_forecast_target_and_reservations() {
        // The loan's first 350 minimum (450 plan) fell due 20 December and a 90 power bill 18
        // December; neither was paid. On 2 January, January has 500 for Auto and 90 for Power.
        let mut plan = crate::loan_records::tests::plan();
        plan["effectiveMonth"] = json!("2026-12");
        plan["firstDueDate"] = json!("2026-12-20");
        let mut b = crate::loan_records::tests::planned(plan);
        b.categories.retain(|c| c.id != "food");
        b.categories.push(crate::domain::Category { extra: Default::default(), id: "power".into(), name: "Power".into(), group: "Bills".into(), target: 0 });
        let mut power = crate::loan_records::tests::transfer("power-template", "2026-12-18", 9000);
        (power.transfer_account_id, power.transfer_status, power.payee) = (None, None, "Power company".into());
        power.splits[0].category_id = Some("power".into());
        b.extra.insert("schedules".into(), json!([
            {"id": "power", "nextDate": "2026-12-18", "anchorDate": "2026-12-18", "frequency": "monthly", "paused": false, "transaction": power}
        ]));
        b.assignments = vec![
            crate::domain::Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "auto".into(), amount: 50000 },
            crate::domain::Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "power".into(), amount: 9000 },
        ];
        let today = "2027-01-02";
        let s = snapshot_with(&b, today, Options { bill_nudge_days: 14 }).unwrap();
        // Coming up: each missed one on today with its own due date and its own occurrence key.
        let rows: Vec<(Option<&str>, Option<&str>, &str, Option<&str>, i64, &str)> = s.upcoming.iter()
            .map(|b| (b.schedule_id.as_deref(), b.loan_account_id.as_deref(), b.date.as_str(), b.due_date.as_deref(), b.amount, b.funding_status.as_str()))
            .collect();
        assert_eq!(rows, vec![
            (Some("power"), None, today, Some("2026-12-18"), 9000, "funded"),
            (None, Some("car"), today, Some("2026-12-20"), 35000, "funded"),
        ]);
        // The shared reservations say the same of both, and of January's own (on the calendar).
        let context = CalculationContext::new("2027-01", today).unwrap();
        let shared = funding::reservations(&b, &context, "2027-02-05").unwrap();
        let group = |id: &str| shared.arrears.iter().find(|a| a.arrears.schedule_id.as_deref() == Some(id) || a.arrears.loan_account_id.as_deref() == Some(id)).unwrap();
        assert_eq!((group("power").status, group("power").reserved), (Status::Funded, 9000));
        assert_eq!((group("car").status, group("car").reserved, group("car").arrears.earliest.as_str()), (Status::Funded, 35000, "2026-12-20"));
        let jan_power = shared.schedule("power", "2027-01-18").unwrap();
        let jan_loan = shared.items.iter().find(|r| r.key == Key::Loan { loan_account_id: "car".into(), due_date: "2027-01-20".into() }).unwrap();
        assert_eq!((jan_power.status, jan_power.shortfall), (Status::Short, Some(9000)));
        assert_eq!((jan_loan.status, jan_loan.reserved, jan_loan.shortfall), (Status::Short, 15000, Some(30000)));
        let calendar: Vec<(&str, &str, i64, bool)> = s.agenda.iter().map(|d| (d.date.as_str(), d.payee.as_str(), d.amount, d.short)).collect();
        assert_eq!(calendar, vec![
            (today, "Car loan", 35000, false), (today, "Power company", 9000, false),
            ("2027-01-18", "Power company", 9000, true), ("2027-01-20", "Car loan", 45000, true),
        ]);
        // Both January payments are short, but after the fortnight's warning window: no nudge yet.
        let warning: Vec<(Option<&str>, Option<i64>)> = s.nudges.iter().filter(|n| n.kind == "billShort").map(|n| (n.due_date.as_deref(), n.amount)).collect();
        assert_eq!(warning, vec![]);
        // The Forecast's due-now groups have the same original dates and amounts, counted once on
        // the next day.
        let forecast = crate::reports::forecast_for_accounts(&b, today, "2027-01-31", &[]).unwrap();
        let due: Vec<(&str, Option<&str>, Option<&str>, i64, &str, Option<&str>)> = forecast.due_now.iter()
            .map(|d| (d.kind, d.schedule_id.as_deref(), d.loan_account_id.as_deref(), d.amount, d.due_date.as_str(), d.date.as_deref()))
            .collect();
        assert_eq!(due, vec![
            ("schedule", Some("power"), None, -9000, "2026-12-18", Some("2027-01-03")),
            ("loan", None, Some("car"), -35000, "2026-12-20", Some("2027-01-03")),
        ]);
        // The target asks for the same: December's 350 in arrears, January's 350 minimum and 100
        // extra; of the 500 assigned, 350 holds the arrears and 150 the January payment.
        let auto = engine::calculate_in(&b, "2027-01", &context).unwrap().categories.into_iter().find(|c| c.id == "auto").unwrap();
        let target = auto.effective_target.unwrap();
        assert_eq!((target.arrears, target.required, target.unscheduled_extra), (35000, 35000, 10000));
        assert_eq!((target.unmet_required, target.unmet_optional), (20000, 10000));
        let widget_auto = category(&s, "auto");
        assert_eq!((widget_auto.needed, widget_auto.target_required), (auto.needed, auto.target_period.map_or(0, |p| p.total)));
    }

    /// The Forecast's B02 fixture (shared/fixtures/forecast-due-now.json, which the iOS widget
    /// tests read through the engine too) with December's money: 100 for Phone, 1,000 for Rent and
    /// 200 for Auto, seen on 17 December.
    fn forecast_fixture(assigned: bool) -> Budget {
        let fixture: Value = serde_json::from_str(include_str!("../../../shared/fixtures/forecast-due-now.json")).unwrap();
        let mut value = fixture["budget"].clone();
        if assigned {
            value["assignments"] = json!([{"month":"2026-12","categoryId":"phone","amount":10000},
                {"month":"2026-12","categoryId":"rent","amount":100000},{"month":"2026-12","categoryId":"auto","amount":20000}]);
        }
        budget(value)
    }

    #[test]
    fn x06_the_shared_forecast_fixture_on_the_widgets() {
        let s = snapshot_with(&forecast_fixture(true), "2026-12-17", Options { bill_nudge_days: 7 }).unwrap();
        type Row<'a> = (Option<&'a str>, Option<&'a str>, &'a str, Option<&'a str>, i64, &'a str, &'a str, Option<i64>);
        let rows: Vec<Row> = s.upcoming.iter().map(|b| (b.schedule_id.as_deref(), b.loan_account_id.as_deref(), b.date.as_str(),
            b.due_date.as_deref(), b.amount, b.status.as_str(), b.funding_status.as_str(), b.shortfall)).collect();
        assert_eq!(rows, vec![
            // Three missed phone bills on today, each with its own due date: 100 covers the two oldest.
            (Some("phone"), None, "2026-12-17", Some("2026-10-10"), 5000, "funded", "funded", Some(0)),
            (Some("phone"), None, "2026-12-17", Some("2026-11-10"), 5000, "funded", "funded", Some(0)),
            (Some("phone"), None, "2026-12-17", Some("2026-12-10"), 5000, "short", "short", Some(5000)),
            (Some("rent"), None, "2026-12-17", Some("2026-12-17"), 100000, "funded", "funded", Some(0)),
            // The linked 350 schedule pays the loan, and the plan's 100 extra is one bill of its own.
            (Some("car-transfer"), Some("car"), "2026-12-20", Some("2026-12-20"), 35000, "short", "short", Some(15000)),
            (None, Some("car"), "2026-12-20", Some("2026-12-20"), 10000, "short", "short", Some(10000)),
        ]);
        assert!(s.upcoming.iter().all(|b| b.payee != "" && b.payee != "Employer"));
        // The salary is money in and the move to savings a direct transfer: neither is a bill.
        let nudges: Vec<(Option<&str>, Option<&str>, Option<i64>)> = s.nudges.iter().filter(|n| n.kind == "billShort")
            .map(|n| (n.schedule_id.as_deref(), n.due_date.as_deref(), n.amount)).collect();
        // The extra short of all of itself never warns.
        assert_eq!(nudges, vec![(Some("phone"), Some("2026-12-10"), Some(5000)), (Some("car-transfer"), Some("2026-12-20"), Some(15000))]);
        let calendar: Vec<(&str, &str, i64, bool, bool)> = s.agenda.iter().map(|d| (d.date.as_str(), d.payee.as_str(), d.amount, d.income, d.short)).collect();
        assert_eq!(calendar, vec![
            ("2026-12-17", "Employer", 300000, true, false), ("2026-12-17", "Landlord", 100000, false, false),
            ("2026-12-17", "Phone Co", 5000, false, false), ("2026-12-17", "Phone Co", 5000, false, false),
            ("2026-12-17", "Phone Co", 5000, false, true),
            ("2026-12-20", "Car loan", 35000, false, true), ("2026-12-20", "Car loan", 10000, false, true),
            ("2027-01-10", "Phone Co", 5000, false, false), ("2027-01-15", "Employer", 300000, true, false),
            ("2027-01-17", "Landlord", 100000, false, false),
            ("2027-01-20", "Car loan", 35000, false, false), ("2027-01-20", "Car loan", 10000, false, false),
        ]);
        // The Forecast lists the same missed phone bills from 10 October and the same loan payments.
        let forecast = crate::reports::forecast_for_accounts(&forecast_fixture(true), "2026-12-17", "2027-01-31", &[]).unwrap();
        let phone = forecast.due_now.iter().find(|d| d.schedule_id.as_deref() == Some("phone")).unwrap();
        assert_eq!((phone.count, phone.due_date.as_str(), phone.latest.as_str(), phone.amount), (3, "2026-10-10", "2026-12-10", -15000));
        // With no money anywhere yet (no assignments or transactions at all), December's bills are
        // known to be short, as before the shared reservations: not unknown.
        let bare = snapshot_with(&forecast_fixture(false), "2026-12-17", Options { bill_nudge_days: 7 }).unwrap();
        assert!(bare.upcoming.iter().all(|b| b.funding_status == "short" && b.shortfall == Some(b.amount)));
        // Three phone bills, the rent and the loan's 350: five warnings, three shown and two more.
        assert_eq!(bare.nudges.iter().filter(|n| n.kind == "billShort").count(), 3);
        assert_eq!(bare.more_bill_warnings, 2);
    }

    #[test]
    fn the_usual_takes_only_the_explicit_active_pair_and_a_tap_checks_it_again() {
        let fixture: Value = serde_json::from_str(include_str!("../../../shared/fixtures/subcategories.json")).unwrap();
        let mut value = fixture["budget"].clone();
        // Three 4.50 coffees at Blue Bottle on the card, entered with a child the rule doesn't give
        // (Groceries), and three at Kiosk with Coffee, which nothing configures.
        let line = |id: &str, date: &str, payee: &str, child: &str| json!({"id":id,"date":date,"accountId":"card","payee":payee,"memo":"",
            "amount":-450,"status":"cleared","splits":[{"categoryId":"food","subcategoryId":child,"amount":-450}],"transferAccountId":null,"transferStatus":null});
        value["transactions"] = json!([
            line("b1", "2026-10-02", "Blue Bottle", "sc-groceries"), line("b2", "2026-10-09", "Blue Bottle", "sc-groceries"),
            line("b3", "2026-10-16", "Blue Bottle", "sc-groceries"),
            line("k1", "2026-10-03", "Kiosk", "sc-coffee"), line("k2", "2026-10-10", "Kiosk", "sc-coffee"), line("k3", "2026-10-17", "Kiosk", "sc-coffee"),
        ]);
        value["payeeRules"] = json!([{"id":"r","match":"blue bottle","payee":"Blue Bottle","categoryId":"food","subcategoryId":"sc-coffee"}]);
        let usual = |value: &Value, payee: &str| -> Usual {
            snapshot(&budget(value.clone()), "2026-10-20").unwrap().usuals.into_iter().find(|u| u.payee == payee).unwrap()
        };
        // The rule's pair, under the category the purchases had: Coffee, not their Groceries.
        let blue = usual(&value, "Blue Bottle");
        assert_eq!((blue.category_id.as_str(), blue.subcategory_id.as_deref(), blue.subcategory_name.as_deref()), ("food", Some("sc-coffee"), Some("Coffee")));
        // Nothing configured for Kiosk: the category alone, whatever its purchases had.
        let kiosk = usual(&value, "Kiosk");
        assert_eq!((kiosk.subcategory_id.as_deref(), kiosk.subcategory_name.as_deref()), (None, None));
        let json = serde_json::to_value(&kiosk).unwrap();
        assert!(json.get("subcategoryId").is_none() && json.get("subcategoryName").is_none());
        // Quick add stays parent-only: its payees carry no subcategory at all.
        let quick = serde_json::to_value(snapshot(&budget(value.clone()), "2026-10-20").unwrap().payees).unwrap();
        assert!(quick.as_array().unwrap().iter().all(|p| p.get("subcategoryId").is_none() && p["categoryId"] == "food"));
        // A rule for another category gives this usual no child.
        let mut elsewhere = value.clone();
        elsewhere["payeeRules"][0]["categoryId"] = json!("dining");
        elsewhere["payeeRules"][0]["subcategoryId"] = json!("sc-lunch");
        assert_eq!(usual(&elsewhere, "Blue Bottle").subcategory_id, None);

        // At the tap: the child shown holds only while the rule still gives exactly it.
        let tap = |value: &Value, intended: Value| crate::commands::read(&budget(value.clone()), "widgetUsualChild",
            &json!({"payee":"Blue Bottle","categoryId":"food","accountId":"card","subcategoryId":intended})).unwrap()["subcategoryId"].clone();
        assert_eq!(tap(&value, json!("sc-coffee")), json!("sc-coffee"));
        // Shown without one: saved without one, even though one is configured now.
        assert_eq!(tap(&value, Value::Null), Value::Null);
        // Archived before the tap: the category alone.
        let mut archived = value.clone();
        archived["subcategories"][1]["archived"] = json!(true);
        assert_eq!(usual(&archived, "Blue Bottle").subcategory_id, None);
        assert_eq!(tap(&archived, json!("sc-coffee")), Value::Null);
        // Changed to another child before the tap: the category alone, never the new child.
        let mut changed = value.clone();
        changed["payeeRules"][0]["subcategoryId"] = json!("sc-groceries");
        assert_eq!(tap(&changed, json!("sc-coffee")), Value::Null);
        // A child of another category is never taken.
        assert_eq!(tap(&value, json!("sc-lunch")), Value::Null);
        // The saved default's pair counts the same way when no rule names a category.
        let mut by_default = value.clone();
        by_default["payeeRules"] = json!([]);
        by_default["payees"] = json!([{"id":"p","name":"Blue Bottle","categoryId":"food","subcategoryId":"sc-groceries"}]);
        assert_eq!(usual(&by_default, "Blue Bottle").subcategory_id.as_deref(), Some("sc-groceries"));
        assert_eq!(tap(&by_default, json!("sc-groceries")), json!("sc-groceries"));
        // A missing parameter is refused.
        assert!(crate::commands::read(&budget(value), "widgetUsualChild", &json!({"payee":"Blue Bottle"})).is_err());
    }

    #[test]
    fn recent_shows_a_lines_own_subcategory() {
        let fixture: Value = serde_json::from_str(include_str!("../../../shared/fixtures/subcategories.json")).unwrap();
        let mut value = fixture["budget"].clone();
        let line = |id: &str, category: &str, child: Option<&str>| json!({"id":id,"date":"2026-10-05","accountId":"card","payee":"Shop","memo":"",
            "amount":-100,"status":"cleared","splits":[{"categoryId":category,"subcategoryId":child,"amount":-100}],"transferAccountId":null,"transferStatus":null});
        value["transactions"] = json!([line("plain", "food", None), line("coffee", "food", Some("sc-coffee")), line("old", "food", Some("sc-old"))]);
        let s = snapshot(&budget(value), "2026-10-20").unwrap();
        let rows: Vec<(&str, Option<&str>, Option<&str>)> = s.recent.iter().map(|r| (r.id.as_str(), r.category_name.as_deref(), r.subcategory_name.as_deref())).collect();
        // Newest first; an archived child is still the one the purchase was saved with.
        assert_eq!(rows, vec![
            ("old", Some("Food & Drinks"), Some("Old label")),
            ("coffee", Some("Food & Drinks"), Some("Coffee")),
            ("plain", Some("Food & Drinks"), None),
        ]);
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

    /// Every budget in the shared fixtures (each file under shared/fixtures that holds one), and
    /// this module's own, on days before, through and after its history.
    fn shared_fixture_budgets() -> Vec<(String, Budget)> {
        const FILES: &[(&str, &str)] = &[
            ("accounts", include_str!("../../../shared/fixtures/accounts.json")),
            ("forecast-due-now", include_str!("../../../shared/fixtures/forecast-due-now.json")),
            ("investments-report", include_str!("../../../shared/fixtures/investments-report.json")),
            ("investments-report-legacy", include_str!("../../../shared/fixtures/investments-report-legacy.json")),
            ("loan-funding-x14", include_str!("../../../shared/fixtures/loan-funding-x14.json")),
            ("loan-payoff", include_str!("../../../shared/fixtures/loan-payoff.json")),
            ("loan-writes", include_str!("../../../shared/fixtures/loan-writes.json")),
            ("native-roundtrip", include_str!("../../../shared/fixtures/native-roundtrip.json")),
            ("patch-cases", include_str!("../../../shared/fixtures/patch-cases.json")),
            ("payee-choices", include_str!("../../../shared/fixtures/payee-choices.json")),
            ("subcategories", include_str!("../../../shared/fixtures/subcategories.json")),
        ];
        fn budgets_in(path: String, v: &Value, out: &mut Vec<(String, Value)>) {
            match v {
                Value::Object(o) => {
                    if o.get("accounts").is_some_and(Value::is_array) && o.get("transactions").is_some_and(Value::is_array) {
                        out.push((path.clone(), v.clone()));
                    }
                    for (k, x) in o {
                        budgets_in(format!("{path}.{k}"), x, out);
                    }
                }
                Value::Array(a) => {
                    for (i, x) in a.iter().enumerate() {
                        budgets_in(format!("{path}[{i}]"), x, out);
                    }
                }
                _ => {}
            }
        }
        let mut found = vec![];
        for (file, text) in FILES {
            budgets_in(file.to_string(), &serde_json::from_str(text).unwrap(), &mut found);
        }
        let mut out: Vec<(String, Budget)> = found.into_iter()
            .filter_map(|(path, raw)| serde_json::from_value::<Budget>(raw).ok().map(|b| (path, b)))
            .filter(|(_, b)| crate::domain::validate(b).is_ok())
            .collect();
        out.push(("widgets.base".into(), budget(base())));
        out.push(("widgets.forecast_fixture(assigned)".into(), forecast_fixture(true)));
        out
    }

    /// Days to look at a budget on: before its first month, in its first, middle and last months
    /// (first, middle and last days), the month after, and a year's turn.
    fn days_for(b: &Budget) -> Vec<String> {
        let mut months: Vec<String> = b.transactions.iter().map(|t| t.date[..7].to_owned())
            .chain(b.assignments.iter().map(|a| a.month.clone()))
            .collect();
        months.sort();
        months.dedup();
        let mut days: Vec<String> = vec!["2026-12-17".into(), "2026-12-31".into(), "2027-01-01".into()];
        if let (Some(first), Some(last)) = (months.first(), months.last()) {
            let first = parse(&format!("{first}-01")).unwrap();
            let last = parse(&format!("{last}-01")).unwrap();
            let middle = parse(&format!("{}-01", months[months.len() / 2])).unwrap();
            let end = |d: NaiveDate| d.checked_add_months(Months::new(1)).unwrap() - Duration::days(1);
            for d in [first - Duration::days(20), first, first + Duration::days(14), end(first), middle + Duration::days(9),
                last, last + Duration::days(14), end(last), end(last) + Duration::days(1)] {
                days.push(d.to_string());
            }
        }
        days.sort();
        days.dedup();
        days
    }

    /// Review 7 (A7-F1): the snapshot reads the budget's history once, for this month's figures
    /// and the bills' reservations alike, and shows exactly what it showed when each read its own:
    /// every snapshot field, every month summary field (a linked loan's removable surplus too,
    /// which an earlier month once left out) and every reservation.
    #[test]
    fn one_walk_of_the_history_gives_the_same_snapshot_as_two_on_every_shared_fixture() {
        let (mut shown, mut compared, mut linked, mut before_history) = (0, 0, 0, 0);
        for (path, b) in shared_fixture_budgets() {
            let has_linked = b.categories.iter().any(funding::is_linked);
            for today in days_for(&b) {
                for nudge in BILL_NUDGE_CHOICES {
                    let options = Options { bill_nudge_days: nudge };
                    let shared = snapshot_from(&b, &today, options, Walk::Shared);
                    let separate = snapshot_from(&b, &today, options, Walk::Separate);
                    assert_eq!(shared, separate, "{path} on {today}, {nudge} days");
                    shown += usize::from(shared.is_ok() && nudge == DEFAULT_BILL_NUDGE_DAYS);
                }
                let month = &today[..7];
                let context = CalculationContext::new(month, &today).unwrap();
                let through = (parse(&today).unwrap() + Duration::days(AGENDA_DAYS - 1)).to_string();
                let Ok(history) = funding::History::read(&b, &context, &through) else { continue };
                before_history += usize::from(!history.months().contains_key(month));
                let json_summary = |s: Summary| serde_json::to_value(s).unwrap();
                let alone = engine::calculate_in(&b, month, &context).map(json_summary);
                assert_eq!(history.summary(month).map(json_summary), alone, "{path} on {today}");
                let json = |r: funding::Reservations| serde_json::to_value(r).unwrap();
                let shared = history.reserve().map(json);
                assert_eq!(shared, funding::reservations(&b, &context, &through).map(json), "{path} on {today}");
                compared += 1;
                linked += usize::from(has_linked);
            }
        }
        // Every shared fixture budget on several days, linked loan goals among them, and days
        // before a budget's first month (which the history doesn't hold).
        assert!(shown >= 300 && compared >= 300, "only {shown} snapshots and {compared} days compared");
        assert!(linked >= 20, "only {linked} days with a linked loan goal");
        assert!(before_history >= 20, "only {before_history} days before a budget's history");
    }
}
