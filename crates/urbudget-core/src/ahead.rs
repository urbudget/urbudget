//! What a forecast assumes beyond the transactions it knows: everyday spending spread over each
//! day, bills from targets on their due days, and income on payday.
//!
//! A budget's plan, its targets and expected income, carries a new budget's forecast from its
//! first day. Each full month of spending recorded after that moves the everyday figure a third
//! of the way from the plan to what was really spent, until three months of it stand alone.
//! Someone can type the everyday figure, the income they expect and their payday on the
//! Forecast; those are kept in the budget (`forecastEveryday`, `expectedIncome`, `payday`), so
//! every device shows the same forecast.
use crate::domain::*;
use crate::i18n::{tr_in, Language};
use crate::reports::{ForecastEvent, Month};
use crate::{forecast_treatment, ledger, targets};
use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

/// A bill from a target on its due date, or income on payday.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEvent {
    pub date: String,
    /// Negative for a bill, positive for income.
    pub amount: i64,
    /// The category whose target the bill is; none for income.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Ahead {
    /// Everyday spending a month the forecast takes off, spread evenly over each day.
    pub everyday: i64,
    /// What it would be without a typed amount.
    pub suggested: i64,
    /// Where the suggestion comes from: "targets", "history", "both" (targets and history) or "none".
    pub everyday_source: &'static str,
    /// Whether `everyday` was typed rather than suggested.
    pub everyday_typed: bool,
    /// The full months of spending behind it, 0 to 3: those before this one since the budget's
    /// first transaction.
    pub history_months: u32,
    /// Those months' average spending.
    pub history_spending: i64,
    /// What scheduled spending and bills from targets cover a month, left out of the history's
    /// everyday spending since the forecast counts them on their own dates: scheduled spending's
    /// monthly share, and what the history months spent in the categories whose targets are bills.
    pub covered: i64,
    /// Everyday spending a month from targets without a due day: monthly ones and weekly ones,
    /// each as its Forecast treatment counts it (forecast_treatment.rs).
    pub target_spending: i64,
    /// Income a month the forecast adds to scheduled income, on payday or spread over each day.
    pub income: i64,
    /// The income a month it comes from, before scheduled income is taken off.
    pub income_monthly: i64,
    /// Where that comes from: "expected" (the budget's expected income), "history" or "none".
    pub income_source: &'static str,
    /// The day of the month income arrives: typed, or that of the largest income in the last
    /// months. None spreads income over each day, as a typed payday of 0 asks.
    pub payday: Option<u32>,
    pub payday_typed: bool,
    /// Whether the budget's plan counts: the forecast is of every open budget account. Of some of
    /// them, only their own history does.
    pub whole_budget: bool,
    /// Bills and income, in date order, from today through the forecast's last day.
    pub planned: Vec<PlannedEvent>,
    /// What all this adds to the known balance by the end of each day from today (0 today).
    pub change: Vec<i64>,
    /// Each target a Forecast treatment applies to, with its part in `target_spending`, for the
    /// target editors (forecast_treatment.rs). Empty when the forecast isn't the whole budget's.
    #[serde(skip)]
    pub(crate) treatments: Vec<crate::forecast_treatment::Contribution>,
    /// The history's everyday spending, less what scheduled spending and bills cover.
    #[serde(skip)]
    pub(crate) from_history: i64,
}

/// What the forecast knows, as `ahead` needs it.
pub(crate) struct Known<'a> {
    pub today: NaiveDate,
    pub through: NaiveDate,
    /// The budget accounts the forecast is of.
    pub ids: &'a HashSet<String>,
    /// Every budget account's events after today.
    pub events: &'a [ForecastEvent],
    /// The three full months before today's, then today's, as Reports count them for `ids`.
    pub months: &'a [Month],
    pub entries: &'a [Cow<'a, Transaction>],
}

/// Words for saving that people name a group with, lowercase, beyond the names the apps give:
/// ones that can't also name a group of spending (not "reserva", a booking too, or "spar",
/// as in "Spargel").
const SAVING_WORDS: [&str; 25] = [
    "saving", "ادخار", "مدخرات", "توفير", "ahorro", "poupan", "épargne", "epargne", "économies",
    "risparmi", "sparen", "erspar", "rücklage", "tasarruf", "birikim", "oszczęd", "накоплен",
    "сбережен", "貯蓄", "貯金", "저축", "储蓄", "儲蓄", "积蓄", "積蓄",
];

