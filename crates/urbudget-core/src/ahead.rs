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

/// What a planned event is.
#[derive(Serialize, Debug, PartialEq, Eq, Clone, Copy, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlannedKind {
    /// A bill from a target.
    #[default]
    Bill,
    /// Income on payday.
    Income,
    /// A planned loan payment: what entered and scheduled payments leave of an installment.
    Loan,
}

/// A bill from a target on its due date, income on payday, or a planned loan payment.
#[derive(Serialize, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlannedEvent {
    /// When the cash moves: the due date, or the first future day for one already due.
    pub date: String,
    /// Negative for a bill, positive for income.
    pub amount: i64,
    /// The category whose target the bill is, or that funds the loan; none for income.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    pub kind: PlannedKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_account_id: Option<String>,
    /// The original due date when `date` isn't it (the earliest, for several).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    /// The budget account a loan payment comes from, when its plan names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_account_id: Option<String>,
    /// How many installments it stands for, when more than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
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
    /// The income a month it comes from, before scheduled income is taken off: this month's.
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
    pub bills_by_month: &'a HashMap<String, HashMap<String, i64>>,
    pub income_by_month: &'a HashMap<String, i64>,
    pub overdue_this_month: &'a HashMap<String, i64>,
    pub entries: &'a [Cow<'a, Transaction>],
    /// Planned loan payments for these accounts (funding.rs), already due ones included.
    pub loans: &'a [crate::funding::LoanPayment],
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

/// The monthly estimate is a ceiling on projected income. Entered rows
/// (including future dates) and pending occurrences reserve their share once.
pub(crate) struct IncomeProjection {
    pub month: NaiveDate,
    pub expected: i64,
    pub entered: i64,
    pub scheduled: i64,
}

impl IncomeProjection {
    pub fn remaining(&self) -> i64 {
        (self.expected - self.entered.max(0) - self.scheduled.max(0)).max(0)
    }

    pub fn payday(&self, day: u32, today: NaiveDate) -> Option<(NaiveDate, i64)> {
        let date = day_in(self.month, day)?;
        let amount = self.remaining();
        (date >= today && amount > 0).then_some((date, amount))
    }
}

pub(crate) fn typed_payday(b: &Budget) -> Option<u32> {
    b.extra.get("payday").and_then(Value::as_u64).filter(|d| *d <= 31).map(|d| d as u32)
}

pub(crate) fn expected_income(b: &Budget) -> Option<i64> {
    b.extra.get("expectedIncome").and_then(Value::as_i64).filter(|n| *n >= 0)
}

/// The budget field for expected income that changes from a later month on: `[{from, amount}]`,
/// sorted by month. A month with no pay is 0; a bonus month is a pair, there and back.
pub const INCOME_CHANGES: &str = "expectedIncomeChanges";

pub(crate) fn income_changes(b: &Budget) -> Vec<(String, i64)> {
    b.extra.get(INCOME_CHANGES).and_then(Value::as_array).into_iter().flatten()
        .filter_map(|e| Some((e.get("from")?.as_str().filter(|m| valid_month(m))?.to_owned(), e.get("amount")?.as_i64().filter(|n| *n >= 0)?)))
        .collect()
}

/// The income expected in `month` ("YYYY-MM"): the latest change from that month or before, or
/// else the budget's own figure (`expectedIncome`). An older app reads the budget's figure only.
pub fn expected_income_in(b: &Budget, month: &str) -> Option<i64> {
    let mut changes = income_changes(b);
    changes.sort_by(|a, b| a.0.cmp(&b.0));
    changes.iter().rev().find(|(from, _)| from.as_str() <= month).map(|(_, n)| *n).or_else(|| expected_income(b))
}

/// The `setExpectedIncome` workflow action: `{ amount, from? }`. Without `from` it sets the
/// budget's own figure (null clears it). With `from` it sets the income expected from that month on,
/// which must come after the current month; null takes that month's change away.
pub fn set_expected_income(b: &mut Budget, action: &Value) -> Result<(), String> {
    let amount = match &action["amount"] {
        Value::Null => None,
        v => Some(v.as_i64().filter(|n| (0..=MAX_AMOUNT).contains(n)).ok_or_else(|| crate::t!("Invalid expected income."))?),
    };
    let Some(from) = action.get("from").filter(|v| !v.is_null()) else {
        match amount {
            Some(n) => { b.extra.insert("expectedIncome".into(), serde_json::json!(n)); }
            None => { b.extra.remove("expectedIncome"); }
        }
        return Ok(());
    };
    let from = from.as_str().filter(|m| valid_month(m)).ok_or_else(|| crate::t!("Choose a valid month."))?;
    let mut list: Vec<Value> = b.extra.get(INCOME_CHANGES).and_then(Value::as_array).cloned().unwrap_or_default();
    list.retain(|e| e.get("from").and_then(Value::as_str) != Some(from));
    if let Some(n) = amount {
        if from <= crate::engine::calculation_month(b).as_str() {
            return Err(crate::t!("A change can only start after this month."));
        }
        list.push(serde_json::json!({"from": from, "amount": n}));
        list.sort_by(|a, b| a["from"].as_str().cmp(&b["from"].as_str()));
    }
    if list.is_empty() { b.extra.remove(INCOME_CHANGES); } else { b.extra.insert(INCOME_CHANGES.into(), Value::Array(list)); }
    Ok(())
}

