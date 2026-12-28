//! The figures each report shows beside its months, worked out once from the report's own totals
//! so every app shows the same: group totals, surplus and cash flow running totals, net worth's
//! opening and changes, payee and category headlines, the calendar's days, the last month against
//! the ones before, each account's range and cash age's extremes.
//!
//! Money is in cents; a rate is in thousandths of a percent (25000 is 25%), as loan rates are; an
//! average of cents is rounded half up. Spending is positive and refunds negative, as in the report.
use std::ops::Range;
use super::{Month, Report};
use crate::domain::Budget;
use crate::ledger;
use crate::spending::{positions, rank, Bucket};
use crate::subcategories::Index;
use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// The group key spending that still needs a category counts under (its category is
/// `ledger::UNCATEGORIZED_CATEGORY`); every other key is a group's name as the budget has it.
pub const NEEDS_CATEGORY_GROUP: &str = ledger::UNCATEGORIZED_CATEGORY;

/// `total ÷ n` rounded half up; 0 for no `n`.
pub(crate) fn round_div(total: i64, n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    (2 * i128::from(total) + i128::from(n)).div_euclid(2 * i128::from(n)) as i64
}

/// `part` as thousandths of a percent of `whole`, rounded half up; none when `whole` is 0.
pub(crate) fn rate(part: i64, whole: i64) -> Option<i64> {
    let (part, whole) = if whole < 0 { (-i128::from(part), -i128::from(whole)) } else { (i128::from(part), i128::from(whole)) };
    (whole != 0).then(|| (2 * part * 100_000 + whole).div_euclid(2 * whole) as i64)
}

/// A month's figures beyond its totals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthFigures {
    /// Spending by category group (`NEEDS_CATEGORY_GROUP` for spending without a category);
    /// categories without a group are left out, as the reports leave them.
    pub groups: BTreeMap<String, i64>,
    /// `inflow − outflow`, and its running total from the range's first month.
    pub net_flow: i64,
    pub running_net_flow: i64,
    /// The running total of `netIncome` (the surplus) from the range's first month.
    pub running_net_income: i64,
    /// `netIncome` as a share of `income`; none without income.
    pub surplus_rate: Option<i64>,
    /// Net worth's change from the month before (from the opening net worth for the first
    /// month), and the part of it markets didn't make (`netWorthChange − market`).
    pub net_worth_change: i64,
    pub other_change: i64,
}

/// A day of the calendar and what was spent on it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub date: String,
    pub amount: i64,
}

/// The calendar's figures over the range's days through today.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    /// The range's days through `today` (all of them when the read has no `today`).
    pub days: usize,
    /// Spending a day over them; none without days.
    pub average: Option<i64>,
    /// Days with no spending (a day of refunds only included).
    pub no_spend_days: usize,
    /// The day the most was spent, the earliest on a tie; none when no day had spending.
    pub biggest_day: Option<Day>,
    /// The average spent on each weekday over the days it has in the range, Sunday first
    /// (index 0) through Saturday: a week starting on another day reads them from there.
    pub weekdays: [i64; 7],
    /// The days the most was spent, at most `BIGGEST_DAYS`, most first and the earlier on a tie:
    /// over the same days as `biggestDay`, which is always the first.
    pub biggest_days: Vec<Day>,
    /// The first and last day the calendar draws: the range's days through today, the earliest
    /// `DRAWN_DAYS` of them. None without days.
    pub from: Option<String>,
    pub to: Option<String>,
}

/// How many of the biggest days the calendar lists.
const BIGGEST_DAYS: usize = 10;
/// How many days the calendar draws at most: about ten years.
const DRAWN_DAYS: usize = 3_700;

/// One row of the last month against the months before it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// The month's spending less the average before it (positive: more was spent).
    pub change: i64,
    pub average: i64,
}

/// The last month against the average of the months before it, by group and by category.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// The month compared: the range's last, or the one before it when the last is `today`'s
    /// month, still going, and the range has more than two.
    pub month: String,
    /// How many months the average is over.
    pub months: usize,
    /// Only the rows that changed.
    pub groups: BTreeMap<String, Change>,
    pub categories: BTreeMap<String, Change>,
}

/// Which way spending went: the later half against the earlier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Up,
    Down,
    #[default]
    Same,
}

/// The later half of the months' spending against the earlier half, as monthly averages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trend {
    /// Months in each half (the middle one of an odd count is in neither).
    pub months: usize,
    pub recent: i64,
    pub earlier: i64,
    /// `recent` against `earlier` as a rate (positive: spending grew); none when `earlier` is 0.
    pub change: Option<i64>,
    /// The later half's spending against the earlier half's, compared exactly (the trend tile's
    /// tone: up is the bad way). Not the sign of `change`, which flips when the earlier half is
    /// below zero.
    pub direction: Direction,
}

/// How many parts of a chart have a colour of their own; the rest share Other's.
pub const SLOTS: usize = 7;

/// One part of a chart that folds the rest into Other.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub key: String,
    /// Its colour, 0 to `SLOTS − 1`; none when it is folded into Other.
    pub slot: Option<usize>,
    /// Over the range.
    pub amount: i64,
    /// Month by month, in the report's months' order.
    pub months: Vec<i64>,
    /// A month over the range, as `averages` has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub average: Option<i64>,
}

/// What the folded parts add up to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Other {
    /// The parts folded into it, in `parts`' order.
    pub keys: Vec<String>,
    pub amount: i64,
    pub months: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub average: Option<i64>,
}

/// A chart's parts with their colours, and Other.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fold {
    pub parts: Vec<Part>,
    /// None when nothing is folded.
    pub other: Option<Other>,
}

/// The charts that fold: spending by group (the ring, Over time, every colour by group) and
/// income by source.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folds {
    /// Every spending group in the budget's order (`spending_groups`), the first `SLOTS` with a
    /// colour each. Other's amount is its parts' amounts above zero (the ring's slice), its months
    /// their months signed (Over time's column), its average their averages added up.
    pub groups: Fold,
    /// The sources with income above zero, largest first, the first `SLOTS` with a colour each.
    /// A month's value below zero counts as 0; Other's months are every value above zero of a
    /// source not among the first `SLOTS`.
    pub income_sources: Fold,
}

/// A category's spending by subcategory over the range: what the Spending report shows once a
/// category with subcategories is opened, as it shows a group's categories.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subcategories {
    /// A row per child with activity in the range, archived ones included, most spent first, then
    /// No subcategory. They add up to the category's spending.
    pub rows: Vec<SubcategoryRow>,
    /// The category's spending a day over `calendar.days`; none without days.
    pub average_per_day: Option<i64>,
    /// The children past the first `SLOTS`, as `Folds::groups` folds groups (`keys` are their
    /// ids). No subcategory is never among them. None when nothing is folded.
    pub other: Option<Other>,
}