/// A group whose plain targets are money set aside, not spent: the templates' "Savings" or the
/// sample's "Saving for later" in any of the apps' languages, whichever the budget was made in,
/// or any group named for saving.
pub(crate) fn savings(group: &str) -> bool {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        std::iter::once(Language::English).chain(Language::ALL_TRANSLATED)
            .flat_map(|lang| [tr_in(lang, "Savings"), tr_in(lang, "Saving for later")])
            .map(str::to_lowercase).collect()
    });
    let group = group.to_lowercase();
    SAVING_WORDS.iter().any(|word| group.contains(word)) || names.iter().any(|name| group.contains(name.as_str()))
}

fn hidden(c: &Category) -> bool {
    c.extra.get("hidden").and_then(Value::as_bool).unwrap_or(false)
}

/// The first of each month from `from`'s through `to`'s.
fn months(from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let mut out = vec![];
    let mut m = from.with_day(1);
    while let Some(month) = m.filter(|m| *m <= to) {
        out.push(month);
        m = month.checked_add_months(Months::new(1));
    }
    out
}

/// `day` of the month `month` starts, or its last day in a shorter month.
fn day_in(month: NaiveDate, day: u32) -> Option<NaiveDate> {
    let last = month.checked_add_months(Months::new(1))?.pred_opt()?.day();
    month.with_day(day.clamp(1, last))
}

/// The day of the largest income into these accounts in the latest of the last three months with
/// any, or else in this month so far: a new budget's first salary.
fn learned_payday(entries: &[Cow<Transaction>], ids: &HashSet<String>, today: NaiveDate) -> Option<u32> {
    let today_text = today.to_string();
    for back in [1, 2, 3, 0] {
        let month = today.with_day(1)?.checked_sub_months(Months::new(back))?.format("%Y-%m").to_string();
        let mut best: Option<(i64, &str)> = None;
        for t in entries.iter().filter(|t| t.date.starts_with(&month) && t.date <= today_text && t.transfer_account_id.is_none() && ids.contains(&t.account_id)) {
            let amount: i64 = t.splits.iter().filter(|p| matches!(ledger::classify(t, p, p.amount), ledger::Flow::Income))
                .map(|p| p.amount).sum();
            if amount > 0 && best.is_none_or(|(most, _)| amount > most) {
                best = Some((amount, &t.date));
            }
        }
        if let Some((_, date)) = best {
            return date.get(8..10).and_then(|d| d.parse().ok());
        }
    }
    None
}

/// Suggested everyday spending and where it comes from: from the targets at first, then a third
/// more from each full month of history, until three stand alone.
pub(crate) fn suggestion(history_months: u32, from_history: i64, target_spending: i64) -> (i64, &'static str) {
    match (history_months, target_spending > 0) {
        (0, true) => (target_spending, "targets"),
        (0, false) => (0, "none"),
        (3, _) | (_, false) => (from_history, "history"),
        (n, true) => ((from_history * n as i64 + target_spending * (3 - n as i64)) / 3, "both"),
    }
}

/// The average a month over `months`, or 0 with none.
fn average_of(months: &[Month], pick: impl Fn(&Month) -> i64) -> i64 {
    if months.is_empty() { 0 } else { months.iter().map(pick).sum::<i64>() / months.len() as i64 }
}

