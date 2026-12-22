//! Brief 06 (Request 36; Request 41 for which accounts are loans): the reads the payoff screens
//! need beside brief 05's quotes (`loan_reads`), so every client shows the same figures and
//! makes the same decisions. Nothing here changes the budget: saving goes through
//! `loan_writes` and brief 01's review.
//!
//! - `loanSchedule`: a quote (`loan_reads::summary`, or `plan_preview` for a draft plan) with
//!   its payment rows, for the planner's chart and schedule: `current` is the saved plan's (or a
//!   planless loan's terms'), `projected` the scenario's or the draft's. The rows come from the
//!   same timeline and solver as the quote, so the chart can't disagree with the figures.
//! - `loanPlanSetup`: what setting up or changing a plan decides: a suggested first due date and
//!   why, the payment category with the loans it already funds (by name) and the target a link
//!   would replace, the monthly transfers into the loan that could be linked, the accounts a
//!   payment can come from, and for a draft plan the exact funding sets `loanSavePlan` needs.
//! - `loanCompare`: several debts paid from one fixed monthly amount: every minimum first, then
//!   what's left to one debt at a time, highest rate or smallest balance first, with the order
//!   fixed at the start and stable tie breaks (`web/public/assets/debts.js`). Each debt's
//!   installments are its own projection's (an overdue one paid now, each on the plan's due day),
//!   so a debt paid at its minimum is paid off when its plan says. Read-only: choosing a strategy
//!   changes nothing.
//! - `loanUncharged`: this month's payments into a loan without a plan whose month has no
//!   interest charge yet, by the core classifier (`loan_charges`), never by a flag alone.
//! - `loanReshapeSetup`: the loan-payment review sheet (03a's proposal): what reshaping a
//!   payment's lines asks for (each cost line's charge type, the estimates it replaces) and,
//!   with the answers, what `loanReshapePayment` would change, read with `edit_preview`'s own
//!   `sections.loans` (`loan_writes::section`) and what the loan owes before and after.
//! - `loanStatementSetup`: a lender's charge that says no month, split by the person into one
//!   installment's statement (`loanRepairCharge`'s `useStatement`).
//! - `loanRepairChoices`: the answers to what a loan's quote says needs a look, each as the typed
//!   writes that make it (05's `loanWaive`, `loanRestoreWaiver`, `loanRepairCharge`,
//!   `loanAllocate`, `loanKeepCoverage`): waive a missing charge's components, restore a waiver,
//!   remove the estimate a confirmed charge replaces, choose the payment that covers a scheduled
//!   transfer, settle a late scheduled extra, and remove one estimate from the register.
use crate::calendar;
use crate::domain::Budget;
use crate::loan_charges::{self, ChargeIndex};
use crate::loan_reads::{self, context, invalid, text, Basis, LoanRead, Scenario};
use crate::loan_records::{self, LoanState, PayoffPlan, PlanMode};
use crate::loan_timeline;
use crate::loan_writes::{goal_members, name_of};
use crate::loans::{self, Projection, Terms};
use crate::t;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The reads this module answers, through `commands::read`.
pub const METHODS: &[&str] = &["loanSchedule", "loanPlanSetup", "loanCompare", "loanUncharged", "loanReshapeSetup", "loanStatementSetup", "loanRepairChoices"];

pub fn read(b: &Budget, method: &str, p: &Value) -> Result<Value, String> {
    let encode = |v: Result<Value, serde_json::Error>| v.map_err(|e| e.to_string());
    match method {
        "loanSchedule" => encode(serde_json::to_value(schedule(b, p)?)),
        "loanPlanSetup" => encode(serde_json::to_value(setup(b, p)?)),
        "loanCompare" => encode(serde_json::to_value(compare(b, p)?)),
        "loanUncharged" => Ok(json!({"transactionIds": uncharged(b, p)?})),
        "loanReshapeSetup" => encode(serde_json::to_value(reshape_setup(b, p)?)),
        "loanStatementSetup" => encode(serde_json::to_value(statement_setup(b, p)?)),
        "loanRepairChoices" => encode(serde_json::to_value(repair_choices(b, p)?)),
        _ => Err(format!("Unknown engine method: {method}")),
    }
}

// ---------- loanSchedule ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRead {
    pub quote: LoanRead,
    /// The saved plan's payments, or a planless loan's at its terms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Projection>,
    /// The payments with the read's scenario or draft plan; absent when there is neither.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projected: Option<Projection>,
    /// With both: what `projected` saves on `current`, in interest and in monthly payments
    /// (`current − projected`; below zero when it costs more or takes longer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interest_saved: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub months_saved: Option<i64>,
}

/// The payment rows behind a quote: the timeline of `plan` (the saved one when `None`) projected
/// at the quote's regular amount, or for a planless loan its terms from the quote's first date.
fn rows(b: &Budget, quote: &LoanRead, plan: Option<&PayoffPlan>, lump: i64) -> Option<Projection> {
    let estimate = quote.estimate.as_ref()?;
    let entry = loan_records::loan_for(b, &quote.loan_account_id)?;
    let record = entry.record.as_ref().filter(|_| entry.state == LoanState::Ready)?;
    match quote.basis {
        Basis::Terms => {
            let terms = record.terms();
            let extra = estimate.regular_monthly.saturating_sub(terms.monthly_payment).max(0);
            loans::project_with(quote.owed, &terms, &estimate.first_due_date, extra, lump).ok()
        }
        Basis::Plan | Basis::Preview => {
            let plan = plan.or(record.payoff_plan.as_ref())?;
            let timeline = loan_timeline::build(b, record, plan, &quote.as_of_date).ok()?;
            timeline.project(estimate.regular_monthly, lump).ok().map(|(_, rows)| rows)
        }
    }
}

/// `loanSchedule`: `loanSummary`'s parameters (with `plan`, `loanPlanPreview`'s) and the rows.
pub fn schedule(b: &Budget, p: &Value) -> Result<ScheduleRead, String> {
    let draft: Option<PayoffPlan> = match p.get("plan").filter(|v| !v.is_null()) {
        Some(v) => Some(serde_json::from_value(v.clone()).map_err(|_| invalid())?),
        None => None,
    };
    let scenario: Scenario = match p.get("scenario").filter(|v| !v.is_null()) {
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| invalid())?,
        None => Scenario::default(),
    };
    let quote = if draft.is_some() { loan_reads::plan_preview(b, p)? } else { loan_reads::summary(b, p)? };
    let changed = draft.is_some() || scenario.accepted_monthly.is_some() || scenario.payoff_by.is_some() || scenario.lump > 0;
    // The saved arrangement, read the way the header reads it (no scenario).
    let base = json!({"accountId": quote.loan_account_id, "asOfDate": quote.as_of_date});
    let saved = loan_reads::summary(b, &base)?;
    let current = rows(b, &saved, None, 0);
    let projected = if !changed {
        None
    } else if let Some(plan) = &draft {
        rows(b, &quote, Some(plan), scenario.lump)
    } else if quote.basis == Basis::Plan {
        // The saved plan with the scenario's changes, as `loan_reads::summary` lays them over it.
        let mut plan = loan_records::loan_for(b, &quote.loan_account_id).and_then(|e| e.plan().cloned());
        if let Some(plan) = plan.as_mut() {
            if let Some(monthly) = scenario.accepted_monthly {
                plan.accepted_monthly = monthly;
            }
            if let Some(by) = &scenario.payoff_by {
                plan.payoff_by = Some(by.clone());
                plan.mode = PlanMode::Deadline;
            }
        }
        plan.and_then(|plan| rows(b, &quote, Some(&plan), scenario.lump))
    } else {
        rows(b, &quote, None, scenario.lump)
    };
    let both = current.as_ref().zip(projected.as_ref());
    let interest_saved = both.map(|(c, p)| c.total_interest - p.total_interest);
    let months_saved = both.map(|(c, p)| c.months as i64 - p.months as i64);
    Ok(ScheduleRead { quote, current, projected, interest_saved, months_saved })
}

