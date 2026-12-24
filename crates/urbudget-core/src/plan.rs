//! A budget's months over a period, category by category (Requests 72 and 73): what a category's
//! Plan page and the Budget calendar show.
//!
//! Months up to the current one are what happened, as the budget page calculates them. Later
//! months are rolled forward on a copy of the budget: what's expected to go out is entered as
//! spending (scheduled transactions, bills from targets on their due days, planned loan payments,
//! and each everyday target's spending as the Forecast counts it), then each month is given what
//! its targets still ask for (`targetFundingRequired` less what's funded), as Fund targets would
//! give it, but without covering overspending, so a month a bill outgrows its target shows short.
//! The plan is the targets: there is nothing else to save, and changing it means changing a target from a
//! later month (`target_changes.rs`).
//!
//! What's expected comes from the Forecast (`reports::forecast`, `ahead.rs`): its scheduled events
//! and its bills and loan payments, each with its category, after today, and transactions already
//! entered for later dates (listed; they're in the budget already). The rest of the current
//! month's go into the copy as well, so the next month starts from what will be left (`ending`).
//! Everyday spending is each everyday target's, as the Forecast counts the target in force that
//! month (`forecast_treatment.rs`, a weekly one for each of the month's weeks), less known spending
//! in that month, by the month's end: the current month's too, less what it has spent so far, so a
//! month's leftover everyday money isn't carried into the next as if it would never be spent. A
//! later target increase puts more aside rather than spending more (never more than the target
//! today), so a raise or a one-off can cover a bill ahead; what a raise saves up for (its
//! `purchase`) is spent by the end of the month it's needed. Planned with `Spending::Usual`, an
//! everyday category spends what it usually does instead, where that's more than its target asks.
//!
//! Recent months say what each everyday category usually spends (`Usual`: its last full months
//! against its target). With expected income (`ahead::expected_income_in`, which can change from a
//! later month on), each later month also says what's left to assign at its end (`unassigned`).
//!
//! Hidden categories are left out. A month before the budget's first has no categories. A period
//! is up to `MAX_MONTHS` months: a longer one ends there.
use crate::ahead::PlannedKind;
use crate::calendar::{self, CalculationContext};
use crate::domain::*;
use crate::forecast_treatment::Treatment;
use crate::t;
use chrono::Months;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The changes a planner tries on the plan, and the steps that save them.
pub mod edits;
/// What the months ahead come to: the phones' one-screen summary.
pub mod outlook;

/// The longest period a plan covers: three years.
pub const MAX_MONTHS: usize = 36;

/// Where a month's expected spending comes from.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ExpectedKind {
    /// A scheduled transaction.
    Scheduled,
    /// A transaction already entered for a later date: in the budget, so counted where it falls.
    Entered,
    /// A bill from the category's target, on its due date.
    Bill,
    /// A planned loan payment the category funds.
    Loan,
    /// The category's everyday spending, as the Forecast counts its target, by the month's end.
    Everyday,
    /// What a raise saves up for ("Save up for something"), spent by the month's end it's needed.
    Purchase,
}

/// Money expected to go out of a category.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Expected {
    pub category_id: String,
    pub date: String,
    /// Money out (a refund is negative).
    pub amount: i64,
    pub kind: ExpectedKind,
    /// The schedule's payee; empty for the others.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub payee: String,
    /// Everyday spending counted as recent months went, being more than the target asks.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub usual: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PlanMonth {
    pub month: String,
    /// A month after the current one, rolled forward from the targets; otherwise what happened.
    pub planned: bool,
    /// Each visible category's row, as the budget page's month summary has it. In a planned month,
    /// `assigned` is what Fund targets would assign and `activity` the expected spending.
    pub categories: Vec<CategorySummary>,
    /// What's expected to go out in this month after today, by category, in date order.
    pub expected: Vec<Expected>,
    /// What the month's targets ask for (`monthTarget`), over the visible categories.
    pub targets: i64,
    /// A later month: the categories whose target that month adds up month to month (a plain
    /// target, a savings builder, a monthly need with no due day), so a one-off or saving up can
    /// raise it for a while without changing a bill or a balance it's meant to reach.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub adds_up: Vec<String>,
    /// The current month only, with later months planned: each visible category's Available
    /// expected at the month's end, once what's expected after today has gone out. The next month
    /// carries over from this (overspending none), not from Available today.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ending: Option<std::collections::BTreeMap<String, i64>>,
    /// Income: what came in, through the current month; in a later month, what's expected then
    /// (the budget's figure, or a change from a later month on), when the budget expects any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub income: Option<i64>,
    /// From the current month on: the income expected that month, when the budget expects any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_income: Option<i64>,
    /// Money not assigned to a category. The current month: Ready to Assign today. A later month,
    /// with expected income: what's left at its end, once its income has come in and its targets
    /// are given what they ask, after what the month before left (less cash overspending, which
    /// the budget takes back from Ready to Assign).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unassigned: Option<i64>,
}

/// The first planned month a category would end short, and what a month would cover it.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shortfall {
    pub category_id: String,
    pub month: String,
    /// How far below zero its Available would be.
    pub amount: i64,
    /// The first planned month.
    pub from: String,
    /// What more a month, from `from` through `month`, covers it (rounded up to a whole unit).
    /// Zero when a uniform monthly increase cannot safely be recommended.
    pub per_month: i64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The month of today.
    pub current_month: String,
    pub months: Vec<PlanMonth>,
    /// The budget's expected monthly income (the Forecast's), when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_income: Option<i64>,
    pub shortfalls: Vec<Shortfall>,
    /// Each everyday category's recent months against its target, and what it usually spends.
    pub usual: Vec<Usual>,
    /// Every category's target versions, the base first, and whether each adds up month to month
    /// (`target_versions`).
    pub target_versions: BTreeMap<String, Vec<TargetVersion>>,
}

/// One version of a category's target: the base (`from` None) or a change from its month.
#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TargetVersion {
    pub from: Option<String>,
    /// Its amount.
    pub target: i64,
    /// What it asks for each month adds up month to month (`accumulates`): raising it for a month,
    /// a one-off or skipping a month means something.
    pub adds_up: bool,
}

/// Each category's target versions in month order, the base first. The version in force in a
/// month is the last whose `from` is at or before it.
pub fn target_versions(b: &Budget) -> BTreeMap<String, Vec<TargetVersion>> {
    b.categories.iter().map(|c| {
        let base = TargetVersion { from: None, target: c.target, adds_up: accumulates(c) };
        let changes = crate::target_changes::changes(c).into_iter().map(|change| TargetVersion {
            adds_up: accumulates(&crate::target_changes::apply(c, &change)),
            target: change.target,
            from: Some(change.from),
        });
        (c.id.clone(), std::iter::once(base).chain(changes).collect())
    }).collect()
}