pub(crate) fn ahead(b: &Budget, k: &Known) -> Result<Ahead, String> {
    let whole = b.accounts.iter().filter(|a| a.on_budget() && !a.archived).all(|a| k.ids.contains(&a.id));
    let this_month = k.today.with_day(1).ok_or_else(|| crate::t!("Invalid date"))?;
    let ahead_months = months(k.today, k.through);
    // The months the forecast spans, for a monthly share of what it knows: at least one.
    let span = (ahead_months.len() as i64 - 1).max(1);
    // Moves between two of the chosen accounts don't change their total.
    let events: Vec<&ForecastEvent> = k.events.iter()
        .filter(|e| k.ids.contains(&e.account_id) && !e.peer_id.as_ref().is_some_and(|p| k.ids.contains(p)))
        .collect();
    let scheduled_spending: i64 = events.iter().filter(|e| e.schedule_id.is_some()).map(|e| e.spending).sum();
    let scheduled_income: i64 = events.iter().filter(|e| e.schedule_id.is_some()).map(|e| e.income).sum();
    let this_key = this_month.format("%Y-%m").to_string();
    let scheduled_income_this_month: i64 = events.iter().filter(|e| e.schedule_id.is_some() && e.date.starts_with(&this_key)).map(|e| e.income).sum();

    // Full months of history: those that started on or after the budget's first transaction.
    let on_budget: HashSet<&str> = b.accounts.iter().filter(|a| a.on_budget()).map(|a| a.id.as_str()).collect();
    let first = k.entries.iter()
        .filter(|t| on_budget.contains(t.account_id.as_str()) || t.transfer_account_id.as_deref().is_some_and(|p| on_budget.contains(p)))
        .map(|t| t.date.as_str()).min();
    let history_months = (1..=3u32)
        .filter(|n| {
            let start = this_month.checked_sub_months(Months::new(*n)).map(|d| d.to_string());
            first.zip(start).is_some_and(|(first, start)| first <= start.as_str())
        })
        .count() as u32;
    let (past, now) = (&k.months[3 - history_months as usize..3], &k.months[3]);
    let (history_spending, history_income) = (average_of(past, |m| m.spending), average_of(past, |m| m.income));

    // The plan: targets that are spending, each as a bill on its due dates or spread over the month.
    // A schedule that repeats in a category already says what it costs and when; a one-off one is
    // part of its month's bill, as anything entered is, and of a spread target's months.
    let schedules = forecast_treatment::schedules(b)?;
    let mut one_off: HashMap<String, i64> = HashMap::new();
    for e in &events {
        if let (Some(schedule), Some(category)) = (&e.schedule_id, &e.category_id) {
            if schedules.one_off.contains(schedule) { *one_off.entry(category.clone()).or_default() += e.spending; }
        }
    }
    // A monthly share, as scheduled spending's is below.
    for amount in one_off.values_mut() { *amount = (*amount).max(0) / span; }
    let mut target_spending: i64 = 0;
    let mut treatments = vec![];
    let mut bill_categories: Vec<&str> = vec![];
    let mut planned = vec![];
    for c in b.categories.iter().filter(|_| whole) {
        // A target spread over the month counts as its Forecast treatment says: by default a plain
        // one is spending unless its group is savings, and a need is spending.
        if let Some(part) = forecast_treatment::contribution(c, &schedules, &one_off)? {
            target_spending = target_spending.saturating_add(part.amount);
            treatments.push(part);
            continue;
        }
        if c.target <= 0 || c.payment_account().is_some() || hidden(c) || schedules.repeating.contains(&c.id) {
            continue;
        }
        let Some(goal) = c.extra.get("goal").filter(|g| g.is_object()) else { continue };
        // Savings builders and balances stay in the accounts; debt payments are for later.
        if goal["goal_type"].as_str().unwrap_or("MF") != "NEED" { continue; }
        bill_categories.push(&c.id);
        let created = goal["goal_creation_month"].as_str().and_then(|s| s.get(..7)).unwrap_or("");
        for month in &ahead_months {
            let key = month.format("%Y-%m").to_string();
            if key.as_str() < created || goal["goal_snoozed_at"].as_str().is_some_and(|d| d.starts_with(&key)) { continue; }
            let Some(due) = targets::target_due(c, &key) else { continue };
            let Ok(date) = NaiveDate::parse_from_str(&due.date, "%Y-%m-%d") else { continue };
            if date < k.today || date > k.through { continue; }
            // What's spent or entered in the category that month is part of the bill.
            let already = if *month == this_month {
                now.categories.get(&c.id).copied().unwrap_or(0)
            } else {
                events.iter().filter(|e| e.category_id.as_deref() == Some(&c.id) && e.date.starts_with(&key)).map(|e| e.spending).sum()
            };
            let amount = (c.target - already.max(0)).max(0);
            if amount > 0 {
                planned.push(PlannedEvent { date: date.to_string(), amount: -amount, category_id: Some(c.id.clone()) });
            }
        }
    }
    // What the history months spent in those categories, which the bills now stand for. (Their
    // bills themselves can't stand in: they're less what's already spent, and a yearly one would
    // count as if it came every month.)
    let history_bills = average_of(past, |m| bill_categories.iter().map(|id| m.categories.get(*id).copied().unwrap_or(0)).sum());

    // Everyday spending: from the targets at first, then a third more from each month of history.
    let covered = scheduled_spending / span + history_bills.max(0);
    let from_history = (history_spending - covered).max(0);
    let (suggested, source) = suggestion(history_months, from_history, target_spending);
    // Typed for the whole budget: some of its accounts go by their own history alone.
    let typed = b.extra.get("forecastEveryday").and_then(Value::as_i64).filter(|n| whole && *n >= 0);
    let (everyday, everyday_typed) = typed.map_or((suggested, false), |n| (n, true));

    // Income: what the budget expects, or else what came in, less what's scheduled.
    let expected = b.extra.get("expectedIncome").and_then(Value::as_i64).filter(|n| whole && *n >= 0);
    let (income_monthly, income_source) = match expected {
        Some(n) => (n, "expected"),
        None if history_months > 0 => (history_income, "history"),
        None => (0, "none"),
    };
    let income = (income_monthly - scheduled_income / span).max(0);
    // 1 to 31, or 0 for spread over the month.
    let typed_payday = b.extra.get("payday").and_then(Value::as_u64).filter(|d| *d <= 31).map(|d| d as u32);
    let payday = match typed_payday {
        Some(0) => None,
        Some(day) => Some(day),
        None => learned_payday(k.entries, k.ids, k.today),
    };
    // This month's: what's still to come of it, less what came in so far and what's scheduled.
    let rest_of_month = (income_monthly - now.income.max(0) - scheduled_income_this_month).clamp(0, income);
    let mut spread_income = 0;
    match payday.filter(|_| income > 0) {
        None => spread_income = income,
        Some(day) => {
            for month in &ahead_months {
                let Some(date) = day_in(*month, day) else { continue };
                if date < k.today || date > k.through { continue; }
                let amount = if *month == this_month { rest_of_month } else { income };
                if amount > 0 {
                    planned.push(PlannedEvent { date: date.to_string(), amount, category_id: None });
                }
            }
        }
    }
    planned.sort_by(|a, b| a.date.cmp(&b.date).then(b.amount.cmp(&a.amount)));

    // The balance's change by each day's end: what's planned on or before it, and the even share of
    // everyday spending and spread income for each day since today. Spread income is this month's
    // rest over its days left, then the month's share each day.
    let mut by_day: BTreeMap<&str, i64> = BTreeMap::new();
    for e in &planned { *by_day.entry(e.date.as_str()).or_default() += e.amount; }
    let everyday_per_day = everyday as f64 * 12.0 / 365.0;
    let income_per_day = spread_income as f64 * 12.0 / 365.0;
    let month_end = this_month.checked_add_months(Months::new(1)).and_then(|d| d.pred_opt()).unwrap_or(k.today);
    let days_left = (month_end - k.today).num_days() as f64;
    let first_per_day = if spread_income > 0 && days_left > 0.0 { rest_of_month as f64 / days_left } else { 0.0 };
    let mut change = vec![];
    let mut sum = 0i64;
    let mut day = Some(k.today);
    while let Some(d) = day.filter(|d| *d <= k.through) {
        sum += by_day.get(d.to_string().as_str()).copied().unwrap_or(0);
        let i = change.len() as f64;
        let income_so_far = first_per_day * i.min(days_left) + income_per_day * (i - days_left).max(0.0);
        change.push(sum + (income_so_far - everyday_per_day * i + 0.5).floor() as i64);
        day = d.succ_opt();
    }
    Ok(Ahead {
        everyday,
        suggested,
        everyday_source: source,
        everyday_typed,
        history_months,
        history_spending,
        covered,
        target_spending,
        income,
        income_monthly,
        income_source,
        payday: payday.filter(|_| income > 0 || typed_payday.is_some()),
        payday_typed: typed_payday.is_some(),
        whole_budget: whole,
        planned,
        change,
        treatments,
        from_history,
    })
}