/// `day` of the month `month` starts, or its last day in a shorter month.
pub(crate) fn day_in(month: NaiveDate, day: u32) -> Option<NaiveDate> {
    let last = month.checked_add_months(Months::new(1))?.pred_opt()?.day();
    month.with_day(day.clamp(1, last))
}

/// The day of the largest income into these accounts in the latest of the last three months with
/// any, or else in this month so far: a new budget's first salary.
fn learned_payday(b:&Budget, entries: &[Cow<Transaction>], ids: &HashSet<String>, today: NaiveDate) -> Option<u32> {
    let profits=crate::savings::interest_and_deposit_ids(b);
    let today_text = today.to_string();
    for back in [1, 2, 3, 0] {
        let month = today.with_day(1)?.checked_sub_months(Months::new(back))?.format("%Y-%m").to_string();
        let mut best: Option<(i64, &str)> = None;
        for t in entries.iter().filter(|t| t.date.starts_with(&month) && t.date <= today_text && t.transfer_account_id.is_none() && ids.contains(&t.account_id)) {
            if profits.contains(ledger::saved_id(t)) { continue; }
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

/// What each of the history months paid planned loans, by category, as Reports count it: each
/// payment to a loan (a transfer to it, or a split's leg to it) and an interest or fee line split
/// beside one (`loanCharge` from a sibling). Identified by the payment, not by category, so other
/// spending in a loan's category, fuel beside the car payment, stays everyday spending (plan 9.8).
fn loan_payments(b: &Budget, k: &Known, past: &[Month], loans: &HashSet<String>) -> Vec<HashMap<String, i64>> {
    let mut out = vec![HashMap::<String, i64>::new(); past.len()];
    if loans.is_empty() || past.is_empty() {
        return out;
    }
    let index: HashMap<&str, usize> = past.iter().enumerate().map(|(i, m)| (m.month.as_str(), i)).collect();
    let on_budget: HashMap<&str, bool> = b.accounts.iter().map(|a| (a.id.as_str(), a.on_budget())).collect();
    let on = |id: &str| on_budget.get(id).copied().unwrap_or(false);
    let payment_categories: HashSet<&str> = b.categories.iter().filter(|c| c.payment_account().is_some()).map(|c| c.id.as_str()).collect();
    let charge_for_loan = |p: &Split| p.extra.get(crate::loan_records::keys::LOAN_CHARGE)
        .is_some_and(|c| c["source"] == "sibling" && c["loanAccountId"].as_str().is_some_and(|l| loans.contains(l)));
    for t in k.entries {
        let Some(&month) = t.date.get(..7).and_then(|m| index.get(m)) else { continue };
        // The entry's budget side and the sign it sees, as Spending's (`spending::Scope::side`).
        let here = on(&t.account_id);
        let (side, direction) = match t.transfer_account_id.as_deref() {
            Some(peer) if on(peer) == here => continue,
            Some(_) if here => (t.account_id.as_str(), 1),
            Some(peer) => (peer, -1),
            None if here => (t.account_id.as_str(), 1),
            None => continue,
        };
        if !k.ids.contains(side) {
            continue;
        }
        let to_loan = t.transfer_account_id.as_deref().is_some_and(|peer| loans.contains(peer) || loans.contains(t.account_id.as_str()));
        for p in t.splits.iter().filter(|p| to_loan || charge_for_loan(p)) {
            let amount = p.amount * direction;
            let category = match ledger::classify(t, p, amount) {
                ledger::Flow::Expense(c) if !payment_categories.contains(c) => c,
                ledger::Flow::Uncategorized => ledger::UNCATEGORIZED_CATEGORY,
                _ => continue,
            };
            *out[month].entry(category.to_owned()).or_default() -= amount;
        }
    }
    out
}

/// Whether a category's target (the month's version) asks for anything in `month` ("YYYY-MM"):
/// not before the month it starts, nor in a month it's snoozed.
pub(crate) fn asks_in(c: &Category, month: &str) -> bool {
    if crate::targets::snoozed_in(c, month) { return false; }
    let Some(goal) = c.extra.get("goal").filter(|g| g.is_object()) else { return true };
    let created = goal.get("goal_creation_month").and_then(Value::as_str).and_then(|s| s.get(..7)).unwrap_or("");
    month >= created
}

/// The average a month over `months`, or 0 with none.
fn average_of(months: &[Month], pick: impl Fn(&Month) -> i64) -> i64 {
    if months.is_empty() { 0 } else { months.iter().map(pick).sum::<i64>() / months.len() as i64 }
}

pub(crate) fn ahead(b: &Budget, k: &Known) -> Result<Ahead, String> {
    let whole = b.accounts.iter().filter(|a| a.in_cash_forecast() && !a.archived).all(|a| k.ids.contains(&a.id));
    let this_month = k.today.with_day(1).ok_or_else(|| crate::t!("Invalid date"))?;
    let ahead_months = months(k.today, k.through);
    // The months the forecast spans, for a monthly share of what it knows: at least one.
    let span = (ahead_months.len() as i64 - 1).max(1);
    // Moves between two of the chosen accounts don't change their total.
    let events: Vec<&ForecastEvent> = k.events.iter()
        .filter(|e| k.ids.contains(&e.account_id) && !e.peer_id.as_ref().is_some_and(|p| k.ids.contains(p)))
        .collect();
    // A planned loan's schedule is part of its history below, which comes off once.
    let schedules = forecast_treatment::schedules(b)?;
    let loans = &schedules.planned;
    let scheduled_spending: i64 = events.iter()
        .filter(|e| e.schedule_id.as_ref().is_some_and(|s| !loans.schedules.contains(s))).map(|e| e.spending).sum();
    let this_key = this_month.format("%Y-%m").to_string();

    // Full months of history: those that started on or after the budget's first transaction.
    let on_budget: HashSet<&str> = b.accounts.iter().filter(|a| a.in_cash_forecast()).map(|a| a.id.as_str()).collect();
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
    let (history_spending, history_income) = (average_of(past, |m| m.spending), average_of(past, |m| m.income - m.deposit_income));

    // The plan: targets that are spending, each as a bill on its due dates or spread over the month.
    // A schedule that repeats in a category already says what it costs and when, as a planned
    // loan's plan does for the category it pays from; a one-off one is part of its month's bill,
    // as anything entered is, and of a spread target's months.
    let mut one_off: HashMap<String, i64> = HashMap::new();
    for e in events.iter().filter(|e| e.schedule_id.as_ref().is_some_and(|s| schedules.one_off.contains(s))) {
        for (category, spending) in &e.by_category {
            *one_off.entry(category.clone()).or_default() += spending;
        }
    }
    // A monthly share, as scheduled spending's is below.
    for amount in one_off.values_mut() { *amount = (*amount).max(0) / span; }
    let mut target_spending: i64 = 0;
    let mut treatments = vec![];
    let mut monthly_targets = BTreeMap::<String, i64>::new();
    let mut bill_categories = BTreeMap::<String, Vec<&str>>::new();
    let mut planned = vec![];
    // A bill: a need with dates of its own, not spread over the month, counted on its due days.
    // A repeating schedule in its category doesn't stand for it: what the schedule enters in the
    // bill's month comes off it below, as anything entered does, and a month it enters nothing
    // in (a payment that starts in April, a refund) leaves the bill whole. A planned loan's plan
    // does stand for it.
    let bill = |c: &Category| -> Option<serde_json::Map<String, Value>> {
        if forecast_treatment::shape(c).is_some() || c.target <= 0 || c.payment_account().is_some() || c.hidden()
            || schedules.planned.categories.contains(&c.id) {
            return None;
        }
        // Savings builders and balances stay in the accounts; debt payments are for later.
        c.extra.get("goal").and_then(Value::as_object).filter(|g| g.get("goal_type").and_then(Value::as_str).unwrap_or("MF") == "NEED").cloned()
    };
    for base in b.categories.iter().filter(|_| whole) {
        // Each month reads the target in effect then: the base, or a change from a later month
        // (target_changes.rs). The everyday figure is one a month, this month's.
        let current = targets::for_month(base, &this_key);
        // A target spread over the month counts as its Forecast treatment says: by default a plain
        // one is spending unless its group is savings, and a need is spending.
        if let Some(part) = forecast_treatment::contribution(&current, &schedules, &one_off)?.filter(|_| asks_in(&current, &this_key)) {
            target_spending = target_spending.saturating_add(part.amount);
            treatments.push(part);
        }
        for month in &ahead_months {
            let key = month.format("%Y-%m").to_string();
            let version = targets::for_month(base, &key);
            let c = &*version;
            // A target that starts later, or is snoozed that month, asks nothing of it: neither its
            // spread share nor its bill, and the category's history stays in everyday spending.
            if !asks_in(c, &key) { continue; }
            if let Some(part) = forecast_treatment::contribution(c, &schedules, &one_off)? {
                *monthly_targets.entry(key.clone()).or_default() += part.amount;
            }
            if bill(c).is_none() { continue };
            bill_categories.entry(key.clone()).or_default().push(&base.id);
            let Some(due) = targets::target_due(c, &key) else { continue };
            let Ok(due) = NaiveDate::parse_from_str(&due.date, "%Y-%m-%d") else { continue };
            // A bill due today is still to come: counted tomorrow, so today stays the actual balance.
            let Some(date) = (if due == k.today { k.today.succ_opt() } else { Some(due) }) else { continue };
            if date < k.today || date > k.through { continue; }
            // Reports already include *all* entered rows in the current month. An overdue
            // schedule moves cash tomorrow, but belongs to the month it was due.
            let current = *month == this_month;
            let coming = k.bills_by_month.get(&key).and_then(|m| m.get(&c.id)).copied().unwrap_or(0);
            let already = coming + if current {
                now.categories.get(&c.id).copied().unwrap_or(0)
                    + k.overdue_this_month.get(&c.id).copied().unwrap_or(0)
            } else { 0 };
            let amount = (c.target - already.max(0)).max(0);
            if amount > 0 {
                planned.push(PlannedEvent { date: date.to_string(), amount: -amount, category_id: Some(c.id.clone()),
                    due_date: (date != due).then(|| due.to_string()), ..Default::default() });
            }
        }
    }
    // Planned loans' payments in the history months, which the plans now stand for: loans paid off
    // in the window included, other spending in a loan's category not.
    let paid = loan_payments(b, k, past, &loans.accounts);
    let months_back = (past.len() as i64).max(1);
    // What the history months spent in those categories, which the bills now stand for, less any
    // loan payment in them, which comes off once below. (Their bills themselves can't stand in:
    // they're less what's already spent, and a yearly one would count as if it came every month.)
    let history_bills = |month: &str| past.iter().zip(&paid).map(|(m, loan)| bill_categories.get(month).into_iter().flatten()
        .map(|id| m.categories.get(*id).copied().unwrap_or(0) - loan.get(*id).copied().unwrap_or(0)).sum::<i64>())
        .sum::<i64>() / months_back;
    let history_loans = paid.iter().map(|loan| loan.values().sum::<i64>()).sum::<i64>() / months_back;
    // Scheduled spending in a month's bill categories: their history comes off instead (the bill
    // and what's entered stand for it), so it isn't taken off twice.
    let scheduled_bills = |month: &str| -> i64 {
        let Some(ids) = bill_categories.get(month) else { return 0 };
        events.iter().filter(|e| e.schedule_id.as_ref().is_some_and(|s| !loans.schedules.contains(s)))
            .flat_map(|e| e.by_category.iter()).filter(|(id, _)| ids.contains(&id.as_str()))
            .map(|(_, n)| *n).sum::<i64>().max(0) / span
    };
    let today_text = k.today.to_string();
    let through_text = k.through.to_string();
    for p in k.loans.iter().filter(|p| p.date.as_str() <= through_text.as_str() && p.date.as_str() > today_text.as_str()) {
        planned.push(PlannedEvent {
            date: p.date.clone(),
            amount: -p.amount,
            category_id: p.category_id.clone(),
            kind: PlannedKind::Loan,
            loan_account_id: Some(p.loan_account_id.clone()),
            due_date: (p.due_date != p.date).then(|| p.due_date.clone()),
            source_account_id: p.source_account_id.clone(),
            count: (p.count > 1).then_some(p.count),
        });
    }

    // Everyday spending: from the targets at first, then a third more from each month of history.
    let covered = (scheduled_spending / span - scheduled_bills(&this_key)).max(0) + history_bills(&this_key).max(0) + history_loans.max(0);
    let from_history = (history_spending - covered).max(0);
    let (suggested, source) = suggestion(history_months, from_history, target_spending);
    // Typed for the whole budget: some of its accounts go by their own history alone.
    let typed = b.extra.get("forecastEveryday").and_then(Value::as_i64).filter(|n| whole && *n >= 0);
    let (everyday, everyday_typed) = typed.map_or((suggested, false), |n| (n, true));

    // Income: what the budget expects each month (its figure, or a change from a later month on),
    // or else what came in, less what's scheduled.
    let expected_in = |month: NaiveDate| expected_income_in(b, &month.format("%Y-%m").to_string()).filter(|_| whole);
    let income_source = match expected_in(this_month) {
        Some(_) => "expected",
        None if history_months > 0 => "history",
        None => "none",
    };
    let income_in = |month: NaiveDate| match expected_in(month) {
        Some(n) => n,
        None if history_months > 0 => history_income,
        None => 0,
    };
    // Never move earned or scheduled income between months. In this month
    // Reports has already included entered rows dated later than today.
    let projection = |month: NaiveDate| IncomeProjection {
        month,
        expected: income_in(month),
        entered: if month == this_month { now.income - now.deposit_income } else { 0 },
        scheduled: k.income_by_month.get(&month.format("%Y-%m").to_string()).copied().unwrap_or(0),
    };
    let income = ahead_months.iter().map(|m| projection(*m).remaining()).max().unwrap_or(0);
    // 1 to 31, or 0 for spread over the month.
    let typed_payday = typed_payday(b);
    let payday = match typed_payday {
        Some(0) => None,
        Some(day) => Some(day),
        None => learned_payday(b,k.entries, k.ids, k.today),
    };
    if let Some(day) = payday {
        for month in &ahead_months {
            let Some((date, amount)) = projection(*month).payday(day, k.today) else { continue };
            if date <= k.through {
                planned.push(PlannedEvent { date: date.to_string(), amount, kind: PlannedKind::Income, ..Default::default() });
            }
        }
    }
    planned.sort_by(|a, b| a.date.cmp(&b.date).then(b.amount.cmp(&a.amount)));

    // The balance's change by each day's end: what's planned on or before it, and the even share of
    // everyday spending and spread income for each day since today. Spread income is this month's
    // rest over its days left, then the month's share each day.
    let mut by_day: BTreeMap<&str, i64> = BTreeMap::new();
    for e in &planned { *by_day.entry(e.date.as_str()).or_default() += e.amount; }
    // Re-evaluate both the spread amount and the excluded bill history for each month.
    let mut daily = BTreeMap::new();
    for month in &ahead_months {
        let key = month.format("%Y-%m").to_string();
        let history = (history_spending - (scheduled_spending / span - scheduled_bills(&key)).max(0) - history_loans.max(0) - history_bills(&key).max(0)).max(0);
        let amount = typed.unwrap_or_else(|| suggestion(history_months, history, monthly_targets.get(&key).copied().unwrap_or(0)).0);
        daily.insert((month.year(), month.month()), amount as f64 * 12.0 / 365.0);
    }
    let mut spending_so_far = 0.0;
    let mut income_so_far = 0.0;
    let mut income_daily = BTreeMap::new();
    for &month in &ahead_months {
        let last = crate::calendar::month_end(month);
        let days = if month == this_month { (last - k.today).num_days() } else { i64::from(last.day()) };
        let rate = if payday.is_none() && days > 0 { projection(month).remaining() as f64 / days as f64 } else { 0.0 };
        income_daily.insert((month.year(), month.month()), rate);
    }
    let mut change = vec![];
    let mut sum = 0i64;
    let mut day = Some(k.today);
    while let Some(d) = day.filter(|d| *d <= k.through) {
        sum += by_day.get(d.to_string().as_str()).copied().unwrap_or(0);
        if d > k.today {
            spending_so_far += daily[&(d.year(), d.month())];
            income_so_far += income_daily[&(d.year(), d.month())];
        }
        change.push(sum + (income_so_far - spending_so_far + 0.5).floor() as i64);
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
        income_monthly: income_in(this_month),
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
    fn income_expected_from_a_later_month_comes_on_that_months_payday() {
        // A raise to 500 from February: January's payday brings 400, February's 500.
        let b = crate::workflows::apply(new_budget(), &json!({"type": "setExpectedIncome", "from": "2027-02", "amount": 500_000})).unwrap();
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        let paid = |date: &str| f.ahead.planned.iter().find(|e| e.kind == super::PlannedKind::Income && e.date == date).map(|e| e.amount);
        assert_eq!((paid("2027-01-28"), paid("2027-02-28")), (Some(400_000), Some(500_000)));
        assert_eq!((f.ahead.income_monthly, f.ahead.income_source), (400_000, "expected"));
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
    fn a_target_counts_from_the_month_it_starts_and_not_in_a_month_it_is_snoozed() {
        let groceries = |b: &mut Budget, field: &str, value: &str| {
            let c = b.categories.iter_mut().find(|c| c.id == "groceries").unwrap();
            c.extra.get_mut("goal").unwrap()[field] = json!(value);
        };
        let normal = forecast(&new_budget(), "2026-12-06", "2027-03-06").unwrap().ahead;
        // Snoozed in December: this month's targets are Food's alone.
        let mut b = new_budget();
        groceries(&mut b, "goal_snoozed_at", "2026-12-06");
        assert_eq!(forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead.target_spending, 20_000);
        // Starting in February: December and January leave it out, February on are as before.
        let mut b = new_budget();
        groceries(&mut b, "goal_creation_month", "2027-02-01");
        let later = forecast(&b, "2026-12-06", "2027-03-06").unwrap().ahead;
        assert_eq!(later.target_spending, 20_000);
        // What the month's days take: the balance at its start less the balance at its end.
        // December 31st is day 25, January 31st day 56, February 28th day 84.
        let spent = |a: &super::Ahead, from: usize, to: usize| a.change[from] - a.change[to];
        assert!(spent(&later, 25, 56) + 40_000 < spent(&normal, 25, 56), "January spends less");
        assert!((spent(&later, 56, 84) - spent(&normal, 56, 84)).abs() <= 1, "February is the same");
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
    fn a_repeating_schedule_covers_a_bill_only_in_the_months_it_pays() {
        let mut b = new_budget();
        let schedule = |id: &str, next: &str, t: Transaction| crate::schedules::Schedule { extra: Default::default(),
            id: id.into(), next_date: Some(next.into()), anchor_date: next.into(), frequency: "monthly".into(), paused: false, transaction: t };
        let rent = |f: &crate::reports::Forecast| planned(f).into_iter().filter(|p| p.2 == Some("rent")).map(|p| (p.0.to_owned(), p.1)).collect::<Vec<_>>();
        // A monthly 1,500.00 payment that starts in February: December and January still have the bill.
        b.extra.insert("schedules".into(), serde_json::to_value(vec![
            schedule("rent", "2027-02-25", spend("r", "2027-02-25", Some("rent"), -150_000)),
        ]).unwrap());
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(rent(&f), vec![("2026-12-25".into(), -150_000), ("2027-01-25".into(), -150_000)]);
        // The payment counted once, as entries; the plan's everyday spending is the same as without it.
        let without = forecast(&new_budget(), "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(f.ahead.everyday, without.ahead.everyday);
        // A 100.00 refund each month leaves every bill whole.
        b.extra.insert("schedules".into(), serde_json::to_value(vec![
            schedule("refund", "2026-12-10", spend("f", "2026-12-10", Some("rent"), 10_000)),
        ]).unwrap());
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(rent(&f).len(), 3);
        assert!(rent(&f).iter().all(|p| p.1 == -150_000));
        // 1,000.00 of it each month from December: the bills are what's left of it.
        b.extra.insert("schedules".into(), serde_json::to_value(vec![
            schedule("part", "2026-12-20", spend("p", "2026-12-20", Some("rent"), -100_000)),
        ]).unwrap());
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(rent(&f), vec![("2026-12-25".into(), -50_000), ("2027-01-25".into(), -50_000), ("2027-02-25".into(), -50_000)]);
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
        // B02: today is the actual balance; a bill due today counts on the first future day,
        // with its original due date.
        let f = forecast(&new_budget(), "2026-12-25", "2027-01-25").unwrap();
        assert_eq!(planned(&f)[0], ("2026-12-26", -150_000, Some("rent")));
        assert_eq!(f.ahead.planned[0].due_date.as_deref(), Some("2026-12-25"));
        assert_eq!(f.ahead.change[0], 0);
        assert!(f.ahead.change[1] <= -150_000);
        // A forecast that ends today has no future day to count it on.
        assert!(forecast(&new_budget(), "2026-12-25", "2026-12-25").unwrap().ahead.planned.iter().all(|e| e.category_id.as_deref() != Some("rent")));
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
        // This month's the same: a one-off still to come is part of December's bill.
        let f = forecast(&b, "2027-01-06", "2027-02-06").unwrap();
        assert_eq!(planned(&f).into_iter().filter(|e| e.2 == Some("rent")).collect::<Vec<_>>(), vec![
            ("2027-01-25", -130_000, Some("rent")),
        ]);
        // Split with another category, only rent's own part is rent's.
        let schedules = b.extra.get_mut("schedules").unwrap();
        let t = &mut schedules[0]["transaction"];
        t["amount"] = json!(-50_000);
        let mut other = t["splits"][0].clone();
        other["categoryId"] = json!("food");
        other["amount"] = json!(-30_000);
        t["splits"].as_array_mut().unwrap().push(other);
        let f = forecast(&b, "2026-12-06", "2027-03-06").unwrap();
        assert_eq!(planned(&f).into_iter().filter(|e| e.2 == Some("rent")).map(|e| e.1).collect::<Vec<_>>(), vec![-150_000, -130_000, -150_000]);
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
        assert_eq!(a.change[26], -150_000 + (400_000.0 / 31.0 - 63_333.0 * day * 26.0 + 0.5).floor() as i64, "January 1st");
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
        assert_eq!(json["ahead"]["planned"][0], json!({"date":"2026-12-25","amount":-150_000,"categoryId":"rent","kind":"bill"}));
        assert_eq!(json["ahead"]["planned"][1], json!({"date":"2026-12-28","amount":400_000,"kind":"income"}));
        assert_eq!(json["dueNow"], json!([]));
        assert_eq!(json["ahead"]["change"].as_array().unwrap().len(), 32);
    }
}

/// B02 on the shared fixture (`shared/fixtures/forecast-due-now.json`): today is the actual
/// balance; what is due and not entered counts once on the first future day with its original due
/// date; backlog is grouped; income already due is listed, never counted; a planned loan adds only
/// what its schedule leaves; each side of a transfer belongs to its own account.
#[cfg(test)]
mod due_now {
    use crate::domain::Budget;
    use crate::reports::{forecast, forecast_for_accounts, Forecast};
    use serde_json::{json, Value};

    const FIXTURE: &str = include_str!("../../../shared/fixtures/forecast-due-now.json");

    fn fixture() -> (Value, Budget) {
        let f: Value = serde_json::from_str(FIXTURE).unwrap();
        let b = serde_json::from_value(f["budget"].clone()).unwrap();
        crate::domain::validate(&b).unwrap();
        (f, b)
    }

    /// (opening, first future point, closing) of the known transactions, as the clients add them.
    fn known(f: &Forecast, ids: &[&str], first: &str) -> (i64, i64, i64) {
        let mine = |id: &str| ids.contains(&id);
        let opening: i64 = f.balances.iter().filter(|(id, _)| mine(id)).map(|(_, n)| n).sum();
        let events = f.events.iter().filter(|e| mine(&e.account_id) && !e.peer_id.as_deref().is_some_and(mine));
        let (mut by_first, mut closing) = (opening, opening);
        for e in events {
            closing += e.amount;
            if e.date.as_str() <= first { by_first += e.amount; }
        }
        (opening, by_first, closing)
    }

    #[test]
    fn the_forecast_counts_what_is_due_now_once_on_the_first_future_day() {
        let (fx, b) = fixture();
        let (today, through) = (fx["today"].as_str().unwrap(), fx["through"].as_str().unwrap());
        let e = &fx["expected"];
        let f = forecast(&b, today, through).unwrap();
        let first = e["firstFutureDay"].as_str().unwrap();
        assert_eq!(known(&f, &["cash", "savings"], first),
            (e["opening"].as_i64().unwrap(), e["firstFuturePoint"].as_i64().unwrap(), e["knownClosing"].as_i64().unwrap()));
        // Nothing is dated today or before: point zero is the actual balance.
        assert!(f.events.iter().all(|e| e.date.as_str() > today));
        assert_eq!(f.ahead.change[0], 0);
        let due: Vec<Value> = f.due_now.iter().map(|d| json!({"kind": d.kind, "scheduleId": d.schedule_id, "dueDate": d.due_date,
            "latest": d.latest, "count": d.count, "amount": d.amount, "date": d.date})).collect();
        assert_eq!(Value::Array(due), e["dueNow"]);
        // The backlog is one event with its count and earliest due date.
        let phone: Vec<_> = f.events.iter().filter(|e| e.schedule_id.as_deref() == Some("phone")).collect();
        assert_eq!(phone.iter().map(|e| (e.date.as_str(), e.amount, e.due_date.as_deref(), e.count)).collect::<Vec<_>>(),
            vec![(first, -15000, Some("2026-10-10"), Some(3)), ("2027-01-10", -5000, None, None)]);
        // A 350 schedule and a 450 plan: 100 more each month, once.
        let loans: Vec<Value> = f.ahead.planned.iter().filter(|p| p.kind == super::PlannedKind::Loan)
            .map(|p| json!({"date": p.date, "amount": p.amount})).collect();
        assert_eq!(Value::Array(loans), e["plannedLoan"]);
        let forecast_closing = f.closing_balances.values().sum::<i64>() + f.ahead.change.last().unwrap();
        assert_eq!(forecast_closing, e["forecastClosing"].as_i64().unwrap());
        // The engine's output is the fixture's, for the clients' own projections.
        // UPDATE_FIXTURES=1 writes it after a deliberate change.
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            let mut updated = fx.clone();
            updated["forecast"] = serde_json::to_value(&f).unwrap();
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../shared/fixtures/forecast-due-now.json");
            std::fs::write(path, serde_json::to_string_pretty(&updated).unwrap() + "\n").unwrap();
            return;
        }
        assert_eq!(serde_json::to_value(&f).unwrap(), fx["forecast"], "regenerate `forecast` in the fixture");
    }

    #[test]
    fn each_side_of_a_due_transfer_belongs_to_its_own_account() {
        let (fx, b) = fixture();
        let (today, through) = (fx["today"].as_str().unwrap(), fx["through"].as_str().unwrap());
        let first = fx["expected"]["firstFutureDay"].as_str().unwrap();
        for (id, key) in [("cash", "cashOnly"), ("savings", "savingsOnly")] {
            let e = &fx["expected"][key];
            let f = forecast_for_accounts(&b, today, through, &[id.into()]).unwrap();
            assert_eq!(known(&f, &[id], first),
                (e["opening"].as_i64().unwrap(), e["firstFuturePoint"].as_i64().unwrap(), e["knownClosing"].as_i64().unwrap()), "{id}");
            let mv = f.due_now.iter().find(|d| d.schedule_id.as_deref() == Some("move")).unwrap();
            assert_eq!((mv.account_id.as_str(), mv.amount), (id, if id == "cash" { -20000 } else { 20000 }));
            // A loan paid from checking is planned only where checking is.
            assert_eq!(f.ahead.planned.iter().any(|p| p.kind == super::PlannedKind::Loan), id == "cash");
            assert!(f.due_now.iter().all(|d| d.schedule_id.as_deref() != Some("phone") || id == "cash"));
        }
    }

    #[test]
    fn a_forecast_ending_today_lists_what_is_due_without_counting_it() {
        let (fx, b) = fixture();
        let today = fx["today"].as_str().unwrap();
        let f = forecast(&b, today, today).unwrap();
        assert!(f.events.is_empty());
        assert_eq!(f.due_now.len(), 4);
        assert!(f.due_now.iter().all(|d| d.date.is_none()));
        assert_eq!(f.closing_balances, f.balances);
    }

    #[test]
    fn the_first_future_day_rolls_over_the_month_and_year() {
        let (_, mut b) = fixture();
        b.extra.insert("schedules".into(), json!([{"id": "rent", "nextDate": "2026-12-31", "anchorDate": "2026-01-31",
            "frequency": "monthly", "paused": false, "transaction": {"id": "rent-t", "date": "2026-12-31", "accountId": "cash",
            "payee": "Landlord", "memo": "", "amount": -100000, "status": "uncleared", "splits": [{"categoryId": "rent", "amount": -100000}]}}]));
        b.extra.remove("loans");
        b.categories.retain(|c| c.id != "auto");
        let f = forecast(&b, "2026-12-31", "2027-02-28").unwrap();
        assert_eq!(f.events.iter().map(|e| (e.date.as_str(), e.due_date.as_deref())).collect::<Vec<_>>(),
            vec![("2027-01-01", Some("2026-12-31")), ("2027-01-31", None), ("2027-02-28", None)]);
    }

    #[test]
    fn historical_loan_payments_leave_the_everyday_estimate_once() {
        let (_, mut b) = fixture();
        b.extra.remove("schedules");
        b.extra["loans"][0]["payoffPlan"].as_object_mut().unwrap().remove("linkedScheduleId");
        b.extra["loans"][0]["payoffPlan"].as_object_mut().unwrap().remove("firstScheduleDate");
        let entry = |id: &str, date: &str, category: &str, amount: i64, peer: Option<&str>| -> crate::domain::Transaction {
            serde_json::from_value(json!({"id": id, "date": date, "accountId": "cash", "payee": "", "memo": "", "amount": -amount,
                "status": "cleared", "splits": [{"categoryId": category, "amount": -amount}], "transferAccountId": peer,
                "transferStatus": peer.map(|_| "cleared")})).unwrap()
        };
        for (n, month) in ["2026-09", "2026-10", "2026-11"].iter().enumerate() {
            b.transactions.push(entry(&format!("loan{n}"), &format!("{month}-20"), "auto", 45000, Some("car")));
            b.transactions.push(entry(&format!("phone{n}"), &format!("{month}-01"), "phone", 5000, None));
        }
        let a = forecast(&b, "2026-12-17", "2027-03-17").unwrap().ahead;
        // 500 a month was spent; the loan's 450 is planned on its own dates, so 50 is everyday.
        assert_eq!((a.history_months, a.history_spending, a.everyday), (3, 50000, 5000));
    }
}
