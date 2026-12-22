//! The side-effect-free loan reads behind `commands::read`: `loanSummary`, `loanPlanPreview` and
//! `loanPaymentPreview`. Each takes the caller's as-of day (`calendar::CalculationContext`) and
//! returns an estimate or a typed reason why there is none, the first open installment, the
//! current and projected payoff, the IDs involved and a preview key that changes with the day
//! and with every input the result depends on. Funding fields stay empty until 07 fills them.
use crate::calendar::{self, CalculationContext};
use crate::domain::{valid_date, Budget};
use crate::loan_records::{self, LoanState, PayoffPlan};
use crate::loan_timeline::{self, Applied, Estimate, Installment, Repair, Review, Timeline, Unavailable};
use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Basis {
    /// The saved plan's installments.
    Plan,
    /// Legacy terms: calendar months from the next month's first day.
    Terms,
    /// A plan being previewed, not saved.
    Preview,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Payoff {
    pub payoff_date: String,
    pub payments_left: usize,
    pub regular_monthly: i64,
    pub remaining_interest: i64,
}

impl From<&Estimate> for Payoff {
    fn from(e: &Estimate) -> Self {
        Self {
            payoff_date: e.payoff_date.clone(),
            payments_left: e.payments_left,
            regular_monthly: e.regular_monthly,
            remaining_interest: e.remaining_interest,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ids {
    pub loan_account_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linked_schedule_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_account_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentPreview {
    pub transaction_id: String,
    pub date: String,
    pub amount: i64,
    /// Due date → (required, extra) this payment would credit.
    pub applied: Applied,
    /// The interest and fees that come with it: the estimates for the installments it is the
    /// first to pay, which are saved with it (`loan_writes::generate`). The read's `owed` is what
    /// is owed before it, less `amount`, plus these (A6-F8).
    pub charges: i64,
    /// Reviews this payment would raise.
    pub reviews: Vec<Review>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoanRead {
    pub loan_account_id: String,
    pub as_of_date: String,
    pub basis: Basis,
    pub state: LoanState,
    /// Owed from saved rows through the as-of day: the register's balance.
    pub balance: i64,
    /// What is owed: `balance` plus `estimated_charges`. Every screen's "Owed" is this figure
    /// (A6-F8): a loan isn't paid off while an estimate is still owed (A3-5).
    pub owed: i64,
    /// Of `owed`: the interest and fees of paid installments that have no saved charge yet (what
    /// a missing-charge review asks about), so a screen showing `owed` can say why it differs
    /// from the register's balance.
    pub estimated_charges: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate: Option<Estimate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<Unavailable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_open: Option<Installment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_payment: Option<i64>,
    /// Filled by brief 07 (funding): what the category holds for this loan, and what is left.
    pub funded: Option<i64>,
    pub remaining: Option<i64>,
    /// With both: what the category is asked to hold for this loan, `funded + remaining` (the
    /// "of" in "set aside 200.00 of 450.00").
    pub funding_total: Option<i64>,
    /// The saved plan's (or terms') payoff, and the payoff with this read's scenario.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Payoff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projected: Option<Payoff>,
    pub reviews: Vec<Review>,
    /// Saved charge and coverage evidence that needs a repair (`loan_timeline::Repair`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repairs: Vec<Repair>,
    pub ids: Ids,
    /// With saved terms: the annual rate in effect on the as-of day, in thousandths of a percent
    /// (`loans::rate_at`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<i64>,
    /// Whether "Use this payment as the target" is offered for the loan's category
    /// (`setTarget` with `loanPayment`): a saved payment above zero, a category that exists and is
    /// neither a linked loan goal nor a card's, no saved payoff plan, and not already a monthly debt
    /// payment target of that amount.
    pub offers_payment_target: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment: Option<PaymentPreview>,
    /// `loanSummary` only: the account a payment form starts on, ranked as a card payment's
    /// (`accounts::loan_payment_source`); left out when no account qualifies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_source: Option<String>,
    pub incomplete: bool,
    pub preview_key: String,
}

/// Changes to a saved plan for one read (`scenario`): none is saved.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scenario {
    #[serde(default)]
    pub accepted_monthly: Option<i64>,
    #[serde(default)]
    pub payoff_by: Option<String>,
    #[serde(default)]
    pub lump: i64,
    /// For loans without a plan: the first payment date of the projection.
    #[serde(default)]
    pub first_due_date: Option<String>,
}

/// The refusal of loan details that don't read, for the loan reads and writes alike.
pub(crate) fn invalid() -> String {
    t!("Invalid loan payoff details.")
}

/// A read's text parameter, refused when missing or empty.
pub(crate) fn text<'a>(p: &'a Value, key: &str) -> Result<&'a str, String> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(invalid)
}

/// A read's as-of day (`CalculationContext::from_params`), which a loan read needs.
pub(crate) fn context(p: &Value) -> Result<CalculationContext, String> {
    let context = CalculationContext::from_params(p, None)?;
    if !context.has_day() {
        return Err(t!("Choose valid dates."));
    }
    Ok(context)
}

fn scenario(p: &Value) -> Result<Scenario, String> {
    let s: Scenario = match p.get("scenario").filter(|v| !v.is_null()) {
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| invalid())?,
        None => Scenario::default(),
    };
    let money = |v: i64| (0..=loan_records::MAX_MONEY).contains(&v);
    if !money(s.lump) || s.accepted_monthly.is_some_and(|v| !money(v))
        || s.payoff_by.as_deref().is_some_and(|d| !valid_date(d))
        || s.first_due_date.as_deref().is_some_and(|d| !valid_date(d))
    {
        return Err(invalid());
    }
    Ok(s)
}

/// `lp1:` and the SHA-256 of the method, its parameters, the as-of day and every saved input
/// the read depends on: the loan's record, its rows, its linked schedule and its history.
pub fn preview_key(b: &Budget, method: &str, p: &Value, as_of: &str, loan: &str) -> String {
    let raw = loan_records::read_loans(b).into_iter().filter(|l| l.account_id.as_deref() == Some(loan)).map(|l| l.raw).collect::<Vec<_>>();
    let schedule_id = raw.first().and_then(|r| r.pointer("/payoffPlan/linkedScheduleId")).cloned();
    let schedule = b.extra.get("schedules").and_then(Value::as_array).into_iter().flatten()
        .filter(|s| Some(&s["id"]) == schedule_id.as_ref()).cloned().collect::<Vec<_>>();
    let rows = b.transactions.iter().filter(|t| {
        t.account_id == loan || t.transfer_account_id.as_deref() == Some(loan)
            || t.splits.iter().any(|s| crate::ledger::transfer(s) == Some(loan) || s.extra.contains_key(loan_records::keys::LOAN_CHARGE))
    }).collect::<Vec<_>>();
    let account = b.accounts.iter().find(|a| a.id == loan);
    let history = b.extra.get("freshStartHistory");
    let input = json!([1, method, p, as_of, raw, schedule, rows, account, history]);
    let digest = Sha256::digest(serde_json::to_vec(&input).unwrap_or_default());
    let mut out = String::from("lp1:");
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn base(b: &Budget, loan: &str, as_of: &str, basis: Basis, key: String) -> LoanRead {
    LoanRead {
        loan_account_id: loan.to_owned(),
        as_of_date: as_of.to_owned(),
        basis,
        state: LoanState::Ready,
        balance: 0,
        owed: 0,
        estimated_charges: 0,
        estimate: None,
        unavailable: None,
        first_open: None,
        suggested_payment: None,
        funded: None,
        remaining: None,
        funding_total: None,
        current: None,
        projected: None,
        reviews: vec![],
        repairs: vec![],
        ids: Ids { loan_account_id: loan.to_owned(), ..Ids::default() },
        rate: None,
        offers_payment_target: false,
        payment: None,
        default_source: None,
        incomplete: false,
        preview_key: key,
    }
    .with_ids(b)
}

impl LoanRead {
    fn with_ids(mut self, b: &Budget) -> Self {
        if let Some(entry) = loan_records::loan_for(b, &self.loan_account_id) {
            self.state = entry.state;
            if let Some(record) = &entry.record {
                self.ids.category_id = Some(record.category_id.clone()).filter(|c| !c.is_empty());
                if let Some(plan) = &record.payoff_plan {
                    self.ids.linked_schedule_id = plan.linked_schedule_id.clone();
                    self.ids.source_account_id = plan.source_account_id.clone();
                }
                self.rate = Some(crate::loans::rate_at(&record.terms(), &self.as_of_date));
            }
            self.offers_payment_target = offers_payment_target(b, &entry);
        }
        self
    }

    fn fill(&mut self, t: &Timeline) {
        self.balance = t.balance;
        self.owed = t.owed();
        self.estimated_charges = t.estimated_charges;
        // A loan with nothing owed is paid off: no installment is open and nothing is suggested,
        // so no screen can show a payment beside "Paid off".
        if t.owed() > 0 {
            self.first_open = t.first_open().cloned();
            self.suggested_payment = Some(t.suggested_payment());
        }
        self.reviews = t.reviews.clone();
        self.repairs = t.repairs.clone();
        self.incomplete = t.incomplete;
    }
}

/// The monthly payment a loan's saved terms give, for a monthly debt payment target of it: None
/// without terms that read, or for a payment of nothing.
pub(crate) fn saved_payment(b: &Budget, loan: &str) -> Option<i64> {
    let entry = loan_records::loan_for(b, loan).filter(|e| e.state == LoanState::Ready)?;
    entry.record.map(|r| r.monthly_payment).filter(|payment| *payment > 0)
}

/// `LoanRead::offers_payment_target` for the loan `entry`.
fn offers_payment_target(b: &Budget, entry: &loan_records::LoanEntry) -> bool {
    let Some(record) = entry.record.as_ref().filter(|r| entry.state == LoanState::Ready && r.monthly_payment > 0) else { return false };
    // A plan says what the loan's category is asked for: it's edited there, never replaced.
    if entry.raw.get(loan_records::keys::PAYOFF_PLAN).is_some_and(|p| !p.is_null()) {
        return false;
    }
    let Some(c) = b.categories.iter().find(|c| c.id == record.category_id) else { return false };
    let debt = c.extra.get("goal").is_some_and(|g| g["goal_type"] == "DEBT");
    !crate::funding::is_linked(c) && c.payment_account().is_none() && !(debt && c.target == record.monthly_payment)
}

/// `loanSummary`: the saved plan's position and payoff, or for a loan without a plan its terms'
/// calendar-month projection; `scenario` changes the monthly amount, deadline or one-off.
pub fn summary(b: &Budget, p: &Value) -> Result<LoanRead, String> {
    let loan = text(p, "accountId")?;
    let context = context(p)?;
    let scenario = scenario(p)?;
    let as_of = context.as_of_date.as_str();
    let key = preview_key(b, "loanSummary", p, as_of, loan);
    let Some(entry) = loan_records::loan_for(b, loan) else {
        let mut read = base(b, loan, as_of, Basis::Terms, key);
        read.unavailable = Some(Unavailable::NoLoan);
        return Ok(read);
    };
    match entry.record.as_ref().and_then(|r| r.payoff_plan.clone()).filter(|_| entry.state == LoanState::Ready) {
        Some(plan) => {
            let mut read = base(b, loan, as_of, Basis::Plan, key);
            match loan_timeline::for_loan(b, loan, as_of) {
                Ok(t) => {
                    read.fill(&t);
                    // What the category holds for this loan today, and what is left (funding.rs).
                    if let Some((funded, remaining)) = crate::funding::loan_share(b, &context, loan) {
                        (read.funded, read.remaining, read.funding_total) = (Some(funded), Some(remaining), Some(funded + remaining));
                    }
                    let current = t.estimate(0);
                    read.current = current.as_ref().ok().map(Payoff::from);
                    let mut changed = plan.clone();
                    if let Some(monthly) = scenario.accepted_monthly { changed.accepted_monthly = monthly; }
                    if let Some(by) = &scenario.payoff_by { changed.payoff_by = Some(by.clone()); changed.mode = loan_records::PlanMode::Deadline; }
                    let projected = if changed == plan && scenario.lump == 0 { current } else {
                        let record = entry.record.as_ref().expect("planned");
                        loan_timeline::build(b, record, &changed, as_of).and_then(|t| t.estimate(scenario.lump))
                    };
                    read.projected = projected.as_ref().ok().map(Payoff::from);
                    match projected {
                        Ok(e) => read.estimate = Some(e),
                        Err(why) => read.unavailable = Some(why),
                    }
                }
                Err(why) => read.unavailable = Some(why),
            }
            Ok(read)
        }
        None => {
            let mut read = base(b, loan, as_of, Basis::Terms, key);
            if entry.state != LoanState::Ready {
                read.unavailable = Some(if entry.state == LoanState::Unsupported { Unavailable::NewerVersion } else { Unavailable::NeedsRepair });
                return Ok(read);
            }
            let Some(record) = entry.record else {
                read.unavailable = Some(Unavailable::NeedsRepair);
                return Ok(read);
            };
            let owed = crate::loans::owed(b, loan, |t| t.date.as_str() <= as_of).unwrap_or(0);
            (read.balance, read.owed) = (owed, owed);
            let start = match &scenario.first_due_date {
                Some(d) => d.clone(),
                None => {
                    let today = context.today()?;
                    calendar::next_day(calendar::month_end(today))?.to_string()
                }
            };
            let terms = record.terms();
            let legacy = |extra: i64, lump: i64| crate::loans::project_with(owed, &terms, &start, extra, lump);
            let as_estimate = |p: crate::loans::Projection, regular: i64| Estimate {
                regular_monthly: regular,
                first_due_date: start.clone(),
                first_remaining: p.schedule.first().map_or(0, |r| r.payment),
                payoff_date: p.payoff_date.clone(),
                payments_left: p.months,
                last_amount: p.schedule.last().map_or(0, |r| r.payment),
                remaining_interest: p.total_interest,
                remaining_fees: p.total_fees,
                solved_monthly: None,
            };
            if owed <= 0 {
                read.unavailable = Some(Unavailable::PaidOff);
                return Ok(read);
            }
            read.current = legacy(0, 0).ok().map(|p| Payoff::from(&as_estimate(p, terms.monthly_payment)));
            let extra = scenario.accepted_monthly.map_or(0, |m| (m - terms.monthly_payment).max(0));
            let projected = match &scenario.payoff_by {
                Some(by) => crate::loans::payment_by_date_with(owed, &terms, &start, by, scenario.lump)
                    .map_err(|_| Unavailable::Infeasible)
                    .and_then(|m| {
                        let regular = m.max(terms.monthly_payment);
                        legacy(regular - terms.monthly_payment, scenario.lump).map(|p| {
                            let mut e = as_estimate(p, regular);
                            e.solved_monthly = Some(m);
                            e
                        }).map_err(|_| Unavailable::NotAmortizing)
                    }),
                None => legacy(extra, scenario.lump).map(|p| as_estimate(p, terms.monthly_payment + extra)).map_err(|_| Unavailable::NotAmortizing),
            };
            read.projected = projected.as_ref().ok().map(Payoff::from);
            match projected {
                Ok(e) => read.estimate = Some(e),
                Err(why) => read.unavailable = Some(why),
            }
            Ok(read)
        }
    }
}

/// `loanSummary` as the apps read it: `summary`, with the payment form's `defaultSource`.
pub fn summary_read(b: &Budget, p: &Value) -> Result<LoanRead, String> {
    let mut read = summary(b, p)?;
    read.default_source = crate::accounts::loan_payment_source(b, &read.loan_account_id)?;
    Ok(read)
}

/// One loan in `loansOverview`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewLoan {
    pub account_id: String,
    /// What's owed, never below zero: its quote's `owed` (estimates not saved yet included) for a
    /// loan the engine can read, else what the account's balance says.
    pub owed: i64,
    /// With saved terms: their monthly payment, and the annual rate in effect on the as-of day in
    /// thousandths of a percent (`loans::rate_at`: 5250 is 5.25%).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_payment: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<i64>,
}

/// `loansOverview {asOfDate}`: the loan planner's list, every account that is a loan
/// (`accounts::loan_capable`: open, or closed with saved terms) in account order, and what's owed
/// on them together ("Owed on 3 loans").
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub as_of_date: String,
    pub loans: Vec<OverviewLoan>,
    pub owed: i64,
    pub count: usize,
}

pub fn overview(b: &Budget, p: &Value) -> Result<Overview, String> {
    let as_of = context(p)?.as_of_date;
    let balances = crate::accounts::balances(b)?;
    let mut loans = vec![];
    for a in &b.accounts {
        let balance = balances.get(&a.id).copied().unwrap_or(a.opening_balance);
        let saved = loan_records::loan_for(b, &a.id);
        if (a.archived && saved.is_none()) || !crate::accounts::loan_capable(b, a, balance) {
            continue;
        }
        let owed = if saved.as_ref().is_some_and(|e| e.automatic()) {
            summary(b, &json!({"accountId": a.id, "asOfDate": as_of}))?.owed
        } else { -balance };
        let terms = saved.as_ref().and_then(|e| e.record.as_ref()).map(|r| r.terms());
        loans.push(OverviewLoan {
            account_id: a.id.clone(),
            owed: owed.max(0),
            monthly_payment: terms.as_ref().map(|t| t.monthly_payment),
            rate: terms.as_ref().map(|t| crate::loans::rate_at(t, &as_of)),
        });
    }
    Ok(Overview { owed: loans.iter().map(|l| l.owed).sum(), count: loans.len(), loans, as_of_date: as_of })
}

/// `loanPlanPreview`: the plan in `plan` (the payoff plan record, not saved) laid over the loan's
/// saved payments, with the saved plan's payoff as `current`.
pub fn plan_preview(b: &Budget, p: &Value) -> Result<LoanRead, String> {
    let loan = text(p, "accountId")?;
    let context = context(p)?;
    let scenario = scenario(p)?;
    let as_of = context.as_of_date.as_str();
    let plan: PayoffPlan = serde_json::from_value(p.get("plan").cloned().unwrap_or(Value::Null)).map_err(|_| invalid())?;
    let first = calendar::parse_date(&plan.first_due_date).map_err(|_| invalid())?;
    if plan.version != loan_records::VERSION || !(1..=31).contains(&plan.due_day) || calendar::clamp_day(first, plan.due_day) != first
        || !crate::domain::valid_month(&plan.effective_month) || plan.effective_month.as_str() > &plan.first_due_date[..7]
        || plan.payoff_by.as_deref().is_some_and(|d| !valid_date(d))
    {
        return Err(invalid());
    }
    let key = preview_key(b, "loanPlanPreview", p, as_of, loan);
    let mut read = base(b, loan, as_of, Basis::Preview, key);
    let Some(entry) = loan_records::loan_for(b, loan) else {
        read.unavailable = Some(Unavailable::NoLoan);
        return Ok(read);
    };
    let Some(record) = entry.record.as_ref().filter(|_| entry.state == LoanState::Ready) else {
        read.unavailable = Some(if entry.state == LoanState::Unsupported { Unavailable::NewerVersion } else { Unavailable::NeedsRepair });
        return Ok(read);
    };
    read.current = loan_timeline::for_loan(b, loan, as_of).and_then(|t| t.estimate(0)).ok().as_ref().map(Payoff::from);
    match loan_timeline::build(b, record, &plan, as_of) {
        Ok(t) => {
            read.fill(&t);
            match t.estimate(scenario.lump) {
                Ok(e) => {
                    read.projected = Some(Payoff::from(&e));
                    read.estimate = Some(e);
                }
                Err(why) => read.unavailable = Some(why),
            }
        }
        Err(why) => read.unavailable = Some(why),
    }
    read.ids.linked_schedule_id = plan.linked_schedule_id.clone();
    read.ids.source_account_id = plan.source_account_id.clone();
    Ok(read)
}

/// `loanPaymentPreview`: how a payment of `amount` on `date` from `from` (the plan's source
/// account when absent) would be applied, with `match` an installment's due date or
/// `"principal"`, and the payoff after it.
pub fn payment_preview(b: &Budget, p: &Value) -> Result<LoanRead, String> {
    let loan = text(p, "accountId")?;
    let context = context(p)?;
    let as_of = context.as_of_date.clone();
    let amount = p.get("amount").and_then(Value::as_i64).filter(|a| (1..=loan_records::MAX_MONEY).contains(a)).ok_or_else(invalid)?;
    let date = text(p, "date")?;
    if !valid_date(date) {
        return Err(t!("Choose valid dates."));
    }
    let key = preview_key(b, "loanPaymentPreview", p, &as_of, loan);
    let mut read = base(b, loan, &as_of, Basis::Plan, key);
    let Some(entry) = loan_records::loan_for(b, loan) else {
        read.unavailable = Some(Unavailable::NoLoan);
        return Ok(read);
    };
    let Some(record) = entry.record.as_ref().filter(|_| entry.state == LoanState::Ready) else {
        read.unavailable = Some(if entry.state == LoanState::Unsupported { Unavailable::NewerVersion } else { Unavailable::NeedsRepair });
        return Ok(read);
    };
    let Some(plan) = record.payoff_plan.clone() else {
        read.basis = Basis::Terms;
        read.unavailable = Some(Unavailable::NoPlan);
        return Ok(read);
    };
    let from = p.get("from").and_then(Value::as_str).map(str::to_owned).or(plan.source_account_id.clone()).ok_or_else(invalid)?;
    let id = p.get("id").and_then(Value::as_str).unwrap_or("loan-payment-preview").to_owned();
    let payment = crate::loan_writes::preview_transaction(b, crate::loan_writes::RecordPayment {
        id: id.clone(), loan_account_id: loan.to_owned(), from_account_id: Some(from),
        amount, date: date.to_owned(), as_of_date: as_of.clone(),
        category_id: p.get("categoryId").and_then(Value::as_str).map(str::to_owned),
        matched: p.get("match").and_then(Value::as_str).map(str::to_owned),
        costs: serde_json::from_value(p.get("costs").cloned().unwrap_or_else(|| json!([]))).map_err(|_| invalid())?,
        leg_id: p.get("legId").and_then(Value::as_str).map(str::to_owned),
        occurrence: serde_json::from_value(p.get("occurrence").cloned().unwrap_or(Value::Null)).map_err(|_| invalid())?,
        payee: None, memo: None, relink: false,
    })?;
    read.current = loan_timeline::for_loan(b, loan, &as_of).and_then(|t| t.estimate(0)).ok().as_ref().map(Payoff::from);
    let mut with = b.clone();
    with.transactions.push(payment);
    // Validate the complete candidate, including every split and transfer
    // reference, before presenting an allocation as recordable.
    crate::domain::validate(&with)?;
    let through = as_of.as_str().max(date).to_owned();
    match loan_timeline::build(&with, record, &plan, &through) {
        Ok(t) => {
            read.fill(&t);
            // The previewed payment's own periods get their charges when it is saved.
            read.repairs.retain(|r| !matches!(r, Repair::MissingCharge { due_date, .. }
                if t.installments.iter().any(|i| &i.due_date == due_date && i.first_credit.as_deref() == Some(id.as_str()))));
            let applied = t.applied.iter().find(|a| a.transaction_id == id).cloned();
            let reviews: Vec<Review> = t.reviews.iter().filter(|r| match r {
                Review::NextInstallment { transaction_id, .. } | Review::LateScheduledExtra { transaction_id, .. } => transaction_id == &id,
                _ => false,
            }).cloned().collect();
            let charges = t.installments.iter().filter(|i| i.first_credit.as_deref() == Some(id.as_str())).map(|i| i.charge_estimated).sum();
            read.payment = applied.map(|applied| PaymentPreview { transaction_id: id.clone(), date: date.to_owned(), amount, applied, charges, reviews });
            match t.estimate(0) {
                Ok(e) => {
                    read.projected = Some(Payoff::from(&e));
                    read.estimate = Some(e);
                }
                Err(why) => read.unavailable = Some(why),
            }
        }
        Err(why) => read.unavailable = Some(why),
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Account, AccountKind};
    use crate::loan_records::tests::{car_budget, plan, planned, transfer};

    #[test]
    fn a_summary_is_read_only_and_keys_change_with_the_day_and_the_ledger() {
        let mut b = planned(plan());
        b.transactions.push(transfer("feb-02", "2027-02-02", 45000));
        let before = b.clone();
        let p = json!({"accountId": "car", "asOfDate": "2027-02-02"});
        let read = summary(&b, &p).unwrap();
        assert_eq!(b, before);
        // Of February's 450, 100 is paid by the Feb 2 transfer and the category holds nothing more.
        assert_eq!((read.basis, read.suggested_payment, read.funded, read.remaining), (Basis::Plan, Some(35000), Some(10000), Some(35000)));
        assert_eq!(read.funding_total, Some(45000), "set aside 100.00 of 450.00");
        assert_eq!(read.first_open.as_ref().unwrap().due_date, "2027-02-20");
        assert_eq!(read.ids.category_id.as_deref(), Some("auto"));
        assert!(read.preview_key.starts_with("lp1:") && read.preview_key.len() == 68);
        // A stale day gives another key, and applying a preview from yesterday is refused.
        let yesterday = summary(&b, &json!({"accountId": "car", "asOfDate": "2027-02-01"})).unwrap();
        assert_ne!(yesterday.preview_key, read.preview_key);
        assert!(calendar::ensure_current(&CalculationContext::new("2027-02", "2027-02-01").unwrap(), "2027-02-02").is_err());
        let mut more = b.clone();
        more.transactions.push(transfer("feb-03", "2027-02-03", 100));
        assert_ne!(summary(&more, &p).unwrap().preview_key, read.preview_key);
        assert_eq!(summary(&b, &p).unwrap().preview_key, read.preview_key, "the same inputs give the same key");
        // A scenario projects without saving: a 2035 deadline is already met by the minimum.
        let s = summary(&b, &json!({"accountId": "car", "asOfDate": "2027-02-02", "scenario": {"payoffBy": "2035-12-20"}})).unwrap();
        assert_eq!(s.estimate.as_ref().unwrap().regular_monthly, 35000);
        assert!(summary(&b, &json!({"accountId": "car"})).is_err(), "a day is required");
    }

    #[test]
    fn the_payment_form_starts_on_the_account_a_card_payment_would() {
        let mut b = car_budget();
        let account = |id: &str, name: &str, kind: AccountKind, opening_balance: i64, kind_type: Option<&str>| Account {
            extra: kind_type.map(|t| json!({"accountType": t}).as_object().unwrap().clone()).unwrap_or_default(),
            id: id.into(), name: name.into(), kind, opening_balance, archived: false,
        };
        // The most money is in savings; then an untyped account; checking has the least.
        b.accounts = vec![
            account("savings", "Rainy day", AccountKind::Cash, 9_000_000, Some("savings")),
            account("cash", "Wallet", AccountKind::Cash, 5_000_000, None),
            account("checking", "Everyday", AccountKind::Cash, 100_000, Some("checking")),
            b.accounts.iter().find(|a| a.id == "car").unwrap().clone(),
        ];
        let p = json!({"accountId": "car", "asOfDate": "2026-12-17"});
        let read = |b: &Budget| summary_read(b, &p).unwrap().default_source;
        assert_eq!(read(&b).as_deref(), Some("checking"));
        assert_eq!(summary(&b, &p).unwrap().default_source, None, "the inner quote doesn't rank accounts");
        // Without checking: anything but savings, however much savings has.
        b.accounts.retain(|a| a.id != "checking");
        assert_eq!(read(&b).as_deref(), Some("cash"));
        // The one that paid the loan last comes first.
        let mut paid = transfer("from-savings", "2026-12-01", 100);
        paid.account_id = "savings".into();
        b.transactions.push(paid);
        assert_eq!(read(&b).as_deref(), Some("savings"));
        let reply = serde_json::to_value(summary_read(&b, &p).unwrap()).unwrap();
        assert_eq!(reply["defaultSource"], "savings");
        // Nothing to pay from: left out.
        b.accounts.retain(|a| a.kind != AccountKind::Cash);
        b.transactions.clear();
        assert!(serde_json::to_value(summary_read(&b, &p).unwrap()).unwrap().get("defaultSource").is_none());
    }

    #[test]
    fn a_loan_without_a_plan_projects_its_terms_and_a_plan_preview_lays_a_plan_over_it() {
        let b = car_budget();
        let read = summary(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
        assert_eq!((read.basis, read.owed), (Basis::Terms, 1_200_000));
        let e = read.estimate.unwrap();
        assert_eq!((e.first_due_date.as_str(), e.payments_left, e.last_amount, e.remaining_interest), ("2027-01-01", 38, 24675, 119675));
        let preview = plan_preview(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "plan": plan()})).unwrap();
        assert_eq!((preview.basis, preview.current.as_ref(), preview.estimate.as_ref().unwrap().payments_left), (Basis::Preview, None, 29));
        let mut bad = plan();
        bad["dueDay"] = json!(32);
        assert!(plan_preview(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17", "plan": bad})).is_err());
    }

    #[test]
    fn a_payment_preview_shows_both_february_allocations() {
        let b = planned(plan());
        let p = |m: Value| json!({"accountId": "car", "asOfDate": "2027-02-02", "amount": 45000, "date": "2027-02-02", "id": "new", "match": m});
        let default = payment_preview(&b, &p(Value::Null)).unwrap();
        let applied = &default.payment.as_ref().unwrap().applied;
        assert_eq!((applied.installments.clone(), applied.principal), (std::collections::BTreeMap::from([
            ("2027-01-20".to_owned(), (35000, 0)), ("2027-02-20".to_owned(), (10000, 0))]), 0));
        assert_eq!(default.owed, 1_200_000 + 12000 - 45000);
        let explicit = payment_preview(&b, &p(json!("2027-01-20"))).unwrap();
        assert_eq!(explicit.payment.as_ref().unwrap().applied.principal, 10000);
        assert_eq!((explicit.owed, explicit.suggested_payment), (1_200_000 + 6000 - 45000, Some(45000)));
        assert_eq!(b, planned(plan()), "nothing saved");
        assert!(payment_preview(&b, &p(json!("2027-01-21"))).is_err(), "not one of the plan's due dates");
        let principal = payment_preview(&b, &p(json!("principal"))).unwrap();
        assert_eq!(principal.payment.unwrap().applied.principal, 45000);
    }

    /// The visual review's Auto Loan (A6-F8, `scripts/screenshots/release-seed.mjs`): 9,600.00 at
    /// 5.49% with a 320.00 payment on the 5th, paid July to November. Its plan starts with
    /// October's installment, which was paid with no interest saved, so October's 39.53 is an
    /// estimate (the missing-charge review); November's is the lender's statement row of 43.92.
    pub(crate) fn review_auto_loan() -> Budget {
        let mut b = planned(json!({"version": 1, "effectiveMonth": "2026-10", "firstDueDate": "2026-10-05", "dueDay": 5,
            "mode": "required", "acceptedMonthly": 32000, "fundFromCategory": true, "sourceAccountId": "cash"}));
        b.accounts.iter_mut().find(|a| a.id == "car").unwrap().opening_balance = -960_000;
        let terms = &mut b.extra.get_mut("loans").unwrap()[0];
        (terms["annualRateBasisPoints"], terms["monthlyPayment"]) = (json!(549), json!(32000));
        for month in ["07", "08", "09", "10", "11"] {
            b.transactions.push(transfer(&format!("pay-{month}"), &format!("2026-{month}-05"), 32000));
        }
        let mut statement = transfer("lender-nov", "2026-11-05", 4392);
        (statement.account_id, statement.transfer_account_id, statement.transfer_status) = ("car".into(), None, None);
        statement.splits[0].category_id = None;
        statement.extra.insert(loan_records::keys::LOAN_CHARGE.into(), json!({"version": 1, "loanAccountId": "car",
            "dueDate": "2026-11-05", "source": "statement", "interest": 4392}));
        b.transactions.push(statement);
        b
    }

    #[test]
    fn a6_f8_owed_is_the_balance_with_its_estimate_and_pays_owed_after_follows_from_it() {
        let b = review_auto_loan();
        let quote = summary(&b, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
        // The register says 8,043.92; what's owed adds October's 39.53 that Needs a look asks about.
        assert_eq!((quote.balance, quote.estimated_charges, quote.owed), (804_392, 3953, 808_345));
        assert_eq!(quote.repairs, vec![Repair::MissingCharge { due_date: "2026-10-05".into(), estimate: 3953 }]);
        // Paying 320.00 today brings December's interest (36.98 on 8,083.45): owed after is owed,
        // less the payment, plus that, so Pay's figures follow from its own "Owed".
        let ask = json!({"accountId": "car", "asOfDate": "2026-12-17", "amount": 32000, "date": "2026-12-17", "id": "dec", "from": "cash"});
        let pay = payment_preview(&b, &ask).unwrap();
        let charges = pay.payment.as_ref().unwrap().charges;
        assert_eq!((charges, pay.owed), (3698, 780_043));
        assert_eq!(pay.owed, quote.owed - 32000 + charges);
        // The payment as Pay saves it: the charge it brought is saved with it, and what's owed is
        // what the preview said.
        let saved = crate::loan_writes::record_payment(b, &json!({"id": "dec", "loanAccountId": "car", "fromAccountId": "cash",
            "amount": 32000, "date": "2026-12-17", "asOfDate": "2026-12-17"})).unwrap();
        let after = summary(&saved, &json!({"accountId": "car", "asOfDate": "2026-12-17"})).unwrap();
        assert_eq!((after.balance, after.estimated_charges, after.owed), (804_392 - 32000 + 3698, 3953, 780_043));
        // A principal-only payment brings no charge.
        let principal = payment_preview(&saved, &json!({"accountId": "car", "asOfDate": "2026-12-17", "amount": 10000,
            "date": "2026-12-17", "id": "more", "from": "cash", "match": "principal"})).unwrap();
        assert_eq!((principal.payment.unwrap().charges, principal.owed), (0, 780_043 - 10000));
    }
}