#[cfg(test)]
mod tests {
    use crate::domain::*;
    use crate::reports::{forecast, forecast_for_accounts};
    use crate::test_support::{purchase, sample};
    use serde_json::json;

    fn category(id: &str, group: &str, target: i64, goal: Option<serde_json::Value>) -> Category {
        let extra = goal.map(|g| json!({ "goal": g }).as_object().unwrap().clone()).unwrap_or_default();
        Category { extra, id: id.into(), name: id.into(), group: group.into(), target }
    }
    fn spend(id: &str, date: &str, category: Option<&str>, amount: i64) -> Transaction {
        let mut t = purchase();
        t.id = id.into();
        t.date = date.into();
        t.account_id = "cash".into();
        t.amount = amount;
        t.splits[0].category_id = category.map(String::from);
        t.splits[0].amount = amount;
        t
    }
    /// What `monthly` of everyday spending takes off over `days` days, rounded as the forecast rounds it.
    fn taken(monthly: i64, days: i64) -> i64 {
        (-(monthly as f64) * 12.0 / 365.0 * days as f64 + 0.5).floor() as i64
    }
    fn planned(f: &crate::reports::Forecast) -> Vec<(&str, i64, Option<&str>)> {
        f.ahead.planned.iter().map(|e| (e.date.as_str(), e.amount, e.category_id.as_deref())).collect()
    }
    /// A budget made today: its plan is all there is.
    fn new_budget() -> Budget {
        let mut b = sample();
        b.categories.extend([
            category("rent", "Bills", 150_000, Some(json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_day":25}))),
            category("insurance", "Bills", 60_000, Some(json!({"goal_type":"NEED","goal_cadence":13,"goal_cadence_frequency":1,"goal_target_date":"2027-02-15"}))),
            category("groceries", "Needs", 10_000, Some(json!({"goal_type":"NEED","goal_cadence":2,"goal_cadence_frequency":1,"goal_day":6}))),
            category("emergency", "Savings", 10_000, None),
            category("holiday", "Wants", 30_000, Some(json!({"goal_type":"MF"}))),
        ]);
        b.extra.insert("expectedIncome".into(), json!(400_000));
        b.extra.insert("payday".into(), json!(28));
        b
    }

    #[test]
    fn a_new_budgets_forecast_comes_from_its_targets_and_expected_income() {
        let f = forecast(&new_budget(), "2026-12-06", "2027-03-06").unwrap();
        let a = &f.ahead;
        assert!(a.whole_budget);
        assert_eq!(a.history_months, 0);
        // Food's plain monthly target and four and a third weeks of groceries; savings stay put.
        assert_eq!((a.target_spending, a.everyday, a.everyday_source), (20_000 + 43_333, 63_333, "targets"));
        assert_eq!((a.income, a.income_monthly, a.income_source, a.payday, a.payday_typed), (400_000, 400_000, "expected", Some(28), true));
        assert_eq!(planned(&f), vec![
            ("2026-12-25", -150_000, Some("rent")),
            ("2026-12-28", 400_000, None),
            ("2027-01-25", -150_000, Some("rent")),
            ("2027-01-28", 400_000, None),
            ("2027-02-15", -60_000, Some("insurance")),
            ("2027-02-25", -150_000, Some("rent")),
            ("2027-02-28", 400_000, None),
        ]);
        // A day for each date from today through the last, starting from nothing.
        assert_eq!(a.change.len(), 91);
        assert_eq!(a.change[0], 0);
        assert_eq!(a.change[18], taken(63_333, 18), "the day before rent");
        assert_eq!(a.change[19], -150_000 + taken(63_333, 19), "rent on the 25th");
        assert_eq!(a.change[22], 250_000 + taken(63_333, 22), "paid on the 28th");
        assert_eq!(a.change[90], 3 * 400_000 - 3 * 150_000 - 60_000 + taken(63_333, 90));
        // The known figures are as they were.
        assert!(f.events.is_empty());
        assert_eq!(f.recent_spending, 0);
    }

    #[test]
    fn each_month_of_history_moves_everyday_spending_a_third_of_the_way_to_it() {
        let mut b = sample();
        b.transactions.extend([
            spend("oct", "2026-10-01", Some("food"), -30_000),
            spend("nov", "2026-11-10", Some("food"), -50_000),
            spend("pay1", "2026-10-15", None, 300_000),
            spend("pay2", "2026-11-14", None, 300_000),
            spend("gift", "2026-11-20", None, 20_000),
        ]);
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        let a = &f.ahead;
        // October and November are whole months of records; September isn't.
        assert_eq!((a.history_months, a.history_spending), (2, 40_000));
        assert_eq!((a.everyday, a.everyday_source), ((40_000 * 2 + 20_000) / 3, "both"));
        // No expected income: what came in, on the day the largest income came last month.
        assert_eq!((a.income, a.income_source, a.payday, a.payday_typed), (310_000, "history", Some(14), false));
        assert_eq!(planned(&f), vec![("2026-12-14", 310_000, None), ("2027-01-14", 310_000, None), ("2027-02-14", 310_000, None)]);
        // A third month of records: history alone.
        b.transactions.push(spend("sep", "2026-09-01", Some("food"), -10_000));
        let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!((a.history_months, a.everyday, a.everyday_source), (3, 30_000, "history"));
    }

    #[test]
    fn typed_amounts_win_and_the_suggestion_stays() {
        let mut b = new_budget();
        b = crate::workflows::apply(b, &json!({"type":"setForecast","everyday":90_000,"payday":1})).unwrap();
        let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!((a.everyday, a.suggested, a.everyday_source, a.everyday_typed), (90_000, 63_333, "targets", true));
        // Payday on the 1st: this month's has been.
        assert_eq!(a.planned.iter().filter(|e| e.category_id.is_none()).map(|e| e.date.as_str()).collect::<Vec<_>>(),
            vec!["2027-01-01", "2027-02-01", "2027-03-01"]);
        // Cleared, the suggestion is back; expected income goes the same way.
        b = crate::workflows::apply(b, &json!({"type":"setForecast","everyday":null,"expectedIncome":null})).unwrap();
        let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!((a.everyday, a.everyday_typed, a.income, a.income_source), (63_333, false, 0, "none"));
        assert_eq!(b.extra.get("payday"), Some(&json!(1)), "what wasn't given stays");
        assert!(crate::workflows::apply(b.clone(), &json!({"type":"setForecast","payday":0})).is_ok(), "0 spreads it over the month");
        for bad in [json!({"type":"setForecast","payday":32}), json!({"type":"setForecast","everyday":-1}), json!({"type":"setForecast","payday":"25"})] {
            assert!(crate::workflows::apply(b.clone(), &bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn some_of_the_accounts_go_by_their_own_history_alone() {
        let mut b = new_budget();
        b.transactions.push(spend("old", "2026-09-01", Some("food"), -9_000));
        // Typed for the whole budget, so not for one account of it.
        b.extra.insert("forecastEveryday".into(), json!(90_000));
        let a = forecast_for_accounts(&b, "2026-12-06", "2027-03-06", &["cash".into()]).unwrap().ahead;
        assert!(!a.whole_budget);
        assert_eq!((a.everyday, a.everyday_typed, a.everyday_source, a.income, a.income_source), (3_000, false, "history", 0, "history"));
        assert!(a.planned.is_empty());
        // Both budget accounts are the whole budget, named or not; a closed one isn't needed.
        let mut closed = b.accounts[0].clone();
        closed.id = "old cash".into();
        closed.archived = true;
        b.accounts.push(closed);
        assert!(forecast_for_accounts(&b, "2026-12-06", "2027-03-06", &["cash".into(), "card".into()]).unwrap().ahead.whole_budget);
    }

    #[test]
    fn what_is_scheduled_or_already_spent_is_not_counted_again() {
        let mut b = new_budget();
        // Rent paid early this month; next month's entered already.
        b.transactions.push(spend("dec rent", "2026-12-03", Some("rent"), -150_000));
        b.transactions.push(spend("jan rent", "2027-01-20", Some("rent"), -100_000));
        // The insurance and the salary are scheduled.
        let schedule = |id: &str, next: &str, frequency: &str, t: Transaction| crate::schedules::Schedule { extra: Default::default(),
            id: id.into(), next_date: Some(next.into()), anchor_date: next.into(), frequency: frequency.into(), paused: false, transaction: t };
        b.extra.insert("schedules".into(), serde_json::to_value(vec![
            schedule("insurance", "2027-02-15", "yearly", spend("i", "2027-02-15", Some("insurance"), -60_000)),
            schedule("salary", "2026-12-28", "monthly", spend("s", "2026-12-28", None, 400_000)),
        ]).unwrap());
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(planned(&f), vec![
            ("2027-01-25", -50_000, Some("rent")),
            ("2027-02-25", -150_000, Some("rent")),
        ]);
        // Three salaries are scheduled over the three months: nothing more to add.
        assert_eq!((f.ahead.income, f.ahead.income_monthly), (0, 400_000));
        assert_eq!((f.ahead.payday, f.ahead.payday_typed), (Some(28), true), "a typed payday shows all the same");
        assert_eq!(f.events.iter().filter(|e| e.schedule_id.as_deref() == Some("salary")).map(|e| e.income).sum::<i64>(), 1_200_000);
    }

    #[test]
    fn history_leaves_out_what_its_months_spent_on_bills_not_what_the_bills_have_left() {
        let mut b = sample();
        b.categories.extend([
            category("rent", "Bills", 150_000, Some(json!({"goal_type":"NEED","goal_cadence":1,"goal_cadence_frequency":1,"goal_day":25}))),
            category("insurance", "Bills", 60_000, Some(json!({"goal_type":"NEED","goal_cadence":13,"goal_cadence_frequency":1,"goal_target_date":"2027-02-15"}))),
        ]);
        // Three months of rent and groceries; the yearly insurance wasn't due in them.
        for (i, month) in ["2026-09", "2026-10", "2026-11"].iter().enumerate() {
            b.transactions.push(spend(&format!("rent{i}"), &format!("{month}-01"), Some("rent"), -150_000));
            b.transactions.push(spend(&format!("food{i}"), &format!("{month}-10"), Some("food"), -50_000));
        }
        // This month's rent is paid; January's is partly entered.
        b.transactions.push(spend("dec rent", "2026-12-03", Some("rent"), -150_000));
        b.transactions.push(spend("jan rent", "2027-01-20", Some("rent"), -100_000));
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        let a = &f.ahead;
        assert_eq!((a.history_months, a.history_spending, a.covered, a.everyday, a.everyday_source), (3, 200_000, 150_000, 50_000, "history"));
        assert_eq!(planned(&f), vec![
            ("2027-01-25", -50_000, Some("rent")),
            ("2027-02-15", -60_000, Some("insurance")),
            ("2027-02-25", -150_000, Some("rent")),
        ]);
    }

    #[test]
    fn a_bill_due_today_is_still_to_come_and_a_one_off_schedule_is_part_of_its_months_bill() {
        let f = forecast(&new_budget(), "2026-12-25", "2027-01-25").unwrap();
        assert_eq!(planned(&f)[0], ("2026-12-25", -150_000, Some("rent")));
        assert_eq!(f.ahead.change[0], -150_000);
        let mut b = new_budget();
        b.extra.insert("schedules".into(), serde_json::to_value(vec![crate::schedules::Schedule { extra: Default::default(),
            id: "deposit".into(), next_date: Some("2027-01-10".into()), anchor_date: "2027-01-10".into(), frequency: "never".into(), paused: false,
            transaction: spend("d", "2027-01-10", Some("rent"), -20_000) }]).unwrap());
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(planned(&f).into_iter().filter(|e| e.2 == Some("rent")).collect::<Vec<_>>(), vec![
            ("2026-12-25", -150_000, Some("rent")),
            ("2027-01-25", -130_000, Some("rent")),
            ("2027-02-25", -150_000, Some("rent")),
        ]);
    }

    #[test]
    fn income_comes_on_payday_or_spread_and_this_months_counts_what_came_in() {
        // A new budget whose first salary came on the 1st: that's its payday.
        let mut b = new_budget();
        b.extra.remove("payday");
        b.transactions.push(spend("salary", "2026-12-01", None, 400_000));
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!((f.ahead.payday, f.ahead.payday_typed), (Some(1), false));
        assert_eq!(f.ahead.planned.iter().filter(|e| e.category_id.is_none()).map(|e| (e.date.as_str(), e.amount)).collect::<Vec<_>>(),
            vec![("2027-01-01", 400_000), ("2027-02-01", 400_000), ("2027-03-01", 400_000)]);
        // Spread over the month, chosen even with a payday to learn: nothing more this month, since
        // it came in; from January, a month's income a day at a time.
        b = crate::workflows::apply(b, &json!({"type":"setForecast","payday":0})).unwrap();
        let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!((a.payday, a.payday_typed), (None, true));
        assert!(a.planned.iter().all(|e| e.category_id.is_some()));
        assert_eq!(a.change[25], -150_000 + taken(63_333, 25), "December 31st");
        let day: f64 = 12.0 / 365.0;
        assert_eq!(a.change[26], -150_000 + (400_000.0 * day - 63_333.0 * day * 26.0 + 0.5).floor() as i64, "January 1st");
        // Half of it came in: the other half over December's days left.
        let last = b.transactions.len() - 1;
        b.transactions[last].amount = 200_000;
        b.transactions[last].splits[0].amount = 200_000;
        let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!(a.change[25], -150_000 + 200_000 + taken(63_333, 25), "December 31st");
    }

    #[test]
    fn money_set_aside_in_a_savings_group_is_not_spending() {
        use crate::i18n::{tr_in, Language};
        let languages = || std::iter::once(Language::English).chain(Language::ALL_TRANSLATED);
        for group in [
            "Savings", "Saving for later", "My savings goals", "المدخرات", "ادخار للمستقبل",
            // The templates' "Savings" and the sample's "Saving for later" in other languages.
            "Poupança", "Guardando para depois", "Épargne", "Ahorros", "Risparmio", "Sparkonto", "Rücklagen",
            "Tasarruf hesabı", "Konto oszczędnościowe", "Накопительный счёт", "На будущее", "貯蓄預金", "将来の貯蓄",
            "저축 계좌", "储蓄账户", "儲蓄帳戶",
            // And names people give one themselves.
            "Ersparnisse", "Sparen", "Mes économies", "Poupanca", "Oszczędności", "Накопления", "Сбережения",
            "Birikim", "貯金", "저축", "储蓄",
        ] {
            assert!(super::savings(group), "{group}");
        }
        for language in languages() {
            for name in ["Savings", "Saving for later"] {
                assert!(super::savings(tr_in(language, name)), "{language:?}: {}", tr_in(language, name));
            }
        }
        for group in ["Bills", "Wants", "Everyday joys", "فواتير", "Reservas de viaje", "Spargel"] {
            assert!(!super::savings(group), "{group}");
        }
        // Every other group the templates and the sample give, in every language, is spending.
        for language in languages() {
            for name in ["Bills", "Needs", "Wants", "Home", "Kids", "Family time", "School", "Living", "Fun", "Business", "Essentials", "Everyday joys"] {
                assert!(!super::savings(tr_in(language, name)), "{language:?}: {}", tr_in(language, name));
            }
        }
        // The sample budget, made today: its spending is all this month, so its targets are the
        // plan, less the two in "Saving for later". So in whichever language it was made.
        let b = crate::guide::practice::sample_budget("2026-12", Some("2026-12-06"), None, None).unwrap();
        let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!((a.history_months, a.everyday, a.everyday_source), (0, 995_000, "targets"));
        for language in languages() {
            let mut b = b.clone();
            for c in &mut b.categories {
                if let Some(name) = ["Essentials", "Everyday joys", "Saving for later"].into_iter().find(|n| c.group == *n) {
                    c.group = tr_in(language, name).into();
                }
            }
            let a = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
            assert_eq!(a.everyday, 995_000, "{language:?}");
        }
    }

    #[test]
    fn the_plan_reaches_the_apps_as_json() {
        let json = serde_json::to_value(forecast(&new_budget(), "2026-12-06", "2027-01-06").unwrap()).unwrap();
        assert_eq!(json["ahead"]["everydaySource"], "targets");
        assert_eq!(json["ahead"]["planned"][0], json!({"date":"2026-12-25","amount":-150_000,"categoryId":"rent"}));
        assert_eq!(json["ahead"]["planned"][1], json!({"date":"2026-12-28","amount":400_000}));
        assert_eq!(json["ahead"]["change"].as_array().unwrap().len(), 32);
    }
}