/// A subcategory (or No subcategory) over the range.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubcategoryRow {
    #[serde(flatten)]
    pub bucket: Bucket,
    /// Its colour, 0 to `SLOTS − 1`, by its place among the category's subcategories (active ones
    /// before archived), so it keeps it from one period to the next. None when it is folded into
    /// Other, and for No subcategory, which has a colour of its own.
    pub slot: Option<usize>,
    /// Over the range, month by month in the report's months' order, and a month over them.
    pub amount: i64,
    pub months: Vec<i64>,
    pub average: i64,
    /// The month `Figures::changes` compares against the average before it; none without a
    /// comparison, or when nothing changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
}

/// An account over the range.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRange {
    pub account_id: String,
    /// Its balance just before the range, at its end, the change between them, and its lowest and
    /// highest month-end balances in it.
    pub start: i64,
    pub end: i64,
    pub change: i64,
    pub low: i64,
    pub high: i64,
    /// Closed, with nothing in it all through the range: the Balances report leaves it out.
    pub idle: bool,
}

/// Cash age over the range's months that have one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CashAge {
    /// The last known age less the first; none with fewer than two months known.
    pub change: Option<i64>,
    pub highest: Option<i64>,
    pub lowest: Option<i64>,
}

/// How income compares with spending over the months with either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IncomeLead {
    /// No month had income or spending.
    #[default]
    Nothing,
    /// Within 2% of the larger of the two.
    About,
    SpendingMore,
    SpendingLess,
}

/// Averages a month over the range's months (and a day, over the calendar's days), rounded half
/// up, as the tables' Average rows show them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Averages {
    /// By the keys of `Figures::groups` (`NEEDS_CATEGORY_GROUP` included), of `Report::categories`
    /// and of `Report::incomeSources`.
    pub groups: BTreeMap<String, i64>,
    pub categories: BTreeMap<String, i64>,
    pub income_sources: BTreeMap<String, i64>,
    /// Each group's spending a day over `calendar.days`; empty without days.
    pub groups_per_day: BTreeMap<String, i64>,
}

/// The report's figures beyond its totals.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figures {
    /// Spending by category group over the range, as each month's `groups`.
    pub groups: BTreeMap<String, i64>,
    /// `income − spending` (the surplus), and it as a share of income (none without income).
    pub net_income: i64,
    pub surplus_rate: Option<i64>,
    /// Months with a surplus, and the one with the largest (the first on a tie; none when no
    /// month had one).
    pub surplus_months: usize,
    pub best_month: Option<String>,
    /// Money into and out of the budget accounts over the range, the net flow, and the months
    /// it was positive.
    pub inflow: i64,
    pub outflow: i64,
    pub net_flow: i64,
    pub flow_months: usize,
    /// Net worth just before the range from `openingAccounts`, as a month's: margin owed is a debt
    /// and what it bought an asset.
    pub opening_net_worth: i64,
    /// The last month's net worth less the opening, what markets made of it over the range, and
    /// the rest of it.
    pub net_worth_change: i64,
    pub market: i64,
    pub other_change: i64,
    /// `netWorthChange` as a share of the opening net worth, when that was above zero.
    pub net_worth_change_rate: Option<i64>,
    /// What markets made as a share of `netWorthChange`, both as positive amounts, when the two
    /// went the same way (neither is 0).
    pub market_share: Option<i64>,
    /// Every account of the report, in the budget's order, from just before the range to its end.
    pub accounts_range: Vec<AccountRange>,
    /// The account that isn't idle with the largest change either way (the first on a tie).
    pub biggest_mover: Option<String>,
    /// Income received and income taken out (sources below zero, as a positive amount), the
    /// largest source, and the months with income.
    pub income_received: i64,
    pub income_taken_out: i64,
    pub biggest_source: Option<String>,
    pub income_months: usize,
    /// How many months the monthly averages are over: the range's, from the budget's first
    /// transaction through this month (`in_use`).
    pub average_months: usize,
    /// Spending a month over those months.
    pub spending_per_month: i64,
    /// Income, the surplus (`netIncome`), the net flow, money in and money out a month, over the
    /// same months.
    pub income_per_month: i64,
    pub surplus_per_month: i64,
    pub net_flow_per_month: i64,
    pub inflow_per_month: i64,
    pub outflow_per_month: i64,
    /// Groups, categories and income sources a month, and groups a day.
    pub averages: Averages,
    /// The month with the most spending (the earliest on a tie), and the one with the least (the
    /// later on a tie) among those already over: before `today`'s month, every month without
    /// `today`, or all of them when none is over yet. None without months.
    pub highest_month: Option<String>,
    pub lowest_month: Option<String>,
    /// Spending a day over the calendar's days; none without days.
    pub spending_per_day: Option<i64>,
    /// Categories and groups with spending above zero (categories in a group only), and the
    /// largest of each (the first by id or name on a tie).
    pub categories_with_spending: usize,
    pub biggest_category: Option<String>,
    pub groups_with_spending: usize,
    pub biggest_group: Option<String>,
    /// What the payees with spending above zero add up to, and the refunds at the others (as
    /// a positive amount).
    pub payee_spending: i64,
    pub payee_refunds: i64,
    /// What the five payees with the most spending add up to.
    pub top_five_payees: i64,
    /// All payees' spending over `transactionCount`; none without transactions.
    pub average_per_transaction: Option<i64>,
    /// The later half of the months against the earlier; none with fewer than two months.
    pub trend: Option<Trend>,
    pub calendar: Calendar,
    /// The last month against the ones before it; none with fewer than two months to compare.
    pub changes: Option<Changes>,
    pub cash_age: CashAge,
    pub income_lead: IncomeLead,
    /// The charts' parts with their colours, and what folds into Other.
    pub folds: Folds,
    /// Spending by subcategory of each category that has any, archived ones included, and spent
    /// in the range.
    pub subcategories: BTreeMap<String, Subcategories>,
}

/// The days from `first`'s first day through the earlier of `last`'s last day and `today`.
fn days_in(first: &str, last: &str, today: Option<&str>) -> Vec<NaiveDate> {
    let start = NaiveDate::parse_from_str(&format!("{first}-01"), "%Y-%m-%d");
    let end = NaiveDate::parse_from_str(&format!("{last}-01"), "%Y-%m-%d")
        .ok()
        .and_then(|d| d.checked_add_months(Months::new(1)))
        .and_then(|d| d.pred_opt());
    let (Ok(start), Some(mut end)) = (start, end) else { return vec![] };
    if let Some(today) = today.and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) {
        end = end.min(today);
    }
    start.iter_days().take_while(|d| *d <= end).take(40_000).collect()
}

/// Each category's group; spending that needs a category under its own key. Categories without
/// a group aren't in it.
fn group_of(b: &Budget) -> HashMap<&str, &str> {
    let mut groups: HashMap<&str, &str> =
        b.categories.iter().filter(|c| !c.group.trim().is_empty()).map(|c| (c.id.as_str(), c.group.as_str())).collect();
    groups.insert(ledger::UNCATEGORIZED_CATEGORY, NEEDS_CATEGORY_GROUP);
    groups
}

fn by_group(categories: &BTreeMap<String, i64>, groups: &HashMap<&str, &str>) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    for (id, n) in categories {
        if let Some(g) = groups.get(id.as_str()) {
            *out.entry((*g).to_owned()).or_default() += n;
        }
    }
    out
}