/// How the plan counts everyday spending in later months.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spending {
    /// What each target asks (never more than this month's, `everyday_in`).
    #[default]
    Targets,
    /// As recent months went, where that's more than the target asks: it runs short where the
    /// target doesn't cover it.
    Usual,
}

/// A full month of a category's: what its target asked, and what it spent.
#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Spent {
    pub month: String,
    pub target: i64,
    pub spent: i64,
}

/// An everyday category's recent spending against its target (the months before the current one).
#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Usual {
    pub category_id: String,
    /// Its last full months, up to six, oldest first.
    pub months: Vec<Spent>,
    /// What it spends in a month, on average over its last three full months (or fewer).
    pub amount: i64,
    /// How many full months running, up to last month, it spent more than its target asked.
    pub over_running: usize,
}

/// The months a usual figure averages, and the most months shown against the target.
const USUAL_MONTHS: usize = 3;
const SHOWN_MONTHS: usize = 6;

/// An everyday category's recent full months from the budget's history, with what it usually
/// spends: from the first month it spent anything, so a category nothing's been spent from yet has none.
fn usual_of(category: &str, history: &std::collections::BTreeMap<String, Summary>, current: &str) -> Option<Usual> {
    let months: Vec<Spent> = history.iter().filter(|(m, _)| m.as_str() < current)
        .filter_map(|(m, s)| s.categories.iter().find(|r| r.id == category)
            .map(|r| Spent { month: m.clone(), target: r.month_target, spent: r.deposit_activity - r.activity }))
        .skip_while(|m| m.spent == 0)
        .collect();
    if months.is_empty() { return None; }
    let recent = &months[months.len().saturating_sub(USUAL_MONTHS)..];
    let amount = (recent.iter().map(|m| m.spent).sum::<i64>() / recent.len() as i64).max(0);
    let over_running = months.iter().rev().take_while(|m| m.target > 0 && m.spent > m.target).count();
    let months = months[months.len().saturating_sub(SHOWN_MONTHS)..].to_vec();
    Some(Usual { category_id: category.to_owned(), months, amount, over_running })
}

/// The months from `from` through `to`, at most `MAX_MONTHS`.
fn months(from: &str, to: &str) -> Result<Vec<String>, String> {
    if !valid_month(from) || !valid_month(to) || from > to {
        return Err(t!("Choose a valid month."));
    }
    let mut out = vec![];
    let mut at = calendar::parse_month(from)?;
    while calendar::month_of(at).as_str() <= to && out.len() < MAX_MONTHS {
        out.push(calendar::month_of(at));
        at = at.checked_add_months(Months::new(1)).ok_or_else(|| t!("Choose a valid month."))?;
    }
    Ok(out)
}

#[derive(Default)]
struct Everyday {
    known: HashMap<String, HashMap<String, i64>>,
}

/// What a category's target is expected to spend in `month` as everyday spending: its version
/// then (target_changes.rs), if the Forecast counts that version as everyday spending and it asks
/// anything that month, as the Forecast reads each month's version (ahead.rs). Never more than
/// the current month's version, though: a later raise puts more aside rather than spending more,
/// so it can cover a bill ahead. A weekly target spends its weeks in the month, as its funding asks.
fn everyday_in(base: &Category, current: &str, month: &str, schedules: &crate::forecast_treatment::Schedules) -> Result<i64, String> {
    let none = HashMap::new();
    let spends = |m: &str| -> Result<Option<(crate::forecast_treatment::Shape, i64)>, String> {
        let version = crate::targets::for_month(base, m);
        if !crate::ahead::asks_in(&version, m) { return Ok(None); }
        Ok(crate::forecast_treatment::contribution(&version, schedules, &none)?
            .filter(|part| part.suppressed.is_none() && part.effective == Treatment::Everyday)
            .map(|part| (part.shape, version.target)))
    };
    let Some((shape, target)) = spends(month)? else { return Ok(0) };
    let target = match (month > current).then(|| spends(current)).transpose()?.flatten() {
        Some((_, now)) => target.min(now),
        None => target,
    };
    Ok(match shape {
        crate::forecast_treatment::Shape::Weekly => target.saturating_mul(crate::targets::weeks_in(&crate::targets::for_month(base, month), month)),
        _ => target,
    })
}

/// What's expected to go out after today through `through`, by category: the Forecast's
/// scheduled events and its bills and loan payments.
fn expected_after(b: &Budget, today: &str, through: &str, visible: &HashSet<&str>, scheduled: &mut Vec<Transaction>) -> Result<(Vec<Expected>, Everyday), String> {
    let forecast = crate::reports::project(b, today, through, &[], Some(scheduled))?;
    let mut expected = vec![];
    let mut everyday = Everyday::default();
    for e in &forecast.events {
        if e.invested { continue; }
        for (category, amount) in &e.by_category {
            if *amount == 0 || !visible.contains(category.as_str()) { continue; }
            // Planner has actual dates. Allocating a one-off across the visible
            // months would change an earlier shortfall just by extending the view.
            let month = everyday.known.entry(e.date[..7].to_owned()).or_default();
            *month.entry(category.clone()).or_default() += amount;
            let kind = if e.schedule_id.is_some() { ExpectedKind::Scheduled } else { ExpectedKind::Entered };
            expected.push(Expected { category_id: category.clone(), date: e.date.clone(), amount: *amount, kind, payee: e.payee.clone(), usual: false });
        }
    }
    for p in &forecast.ahead.planned {
        let Some(category) = &p.category_id else { continue };
        let kind = match p.kind {
            PlannedKind::Bill => ExpectedKind::Bill,
            PlannedKind::Loan => ExpectedKind::Loan,
            PlannedKind::Income => continue,
        };
        if p.amount == 0 || !visible.contains(category.as_str()) { continue; }
        expected.push(Expected { category_id: category.clone(), date: p.date.clone(), amount: -p.amount, kind, payee: String::new(), usual: false });
    }
    Ok((expected, everyday))
}

/// Spending in `category` on `date`, entered in the copy from `account`.
fn spend(copy: &mut Budget, account: &str, n: usize, category: &str, date: &str, amount: i64) {
    copy.transactions.push(Transaction {
        extra: Default::default(),
        id: format!("plan-{n}"),
        date: date.into(),
        account_id: account.into(),
        payee: String::new(),
        memo: String::new(),
        amount: -amount,
        status: Cleared::Uncleared,
        splits: vec![Split { extra: Default::default(), category_id: Some(category.into()), amount: -amount }],
        transfer_account_id: None,
        transfer_status: None,
    });
}

