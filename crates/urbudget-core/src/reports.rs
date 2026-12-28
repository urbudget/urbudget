use crate::{i18n::tr, t};
use crate::{domain::*, ledger, schedules, spending};
use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
pub mod balance_sheet;
pub mod figures;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub account_ids: Vec<String>,
    #[serde(default)]
    pub category_ids: Vec<String>,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub month: String,
    pub income: i64,
    /// The part of it the forecast works out for itself: certificates' profit and savings interest.
    #[serde(skip)]
    pub(crate) deposit_income: i64,
    pub spending: i64,
    /// Money the budget accounts moved into investment accounts, less what came back out of
    /// them (`investments::invested_accounts`). It is neither spending nor income here.
    pub invested: i64,
    pub net_income: i64,
    pub assets: i64,
    pub debt: i64,
    pub net_worth: i64,
    /// What markets did to net worth in the month: the market changes written for investment
    /// accounts (`investments`) that count in it. The rest of its change is everything else.
    pub market: i64,
    /// Money into budget accounts from outside them (income, refunds, transfers from tracking).
    pub inflow: i64,
    /// Money out of budget accounts (spending, transfers to tracking), as a positive amount.
    pub outflow: i64,
    pub categories: BTreeMap<String, i64>,
    pub income_sources: BTreeMap<String, i64>,
    pub accounts: BTreeMap<String, i64>,
    /// What each investment account owed its broker at the month's end (`investment_stats::margin`):
    /// counted in `debt`, and in `assets` on top of the account's balance, which is net of it.
    pub margin: BTreeMap<String, i64>,
    /// The spending of each category with subcategories by the child it counts under (`None`: No
    /// subcategory), for the figures (`figures::Subcategories`).
    #[serde(skip)]
    pub(crate) subcategories: BTreeMap<String, BTreeMap<Option<String>, i64>>,
    /// Its group totals, net flow, surplus rate, running totals and net worth change (figures.rs).
    #[serde(flatten)]
    pub figures: figures::MonthFigures,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PayeeTotal {
    pub amount: i64,
    /// Transactions with spending at this payee.
    pub count: i64,
    /// `amount` a transaction (over `count`, at least one), rounded half up.
    pub average: i64,
    /// The category most of it went to, so a chart can colour the payee by its group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip)]
    by_category: BTreeMap<String, i64>,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub months: Vec<Month>,
    pub categories: BTreeMap<String, i64>,
    pub income_sources: BTreeMap<String, i64>,
    /// Spending by payee over the range.
    pub payees: BTreeMap<String, PayeeTotal>,
    /// Spending on each day of the range that had any.
    pub days: BTreeMap<String, i64>,
    pub income: i64,
    pub spending: i64,
    /// Money moved into investment accounts, less what came back out, over the range.
    pub invested: i64,
    /// Distinct saved transactions with selected expense parts (including refunds).
    pub transaction_count: usize,
    pub age_of_money: Option<i64>,
    /// Each account's balance just before the range starts (for a balance sheet's first column).
    pub opening_accounts: BTreeMap<String, i64>,
    /// What each investment account owed its broker just before the range starts, as a month's `margin`.
    pub opening_margin: BTreeMap<String, i64>,
    /// Age of money at the end of each month in the range (None until there is an outflow to age).
    pub age_of_money_by_month: BTreeMap<String, Option<i64>>,
    /// The headline figures of each report (figures.rs `Figures`), beside these fields in JSON.
    #[serde(flatten)]
    pub figures: figures::Figures,
    /// The accounts short just before the range (`investment_stats::short`), for the opening's
    /// assets and debt.
    #[serde(skip)]
    pub(crate) opening_short: HashSet<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contribution {
    /// The original saved record to open, even when this row is an expanded transfer leg.
    pub transaction_id: String,
    pub date: String,
    /// The budget side of this activity, matching the report's account filter.
    pub account_id: String,
    pub category_id: String,
    pub payee: String,
    pub memo: String,
    /// Spending is positive and refunds negative, exactly as in the report totals. In the
    /// `income` dimension money received is positive and money taken back out negative, as the
    /// report's `incomeSources` count it (and `categoryId` is empty).
    pub amount: i64,
    /// The contributing line within this revision: the saved record's id and the split's position
    /// in it (`spending::Line::line_key`). An edit can move lines, so it names nothing across revisions.
    pub line_key: String,
    /// The subcategory the line counts under in this revision (archived ones included), left out
    /// for the parent's own spending: a plain line, or a reference that doesn't hold here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory_id: Option<String>,
}
impl Contribution {
    fn of(line: &spending::Line, child: Option<&str>) -> Self {
        Contribution {
            transaction_id: line.saved_id.into(), date: line.entry.date.clone(), account_id: line.account_id.into(),
            category_id: line.category_id.into(), payee: line.payee().into(), memo: line.memo().into(), amount: line.amount,
            line_key: line.line_key(), subcategory_id: child.map(Into::into),
        }
    }
}
/// Drilldowns visit the same accounting-filtered parts as totals (`spending::visit`), including
/// split transfers, refunds, payment exclusions and the original saved record identity, and only
/// the entries in the filter's months.
pub fn details(b: &Budget, f: &Filter, dimension: &str, key: &str) -> Result<Vec<Contribution>, String> {
    details_of(b, f, dimension, key, None)
}
/// `details`, narrowed for a category to all, plain or one child's lines (`reportDetails` with
/// `selector`). A selector on a payee or day, or one that isn't the category's, is refused.
/// The `income` dimension lists one income source's lines (its `key` is the payee, as in
/// `incomeSources`), money received positive.
pub fn details_of(b: &Budget, f: &Filter, dimension: &str, key: &str, selector: Option<&spending::LineSelector>) -> Result<Vec<Contribution>, String> {
    if !matches!(dimension, "category" | "payee" | "day" | "income") {
        return Err(t!("Choose a category, payee or day for the report detail."));
    }
    let mut rows = lines_of(b, f, dimension, key, selector)?;
    if let Some(selector) = selector {
        rows.retain(|c| selector.takes(c.subcategory_id.as_deref()));
    }
    Ok(rows)
}
/// Every line of the figure, whatever a selector (checked here) would narrow them to.
fn lines_of(b: &Budget, f: &Filter, dimension: &str, key: &str, selector: Option<&spending::LineSelector>) -> Result<Vec<Contribution>, String> {
    let children = match selector {
        Some(selector) => spending::check_detail(b, dimension, key, selector)?,
        None => spending::Children::new(b),
    };
    let mut rows = vec![];
    if dimension == "income" {
        spending::visit_income(b, f, |line| {
            if line.payee() == key && line.amount != 0 {
                rows.push(Contribution::of(line, None));
            }
        })?;
        return Ok(rows);
    }
    spending::visit(b, f, |line| {
        let matches = match dimension { "category" => line.category_id == key, "payee" => line.payee() == key, _ => line.entry.date == key };
        if matches && line.amount != 0 {
            rows.push(Contribution::of(line, children.of(line).map(|d| d.id.as_str())));
        }
    })?;
    Ok(rows)
}
/// A drill-down's lines with what they add up to (`reportDrill`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drill {
    /// Newest first, as the register lists them (`newest_first`).
    pub items: Vec<Contribution>,
    /// What the lines add up to, signed as they are: spending positive, or in the `income`
    /// dimension money received positive. Narrowed by `selector`, the narrowed lines' total.
    pub total: i64,
    /// Distinct saved transactions among the lines.
    pub transaction_count: usize,
    /// `total` a transaction, rounded half up; none without lines.
    pub average: Option<i64>,
    /// With a `selector`, the whole category's total beside the narrowed one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whole: Option<i64>,
}
/// A drill's lines newest first, as the register lists their transactions: by date, then by when
/// each saved transaction was added, then its id (`domain::added_order`), reversed. A stable sort
/// first, so one transaction's lines come out in the reverse of the report's order.
fn newest_first(b: &Budget, mut items: Vec<Contribution>) -> Vec<Contribution> {
    let saved: HashMap<&str, &Transaction> = b.transactions.iter().map(|t| (t.id.as_str(), t)).collect();
    let added = |c: &Contribution| saved.get(c.transaction_id.as_str()).and_then(|t| t.created_at());
    items.sort_by(|x, y| {
        x.date.cmp(&y.date).then_with(|| match (added(x), added(y)) {
            (None, None) => x.transaction_id.cmp(&y.transaction_id),
            (p, q) => p.cmp(&q),
        })
    });
    items.reverse();
    items
}
/// `details_of` newest first, with its total, transaction count and average, and the whole
/// category's total when a selector narrows it.
pub fn drill(b: &Budget, f: &Filter, dimension: &str, key: &str, selector: Option<&spending::LineSelector>) -> Result<Drill, String> {
    let mut items = lines_of(b, f, dimension, key, selector)?;
    let sum = |items: &[Contribution]| items.iter().map(|c| c.amount).sum::<i64>();
    let whole = selector.map(|selector| {
        let whole = sum(&items);
        items.retain(|c| selector.takes(c.subcategory_id.as_deref()));
        whole
    });
    let items = newest_first(b, items);
    let total = sum(&items);
    let transaction_count = items.iter().map(|c| c.transaction_id.as_str()).collect::<HashSet<_>>().len();
    let average = (transaction_count > 0).then(|| figures::round_div(total, transaction_count as i64));
    Ok(Drill { items, total, transaction_count, average, whole })
}
/// The first day of a filter's first and last months, once both are months and in order.
pub(crate) fn span(f: &Filter) -> Result<(NaiveDate, NaiveDate), String> {
    let date = |s: &str| -> Result<NaiveDate, &str> {
        if s.len() != 7 { return Err(tr("Choose valid months.")); }
        let date = NaiveDate::parse_from_str(&format!("{s}-01"), "%Y-%m-%d")
            .map_err(|_| tr("Choose valid months."))?;
        if date.format("%Y-%m").to_string() != s { return Err(tr("Choose valid months.")); }
        Ok(date)
    };
    let (from, to) = (date(&f.from)?, date(&f.to)?);
    if from > to || (to - from).num_days() > 366 * 100 {
        return Err(t!("Choose a range of up to 100 years."));
    }
    Ok((from, to))
}
/// Every month of a filter's range, in order, refused as a report of it would be.
pub(crate) fn months_in(f: &Filter) -> Result<Vec<String>, String> {
    let (mut current, end) = span(f)?;
    let mut months = vec![];
    while current <= end {
        months.push(current.format("%Y-%m").to_string());
        current = current.checked_add_months(Months::new(1)).ok_or_else(|| t!("Invalid date"))?;
    }
    Ok(months)
}
/// The whole report from one pass over the ledger: balances and cash age beside the spending,
/// income and investing each entry is (`spending::Scope`).
pub fn calculate(b: &Budget, f: &Filter) -> Result<Report, String> {
    calculate_on(b, f, None)
}
/// `calculate`, its calendar ending on `today` ("YYYY-MM-DD") and the month it falls in left out
/// of the last-month comparison while it's still going (`reports` with `today`).
pub fn calculate_on(b: &Budget, f: &Filter, today: Option<&str>) -> Result<Report, String> {
    let scope = spending::Scope::new(b, f)?;
    let children = spending::Children::new(b);
    let parents = children.parents();
    let (mut current, end) = span(f)?;
    let include = |id: &str| scope.includes(id);
    let accounts: HashMap<_, _> = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    let mut entries = ledger::transactions(b);
    // Share the chronological ledger with cash aging, and visit each entry only once
    // for period totals and running balances instead of rescanning history each month.
    entries.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
    let mut pending = entries.iter().peekable();
    let mut months = vec![];
    let mut total = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let mut payees: BTreeMap<String, PayeeTotal> = BTreeMap::new();
    let mut payee_transactions: HashMap<String, HashSet<String>> = HashMap::new();
    let mut spending_transactions = HashSet::new();
    let mut days = BTreeMap::new();
    let mut income = 0;
    let mut spending = 0;
    let profits = crate::savings::income_apart(b);
    let mut invested = 0;
    let mut opening_accounts: BTreeMap<_, _> = b
        .accounts
        .iter()
        .filter(|a| include(&a.id))
        .map(|a| (a.id.clone(), a.opening_balance))
        .collect();
    let first = current.format("%Y-%m").to_string();
    while let Some(t) = pending.next_if(|t| t.date[..7] < first[..]) {
        if let Some(n) = opening_accounts.get_mut(&t.account_id) {
            *n += t.amount;
        }
        if let Some(other) = t.transfer_account_id.as_ref() {
            if let Some(n) = opening_accounts.get_mut(other) {
                *n -= t.amount;
            }
        }
    }
    let mut balances = opening_accounts.clone();
    // An investment account's balance is net of what it has borrowed from its broker: that loan
    // is a debt, and the holdings it bought are assets in full.
    let held: Vec<_> = crate::investments::read(b)
        .into_iter()
        .filter(|h| include(&h.account_id) && accounts.get(h.account_id.as_str()).is_some_and(|a| a.in_net_worth()))
        .collect();
    let margin_at = |month: &str| -> BTreeMap<String, i64> {
        held.iter().map(|h| (h.account_id.clone(), crate::investment_stats::margin(h, month))).filter(|(_, owed)| *owed > 0).collect()
    };
    // One short at a month's end (a kind of holding below zero) stays among the assets below
    // zero, as the balance sheet keeps it, rather than counting as a debt.
    let short_at = |month: &str| -> HashSet<String> {
        held.iter().filter(|h| crate::investment_stats::short(h, month)).map(|h| h.account_id.clone()).collect()
    };
    let before = current.checked_sub_months(Months::new(1)).map(|before| before.format("%Y-%m").to_string());
    let opening_margin = before.as_deref().map(margin_at).unwrap_or_default();
    let opening_short = before.as_deref().map(short_at).unwrap_or_default();
    while current <= end {
        let month = current.format("%Y-%m").to_string();
        let mut row = Month {
            month: month.clone(),
            income: 0,
            spending: 0,
            invested: 0,
            deposit_income: 0,
            net_income: 0,
            assets: 0,
            debt: 0,
            net_worth: 0,
            market: 0,
            inflow: 0,
            outflow: 0,
            categories: BTreeMap::new(),
            income_sources: BTreeMap::new(),
            accounts: BTreeMap::new(),
            margin: margin_at(&month),
            subcategories: BTreeMap::new(),
            figures: figures::MonthFigures::default(),
        };
        while let Some(t) = pending.next_if(|t| t.date[..7] <= month[..]) {
            if let Some(n) = balances.get_mut(&t.account_id) {
                *n += t.amount;
                if crate::investments::market_change(t) && accounts[t.account_id.as_str()].in_net_worth() {
                    row.market += t.amount;
                }
            }
            if let Some(other) = t.transfer_account_id.as_ref() {
                if let Some(n) = balances.get_mut(other) {
                    *n -= t.amount;
                }
            }
            // Budget income includes reinvested profit. Cash flow follows the
            // liquid side of a placement or withdrawal and excludes that profit.
            let side = scope.side(t);
            let flow = scope.liquid_flow(t, side.as_ref());
            if flow > 0 {
                row.inflow += flow;
            } else {
                row.outflow -= flow;
            }
            let Some(side) = side else { continue };
            for part in &t.splits {
                let payee_name = ledger::split_payee(t, part);
                let (category, amount) = match scope.part(t, &side, part) {
                    spending::Part::Skipped => continue,
                    spending::Part::Invested(amount) => {
                        row.invested += amount;
                        continue;
                    }
                    spending::Part::Income(amount) => {
                        if profits.contains(ledger::saved_id(t)) { row.deposit_income += amount; }
                        row.income += amount;
                        *row.income_sources.entry(payee_name.to_owned()).or_default() += amount;
                        continue;
                    }
                    spending::Part::Spending { category, amount } => (category, amount),
                };
                *row.categories.entry(category.to_owned()).or_default() += amount;
                row.spending += amount;
                if amount != 0 {
                    let payee = payees.entry(payee_name.to_owned()).or_default();
                    payee.amount += amount;
                    *payee.by_category.entry(category.to_owned()).or_default() += amount;
                    let parent = ledger::saved_id(t).to_owned();
                    payee_transactions.entry(payee_name.to_owned()).or_default().insert(parent.clone());
                    spending_transactions.insert(parent);
                    *days.entry(t.date.clone()).or_default() += amount;
                    if parents.contains(category) {
                        let child = children.index.line_child(&children.lines, t, part).map(|d| d.id.clone());
                        *row.subcategories.entry(category.to_owned()).or_default().entry(child).or_default() += amount;
                    }
                }
            }
        }
        // Accounts opted out of net worth still report their balances, but not as assets or debt.
        // What an account owes on margin is debt, and its balance without that is what it holds.
        let short = short_at(&month);
        let counted = || {
            balances
                .iter()
                .filter(|(id, _)| accounts.get(id.as_str()).is_some_and(|a| a.in_net_worth()))
                .map(|(id, n)| (*n + row.margin.get(id).copied().unwrap_or(0), short.contains(id)))
        };
        let borrowed: i64 = row.margin.values().sum();
        row.assets = counted().filter(|(n, short)| *n > 0 || (*n < 0 && *short)).map(|(n, _)| n).sum();
        row.debt = borrowed - counted().filter(|(n, short)| *n < 0 && !short).map(|(n, _)| n).sum::<i64>();
        row.net_worth = row.assets - row.debt;
        row.accounts = balances.clone();
        row.net_income = row.income - row.spending;
        for (k, v) in &row.categories {
            *total.entry(k.clone()).or_default() += v;
        }
        for (k, v) in &row.income_sources {
            *sources.entry(k.clone()).or_default() += v;
        }
        income += row.income;
        spending += row.spending;
        invested += row.invested;
        months.push(row);
        current = current
            .checked_add_months(Months::new(1))
            .ok_or_else(|| t!("Invalid date"))?;
    }
    let range: Vec<String> = months.iter().map(|m| m.month.clone()).collect();
    let (age_of_money, age_of_money_by_month) = cash_age_history(b, &entries, &accounts, &range, &f.to);
    for (payee, total) in &mut payees {
        total.count = payee_transactions.get(payee).map_or(0, |ids| ids.len() as i64);
        total.average = figures::round_div(total.amount, total.count.max(1));
        // The most spent, the first by id when two tie.
        total.category = total.by_category.iter().filter(|(_, n)| **n > 0).fold(None::<(&String, i64)>, |best, (id, n)| match best {
            Some((_, most)) if most >= *n => best,
            _ => Some((id, *n)),
        }).map(|(id, _)| id.clone());
    }
    let mut report = Report {
        months,
        categories: total,
        income_sources: sources,
        payees,
        days,
        income,
        spending,
        invested,
        transaction_count: spending_transactions.len(),
        age_of_money,
        opening_accounts,
        opening_margin,
        age_of_money_by_month,
        figures: figures::Figures::default(),
        opening_short,
    };
    figures::fill(b, &mut report, today, &children.index);
    Ok(report)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastEvent {
    pub date: String,
    /// In (+) or out (-) of `account_id`, a budget account.
    pub amount: i64,
    pub payee: String,
    pub account_id: String,
    /// The other budget account, for a transfer between two of them.
    pub peer_id: Option<String>,
    pub category_id: Option<String>,
    /// The schedule it comes from; none for a transaction already entered for a later date.
    pub schedule_id: Option<String>,
    /// Money moved to or from an investment account (`investments::invested_accounts`): Reports
    /// counts it as neither spending nor income, so scheduled spending leaves it out too.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub invested: bool,
    /// What Reports count of it as spending, from this account's side (refunds negative): its
    /// parts in a category, and those that need one. Money to or from Unassigned, transfers
    /// between budget accounts and money invested count none. The forecast's everyday spending
    /// is the recent average less this for scheduled events, so nothing counts twice.
    pub spending: i64,
    /// Money out with no category that isn't taken from Unassigned on purpose (`ledger::needs_category`).
    /// An event with neither a category nor this, and no budget account at the other end, is
    /// Unassigned's: income, or money taken from it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub needs_category: bool,
    /// What Reports count of it as income: its parts to Unassigned from outside the budget.
    pub income: i64,
    /// `spending`'s parts in categories, each split in its own (`category_id` is the first's).
    #[serde(skip)]
    pub(crate) by_category: Vec<(String, i64)>,
    /// For a scheduled payment already due: its original due date (the earliest, for several),
    /// while `date` is the first future day the forecast counts it on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    /// How many unentered occurrences it stands for, when more than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// What a certificate or a savings account should pay: expected, with nothing entered or scheduled.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub expected: bool,
}

/// Unentered money already due: a schedule's occurrences or a planned loan's installments on or
/// before today, grouped.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DueNow {
    /// "schedule" or "loan".
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_account_id: Option<String>,
    pub payee: String,
    /// The budget account it moves money in or out of; empty for a loan without a source.
    pub account_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// Signed for `account_id`: all of the occurrences together.
    pub amount: i64,
    /// The first and last original due dates, and how many.
    pub due_date: String,
    pub latest: String,
    pub count: usize,
    /// The first future day the forecast counts it on, when the forecast reaches it. Scheduled
    /// income already due is listed but never counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// A plan's own one-line schedule leg as posting enters it: `enters` of the template's
/// `magnitude` (the residual after a part payment). Any other leg is entered whole.
fn entering(t: &Transaction, enters: i64, magnitude: i64) -> Transaction {
    let mut t = t.clone();
    if enters != magnitude && t.splits.len() <= 1 && t.amount.saturating_abs() == magnitude {
        let sign = t.amount.signum();
        t.amount = sign * enters;
        for s in &mut t.splits {
            s.amount = sign * enters;
        }
    }
    t
}
/// `t` with every amount `n` times over: several unentered occurrences as one.
fn times(t: &Transaction, n: i64) -> Option<Transaction> {
    let mut t = t.clone();
    t.amount = t.amount.checked_mul(n)?;
    for s in &mut t.splits {
        s.amount = s.amount.checked_mul(n)?;
    }
    Some(t)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Forecast {
    /// Each budget account's balance at the end of today.
    pub balances: BTreeMap<String, i64>,
    /// Balances after every forecast event, calculated once for all native clients.
    pub closing_balances: BTreeMap<String, i64>,
    /// Money in and out of budget accounts after today, through the last day asked for:
    /// transactions already entered for later dates, and scheduled ones. In date order. A
    /// scheduled payment already due and not entered is here once, on the first future day, with
    /// its original due date (B02).
    pub events: Vec<ForecastEvent>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub savings_interest: Vec<crate::savings::Estimate>,
    /// What is due today or overdue and not entered, for the chosen accounts: each schedule's and
    /// each planned loan's, grouped, with whether the line counts it on the first future day.
    pub due_now: Vec<DueNow>,
    /// A planned loan couldn't be projected, so its payments are missing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
    /// Certificates and savings accounts that pay into an account closed since: that money is missing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub closed_payouts: Vec<crate::deposits::ClosedPayout>,
    /// Average monthly spending in the three full months before this one.
    pub recent_spending: i64,
    /// What the forecast assumes beyond these events, for the accounts asked for (ahead.rs).
    pub ahead: crate::ahead::Ahead,
    /// The accounts' opening, daily balances, lowest point, month ends and Coming up's running
    /// balance (figures.rs `ForecastFigures`), beside these fields in JSON.
    #[serde(flatten)]
    pub figures: figures::ForecastFigures,
}
#[derive(Default)]
struct ForecastWork {
    occurrences: usize,
    events: usize,
    absolute_total: i128,
}
impl ForecastWork {
    fn occurrence(&mut self) -> Result<(), String> {
        if self.occurrences >= 1_000_000 { return Err(t!("The forecast exceeds 1,000,000 scheduled occurrences.")); }
        self.occurrences += 1;
        Ok(())
    }
    fn event(&mut self, amount: i64) -> Result<(), String> {
        if self.events >= 500_000 { return Err(t!("The forecast exceeds 500,000 events. Choose a shorter range.")); }
        let total = self.absolute_total + i128::from(amount).abs();
        if total > i128::from(MAX_SAFE_TOTAL) { return Err(t!("Forecast totals exceed the safe numeric range.")); }
        self.events += 1;
        self.absolute_total = total;
        Ok(())
    }
}
/// What's known about the months ahead, for a cash forecast.
pub fn forecast(b: &Budget, today: &str, through: &str) -> Result<Forecast, String> {
    forecast_for_accounts(b, today, through, &[])
}
pub fn forecast_for_accounts(b: &Budget, today: &str, through: &str, account_ids: &[String]) -> Result<Forecast, String> {
    project(b, today, through, account_ids, None)
}

/// The calendar consumes the same occurrences as the cash graph, before
/// projection into account events loses the identity of transfers and splits.
pub(crate) fn project(b: &Budget, today: &str, through: &str, account_ids: &[String],
    mut scheduled: Option<&mut Vec<Transaction>>) -> Result<Forecast, String> {
    validate(b)?;
    let day = |s: &str| {
        if !valid_date(s) { return Err(t!("Choose valid dates.")); }
        NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| t!("Choose valid dates."))
    };
    let (start, end) = (day(today)?, day(through)?);
    if end < start || (end - start).num_days() > 366 * 5 {
        return Err(t!("Choose up to five years ahead."));
    }
    let accounts: HashMap<_, _> = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    let on_budget = |id: &str| accounts.get(id).is_some_and(|a| a.in_cash_forecast());
    let mut investing = crate::investments::invested_accounts(b);
    investing.extend(b.accounts.iter().filter(|a| crate::deposits::is_account(a)).map(|a| a.id.as_str()));
    let deposit_profits = crate::savings::interest_and_deposit_ids(b);
    let payment_categories: HashSet<_> = b.categories.iter().filter(|c| c.payment_account().is_some())
        .map(|c| c.id.as_str()).collect();
    let mut balances: BTreeMap<String, i64> = b
        .accounts
        .iter()
        .filter(|a| a.in_cash_forecast())
        .map(|a| (a.id.clone(), a.opening_balance))
        .collect();
    let entries = ledger::transactions(b);
    for t in entries.iter().filter(|t| t.date.as_str() <= today) {
        if let Some(n) = balances.get_mut(&t.account_id) { *n += t.amount; }
        if let Some(n) = t.transfer_account_id.as_ref().and_then(|p| balances.get_mut(p)) { *n -= t.amount; }
    }
    let mut work = ForecastWork { absolute_total: balances.values().map(|n| i128::from(*n).abs()).sum(), ..Default::default() };
    if work.absolute_total > i128::from(MAX_SAFE_TOTAL) { return Err(t!("Forecast balances exceed the safe numeric range.")); }
    // One event for each budget account the money moves in or out of.
    // Complete the last month for income and bill coverage. A known paycheck
    // later in that month must offset an earlier estimated payday even when
    // the requested graph ends between the two dates.
    let coverage_end = crate::calendar::month_end(end).to_string();
    let ids: HashSet<String> = balances.keys().filter(|id| account_ids.is_empty() || account_ids.contains(id)).cloned().collect();
    let mut bills_by_month = HashMap::<String, HashMap<String, i64>>::new();
    let mut income_by_month = HashMap::<String, i64>::new();
    let mut push =
        |events: &mut Vec<ForecastEvent>, work: &mut ForecastWork, t: &Transaction, date: &str, schedule: Option<&str>,
         due: Option<(&str, usize)>| -> Result<(), String> {
            let category = t.splits.iter().find_map(|s| s.category_id.clone());
            // Each side with the sign its account sees: the other side of a transfer sees it reversed.
            let sides = [
                (
                    Some(&t.account_id),
                    1,
                    t.transfer_account_id.as_ref(),
                ),
                (
                    t.transfer_account_id.as_ref(),
                    -1,
                    Some(&t.account_id),
                ),
            ];
            for (account, direction, peer) in sides {
                let Some(account) = account.filter(|a| on_budget(a)) else {
                    continue;
                };
                let amount = t.amount * direction;
                if amount == 0 {
                    continue;
                }
                let invested = peer.is_some_and(|p| investing.contains(p.as_str()));
                // Reports count a line once, from the budget's side, where money crosses its edge.
                let crosses = peer.map_or(true, |p| !on_budget(p));
                let spending = if !crosses || invested { 0 } else {
                    t.splits.iter().map(|p| match ledger::classify(t, p, p.amount * direction) {
                        ledger::Flow::Expense(c) if !payment_categories.contains(c) => -p.amount * direction,
                        ledger::Flow::Uncategorized => -p.amount * direction,
                        _ => 0,
                    }).sum()
                };
                let by_category = if !crosses || invested { vec![] } else {
                    t.splits.iter().filter_map(|p| match ledger::classify(t, p, p.amount * direction) {
                        ledger::Flow::Expense(c) if !payment_categories.contains(c) => Some((c.to_owned(), -p.amount * direction)),
                        _ => None,
                    }).collect()
                };
                let income = if !crosses || invested { 0 } else {
                    t.splits.iter().map(|p| match ledger::classify(t, p, p.amount * direction) {
                        ledger::Flow::Income => p.amount * direction,
                        _ => 0,
                    }).sum()
                };
                // Reports already include all entered income in today's month.
                if income != 0 && !deposit_profits.contains(t.extra.get("parentId").and_then(serde_json::Value::as_str).unwrap_or(&t.id)) && ids.contains(account) && (schedule.is_some() || date[..7] != today[..7]) {
                    let v = income_by_month.entry(date[..7].to_owned()).or_default();
                    *v = v.checked_add(income).ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))?;
                }
                // Include later payments and refunds when deciding what is still due.
                // Current-month entered activity is already in Reports. The separate
                // overdue accumulator uses the original due month, not tomorrow's date.
                if due.is_none() && ids.contains(account) && !by_category.is_empty()
                    && (schedule.is_some() || date[..7] != today[..7]) {
                    let month = bills_by_month.entry(date[..7].to_owned()).or_default();
                    for (id, amount) in &by_category {
                        let total = month.entry(id.clone()).or_default();
                        *total = total.checked_add(*amount).ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))?;
                    }
                }
                if date > through { continue; }
                work.event(amount)?;
                events.push(ForecastEvent {
                    date: date.into(),
                    amount,
                    payee: t.payee.clone(),
                    account_id: account.clone(),
                    peer_id: peer.filter(|p| on_budget(p)).cloned(),
                    category_id: category.clone(),
                    schedule_id: schedule.map(String::from),
                    invested,
                    spending,
                    needs_category: crosses && t.splits.iter().any(|p| ledger::needs_category(b, t, p)),
                    income,
                    by_category,
                    due_date: due.map(|(d, _)| d.to_owned()),
                    count: due.map(|(_, n)| n).filter(|n| *n > 1),
                    expected: false,
                });
            }
            Ok(())
        };
    let whole = b.accounts.iter().filter(|a| a.in_cash_forecast() && !a.archived).all(|a| ids.contains(&a.id));
    let tomorrow = start.succ_opt().ok_or_else(|| t!("Invalid date"))?.to_string();
    let counted = tomorrow.as_str() <= through;
    let mut due_now = vec![];
    let mut overdue_this_month = HashMap::<String, i64>::new();
    let mut events = vec![];
    for t in entries.iter().filter(|t| t.date.as_str() > today && t.date <= coverage_end) {
        push(&mut events, &mut work, t, &t.date, None, None)?;
    }
    // Planned loans: what entered and scheduled payments leave of each installment, and what a
    // plan's own schedule enters for each occurrence (funding.rs).
    let loan = crate::funding::loan_forecast(b, today, through);
    let posted: HashSet<(&str, &str)> = schedules::posted_occurrences(b).collect();
    for s in schedules::read(b)?.into_iter().filter(|s| !s.paused) {
        // A scheduled split with transfers moves money in legs, like an entered one.
        let one = Budget {
            accounts: b.accounts.clone(),
            transactions: vec![s.transaction.clone()],
            ..Budget::default()
        };
        let legs: Vec<Transaction> = ledger::transactions(&one)
            .into_iter()
            .map(Cow::into_owned)
            .collect();
        let mut next_date = s.next_date.clone();
        let mut count = 0;
        let magnitude = s.transaction.amount.saturating_abs();
        // Unentered occurrences already due: (earliest, latest, how many, what they enter, and
        // whether each enters the whole template).
        let mut current_due = 0_i64;
        let mut overdue: Option<(String, String, usize, i64, bool)> = None;
        while let Some(due) = next_date {
            if due > coverage_end {
                break;
            }
            count += 1;
            work.occurrence()?;
            if count > 10_000 {
                return Err(t!("A schedule repeats too often to forecast."));
            }
            // A plan's own schedule enters what payments leave of the occurrence, as posting
            // does; nothing once they cover it. Any other occurrence is the template.
            let enters = loan.posts.get(&(s.id.clone(), due.clone())).copied();
            let enters_whole = enters.is_none_or(|n| n == magnitude);
            let enters = enters.unwrap_or(magnitude);
            if posted.contains(&(s.id.as_str(), due.as_str())) {
                // Entered already, before the schedule moved on: the entry is the cash flow.
            } else if !enters_whole && enters == 0 {
                // Covered already: nothing more to enter.
            } else if due.as_str() > today {
                if let Some(rows) = scheduled.as_deref_mut().filter(|_| due.as_str() <= through) {
                    rows.push(entering(&schedules::occurrence(&s, &due, &due), enters, magnitude));
                }
                for leg in &legs {
                    let leg = entering(leg, enters, magnitude);
                    push(&mut events, &mut work, &leg, &due, Some(&s.id), None)?;
                }
            } else {
                if due.get(..7) == today.get(..7) {
                    current_due = current_due.checked_add(enters)
                        .ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))?;
                }
                overdue = Some(match overdue {
                    Some((earliest, _, n, total, whole)) => (earliest, due.clone(), n + 1, total.saturating_add(enters), whole && enters_whole),
                    None => (due.clone(), due.clone(), 1, enters, enters_whole),
                });
            }
            next_date = schedules::next(&due, &s.anchor_date, &s.frequency)?;
        }
        // Still owed: an outflow counts once, on the first future day, never before today's
        // actual balance; income already due is listed but not counted (B02).
        if let Some((earliest, latest, n, total, whole)) = overdue {
            let template = &s.transaction;
            // Either register can own the transfer. An overdue credit on a card
            // still draws from checking. Money that comes in overall is income, even when part of
            // it moves on to another account: listed, never counted before it arrives.
            let (mut net, mut leaves) = (0i128, false);
            for (_, amount, _) in legs.iter().flat_map(ledger::postings).filter(|(id, ..)| on_budget(id)) {
                net += i128::from(amount);
                leaves |= amount < 0;
            }
            let count_it = counted && leaves && net <= 0;
            if count_it {
                if let Some(rows) = scheduled.as_deref_mut() {
                    let occurrence = schedules::occurrence(&s, &earliest, &tomorrow);
                    rows.push(if whole {
                        times(&occurrence, n as i64).ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))?
                    } else { entering(&occurrence, total, magnitude) });
                }
                for leg in &legs {
                    let leg = if whole {
                        times(leg, n as i64).ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))?
                    } else {
                        entering(leg, total, magnitude)
                    };
                    let start = events.len();
                    push(&mut events, &mut work, &leg, &tomorrow, Some(&s.id), Some((&earliest, n)))?;
                    // One cash event can cover several months. Only this month's occurrences
                    // offset this month's bill. Whole templates scale by count, partial loan
                    // payments have one line and scale by their actual remaining amounts.
                    if total > 0 && current_due > 0 {
                        for event in &events[start..] {
                            if !ids.contains(&event.account_id) { continue; }
                            for (id, amount) in &event.by_category {
                                let part = i128::from(*amount) * i128::from(current_due) / i128::from(total);
                                *overdue_this_month.entry(id.clone()).or_default() += part as i64;
                            }
                        }
                    }
                }
            }
            // Show the parent once when selected, otherwise aggregate its selected
            // transfer legs by receiving account (including repeated split peers).
            let mut selected = BTreeMap::<&str, i64>::new();
            if ids.contains(&template.account_id) {
                selected.insert(&template.account_id, template.amount);
            } else {
                for leg in &legs {
                    if let Some(peer) = leg.transfer_account_id.as_deref().filter(|id| ids.contains(*id)) {
                        *selected.entry(peer).or_default() -= leg.amount;
                    }
                }
            }
            for (account_id, amount) in selected {
                let amount = if whole {
                    amount.checked_mul(n as i64).ok_or_else(|| t!("Forecast totals exceed the safe numeric range."))?
                } else { total * amount.signum() };
                due_now.push(DueNow {
                    kind: "schedule",
                    schedule_id: Some(s.id.clone()),
                    loan_account_id: None,
                    payee: template.payee.clone(),
                    account_id: account_id.to_owned(),
                    category_id: (account_id == template.account_id)
                        .then(|| template.splits.iter().find_map(|p| p.category_id.clone())).flatten(),
                    amount,
                    due_date: earliest.clone(),
                    latest: latest.clone(),
                    count: n,
                    date: count_it.then(|| tomorrow.clone()),
                });
            }
        }
    }
    for e in crate::deposits::forecast_events(b,today,through,&events)? {
        work.event(e.amount)?;
        events.push(e);
    }
    let savings_interest = crate::savings::project(b, today, through, &balances, &events)?;
    for payment in savings_interest.iter().filter(|e| e.offsets_income && ids.contains(&e.destination)) {
        if let Some(n) = income_by_month.get_mut(&payment.date[..7]) { *n -= payment.amount; }
    }
    for payment in savings_interest.iter().filter(|e| !e.covered) {
        work.event(payment.amount)?;
        events.push(payment.event(b));
    }
    let incomplete = loan.incomplete;
    let mut closed_payouts = vec![];
    if whole {
        closed_payouts = crate::deposits::closed_payouts(b, today, through)?;
        closed_payouts.extend(crate::savings::closed_payouts(b, today, through)?);
    }
    let loans: Vec<_> = loan.payments.into_iter()
        .filter(|p| p.source_account_id.as_ref().map_or(whole, |a| ids.contains(a)))
        .collect();
    for p in loans.iter().filter(|p| p.due_date.as_str() <= today) {
        due_now.push(DueNow {
            kind: "loan",
            schedule_id: None,
            loan_account_id: Some(p.loan_account_id.clone()),
            payee: b.accounts.iter().find(|a| a.id == p.loan_account_id).map(|a| a.name.clone()).unwrap_or_default(),
            account_id: p.source_account_id.clone().unwrap_or_default(),
            category_id: p.category_id.clone(),
            amount: -p.amount,
            due_date: p.due_date.clone(),
            latest: p.latest.clone(),
            count: p.count,
            date: (p.date.as_str() <= through).then(|| p.date.clone()),
        });
    }
    due_now.sort_by(|a, b| (&a.due_date, a.kind, &a.schedule_id, &a.loan_account_id).cmp(&(&b.due_date, b.kind, &b.schedule_id, &b.loan_account_id)));
    events.sort_by(|a, b| a.date.cmp(&b.date).then(b.amount.cmp(&a.amount)));
    let month = start.with_day(1).ok_or_else(|| t!("Invalid date"))?;
    let shift = |n: u32| {
        month
            .checked_sub_months(Months::new(n))
            .map(|d| d.format("%Y-%m").to_string())
            .ok_or_else(|| t!("Invalid date"))
    };
    // The three full months before this one, then this one.
    let recent = calculate(
        b,
        &Filter {
            from: shift(3)?,
            to: shift(0)?,
            account_ids: account_ids.to_vec(),
            category_ids: vec![],
        },
    )?;
    let ahead = crate::ahead::ahead(b, &crate::ahead::Known {
        today: start,
        through: end,
        ids: &ids,
        events: &events,
        overdue_this_month: &overdue_this_month,
        income_by_month: &income_by_month,
        bills_by_month: &bills_by_month,
        months: &recent.months,
        entries: &entries,
        loans: &loans,
    })?;
    let mut closing_balances = balances.clone();
    for event in &events {
        // Each transfer already has an event for each account side.
        if let Some(balance) = closing_balances.get_mut(&event.account_id) {
            *balance = balance.checked_add(event.amount).ok_or_else(|| t!("Forecast balance exceeds the supported range."))?;
        }
    }
    let figures = figures::forecast(&balances, &ids, &events, &ahead, start, end);
    Ok(Forecast {
        balances,
        closing_balances,
        savings_interest,
        events,
        due_now,
        incomplete,
        recent_spending: recent.months[..3].iter().map(|m| m.spending).sum::<i64>() / 3,
        ahead,
        figures,
        closed_payouts,
    })
}
#[cfg(test)]
fn cash_age(b: &Budget, through: &str) -> Option<i64> {
    let mut entries = ledger::transactions(b);
    entries.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
    let accounts = b.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
    cash_age_history(b, &entries, &accounts, &[], through).0
}
// Cash FIFO, average age of the last ten original transactions with a net cash outflow.
// Split expenses, refunds, and transfer legs are one cash movement for their parent.
// As in YNAB, each outflow keeps its exact age and the ages are summed and divided by ten,
// even before there are ten, then rounded to the nearest day.
// It is an estimate
// when the ages of opening balances are unknown; use the first recorded date.
// Returns the value through `through` and the value at the end of each of `months`,
// all from one pass over the transactions.
fn cash_age_history(
    b: &Budget,
    tx: &[Cow<'_, Transaction>],
    accounts: &HashMap<&str, &Account>,
    months: &[String],
    through: &str,
) -> (Option<i64>, BTreeMap<String, Option<i64>>) {
    let mut history: BTreeMap<String, Option<i64>> =
        months.iter().map(|m| (m.clone(), None)).collect();
    let mut pending = months.iter().peekable();
    let current =
        |ages: &VecDeque<f64>| (!ages.is_empty()).then(|| (ages.iter().sum::<f64>() / 10.0).round() as i64);
    let cash = |id: &str| {
        accounts
            .get(id)
            .is_some_and(|a| a.on_budget() && a.kind == AccountKind::Cash)
    };
    let Some(first) = tx
        .first()
        .and_then(|t| NaiveDate::parse_from_str(&t.date, "%Y-%m-%d").ok())
    else {
        return (None, history);
    };
    let mut lots: VecDeque<(NaiveDate, i64)> = VecDeque::new();
    let opening: i64 = b
        .accounts
        .iter()
        .filter(|a| cash(&a.id))
        .map(|a| a.opening_balance.max(0))
        .sum();
    if opening > 0 {
        lots.push_back((first, opening));
    }
    let mut ages: VecDeque<f64> = VecDeque::new();
    let mut deficit = 0i64;
    let mut events = BTreeMap::<(&str, &str), i64>::new();
    for t in tx.iter().filter(|t| &t.date[..7] <= through) {
        let mut amount = if cash(&t.account_id) { t.amount } else { 0 };
        if let Some(peer) = &t.transfer_account_id {
            if cash(peer) { amount -= t.amount; }
        }
        if amount == 0 { continue; }
        let parent = ledger::saved_id(t);
        *events.entry((t.date.as_str(), parent)).or_default() += amount;
    }
    for ((date, _), n) in events {
        // Months that ended before this transaction keep the value reached so far.
        while let Some(m) = pending.next_if(|m| m.as_str() < &date[..7]) {
            history.insert(m.clone(), current(&ages));
        }
        let Ok(d) = NaiveDate::parse_from_str(date, "%Y-%m-%d") else {
            return (None, history);
        };
        if n > 0 {
            let repayment = n.min(deficit);
            deficit -= repayment;
            if n > repayment {
                lots.push_back((d, n - repayment));
            }
        }
        if n < 0 {
            let mut remaining = -n;
            let mut weight = 0i128;
            while remaining > 0 {
                let Some((date, available)) = lots.front_mut() else {
                    break;
                };
                let take = remaining.min(*available);
                weight += take as i128 * (d - *date).num_days() as i128;
                *available -= take;
                remaining -= take;
                if *available == 0 {
                    lots.pop_front();
                }
            }
            if remaining > 0 {
                deficit += remaining;
                ages.clear();
                continue;
            }
            ages.push_back(weight as f64 / (-n) as f64);
            if ages.len() > 10 {
                ages.pop_front();
            }
        }
    }
    let last = current(&ages);
    for m in pending {
        history.insert(m.clone(), last);
    }
    (last, history)
}
pub fn csv(budget: &Budget, report: &Report) -> Result<String, String> {
    // Two blocks with different columns in one file.
    let mut w = csv::WriterBuilder::new().flexible(true).from_writer(vec![]);
    w.write_record([
        "Month",
        "Income",
        "Spending",
        "Invested",
        "Net income",
        "Assets",
        "Debt",
        "Net worth",
    ])
    .map_err(|e| e.to_string())?;
    let money = crate::domain::decimal;
    for m in &report.months {
        w.write_record([
            m.month.clone(),
            money(m.income),
            money(m.spending),
            money(m.invested),
            money(m.net_income),
            money(m.assets),
            money(m.debt),
            money(m.net_worth),
        ])
        .map_err(|e| e.to_string())?;
    }
    // Second block, long format: one row per month and category or income source.
    let names: HashMap<&str, &str> = budget
        .categories
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    w.write_record([""; 4]).map_err(|e| e.to_string())?;
    w.write_record(["Month", "Type", "Name", "Amount"])
        .map_err(|e| e.to_string())?;
    for m in &report.months {
        for (id, n) in &m.categories {
            let name = if id == ledger::UNCATEGORIZED_CATEGORY { "Needs a category" }
                else { names.get(id.as_str()).copied().unwrap_or(id) };
            w.write_record([m.month.as_str(), "Spending", name, &money(*n)])
                .map_err(|e| e.to_string())?;
        }
        for (payee, n) in &m.income_sources {
            let name = if payee.is_empty() { "No payee" } else { payee };
            w.write_record([m.month.as_str(), "Income", name, &money(*n)])
                .map_err(|e| e.to_string())?;
        }
    }
    String::from_utf8(w.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::tests::*;
    fn october(categories: &[&str]) -> Filter {
        Filter {
            from: "2026-10".into(), to: "2026-10".into(), account_ids: vec![],
            category_ids: categories.iter().map(|c| (*c).into()).collect(),
        }
    }
    #[test]
    fn reports_require_canonical_months_and_bound_the_selected_history_size() {
        for invalid in ["2026-1", "2026-13", " 2026-01", "2026-01-01", "é2026-1", "+10000-01"] {
            for from in [false, true] {
                let mut filter = october(&[]);
                if from { filter.from = invalid.into(); } else { filter.to = invalid.into(); }
                assert!(calculate(&sample(), &filter).is_err(), "{invalid}");
            }
        }
        let mut b = sample();
        for n in 0..1700 {
            b.categories.push(Category { id: format!("extra-{n}"), name: format!("Extra {n}"), group: "Extra".into(),
                target: 0, extra: Default::default() });
        }
        let mut filter = Filter { from: "1927-01".into(), to: "2026-12".into(), account_ids: vec![], category_ids: vec![] };
        assert!(calculate(&b, &filter).err().unwrap().contains("supported history size"));
        filter.category_ids = vec!["food".into()];
        filter.account_ids = vec!["cash".into()];
        assert_eq!(calculate(&b, &filter).unwrap().months.len(), 1200, "selected counts bound actual report rows");
    }
    #[test]
    fn forecast_limits_are_global_and_checked_before_the_next_output_event() {
        let mut work = ForecastWork { occurrences: 999_999, events: 499_999, absolute_total: 0 };
        work.occurrence().unwrap();
        assert!(work.occurrence().unwrap_err().contains("scheduled occurrences"));
        work.event(1).unwrap();
        assert!(work.event(1).unwrap_err().contains("500,000 events"));
        assert_eq!((work.events, work.absolute_total), (500_000, 1));
        let mut work = ForecastWork { absolute_total: i128::from(MAX_SAFE_TOTAL) - 1, ..Default::default() };
        work.event(-1).unwrap();
        assert!(work.event(1).unwrap_err().contains("safe numeric range"));
        assert_eq!(work.events, 1, "the rejected event is not included");
    }
    #[test]
    fn forecasts_reject_noncanonical_dates_and_cumulative_scheduled_amount_overflow() {
        for invalid in ["1-1-1", "2026-1-1", "+10000-01-01", "2026-02-30", "é2026-01"] {
            assert!(forecast(&sample(), invalid, "2027-01-01").is_err());
            assert!(forecast(&sample(), "2026-01-01", invalid).is_err());
        }
        let mut b = sample();
        let mut plans = vec![];
        for n in 0..6 {
            let mut t = purchase();
            t.account_id = "cash".into(); t.amount = -1_000_000_000_000; t.splits[0].amount = t.amount;
            plans.push(schedules::Schedule { extra: Default::default(), id: format!("large-{n}"), next_date: Some("2026-01-02".into()),
                anchor_date: "2026-01-02".into(), frequency: "daily".into(), paused: false, transaction: t });
        }
        b.extra.insert("schedules".into(), serde_json::json!(plans));
        validate(&b).unwrap();
        assert!(forecast(&b, "2026-01-01", "2030-12-31").err().unwrap().contains("safe numeric range"));
    }
    #[test]
    fn missing_categories_are_expenses_but_intentional_rta_is_signed_income() {
        for account in ["cash", "card"] {
            let mut b = sample();
            let mut missing = purchase();
            missing.account_id = account.into();
            missing.splits[0].category_id = None;
            b.transactions.push(missing.clone());
            let mut income = missing.clone();
            income.id = "salary".into(); income.payee = "Employer".into();
            income.amount = 10_000; income.splits[0].amount = 10_000;
            b.transactions.push(income);
            let mut correction = missing.clone();
            correction.id = "correction".into(); correction.payee = "Correction".into();
            correction.amount = -2000; correction.splits[0].amount = -2000;
            correction.splits[0].extra.insert("unassigned".into(), serde_json::json!(true));
            b.transactions.push(correction);
            let mut refund = purchase();
            refund.id = "refund".into(); refund.account_id = account.into();
            refund.amount = 500; refund.splits[0].amount = 500;
            b.transactions.push(refund);
            let r = calculate(&b, &october(&[])).unwrap();
            assert_eq!((r.income, r.spending, r.transaction_count), (8000, 4500, 2));
            assert_eq!(r.categories[ledger::UNCATEGORIZED_CATEGORY], 5000);
            assert_eq!(r.categories["food"], -500);
            assert_eq!(r.income_sources["Correction"], -2000);
            assert_eq!(crate::domain::calculate(&b, "2026-10").unwrap().income, 8000);
            let filtered = calculate(&b, &october(&["food"])).unwrap();
            assert_eq!((filtered.income, filtered.spending, filtered.transaction_count), (8000, -500, 1));
            // Cash flow under categories: their spending and refunds, and all of the income.
            assert_eq!((filtered.months[0].inflow, filtered.months[0].outflow), (10_500, 2000), "income stays in cash flow, as in income");
            let missing_only = calculate(&b, &october(&[ledger::UNCATEGORIZED_CATEGORY])).unwrap();
            assert_eq!((missing_only.income, missing_only.spending, missing_only.transaction_count), (8000, 5000, 1));
            assert_eq!((missing_only.months[0].inflow, missing_only.months[0].outflow), (10_000, 7000));
            assert!(csv(&b, &missing_only).unwrap().contains("2026-10,Spending,Needs a category,50.00"));
        }
    }
    #[test]
    fn leaving_out_a_category_keeps_income_in_money_in() {
        // Reports remember the categories left out (stock purchases, say): every other category
        // is then sent, and Money in must still hold the salary, as Income does beside it.
        let mut b = sample();
        b.categories.push(Category { id: "stocks".into(), name: "Stock purchases".into(), group: "Investing".into(),
            target: 0, extra: Default::default() });
        let entry = |id: &str, amount: i64, category: Option<&str>| {
            let mut t = purchase();
            t.id = id.into(); t.account_id = "cash".into(); t.payee = id.into(); t.amount = amount;
            t.splits[0].amount = amount; t.splits[0].category_id = category.map(Into::into);
            t
        };
        b.transactions.extend([entry("salary", 300_000, None), entry("groceries", -20_000, Some("food")),
            entry("shares", -50_000, Some("stocks")), entry("missing", -1000, None)]);
        // Split income: part to Unassigned, part a refund to groceries.
        let mut mixed = entry("mixed", 12_000, None);
        mixed.splits = serde_json::from_value(serde_json::json!([
            {"categoryId": null, "amount": 10_000}, {"categoryId": "food", "amount": 2000}
        ])).unwrap();
        b.transactions.push(mixed);
        let all = calculate(&b, &october(&[])).unwrap();
        assert_eq!((all.months[0].inflow, all.months[0].outflow, all.income), (312_000, 71_000, 310_000));
        let every_category_but_stocks: Vec<&str> = b.categories.iter().map(|c| c.id.as_str())
            .filter(|id| *id != "stocks").chain([ledger::UNCATEGORIZED_CATEGORY]).collect();
        let narrowed = calculate(&b, &october(&every_category_but_stocks)).unwrap();
        assert_eq!((narrowed.months[0].inflow, narrowed.months[0].outflow), (312_000, 21_000), "only the left-out spending goes");
        assert_eq!((narrowed.income, narrowed.spending), (all.income, all.spending - 50_000));
        let groceries_only = calculate(&b, &october(&["food"])).unwrap();
        assert_eq!((groceries_only.months[0].inflow, groceries_only.months[0].outflow), (312_000, 20_000));
    }
    #[test]
    fn imported_starting_balances_only_initialize_balances_until_edited() {
        for (account, amount) in [("cash", 5000), ("card", -5000)] {
            let mut b = sample();
            let mut t = purchase(); t.account_id = account.into(); t.amount = amount;
            t.splits[0].amount = amount; t.splits[0].category_id = None;
            t.splits[0].extra.insert("unassigned".into(), serde_json::json!(true));
            t.payee = "Starting Balance".into();
            t.extra.insert("startingBalance".into(), serde_json::json!(true));
            b.transactions.push(t);
            let opening = calculate(&b, &october(&[])).unwrap();
            assert_eq!((opening.income, opening.spending, opening.months[0].inflow, opening.months[0].outflow), (0, 0, 0, 0));
            assert_eq!(opening.months[0].accounts[account], b.accounts.iter().find(|a| a.id == account).unwrap().opening_balance + amount);
            assert_eq!(crate::domain::calculate(&b, "2026-10").unwrap().income, 0);
            b.transactions[0].payee = "Edited payee".into();
            assert_eq!(calculate(&b, &october(&[])).unwrap().income, amount);
            b.transactions[0].payee = "Starting Balance".into();
            b.transactions[0].splits[0].extra.insert("unassigned".into(), serde_json::json!(false));
            let cleared = calculate(&b, &october(&[])).unwrap();
            assert_eq!((cleared.income, cleared.spending), (amount.max(0), (-amount).max(0)));
            b.transactions[0].splits[0].category_id = Some("food".into());
            let categorized = calculate(&b, &october(&[])).unwrap();
            assert_eq!((categorized.income, categorized.spending), (0, -amount));
        }
    }
    #[test]
    fn split_payees_count_saved_transactions_once_across_parts_and_transfer_legs() {
        let mut b = sample();
        let mut tracking = b.accounts[0].clone();
        tracking.id = "invest".into(); tracking.kind = AccountKind::Tracking;
        b.accounts.push(tracking);
        let mut ordinary = purchase(); ordinary.account_id = "cash".into();
        ordinary.payee = "Combined".into();
        ordinary.splits = serde_json::from_value(serde_json::json!([
            {"categoryId":"food","amount":-1000,"payee":"Shop"},
            {"categoryId":"food","amount":-2000,"payee":"Shop"},
            {"categoryId":"food","amount":-2000,"payee":"Other"}
        ])).unwrap();
        b.transactions.push(ordinary.clone());
        let mut mixed = ordinary; mixed.id = "mixed".into();
        mixed.splits = serde_json::from_value(serde_json::json!([
            {"categoryId":"food","amount":-2000,"payee":"Shop"},
            {"categoryId":"food","amount":-3000,"payee":"Shop","transferAccountId":"invest"}
        ])).unwrap();
        b.transactions.push(mixed);
        let r = calculate(&b, &october(&[])).unwrap();
        assert_eq!((r.spending, r.transaction_count), (10_000, 2));
        assert_eq!((r.payees["Shop"].amount, r.payees["Shop"].count), (8000, 2));
        assert!(r.payees["Shop"].category.is_some());
        assert_eq!((r.payees["Other"].amount, r.payees["Other"].count), (2000, 1));
        assert!(!r.payees.contains_key("Combined"));
        assert_eq!(r.days["2026-10-15"], 10_000);
        assert_eq!(serde_json::to_value(&r).unwrap()["transactionCount"], 2);
        // Retained provider metadata cannot make an ordinary saved transaction
        // impersonate another saved parent in counts or payee averages.
        b.transactions[0].extra.insert("parentId".into(), serde_json::json!("mixed"));
        let with_metadata = calculate(&b, &october(&[])).unwrap();
        assert_eq!(serde_json::to_value(&with_metadata).unwrap(), serde_json::to_value(&r).unwrap());
    }
    #[test]
    fn drilldowns_sum_to_visible_totals_and_open_original_records_across_split_transfers() {
        let mut b = sample();
        let mut tracking = b.accounts[0].clone();
        tracking.id = "invest".into(); tracking.kind = AccountKind::Tracking;
        b.accounts.push(tracking);
        let mut mixed = purchase(); mixed.account_id = "cash".into(); mixed.id = "mixed".into();
        mixed.splits = serde_json::from_value(serde_json::json!([
            {"categoryId":"food","amount":-2000,"payee":"Shop","memo":"Groceries"},
            {"categoryId":"food","amount":-1000,"payee":"Shop","transferAccountId":"invest"},
            {"categoryId":null,"amount":-2000,"transferAccountId":"card"}
        ])).unwrap();
        b.transactions.push(mixed);
        let mut refund = purchase(); refund.id = "refund".into(); refund.account_id = "cash".into();
        refund.amount = 500; refund.splits[0].amount = 500; refund.payee = "Shop".into();
        // Provider metadata must not redirect a saved record's drilldown identity.
        refund.extra.insert("parentId".into(), serde_json::json!("different-record"));
        b.transactions.push(refund);
        let mut rta = purchase(); rta.id = "correction".into(); rta.account_id = "cash".into();
        rta.splits[0].category_id = None; rta.splits[0].extra.insert("unassigned".into(), serde_json::json!(true));
        b.transactions.push(rta);
        let mut f = october(&["food"]); f.account_ids = vec!["cash".into()];
        let totals = calculate(&b, &f).unwrap();
        for (dimension, key, expected) in [("category", "food", totals.categories["food"]),
            ("payee", "Shop", totals.payees["Shop"].amount), ("day", "2026-10-15", totals.days["2026-10-15"])] {
            let rows = details(&b, &f, dimension, key).unwrap();
            assert_eq!(rows.iter().map(|r| r.amount).sum::<i64>(), expected);
            assert_eq!(rows.len(), 3, "internal card payment and RTA correction do not become spending rows");
            assert!(rows.iter().all(|r| r.account_id == "cash"));
            assert_eq!(rows.iter().filter(|r| r.transaction_id == "mixed").count(), 2);
            assert_eq!(rows.iter().find(|r| r.transaction_id == "refund").unwrap().amount, -500);
            assert!(rows.iter().any(|r| r.memo == "Groceries"));
        }
        f.account_ids = vec!["card".into()];
        assert!(details(&b, &f, "category", "food").unwrap().is_empty());
        assert!(details(&b, &f, "unsupported", "food").is_err());
    }
    #[test]
    fn a_drill_lists_its_lines_newest_first_as_the_register_does() {
        let mut b = sample();
        for (id, date, added) in [("b", "2026-10-15", None), ("a", "2026-10-15", None), ("late", "2026-10-15", Some("2026-10-15T09:00:00Z")),
            ("early", "2026-10-15", Some("2026-10-15T08:00:00Z")), ("first", "2026-10-02", Some("2026-10-20T00:00:00Z"))] {
            let mut t = purchase();
            (t.id, t.date, t.account_id) = (id.into(), date.into(), "cash".into());
            if let Some(at) = added {
                t.extra.insert("createdAt".into(), serde_json::json!(at));
            }
            b.transactions.push(t);
        }
        let mut split = purchase();
        (split.id, split.date, split.account_id, split.amount) = ("split".into(), "2026-10-20".into(), "cash".into(), -3_000);
        split.splits = serde_json::from_value(serde_json::json!([
            {"categoryId": "food", "amount": -1_000, "memo": "one"}, {"categoryId": "food", "amount": -2_000, "memo": "two"}
        ])).unwrap();
        b.transactions.push(split);
        let keys = |items: &[Contribution]| items.iter().map(|c| c.line_key.clone()).collect::<Vec<_>>();
        // By date, then when each was added (one without a time is older), then by id, newest first;
        // a split's lines in the reverse of the report's order.
        let drilled = drill(&b, &october(&[]), "category", "food", None).unwrap();
        assert_eq!(keys(&drilled.items), ["split:1", "split:0", "late:0", "early:0", "b:0", "a:0", "first:0"]);
        // The lines themselves stay in the report's order.
        assert_eq!(keys(&details(&b, &october(&[]), "category", "food").unwrap()), ["first:0", "a:0", "b:0", "early:0", "late:0", "split:0", "split:1"]);
    }
    #[test]
    fn drilldown_tracking_origin_uses_budget_side_amount_and_account() {
        let mut b = sample(); let mut tracking = b.accounts[0].clone();
        tracking.id = "invest".into(); tracking.kind = AccountKind::Tracking;
        b.accounts.push(tracking);
        let mut t = purchase(); t.account_id = "invest".into(); t.amount = 5000; t.splits[0].amount = 5000;
        t.transfer_account_id = Some("cash".into()); t.transfer_status = Some(Cleared::Cleared);
        b.transactions.push(t);
        let rows = details(&b, &october(&[]), "category", "food").unwrap();
        assert_eq!((rows[0].account_id.as_str(), rows[0].amount), ("cash", 5000));
    }
    #[test]
    fn ordinary_split_income_uses_each_parts_payee_even_with_an_expense_filter() {
        let mut b = sample(); let mut t = purchase();
        t.amount = 5000; t.payee = "Combined".into();
        t.splits = serde_json::from_value(serde_json::json!([
            {"categoryId":null,"amount":2000,"payee":"Employer A"},
            {"categoryId":null,"amount":3000,"payee":"Employer B"}
        ])).unwrap();
        b.transactions.push(t);
        let r = calculate(&b, &october(&["food"])).unwrap();
        assert_eq!((r.income, r.spending, r.transaction_count), (5000, 0, 0));
        assert_eq!(r.income_sources["Employer A"], 2000);
        assert_eq!(r.income_sources["Employer B"], 3000);
        assert!(!r.income_sources.contains_key("Combined"));
    }
    #[test]
    fn tracking_transfers_classify_the_amount_from_the_budget_side() {
        let mut b = sample(); let mut tracking = b.accounts[0].clone();
        tracking.id = "invest".into(); tracking.kind = AccountKind::Tracking;
        b.accounts.push(tracking);
        let mut t = purchase(); t.account_id = "invest".into(); t.amount = 5000;
        t.transfer_account_id = Some("cash".into()); t.transfer_status = Some(Cleared::Cleared);
        t.splits[0].category_id = None;
        t.splits[0].amount = 5000;
        b.transactions.push(t);
        let unknown = calculate(&b, &october(&[])).unwrap();
        assert_eq!((unknown.income, unknown.spending), (0, 5000));
        assert_eq!(unknown.categories[ledger::UNCATEGORIZED_CATEGORY], 5000);
        assert_eq!(crate::domain::calculate(&b, "2026-10").unwrap().income, 0);
        b.transactions[0].splits[0].extra.insert("unassigned".into(), serde_json::json!(true));
        let intentional = calculate(&b, &october(&[])).unwrap();
        assert_eq!((intentional.income, intentional.spending), (-5000, 0));
        assert_eq!(crate::domain::calculate(&b, "2026-10").unwrap().income, -5000);
    }
    /// October with money moved between the budget and accounts off it: into one typed as an
    /// investment (with a category), into one with valued holdings but no type (with none),
    /// into a plain tracking account, back out of the investment one to be assigned, and a
    /// split whose second part goes into a retirement account; then into an other asset, into
    /// one YNAB typed as an other asset, and into a property. Beside them, a card purchase.
    fn investing() -> Budget {
        let mut b = sample();
        b.categories.push(Category { extra: Default::default(), id: "saving".into(), name: "Saving".into(), group: "Goals".into(), target: 0 });
        let off = |id: &str, kind: Option<&str>| Account {
            extra: kind.map(|kind| serde_json::Map::from_iter([("accountType".to_string(), serde_json::json!(kind))])).unwrap_or_default(),
            id: id.into(),
            name: id.into(),
            kind: AccountKind::Tracking,
            opening_balance: 0,
            archived: false,
        };
        let mut imported = off("imported", None);
        imported.extra.insert("source".into(), serde_json::json!({"id": "ynab-account", "type": "otherAsset", "on_budget": false}));
        b.accounts.extend([off("broker", Some("investment")), off("fund", None), off("house", None), off("pension", Some("retirement"))]);
        b.accounts.extend([off("asset", Some("otherAsset")), imported, off("flat", Some("property"))]);
        b.extra.insert("investments".into(), serde_json::json!([{
            "accountId": "fund", "source": "manual", "sourceAccount": "", "asOf": "2026-10-01", "currency": "USD", "rate": "1",
            "total": 10_000, "positions": [], "cash": [], "values": [["2026-10-01", 10_000]], "syncedAt": ""
        }]));
        let moved = |id: &str, date: &str, from: &str, to: &str, payee: &str, amount: i64, category: Option<&str>| {
            let mut t = purchase();
            t.id = id.into();
            t.date = date.into();
            t.account_id = from.into();
            t.payee = payee.into();
            t.amount = amount;
            t.transfer_account_id = Some(to.into());
            t.transfer_status = Some(Cleared::Cleared);
            t.splits[0].amount = amount;
            t.splits[0].category_id = category.map(Into::into);
            t
        };
        b.transactions.push(purchase());
        b.transactions.push(moved("to-broker", "2026-10-05", "cash", "broker", "Broker", -20_000, Some("saving")));
        b.transactions.push(moved("to-fund", "2026-10-06", "cash", "fund", "Fund", -10_000, None));
        b.transactions.push(moved("to-house", "2026-10-07", "cash", "house", "House", -5_000, Some("saving")));
        // Recorded in the broker account: 30.00 left it for the budget, to be assigned.
        let mut back = moved("from-broker", "2026-10-08", "broker", "cash", "Broker", -3_000, None);
        back.splits[0].extra.insert("unassigned".into(), serde_json::json!(true));
        b.transactions.push(back);
        let mut split = purchase();
        split.id = "split".into();
        split.date = "2026-10-09".into();
        split.account_id = "cash".into();
        split.payee = "Payday moves".into();
        split.amount = -12_000;
        split.splits = serde_json::from_value(serde_json::json!([
            {"categoryId": "food", "amount": -4_000},
            {"categoryId": null, "amount": -8_000, "transferAccountId": "pension", "transferStatus": "cleared", "unassigned": true}
        ])).unwrap();
        b.transactions.push(split);
        b.transactions.push(moved("to-asset", "2026-10-10", "cash", "asset", "Asset", -2_000, Some("saving")));
        b.transactions.push(moved("to-imported", "2026-10-11", "cash", "imported", "Imported", -1_000, Some("saving")));
        b.transactions.push(moved("to-flat", "2026-10-12", "cash", "flat", "Flat", -6_000, Some("saving")));
        validate(&b).unwrap();
        b
    }
    #[test]
    fn money_moved_into_investment_accounts_is_neither_spending_nor_income_but_invested() {
        let b = investing();
        let r = calculate(&b, &october(&[])).unwrap();
        // Spending is the card purchase, the moves into the plain tracking account and the
        // property, and the split's ordinary part; nothing came in as income.
        assert_eq!((r.spending, r.income, r.transaction_count), (20_000, 0, 4));
        assert_eq!(r.categories, BTreeMap::from([("food".to_string(), 9_000), ("saving".to_string(), 11_000)]));
        assert!(r.income_sources.is_empty());
        // In: 200.00, 100.00, the split's 80.00, and 20.00 and 10.00 into other assets; back out: 30.00.
        assert_eq!((r.invested, r.months[0].invested), (38_000, 38_000));
        assert!(["Broker", "Fund", "Asset", "Imported"].iter().all(|p| !r.payees.contains_key(*p)));
        assert_eq!((r.payees["House"].amount, r.payees["Flat"].amount), (5_000, 6_000));
        assert!(!r.days.contains_key("2026-10-05") && !r.days.contains_key("2026-10-06") && r.days["2026-10-09"] == 4_000);
        assert_eq!(r.payees["Payday moves"].amount, 4_000);
        // The money still left and reached the budget accounts.
        assert_eq!((r.months[0].outflow, r.months[0].inflow), (61_000, 3_000));
        // Drill-downs list only what the totals count.
        let saving = details(&b, &october(&[]), "category", "saving").unwrap();
        assert_eq!(saving.iter().map(|c| (c.transaction_id.as_str(), c.amount)).collect::<Vec<_>>(), vec![("to-house", 5_000), ("to-flat", 6_000)]);
        assert!(details(&b, &october(&[]), "category", ledger::UNCATEGORIZED_CATEGORY).unwrap().is_empty());
        assert!(details(&b, &october(&[]), "payee", "Broker").unwrap().is_empty());
        assert!(details(&b, &october(&[]), "day", "2026-10-05").unwrap().is_empty());
        // The category filter applies to it as to spending; money taken out to be assigned, and
        // the split's part with no category, count whatever the filter, as income does: in cash
        // flow too, so the 80.00 to the pension and the 30.00 back are in and out under Saving.
        let filtered = |cats: &[&str]| calculate(&b, &october(cats)).unwrap();
        let saving = filtered(&["saving"]);
        assert_eq!((saving.spending, saving.invested), (11_000, 28_000));
        assert_eq!((saving.months[0].outflow, saving.months[0].inflow), (34_000 + 8_000, 3_000));
        let food = filtered(&["food"]);
        assert_eq!((food.spending, food.invested), (9_000, 5_000));
        let unknown = filtered(&[ledger::UNCATEGORIZED_CATEGORY]);
        assert_eq!((unknown.spending, unknown.invested), (0, 15_000));
        // The budget itself is as it was: the category still has the move into investments.
        let month = crate::domain::calculate(&b, "2026-10").unwrap();
        assert_eq!(month.categories.iter().find(|c| c.id == "saving").map(|c| c.activity), Some(-34_000));
        // Holdings never valued don't make an account an investment, and neither does a type on a budget account.
        let mut unvalued = b.clone();
        unvalued.extra["investments"][0]["values"] = serde_json::json!([]);
        let r = calculate(&unvalued, &october(&[])).unwrap();
        assert_eq!((r.spending, r.invested, r.categories.get(ledger::UNCATEGORIZED_CATEGORY).copied()), (30_000, 28_000, Some(10_000)));
        let mut typed_cash = sample();
        typed_cash.accounts[0].extra.insert("accountType".into(), serde_json::json!("investment"));
        assert!(crate::investments::invested_accounts(&typed_cash).is_empty());
        assert_eq!(crate::investments::invested_accounts(&b), HashSet::from(["broker", "fund", "pension", "asset", "imported"]));
        // A type of its own wins over the imported one; one the apps don't know counts as none.
        let mut retyped = b.clone();
        retyped.accounts.iter_mut().find(|a| a.id == "imported").unwrap().extra.insert("accountType".into(), serde_json::json!("vehicle"));
        retyped.accounts.iter_mut().find(|a| a.id == "flat").unwrap().extra.insert("accountType".into(), serde_json::json!("somethingNew"));
        assert_eq!(crate::investments::invested_accounts(&retyped), HashSet::from(["broker", "fund", "pension", "asset"]));
        // In the CSV beside spending.
        let file = csv(&b, &calculate(&b, &october(&[])).unwrap()).unwrap();
        assert_eq!(file.lines().take(2).collect::<Vec<_>>(), ["Month,Income,Spending,Invested,Net income,Assets,Debt,Net worth", "2026-10,0.00,200.00,380.00,-200.00,960.00,150.00,810.00"]);
    }
    #[test]
    fn reports_count_card_purchase_once_and_use_month_end_balances() {
        let mut b = sample();
        b.transactions.push(purchase());
        let mut pay = purchase();
        pay.id = "pay".into();
        pay.account_id = "cash".into();
        pay.date = "2026-11-01".into();
        pay.transfer_account_id = Some("card".into());
        pay.transfer_status = Some(Cleared::Cleared);
        pay.splits.clear();
        b.transactions.push(pay);
        let r = calculate(
            &b,
            &Filter {
                from: "2026-10".into(),
                to: "2026-11".into(),
                account_ids: vec![],
                category_ids: vec![],
            },
        )
        .unwrap();
        assert_eq!(r.spending, 5000);
        assert_eq!(r.months[0].accounts["cash"], 100000);
        assert_eq!(r.months[1].accounts["cash"], 95000);
        assert_eq!(r.months[0].net_worth, r.months[1].net_worth);
    }
    #[test]
    fn report_range_carries_opening_transfers_through_empty_months_and_excludes_later_entries() {
        let mut b = sample();
        for (id, date, account, amount, peer) in [
            ("old-expense", "2026-08-01", "cash", -2000, None),
            ("old-payment", "2026-09-01", "cash", -3000, Some("card")),
            ("purchase", "2026-10-01", "card", -5000, None),
            ("refund", "2026-12-01", "cash", 1000, None),
            ("later", "2027-01-01", "cash", -700, None),
        ] {
            let mut t = purchase();
            t.id = id.into(); t.date = date.into(); t.account_id = account.into(); t.amount = amount;
            t.splits[0].amount = amount;
            if let Some(peer) = peer {
                t.transfer_account_id = Some(peer.into());
                t.transfer_status = Some(Cleared::Cleared);
                t.splits.clear();
            }
            b.transactions.push(t);
        }
        b.transactions.reverse();
        let mut filter = Filter { from: "2026-10".into(), to: "2026-12".into(), account_ids: vec![], category_ids: vec![] };
        let report = calculate(&b, &filter).unwrap();
        assert_eq!((report.opening_accounts["cash"], report.opening_accounts["card"]), (95000, -7000));
        assert_eq!(report.months.iter().map(|m| (m.accounts["cash"], m.accounts["card"], m.spending)).collect::<Vec<_>>(),
            [(95000, -12000, 5000), (95000, -12000, 0), (96000, -12000, -1000)]);
        assert_eq!((report.spending, report.transaction_count), (4000, 2));
        filter.account_ids = vec!["cash".into()];
        filter.category_ids = vec!["food".into()];
        let filtered = calculate(&b, &filter).unwrap();
        assert_eq!((filtered.spending, filtered.transaction_count), (-1000, 1));
        assert_eq!(filtered.opening_accounts, BTreeMap::from([("cash".into(), 95000)]));
        assert!(filtered.months.iter().all(|m| m.accounts.len() == 1));
        assert_eq!(filtered.months[2].inflow, 1000);
    }
    #[test]
    fn refunds_net_against_spending_and_tracking_is_excluded() {
        let mut b = sample();
        b.transactions.push(purchase());
        let mut refund = purchase();
        refund.id = "refund".into();
        refund.amount = 1000;
        refund.splits[0].amount = 1000;
        b.transactions.push(refund);
        let r = calculate(
            &b,
            &Filter {
                from: "2026-10".into(),
                to: "2026-10".into(),
                account_ids: vec![],
                category_ids: vec![],
            },
        )
        .unwrap();
        assert_eq!(r.spending, 4000);
        assert_eq!(r.income, 0);
    }
    #[test]
    fn cash_age_recovers_after_a_historical_cash_deficit() {
        let mut b = sample();
        b.accounts[0].opening_balance = 0;
        let mut early = purchase();
        early.account_id = "cash".into();
        early.date = "2026-10-01".into();
        early.amount = -100;
        early.splits[0].amount = -100;
        b.transactions.push(early.clone());
        let mut income = early.clone();
        income.id = "income".into();
        income.date = "2026-10-02".into();
        income.amount = 2100;
        income.splits[0].amount = 2100;
        income.splits[0].category_id = None;
        b.transactions.push(income);
        for i in 0..10 {
            let mut expense = early.clone();
            expense.id = format!("expense-{i}");
            expense.date = "2026-10-12".into();
            b.transactions.push(expense);
        }
        assert_eq!(cash_age(&b, "2026-10"), Some(10));
    }
    #[test]
    fn cash_age_counts_saved_outflows_and_nets_split_refunds_and_internal_cash_moves() {
        let mut b = sample();
        b.accounts[0].opening_balance = 0;
        let mut savings = b.accounts[0].clone();
        savings.id = "savings".into();
        b.accounts.push(savings);
        let entry = |id: &str, date: &str, amount: i64, category: Option<&str>| {
            let mut t = purchase();
            t.id = id.into(); t.date = date.into(); t.account_id = "cash".into(); t.amount = amount;
            t.splits[0].amount = amount; t.splits[0].category_id = category.map(str::to_owned);
            t
        };
        b.transactions.push(entry("income", "2026-10-01", 3000, None));
        b.transactions.push(entry("later-income", "2026-10-11", 1000, None));
        let mut internal = entry("internal", "2026-10-20", -300, None);
        internal.transfer_account_id = Some("savings".into());
        internal.transfer_status = Some(Cleared::Cleared);
        internal.splits.clear();
        b.transactions.push(internal);
        let mut mixed = entry("mixed", "2026-10-21", -1000, Some("food"));
        mixed.splits = vec![Split { category_id: Some("food".into()), amount: -100, extra: Default::default() }; 10];
        mixed.splits.push(Split { category_id: Some("food".into()), amount: 200, extra: Default::default() });
        mixed.splits.push(Split { category_id: None, amount: -200,
            extra: serde_json::json!({"transferAccountId":"savings"}).as_object().unwrap().clone().into() });
        b.transactions.push(mixed.clone());
        // A split refund that cancels its purchase, plus an internal move, is not an outflow.
        let mut neutral = entry("neutral", "2026-10-22", -100, Some("food"));
        neutral.splits = serde_json::from_value(serde_json::json!([
            {"categoryId":"food", "amount":-100}, {"categoryId":"food", "amount":100},
            {"categoryId":null, "amount":-100, "transferAccountId":"savings"}
        ])).unwrap();
        b.transactions.push(neutral);
        // One outflow aged 20 days, over ten.
        assert_eq!(calculate(&b, &october(&[])).unwrap().age_of_money, Some(2), "ten expense splits still represent one cash outflow");
        for n in 0..8 {
            let mut t = entry(&format!("outflow-{n}"), "2026-10-22", -100, Some("food"));
            t.extra.insert("parentId".into(), serde_json::json!("unrelated-import-metadata"));
            b.transactions.push(t);
        }
        assert_eq!(cash_age(&b, "2026-10"), Some(19), "nine saved outflows still divide by ten: 188 / 10");
        b.transactions.push(entry("tenth", "2026-10-31", -2000, Some("food")));
        // First outflow: 20 days; next eight: 21; last: 1,400 cents aged 30 days
        // plus 600 aged 20 = 27 days. The ten-event average, 215 / 10, rounds up.
        assert_eq!(calculate(&b, &october(&[])).unwrap().age_of_money, Some(22));
        let mut simple = b.clone();
        let parent = simple.transactions.iter_mut().find(|t| t.id == "mixed").unwrap();
        *parent = entry("mixed", "2026-10-21", -800, Some("food"));
        simple.transactions.retain(|t| t.id != "neutral" && t.id != "internal");
        assert_eq!(cash_age(&simple, "2026-10"), cash_age(&b, "2026-10"), "cash-equivalent splits must have the same age");
        b.transactions.reverse();
        assert_eq!(cash_age(&b, "2026-10"), Some(22));
    }
    #[test]
    fn age_of_money_history_records_each_month_end_and_matches_the_final_value() {
        let mut b = sample();
        b.accounts[0].opening_balance = 0;
        let mut income = purchase();
        income.id = "income".into();
        income.account_id = "cash".into();
        income.date = "2026-09-01".into();
        income.amount = 100_000;
        income.splits[0].amount = 100_000;
        income.splits[0].category_id = None;
        b.transactions.push(income);
        for i in 0..10 {
            let mut expense = purchase();
            expense.id = format!("e{i}");
            expense.account_id = "cash".into();
            expense.date = format!("2026-10-{:02}", 11 + i);
            expense.amount = -100;
            expense.splits[0].amount = -100;
            b.transactions.push(expense);
        }
        let r = calculate(
            &b,
            &Filter {
                from: "2026-08".into(),
                to: "2026-11".into(),
                account_ids: vec![],
                category_ids: vec![],
            },
        )
        .unwrap();
        let h = &r.age_of_money_by_month;
        assert_eq!(h.len(), 4);
        assert_eq!(h["2026-08"], None);
        assert_eq!(h["2026-09"], None, "no outflows so far");
        // Outflows on Oct 11..20 from cash received Sep 1: ages 40..49, average 44.5 rounds up.
        assert_eq!(h["2026-10"], Some(45));
        assert_eq!(h["2026-11"], r.age_of_money);
        let csv = csv(&b, &r).unwrap();
        assert!(csv.contains("2026-10,Spending,Food,10.00"));
    }
    fn cash_entry(id: &str, date: &str, amount: i64) -> Transaction {
        let mut t = purchase();
        t.id = id.into(); t.date = date.into(); t.account_id = "cash".into(); t.amount = amount;
        t.splits[0].amount = amount;
        if amount > 0 { t.splits[0].category_id = None; }
        t
    }
    #[test]
    fn cash_age_divides_by_ten_before_there_are_ten_outflows_like_ynab() {
        let mut b = sample();
        b.accounts[0].opening_balance = 0;
        b.transactions.push(cash_entry("income", "2024-10-01", 10_000));
        assert_eq!(cash_age(&b, "2024-10"), None, "no outflows yet");
        b.transactions.push(cash_entry("first", "2024-10-05", -100));
        assert_eq!(cash_age(&b, "2024-10"), Some(0), "4 / 10 rounds down");
        // YNAB shows 6 days for these nine ages in Oct 2024: 59 / 10, to the nearest day.
        for (n, day) in [5, 6, 7, 8, 8, 9, 10, 10].into_iter().enumerate() {
            b.transactions.push(cash_entry(&format!("outflow-{n}"), &format!("2024-10-{day:02}"), -100));
        }
        assert_eq!(cash_age(&b, "2024-10"), Some(6));
    }
    #[test]
    fn cash_age_keeps_each_outflows_exact_age_and_rounds_half_up() {
        let mut b = sample();
        b.accounts[0].opening_balance = 0;
        for day in 1..=20 {
            b.transactions.push(cash_entry(&format!("income-{day}"), &format!("2026-10-{day:02}"), 50));
        }
        // Each outflow takes two days' income, one day apart: ages 23.5, 21.5, ..., 5.5.
        for n in 0..10 {
            b.transactions.push(cash_entry(&format!("outflow-{n}"), "2026-10-25", -100));
        }
        assert_eq!(cash_age(&b, "2026-10"), Some(15), "145 / 10 rounds up; flooring each age gave 14");
        // The oldest drops out for one aged 3 days: 124.5 / 10 rounds down.
        b.transactions.push(cash_entry("late-income", "2026-10-23", 100));
        b.transactions.push(cash_entry("eleventh", "2026-10-26", -100));
        assert_eq!(cash_age(&b, "2026-10"), Some(12));
    }
    #[test]
    fn cash_age_starts_over_after_spending_more_cash_than_there_was() {
        let mut b = sample();
        b.accounts[0].opening_balance = 0;
        b.transactions.push(cash_entry("income", "2026-08-01", 1000));
        b.transactions.push(cash_entry("august", "2026-08-11", -500));
        b.transactions.push(cash_entry("short", "2026-09-01", -600));
        b.transactions.push(cash_entry("repaid", "2026-10-02", 2100));
        b.transactions.push(cash_entry("october", "2026-10-12", -100));
        for n in 0..9 {
            b.transactions.push(cash_entry(&format!("november-{n}"), "2026-11-01", -100));
        }
        let r = calculate(
            &b,
            &Filter { from: "2026-08".into(), to: "2026-11".into(), account_ids: vec![], category_ids: vec![] },
        )
        .unwrap();
        let h = &r.age_of_money_by_month;
        assert_eq!(h["2026-08"], Some(1), "one outflow aged 10 days, over ten");
        assert_eq!(h["2026-09"], None, "spending 100 more than there was clears the outflows");
        assert_eq!(h["2026-10"], Some(1), "August's outflow no longer counts");
        // October's outflow aged 10 days and nine aged 30, from cash received after the shortfall.
        assert_eq!((h["2026-11"], r.age_of_money), (Some(28), Some(28)));
    }
    #[test]
    fn accounts_left_out_of_net_worth_keep_balances_but_not_assets_and_opening_is_before_the_range()
    {
        let mut b = sample();
        b.accounts.push(Account {
            extra: serde_json::json!({"netWorth": false, "accountType": "receivable"})
                .as_object()
                .unwrap()
                .clone(),
            id: "owed".into(),
            name: "Loan to a friend".into(),
            kind: AccountKind::Tracking,
            opening_balance: 50_000,
            archived: false,
        });
        let mut september = purchase();
        september.id = "sep".into();
        september.account_id = "cash".into();
        september.date = "2026-09-10".into();
        b.transactions.push(september);
        b.transactions.push(purchase());
        let filter = Filter {
            from: "2026-10".into(),
            to: "2026-10".into(),
            account_ids: vec![],
            category_ids: vec![],
        };
        let r = calculate(&b, &filter).unwrap();
        let october = &r.months[0];
        assert_eq!(october.accounts["owed"], 50_000);
        // Cash 100,000 - 5,000 (Sept) = 95,000; card -10,000 - 5,000 = -15,000.
        assert_eq!(october.assets, 95_000);
        assert_eq!(october.debt, 15_000);
        assert_eq!(october.net_worth, 80_000);
        assert_eq!(r.opening_accounts["cash"], 95_000);
        assert_eq!(r.opening_accounts["card"], -10_000);
        assert_eq!(r.opening_accounts["owed"], 50_000);
        let s = crate::domain::calculate(&b, "2026-10").unwrap();
        assert_eq!(s.net_worth, 80_000);
        assert_eq!(
            s.accounts.iter().find(|a| a.id == "owed").unwrap().balance,
            50_000
        );
    }
    #[test]
    fn payees_days_and_money_in_and_out_cover_refunds_and_transfers_to_tracking() {
        let mut b = sample();
        b.accounts.push(Account {
            extra: serde_json::Map::new(),
            id: "invest".into(),
            name: "Invest".into(),
            kind: AccountKind::Tracking,
            opening_balance: 0,
            archived: false,
        });
        b.transactions.push(purchase());
        let mut refund = purchase();
        refund.id = "refund".into();
        refund.date = "2026-10-20".into();
        refund.amount = 1_000;
        refund.splits[0].amount = 1_000;
        b.transactions.push(refund);
        let mut salary = purchase();
        salary.id = "salary".into();
        salary.account_id = "cash".into();
        salary.payee = "Employer".into();
        salary.date = "2026-10-01".into();
        salary.amount = 300_000;
        salary.splits[0].amount = 300_000;
        salary.splits[0].category_id = None;
        b.transactions.push(salary);
        let mut save = purchase();
        save.id = "save".into();
        save.account_id = "cash".into();
        save.payee = "Transfer".into();
        save.amount = -20_000;
        save.transfer_account_id = Some("invest".into());
        save.transfer_status = Some(Cleared::Cleared);
        save.splits[0].amount = save.amount;
        b.transactions.push(save);
        let r = calculate(
            &b,
            &Filter {
                from: "2026-10".into(),
                to: "2026-10".into(),
                account_ids: vec![],
                category_ids: vec![],
            },
        )
        .unwrap();
        assert_eq!(r.payees["Shop"].amount, 4_000);
        assert_eq!(r.payees["Shop"].count, 2);
        assert!(!r.payees.contains_key("Employer"));
        assert_eq!(r.days["2026-10-15"], 25_000);
        assert_eq!(r.payees["Transfer"].amount, 20_000);
        assert_eq!(r.days["2026-10-20"], -1_000);
        // In: salary and the refund. Out: the purchase and the move to a tracking account.
        assert_eq!(r.months[0].inflow, 301_000);
        assert_eq!(r.months[0].outflow, 25_000);
    }
    #[test]
    fn forecast_starts_from_todays_balances_and_lists_later_and_scheduled_money() {
        let mut b = sample();
        b.transactions.push(purchase());
        let mut later = purchase();
        later.id = "later".into();
        later.date = "2026-10-20".into();
        later.account_id = "cash".into();
        b.transactions.push(later);
        let mut rent = purchase();
        rent.id = "rent".into();
        rent.account_id = "cash".into();
        rent.payee = "Landlord".into();
        rent.amount = -50_000;
        rent.splits[0].amount = -50_000;
        let mut payment = purchase();
        payment.id = "pay".into();
        payment.account_id = "cash".into();
        payment.amount = -15_000;
        payment.splits.clear();
        payment.transfer_account_id = Some("card".into());
        payment.transfer_status = Some(Cleared::Uncleared);
        let schedule =
            |id: &str, next: &str, frequency: &str, transaction: Transaction| schedules::Schedule { extra: Default::default(),
                id: id.into(),
                next_date: Some(next.into()),
                anchor_date: next.into(),
                frequency: frequency.into(),
                paused: false,
                transaction,
            };
        let mut gym = schedule("gym", "2026-11-02", "monthly", rent.clone());
        gym.paused = true;
        let list = vec![
            schedule("rent", "2026-11-01", "monthly", rent),
            schedule("card", "2026-11-05", "never", payment),
            gym,
        ];
        b.extra
            .insert("schedules".into(), serde_json::to_value(list).unwrap());
        let f = forecast(&b, "2026-10-16", "2026-12-31").unwrap();
        assert_eq!(f.balances["cash"], 100_000);
        assert_eq!(f.balances["card"], -15_000);
        assert_eq!(f.closing_balances["cash"], -20_000);
        assert_eq!(f.closing_balances["card"], 0);
        let events: Vec<_> = f
            .events
            .iter()
            .map(|e| {
                (
                    e.date.as_str(),
                    e.account_id.as_str(),
                    e.amount,
                    e.schedule_id.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            events,
            vec![
                ("2026-10-20", "cash", -5_000, None),
                ("2026-11-01", "cash", -50_000, Some("rent")),
                ("2026-11-05", "card", 15_000, Some("card")),
                ("2026-11-05", "cash", -15_000, Some("card")),
                ("2026-12-01", "cash", -50_000, Some("rent")),
            ]
        );
        assert_eq!(f.events[2].peer_id.as_deref(), Some("cash"));
        assert_eq!(f.events[1].category_id.as_deref(), Some("food"));
        assert_eq!(f.recent_spending, 0);
        assert!(forecast(&b, "2026-10-16", "2026-10-01").is_err());
    }
    #[test]
    fn an_overdue_paycheck_that_moves_part_to_savings_has_not_arrived() {
        let b: Budget = serde_json::from_value(serde_json::json!({"schemaVersion":2,"name":"B","currency":"USD",
            "accounts":[{"id":"cash","name":"Checking","kind":"cash","openingBalance":100000,"archived":false},
                {"id":"savings","name":"Savings","kind":"cash","openingBalance":0,"archived":false}],
            "categories":[],"transactions":[],"assignments":[],
            "schedules":[{"id":"pay","nextDate":"2026-10-15","anchorDate":"2026-10-15","frequency":"monthly",
                "transaction":{"id":"pay-t","date":"2026-10-15","accountId":"cash","payee":"Work","memo":"","amount":900000,"status":"uncleared",
                    "splits":[{"categoryId":null,"amount":1000000},{"categoryId":null,"amount":-100000,"transferAccountId":"savings","transferStatus":"uncleared"}],
                    "transferAccountId":null,"transferStatus":null}}]})).unwrap();
        crate::domain::validate(&b).unwrap();
        let f = forecast(&b, "2026-10-20", "2026-10-31").unwrap();
        assert!(f.events.is_empty(), "{:?}", f.events.iter().map(|e| e.amount).collect::<Vec<_>>());
        assert_eq!(f.due_now.len(), 1);
        assert_eq!(f.due_now[0].date, None, "listed, not counted");
    }
    #[test]
    fn forecast_events_count_spending_as_reports_do_so_none_counts_twice() {
        let mut b = sample();
        let mut loan = b.accounts[0].clone();
        loan.id = "loan".into();
        loan.kind = AccountKind::Tracking;
        b.accounts.push(loan);
        let line = |id: &str, account: &str, amount: i64, parts: Vec<(Option<&str>, i64, Option<bool>)>| {
            let mut t = purchase();
            t.id = id.into();
            t.account_id = account.into();
            t.amount = amount;
            t.splits = parts.into_iter().map(|(category, amount, mark)| {
                let mut s = Split { extra: Default::default(), category_id: category.map(String::from), amount };
                if let Some(mark) = mark { s.extra.insert("unassigned".into(), serde_json::json!(mark)); }
                s
            }).collect();
            t
        };
        let mut mortgage = line("mortgage", "cash", -30_000, vec![(None, -30_000, None)]);
        mortgage.transfer_account_id = Some("loan".into());
        let mut repaid = line("repaid", "loan", -4_000, vec![(None, -4_000, None)]);
        repaid.transfer_account_id = Some("cash".into());
        let plans: Vec<_> = [
            // Spending with no category yet: Reports count it, so the estimate must too.
            line("gym", "cash", -6_000, vec![(None, -6_000, None)]),
            // Taken from Unassigned on purpose: not spending.
            line("fix", "cash", -2_000, vec![(None, -2_000, Some(true))]),
            // Income with no category, marked or not: Unassigned's.
            line("salary", "cash", 90_000, vec![(None, 90_000, None)]),
            // A paycheck with a deduction in a category: the deduction is spending.
            line("net", "cash", 45_000, vec![(None, 50_000, None), (Some("food"), -5_000, None)]),
            // A refund nets against spending.
            line("refund", "cash", 1_000, vec![(Some("food"), 1_000, None)]),
            // To a tracking account with no category: spending that needs one, from the budget's side.
            mortgage,
            // From a tracking account into the budget: money in, Unassigned's.
            repaid,
        ].into_iter().map(|t| schedules::Schedule { extra: Default::default(), id: t.id.clone(), next_date: Some("2026-11-01".into()),
            anchor_date: "2026-11-01".into(), frequency: "never".into(), paused: false, transaction: t }).collect();
        b.extra.insert("schedules".into(), serde_json::to_value(plans).unwrap());
        let f = forecast(&b, "2026-10-16", "2026-11-30").unwrap();
        let seen: BTreeMap<_, _> = f.events.iter()
            .map(|e| (e.schedule_id.clone().unwrap(), (e.amount, e.spending, e.needs_category, e.category_id.clone())))
            .collect();
        assert_eq!(seen["gym"], (-6_000, 6_000, true, None));
        assert_eq!(seen["fix"], (-2_000, 0, false, None));
        assert_eq!(seen["salary"], (90_000, 0, false, None));
        assert_eq!(seen["net"], (45_000, 5_000, false, Some("food".into())));
        assert_eq!(seen["refund"], (1_000, -1_000, false, Some("food".into())));
        assert_eq!(seen["mortgage"], (-30_000, 30_000, true, None));
        assert_eq!(seen["repaid"], (4_000, 0, false, None));
        // A payment between two budget accounts is neither, on both sides.
        let mut payment = line("pay", "cash", -15_000, vec![]);
        payment.transfer_account_id = Some("card".into());
        b.extra.insert("schedules".into(), serde_json::to_value(vec![schedules::Schedule { extra: Default::default(), id: "pay".into(),
            next_date: Some("2026-11-05".into()), anchor_date: "2026-11-05".into(), frequency: "never".into(), paused: false,
            transaction: payment }]).unwrap());
        let f = forecast(&b, "2026-10-16", "2026-11-30").unwrap();
        assert!(f.events.len() == 2 && f.events.iter().all(|e| e.spending == 0 && !e.needs_category));
    }
    #[test]
    fn account_forecast_spending_uses_only_selected_history() {
        let mut b=sample();
        let mut savings=b.accounts[0].clone(); savings.id="savings".into(); b.accounts.push(savings);
        for (i,date) in ["2026-07-15","2026-08-15","2026-09-15"].iter().enumerate() {
            let mut t=purchase(); t.id=format!("spend{i}"); t.account_id="cash".into(); t.date=(*date).into();
            b.transactions.push(t);
        }
        assert_eq!(forecast(&b,"2026-10-20","2026-12-31").unwrap().recent_spending,5000);
        assert_eq!(forecast_for_accounts(&b,"2026-10-20","2026-12-31",&["savings".into()]).unwrap().recent_spending,0);
        assert_eq!(forecast_for_accounts(&b,"2026-10-20","2026-12-31",&["cash".into()]).unwrap().recent_spending,5000);
    }
    #[test]
    fn forecast_marks_money_moved_to_or_from_investment_accounts() {
        // Seen from the last day of September, October's moves are all still ahead.
        let f = forecast(&investing(), "2026-09-30", "2026-10-31").unwrap();
        let marked = |payee: &str| f.events.iter().filter(|e| e.payee == payee).map(|e| e.invested).collect::<Vec<_>>();
        assert_eq!(marked("Broker"), vec![true, true], "money in and back out of the investment account");
        assert_eq!(marked("Fund"), vec![true], "an account with holdings but no type");
        assert_eq!(marked("House"), vec![false], "a plain tracking account is still spending");
        assert_eq!(marked("Flat"), vec![false], "property is still spending");
        let json = serde_json::to_value(&f.events).unwrap();
        assert!(json.as_array().unwrap().iter().any(|e| e["invested"] == true));
        assert!(json.as_array().unwrap().iter().filter(|e| e["payee"] == "House").all(|e| e.get("invested").is_none()), "false is left out of the wire");
    }
}