/// The groups that can hold spending, in the budget's order: those with a category that isn't a
/// card's payment category, by `groupOrder` and then by their first category; the spending that
/// needs a category (`NEEDS_CATEGORY_GROUP`) last. Groups without a name aren't reported.
pub fn spending_groups(b: &Budget) -> Vec<String> {
    let order: Vec<&str> = b.extra.get("groupOrder").and_then(serde_json::Value::as_array).into_iter().flatten()
        .filter_map(serde_json::Value::as_str).collect();
    let mut groups: Vec<&str> = vec![];
    for c in b.categories.iter().filter(|c| c.payment_account().is_none() && !c.group.trim().is_empty()) {
        if !groups.contains(&c.group.as_str()) {
            groups.push(&c.group);
        }
    }
    // A stable sort keeps the categories' order among groups `groupOrder` doesn't list.
    groups.sort_by_key(|g| order.iter().position(|o| o == g).unwrap_or(usize::MAX));
    groups.into_iter().map(str::to_owned).chain([NEEDS_CATEGORY_GROUP.to_owned()]).collect()
}

/// `keys`' values folded: the first `SLOTS` keep a colour each.
fn fold(keys: Vec<String>, amount: impl Fn(&str) -> i64, months: impl Fn(&str) -> Vec<i64>, average: impl Fn(&str) -> Option<i64>) -> Fold {
    let parts: Vec<Part> = keys
        .into_iter()
        .enumerate()
        .map(|(i, key)| Part { slot: (i < SLOTS).then_some(i), amount: amount(&key), months: months(&key), average: average(&key), key })
        .collect();
    let folded: Vec<&Part> = parts.iter().filter(|p| p.slot.is_none()).collect();
    let other = (!folded.is_empty()).then(|| Other {
        keys: folded.iter().map(|p| p.key.clone()).collect(),
        amount: folded.iter().map(|p| p.amount).sum(),
        months: Vec::new(),
        average: None,
    });
    Fold { parts, other }
}

fn folds(b: &Budget, report: &Report, f: &Figures) -> Folds {
    let months = &report.months;
    let mut groups = fold(
        spending_groups(b),
        |g| f.groups.get(g).copied().unwrap_or(0),
        |g| months.iter().map(|m| m.figures.groups.get(g).copied().unwrap_or(0)).collect(),
        |g| Some(f.averages.groups.get(g).copied().unwrap_or(0)),
    );
    let parts = &groups.parts;
    groups.other = folded(&parts.iter().filter(|p| p.slot.is_none())
        .map(|p| (p.key.clone(), p.amount, &p.months[..], p.average.unwrap_or(0))).collect::<Vec<_>>());
    let mut sources: Vec<(&String, i64)> = report.income_sources.iter().filter(|(_, n)| **n > 0).map(|(k, n)| (k, *n)).collect();
    // Keys come in order, so a stable sort keeps the earlier of two that brought in the same.
    sources.sort_by(|a, b| b.1.cmp(&a.1));
    let top: Vec<&str> = sources.iter().take(SLOTS).map(|(k, _)| k.as_str()).collect();
    let mut income = fold(
        sources.iter().map(|(k, _)| (*k).clone()).collect(),
        |k| report.income_sources.get(k).copied().unwrap_or(0),
        |k| months.iter().map(|m| m.income_sources.get(k).copied().unwrap_or(0).max(0)).collect(),
        |_| None,
    );
    if let Some(other) = income.other.as_mut() {
        other.months = months
            .iter()
            .map(|m| m.income_sources.iter().filter(|(k, n)| !top.contains(&k.as_str()) && **n > 0).map(|(_, n)| n).sum())
            .collect();
    }
    Folds { groups, income_sources: income }
}

/// The part of a list's parts that share Other: a chart's slice is what they come to above zero,
/// a month's column what they come to that month.
fn folded(parts: &[(String, i64, &[i64], i64)]) -> Option<Other> {
    let (_, _, first, _) = parts.first()?;
    Some(Other {
        keys: parts.iter().map(|(key, ..)| key.clone()).collect(),
        amount: parts.iter().map(|(_, amount, ..)| (*amount).max(0)).sum(),
        months: (0..first.len()).map(|i| parts.iter().map(|(_, _, months, _)| months[i]).sum()).collect(),
        average: Some(parts.iter().map(|(.., average)| average).sum()),
    })
}

/// Each category's rows by subcategory, from the months' own (`Month::subcategories`). `used` is the
/// months averages are over (`in_use`), and `compared` how many of those from its start the
/// comparison is over, the last of them against the rest.
fn subcategories(index: &Index, months: &[Month], used: Range<usize>, days: usize, compared: Option<usize>) -> BTreeMap<String, Subcategories> {
    let parents: std::collections::BTreeSet<&String> = months.iter().flat_map(|m| m.subcategories.keys()).collect();
    parents.into_iter().map(|parent| {
        let each: Vec<Option<&BTreeMap<Option<String>, i64>>> = months.iter().map(|m| m.subcategories.get(parent)).collect();
        let keys: std::collections::BTreeSet<&Option<String>> = each.iter().flatten().flat_map(|by| by.keys()).collect();
        // Active ones take the colours first; archiving one never recolours those before it.
        let mut placed: Vec<_> = index.children(parent).collect();
        placed.sort_by_key(|d| d.archived);
        let slots: HashMap<&str, usize> = placed.iter().enumerate().map(|(i, d)| (d.id.as_str(), i)).collect();
        let mut rows: Vec<SubcategoryRow> = keys.into_iter().map(|key| {
            let values: Vec<i64> = each.iter().map(|by| by.and_then(|by| by.get(key)).copied().unwrap_or(0)).collect();
            let amount = values.iter().sum();
            SubcategoryRow {
                bucket: Bucket::of(index, key.as_deref().and_then(|id| index.get(id))),
                slot: key.as_deref().and_then(|id| slots.get(id).copied()).filter(|i| *i < SLOTS),
                amount,
                average: round_div(amount, used.len() as i64),
                change: compared.map(|n| &values[used.start..used.start + n]).and_then(|v| against(v[v.len() - 1], v[..v.len() - 1].iter().sum(), v.len() as i64 - 1)),
                months: values,
            }
        }).collect();
        let order = positions(index, parent);
        rows.sort_by_key(|r| rank(&order, r.bucket.subcategory_id.as_deref(), r.amount));
        let rest: Vec<_> = rows.iter().filter(|r| r.slot.is_none())
            .filter_map(|r| Some((r.bucket.subcategory_id.clone()?, r.amount, &r.months[..], r.average))).collect();
        let total: i64 = rows.iter().map(|r| r.amount).sum();
        let other = folded(&rest);
        (parent.clone(), Subcategories { average_per_day: (days > 0).then(|| round_div(total, days as i64)), other, rows })
    }).collect()
}

/// `now` against the average of the `n` months that came to `before`, worked out exactly and
/// rounded once; none when they're the same.
fn against(now: i64, before: i64, n: i64) -> Option<Change> {
    let change = round_div(now * n - before, n);
    (change != 0).then(|| Change { change, average: round_div(before, n) })
}