fn accumulates(c: &Category) -> bool {
    if c.payment_account().is_some() || crate::funding::is_linked(c) { return false; }
    let Some(g) = crate::targets::Goal::read(c) else { return true; };
    match g.kind() {
        "MF" => true,
        // Raising a dated bill can raise the expense too.
        "NEED" => crate::forecast_treatment::shape(c).is_some() && g.monthly() && !g.refill(),
        _ => false,
    }
}

/// Smallest whole currency increment whose additional funding covers the gap.
fn covering_raise(amount: i64, excess: &[i64]) -> i64 {
    let mut lo = 0;
    let mut hi = (amount + excess.iter().copied().min().unwrap_or(0) + 99) / 100;
    while lo < hi {
        let mid = (lo + hi) / 2;
        let added: i128 = excess.iter().map(|v| i128::from((mid * 100 - v).max(0))).sum();
        if added >= i128::from(amount) { hi = mid; } else { lo = mid + 1; }
    }
    lo * 100
}

/// `b`'s months from `from` through `to` ("YYYY-MM"), as seen on `today` ("YYYY-MM-DD").
pub fn plan(b: &Budget, today: &str, from: &str, to: &str) -> Result<Plan, String> {
    plan_with(b, today, from, to, Spending::Targets)
}

/// `plan`, counting everyday spending in later months as `spending` says.
pub fn plan_with(b: &Budget, today: &str, from: &str, to: &str, spending: Spending) -> Result<Plan, String> {
    if !valid_date(today) {
        return Err(t!("Choose valid dates."));
    }
    let months = months(from, to)?;
    let to = months.last().cloned().unwrap_or_else(|| to.to_string());
    let context = CalculationContext::new(&today[..7], today)?;
    let current = context.as_of_month.clone();
    let visible: HashSet<&str> = b.categories.iter().filter(|c| !c.hidden()).map(|c| c.id.as_str()).collect();
    let keep = |mut s: Summary| -> Vec<CategorySummary> {
        s.categories.retain(|c| visible.contains(c.id.as_str()));
        s.categories
    };

    // What happened: the months through the current one, as the budget page has them. All of
    // them, whatever the period: recent months say what each category usually spends.
    let mut rows: HashMap<String, Vec<CategorySummary>> = HashMap::new();
    let history = crate::engine::calculate_history_in(b, &current, &context)?;
    for (month, summary) in &history {
        if months.contains(month) { rows.insert(month.clone(), keep(summary.clone())); }
    }

    // What's expected: after today through the period's end, or the current month's.
    let last_day = calendar::month_end(calendar::parse_month(if to > current { &to } else { &current })?);
    let mut scheduled = vec![];
    let (mut expected, everyday) = expected_after(b, today, &last_day.format("%Y-%m-%d").to_string(), &visible, &mut scheduled)?;
    // The rest of this month's everyday spending, by its end: what each everyday target spends a
    // month, less what's been spent so far (entered later dates too) and what's scheduled after today.
    let this_end = calendar::month_end(calendar::parse_month(&current)?).format("%Y-%m-%d").to_string();
    let schedules = crate::forecast_treatment::schedules(b)?;
    let spenders: Vec<&Category> = b.categories.iter().filter(|c| visible.contains(c.id.as_str())).collect();
    // Each everyday category's recent months, and what it usually spends.
    let mut usual = vec![];
    for c in &spenders {
        if everyday_in(c, &current, &current, &schedules)? <= 0 { continue; }
        if let Some(u) = usual_of(&c.id, &history, &current) { usual.push(u); }
    }
    let usually: HashMap<&str, i64> = usual.iter().map(|u| (u.category_id.as_str(), u.amount)).collect();
    // What an everyday category is expected to spend in a month: its target's, or as recent
    // months went where that's more and the plan counts it so.
    let spends = |c: &Category, month: &str| -> Result<(i64, bool), String> {
        let target = everyday_in(c, &current, month, &schedules)?;
        let more = usually.get(c.id.as_str()).copied().filter(|u| spending == Spending::Usual && target > 0 && *u > target);
        Ok(more.map_or((target, false), |u| (u, true)))
    };
    if this_end.as_str() > today {
        let now = history.get(&current).ok_or_else(|| t!("Choose a valid month."))?;
        for c in &spenders {
            let (target, usual) = spends(c, &current)?;
            if target <= 0 { continue; }
            let category = &c.id;
            let spent = now.categories.iter().find(|r| r.id == *category).map_or(0, |r| r.deposit_activity - r.activity);
            let scheduled: i64 = expected.iter()
                .filter(|e| e.kind == ExpectedKind::Scheduled && e.category_id == *category && e.date.starts_with(current.as_str()))
                .map(|e| e.amount).sum();
            let amount = target - (spent + scheduled).max(0);
            if amount <= 0 { continue; }
            expected.push(Expected { category_id: category.clone(), date: this_end.clone(), amount, kind: ExpectedKind::Everyday, payee: String::new(), usual });
        }
    }

    // What raises save up for, spent by the end of the month each is needed in.
    for c in &spenders {
        for (month, amount) in crate::target_changes::purchases(c) {
            if month <= current || month > to { continue; }
            let end = calendar::month_end(calendar::parse_month(&month)?).format("%Y-%m-%d").to_string();
            expected.push(Expected { category_id: c.id.clone(), date: end, amount, kind: ExpectedKind::Purchase, payee: String::new(), usual: false });
        }
    }

    // The months ahead, rolled forward on a copy.
    let planned: Vec<&String> = months.iter().filter(|m| **m > current).collect();
    let mut shortfalls = vec![];
    let mut ending = None;
    let mut unassigned: HashMap<String, i64> = HashMap::new();
    if let Some(first) = planned.first() {
        // Roll through the hidden months too. The display window can begin
        // well after the first future month. Forecast bounds this to five years.
        let mut simulation = vec![];
        let mut at = calendar::parse_month(&current)?;
        while calendar::month_of(at) < to {
            at = at.checked_add_months(Months::new(1)).ok_or_else(|| t!("Choose a valid month."))?;
            simulation.push(calendar::month_of(at));
        }
        let mut copy = b.clone();
        // Post each original occurrence exactly once. Reconstructing it from
        // category spending would lose the card, transfer and split semantics.
        copy.extra.remove("schedules");
        copy.transactions.extend(scheduled);
        copy.extra.insert("calculationAsOfMonth".into(), json!(current));
        copy.extra.insert("calculationAsOfDate".into(), json!(today));
        let account = b.accounts.iter().filter(|a| !a.archived && a.in_cash_forecast())
            .min_by_key(|a| a.kind != AccountKind::Cash).map(|a| a.id.clone());
        // Everyday spending by each planned month's end, then everything in date order.
        for month in &simulation {
            let end = calendar::month_end(calendar::parse_month(month)?).format("%Y-%m-%d").to_string();
            for c in &spenders {
                let (target, usual) = spends(c, month)?;
                if target <= 0 { continue; }
                let known = everyday.known.get(month).and_then(|m| m.get(&c.id)).copied().unwrap_or(0);
                let amount = target - known.max(0);
                if amount <= 0 { continue; }
                expected.push(Expected { category_id: c.id.clone(), date: end.clone(), amount, kind: ExpectedKind::Everyday, payee: String::new(), usual });
            }
        }
        expected.sort_by(|a, b| a.date.cmp(&b.date).then(a.category_id.cmp(&b.category_id)));
        if let Some(account) = &account {
            for (n, e) in expected.iter().filter(|e| !matches!(e.kind, ExpectedKind::Scheduled | ExpectedKind::Entered)).enumerate() {
                spend(&mut copy, account, n, &e.category_id, &e.date, e.amount);
            }
        }
        // Each month given what its targets still ask for, in order, so each starts from the last.
        // Only that: overspending isn't covered, as Fund targets would cover it, so a month a bill
        // takes more than was put aside shows short.
        // A month that asks for nothing is as it stands: `quiet`.
        let mut quiet = vec![];
        for month in &simulation {
            let summary = crate::engine::calculate_in(&copy, month, &context)?;
            let mut given = false;
            for row in summary.categories.iter().filter(|r| visible.contains(r.id.as_str())) {
                let need = row.target_funding_required - row.target_funding_funded.max(0);
                if need <= 0 { continue; }
                given = true;
                match copy.assignments.iter_mut().find(|a| a.month == *month && a.category_id == row.id) {
                    Some(a) => a.amount += need,
                    None => copy.assignments.push(Assignment { extra: Default::default(), month: (*month).clone(), category_id: row.id.clone(), amount: need }),
                }
            }
            if !given { quiet.push((month.clone(), summary)); }
        }
        // Every month from the next one, shown or not, so a shortfall and what covers it don't
        // depend on the period on screen.
        let last = simulation.last().map(String::as_str).unwrap_or(first);
        let mut ahead: HashMap<String, Vec<CategorySummary>> = HashMap::new();
        for (month, summary) in crate::engine::calculate_history_in(&copy, last, &context)? {
            if month == current {
                let end = keep(summary);
                ending = Some(end.iter().map(|r| (r.id.clone(), r.available)).collect());
                ahead.insert(month, end);
            } else if simulation.contains(&month) {
                ahead.insert(month, keep(summary));
            }
        }
        // The history starts at the first month with anything in it. A new budget with no targets
        // yet has months before that one, and they're in the budget all the same.
        for (month, summary) in quiet { ahead.entry(month).or_insert_with(|| keep(summary)); }
        if let (None, Some(now)) = (&ending, history.get(&current)) {
            ending = Some(now.categories.iter().filter(|r| visible.contains(r.id.as_str())).map(|r| (r.id.clone(), r.available)).collect());
        }
        {
            // Raising a target only adds the part above money already assigned.
            // Track that excess per month instead of assuming every month adds
            // the full increase. Decline advice for versions that won't accumulate.
            let mut excess = HashMap::<&str, Vec<i64>>::new();
            // A snoozed month asks for nothing whatever the target is: it takes no part in the raise.
            let mut asleep = HashMap::<&str, usize>::new();
            let mut seen = HashSet::new();
            let cats: HashMap<_, _> = b.categories.iter().map(|c| (c.id.as_str(), c)).collect();
            for (i, month) in simulation.iter().enumerate() {
                for row in ahead.get(month.as_str()).into_iter().flatten() {
                    if seen.contains(&row.id) { continue; }
                    let c = crate::target_changes::for_month(cats[row.id.as_str()], month);
                    let offsets = excess.entry(&row.id).or_default();
                    let slept = asleep.entry(&row.id).or_default();
                    if row.snoozed {
                        *slept += 1;
                    } else if accumulates(&c) && row.target_funding_required == c.target {
                        offsets.push((row.assigned - c.target).max(0));
                    }
                    if row.available >= 0 { continue; }
                    seen.insert(row.id.clone());
                    let amount = -row.available;
                    let per_month = if !offsets.is_empty() && offsets.len() + *slept == i + 1 { covering_raise(amount, offsets) } else { 0 };
                    shortfalls.push(Shortfall { category_id: row.id.clone(), month: month.clone(), amount, from: simulation[0].clone(), per_month });
                }
            }
        }
        // Money not assigned, month by month, while the budget expects income: Ready to Assign
        // today, the rest of this month's expected income, then each month's income less what its
        // targets are given; cash overspending comes back off it the month after.
        let cats: HashMap<_, _> = b.categories.iter().map(|c| (c.id.as_str(), c)).collect();
        let over = |rows: &[CategorySummary]| -> i64 {
            rows.iter().filter(|r| cats.get(r.id.as_str()).is_some_and(|c| c.payment_account().is_none()))
                .map(|r| ((-r.available).max(0) - r.credit_overspending.max(0)).max(0)).sum()
        };
        if let (Some(expected), Some(now)) = (crate::ahead::expected_income_in(b, &current), history.get(&current)) {
            let mut run = now.ready_to_assign + (expected - (now.income - now.deposit_income)).max(0) - over(ahead.get(&current).map(Vec::as_slice).unwrap_or(&[]));
            for month in &simulation {
                let Some(income) = crate::ahead::expected_income_in(b, month) else { break };
                let Some(rows) = ahead.get(month) else { break };
                run += income - rows.iter().map(|r| r.assigned).sum::<i64>();
                unassigned.insert(month.clone(), run);
                run -= over(rows);
            }
        }
        for month in &planned {
            if let Some(r) = ahead.remove(month.as_str()) { rows.insert((*month).clone(), r); }
        }
    }

    let out = months.iter().map(|month| {
        let categories = rows.remove(month).unwrap_or_default();
        let targets = categories.iter().map(|c| c.month_target).sum();
        let expected = if *month >= current {
            expected.iter().filter(|e| e.date.starts_with(month.as_str())).cloned().collect()
        } else { vec![] };
        let ending = if *month == current { ending.clone() } else { None };
        let income = if *month <= current { history.get(month).map(|s| s.income) } else { crate::ahead::expected_income_in(b, month) };
        let expected_income = (*month >= current).then(|| crate::ahead::expected_income_in(b, month)).flatten();
        let unassigned = if *month == current { history.get(month).map(|s| s.ready_to_assign) } else { unassigned.get(month).copied() };
        let adds_up = if *month > current {
            b.categories.iter().filter(|c| visible.contains(c.id.as_str()) && accumulates(&crate::target_changes::for_month(c, month))).map(|c| c.id.clone()).collect()
        } else { vec![] };
        PlanMonth { month: month.clone(), planned: *month > current, categories, expected, targets, ending, income, expected_income, unassigned, adds_up }
    }).collect();
    let expected_income = b.extra.get("expectedIncome").and_then(Value::as_i64).filter(|n| *n >= 0);
    Ok(Plan { current_month: current, months: out, expected_income, shortfalls, usual, target_versions: target_versions(b) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::sample;

    fn category(id: &str, group: &str, target: i64, goal: Option<Value>) -> Category {
        let extra = goal.map(|g| json!({ "goal": g }).as_object().unwrap().clone()).unwrap_or_default();
        Category { extra, id: id.into(), name: id.into(), group: group.into(), target }
    }
    #[test]
    fn a_zero_frequency_uses_the_same_monthly_default_as_targets() {
        for (frequency, monthly) in [(0, true), (1, true), (2, false)] {
            let goal = json!({"goal_type":"NEED", "goal_cadence":1, "goal_cadence_frequency":frequency});
            let food = category("food", "Living", 1000, Some(goal));
            assert_eq!(accumulates(&food), monthly);
        }
    }

    /// The sample with an insurance category saving 150 a month, and its 600 bill due on 15 March.
    fn insured() -> Budget {
        let mut b = sample();
        b.extra.remove("loans");
        b.extra.insert("calculationAsOfMonth".into(), json!("2026-12"));
        b.categories.push(category("insurance", "Bills", 15_000, Some(json!({"goal_type":"MF"}))));
        b.extra.insert("schedules".into(), json!([{"id": "ins", "nextDate": "2027-03-15", "anchorDate": "2027-03-15",
            "frequency": "never", "paused": false, "transaction": {"id": "ins-t", "date": "2027-03-15", "accountId": "cash",
            "payee": "Insurer", "memo": "", "amount": -60000, "status": "uncleared", "splits": [{"categoryId": "insurance", "amount": -60000}]}}]));
        b
    }
    fn row<'a>(p: &'a Plan, month: &str, id: &str) -> &'a CategorySummary {
        p.months.iter().find(|m| m.month == month).unwrap().categories.iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn later_months_are_funded_as_their_targets_ask_and_a_bill_ahead_says_what_covers_it() {
        let p = plan(&insured(), "2026-12-19", "2026-12", "2027-04").unwrap();
        assert_eq!(p.current_month, "2026-12");
        assert_eq!(p.months.iter().map(|m| (m.month.as_str(), m.planned)).collect::<Vec<_>>(),
            [("2026-12", false), ("2027-01", true), ("2027-02", true), ("2027-03", true), ("2027-04", true)]);
        let figures = |month| { let r = row(&p, month, "insurance"); (r.assigned, r.activity, r.available) };
        assert_eq!(figures("2027-01"), (15_000, 0, 15_000));
        assert_eq!(figures("2027-02"), (15_000, 0, 30_000));
        // The bill takes 600 from the 450 put aside: 150 short, and April starts again from nothing.
        assert_eq!(figures("2027-03"), (15_000, -60_000, -15_000));
        assert_eq!(figures("2027-04"), (15_000, 0, 15_000));
        let march = p.months.iter().find(|m| m.month == "2027-03").unwrap();
        assert_eq!(march.expected.iter().filter(|e| e.category_id == "insurance").cloned().collect::<Vec<_>>(), [Expected { category_id: "insurance".into(), date: "2027-03-15".into(), amount: 60_000, kind: ExpectedKind::Scheduled, payee: "Insurer".into(), usual: false }]);
        // The sample's food target is everyday spending, by the month's end.
        assert!(march.expected.iter().any(|e| e.category_id == "food" && e.kind == ExpectedKind::Everyday && e.date == "2027-03-31"));
        assert_eq!(p.shortfalls, [Shortfall { category_id: "insurance".into(), month: "2027-03".into(), amount: 15_000, from: "2027-01".into(), per_month: 5_000 }]);

        // 200 a month from January, as a change from a later month, covers it.
        let raised = crate::workflows::apply(insured(), &json!({"type": "setTargetChange", "categoryId": "insurance",
            "from": "2027-01", "target": 20_000, "goal": {"goal_type": "MF"}})).unwrap();
        let p = plan(&raised, "2026-12-19", "2026-12", "2027-04").unwrap();
        assert_eq!(row(&p, "2027-03", "insurance").available, 0);
        assert!(p.shortfalls.is_empty());
        // The plan is the budget's own: nothing in it changed.
        assert!(raised.assignments.iter().all(|a| a.month.as_str() <= "2026-12"));
    }

    #[test]
    fn months_through_the_current_one_are_the_budget_pages() {
        let mut b = insured();
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "insurance".into(), amount: 5_000 });
        let p = plan(&b, "2026-12-19", "2026-10", "2027-01").unwrap();
        let context = CalculationContext::new("2026-12", "2026-12-19").unwrap();
        for month in ["2026-10", "2026-11", "2026-12"] {
            let page = crate::engine::calculate_in(&b, month, &context).unwrap();
            let shown = &p.months.iter().find(|m| m.month == month).unwrap().categories;
            assert!(!p.months.iter().find(|m| m.month == month).unwrap().planned);
            assert_eq!(shown.len(), page.categories.len(), "{month}");
            for (a, b) in shown.iter().zip(&page.categories) {
                assert_eq!((&a.id, a.assigned, a.activity, a.available), (&b.id, b.assigned, b.activity, b.available), "{month}");
            }
        }
        // January carries December's 50 on.
        assert_eq!(row(&p, "2027-01", "insurance").available, 20_000);
    }

    #[test]
    fn planned_months_fund_every_target_and_spend_what_is_expected() {
        let mut b = insured();
        b.categories.push(category("rent", "Bills", 150_000, Some(json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_day":25}))));
        b.categories.push(category("groceries", "Needs", 40_000, None));
        let mut hidden = category("old", "Needs", 9_000, None);
        hidden.extra.insert("hidden".into(), json!(true));
        b.categories.push(hidden);
        let p = plan(&b, "2026-12-19", "2026-12", "2027-03").unwrap();
        for m in p.months.iter().filter(|m| m.planned) {
            assert!(m.categories.iter().all(|c| c.id != "old"), "a hidden category is left out");
            for c in &m.categories {
                assert!(c.target_funding_funded >= c.target_funding_required, "{} {}", m.month, c.id);
                let expected: i64 = m.expected.iter().filter(|e| e.category_id == c.id).map(|e| e.amount).sum();
                assert_eq!(c.activity, -expected, "{} {}", m.month, c.id);
            }
            // Rent's bill on the 25th, and groceries spent as the Forecast counts them, by the month's end.
            assert!(m.expected.iter().any(|e| e.category_id == "rent" && e.kind == ExpectedKind::Bill && e.date.ends_with("-25")), "{}", m.month);
            assert!(m.expected.iter().any(|e| e.category_id == "groceries" && e.kind == ExpectedKind::Everyday), "{}", m.month);
            assert_eq!(m.targets, m.categories.iter().map(|c| c.month_target).sum::<i64>());
        }
        // December's figures are what happened; what's expected is after today, with the rest of
        // its everyday spending by its end.
        let december = p.months.iter().find(|m| m.month == "2026-12").unwrap();
        assert!(december.expected.iter().all(|e| e.date.as_str() > "2026-12-19"));
        assert!(december.expected.iter().any(|e| e.category_id == "groceries" && e.kind == ExpectedKind::Everyday && e.date == "2026-12-31"));
    }

    #[test]
    fn a_period_is_months_in_order_and_up_to_three_years() {
        let b = insured();
        assert_eq!(plan(&b, "2026-12-19", "2027-02", "2027-01").unwrap_err(), t!("Choose a valid month."));
        assert_eq!(plan(&b, "2026-12-19", "2027-13", "2027-01").unwrap_err(), t!("Choose a valid month."));
        assert_eq!(plan(&b, "2026-12-32", "2027-01", "2027-02").unwrap_err(), t!("Choose valid dates."));
        let p = plan(&b, "2026-12-19", "2025-01", "2030-12").unwrap();
        assert_eq!(p.months.len(), MAX_MONTHS);
        assert_eq!(p.months.last().unwrap().month, "2027-12");
        // Before the budget's first month there's nothing to show.
        assert!(p.months[0].categories.is_empty());
        // A period wholly past has nothing planned or expected.
        let past = plan(&b, "2026-12-19", "2026-09", "2026-11").unwrap();
        assert!(past.months.iter().all(|m| !m.planned && m.expected.is_empty()) && past.shortfalls.is_empty());
    }

    #[test]
    fn the_rest_of_this_months_everyday_spending_is_expected_by_its_end() {
        let b = crate::guide::practice::sample_budget("2026-12", Some("2026-12-19"), None, Some("USD".into())).unwrap();
        let groceries = b.categories.iter().find(|c| c.name == "Groceries").unwrap();
        let p = plan(&b, "2026-12-19", "2026-12", "2027-02").unwrap();
        let december = row(&p, "2026-12", &groceries.id);
        assert!(december.activity < 0 && -december.activity < groceries.target, "the sample has spent some of December's groceries");
        // What's left of its target after what's been spent so far, by the 31st.
        let rest: Vec<_> = p.months[0].expected.iter().filter(|e| e.category_id == groceries.id && e.kind == ExpectedKind::Everyday).collect();
        assert_eq!(rest.len(), 1);
        assert_eq!((rest[0].date.as_str(), rest[0].amount), ("2026-12-31", groceries.target + december.activity));
        // So January starts from what December will leave, not with its unspent grocery money.
        for month in ["2027-01", "2027-02"] {
            let r = row(&p, month, &groceries.id);
            assert_eq!(r.available, december.available - rest[0].amount + (r.assigned + r.activity) * if month == "2027-01" { 1 } else { 2 }, "{month}");
        }
        // What December is expected to end with: what's left once the rest has gone out, which January carries over.
        let ending = p.months[0].ending.as_ref().unwrap()[&groceries.id];
        assert_eq!(ending, december.available - rest[0].amount);
        assert_eq!(row(&p, "2027-01", &groceries.id).carried, ending.max(0));
        assert!(p.months[1].ending.is_none());
        // On a month's last day there's no rest of it to expect.
        let last = plan(&b, "2026-12-31", "2026-12", "2027-01").unwrap();
        assert!(last.months[0].expected.iter().all(|e| e.kind != ExpectedKind::Everyday));
    }

    /// The sample with groceries, everyday spending of 400 a month, changed from March as `change` says.
    fn groceries(change: Option<Value>) -> Budget {
        let mut b = insured();
        b.categories.push(category("groceries", "Needs", 40_000, None));
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "groceries".into(), amount: 40_000 });
        if let Some(change) = change {
            let mut action = json!({"type": "setTargetChange", "categoryId": "groceries", "from": "2027-03", "goal": null});
            for (k, v) in change.as_object().unwrap() { action[k] = v.clone(); }
            b = crate::workflows::apply(b, &action).unwrap();
        }
        b
    }
    fn everyday(p: &Plan, month: &str, id: &str) -> i64 {
        p.months.iter().find(|m| m.month == month).unwrap().expected.iter()
            .filter(|e| e.category_id == id && e.kind == ExpectedKind::Everyday).map(|e| e.amount).sum()
    }

    #[test]
    fn each_later_month_spends_its_own_target_never_more_than_todays() {
        // Lowered from March: it spends the lower target, and runs short nowhere.
        let p = plan(&groceries(Some(json!({"target": 30_000}))), "2026-12-19", "2026-12", "2027-05").unwrap();
        assert_eq!((everyday(&p, "2027-02", "groceries"), everyday(&p, "2027-03", "groceries")), (40_000, 30_000));
        assert!(p.shortfalls.iter().all(|s| s.category_id != "groceries"), "{:?}", p.shortfalls);
        assert!(["2027-03", "2027-04", "2027-05"].iter().all(|m| row(&p, m, "groceries").available >= 0));
        // Raised from March: it still spends today's, so the rest is put aside, as a raise to cover a bill is.
        let p = plan(&groceries(Some(json!({"target": 50_000}))), "2026-12-19", "2026-12", "2027-05").unwrap();
        assert_eq!(everyday(&p, "2027-03", "groceries"), 40_000);
        assert_eq!(row(&p, "2027-04", "groceries").available - row(&p, "2027-03", "groceries").available, 10_000);
        // Made a bill due on the 25th from March: the bill, not everyday spending as well.
        let bill = json!({"target": 40_000, "goal": {"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_day": 25}});
        let p = plan(&groceries(Some(bill)), "2026-12-19", "2026-12", "2027-05").unwrap();
        assert_eq!(everyday(&p, "2027-03", "groceries"), 0);
        let march = p.months.iter().find(|m| m.month == "2027-03").unwrap();
        assert!(march.expected.iter().any(|e| e.category_id == "groceries" && e.kind == ExpectedKind::Bill));
        assert!(p.shortfalls.iter().all(|s| s.category_id != "groceries"), "{:?}", p.shortfalls);
        // Skipped in March (a change to nothing): nothing spent then, and back after.
        let p = plan(&groceries(Some(json!({"target": 0}))), "2026-12-19", "2026-12", "2027-05").unwrap();
        assert_eq!(everyday(&p, "2027-03", "groceries"), 0);
    }

    #[test]
    fn a_weekly_target_spends_its_weeks_in_each_month() {
        let mut b = insured();
        let weekly = json!({"goal_type": "NEED", "goal_cadence": 2, "goal_cadence_frequency": 1, "goal_day": 6, "goal_creation_month": "2026-11-01"});
        b.categories.push(category("coffee", "Needs", 1_000, Some(weekly)));
        let p = plan(&b, "2026-12-19", "2026-12", "2027-05").unwrap();
        // Saturdays: four in February 2027, five in January.
        assert_eq!((everyday(&p, "2027-01", "coffee"), everyday(&p, "2027-02", "coffee")), (5_000, 4_000));
        assert!(p.shortfalls.iter().all(|s| s.category_id != "coffee"), "{:?}", p.shortfalls);
    }

    #[test]
    fn a_shortfall_and_what_covers_it_dont_depend_on_the_period_shown() {
        let all = plan(&insured(), "2026-12-19", "2026-12", "2027-04").unwrap();
        let later = plan(&insured(), "2026-12-19", "2027-03", "2027-04").unwrap();
        assert_eq!(later.shortfalls, all.shortfalls);
        assert_eq!(later.shortfalls[0].from, "2027-01");
        assert_eq!(row(&later, "2027-03", "insurance").available, row(&all, "2027-03", "insurance").available);
    }

    #[test]
    fn recent_months_say_what_a_category_usually_spends_and_the_plan_can_count_it() {
        // Food's target is 200 a month; it spent 250 in October and 240 in November.
        let mut b = insured();
        for (n, (date, amount)) in [("2026-10-10", 25_000), ("2026-11-10", 24_000)].into_iter().enumerate() {
            let mut t = crate::test_support::purchase();
            (t.id, t.date, t.account_id, t.amount, t.splits[0].amount) = (format!("food-{n}"), date.into(), "cash".into(), -amount, -amount);
            b.transactions.push(t);
        }
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "food".into(), amount: 20_000 });
        let p = plan(&b, "2026-12-19", "2026-12", "2027-03").unwrap();
        let food = p.usual.iter().find(|u| u.category_id == "food").unwrap();
        assert_eq!(food.months.iter().map(|m| (m.month.as_str(), m.target, m.spent)).collect::<Vec<_>>(),
            [("2026-10", 20_000, 25_000), ("2026-11", 20_000, 24_000)]);
        assert_eq!((food.amount, food.over_running), (24_500, 2));
        // As targets ask, food spends its 200 and runs short nowhere.
        assert_eq!(everyday(&p, "2027-01", "food"), 20_000);
        assert!(p.shortfalls.iter().all(|s| s.category_id != "food"));
        // As recent months went, it spends 245, runs 45 short, and a raise of 45 covers it.
        let p = plan_with(&b, "2026-12-19", "2026-12", "2027-03", Spending::Usual).unwrap();
        let january = p.months.iter().find(|m| m.month == "2027-01").unwrap();
        assert!(january.expected.iter().any(|e| e.category_id == "food" && e.kind == ExpectedKind::Everyday && e.amount == 24_500 && e.usual));
        let short = p.shortfalls.iter().find(|s| s.category_id == "food").unwrap();
        assert_eq!((short.month.as_str(), short.amount, short.per_month), ("2027-01", 4_500, 4_500));
        // A category nothing's been spent from has nothing to go by.
        let mut idle = b.clone();
        idle.categories.push(category("fun", "Wants", 5_000, None));
        let p = plan(&idle, "2026-12-19", "2026-12", "2027-01").unwrap();
        assert!(p.usual.iter().all(|u| u.category_id != "fun"));
        // Nor does a category with no full month yet.
        let p = plan(&insured(), "2026-10-19", "2026-10", "2027-01").unwrap();
        assert!(p.usual.is_empty());
    }

    #[test]
    fn income_can_change_by_month_and_what_isnt_assigned_runs_on() {
        let act = |b: Budget, a: Value| crate::workflows::apply(b, &a).unwrap();
        let mut b = act(insured(), json!({"type": "setExpectedIncome", "amount": 300_000}));
        // No pay in March; back from April.
        b = act(b, json!({"type": "setExpectedIncome", "from": "2027-03", "amount": 0}));
        b = act(b, json!({"type": "setExpectedIncome", "from": "2027-04", "amount": 300_000}));
        assert_eq!(crate::ahead::expected_income_in(&b, "2027-02"), Some(300_000));
        assert_eq!(crate::ahead::expected_income_in(&b, "2027-03"), Some(0));
        assert_eq!(crate::ahead::expected_income_in(&b, "2027-04"), Some(300_000));
        // A change can't start this month, and null takes one away.
        assert!(crate::workflows::apply(b.clone(), &json!({"type": "setExpectedIncome", "from": "2026-12", "amount": 1})).is_err());
        let without = act(b.clone(), json!({"type": "setExpectedIncome", "from": "2027-04", "amount": null}));
        assert_eq!(crate::ahead::expected_income_in(&without, "2027-04"), Some(0));

        let p = plan(&b, "2026-12-19", "2026-12", "2027-04").unwrap();
        let month = |m: &str| p.months.iter().find(|x| x.month == m).unwrap();
        assert_eq!((month("2027-02").income, month("2027-03").income, month("2027-03").expected_income), (Some(300_000), Some(0), Some(0)));
        let assigned = |m: &str| month(m).categories.iter().map(|r| r.assigned).sum::<i64>();
        let left = |m: &str| month(m).unassigned.unwrap();
        assert_eq!(left("2027-02") - left("2027-01"), 300_000 - assigned("2027-02"));
        // March brings nothing in; its insurance bill runs 150 short, which April's income makes up first.
        assert_eq!(left("2027-03") - left("2027-02"), -assigned("2027-03"));
        assert_eq!(left("2027-04") - left("2027-03"), 300_000 - assigned("2027-04") - 15_000);
        // The current month: Ready to Assign today.
        assert!(month("2026-12").unassigned.is_some());
        // Without expected income there's nothing to run on.
        let p = plan(&insured(), "2026-12-19", "2026-12", "2027-02").unwrap();
        assert!(p.months.iter().filter(|m| m.planned).all(|m| m.unassigned.is_none() && m.income.is_none()));
    }

    #[test]
    fn saving_up_spends_what_it_saved_for_in_the_month_its_needed() {
        let act = |b: Budget, a: Value| crate::workflows::apply(b, &a).unwrap();
        // 100 more a month for food from January through March, for something costing 300 in March.
        let saving = act(insured(), json!({"type": "setTargetChange", "categoryId": "food", "from": "2027-01", "target": 30_000, "goal": null,
            "purchase": {"amount": 30_000, "month": "2027-03"}}));
        let saving = act(saving, json!({"type": "setTargetChange", "categoryId": "food", "from": "2027-04", "target": 20_000, "goal": null}));
        let before = plan(&insured(), "2026-12-19", "2026-12", "2027-05").unwrap();
        let p = plan(&saving, "2026-12-19", "2026-12", "2027-05").unwrap();
        let march = p.months.iter().find(|m| m.month == "2027-03").unwrap();
        assert!(march.expected.iter().any(|e| e.category_id == "food" && e.kind == ExpectedKind::Purchase && e.amount == 30_000 && e.date == "2027-03-31"));
        // Put aside, then spent: from April it's as if nothing had been saved.
        assert_eq!(row(&p, "2027-02", "food").available - row(&before, "2027-02", "food").available, 20_000);
        assert_eq!(row(&p, "2027-04", "food").available, row(&before, "2027-04", "food").available);
        // Taking the change away takes its purchase too.
        let gone = act(saving, json!({"type": "removeTargetChange", "categoryId": "food", "from": "2027-01"}));
        let p = plan(&gone, "2026-12-19", "2026-12", "2027-05").unwrap();
        assert!(p.months.iter().flat_map(|m| &m.expected).all(|e| e.kind != ExpectedKind::Purchase));
    }

    #[test]
    fn each_later_month_says_which_targets_add_up() {
        let bill = json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_day": 25});
        let mut b = insured();
        b.categories.push(category("rent", "Bills", 150_000, Some(bill)));
        let p = plan(&b, "2026-12-19", "2026-12", "2027-02").unwrap();
        let january = p.months.iter().find(|m| m.month == "2027-01").unwrap();
        // A plain target and a savings builder add up; a bill due on a day doesn't.
        assert!(january.adds_up.contains(&"food".to_string()) && january.adds_up.contains(&"insurance".to_string()));
        assert!(!january.adds_up.contains(&"rent".to_string()));
        assert!(p.months[0].adds_up.is_empty());
    }

    #[test]
    fn each_target_version_says_whether_it_adds_up() {
        let act = |b: Budget, a: Value| crate::workflows::apply(b, &a).unwrap();
        let bill = json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1, "goal_day": 25});
        let monthly = json!({"goal_type": "NEED", "goal_cadence": 1, "goal_cadence_frequency": 1});
        let mut b = insured();
        b.categories.push(category("rent", "Bills", 150_000, Some(bill.clone())));
        b.categories.push(category("phone", "Bills", 5_000, Some(monthly.clone())));
        b.categories.push(category("balance", "Saving", 100_000, Some(json!({"goal_type": "TB"}))));
        // The sample's card payment category, with an amount of its own.
        b.categories.iter_mut().find(|c| c.id == "payment").unwrap().target = 10_000;
        // From February the phone's need falls due on a day, and food's plain amount becomes a bill.
        for (id, goal) in [("phone", bill.clone()), ("food", bill)] {
            b = act(b, json!({"type": "setTargetChange", "categoryId": id, "from": "2027-02", "target": 6_000, "goal": goal}));
        }
        let p = plan(&b, "2026-12-19", "2026-12", "2027-03").unwrap();
        let versions = |id: &str| p.target_versions[id].iter().map(|v| (v.from.as_deref(), v.adds_up)).collect::<Vec<_>>();
        assert_eq!(versions("food"), [(None, true), (Some("2027-02"), false)]);
        assert_eq!(versions("phone"), [(None, true), (Some("2027-02"), false)]);
        assert_eq!(versions("insurance"), [(None, true)]);
        // A need due on a day, a balance target and a card's payment never do.
        assert_eq!((versions("rent"), versions("balance"), versions("payment")), (vec![(None, false)], vec![(None, false)], vec![(None, false)]));
        assert_eq!(p.target_versions.len(), b.categories.len());
        // The version in force agrees with each later month's list.
        for m in p.months.iter().filter(|m| m.planned) {
            for c in &b.categories {
                let Some(v) = p.target_versions[&c.id].iter().rev().find(|v| v.from.as_deref().is_none_or(|f| f <= m.month.as_str())) else { continue };
                if !c.hidden() {
                    assert_eq!(v.adds_up, m.adds_up.contains(&c.id), "{} in {}", c.id, m.month);
                }
            }
        }
        let wire = serde_json::to_value(&p).unwrap();
        assert_eq!(wire["targetVersions"]["phone"], json!([{"from": null, "target": 5_000, "addsUp": true}, {"from": "2027-02", "target": 6_000, "addsUp": false}]));
    }

    #[test]
    fn a_purchase_already_entered_for_a_later_date_is_listed_and_counted_once() {
        let mut b = insured();
        let mut t = crate::test_support::purchase();
        (t.id, t.date, t.account_id, t.payee, t.amount, t.splits[0].amount) = ("later".into(), "2027-01-10".into(), "cash".into(), "Market".into(), -5_000, -5_000);
        b.transactions.push(t);
        let p = plan(&b, "2026-12-19", "2026-12", "2027-02").unwrap();
        let january = p.months.iter().find(|m| m.month == "2027-01").unwrap();
        let food: Vec<_> = january.expected.iter().filter(|e| e.category_id == "food").collect();
        assert!(food.iter().any(|e| e.kind == ExpectedKind::Entered && e.amount == 5_000 && e.payee == "Market" && e.date == "2027-01-10"));
        // Its everyday spending is what's left of the target, and the month spends the target once.
        assert!(food.iter().any(|e| e.kind == ExpectedKind::Everyday && e.amount == 15_000));
        assert_eq!(row(&p, "2027-01", "food").activity, -20_000);
    }

    /// A new budget, nothing recorded and no target yet, or one whose first entry is dated ahead:
    /// every later month has its categories, and the current one its ending.
    #[test]
    fn a_budget_with_nothing_in_it_yet_has_every_month_ahead() {
        let mut b = insured();
        b.transactions.clear();
        b.assignments.clear();
        b.extra.remove("schedules");
        for c in &mut b.categories { c.target = 0; c.extra.remove("goal"); }
        let every = |b: &Budget| {
            let p = plan(b, "2026-12-19", "2026-10", "2027-12").unwrap();
            for m in &p.months {
                assert_eq!(m.categories.is_empty(), m.month.as_str() < "2026-12", "{}", m.month);
            }
            assert!(p.months.iter().find(|m| m.month == "2026-12").unwrap().ending.is_some());
            p
        };
        every(&b);
        // The first thing in it is still to come.
        let mut later = crate::test_support::purchase();
        later.date = "2027-05-10".into();
        b.transactions.push(later);
        let p = every(&b);
        assert_eq!(row(&p, "2027-04", "food").activity, 0);
        assert!(row(&p, "2027-05", "food").activity < 0);
    }

    #[test]
    fn the_apps_sample_plans_a_year_ahead() {
        let b = crate::guide::practice::sample_budget("2026-12", Some("2026-12-19"), None, Some("USD".into())).unwrap();
        let p = plan(&b, "2026-12-19", "2026-09", "2027-12").unwrap();
        assert_eq!(p.months.len(), 16);
        assert!(p.months.iter().filter(|m| m.planned).all(|m| !m.categories.is_empty()));
    }
}