// ---------- loanPlanSetup ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestBasis {
    /// The saved plan's first open installment.
    Plan,
    /// The one active monthly transfer into the loan.
    Schedule,
    /// The day of the month of the last payment into the loan.
    LastPayment,
    /// Nothing to go by: the first of next month. Check it against a statement.
    NextMonth,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub first_due_date: String,
    pub due_day: u32,
    pub basis: SuggestBasis,
    /// Only a guess: the person confirms the date (plan 9.1).
    pub approximate: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub account_id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryView {
    pub id: String,
    pub name: String,
    /// Its stored monthly target (zero for a loan goal).
    pub target: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal_type: Option<String>,
    /// The loans its `LOAN` goal funds now, by name.
    pub members: Vec<Member>,
}

/// A category whose funded loans the draft changes: `loanSavePlan` needs `after` in `funding`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingChange {
    pub category_id: String,
    pub category_name: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
    /// `after` by name, in the same order.
    pub members: Vec<Member>,
    /// The ordinary target the loan goal replaces: its monthly amount and goal kind, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces_target: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces_goal: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_date: Option<String>,
    pub anchor_date: String,
    /// What leaves the paying account each time (positive).
    pub amount: i64,
    pub account_id: String,
    pub paused: bool,
    /// Already linked to this loan's saved plan.
    pub linked: bool,
    /// Linked to another loan's plan: it can't serve this one.
    pub linked_elsewhere: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub account_id: String,
    pub as_of_date: String,
    pub state: Option<LoanState>,
    /// The saved terms' required payment, fees and payment category; absent without terms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_payment: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_fees: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<PayoffPlan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<CategoryView>,
    pub funding: Vec<FundingChange>,
    pub schedules: Vec<ScheduleView>,
    pub sources: Vec<Member>,
}

/// Which loans each category funds (`loan_writes::funded`), leaving out a loan with no payment
/// category. With a draft, `loan`'s own plan and payment category are the draft's, as saving them
/// would leave them.
fn funded(b: &Budget, loan: &str, draft: Option<(&PayoffPlan, &str)>) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = crate::loan_writes::funded(b);
    out.remove("");
    if let Some((plan, category)) = draft {
        out.retain(|_, loans| {
            loans.remove(loan);
            !loans.is_empty()
        });
        if plan.fund_from_category && !category.is_empty() {
            out.entry(category.to_owned()).or_default().insert(loan.to_owned());
        }
    }
    out
}

fn members(b: &Budget, ids: impl IntoIterator<Item = String>) -> Vec<Member> {
    ids.into_iter().map(|id| Member { name: name_of(b, &id), account_id: id }).collect()
}

/// Whether `t` moves money into `loan` (a transfer to it, either side).
fn pays_into(t: &crate::domain::Transaction, loan: &str) -> bool {
    (t.transfer_account_id.as_deref() == Some(loan) && t.amount < 0) || (t.account_id == loan && t.amount > 0 && t.transfer_account_id.is_some())
}

fn suggestion(b: &Budget, loan: &str, as_of: &str, schedules: &[ScheduleView]) -> Option<Suggestion> {
    let today = calendar::parse_date(as_of).ok()?;
    let at = |date: &str, basis: SuggestBasis, approximate: bool| {
        let day = date.get(8..10)?.parse::<u32>().ok()?;
        Some(Suggestion { first_due_date: date.to_owned(), due_day: day, basis, approximate })
    };
    // A saved plan: its first open installment, or the next one when everything is paid so far.
    if let Some(due) = loan_reads::summary(b, &json!({"accountId": loan, "asOfDate": as_of})).ok()
        .filter(|r| r.basis == Basis::Plan)
        .and_then(|r| r.first_open.map(|i| i.due_date).or(r.estimate.map(|e| e.first_due_date)))
    {
        return at(&due, SuggestBasis::Plan, false);
    }
    let active: Vec<&ScheduleView> = schedules.iter().filter(|s| !s.paused && !s.linked_elsewhere && s.next_date.is_some()).collect();
    if let [only] = active.as_slice() {
        return at(only.next_date.as_deref()?, SuggestBasis::Schedule, true);
    }
    // The day of the last payment, in the month after this one.
    let last = crate::ledger::transactions(b).iter().filter(|t| t.date.as_str() <= as_of && pays_into(t, loan))
        .map(|t| t.date.clone()).max();
    let next_month = calendar::next_day(calendar::month_end(today)).ok()?;
    if let Some(day) = last.as_deref().and_then(|d| d.get(8..10)).and_then(|d| d.parse::<u32>().ok()) {
        let date = calendar::clamp_day(next_month, day);
        return Some(Suggestion { first_due_date: date.to_string(), due_day: day, basis: SuggestBasis::LastPayment, approximate: true });
    }
    at(&next_month.to_string(), SuggestBasis::NextMonth, true)
}