/// The month with the least spending, the later on a tie.
fn least<'a>(months: impl Iterator<Item = &'a Month>) -> Option<&'a Month> {
    months.fold(None, |best, m| match best {
        Some(b) if b.spending < m.spending => best,
        _ => Some(m),
    })
}

/// The key with the largest amount above zero, the first in key order on a tie.
fn biggest<'a>(values: impl Iterator<Item = (&'a String, &'a i64)>) -> Option<String> {
    values
        .filter(|(_, n)| **n > 0)
        .fold(None::<(&String, i64)>, |best, (k, n)| match best {
            Some((_, most)) if most >= *n => best,
            _ => Some((k, *n)),
        })
        .map(|(k, _)| k.clone())
}

/// The range's months the budget was in use: from its first transaction's month, whatever the
/// report's filters, through `today`'s or the last one with a transaction. A month before the
/// budget began, or one still to come, isn't a month nothing was spent, and would only thin every
/// average. All of them when none was in use.
fn in_use(b: &Budget, months: &[Month], today: Option<&str>) -> Range<usize> {
    let dates = || b.transactions.iter().filter_map(|t| t.date.get(..7));
    let Some(first) = dates().min() else { return 0..months.len() };
    let last = today.and_then(|d| d.get(..7)).map(|now| dates().max().map_or(now, |last| last.max(now)));
    let start = months.partition_point(|m| m.month.as_str() < first);
    let end = last.map_or(months.len(), |last| months.partition_point(|m| m.month.as_str() <= last));
    if start < end { start..end } else { 0..months.len() }
}

/// Fills a report's figures; `today` ("YYYY-MM-DD") ends the calendar and says which month is
/// still going.
pub(super) fn fill(b: &Budget, report: &mut Report, today: Option<&str>, index: &Index) {
    let groups = group_of(b);
    let mut f = Figures::default();

    // Opening net worth, as a month's (reports.rs `calculate`).
    let in_net_worth: HashMap<&str, bool> = b.accounts.iter().map(|a| (a.id.as_str(), a.in_net_worth())).collect();
    let counted: Vec<(i64, bool)> = report
        .opening_accounts
        .iter()
        .filter(|(id, _)| in_net_worth.get(id.as_str()).copied().unwrap_or(false))
        .map(|(id, n)| (n + report.opening_margin.get(id).copied().unwrap_or(0), report.opening_short.contains(id)))
        .collect();
    let assets: i64 = counted.iter().filter(|(n, short)| *n > 0 || (*n < 0 && *short)).map(|(n, _)| n).sum();
    let debt = report.opening_margin.values().sum::<i64>() - counted.iter().filter(|(n, short)| *n < 0 && !short).map(|(n, _)| n).sum::<i64>();
    f.opening_net_worth = assets - debt;

    let (mut flow, mut surplus, mut worth) = (0, 0, f.opening_net_worth);
    for m in &mut report.months {
        let net_flow = m.inflow - m.outflow;
        flow += net_flow;
        surplus += m.net_income;
        let change = m.net_worth - worth;
        worth = m.net_worth;
        m.figures = MonthFigures {
            groups: by_group(&m.categories, &groups),
            net_flow,
            running_net_flow: flow,
            running_net_income: surplus,
            surplus_rate: (m.income > 0).then(|| rate(m.net_income, m.income)).flatten(),
            net_worth_change: change,
            other_change: change - m.market,
        };
    }
    let months = &report.months;

    f.groups = by_group(&report.categories, &groups);
    f.net_income = report.income - report.spending;
    f.surplus_rate = (report.income > 0).then(|| rate(f.net_income, report.income)).flatten();
    f.surplus_months = months.iter().filter(|m| m.net_income > 0).count();
    f.best_month = months
        .iter()
        .fold(None::<&Month>, |best, m| match best {
            Some(b) if b.net_income >= m.net_income => best,
            _ => Some(m),
        })
        .filter(|m| m.net_income > 0)
        .map(|m| m.month.clone());
    f.inflow = months.iter().map(|m| m.inflow).sum();
    f.outflow = months.iter().map(|m| m.outflow).sum();
    f.net_flow = f.inflow - f.outflow;
    f.flow_months = months.iter().filter(|m| m.figures.net_flow > 0).count();

    f.net_worth_change = months.last().map_or(0, |m| m.net_worth) - f.opening_net_worth;
    f.market = months.iter().map(|m| m.market).sum();
    f.other_change = f.net_worth_change - f.market;
    f.net_worth_change_rate = (f.opening_net_worth > 0).then(|| rate(f.net_worth_change, f.opening_net_worth)).flatten();
    let same_way = f.market != 0 && f.net_worth_change != 0 && (f.market < 0) == (f.net_worth_change < 0);
    f.market_share = same_way.then(|| rate(f.market.saturating_abs(), f.net_worth_change.saturating_abs())).flatten();
    f.accounts_range = b
        .accounts
        .iter()
        .filter_map(|a| {
            let start = *report.opening_accounts.get(&a.id)?;
            let values: Vec<i64> = months.iter().map(|m| m.accounts.get(&a.id).copied().unwrap_or(0)).collect();
            let end = values.last().copied().unwrap_or(start);
            Some(AccountRange {
                account_id: a.id.clone(),
                start,
                end,
                change: end - start,
                low: values.iter().copied().min().unwrap_or(end),
                high: values.iter().copied().max().unwrap_or(end),
                idle: a.archived && values.iter().all(|n| *n == 0),
            })
        })
        .collect();
    f.biggest_mover = f
        .accounts_range
        .iter()
        .filter(|a| !a.idle)
        .fold(None::<&AccountRange>, |best, a| match best {
            Some(b) if b.change.abs() >= a.change.abs() => best,
            _ => Some(a),
        })
        .map(|a| a.account_id.clone());

    f.income_received = report.income_sources.values().filter(|n| **n > 0).sum();
    f.income_taken_out = -report.income_sources.values().filter(|n| **n < 0).sum::<i64>();
    f.biggest_source = biggest(report.income_sources.iter());
    f.income_months = months.iter().filter(|m| m.income > 0).count();

    // Averages, and one month against others, are over the months the budget was in use.
    let range = in_use(b, months, today);
    let used = &months[range.clone()];
    f.average_months = used.len();
    let count = (used.len() as i64).max(1);
    f.spending_per_month = round_div(report.spending, count);
    f.income_per_month = round_div(report.income, count);
    f.surplus_per_month = round_div(f.net_income, count);
    f.net_flow_per_month = round_div(f.net_flow, count);
    f.inflow_per_month = round_div(f.inflow, count);
    f.outflow_per_month = round_div(f.outflow, count);
    let each = |values: &BTreeMap<String, i64>, n: i64| -> BTreeMap<String, i64> { values.iter().map(|(k, v)| (k.clone(), round_div(*v, n))).collect() };
    f.averages.groups = each(&f.groups, count);
    f.averages.categories = each(&report.categories, count);
    f.averages.income_sources = each(&report.income_sources, count);
    // The most spent, the earliest on a tie; the least among the months already over, the later
    // on a tie (a month still going, or one to come, would win with whatever little it has).
    f.highest_month = months
        .iter()
        .fold(None::<&Month>, |best, m| match best {
            Some(b) if b.spending >= m.spending => best,
            _ => Some(m),
        })
        .map(|m| m.month.clone());
    let current = today.and_then(|d| d.get(..7));
    f.lowest_month = least(months.iter().filter(|m| current.is_none_or(|now| m.month.as_str() < now)))
        .or_else(|| least(months.iter()))
        .map(|m| m.month.clone());
    f.categories_with_spending = report.categories.iter().filter(|(id, n)| **n > 0 && groups.contains_key(id.as_str())).count();
    f.biggest_category = biggest(report.categories.iter().filter(|(id, _)| groups.contains_key(id.as_str())));
    f.groups_with_spending = f.groups.values().filter(|n| **n > 0).count();
    f.biggest_group = biggest(f.groups.iter());

    let mut spent: Vec<i64> = report.payees.values().map(|p| p.amount).filter(|n| *n > 0).collect();
    spent.sort_unstable_by(|a, b| b.cmp(a));
    f.payee_spending = spent.iter().sum();
    f.payee_refunds = -report.payees.values().map(|p| p.amount).filter(|n| *n < 0).sum::<i64>();
    f.top_five_payees = spent.iter().take(5).sum();
    let all_payees: i64 = report.payees.values().map(|p| p.amount).sum();
    f.average_per_transaction =
        (report.transaction_count > 0).then(|| round_div(all_payees, report.transaction_count as i64));

    let half = used.len() / 2;
    f.trend = (half > 0).then(|| {
        let recent: i64 = used[used.len() - half..].iter().map(|m| m.spending).sum();
        let earlier: i64 = used[..half].iter().map(|m| m.spending).sum();
        Trend {
            months: half,
            recent: round_div(recent, half as i64),
            earlier: round_div(earlier, half as i64),
            change: rate(recent - earlier, earlier),
            direction: match recent.cmp(&earlier) {
                std::cmp::Ordering::Greater => Direction::Up,
                std::cmp::Ordering::Less => Direction::Down,
                std::cmp::Ordering::Equal => Direction::Same,
            },
        }
    });

    // The calendar, over the days so far.
    let days = match (used.first(), used.last()) {
        (Some(first), Some(last)) => days_in(&first.month, &last.month, today),
        _ => vec![],
    };
    let mut weekday = [(0i64, 0i64); 7];
    let mut calendar = Calendar { days: days.len(), ..Calendar::default() };
    let mut total = 0;
    for d in &days {
        let amount = report.days.get(&d.to_string()).copied().unwrap_or(0);
        total += amount;
        let w = &mut weekday[d.weekday().num_days_from_sunday() as usize];
        w.0 += amount;
        w.1 += 1;
        if amount <= 0 {
            calendar.no_spend_days += 1;
        } else if calendar.biggest_day.as_ref().is_none_or(|b| amount > b.amount) {
            calendar.biggest_day = Some(Day { date: d.to_string(), amount });
        }
    }
    calendar.average = (!days.is_empty()).then(|| round_div(total, days.len() as i64));
    calendar.weekdays = weekday.map(|(sum, n)| round_div(sum, n));
    // Days come in order, so a stable sort keeps the earlier of two that spent the same.
    let mut spent: Vec<Day> = days
        .iter()
        .filter_map(|d| report.days.get(&d.to_string()).filter(|n| **n > 0).map(|n| Day { date: d.to_string(), amount: *n }))
        .collect();
    spent.sort_by(|a, b| b.amount.cmp(&a.amount));
    spent.truncate(BIGGEST_DAYS);
    calendar.biggest_days = spent;
    calendar.from = days.first().map(ToString::to_string);
    calendar.to = days.iter().take(DRAWN_DAYS).last().map(ToString::to_string);
    f.spending_per_day = (!days.is_empty()).then(|| round_div(report.spending, days.len() as i64));
    f.averages.groups_per_day = if days.is_empty() { BTreeMap::new() } else { each(&f.groups, days.len() as i64) };
    f.calendar = calendar;

    // The last month against the ones before it; this month, still going, isn't compared.
    let this_month = today.and_then(|d| d.get(..7));
    let compared: &[Month] = match used.last() {
        Some(last) if Some(last.month.as_str()) == this_month && used.len() > 2 => &used[..used.len() - 1],
        _ => used,
    };
    f.subcategories = subcategories(index, months, range, days.len(), (compared.len() > 1).then_some(compared.len()));
    if let [earlier @ .., last] = compared {
        if !earlier.is_empty() {
            let n = earlier.len() as i64;
            let changed = |now: &BTreeMap<String, i64>, before: &dyn Fn(&Month) -> BTreeMap<String, i64>| {
                let mut sums: BTreeMap<String, i64> = BTreeMap::new();
                for m in earlier {
                    for (k, v) in before(m) {
                        *sums.entry(k).or_default() += v;
                    }
                }
                let mut out = BTreeMap::new();
                for k in now.keys().chain(sums.keys()) {
                    if let Some(change) = against(now.get(k).copied().unwrap_or(0), sums.get(k).copied().unwrap_or(0), n) {
                        out.insert(k.clone(), change);
                    }
                }
                out
            };
            let grouped = |m: &Month| -> BTreeMap<String, i64> {
                m.categories.iter().filter(|(id, _)| groups.contains_key(id.as_str())).map(|(k, v)| (k.clone(), *v)).collect()
            };
            f.changes = Some(Changes {
                month: last.month.clone(),
                months: earlier.len(),
                groups: changed(&last.figures.groups, &|m: &Month| m.figures.groups.clone()),
                categories: changed(&grouped(last), &grouped),
            });
        }
    }

    let known: Vec<i64> = months.iter().filter_map(|m| report.age_of_money_by_month.get(&m.month).copied().flatten()).collect();
    f.cash_age = CashAge {
        change: (known.len() > 1).then(|| known[known.len() - 1] - known[0]),
        highest: known.iter().copied().max(),
        lowest: known.iter().copied().min(),
    };

    let active: Vec<&Month> = months.iter().filter(|m| m.income != 0 || m.spending != 0).collect();
    f.income_lead = if active.is_empty() {
        IncomeLead::Nothing
    } else {
        // Averages over the same months: compare the sums. Within 2% of the larger is about even.
        let income: i128 = active.iter().map(|m| i128::from(m.income)).sum();
        let spending: i128 = active.iter().map(|m| i128::from(m.spending)).sum();
        if (income - spending).abs() * 50 < income.max(spending) {
            IncomeLead::About
        } else if spending > income {
            IncomeLead::SpendingMore
        } else {
            IncomeLead::SpendingLess
        }
    };
    f.folds = folds(b, report, &f);
    report.figures = f;
}

/// A day of the forecast and its balance.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub date: String,
    pub balance: i64,
}

/// A line of Coming up: a known event or a planned bill or income, with the balance after it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComingUp {
    pub date: String,
    pub amount: i64,
    /// Its place in `events`, or in `ahead.planned`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned: Option<usize>,
    /// The accounts' balance after it and every line before it, from `opening`: known and
    /// planned money only, without everyday spending.
    pub balance: i64,
}