/// `loanPlanSetup {accountId, asOfDate, plan?, terms?}`: `plan` and `terms` (only its
/// `categoryId` is read) are the draft `loanSavePlan` would save.
pub fn setup(b: &Budget, p: &Value) -> Result<Setup, String> {
    let loan = text(p, "accountId")?;
    let context = context(p)?;
    let as_of = context.as_of_date.as_str();
    let draft: Option<PayoffPlan> = match p.get("plan").filter(|v| !v.is_null()) {
        Some(v) => Some(serde_json::from_value(v.clone()).map_err(|_| invalid())?),
        None => None,
    };
    let entry = loan_records::loan_for(b, loan);
    let record = entry.as_ref().and_then(|e| e.record.clone());
    let saved = entry.as_ref().and_then(|e| e.plan().cloned());
    // The payment category: a terms edit's in the same save, else the saved terms'.
    let category_id = match p.get("terms").filter(|v| !v.is_null()) {
        Some(terms) => terms.get("categoryId").and_then(Value::as_str).map(str::to_owned).ok_or_else(invalid)?,
        None => record.as_ref().map(|r| r.category_id.clone()).unwrap_or_default(),
    };
    let linked_here = saved.as_ref().and_then(|p| p.linked_schedule_id.clone());
    let linked_other: BTreeSet<String> = loan_records::read_loans(b).into_iter()
        .filter(|e| e.account_id.as_deref() != Some(loan))
        .filter_map(|e| e.plan().and_then(|p| p.linked_schedule_id.clone()))
        .collect();
    // Monthly whole transfers into the loan: the ones a plan can link.
    let schedules: Vec<ScheduleView> = crate::schedules::read(b)?.into_iter()
        .filter(|s| s.frequency == "monthly" && s.transaction.transfer_account_id.as_deref() == Some(loan) && s.transaction.amount < 0)
        .map(|s| ScheduleView {
            linked: linked_here.as_deref() == Some(s.id.as_str()),
            linked_elsewhere: linked_other.contains(&s.id),
            amount: s.transaction.amount.saturating_abs(),
            account_id: s.transaction.account_id.clone(),
            next_date: s.next_date.clone(),
            anchor_date: s.anchor_date.clone(),
            paused: s.paused,
            id: s.id,
        })
        .collect();
    // A category's target as of the planner's day: the base, or a change from a later month in
    // effect then (target_changes.rs). Linking a loan replaces it, changes and all.
    let category = b.categories.iter().find(|c| !category_id.is_empty() && c.id == category_id)
        .map(|c| (c, crate::targets::for_month(c, as_of)))
        .map(|(c, now)| CategoryView {
            id: c.id.clone(),
            name: c.name.clone(),
            target: now.target,
            goal_type: now.extra.get("goal").and_then(|g| g["goal_type"].as_str()).map(str::to_owned),
            members: members(b, goal_members(c).unwrap_or_default()),
        });
    // What a draft changes: every category whose confirmed set would differ from what it funds.
    let mut funding = vec![];
    if let Some(draft) = &draft {
        let was = funded(b, loan, None);
        let now = funded(b, loan, Some((draft, category_id.as_str())));
        let ids: BTreeSet<&String> = was.keys().chain(now.keys()).collect();
        for id in ids {
            let Some(c) = b.categories.iter().find(|c| &c.id == id) else { continue };
            let want = now.get(id).cloned().unwrap_or_default();
            let have = goal_members(c).unwrap_or_default();
            if have == want {
                continue;
            }
            let now = crate::targets::for_month(c, as_of);
            let ordinary = goal_members(c).is_none() && (now.target > 0 || now.extra.contains_key("goal"));
            funding.push(FundingChange {
                category_id: c.id.clone(),
                category_name: c.name.clone(),
                before: have.into_iter().collect(),
                members: members(b, want.iter().cloned()),
                after: want.into_iter().collect(),
                replaces_target: ordinary.then_some(now.target),
                replaces_goal: if ordinary { now.extra.get("goal").and_then(|g| g["goal_type"].as_str()).map(str::to_owned) } else { None },
            });
        }
    }
    let sources = b.accounts.iter().filter(|a| crate::accounts::payment_source(a))
        .map(|a| Member { account_id: a.id.clone(), name: a.name.clone() }).collect();
    Ok(Setup {
        account_id: loan.to_owned(),
        as_of_date: as_of.to_owned(),
        state: entry.as_ref().map(|e| e.state),
        monthly_payment: record.as_ref().map(|r| r.monthly_payment),
        monthly_fees: record.as_ref().map(|r| r.monthly_fees),
        plan: saved,
        suggestion: record.as_ref().and_then(|_| suggestion(b, loan, as_of, &schedules)),
        category,
        funding,
        schedules,
        sources,
    })
}