/// The forecast for the accounts asked for, worked out once from its events and `ahead`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastFigures {
    /// How many accounts these are: the budget accounts asked for, or every one when none were.
    pub account_count: usize,
    /// Their balance at the end of today. `end − opening` is what the forecast says from today.
    pub opening: i64,
    /// Known money in and out (as a positive amount) after today: their events, less moves
    /// between two of them.
    pub known_in: i64,
    pub known_out: i64,
    /// Their known balance at the end of each day from today (index 0) through the last day.
    pub known: Vec<i64>,
    /// The forecast's balance each day: `known` with what `ahead` assumes (`ahead.change`) added.
    pub line: Vec<i64>,
    /// The line's lowest day (the first, today included) and its last.
    pub lowest: Point,
    pub end: i64,
    /// The line on the last day of each month in it, and on its last day.
    pub month_ends: Vec<Point>,
    /// Coming up: their events and `ahead.planned`, by date, money in first on a day.
    pub coming_up: Vec<ComingUp>,
}

/// The forecast's figures for the accounts `ids`, from `today` through `through`.
pub(super) fn forecast(
    balances: &BTreeMap<String, i64>,
    ids: &std::collections::HashSet<String>,
    events: &[super::ForecastEvent],
    ahead: &crate::ahead::Ahead,
    today: NaiveDate,
    through: NaiveDate,
) -> ForecastFigures {
    let opening: i64 = balances.iter().filter(|(id, _)| ids.contains(*id)).map(|(_, n)| n).sum();
    // Moves between two of the accounts don't change their total.
    let known: Vec<(usize, &super::ForecastEvent)> = events
        .iter()
        .enumerate()
        .filter(|(_, e)| ids.contains(&e.account_id) && !e.peer_id.as_ref().is_some_and(|p| ids.contains(p)))
        .collect();
    let mut by_day: HashMap<&str, i64> = HashMap::new();
    for (_, e) in &known {
        *by_day.entry(e.date.as_str()).or_default() += e.amount;
    }
    let days: Vec<NaiveDate> = today.iter_days().take_while(|d| *d <= through).take(2000).collect();
    let mut balance = opening;
    let known_line: Vec<i64> = days
        .iter()
        .map(|d| {
            balance += by_day.get(d.to_string().as_str()).copied().unwrap_or(0);
            balance
        })
        .collect();
    let change = |i: usize| ahead.change.get(i).or(ahead.change.last()).copied().unwrap_or(0);
    let line: Vec<i64> = known_line.iter().enumerate().map(|(i, n)| n + change(i)).collect();
    let low = (0..line.len()).fold(0, |low, i| if line[i] < line[low] { i } else { low });
    let mut lines: Vec<ComingUp> = known
        .iter()
        .map(|(i, e)| ComingUp { date: e.date.clone(), amount: e.amount, event: Some(*i), ..ComingUp::default() })
        .chain(ahead.planned.iter().enumerate().map(|(i, p)| ComingUp {
            date: p.date.clone(),
            amount: p.amount,
            planned: Some(i),
            ..ComingUp::default()
        }))
        .collect();
    lines.sort_by(|a, b| a.date.cmp(&b.date).then(b.amount.cmp(&a.amount)));
    let mut running = opening;
    for l in &mut lines {
        running += l.amount;
        l.balance = running;
    }
    ForecastFigures {
        account_count: ids.len(),
        opening,
        known_in: known.iter().map(|(_, e)| e.amount).filter(|n| *n > 0).sum(),
        known_out: -known.iter().map(|(_, e)| e.amount).filter(|n| *n < 0).sum::<i64>(),
        lowest: Point {
            date: days.get(low).map_or_else(|| today.to_string(), ToString::to_string),
            balance: line.get(low).copied().unwrap_or(opening),
        },
        end: line.last().copied().unwrap_or(opening),
        month_ends: days
            .iter()
            .enumerate()
            .filter(|(i, d)| days.get(i + 1).is_none_or(|next| next.month() != d.month()))
            .map(|(i, d)| Point { date: d.to_string(), balance: line[i] })
            .collect(),
        known: known_line,
        line,
        coming_up: lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_round_half_up_and_rates_are_thousandths_of_a_percent() {
        assert_eq!((round_div(5, 2), round_div(-5, 2), round_div(7, 3), round_div(1, 0)), (3, -2, 2, 0));
        // 250.00 kept of 1,000.00 is 25%; nothing earned, no rate; against less than nothing the sign flips.
        assert_eq!((rate(25_000, 100_000), rate(1, 3), rate(5, 0), rate(5, -10)), (Some(25_000), Some(33_333), None, Some(-50_000)));
        assert_eq!(days_in("2026-02", "2026-03", Some("2026-03-10")).len(), 28 + 10);
        assert_eq!(days_in("2026-02", "2026-02", None).len(), 28);
        assert!(days_in("2027-01", "2027-01", Some("2026-12-20")).is_empty());
    }

    fn month(name: &str, spending: i64) -> Month {
        Month { month: name.into(), spending, ..Month::default() }
    }
    /// The figures for a report of these months, with what else it says set by `with`.
    fn figures(b: &Budget, months: Vec<Month>, today: Option<&str>, with: impl FnOnce(&mut Report)) -> Figures {
        let mut report = Report { months, ..Report::default() };
        with(&mut report);
        fill(b, &mut report, today, &Index::new(b));
        report.figures
    }
    fn category(id: &str, group: &str) -> crate::domain::Category {
        serde_json::from_value(serde_json::json!({"id": id, "name": id, "group": group, "target": 0})).unwrap()
    }
    fn map(rows: &[(&str, i64)]) -> BTreeMap<String, i64> {
        rows.iter().map(|(key, n)| ((*key).to_owned(), *n)).collect()
    }

    #[test]
    fn money_in_and_out_and_every_average_are_a_months_rounded_half_up() {
        let mut b = crate::test_support::sample();
        b.categories.extend([category("gifts", "Living"), category("odd", "Needs a category")]);
        let mut months = vec![month("2026-09", 1_000), month("2026-10", 1_000)];
        (months[0].inflow, months[0].outflow) = (5, 3);
        let f = figures(&b, months, Some("2026-10-10"), |r| {
            r.categories = map(&[("food", 1_001), ("gifts", -5), (ledger::UNCATEGORIZED_CATEGORY, 300), ("odd", 7)]);
            r.income_sources = map(&[("Employer", 100_001), ("Taken back", -3)]);
        });
        assert_eq!((f.inflow_per_month, f.outflow_per_month), (3, 2));
        // Spending that needs a category and a group a person named "Needs a category" stay apart.
        assert_eq!(f.groups, map(&[("Living", 996), (NEEDS_CATEGORY_GROUP, 300), ("Needs a category", 7)]));
        assert_eq!(f.averages.groups, map(&[("Living", 498), (NEEDS_CATEGORY_GROUP, 150), ("Needs a category", 4)]));
        // A refund's average rounds half up too: -2.50 is -2.
        assert_eq!(f.averages.categories, map(&[("food", 501), ("gifts", -2), (ledger::UNCATEGORIZED_CATEGORY, 150), ("odd", 4)]));
        assert_eq!(f.averages.income_sources, map(&[("Employer", 50_001), ("Taken back", -1)]));
        // A day's, over the 40 days so far.
        assert_eq!(f.calendar.days, 40);
        assert_eq!(f.averages.groups_per_day, map(&[("Living", 25), (NEEDS_CATEGORY_GROUP, 8), ("Needs a category", 0)]));
        // With no days, none.
        let none = figures(&b, vec![month("2027-01", 0)], Some("2026-12-20"), |r| r.categories = map(&[("food", 10)]));
        assert!(none.averages.groups_per_day.is_empty() && !none.averages.groups.is_empty());
    }

    #[test]
    fn averages_are_over_the_months_the_budget_was_in_use() {
        // Started in September, looked at on 10 November with a year's range that runs ahead.
        let mut b = crate::test_support::sample();
        b.transactions.push(crate::domain::Transaction { date: "2026-09-20".into(), ..crate::test_support::purchase() });
        let year = |spent: &[(&str, i64)]| (1..=12).map(|n| {
            let name = format!("2026-{n:02}");
            let spending = spent.iter().find(|(m, _)| *m == name).map_or(0, |(_, n)| *n);
            month(&name, spending)
        }).collect::<Vec<_>>();
        let months = || year(&[("2026-09", 300), ("2026-10", 600), ("2026-11", 900)]);
        let f = figures(&b, months(), Some("2026-11-10"), |r| { r.categories = map(&[("food", 1_800)]); r.spending = 1_800; });
        assert_eq!((f.average_months, f.spending_per_month, f.averages.categories["food"]), (3, 600, 600));
        // The last month over is compared with September alone, not with the empty ones before it.
        let changes = f.changes.unwrap();
        assert_eq!((changes.month.as_str(), changes.months), ("2026-10", 1));
        assert_eq!(f.calendar.days, 30 + 31 + 10, "from the first month used through today");
        // One entered ahead of today counts its month, as the report does.
        b.transactions.push(crate::domain::Transaction { id: "ahead".into(), date: "2026-12-05".into(), ..crate::test_support::purchase() });
        assert_eq!(figures(&b, months(), Some("2026-11-10"), |_| {}).average_months, 4);
        // A range before the budget began, or a budget with nothing in it: its own months.
        assert_eq!(figures(&b, vec![month("2025-01", 0), month("2025-02", 0)], Some("2026-11-10"), |_| {}).average_months, 2);
        assert_eq!(figures(&Budget::default(), year(&[]), Some("2026-11-10"), |_| {}).average_months, 12);
    }

    #[test]
    fn the_highest_month_is_the_earliest_of_a_tie_and_the_lowest_the_latest_of_those_over() {
        let b = Budget::default();
        let spent = |rows: &[(&str, i64)]| rows.iter().map(|(m, n)| month(m, *n)).collect::<Vec<_>>();
        let f = figures(&b, spent(&[("2026-08", 500), ("2026-09", 900), ("2026-10", 900), ("2026-11", 100)]), Some("2026-11-05"), |_| {});
        assert_eq!((f.highest_month.as_deref(), f.lowest_month.as_deref()), (Some("2026-09"), Some("2026-08")));
        let f = figures(&b, spent(&[("2026-08", 500), ("2026-09", 500), ("2026-10", 900), ("2026-11", 100)]), Some("2026-11-05"), |_| {});
        assert_eq!(f.lowest_month.as_deref(), Some("2026-09"));
        // Without a day, every month counts.
        let f = figures(&b, spent(&[("2026-08", 500), ("2026-09", 500), ("2026-10", 900), ("2026-11", 100)]), None, |_| {});
        assert_eq!(f.lowest_month.as_deref(), Some("2026-11"));
        // Nothing over yet: the least of them all.
        let f = figures(&b, spent(&[("2026-11", 100), ("2026-12", 0)]), Some("2026-11-05"), |_| {});
        assert_eq!((f.highest_month.as_deref(), f.lowest_month.as_deref()), (Some("2026-11"), Some("2026-12")));
        let f = figures(&b, vec![], Some("2026-11-05"), |_| {});
        assert_eq!((f.highest_month, f.lowest_month), (None, None));
    }

    #[test]
    fn net_worths_change_has_a_rate_from_above_zero_and_markets_a_share_of_it_going_the_same_way() {
        let b = crate::test_support::sample();
        // Cash is 1,000.00 before the range; the month ends at `worth` with markets making `market`.
        let at = |opening: i64, worth: i64, market: i64| {
            let mut m = month("2026-10", 0);
            (m.net_worth, m.market) = (worth, market);
            figures(&b, vec![m], Some("2026-10-20"), |r| r.opening_accounts = map(&[("cash", opening)]))
        };
        assert_eq!(at(100_000, 150_000, 0).net_worth_change_rate, Some(50_000));
        assert_eq!(at(100_000, 50_000, 0).net_worth_change_rate, Some(-50_000));
        assert_eq!((at(0, 50_000, 0).net_worth_change_rate, at(-10_000, 50_000, 0).net_worth_change_rate), (None, None));
        assert_eq!((at(100_000, 180_000, 20_000).market_share, at(100_000, 20_000, -20_000).market_share), (Some(25_000), Some(25_000)));
        assert_eq!(at(100_000, 100_000, 20_000).market_share, None);
        assert_eq!(at(100_000, 90_000, 20_000).market_share, None);
        assert_eq!(at(100_000, 180_000, 0).market_share, None);
        // More than all of it: markets made more than net worth grew.
        assert_eq!(at(100_000, 110_000, 20_000).market_share, Some(200_000));
    }

    #[test]
    fn the_biggest_days_are_the_most_spent_earliest_first_on_a_tie() {
        let b = Budget::default();
        let amounts = [5, 10, 9, 3, 1, 2, 4, 6, 7, 8, 10, 1];
        let f = figures(&b, vec![month("2026-10", 0)], Some("2026-10-20"), |r| {
            r.days = amounts.iter().enumerate().map(|(i, n)| (format!("2026-10-{:02}", i + 1), *n)).collect();
            // A day with only a refund spent nothing.
            r.days.insert("2026-10-13".into(), -50);
        });
        let days: Vec<(&str, i64)> = f.calendar.biggest_days.iter().map(|d| (d.date.as_str(), d.amount)).collect();
        assert_eq!(days, [("2026-10-02", 10), ("2026-10-11", 10), ("2026-10-03", 9), ("2026-10-10", 8), ("2026-10-09", 7),
            ("2026-10-08", 6), ("2026-10-01", 5), ("2026-10-07", 4), ("2026-10-04", 3), ("2026-10-06", 2)]);
        assert_eq!(f.calendar.biggest_day.as_ref(), f.calendar.biggest_days.first());
        assert_eq!((f.calendar.from.as_deref(), f.calendar.to.as_deref()), (Some("2026-10-01"), Some("2026-10-20")));
        let none = figures(&b, vec![month("2026-10", 0)], Some("2026-10-20"), |r| r.days = map(&[("2026-10-13", -50)]));
        assert!(none.calendar.biggest_days.is_empty() && none.calendar.biggest_day.is_none());
    }

    #[test]
    fn a_calendar_draws_its_first_3700_days_but_counts_them_all() {
        let b = Budget::default();
        let f = figures(&b, vec![month("2010-01", 0), month("2026-10", 0)], Some("2026-10-10"), |r| {
            r.days = map(&[("2010-01-15", 100), ("2026-10-05", 500)]);
        });
        let first = NaiveDate::from_ymd_opt(2010, 1, 1).unwrap();
        let all = (NaiveDate::from_ymd_opt(2026, 10, 10).unwrap() - first).num_days() as usize + 1;
        assert!(all > DRAWN_DAYS);
        assert_eq!(f.calendar.days, all);
        assert_eq!((f.calendar.from.as_deref(), f.calendar.to), (Some("2010-01-01"), Some((first + chrono::Days::new(DRAWN_DAYS as u64 - 1)).to_string())));
        assert_eq!(f.calendar.biggest_days.iter().map(|d| d.date.as_str()).collect::<Vec<_>>(), ["2026-10-05", "2010-01-15"]);
        assert_eq!(f.calendar.average, Some(round_div(600, all as i64)));
    }

    #[test]
    fn the_trend_goes_the_way_the_spending_went_even_from_below_zero() {
        let b = Budget::default();
        let spent = |rows: &[(&str, i64)]| rows.iter().map(|(m, n)| month(m, *n)).collect::<Vec<_>>();
        let trend = |rows: &[(&str, i64)]| figures(&b, spent(rows), None, |_| {}).trend.unwrap();
        assert_eq!(trend(&[("2026-09", 100), ("2026-10", 150)]).direction, Direction::Up);
        assert_eq!(trend(&[("2026-09", 150), ("2026-10", 100)]).direction, Direction::Down);
        assert_eq!(trend(&[("2026-09", 150), ("2026-10", 150)]).direction, Direction::Same);
        // Refunds outweighed spending before: the rate's sign flips, the direction doesn't.
        let from_refunds = trend(&[("2026-09", -100), ("2026-10", 50)]);
        assert_eq!((from_refunds.change.map(i64::signum), from_refunds.direction), (Some(-1), Direction::Up));
        // Nothing before: no rate, still a direction.
        let from_nothing = trend(&[("2026-09", 0), ("2026-10", 50)]);
        assert_eq!((from_nothing.change, from_nothing.direction), (None, Direction::Up));
        // Compared exactly, not as rounded averages: 1.02 against 1.01 over two months each, both 0.51 a month.
        let close = trend(&[("2026-07", 50), ("2026-08", 51), ("2026-09", 51), ("2026-10", 51)]);
        assert_eq!((close.recent, close.earlier, close.direction), (51, 51, Direction::Up));
    }

    #[test]
    fn groups_past_the_seventh_fold_into_other_by_key_never_by_name() {
        let mut b = Budget::default();
        // Nine groups; "Other" is a person's own group, kept apart from the fold. A card's payment
        // category alone makes no spending group.
        for (i, group) in ["A", "B", "C", "D", "E", "F", "Other", "H", "I"].iter().enumerate() {
            b.categories.push(category(&format!("c{i}"), group));
        }
        let mut card = category("pay", "Credit cards");
        card.extra.insert("paymentAccountId".into(), serde_json::json!("visa"));
        b.categories.push(card);
        b.extra.insert("groupOrder".into(), serde_json::json!(["B", "A"]));
        let mut months = vec![month("2026-09", 0), month("2026-10", 0)];
        months[0].categories = map(&[("c0", 100), ("c6", 70), ("c7", 30), ("c8", -10)]);
        months[1].categories = map(&[("c1", 200), ("c7", 50), (ledger::UNCATEGORIZED_CATEGORY, 5)]);
        let f = figures(&b, months, None, |r| {
            r.categories = map(&[("c0", 100), ("c1", 200), ("c6", 70), ("c7", 80), ("c8", -10), (ledger::UNCATEGORIZED_CATEGORY, 5)]);
        });
        let order: Vec<(&str, Option<usize>)> = f.folds.groups.parts.iter().map(|p| (p.key.as_str(), p.slot)).collect();
        assert_eq!(order, [("B", Some(0)), ("A", Some(1)), ("C", Some(2)), ("D", Some(3)), ("E", Some(4)), ("F", Some(5)), ("Other", Some(6)),
            ("H", None), ("I", None), (NEEDS_CATEGORY_GROUP, None)]);
        assert_eq!(spending_groups(&b).len(), 10);
        let own = &f.folds.groups.parts[6];
        assert_eq!((own.amount, own.months.as_slice(), own.average), (70, &[70, 0][..], Some(35)));
        let other = f.folds.groups.other.as_ref().unwrap();
        assert_eq!(other.keys, ["H", "I", NEEDS_CATEGORY_GROUP]);
        // The ring's slice: amounts above zero; the columns: months signed; the averages added.
        assert_eq!((other.amount, other.months.as_slice(), other.average), (85, &[20, 55][..], Some(40 - 5 + 3)));
        // Seven groups or fewer: nothing folds.
        let few = figures(&Budget::default(), vec![month("2026-10", 0)], None, |_| {});
        assert_eq!((few.folds.groups.parts.len(), few.folds.groups.other.clone()), (1, None));
    }

    #[test]
    fn income_sources_fold_past_the_seventh_largest() {
        let b = Budget::default();
        let mut months = vec![month("2026-09", 0), month("2026-10", 0)];
        let sources: Vec<(String, i64)> = (1..=9).map(|n| (format!("s{n}"), n * 100)).collect();
        months[0].income_sources = sources.iter().map(|(k, n)| (k.clone(), *n)).collect();
        months[0].income_sources.insert("Taken".into(), 40);
        months[1].income_sources = map(&[("s9", -50), ("s1", 10), ("Taken", -100)]);
        let f = figures(&b, months, None, |r| {
            r.income_sources = sources.iter().map(|(k, n)| (k.clone(), *n)).collect();
            r.income_sources.insert("s9".into(), 850);
            r.income_sources.insert("s1".into(), 110);
            r.income_sources.insert("Taken".into(), -60);
            r.income_sources.insert("Tie".into(), 700);
        });
        let fold = &f.folds.income_sources;
        let order: Vec<(&str, Option<usize>)> = fold.parts.iter().map(|p| (p.key.as_str(), p.slot)).collect();
        // Largest first, the earlier key on a tie; nothing at or below zero.
        assert_eq!(order, [("s9", Some(0)), ("s8", Some(1)), ("Tie", Some(2)), ("s7", Some(3)), ("s6", Some(4)), ("s5", Some(5)), ("s4", Some(6)),
            ("s3", None), ("s2", None), ("s1", None)]);
        assert_eq!(fold.parts[0].months, [900, 0]);
        let other = fold.other.as_ref().unwrap();
        assert_eq!((other.keys.len(), other.amount, other.average), (3, 300 + 200 + 110, None));
        // A month's values above zero of every source not among the seven, "Taken" included.
        assert_eq!(other.months, [300 + 200 + 100 + 40, 10]);
    }
}