// ---------- loanCompare ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Strategy {
    /// Avalanche: highest rate first; equal rates, smaller balance first.
    HighestRate,
    /// Snowball: smallest balance first; equal balances, higher rate first.
    SmallestBalance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Excluded {
    /// A tracked balance with no loan details: it shows, but nothing can be worked out.
    NoTerms,
    NeedsRepair,
    NewerVersion,
    PaidOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CompareUnavailable {
    /// The monthly amount doesn't cover every minimum.
    Short,
    /// A debt never goes down at this amount.
    Never,
    /// More than 100 years.
    TooLong,
    /// No debt to compare.
    NoDebts,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareDebt {
    pub account_id: String,
    pub name: String,
    pub owed: i64,
    /// The annual rate at the start, in thousandths of a percent.
    pub rate: i64,
    pub minimum: i64,
    /// Its place in the strategy's order, from 0; the order is fixed at the start.
    pub rank: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payoff_date: Option<String>,
    pub payments: usize,
    pub interest: i64,
    pub fees: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payoff_date: Option<String>,
    pub months: usize,
    pub interest: i64,
    pub fees: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedDebt {
    pub account_id: String,
    pub name: String,
    pub owed: i64,
    pub reason: Excluded,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub as_of_date: String,
    /// The 1st of next month: the monthly amount starts here. Until then each debt is paid only
    /// what's due, an overdue installment on the as-of day, as its own projection pays it.
    pub start: String,
    pub strategy: Strategy,
    pub limit: i64,
    /// Every minimum together.
    pub required: i64,
    /// What the limit leaves after the minimums each month from `start`, for the first debt in order.
    pub extra: i64,
    /// Account IDs in the strategy's order.
    pub order: Vec<String>,
    /// In the order they were given (entry order), each with its `rank`.
    pub debts: Vec<CompareDebt>,
    pub excluded: Vec<ExcludedDebt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<Outcome>,
    /// Paying only the minimums, for comparison.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimums_only: Option<Outcome>,
    /// With both: the interest the strategy saves on paying only the minimums
    /// (`minimums_only.interest − total.interest`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interest_saved: Option<i64>,
    /// What the limit leaves over in the month the last debt is paid off.
    pub leftover: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<CompareUnavailable>,
}

struct Debt {
    id: String,
    owed: i64,
    terms: Terms,
    /// Its first installment's original due date, where its own projection starts: a planned
    /// loan's first open installment (`Timeline::start`, an overdue one included), else the 1st
    /// of next month, as a loan without a plan projects its terms. The next ones follow a month
    /// apart, dated as `loans::project_installments` dates them.
    first_due: chrono::NaiveDate,
    due_day: u32,
    /// What that first installment already received, and whether its interest and fees are
    /// already in `owed`.
    credited: i64,
    charged: bool,
}

/// One installment of a debt in a comparison.
struct Due {
    /// Its original due date: its interest is at that day's rate.
    date: String,
    /// The day it's paid: its due date, or the as-of day once that has passed (plan 9.8).
    paid: String,
    /// The month it's paid in, counted from the as-of month.
    month: i64,
}

impl Debt {
    fn due(&self, index: usize, as_of: chrono::NaiveDate) -> Result<Due, CompareUnavailable> {
        let date = u32::try_from(index).ok().and_then(|k| calendar::monthly_date(self.first_due, self.due_day, k).ok())
            .ok_or(CompareUnavailable::TooLong)?;
        let paid = date.max(as_of);
        Ok(Due { date: date.to_string(), paid: paid.to_string(), month: calendar::months_between(as_of, paid) })
    }
}

struct Run {
    /// The day each debt's last payment is made.
    paid_off: Vec<Option<String>>,
    payments: Vec<usize>,
    interest: Vec<i64>,
    fees: Vec<i64>,
    /// How long the longest debt takes, in months as a plan counts its payments left: from the
    /// first month with a payment through its last, each overdue installment one more.
    months: usize,
    leftover: i64,
}

/// Month by month from the as-of month, every debt's installments in the month they're paid (an
/// overdue one on the as-of day, so in this month), as its own projection has them: interest and
/// fees, then every minimum (or what's owed, if less), then with `order` whatever is left of
/// `monthly` down the order. The rest of this month pays only what's due: the monthly amount
/// starts on the 1st of next month. Without `order`, the minimums alone.
fn run(debts: &[Debt], as_of: chrono::NaiveDate, monthly: i64, order: Option<&[usize]>) -> Result<Run, CompareUnavailable> {
    let n = debts.len();
    let mut owed: Vec<i64> = debts.iter().map(|d| d.owed).collect();
    // Each debt's next installment.
    let mut next = vec![0usize; n];
    let mut out = Run { paid_off: vec![None; n], payments: vec![0; n], interest: vec![0; n], fees: vec![0; n], months: 0, leftover: 0 };
    let mut first_month = None;
    // Each debt's installments paid this month, and the month of its last.
    let mut now = vec![0usize; n];
    let mut last_month = vec![0i64; n];
    let mut month = 0;
    while owed.iter().any(|&o| o > 0) {
        if month >= 1200 {
            return Err(CompareUnavailable::TooLong);
        }
        // This month in rounds of one installment per debt: several only for overdue ones.
        loop {
            let mut rows: Vec<Option<Due>> = Vec::with_capacity(n);
            for (i, d) in debts.iter().enumerate() {
                if owed[i] <= 0 {
                    rows.push(None);
                    continue;
                }
                if next[i] >= 1200 {
                    return Err(CompareUnavailable::TooLong);
                }
                rows.push(Some(d.due(next[i], as_of)?).filter(|due| due.month <= month));
            }
            if rows.iter().all(Option::is_none) {
                break;
            }
            first_month.get_or_insert(month);
            // The first installment has its charge already when the plan says so, and what it
            // already received counts toward its minimum and toward covering that charge.
            let first = |i: usize| next[i] == 0;
            let (mut interest, mut fees, mut due, mut pay) = (vec![0; n], vec![0; n], vec![0; n], vec![0; n]);
            for (i, row) in rows.iter().enumerate() {
                let Some(row) = row else { continue };
                if !(first(i) && debts[i].charged) {
                    interest[i] = loans::interest(owed[i], loans::rate_at(&debts[i].terms, &row.date));
                    fees[i] = debts[i].terms.monthly_fees;
                }
                due[i] = owed[i] + interest[i] + fees[i];
                let minimum = if first(i) { (debts[i].terms.monthly_payment - debts[i].credited).max(0) } else { debts[i].terms.monthly_payment };
                pay[i] = minimum.min(due[i]);
            }
            let mut left = monthly - pay.iter().sum::<i64>();
            if let Some(order) = order.filter(|_| month > 0) {
                for &i in order {
                    if left <= 0 {
                        break;
                    }
                    if rows[i].is_some() {
                        let more = left.min(due[i] - pay[i]);
                        pay[i] += more;
                        left -= more;
                    }
                }
            }
            // A debt that still owes and didn't go down. With the rollover, a month in which every
            // owing debt is stuck repeats forever; otherwise only one charged at least the whole
            // amount. Before next month the monthly amount hasn't started: it may still be enough.
            let owing = (0..n).filter(|&i| owed[i] > 0).count();
            let paying = rows.iter().flatten().count();
            let stuck: Vec<usize> = (0..n)
                .filter(|&i| rows[i].is_some() && pay[i] < due[i] && pay[i] + if first(i) { debts[i].credited } else { 0 } <= interest[i] + fees[i])
                .collect();
            let never = match order {
                None => !stuck.is_empty(),
                Some(_) if month == 0 => false,
                Some(_) if stuck.len() == paying && paying == owing => !stuck.is_empty(),
                Some(_) => stuck.iter().any(|&i| interest[i] + fees[i] >= monthly),
            };
            if never {
                return Err(CompareUnavailable::Never);
            }
            for (i, row) in rows.into_iter().enumerate() {
                let Some(row) = row else { continue };
                owed[i] = due[i] - pay[i];
                out.interest[i] += interest[i];
                out.fees[i] += fees[i];
                out.payments[i] += 1;
                next[i] += 1;
                last_month[i] = month;
                if month == 0 {
                    now[i] += 1;
                }
                if owed[i] <= 0 {
                    out.paid_off[i] = Some(row.paid);
                }
            }
            out.leftover = if month > 0 { left.max(0) } else { 0 };
            if month > 0 {
                break;
            }
        }
        month += 1;
    }
    let first = first_month.unwrap_or(0);
    out.months = (0..n).filter(|&i| out.payments[i] > 0)
        .map(|i| (last_month[i] - first + 1) as usize + now[i].saturating_sub(1)).max().unwrap_or(0);
    Ok(out)
}

fn outcome(run: &Run) -> Outcome {
    Outcome {
        payoff_date: run.paid_off.iter().flatten().max().cloned(),
        months: run.months,
        interest: run.interest.iter().sum(),
        fees: run.fees.iter().sum(),
    }
}

/// The strategy's order over `debts`, fixed from their starting balances and rates; exact ties
/// keep the order they were given in.
pub fn priority(owed: &[i64], rates: &[i64], strategy: Strategy) -> Vec<usize> {
    let mut order: Vec<usize> = (0..owed.len()).filter(|&i| owed[i] > 0).collect();
    order.sort_by(|&a, &b| match strategy {
        Strategy::HighestRate => rates[b].cmp(&rates[a]).then(owed[a].cmp(&owed[b])).then(a.cmp(&b)),
        Strategy::SmallestBalance => owed[a].cmp(&owed[b]).then(rates[b].cmp(&rates[a])).then(a.cmp(&b)),
    });
    order
}

/// `loanCompare {asOfDate, limit, strategy, accountIds?}`. Without `accountIds`, every open
/// account that is a loan (`accounts::loan_capable`), in the budget's account order.
pub fn compare(b: &Budget, p: &Value) -> Result<Comparison, String> {
    let context = context(p)?;
    let as_of = context.as_of_date.clone();
    let limit = p.get("limit").and_then(Value::as_i64).filter(|l| (0..=loan_records::MAX_MONEY).contains(l)).ok_or_else(invalid)?;
    let strategy: Strategy = serde_json::from_value(p.get("strategy").cloned().unwrap_or(json!("highestRate"))).map_err(|_| invalid())?;
    let balances = crate::accounts::balances(b)?;
    let ids: Vec<String> = match p.get("accountIds").filter(|v| !v.is_null()) {
        Some(v) => {
            let ids: Vec<String> = serde_json::from_value(v.clone()).map_err(|_| invalid())?;
            let unique: BTreeSet<&String> = ids.iter().collect();
            if unique.len() != ids.len() || ids.iter().any(|id| !b.accounts.iter().any(|a| &a.id == id)) {
                return Err(invalid());
            }
            ids
        }
        None => b.accounts.iter()
            .filter(|a| !a.archived && crate::accounts::loan_capable(b, a, balances.get(&a.id).copied().unwrap_or(a.opening_balance)))
            .map(|a| a.id.clone()).collect(),
    };
    let today = context.today()?;
    let start = calendar::next_day(calendar::month_end(today))?;
    let mut debts = vec![];
    let mut excluded = vec![];
    for id in &ids {
        let read = loan_reads::summary(b, &json!({"accountId": id, "asOfDate": as_of}))?;
        let entry = loan_records::loan_for(b, id);
        // What the quote says is owed (with estimates not yet saved); the balance for the rest.
        let readable = entry.as_ref().is_some_and(|e| e.automatic());
        let owed = if readable { read.owed } else { -(balances.get(id).copied().unwrap_or(0)) };
        let reason = match (&entry, read.state) {
            (None, _) => Some(Excluded::NoTerms),
            (_, LoanState::Unsupported) => Some(Excluded::NewerVersion),
            (_, LoanState::Repair) => Some(Excluded::NeedsRepair),
            (Some(e), _) if e.record.is_none() => Some(Excluded::NeedsRepair),
            _ if owed <= 0 => Some(Excluded::PaidOff),
            _ => None,
        };
        match (reason, entry.and_then(|e| e.record)) {
            (None, Some(record)) => {
                // Counted from where its own projection starts, so its months are its plan's: an
                // overdue installment is paid now and each one on the plan's due day.
                let opening = (read.basis == Basis::Plan).then(|| loan_timeline::for_loan(b, id, &as_of).ok()).flatten()
                    .filter(|t| !t.incomplete)
                    .and_then(|t| t.start())
                    .and_then(|(due, credited, charged)| Some((calendar::parse_date(&due).ok()?, credited, charged)));
                // A short first month must not change the contracted day of later payments.
                let due_day = opening.and_then(|_| record.payoff_plan.as_ref()).map_or(1, |p| p.due_day);
                let (first_due, credited, charged) = opening.unwrap_or((start, 0, false));
                debts.push(Debt { id: id.clone(), owed, terms: record.terms(), first_due, due_day, credited, charged });
            }
            (reason, _) => excluded.push(ExcludedDebt { account_id: id.clone(), name: name_of(b, id), owed, reason: reason.unwrap_or(Excluded::NoTerms) }),
        }
    }
    let start_day = start.to_string();
    let rates: Vec<i64> = debts.iter().map(|d| loans::rate_at(&d.terms, &start_day)).collect();
    let owed: Vec<i64> = debts.iter().map(|d| d.owed).collect();
    let order = priority(&owed, &rates, strategy);
    let required: i64 = debts.iter().map(|d| d.terms.monthly_payment).sum();
    let mut comparison = Comparison {
        as_of_date: as_of,
        start: start_day,
        strategy,
        limit,
        required,
        extra: (limit - required).max(0),
        order: order.iter().map(|&i| debts[i].id.clone()).collect(),
        debts: vec![],
        excluded,
        total: None,
        minimums_only: None,
        interest_saved: None,
        leftover: 0,
        unavailable: None,
    };
    let rank: BTreeMap<usize, usize> = order.iter().enumerate().map(|(at, &i)| (i, at)).collect();
    let listed = |run: Option<&Run>| -> Vec<CompareDebt> {
        debts.iter().enumerate().map(|(i, d)| CompareDebt {
            account_id: d.id.clone(),
            name: name_of(b, &d.id),
            owed: d.owed,
            rate: rates[i],
            minimum: d.terms.monthly_payment,
            rank: rank.get(&i).copied().unwrap_or(i),
            payoff_date: run.and_then(|r| r.paid_off[i].clone()),
            payments: run.map_or(0, |r| r.payments[i]),
            interest: run.map_or(0, |r| r.interest[i]),
            fees: run.map_or(0, |r| r.fees[i]),
        }).collect()
    };
    if debts.is_empty() {
        comparison.unavailable = Some(CompareUnavailable::NoDebts);
        return Ok(comparison);
    }
    if limit < required {
        comparison.debts = listed(None);
        comparison.unavailable = Some(CompareUnavailable::Short);
        return Ok(comparison);
    }
    comparison.minimums_only = run(&debts, today, required, None).ok().map(|r| outcome(&r));
    match run(&debts, today, limit, Some(&order)) {
        Ok(r) => {
            comparison.debts = listed(Some(&r));
            comparison.total = Some(outcome(&r));
            comparison.leftover = r.leftover;
            comparison.interest_saved = comparison.minimums_only.as_ref().zip(comparison.total.as_ref())
                .map(|(minimums, total)| minimums.interest - total.interest);
        }
        Err(why) => {
            comparison.debts = listed(None);
            comparison.unavailable = Some(why);
        }
    }
    Ok(comparison)
}

// ---------- loanUncharged ----------

/// `loanUncharged {accountId, asOfDate}`: this month's payments into a loan whose month the
/// legacy rule still charges and no charge covers yet, for **Add** (`applyLoanPayments`).
/// Empty for a planned month (its repairs say what is missing), once any charge covers the month,
/// and when the charge Add would post (`loans::legacy_charge`, on the first of these payments'
/// days) is nothing: no rate and no fees, nothing owed, or interest that rounds to 0.
pub fn uncharged(b: &Budget, p: &Value) -> Result<Vec<String>, String> {
    let loan = text(p, "accountId")?;
    let context = context(p)?;
    let as_of = context.as_of_date.as_str();
    let month = &as_of[..7];
    let entry = loan_records::loan_for(b, loan);
    let Some(record) = entry.as_ref().filter(|e| e.automatic()).and_then(|e| e.record.as_ref()) else { return Ok(vec![]) };
    if !loans::posts_legacy_interest(entry.as_ref(), month) {
        return Ok(vec![]);
    }
    if ChargeIndex::new(b).month_covered(loan, month) || b.transactions.iter().any(|t| t.id == loan_charges::legacy_id(loan, month)) {
        return Ok(vec![]);
    }
    let payments: Vec<_> = crate::ledger::transactions(b).into_iter()
        .filter(|t| t.date.starts_with(month) && t.date.as_str() <= as_of && pays_into(t, loan))
        .collect();
    let mut ids: Vec<String> = payments.iter().map(|t| crate::ledger::saved_id(t).to_owned()).collect();
    ids.dedup();
    let Some(first) = payments.iter().map(|t| t.date.as_str()).min() else { return Ok(vec![]) };
    let new: std::collections::HashSet<String> = ids.iter().cloned().collect();
    if loans::legacy_charge(b, &record.terms(), first, &new) <= 0 {
        return Ok(vec![]);
    }
    Ok(ids)
}

// ---------- loanReshapeSetup ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReshapeShape {
    /// A whole transfer to the loan: its costs become their own lines.
    Split,
    /// A split payment: its cost lines become one statement charge on the loan.
    Collapse,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateRow {
    pub transaction_id: String,
    pub date: String,
    pub interest: i64,
    pub fees: i64,
    pub escrow: i64,
    pub unclassified: i64,
    /// Its parts added up: `interest + fees + escrow + unclassified`.
    pub total: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostLine {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReshapeResult {
    pub owed_before: i64,
    pub owed_after: i64,
    /// `edit_preview`'s `sections.loans` for this change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReshapeSetup {
    pub transaction_id: String,
    pub loan_account_id: String,
    pub shape: ReshapeShape,
    /// The installment the payment counts for: it stays the same.
    pub due_date: String,
    /// What leaves the paying account: it stays the same.
    pub gross: i64,
    /// Generated estimates of that installment a split can replace.
    pub estimates: Vec<EstimateRow>,
    /// A split payment's cost lines, for a collapse.
    pub cost_lines: Vec<CostLine>,
    /// What a collapse folds back into the payment: the cost lines added up.
    pub cost_total: i64,
    /// With the answers (`costs` and `replaces`, or `chargeId`): what saving would change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<ReshapeResult>,
}

/// `loanReshapeSetup {loanAccountId, transactionId, asOfDate, costs?, replaces?, legId?, chargeId?}`.
pub fn reshape_setup(b: &Budget, p: &Value) -> Result<ReshapeSetup, String> {
    let loan = text(p, "loanAccountId")?;
    let id = text(p, "transactionId")?;
    let context = context(p)?;
    let as_of = context.as_of_date.as_str();
    let entry = loan_records::loan_for(b, loan).ok_or_else(invalid)?;
    if entry.plan().is_none() {
        return Err(t!("Missing plan"));
    }
    let t = b.transactions.iter().find(|t| t.id == id).ok_or_else(invalid)?;
    let whole = t.transfer_account_id.as_deref() == Some(loan) && t.amount < 0 && t.splits.len() == 1;
    let leg = t.splits.iter().position(|s| crate::ledger::transfer(s) == Some(loan));
    let (shape, due, cost_lines) = if whole {
        let saved = loan_records::header_allocations(t).into_iter()
            .find(|a| a.loan_account_id == loan && a.due_date.is_some()).and_then(|a| a.due_date);
        let due = match saved {
            Some(due) => due,
            None => loan_timeline::for_loan(b, loan, as_of.max(t.date.as_str())).map_err(|_| invalid())?
                .applied.iter().find(|a| a.transaction_id == t.id)
                .and_then(|a| a.installments.keys().next().cloned()).ok_or_else(invalid)?,
        };
        (ReshapeShape::Split, due, vec![])
    } else if let (None, Some(at)) = (&t.transfer_account_id, leg) {
        let allocations = loan_records::split_allocations(&t.splits[at]);
        let due = allocations.iter().find_map(|a| a.due_date.clone()).ok_or_else(invalid)?;
        let costs: BTreeSet<&String> = allocations.iter().flat_map(|a| a.cost_leg_ids.iter()).collect();
        let lines = t.splits.iter().filter(|s| loan_records::leg_id(s).is_some_and(|l| costs.contains(&l.to_owned())))
            .map(|s| CostLine { leg_id: loan_records::leg_id(s).map(str::to_owned), category_id: s.category_id.clone(), amount: s.amount.saturating_abs() })
            .collect();
        (ReshapeShape::Collapse, due, lines)
    } else {
        return Err(invalid());
    };
    let estimates = b.transactions.iter().filter_map(|x| {
        let ch = loan_records::header_charge(x)?;
        (ch.source == loan_records::ChargeSource::Generated && ch.loan_account_id == loan && ch.due_date == due).then(|| EstimateRow {
            transaction_id: x.id.clone(), date: x.date.clone(),
            interest: ch.interest, fees: ch.fees, escrow: ch.escrow, unclassified: ch.unclassified,
            total: ch.interest + ch.fees + ch.escrow + ch.unclassified,
        })
    }).collect();
    let step = match shape {
        ReshapeShape::Split if p.get("costs").is_some_and(|c| c.as_array().is_some_and(|c| !c.is_empty())) => Some(json!({
            "transactionId": id, "loanAccountId": loan, "shape": "split", "costs": p["costs"],
            "replaces": p.get("replaces").cloned().unwrap_or(json!([])), "legId": p.get("legId").cloned().unwrap_or(Value::Null),
        })),
        ReshapeShape::Collapse if p.get("chargeId").is_some_and(Value::is_string) => Some(json!({
            "transactionId": id, "loanAccountId": loan, "shape": "collapse", "chargeId": p["chargeId"],
        })),
        _ => None,
    };
    let preview = match step {
        None => None,
        Some(mut step) => {
            if step["legId"].is_null() {
                step.as_object_mut().map(|o| o.remove("legId"));
            }
            let after = crate::loan_writes::reshape(b.clone(), &step)?;
            let owed = |b: &Budget| loan_reads::summary(b, &json!({"accountId": loan, "asOfDate": as_of})).map(|r| r.owed);
            Some(ReshapeResult { owed_before: owed(b)?, owed_after: owed(&after)?, section: crate::loan_writes::section(b, &after) })
        }
    };
    Ok(ReshapeSetup {
        transaction_id: id.to_owned(),
        loan_account_id: loan.to_owned(),
        shape,
        due_date: due,
        gross: t.amount.saturating_abs(),
        estimates,
        cost_total: cost_lines.iter().map(|l| l.amount).sum(),
        cost_lines,
        preview,
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementSetup {
    pub transaction_id: String,
    pub loan_account_id: String,
    pub date: String,
    /// The charge: what the lender's row took from the loan.
    pub amount: i64,
    /// The installments it can be the statement of, nearest first is `due_date`.
    pub due_dates: Vec<String>,
    /// The installment asked about, or the one nearest the charge's date.
    pub due_date: String,
    /// Generated estimates of that installment the statement can replace.
    pub estimates: Vec<EstimateRow>,
    /// With the parts (`interest`, `fees`, `escrow`, `unclassified`, adding up to `amount`) and
    /// `replaces`: what `loanRepairCharge`'s `useStatement` would change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<ReshapeResult>,
}

/// `loanStatementSetup` (04's lender's row, 05's `UnknownCharge` review): a debit on a planned loan
/// that says no month becomes one installment's statement, split by the person into interest, fees,
/// escrow and other charges, replacing the estimates they choose (`useStatement`). Reads only.
pub fn statement_setup(b: &Budget, p: &Value) -> Result<StatementSetup, String> {
    let loan = text(p, "loanAccountId")?;
    let id = text(p, "transactionId")?;
    let context = context(p)?;
    let as_of = context.as_of_date.as_str();
    let entry = loan_records::loan_for(b, loan).ok_or_else(invalid)?;
    let plan = entry.plan().ok_or_else(|| t!("Missing plan"))?;
    let t = b.transactions.iter().find(|t| t.id == id).ok_or_else(invalid)?;
    let statement = loan_records::header_charge(t);
    if t.account_id != loan || t.transfer_account_id.is_some() || t.amount >= 0
        || t.splits.iter().any(|s| crate::ledger::transfer(s).is_some())
        || statement.as_ref().is_some_and(|c| c.source == loan_records::ChargeSource::Generated)
    {
        return Err(invalid());
    }
    let timeline = loan_timeline::for_loan(b, loan, as_of.max(t.date.as_str())).map_err(|_| invalid())?;
    let day = |d: &str| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok();
    let on = day(&t.date).ok_or_else(invalid)?;
    let mut due_dates: Vec<String> = timeline.installments.iter().map(|i| i.due_date.clone())
        .filter(|d| day(d).is_some_and(|d| (d - on).num_days().abs() <= 62)).collect();
    due_dates.sort_by_key(|d| day(d).map_or(i64::MAX, |d| (d - on).num_days().abs()));
    let due = match p.get("dueDate").and_then(Value::as_str) {
        Some(d) if loan_records::on_plan_calendar(plan, d) => d.to_owned(),
        Some(_) => return Err(invalid()),
        None => due_dates.first().cloned().ok_or_else(invalid)?,
    };
    let estimates = b.transactions.iter().filter_map(|x| {
        let ch = loan_records::header_charge(x)?;
        (ch.source == loan_records::ChargeSource::Generated && ch.loan_account_id == loan && ch.due_date == due).then(|| EstimateRow {
            transaction_id: x.id.clone(), date: x.date.clone(),
            interest: ch.interest, fees: ch.fees, escrow: ch.escrow, unclassified: ch.unclassified,
            total: ch.interest + ch.fees + ch.escrow + ch.unclassified,
        })
    }).collect();
    let part = |key: &str| p.get(key).and_then(Value::as_i64).unwrap_or(0);
    let parts = ["interest", "fees", "escrow", "unclassified"].map(part);
    let amount = t.amount.saturating_abs();
    // A statement is the whole charge: its parts add up to it, none below nothing.
    let preview = if parts.iter().all(|x| *x >= 0) && parts.iter().sum::<i64>() == amount && p.get("interest").is_some() {
        let step = json!({
            "loanAccountId": loan, "dueDate": due, "action": "useStatement", "transactionId": id,
            "interest": parts[0], "fees": parts[1], "escrow": parts[2], "unclassified": parts[3],
            "replaces": p.get("replaces").cloned().unwrap_or(json!([])),
        });
        let after = crate::loan_writes::repair_charge(b.clone(), &step)?;
        let owed = |b: &Budget| loan_reads::summary(b, &json!({"accountId": loan, "asOfDate": as_of})).map(|r| r.owed);
        Some(ReshapeResult { owed_before: owed(b)?, owed_after: owed(&after)?, section: crate::loan_writes::section(b, &after) })
    } else {
        None
    };
    due_dates.sort();
    Ok(StatementSetup { transaction_id: id.to_owned(), loan_account_id: loan.to_owned(), date: t.date.clone(), amount, due_dates, due_date: due, estimates, preview })
}

// ---------- loanRepairChoices ----------

/// One typed write an answer makes. `needsId` names the parameter that takes a fresh `adj-` ID
/// the client makes once, before its preview, and reuses on retry (loan-records.md).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Write {
    pub method: &'static str,
    pub params: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_id: Option<&'static str>,
}

impl Write {
    fn new(method: &'static str, params: Value) -> Self {
        Self { method, params, needs_id: None }
    }
    fn with_id(method: &'static str, params: Value, key: &'static str) -> Self {
        Self { method, params, needs_id: Some(key) }
    }
}

/// A saved waiver, restorable from the installment it waives.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaiverRow {
    pub id: String,
    pub due_date: String,
    pub component: loan_records::AdjustmentComponent,
    pub amount: i64,
    pub restore: Write,
}

/// One component of a missing charge and the writes that waive it (the rest is estimated in the
/// same change, so waiving one part never drops another).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingPart {
    pub component: loan_records::ChargeComponent,
    pub amount: i64,
    pub waive: Vec<Write>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingRow {
    pub due_date: String,
    pub components: Vec<MissingPart>,
    /// Every component waived, when there is more than one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waive_all: Option<Vec<Write>>,
}

/// One saved charge in an overlap: a generated estimate can go (the other charge replaces it); a
/// lender's statement can be moved to the installment it belongs to (`loanStatementSetup`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlapCharge {
    pub transaction_id: String,
    pub date: String,
    pub amount: i64,
    pub source: loan_records::ChargeSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remove: Option<Write>,
    pub reassign: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlapRow {
    pub due_date: String,
    pub component: loan_records::ChargeComponent,
    pub charges: Vec<OverlapCharge>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoveragePayment {
    pub transaction_id: String,
    pub date: String,
    pub amount: i64,
    /// This payment covers the scheduled transfer; the others stay as plain payments.
    pub keep: Write,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageRow {
    pub schedule_id: String,
    pub scheduled_date: String,
    /// The scheduled transfer's amount.
    pub amount: i64,
    pub payments: Vec<CoveragePayment>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LateRow {
    pub transaction_id: String,
    pub due_date: String,
    /// What went past the installment.
    pub extra: i64,
    /// Keep it as extra principal.
    pub principal: Write,
    /// Count it toward the next installment instead, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_due_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Write>,
}

/// One generated estimate asked about by `transactionId` (removing it from the register).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateChoice {
    pub transaction_id: String,
    pub due_date: String,
    pub component: loan_records::ChargeComponent,
    pub amount: i64,
    /// Its installment is paid and nothing else covers the component: removing it waives it.
    pub required: bool,
    pub remove: Write,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairChoices {
    pub loan_account_id: String,
    pub as_of_date: String,
    pub waivers: Vec<WaiverRow>,
    pub missing: Vec<MissingRow>,
    pub overlaps: Vec<OverlapRow>,
    pub coverage: Vec<CoverageRow>,
    pub late_extras: Vec<LateRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate: Option<EstimateChoice>,
}

fn adjustment_of(c: loan_records::ChargeComponent) -> loan_records::AdjustmentComponent {
    use loan_records::{AdjustmentComponent as A, ChargeComponent as C};
    match c {
        C::Interest => A::Interest,
        C::Fees => A::Fees,
        C::Escrow => A::Escrow,
        C::Unclassified => A::Unclassified,
    }
}

/// The first component a generated estimate row carries, with its amount.
fn estimate_part(t: &crate::domain::Transaction, loan: &str) -> Option<(String, loan_records::ChargeComponent, i64)> {
    let ch = loan_records::header_charge(t).filter(|c| c.source == loan_records::ChargeSource::Generated && c.loan_account_id == loan)?;
    let c = loan_records::ChargeComponent::ALL.into_iter().find(|c| ch.component(*c) > 0)?;
    Some((ch.due_date.clone(), c, ch.component(c)))
}

/// `loanRepairChoices` `{loanAccountId, asOfDate, transactionId?}`: what a planned loan's repairs
/// and reviews can be answered with, as typed writes. Reads only; the client runs the writes
/// it's given (several as one change) with brief 01's review.
pub fn repair_choices(b: &Budget, p: &Value) -> Result<RepairChoices, String> {
    use crate::loan_timeline::{Repair, Review};
    use loan_records::{AdjustmentKind, ChargeSource};
    let loan = text(p, "loanAccountId")?;
    let context = context(p)?;
    let as_of = context.as_of_date.as_str();
    let entry = loan_records::loan_for(b, loan).ok_or_else(invalid)?;
    entry.plan().ok_or_else(|| t!("Missing plan"))?;
    let record = entry.record.as_ref().ok_or_else(invalid)?;
    let t = loan_timeline::for_loan(b, loan, as_of).map_err(|_| invalid())?;
    let mut out = RepairChoices {
        loan_account_id: loan.to_owned(), as_of_date: as_of.to_owned(),
        waivers: vec![], missing: vec![], overlaps: vec![], coverage: vec![], late_extras: vec![], estimate: None,
    };
    for a in record.period_adjustments.iter().filter(|a| a.kind == AdjustmentKind::Waiver) {
        out.waivers.push(WaiverRow {
            id: a.id.clone(), due_date: a.due_date.clone(), component: a.component, amount: a.amount,
            restore: Write::new("loanRestoreWaiver", json!({"loanAccountId": loan, "id": a.id})),
        });
    }
    let add_estimate = |due: &str| Write::new("loanRepairCharge", json!({"loanAccountId": loan, "dueDate": due, "action": "addEstimate"}));
    let waive = |due: &str, c: loan_records::ChargeComponent, amount: i64| Write::with_id("loanWaive",
        json!({"loanAccountId": loan, "dueDate": due, "component": adjustment_of(c), "amount": amount}), "id");
    let charges = ChargeIndex::new(b);
    for r in &t.repairs {
        match r {
            Repair::MissingCharge { due_date, .. } => {
                let parts: Vec<(loan_records::ChargeComponent, i64)> = crate::loan_writes::missing_components(b, &t, due_date, "1970-01-01T00:00:00.000Z")
                    .iter().filter_map(|row| estimate_part(row, loan).map(|(_, c, v)| (c, v))).collect();
                let components = parts.iter().map(|(c, v)| {
                    let mut writes = vec![waive(due_date, *c, *v)];
                    if parts.len() > 1 {
                        writes.push(add_estimate(due_date));
                    }
                    MissingPart { component: *c, amount: *v, waive: writes }
                }).collect();
                let waive_all = (parts.len() > 1).then(|| parts.iter().map(|(c, v)| waive(due_date, *c, *v)).collect());
                out.missing.push(MissingRow { due_date: due_date.clone(), components, waive_all });
            }
            Repair::ChargeOverlap { due_date, component, transaction_ids } => {
                let rows = charges.for_loan(loan)
                    .filter(|f| transaction_ids.contains(&f.transaction_id) && f.period == loan_charges::ChargePeriod::Due(due_date.clone()))
                    .filter_map(|f| {
                        let ch = f.charge.as_ref()?;
                        let generated = ch.source == ChargeSource::Generated && f.split_index.is_none();
                        Some(OverlapCharge {
                            transaction_id: f.transaction_id.clone(), date: f.posted.clone(), amount: ch.component(*component), source: ch.source,
                            remove: generated.then(|| Write::new("loanRepairCharge", json!({"loanAccountId": loan, "dueDate": due_date,
                                "action": "delete", "transactionId": f.transaction_id}))),
                            reassign: ch.source == ChargeSource::Statement && f.split_index.is_none(),
                        })
                    }).collect();
                out.overlaps.push(OverlapRow { due_date: due_date.clone(), component: *component, charges: rows });
            }
            Repair::CompetingCoverage { schedule_id, scheduled_date, transaction_ids } => {
                let amount = t.installments.iter().filter_map(|i| i.occurrence.as_ref())
                    .find(|o| &o.schedule_id == schedule_id && &o.scheduled_date == scheduled_date).map_or(0, |o| o.amount);
                let payments = transaction_ids.iter().filter_map(|id| {
                    let applied: Vec<_> = t.applied.iter().filter(|a| &a.transaction_id == id).collect();
                    let first = applied.first()?;
                    Some(CoveragePayment {
                        transaction_id: id.clone(), date: first.date.clone(), amount: applied.iter().map(|a| a.amount).sum(),
                        keep: Write::new("loanKeepCoverage", json!({"loanAccountId": loan, "scheduleId": schedule_id,
                            "scheduledDate": scheduled_date, "transactionId": id, "asOfDate": as_of})),
                    })
                }).collect();
                out.coverage.push(CoverageRow { schedule_id: schedule_id.clone(), scheduled_date: scheduled_date.clone(), amount, payments });
            }
            Repair::UnneededCharge { .. } => {}
        }
    }
    for r in &t.reviews {
        let Review::LateScheduledExtra { transaction_id, due_date } = r else { continue };
        if let Some(row) = late_extra(b, &t, loan, transaction_id, due_date) {
            out.late_extras.push(row);
        }
    }
    if let Some(id) = p.get("transactionId").and_then(Value::as_str) {
        let index = b.transactions.iter().position(|x| x.id == id).ok_or_else(invalid)?;
        let (due, c, amount) = estimate_part(&b.transactions[index], loan).ok_or_else(invalid)?;
        let credited = t.installments.iter().find(|i| i.due_date == due).is_some_and(|i| i.credited() > 0);
        let required = credited && !crate::loan_writes::covered_without(b, record, index, &due, c);
        let mut params = json!({"loanAccountId": loan, "dueDate": due, "action": "delete", "transactionId": id});
        let remove = if required {
            params["waive"] = json!(true);
            Write::with_id("loanRepairCharge", params, "waiverId")
        } else {
            Write::new("loanRepairCharge", params)
        };
        out.estimate = Some(EstimateChoice { transaction_id: id.to_owned(), due_date: due, component: c, amount, required, remove });
    }
    Ok(out)
}

/// A late scheduled extra's two answers (05's `LateScheduledExtra`): the payment's part that went
/// past its installment is saved explicitly as extra principal, or toward the next installment.
/// The installment keeps what it got and the occurrence stays consumed (the posting is the
/// schedule's own, so nothing is offered to enter again).
fn late_extra(b: &Budget, t: &loan_timeline::Timeline, loan: &str, id: &str, due: &str) -> Option<LateRow> {
    use loan_records::{Allocation, AllocationKind};
    let applied = t.applied.iter().find(|a| a.transaction_id == id && a.installments.contains_key(due))?;
    let tx = b.transactions.iter().find(|x| x.id == id)?;
    let (r, e) = applied.installments[due];
    let credited = r + e;
    // The owner's saved allocations for this loan, or the paired posting's implicit one.
    let owner_list: Vec<Allocation> = match &applied.leg_id {
        None => loan_records::header_allocations(tx),
        Some(leg) => tx.splits.iter().find(|s| loan_records::leg_id(s) == Some(leg.as_str())).map(loan_records::split_allocations).unwrap_or_default(),
    }.into_iter().filter(|a| a.loan_account_id == loan).collect();
    let (others, scheduled, amount, costs): (Vec<Allocation>, (String, String, i64), i64, Vec<String>) = if owner_list.is_empty() {
        let sid = tx.extra.get("scheduleId")?.as_str()?.to_owned();
        let sdate = tx.extra.get("scheduledDate")?.as_str()?.to_owned();
        // What the payment credits to other installments stays theirs.
        let others: Vec<Allocation> = applied.installments.iter().filter(|(d, _)| d.as_str() != due)
            .map(|(d, (required, extra))| crate::loan_writes::allocation(loan, AllocationKind::Installment, required + extra, Some(d), vec![]))
            .collect();
        let amount = applied.amount - others.iter().map(|a| a.amount).sum::<i64>();
        (others, (sid, sdate, applied.amount), amount, vec![])
    } else {
        let at = owner_list.iter().position(|a| a.due_date.as_deref() == Some(due) && a.occurrence().is_some())?;
        let a = &owner_list[at];
        let (sid, sdate, sa) = a.occurrence()?;
        let scheduled = (sid.to_owned(), sdate.to_owned(), sa);
        let mut others = owner_list.clone();
        let removed = others.remove(at);
        (others, scheduled, removed.amount, removed.cost_leg_ids)
    };
    let extra = amount - credited;
    if extra <= 0 {
        return None;
    }
    let build = |rest: Allocation| -> Value {
        let mut list = others.clone();
        if credited > 0 {
            let mut kept = crate::loan_writes::allocation(loan, AllocationKind::Installment, credited, Some(due), costs.clone());
            kept.schedule_id = Some(scheduled.0.clone());
            kept.scheduled_date = Some(scheduled.1.clone());
            kept.scheduled_amount = Some(scheduled.2.min(credited));
            list.push(kept);
        }
        match list.iter_mut().find(|a| rest.due_date.is_some() && a.kind == rest.kind && a.due_date == rest.due_date) {
            Some(same) => same.amount += rest.amount,
            None => list.push(rest),
        }
        json!(list)
    };
    let write = |allocations: Value| Write::new("loanAllocate", json!({"transactionId": id, "loanAccountId": loan,
        "legId": applied.leg_id, "allocations": allocations}));
    if credited == 0 && !costs.is_empty() {
        return None;
    }
    let principal = write(build(crate::loan_writes::allocation(loan, AllocationKind::PrincipalOnly, extra, None, vec![])));
    let next_due = t.installments.iter().skip_while(|i| i.due_date.as_str() <= due).next().map(|i| i.due_date.clone());
    let next = next_due.as_ref().map(|n| write(build(crate::loan_writes::allocation(loan, AllocationKind::Installment, extra, Some(n), vec![]))));
    Some(LateRow { transaction_id: id.to_owned(), due_date: due.to_owned(), extra, principal, next_due_date: next_due, next })
}

#[cfg(test)]
mod tests;
