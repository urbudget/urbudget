//! Persisted loan records: the payoff plan, payment allocations, charges, period adjustments,
//! Fresh Start periods and the linked `LOAN` goal. The wire contract is
//! `docs/plans/2026-12-17-implementation/loan-records.md`; keep the two in step.
//!
//! - camelCase keys, money in checked integer hundredths, positive magnitudes, `version: 1` on
//!   every new structured root, omitted optionals, unknown keys kept as they arrived.
//! - Existing records are read one at a time ([`read_loans`]): one damaged legacy loan is kept
//!   as it is, flagged for repair and left out of automation, and its siblings still work.
//! - [`validate_write`] is the one check for new writes, and [`Baseline`] the same check for a
//!   writer that changes its budget in place. It refuses records newly made invalid and any
//!   budget holding a record version this app can't write, and tolerates damage that was already
//!   there and wasn't touched. Every writer runs it (review 3, A3-3):
//!   - the typed loan writes (`loan_writes::finish`) and category replacement;
//!   - a transaction save (`workflows::upsert_transaction_through`), every other changing engine
//!     method and patch step (`commands::apply`, `commands::apply_steps`), so bank, SMS and
//!     other imports too;
//!   - the store, on every user edit it commits (the window's draft, an edit's steps, a whole
//!     budget, Undo and Redo) and on each change to the desktop's draft (`Store::change_draft`);
//!   - a YNAB refresh before it saves, and a sync merge through [`validate_merge`].
//!
//!   An ordinary edit that changes the cents of a payment matched to an installment is refused
//!   (`AllocationSum`): plan 9.5 "Evidence and edits" asks for an explicit reassignment or
//!   removal, or no change.
use crate::domain::{valid_date, valid_month, AccountKind, Budget, Split, Transaction};
use crate::{calendar, t};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The record version this app reads and writes.
pub const VERSION: u64 = 1;
/// The largest money value in any record, in hundredths.
pub const MAX_MONEY: i64 = 1_000_000_000_000;
const MAX_ID: usize = 100;
const MAX_SCHEDULE_ID: usize = 64;
const MAX_REASON: usize = 500;

/// Wire keys, for brief 01's schema-3 floor detection and for readers on every platform.
pub mod keys {
    /// `Budget.extra.loans[]`: the existing collection of loan terms.
    pub const LOANS: &str = "loans";
    /// `loans[].payoffPlan`
    pub const PAYOFF_PLAN: &str = "payoffPlan";
    /// `loans[].periodAdjustments`
    pub const PERIOD_ADJUSTMENTS: &str = "periodAdjustments";
    /// `Transaction.extra.loanAllocations` or `Split.extra.loanAllocations`
    pub const LOAN_ALLOCATIONS: &str = "loanAllocations";
    /// `Transaction.extra.loanCharge` or `Split.extra.loanCharge`
    pub const LOAN_CHARGE: &str = "loanCharge";
    /// `Split.extra.legId`
    pub const LEG_ID: &str = "legId";
    /// `Budget.extra.freshStartHistory.loanPeriods`
    pub const LOAN_PERIODS: &str = "loanPeriods";
    /// `Schedule.extra.loanPauseReason`
    pub const LOAN_PAUSE_REASON: &str = "loanPauseReason";
    /// `Category.extra.goal.loanAccountIds` with `goal_type: "LOAN"`
    pub const LOAN_ACCOUNT_IDS: &str = "loanAccountIds";
    pub const GOAL_TYPE_LOAN: &str = "LOAN";
    /// The prefix of a split's `legId`.
    pub const LEG_PREFIX: &str = "lg-";
    /// The prefix of an adjustment's `id`.
    pub const ADJUSTMENT_PREFIX: &str = "adj-";
}

// The schema floor these keys raise is `format::required`, the one source (brief 05 wave 2): a
// `legId` alone raises nothing.

// ---------- Record shapes ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanMode {
    Required,
    Monthly,
    Deadline,
}

/// `loans[].payoffPlan`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayoffPlan {
    pub version: u64,
    pub effective_month: String,
    pub first_due_date: String,
    pub due_day: u32,
    pub mode: PlanMode,
    pub accepted_monthly: i64,
    pub fund_from_category: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payoff_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_schedule_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_schedule_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_escrow: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AllocationKind {
    Installment,
    PrincipalOnly,
}

/// One entry of `loanAllocations`: how much of a cash payment credits a loan installment, or
/// goes to principal alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Allocation {
    pub version: u64,
    pub loan_account_id: String,
    pub kind: AllocationKind,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_amount: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost_leg_ids: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Allocation {
    /// The schedule occurrence this entry consumes, when it names one.
    pub fn occurrence(&self) -> Option<(&str, &str, i64)> {
        Some((self.schedule_id.as_deref()?, self.scheduled_date.as_deref()?, self.scheduled_amount?))
    }
    fn key(&self) -> (String, AllocationKind, Option<String>, Option<String>, Option<String>) {
        (self.loan_account_id.clone(), self.kind, self.due_date.clone(), self.schedule_id.clone(), self.scheduled_date.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChargeSource {
    Generated,
    Statement,
    Sibling,
}

/// The parts of a loan charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChargeComponent {
    Interest,
    Fees,
    Escrow,
    Unclassified,
}

impl ChargeComponent {
    pub const ALL: [ChargeComponent; 4] = [Self::Interest, Self::Fees, Self::Escrow, Self::Unclassified];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Interest => "interest",
            Self::Fees => "fees",
            Self::Escrow => "escrow",
            Self::Unclassified => "unclassified",
        }
    }
}

/// `loanCharge`: a charge on a standalone cost row or an itemized expense leg.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Charge {
    pub version: u64,
    pub loan_account_id: String,
    pub due_date: String,
    pub source: ChargeSource,
    #[serde(default)]
    pub interest: i64,
    #[serde(default)]
    pub fees: i64,
    #[serde(default)]
    pub escrow: i64,
    #[serde(default)]
    pub unclassified: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Charge {
    pub fn component(&self, c: ChargeComponent) -> i64 {
        match c {
            ChargeComponent::Interest => self.interest,
            ChargeComponent::Fees => self.fees,
            ChargeComponent::Escrow => self.escrow,
            ChargeComponent::Unclassified => self.unclassified,
        }
    }
    /// The sum of the components, or None when it overflows the money bound.
    pub fn total(&self) -> Option<i64> {
        let parts = [self.interest, self.fees, self.escrow, self.unclassified];
        if parts.iter().any(|p| !(0..=MAX_MONEY).contains(p)) { return None; }
        let sum: i64 = parts.iter().sum();
        (sum <= MAX_MONEY).then_some(sum)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AdjustmentKind {
    OpeningCredit,
    Waiver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AdjustmentComponent {
    Installment,
    Interest,
    Fees,
    Escrow,
    Unclassified,
}

/// `loans[].periodAdjustments[]`: an explicit opening credit or waiver, outside the plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adjustment {
    pub version: u64,
    pub id: String,
    pub kind: AdjustmentKind,
    pub due_date: String,
    pub component: AdjustmentComponent,
    pub amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One occurrence's coverage inside a Fresh Start period summary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodOccurrence {
    pub schedule_id: String,
    pub scheduled_date: String,
    pub covered: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `freshStartHistory.loanPeriods[]`: the confirmed facts of one installment whose ledger
/// entries a Fresh Start removed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    pub version: u64,
    pub loan_account_id: String,
    pub due_date: String,
    #[serde(default)]
    pub paid: i64,
    #[serde(default)]
    pub interest: i64,
    #[serde(default)]
    pub fees: i64,
    #[serde(default)]
    pub escrow: i64,
    #[serde(default)]
    pub unclassified: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<PeriodOccurrence>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PauseReason {
    Payoff,
    Closed,
    Review,
    Manual,
}

/// A loan's terms as `loans[]` keeps them, with the optional plan and adjustments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoanRecord {
    pub account_id: String,
    pub category_id: String,
    pub annual_rate_basis_points: i64,
    pub monthly_payment: i64,
    pub monthly_fees: i64,
    #[serde(default)]
    pub rate_history: Vec<crate::loans::Rate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payoff_plan: Option<PayoffPlan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub period_adjustments: Vec<Adjustment>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl LoanRecord {
    pub fn terms(&self) -> crate::loans::Terms {
        crate::loans::Terms {
            account_id: self.account_id.clone(),
            category_id: self.category_id.clone(),
            annual_rate_basis_points: self.annual_rate_basis_points,
            monthly_payment: self.monthly_payment,
            monthly_fees: self.monthly_fees,
            rate_history: self.rate_history.clone(),
        }
    }
}

// ---------- Reading ----------

/// A record read on its own, with an unsupported version kept apart from damage.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed<T> {
    Valid(T),
    /// A newer record version: readable by a newer app, never written here.
    Unsupported(u64),
    Invalid,
}

impl<T> Parsed<T> {
    pub fn valid(self) -> Option<T> {
        match self {
            Self::Valid(v) => Some(v),
            _ => None,
        }
    }
}

/// Reads one versioned record: the version first, then the shape.
pub fn parse_versioned<T: DeserializeOwned>(raw: &Value) -> Parsed<T> {
    match raw.get("version").and_then(Value::as_u64) {
        Some(VERSION) => serde_json::from_value(raw.clone()).map_or(Parsed::Invalid, Parsed::Valid),
        Some(v) if v > VERSION => Parsed::Unsupported(v),
        _ => Parsed::Invalid,
    }
}

/// The entries of a versioned list, each read on its own. A missing key is an empty list.
pub fn parse_list<T: DeserializeOwned>(raw: Option<&Value>) -> Option<Vec<Parsed<T>>> {
    match raw {
        None => Some(vec![]),
        Some(Value::Array(items)) => Some(items.iter().map(parse_versioned).collect()),
        Some(_) => None,
    }
}

/// Valid allocations on a transaction header.
pub fn header_allocations(t: &Transaction) -> Vec<Allocation> {
    valid_list(t.extra.get(keys::LOAN_ALLOCATIONS))
}
/// Valid allocations on a split.
pub fn split_allocations(s: &Split) -> Vec<Allocation> {
    valid_list(s.extra.get(keys::LOAN_ALLOCATIONS))
}
fn valid_list<T: DeserializeOwned>(raw: Option<&Value>) -> Vec<T> {
    parse_list(raw).unwrap_or_default().into_iter().filter_map(Parsed::valid).collect()
}
/// A valid charge on a transaction header.
pub fn header_charge(t: &Transaction) -> Option<Charge> {
    t.extra.get(keys::LOAN_CHARGE).and_then(|v| parse_versioned(v).valid())
}
/// A valid charge on a split.
pub fn split_charge(s: &Split) -> Option<Charge> {
    s.extra.get(keys::LOAN_CHARGE).and_then(|v| parse_versioned(v).valid())
}
pub fn leg_id(s: &Split) -> Option<&str> {
    s.extra.get(keys::LEG_ID).and_then(Value::as_str)
}
pub fn pause_reason(schedule: &crate::schedules::Schedule) -> Option<PauseReason> {
    schedule.extra.get(keys::LOAN_PAUSE_REASON).and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// How a saved loan record reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoanState {
    /// Terms (and any plan) read and pass validation.
    Ready,
    /// Damaged: kept as it is, shown for repair, left out of automatic charges and postings.
    Repair,
    /// Written by a newer app: kept, never written here.
    Unsupported,
}

/// One entry of `loans[]`, read independently of the others.
#[derive(Clone, Debug)]
pub struct LoanEntry {
    pub index: usize,
    pub account_id: Option<String>,
    pub raw: Value,
    /// The record, when its terms read. A damaged or unsupported plan leaves `payoff_plan` empty
    /// here; `plan_state` says why.
    pub record: Option<LoanRecord>,
    pub state: LoanState,
    pub plan_state: Option<LoanState>,
}

impl LoanEntry {
    /// Whether automation (generated charges, linked postings) may act on this loan.
    pub fn automatic(&self) -> bool {
        self.state == LoanState::Ready && self.record.is_some()
    }
    /// The valid plan, when the loan has one and it is usable.
    pub fn plan(&self) -> Option<&PayoffPlan> {
        self.record.as_ref().filter(|_| self.state == LoanState::Ready)?.payoff_plan.as_ref()
    }
}

/// `loans[]`, each entry read on its own and checked against the budget.
pub fn read_loans(b: &Budget) -> Vec<LoanEntry> {
    let Some(items) = b.extra.get(keys::LOANS).and_then(Value::as_array) else { return vec![] };
    // Only record and goal checks can change a LoanEntry. Ledger evidence has
    // its own locations and is still checked on every validation path.
    let issues = check_records(b).issues;
    items.iter().enumerate().map(|(index, raw)| {
        let account_id = raw.get("accountId").and_then(Value::as_str).map(str::to_owned);
        let mine: Vec<&Issue> = issues.iter().filter(|i| i.location == Location::Loan { index }).collect();
        let worst = |part: Part| -> Option<LoanState> {
            let of: Vec<&&Issue> = mine.iter().filter(|i| i.part == part).collect();
            if of.iter().any(|i| i.severity == Severity::Unsupported) { Some(LoanState::Unsupported) }
            else if !of.is_empty() { Some(LoanState::Repair) }
            else { None }
        };
        let plan_state = worst(Part::Plan);
        let parts = [worst(Part::Terms), plan_state, worst(Part::Adjustments)];
        let state = if parts.contains(&Some(LoanState::Unsupported)) {
            LoanState::Unsupported
        } else if parts.iter().any(Option::is_some) {
            LoanState::Repair
        } else {
            LoanState::Ready
        };
        let record = read_record(raw, plan_state.is_none());
        LoanEntry {
            index,
            account_id,
            raw: raw.clone(),
            record,
            state,
            plan_state: raw.get(keys::PAYOFF_PLAN).map(|_| plan_state.unwrap_or(LoanState::Ready)),
        }
    }).collect()
}

/// The loan record for `account`, when exactly one readable entry names it.
pub fn loan_for(b: &Budget, account: &str) -> Option<LoanEntry> {
    let mut found = read_loans(b).into_iter().filter(|l| l.account_id.as_deref() == Some(account));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// Terms always read with the legacy shape; the plan and adjustments only when they parse.
fn read_record(raw: &Value, plan_ok: bool) -> Option<LoanRecord> {
    let mut stripped = raw.as_object()?.clone();
    let plan = stripped.remove(keys::PAYOFF_PLAN);
    let adjustments = stripped.remove(keys::PERIOD_ADJUSTMENTS);
    let mut record: LoanRecord = serde_json::from_value(Value::Object(stripped)).ok()?;
    if plan_ok {
        record.payoff_plan = plan.and_then(|p| parse_versioned(&p).valid());
    }
    record.period_adjustments = valid_list(adjustments.as_ref());
    // The removed keys stay out of `extra`: a writer serializes the typed fields.
    Some(record)
}

// ---------- Validation ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// Legacy damage: tolerated while unchanged, shown for repair.
    Repair,
    /// A new-format record that breaks the contract: refused when newly written.
    Invalid,
    /// A newer record version: the budget can't be written here.
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IssueCode {
    UnreadableCollection,
    UnreadableLoan,
    InvalidTerms,
    MissingLoanAccount,
    MissingPaymentCategory,
    DuplicateLoan,
    UnsupportedVersion,
    PlanShape,
    PlanDates,
    PlanAmount,
    PlanCategory,
    PlanSource,
    PlanSchedule,
    ScheduleShared,
    EscrowAboveFees,
    GoalShape,
    GoalTarget,
    GoalMembership,
    LegId,
    OwnerConflict,
    AllocationShape,
    AllocationOwner,
    AllocationLoan,
    AllocationSum,
    AllocationDuplicate,
    CostLink,
    ChargeShape,
    ChargeOwner,
    ChargeSum,
    ChargeId,
    AdjustmentShape,
    AdjustmentDuplicate,
    PeriodShape,
    PeriodDuplicate,
    PauseReason,
}

/// Where an issue is.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Location {
    Loans,
    Loan { index: usize },
    Transaction { id: String },
    Category { id: String },
    History,
    Schedule { id: String },
}

/// Which part of a loan entry an issue concerns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Terms,
    Plan,
    Adjustments,
    Record,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub code: IssueCode,
    pub severity: Severity,
    pub location: Location,
    pub part: Part,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_account_id: Option<String>,
    /// The record as it was when checked: an issue on an unchanged record was already there.
    #[serde(skip)]
    subject: String,
}

struct Checker<'a> {
    b: &'a Budget,
    issues: Vec<Issue>,
    accounts: HashMap<&'a str, &'a crate::domain::Account>,
    categories: HashMap<&'a str, &'a crate::domain::Category>,
    /// Loans whose terms read, by account.
    loans: HashMap<String, LoanRecord>,
    /// Loans with a plan that couldn't be read: their funding membership is unknown.
    unknown_plans: HashSet<String>,
}

impl<'a> Checker<'a> {
    fn push(&mut self, code: IssueCode, severity: Severity, location: Location, part: Part, loan: Option<&str>, subject: String) {
        self.issues.push(Issue { code, severity, location, part, loan_account_id: loan.map(str::to_owned), subject });
    }
}

/// Check the definitions together: a goal can invalidate a loan's plan.
fn check_records(b: &Budget) -> Checker<'_> {
    let mut c = Checker {
        b,
        issues: vec![],
        accounts: b.accounts.iter().map(|a| (a.id.as_str(), a)).collect(),
        categories: b.categories.iter().map(|c| (c.id.as_str(), c)).collect(),
        loans: HashMap::new(),
        unknown_plans: HashSet::new(),
    };
    check_loans(&mut c);
    check_goals(&mut c);
    c
}

/// Every problem with the budget's loan records, in a stable order.
pub fn inspect(b: &Budget) -> Vec<Issue> {
    let mut c = check_records(b);
    for t in &b.transactions {
        check_transaction(&mut c, t);
    }
    check_history(&mut c);
    check_schedules(&mut c);
    c.issues.sort_by(|a, b| (&a.location, a.part, a.code).cmp(&(&b.location, b.part, b.code)));
    c.issues.dedup_by(|a, b| a.location == b.location && a.part == b.part && a.code == b.code);
    c.issues
}

fn money(v: i64) -> bool {
    (0..=MAX_MONEY).contains(&v)
}
fn id_ok(v: &str) -> bool {
    !v.is_empty() && v.len() <= MAX_ID
}

fn check_loans(c: &mut Checker) {
    let b = c.b;
    let Some(raw) = b.extra.get(keys::LOANS) else { return };
    let Some(items) = raw.as_array() else {
        c.push(IssueCode::UnreadableCollection, Severity::Repair, Location::Loans, Part::Record, None, raw.to_string());
        return;
    };
    let schedules = crate::schedules::read(c.b).unwrap_or_default();
    let mut seen = HashSet::new();
    let mut linked: HashMap<String, usize> = HashMap::new();
    for (index, raw) in items.iter().enumerate() {
        let subject = raw.to_string();
        let location = Location::Loan { index };
        let account = raw.get("accountId").and_then(Value::as_str).filter(|a| id_ok(a));
        let Some(account) = account else {
            c.push(IssueCode::UnreadableLoan, Severity::Repair, location, Part::Terms, None, subject);
            continue;
        };
        let push = |c: &mut Checker, code, severity, part| c.push(code, severity, location.clone(), part, Some(account), subject.clone());
        let Some(record) = read_record(raw, false) else {
            push(c, IssueCode::InvalidTerms, Severity::Repair, Part::Terms);
            continue;
        };
        if crate::loans::check_terms(&record.terms()).is_err() {
            push(c, IssueCode::InvalidTerms, Severity::Repair, Part::Terms);
        }
        // Legacy terms only need their account; a plan also needs it to be a tracking loan.
        if !c.accounts.contains_key(account) {
            push(c, IssueCode::MissingLoanAccount, Severity::Repair, Part::Terms);
        }
        if !record.category_id.is_empty()
            && !c.categories.get(record.category_id.as_str()).is_some_and(|cat| cat.payment_account().is_none())
        {
            push(c, IssueCode::MissingPaymentCategory, Severity::Repair, Part::Terms);
        }
        if !seen.insert(account.to_owned()) {
            push(c, IssueCode::DuplicateLoan, Severity::Repair, Part::Terms);
            continue;
        }
        // The plan.
        if let Some(plan_raw) = raw.get(keys::PAYOFF_PLAN) {
            match parse_versioned::<PayoffPlan>(plan_raw) {
                Parsed::Unsupported(_) => {
                    push(c, IssueCode::UnsupportedVersion, Severity::Unsupported, Part::Plan);
                    c.unknown_plans.insert(account.to_owned());
                }
                Parsed::Invalid => {
                    push(c, IssueCode::PlanShape, Severity::Invalid, Part::Plan);
                    c.unknown_plans.insert(account.to_owned());
                }
                Parsed::Valid(plan) => {
                    for code in check_plan(c, &record, &plan, &schedules) {
                        push(c, code, Severity::Invalid, Part::Plan);
                    }
                    if let Some(id) = &plan.linked_schedule_id {
                        if let Some(other) = linked.insert(id.clone(), index) {
                            let _ = other;
                            push(c, IssueCode::ScheduleShared, Severity::Invalid, Part::Plan);
                        }
                    }
                    let mut with_plan = record.clone();
                    with_plan.payoff_plan = Some(plan);
                    c.loans.insert(account.to_owned(), with_plan);
                }
            }
        }
        if !raw.get(keys::PAYOFF_PLAN).is_some() || c.unknown_plans.contains(account) {
            c.loans.entry(account.to_owned()).or_insert(record.clone());
        }
        // Adjustments.
        match parse_list::<Adjustment>(raw.get(keys::PERIOD_ADJUSTMENTS)) {
            None => push(c, IssueCode::AdjustmentShape, Severity::Invalid, Part::Adjustments),
            Some(list) => {
                let mut ids = HashSet::new();
                for parsed in list {
                    match parsed {
                        Parsed::Unsupported(_) => push(c, IssueCode::UnsupportedVersion, Severity::Unsupported, Part::Adjustments),
                        Parsed::Invalid => push(c, IssueCode::AdjustmentShape, Severity::Invalid, Part::Adjustments),
                        Parsed::Valid(a) => {
                            let shape = a.id.starts_with(keys::ADJUSTMENT_PREFIX) && a.id.len() > keys::ADJUSTMENT_PREFIX.len()
                                && id_ok(&a.id) && valid_date(&a.due_date) && money(a.amount) && a.amount > 0
                                && a.reason.as_ref().is_none_or(|r| r.len() <= MAX_REASON);
                            if !shape {
                                push(c, IssueCode::AdjustmentShape, Severity::Invalid, Part::Adjustments);
                            } else if !ids.insert(a.id.clone()) {
                                push(c, IssueCode::AdjustmentDuplicate, Severity::Invalid, Part::Adjustments);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The plan's own rules, given terms that read.
fn check_plan(c: &Checker, record: &LoanRecord, plan: &PayoffPlan, schedules: &[crate::schedules::Schedule]) -> Vec<IssueCode> {
    let mut out = vec![];
    if !c.accounts.get(record.account_id.as_str()).is_some_and(|a| a.kind == AccountKind::Tracking) {
        out.push(IssueCode::MissingLoanAccount);
    }
    let first = calendar::parse_date(&plan.first_due_date).ok();
    let dates_ok = valid_month(&plan.effective_month)
        && (1..=31).contains(&plan.due_day)
        && first.is_some_and(|f| calendar::clamp_day(f, plan.due_day) == f
            && plan.effective_month.as_str() <= &plan.first_due_date[..7])
        && match (plan.mode, &plan.payoff_by) {
            (PlanMode::Deadline, Some(by)) => valid_date(by) && by.as_str() >= plan.first_due_date.as_str(),
            (PlanMode::Deadline, None) | (_, Some(_)) => false,
            (_, None) => true,
        };
    if !dates_ok {
        out.push(IssueCode::PlanDates);
    }
    let amount_ok = money(plan.accepted_monthly)
        && plan.accepted_monthly >= record.monthly_payment
        && (plan.mode != PlanMode::Required || plan.accepted_monthly == record.monthly_payment);
    if !amount_ok {
        out.push(IssueCode::PlanAmount);
    }
    if plan.monthly_escrow.is_some_and(|e| !(0..=record.monthly_fees).contains(&e)) {
        out.push(IssueCode::EscrowAboveFees);
    }
    if plan.fund_from_category
        && !c.categories.get(record.category_id.as_str()).is_some_and(|cat| cat.payment_account().is_none())
    {
        out.push(IssueCode::PlanCategory);
    }
    if let Some(source) = &plan.source_account_id {
        if source == &record.account_id || !c.accounts.get(source.as_str()).is_some_and(|a| a.on_budget()) {
            out.push(IssueCode::PlanSource);
        }
    }
    match (&plan.linked_schedule_id, &plan.first_schedule_date) {
        (None, None) => {}
        (Some(id), Some(date)) => {
            let schedule = schedules.iter().find(|s| &s.id == id);
            let ok = calendar::parse_date(date).is_ok() && schedule.is_some_and(|s| {
                let anchor_day = calendar::parse_date(&s.anchor_date).map(|d| chrono::Datelike::day(&d));
                let to_loan = s.transaction.transfer_account_id.as_deref() == Some(record.account_id.as_str())
                    || s.transaction.splits.iter().any(|p| crate::ledger::transfer(p) == Some(record.account_id.as_str()));
                s.frequency == "monthly" && to_loan && anchor_day.is_ok_and(|day| {
                    calendar::parse_date(date).is_ok_and(|d| calendar::clamp_day(d, day) == d)
                })
            });
            if !ok {
                out.push(IssueCode::PlanSchedule);
            }
        }
        _ => out.push(IssueCode::PlanSchedule),
    }
    out
}

/// The declared membership is separate from eligibility to quote a payment.
/// A broken funding account still belongs to the plan until the user repairs it.
pub(crate) fn funding_members<'a>(records: impl Iterator<Item = &'a LoanRecord>) -> BTreeMap<String, BTreeSet<String>> {
    let mut members = BTreeMap::<String, BTreeSet<String>>::new();
    for record in records {
        if record.payoff_plan.as_ref().is_some_and(|p| p.fund_from_category) {
            members.entry(record.category_id.clone()).or_default().insert(record.account_id.clone());
        }
    }
    members
}

impl LoanEntry {
    pub(crate) fn declared_record(&self) -> Option<std::borrow::Cow<'_, LoanRecord>> {
        if self.plan_state == Some(LoanState::Repair) {
            return read_record(&self.raw, true).map(std::borrow::Cow::Owned);
        }
        self.record.as_ref().map(std::borrow::Cow::Borrowed)
    }
}

fn check_goals(c: &mut Checker) {
    let members = funding_members(c.loans.values());
    let unknown = c.unknown_plans.clone();
    let mut checked = HashSet::new();
    for cat in &c.b.categories {
        let Some(goal) = cat.extra.get("goal").filter(|g| g["goal_type"] == keys::GOAL_TYPE_LOAN) else { continue };
        checked.insert(cat.id.clone());
        let subject = serde_json::to_string(cat).unwrap_or_default();
        let location = Location::Category { id: cat.id.clone() };
        if cat.target != 0 {
            c.push(IssueCode::GoalTarget, Severity::Invalid, location.clone(), Part::Record, None, subject.clone());
        }
        let ids: Option<Vec<&str>> = goal.get(keys::LOAN_ACCOUNT_IDS).and_then(Value::as_array)
            .and_then(|a| a.iter().map(|v| v.as_str().filter(|s| id_ok(s))).collect());
        let Some(ids) = ids.filter(|ids| !ids.is_empty() && ids.windows(2).all(|w| w[0] < w[1])) else {
            c.push(IssueCode::GoalShape, Severity::Invalid, location, Part::Record, None, subject);
            continue;
        };
        if ids.iter().any(|id| unknown.contains(*id)) {
            continue;
        }
        let expected = members.get(&cat.id).cloned().unwrap_or_default();
        if ids.iter().copied().collect::<BTreeSet<_>>() != expected.iter().map(String::as_str).collect() {
            c.push(IssueCode::GoalMembership, Severity::Invalid, location, Part::Record, None, subject);
        }
    }
    for (category, loans) in members {
        if checked.contains(&category) {
            continue;
        }
        for loan in loans {
            let index = c.b.extra.get(keys::LOANS).and_then(Value::as_array)
                .and_then(|l| l.iter().position(|r| r["accountId"] == loan.as_str())).unwrap_or(0);
            let subject = c.b.extra[keys::LOANS][index].to_string();
            c.push(IssueCode::GoalMembership, Severity::Invalid, Location::Loan { index }, Part::Plan, Some(&loan), subject);
        }
    }
}

/// Where a transaction's loan evidence sits.
#[derive(Default)]
struct Evidence {
    header_allocations: Option<Option<Vec<Parsed<Allocation>>>>,
    header_charge: Option<Parsed<Charge>>,
    split_allocations: Vec<Option<Option<Vec<Parsed<Allocation>>>>>,
    split_charges: Vec<Option<Parsed<Charge>>>,
}

fn check_transaction(c: &mut Checker, t: &Transaction) {
    let has = |extra: &crate::domain::Extra| {
        extra.contains_key(keys::LOAN_ALLOCATIONS) || extra.contains_key(keys::LOAN_CHARGE) || extra.contains_key(keys::LEG_ID)
    };
    if !has(&t.extra) && !t.splits.iter().any(|s| has(&s.extra)) {
        return;
    }
    let subject = serde_json::to_string(t).unwrap_or_default();
    let location = Location::Transaction { id: t.id.clone() };
    let mut found: Vec<(IssueCode, Severity, Option<String>)> = vec![];
    let mut issue = |code, severity, loan: Option<&str>| found.push((code, severity, loan.map(str::to_owned)));

    // Leg identity.
    let mut legs: HashMap<&str, usize> = HashMap::new();
    for (i, s) in t.splits.iter().enumerate() {
        if let Some(raw) = s.extra.get(keys::LEG_ID) {
            let ok = raw.as_str().is_some_and(|id| id.starts_with(keys::LEG_PREFIX) && id.len() > keys::LEG_PREFIX.len() && id_ok(id));
            if !ok || legs.insert(raw.as_str().unwrap_or_default(), i).is_some() {
                issue(IssueCode::LegId, Severity::Invalid, None);
            }
        }
    }
    let ev = Evidence {
        header_allocations: t.extra.get(keys::LOAN_ALLOCATIONS).map(|v| parse_list(Some(v))),
        header_charge: t.extra.get(keys::LOAN_CHARGE).map(parse_versioned),
        split_allocations: t.splits.iter().map(|s| s.extra.get(keys::LOAN_ALLOCATIONS).map(|v| parse_list(Some(v)))).collect(),
        split_charges: t.splits.iter().map(|s| s.extra.get(keys::LOAN_CHARGE).map(parse_versioned)).collect(),
    };
    // Versions and readability first.
    let mut unreadable = false;
    for list in ev.header_allocations.iter().chain(ev.split_allocations.iter().flatten()) {
        match list {
            None => { issue(IssueCode::AllocationShape, Severity::Invalid, None); unreadable = true; }
            Some(items) => for p in items {
                match p {
                    Parsed::Unsupported(_) => { issue(IssueCode::UnsupportedVersion, Severity::Unsupported, None); unreadable = true; }
                    Parsed::Invalid => { issue(IssueCode::AllocationShape, Severity::Invalid, None); unreadable = true; }
                    Parsed::Valid(_) => {}
                }
            },
        }
    }
    for p in ev.header_charge.iter().chain(ev.split_charges.iter().flatten()) {
        match p {
            Parsed::Unsupported(_) => { issue(IssueCode::UnsupportedVersion, Severity::Unsupported, None); unreadable = true; }
            Parsed::Invalid => { issue(IssueCode::ChargeShape, Severity::Invalid, None); unreadable = true; }
            Parsed::Valid(_) => {}
        }
    }
    // One owner for each role.
    let header_alloc = ev.header_allocations.is_some();
    let header_charge = ev.header_charge.is_some();
    let split_alloc = ev.split_allocations.iter().any(Option::is_some);
    let split_charge = ev.split_charges.iter().any(Option::is_some);
    let split_both = ev.split_allocations.iter().zip(&ev.split_charges).any(|(a, ch)| a.is_some() && ch.is_some());
    if (header_alloc && header_charge) || (header_alloc && split_alloc) || (header_charge && split_charge) || split_both {
        issue(IssueCode::OwnerConflict, Severity::Invalid, None);
    }
    let top_transfer = t.transfer_account_id.as_deref();
    let split_transfers = t.splits.iter().any(|s| crate::ledger::transfer(s).is_some());
    if top_transfer.is_some() && (split_alloc || header_charge || split_charge) {
        issue(IssueCode::OwnerConflict, Severity::Invalid, None);
    }
    if top_transfer.is_none() && header_alloc {
        issue(IssueCode::AllocationOwner, Severity::Invalid, None);
    }
    if split_transfers && header_charge {
        issue(IssueCode::OwnerConflict, Severity::Invalid, None);
    }
    if unreadable {
        drop(issue);
        for (code, severity, loan) in found {
            c.push(code, severity, location.clone(), Part::Record, loan.as_deref(), subject.clone());
        }
        return;
    }
    let valid = |list: &Option<Option<Vec<Parsed<Allocation>>>>| -> Vec<Allocation> {
        list.clone().flatten().unwrap_or_default().into_iter().filter_map(Parsed::valid).collect()
    };
    let loans = &c.loans;
    // Field rules shared by every allocation.
    let check_allocation = |a: &Allocation, issue: &mut dyn FnMut(IssueCode, Severity, Option<&str>)| {
        let loan = loans.get(&a.loan_account_id);
        if loan.is_none() {
            issue(IssueCode::AllocationLoan, Severity::Invalid, Some(&a.loan_account_id));
        }
        let schedule = [a.schedule_id.is_some(), a.scheduled_date.is_some(), a.scheduled_amount.is_some()];
        let shape = money(a.amount) && a.amount > 0
            && match a.kind {
                AllocationKind::Installment => a.due_date.as_deref().is_some_and(valid_date),
                AllocationKind::PrincipalOnly => a.due_date.is_none() && !schedule.contains(&true) && a.cost_leg_ids.is_empty(),
            }
            && (schedule == [true; 3] || schedule == [false; 3])
            && a.schedule_id.as_deref().is_none_or(|s| !s.is_empty() && s.len() <= MAX_SCHEDULE_ID)
            && a.scheduled_date.as_deref().is_none_or(valid_date)
            && a.scheduled_amount.is_none_or(|s| s > 0 && s <= a.amount);
        if !shape {
            issue(IssueCode::AllocationShape, Severity::Invalid, Some(&a.loan_account_id));
        }
        // An installment date on a planned loan is one of its due dates.
        if let (Some(plan), Some(due)) = (loan.and_then(|l| l.payoff_plan.as_ref()), a.due_date.as_deref()) {
            if due >= plan.first_due_date.as_str() && !on_plan_calendar(plan, due) {
                issue(IssueCode::AllocationShape, Severity::Invalid, Some(&a.loan_account_id));
            }
        }
    };
    let duplicates = |list: &[Allocation]| {
        let mut keys = HashSet::new();
        list.iter().any(|a| !keys.insert(a.key()))
    };
    // Does `amount` (signed, seen from `t.account_id`) moving to or from `peer` pay `loan`?
    let pays = |loan: &str, peer: &str, amount: i64| (peer == loan && amount < 0) || (t.account_id == loan && amount > 0 && peer != loan);
    let check_charge = |ch: &Charge, debit: i64, issue: &mut dyn FnMut(IssueCode, Severity, Option<&str>)| {
        if !loans.contains_key(&ch.loan_account_id) {
            issue(IssueCode::AllocationLoan, Severity::Invalid, Some(&ch.loan_account_id));
        }
        let total = ch.total();
        if !valid_date(&ch.due_date) || total.is_none_or(|t| t == 0) {
            issue(IssueCode::ChargeShape, Severity::Invalid, Some(&ch.loan_account_id));
        } else if debit >= 0 || total != Some(-debit) {
            issue(IssueCode::ChargeSum, Severity::Invalid, Some(&ch.loan_account_id));
        }
    };

    if let Some(peer) = top_transfer {
        // A whole transfer: allocations on the header alone.
        let list = valid(&ev.header_allocations);
        for a in &list {
            check_allocation(a, &mut issue);
            if !pays(&a.loan_account_id, peer, t.amount) {
                issue(IssueCode::AllocationOwner, Severity::Invalid, Some(&a.loan_account_id));
            }
            if !a.cost_leg_ids.is_empty() {
                issue(IssueCode::CostLink, Severity::Invalid, Some(&a.loan_account_id));
            }
        }
        if duplicates(&list) {
            issue(IssueCode::AllocationDuplicate, Severity::Invalid, None);
        }
        if !list.is_empty() && list.iter().try_fold(0i64, |s, a| s.checked_add(a.amount)) != t.amount.checked_abs() {
            issue(IssueCode::AllocationSum, Severity::Invalid, None);
        }
    } else {
        // Split transfers own their allocations; expense siblings own charges.
        let mut referenced: HashMap<String, usize> = HashMap::new();
        for (i, s) in t.splits.iter().enumerate() {
            let list = valid(&ev.split_allocations[i]);
            if ev.split_allocations[i].is_none() {
                continue;
            }
            let Some(peer) = crate::ledger::transfer(s) else {
                issue(IssueCode::AllocationOwner, Severity::Invalid, None);
                continue;
            };
            let own_leg = leg_id(s);
            if own_leg.is_none() {
                issue(IssueCode::LegId, Severity::Invalid, None);
            }
            let mut costs = 0i64;
            for a in &list {
                check_allocation(a, &mut issue);
                if !pays(&a.loan_account_id, peer, s.amount) {
                    issue(IssueCode::AllocationOwner, Severity::Invalid, Some(&a.loan_account_id));
                }
                for cost in &a.cost_leg_ids {
                    let target = legs.get(cost.as_str()).copied();
                    let sibling = target.filter(|j| Some(cost.as_str()) != own_leg && *j != i).map(|j| &t.splits[j]);
                    let charge = sibling.filter(|p| crate::ledger::transfer(p).is_none())
                        .and_then(|p| ev.split_charges[legs[cost.as_str()]].clone().and_then(Parsed::valid).map(|ch| (p, ch)));
                    match charge {
                        Some((p, ch)) if ch.source == ChargeSource::Sibling && ch.loan_account_id == a.loan_account_id
                            && a.kind == AllocationKind::Installment && a.due_date.as_deref() == Some(ch.due_date.as_str()) =>
                        {
                            costs = costs.saturating_add(p.amount.saturating_abs());
                        }
                        _ => issue(IssueCode::CostLink, Severity::Invalid, Some(&a.loan_account_id)),
                    }
                    *referenced.entry(cost.clone()).or_default() += 1;
                }
            }
            if duplicates(&list) {
                issue(IssueCode::AllocationDuplicate, Severity::Invalid, None);
            }
            let total = list.iter().try_fold(0i64, |sum, a| sum.checked_add(a.amount));
            if !list.is_empty() && total != s.amount.checked_abs().and_then(|m| m.checked_add(costs)) {
                issue(IssueCode::AllocationSum, Severity::Invalid, None);
            }
        }
        for (i, s) in t.splits.iter().enumerate() {
            let Some(ch) = ev.split_charges[i].clone().and_then(Parsed::valid) else { continue };
            if crate::ledger::transfer(s).is_some() {
                issue(IssueCode::ChargeOwner, Severity::Invalid, Some(&ch.loan_account_id));
                continue;
            }
            check_charge(&ch, s.amount, &mut issue);
            match ch.source {
                ChargeSource::Generated => issue(IssueCode::ChargeOwner, Severity::Invalid, Some(&ch.loan_account_id)),
                ChargeSource::Sibling => {
                    let owned = leg_id(s).map_or(0, |id| referenced.get(id).copied().unwrap_or(0));
                    if !split_transfers || owned != 1 {
                        issue(IssueCode::CostLink, Severity::Invalid, Some(&ch.loan_account_id));
                    }
                }
                ChargeSource::Statement => {
                    if split_transfers {
                        issue(IssueCode::ChargeOwner, Severity::Invalid, Some(&ch.loan_account_id));
                    }
                }
            }
        }
        if referenced.values().any(|n| *n > 1) {
            issue(IssueCode::CostLink, Severity::Invalid, None);
        }
        if let Some(ch) = ev.header_charge.clone().and_then(Parsed::valid) {
            check_charge(&ch, t.amount, &mut issue);
            match ch.source {
                ChargeSource::Sibling => issue(IssueCode::ChargeOwner, Severity::Invalid, Some(&ch.loan_account_id)),
                ChargeSource::Generated => {
                    let parts: Vec<ChargeComponent> = ChargeComponent::ALL.into_iter().filter(|p| ch.component(*p) != 0).collect();
                    let id_ok = matches!(parts.as_slice(), [one] if t.id == crate::loan_charges::charge_id(&ch.loan_account_id, &ch.due_date, *one));
                    if !id_ok || t.account_id != ch.loan_account_id {
                        issue(IssueCode::ChargeId, Severity::Invalid, Some(&ch.loan_account_id));
                    }
                }
                ChargeSource::Statement => {}
            }
        }
    }
    drop(issue);
    for (code, severity, loan) in found {
        c.push(code, severity, location.clone(), Part::Record, loan.as_deref(), subject.clone());
    }
}

/// Whether `due` is one of the plan's installment dates.
pub fn on_plan_calendar(plan: &PayoffPlan, due: &str) -> bool {
    let (Ok(first), Ok(date)) = (calendar::parse_date(&plan.first_due_date), calendar::parse_date(due)) else { return false };
    let months = calendar::months_between(first, date);
    months >= 0 && u32::try_from(months).ok()
        .and_then(|m| calendar::monthly_date(first, plan.due_day, m).ok())
        .is_some_and(|d| d == date)
}

fn check_history(c: &mut Checker) {
    let Some(raw) = c.b.extra.get("freshStartHistory").and_then(|h| h.get(keys::LOAN_PERIODS)) else { return };
    let subject = raw.to_string();
    let push = |c: &mut Checker, code, severity| c.push(code, severity, Location::History, Part::Record, None, subject.clone());
    let Some(list) = parse_list::<Period>(Some(raw)) else {
        push(c, IssueCode::PeriodShape, Severity::Invalid);
        return;
    };
    let mut keys = HashSet::new();
    for parsed in list {
        match parsed {
            Parsed::Unsupported(_) => push(c, IssueCode::UnsupportedVersion, Severity::Unsupported),
            Parsed::Invalid => push(c, IssueCode::PeriodShape, Severity::Invalid),
            Parsed::Valid(p) => {
                let covered = p.occurrences.iter().try_fold(0i64, |s, o| {
                    (money(o.covered) && !o.schedule_id.is_empty() && valid_date(&o.scheduled_date)).then(|| s.checked_add(o.covered)).flatten()
                });
                let shape = id_ok(&p.loan_account_id) && valid_date(&p.due_date)
                    && [p.paid, p.interest, p.fees, p.escrow, p.unclassified].iter().all(|v| money(*v))
                    && covered.is_some_and(|sum| sum <= p.paid);
                if !shape {
                    push(c, IssueCode::PeriodShape, Severity::Invalid);
                } else if !keys.insert((p.loan_account_id.clone(), p.due_date.clone())) {
                    push(c, IssueCode::PeriodDuplicate, Severity::Invalid);
                }
            }
        }
    }
}

fn check_schedules(c: &mut Checker) {
    let Some(rows) = c.b.extra.get("schedules").and_then(Value::as_array) else { return };
    for row in rows {
        if let Some(reason) = row.get(keys::LOAN_PAUSE_REASON) {
            if serde_json::from_value::<PauseReason>(reason.clone()).is_err() {
                let id = row["id"].as_str().unwrap_or_default().to_owned();
                c.push(IssueCode::PauseReason, Severity::Invalid, Location::Schedule { id }, Part::Record, None, row.to_string());
            }
        }
    }
}

/// The message for an issue that stops a write, naming what people see.
fn message(b: &Budget, issue: &Issue) -> String {
    let account = |id: &str| b.accounts.iter().find(|a| a.id == id).map_or_else(|| id.to_owned(), |a| a.name.clone());
    let loan = issue.loan_account_id.as_deref().map(account).unwrap_or_default();
    use IssueCode::*;
    match (issue.code, &issue.location) {
        (UnsupportedVersion, _) => t!("This budget has loan records from a newer version of UrBudget. Update the app before changing it."),
        // A matched payment whose cents changed without its match (plan 9.5, "Evidence and
        // edits"): the person reassigns or removes the match, or keeps the amount.
        (AllocationSum, Location::Transaction { .. }) => {
            t!("This loan payment is matched to its loan's plan, so its amount can't change on its own. Keep its amount, or delete it and record the payment again.")
        }
        (_, Location::Category { id }) => {
            let name = b.categories.iter().find(|c| &c.id == id).map_or(id.as_str(), |c| c.name.as_str());
            t!("The loans funded from {name} don't match the loans its target lists.", name)
        }
        (_, Location::Transaction { id }) => {
            let date = b.transactions.iter().find(|t| &t.id == id).map_or("", |t| t.date.as_str());
            t!("The transaction on {date} has invalid loan payment details.", date)
        }
        (_, Location::History) => t!("The fresh-start history could not be read."),
        (_, Location::Schedule { .. }) => t!("Invalid scheduled transaction details."),
        (MissingLoanAccount, Location::Loan { .. }) if issue.part == Part::Terms => t!("Missing loan account"),
        (_, Location::Loan { .. }) if issue.part != Part::Terms => t!("The payoff plan for {name} is invalid.", name = loan),
        _ => t!("Invalid loan terms"),
    }
}

/// Refuses writing a budget that holds a loan record version this app can't write.
pub fn writable(b: &Budget) -> Result<(), String> {
    match inspect(b).iter().find(|i| i.severity == Severity::Unsupported) {
        Some(issue) => Err(message(b, issue)),
        None => Ok(()),
    }
}

/// The check for a new write. `before` is the budget the change started from; None for a
/// whole budget arriving from outside (import, restore, a merge without a base). Records newly
/// made invalid are refused; damage that was already there and wasn't changed is tolerated, as
/// is legacy damage arriving from outside, so existing budgets stay readable. A record version
/// this app can't write always refuses the write.
pub fn validate_write(before: Option<&Budget>, after: &Budget) -> Result<(), String> {
    match before {
        Some(before) => Baseline::of(before).check(after),
        None => check_after(None, after),
    }
}

/// What a budget already had wrong, kept so a write that changes the budget in place (or a
/// caller that has no copy of it afterwards) can be checked as [`validate_write`] checks it:
/// `Baseline::of(&before)` before the change, `check(&after)` after it. Damage it lists stays
/// tolerated while that record is unchanged.
pub struct Baseline(HashSet<(IssueCode, String)>);

impl Baseline {
    pub fn of(before: &Budget) -> Self {
        Self(inspect(before).into_iter().map(|i| (i.code, i.subject)).collect())
    }

    /// [`validate_write`] of `after` against the budget this was taken of.
    pub fn check(&self, after: &Budget) -> Result<(), String> {
        check_after(Some(&self.0), after)
    }
}

fn check_after(earlier: Option<&HashSet<(IssueCode, String)>>, after: &Budget) -> Result<(), String> {
    let issues = inspect(after);
    if let Some(issue) = issues.iter().find(|i| i.severity == Severity::Unsupported) {
        return Err(message(after, issue));
    }
    for issue in &issues {
        let existed = earlier.is_some_and(|e| e.contains(&(issue.code, issue.subject.clone())));
        let tolerated = existed || (earlier.is_none() && issue.severity == Severity::Repair);
        if !tolerated {
            return Err(message(after, issue));
        }
    }
    Ok(())
}

/// The check for a sync merge's result (brief 01): as [`validate_write`], with an issue tolerated
/// when either merged version already had it, or when it is legacy damage needing repair. A
/// combination that newly breaks a record (a membership the two versions only made together, a
/// reference the other side removed) is refused, and the merge asks for a whole version instead.
pub fn validate_merge(sides: [&Budget; 2], after: &Budget) -> Result<(), String> {
    let issues = inspect(after);
    if let Some(issue) = issues.iter().find(|i| i.severity == Severity::Unsupported) {
        return Err(message(after, issue));
    }
    // The sides are read only when the result has an issue that isn't a repair.
    if issues.iter().all(|i| i.severity == Severity::Repair) {
        return Ok(());
    }
    let earlier: HashSet<(IssueCode, String)> = sides.iter().flat_map(|b| inspect(b)).map(|i| (i.code, i.subject)).collect();
    match issues.iter().find(|i| i.severity != Severity::Repair && !earlier.contains(&(i.code, i.subject.clone()))) {
        Some(issue) => Err(message(after, issue)),
        None => Ok(()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::domain::{Account, Category, Cleared};
    use serde_json::json;

    /// A budget with checking, a car loan of 12,000.00 at 6% with a 350.00 minimum, and an Auto
    /// category, as in the plan's examples.
    pub fn car_budget() -> Budget {
        let mut b = crate::test_support::sample();
        b.accounts.push(Account {
            extra: Default::default(), id: "car".into(), name: "Car loan".into(),
            kind: AccountKind::Tracking, opening_balance: -1_200_000, archived: false,
        });
        b.accounts[0].opening_balance = 5_000_000;
        b.categories.push(Category {
            extra: Default::default(), id: "auto".into(), name: "Auto".into(), group: "Bills".into(), target: 0,
        });
        b.extra.insert("loans".into(), json!([{
            "accountId": "car", "categoryId": "auto", "annualRateBasisPoints": 600,
            "monthlyPayment": 35000, "monthlyFees": 0, "rateHistory": []
        }]));
        b
    }

    pub fn plan() -> Value {
        json!({"version": 1, "effectiveMonth": "2027-01", "firstDueDate": "2027-01-20", "dueDay": 20,
            "mode": "monthly", "acceptedMonthly": 45000, "fundFromCategory": true, "sourceAccountId": "cash"})
    }

    pub fn planned(plan: Value) -> Budget {
        let mut b = car_budget();
        b.extra.get_mut("loans").unwrap()[0]["payoffPlan"] = plan.clone();
        if plan["fundFromCategory"] == true {
            b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra
                .insert("goal".into(), json!({"goal_type": "LOAN", "loanAccountIds": ["car"]}));
        }
        b
    }

    pub fn transfer(id: &str, date: &str, amount: i64) -> Transaction {
        Transaction {
            extra: Default::default(), id: id.into(), date: date.into(), account_id: "cash".into(),
            payee: "".into(), memo: "".into(), amount: -amount, status: Cleared::Uncleared,
            splits: vec![Split { extra: Default::default(), category_id: Some("auto".into()), amount: -amount }],
            transfer_account_id: Some("car".into()), transfer_status: Some(Cleared::Uncleared),
        }
    }

    fn codes(b: &Budget) -> Vec<IssueCode> {
        inspect(b).into_iter().map(|i| i.code).collect()
    }

    #[test]
    fn the_contract_example_reads_round_trips_and_keeps_unknown_keys() {
        let mut p = plan();
        p["linkedScheduleId"] = json!("car-transfer");
        p["firstScheduleDate"] = json!("2027-01-18");
        p["futureKey"] = json!({"kept": true});
        let mut b = planned(p.clone());
        b.extra.insert("schedules".into(), json!([{
            "id": "car-transfer", "nextDate": "2027-01-18", "anchorDate": "2027-01-18", "frequency": "monthly",
            "paused": false, "transaction": transfer("template", "2027-01-18", 35000)
        }]));
        crate::domain::validate(&b).unwrap();
        assert_eq!(inspect(&b), vec![]);
        let loan = loan_for(&b, "car").unwrap();
        assert_eq!(loan.state, LoanState::Ready);
        let plan = loan.plan().unwrap();
        assert_eq!((plan.mode, plan.accepted_monthly, plan.extra["futureKey"].clone()), (PlanMode::Monthly, 45000, json!({"kept": true})));
        assert_eq!(serde_json::to_value(plan).unwrap(), p, "camelCase, omitted optionals, unknown keys kept");
        assert!(crate::format::required(&b).reasons.contains(&crate::format::Reason::LoanPlans));
        assert!(crate::format::required(&car_budget()).reasons.is_empty());
    }

    #[test]
    fn one_damaged_legacy_loan_is_kept_flagged_and_its_siblings_still_read() {
        let mut b = car_budget();
        b.accounts.push(Account { extra: Default::default(), id: "boat".into(), name: "Boat".into(),
            kind: AccountKind::Tracking, opening_balance: -50000, archived: false });
        let damaged = json!({"accountId": "boat", "categoryId": "auto", "annualRateBasisPoints": "six", "monthlyPayment": 0});
        b.extra.get_mut("loans").unwrap().as_array_mut().unwrap().push(damaged.clone());
        let loans = read_loans(&b);
        assert_eq!(loans.len(), 2);
        assert_eq!((loans[0].state, loans[1].state), (LoanState::Ready, LoanState::Repair));
        assert!(!loans[1].automatic());
        assert_eq!(loans[1].raw, damaged, "kept exactly as it was");
        // An unrelated change to a budget with old damage still saves; new damage doesn't.
        let mut edited = b.clone();
        edited.name = "Renamed".into();
        validate_write(Some(&b), &edited).unwrap();
        validate_write(None, &b).unwrap();
        let mut broken = car_budget();
        broken.extra.get_mut("loans").unwrap()[0]["monthlyPayment"] = json!(0);
        assert_eq!(validate_write(Some(&car_budget()), &broken).unwrap_err(), "Invalid loan terms");
    }

    #[test]
    fn plans_are_checked_against_terms_dates_category_source_and_schedule() {
        let ok = planned(plan());
        assert_eq!(codes(&ok), vec![]);
        let cases: Vec<(&str, Value, IssueCode)> = vec![
            ("dueDay", json!(21), IssueCode::PlanDates),
            ("firstDueDate", json!("2027-02-30"), IssueCode::PlanDates),
            ("effectiveMonth", json!("2027-02"), IssueCode::PlanDates),
            ("payoffBy", json!("2028-12-20"), IssueCode::PlanDates),
            ("acceptedMonthly", json!(34999), IssueCode::PlanAmount),
            ("monthlyEscrow", json!(1), IssueCode::EscrowAboveFees),
            ("sourceAccountId", json!("car"), IssueCode::PlanSource),
            ("linkedScheduleId", json!("nowhere"), IssueCode::PlanSchedule),
        ];
        for (key, value, code) in cases {
            let mut p = plan();
            p[key] = value;
            assert!(codes(&planned(p)).contains(&code), "{key}");
        }
        let mut required = plan();
        required["mode"] = json!("required");
        assert!(codes(&planned(required.clone())).contains(&IssueCode::PlanAmount));
        required["acceptedMonthly"] = json!(35000);
        assert_eq!(codes(&planned(required)), vec![]);
        let mut deadline = plan();
        deadline["mode"] = json!("deadline");
        assert!(codes(&planned(deadline.clone())).contains(&IssueCode::PlanDates));
        deadline["payoffBy"] = json!("2028-12-20");
        assert_eq!(codes(&planned(deadline)), vec![]);
        // A 31st due day is fine in a short month when the date is clamped.
        let mut short = plan();
        (short["dueDay"], short["firstDueDate"], short["effectiveMonth"]) = (json!(31), json!("2027-02-28"), json!("2027-02"));
        assert_eq!(codes(&planned(short)), vec![]);
    }

    #[test]
    fn a_newer_record_version_blocks_writing_but_reads_as_unsupported() {
        let mut p = plan();
        p["version"] = json!(2);
        p["somethingNew"] = json!(true);
        let b = planned(p);
        let loan = loan_for(&b, "car").unwrap();
        assert_eq!(loan.state, LoanState::Unsupported);
        assert!(loan.plan().is_none() && !loan.automatic());
        assert!(writable(&b).unwrap_err().contains("newer version"));
        assert!(validate_write(Some(&b), &b).is_err(), "even unchanged");
        let mut missing = plan();
        missing.as_object_mut().unwrap().remove("version");
        assert!(codes(&planned(missing)).contains(&IssueCode::PlanShape));
    }

    #[test]
    fn the_goal_lists_exactly_the_plans_funded_from_its_category() {
        let b = planned(plan());
        let goal = |b: &mut Budget, v: Value| b.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.insert("goal".into(), v);
        let mut unsorted = b.clone();
        unsorted.accounts.push(Account { extra: Default::default(), id: "bike".into(), name: "Bike".into(),
            kind: AccountKind::Tracking, opening_balance: -1000, archived: false });
        goal(&mut unsorted, json!({"goal_type": "LOAN", "loanAccountIds": ["car", "bike"]}));
        assert!(codes(&unsorted).contains(&IssueCode::GoalShape));
        let mut extra_member = b.clone();
        goal(&mut extra_member, json!({"goal_type": "LOAN", "loanAccountIds": ["bike", "car"]}));
        assert!(codes(&extra_member).contains(&IssueCode::GoalMembership));
        let mut no_goal = b.clone();
        no_goal.categories.iter_mut().find(|c| c.id == "auto").unwrap().extra.remove("goal");
        assert!(codes(&no_goal).contains(&IssueCode::GoalMembership));
        let loan = loan_for(&no_goal, "car").unwrap();
        assert_eq!(loan.plan_state, Some(LoanState::Repair));
        assert!(loan.plan().is_none());
        let mut target = b.clone();
        target.categories.iter_mut().find(|c| c.id == "auto").unwrap().target = 45000;
        assert!(codes(&target).contains(&IssueCode::GoalTarget));
        let mut snoozed = b.clone();
        goal(&mut snoozed, json!({"goal_type": "LOAN", "loanAccountIds": ["car"], "goal_snoozed_at": "2027-01"}));
        assert_eq!(codes(&snoozed), vec![]);
        // Two plans, one shared category, the exact sorted set.
        let mut shared = b.clone();
        shared.accounts.push(Account { extra: Default::default(), id: "bike".into(), name: "Bike".into(),
            kind: AccountKind::Tracking, opening_balance: -100000, archived: false });
        let mut second = shared.extra["loans"][0].clone();
        second["accountId"] = json!("bike");
        shared.extra.get_mut("loans").unwrap().as_array_mut().unwrap().push(second);
        assert!(codes(&shared).contains(&IssueCode::GoalMembership));
        goal(&mut shared, json!({"goal_type": "LOAN", "loanAccountIds": ["bike", "car"]}));
        assert_eq!(codes(&shared), vec![]);
    }

    fn with_tx(t: Transaction) -> Budget {
        let mut b = planned(plan());
        b.transactions.push(t);
        b
    }

    fn alloc(amount: i64, due: Option<&str>) -> Value {
        let mut a = json!({"version": 1, "loanAccountId": "car", "kind": if due.is_some() { "installment" } else { "principalOnly" }, "amount": amount});
        if let Some(due) = due { a["dueDate"] = json!(due); }
        a
    }

    #[test]
    fn a_whole_transfer_owns_its_allocations_on_the_header_alone() {
        let mut t = transfer("p", "2027-01-17", 45000);
        t.extra.insert("loanAllocations".into(), json!([alloc(35000, Some("2027-01-20")), alloc(10000, None)]));
        assert_eq!(codes(&with_tx(t.clone())), vec![]);
        // The contract's fixture A.
        let mut a = transfer("a", "2027-01-17", 15000);
        a.extra.insert("loanAllocations".into(), json!([{"version": 1, "loanAccountId": "car", "kind": "installment",
            "dueDate": "2027-01-20", "amount": 15000, "scheduleId": "car-transfer", "scheduledDate": "2027-01-18", "scheduledAmount": 15000}]));
        assert_eq!(codes(&with_tx(a.clone())), vec![]);
        let broken: Vec<(Box<dyn Fn(&mut Transaction)>, IssueCode)> = vec![
            (Box::new(|t| { t.extra.insert("loanAllocations".into(), json!([alloc(35000, Some("2027-01-20"))])); }), IssueCode::AllocationSum),
            (Box::new(|t| { t.extra.insert("loanAllocations".into(), json!([alloc(22500, Some("2027-01-20")), alloc(22500, Some("2027-01-20"))])); }), IssueCode::AllocationDuplicate),
            (Box::new(|t| { t.extra.insert("loanAllocations".into(), json!([alloc(45000, Some("2027-01-21"))])); }), IssueCode::AllocationShape),
            (Box::new(|t| { t.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"statement","interest":100})); }), IssueCode::OwnerConflict),
            (Box::new(|t| { t.splits[0].extra.insert("loanAllocations".into(), json!([alloc(45000, Some("2027-01-20"))])); }), IssueCode::OwnerConflict),
            (Box::new(|t| { t.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":45000,"scheduleId":"x"}])); }), IssueCode::AllocationShape),
            (Box::new(|t| { t.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":45000,"costLegIds":["lg-1"]}])); }), IssueCode::CostLink),
            (Box::new(|t| { t.transfer_account_id = Some("card".into()); }), IssueCode::AllocationOwner),
        ];
        for (i, (change, code)) in broken.into_iter().enumerate() {
            let mut bad = t.clone();
            change(&mut bad);
            let b = with_tx(bad);
            assert!(codes(&b).contains(&code), "case {i}: {:?}", codes(&b));
            assert!(validate_write(Some(&with_tx(t.clone())), &b).is_err(), "case {i}");
        }
        // The receiving side can own the same transfer.
        let mut receiving = t.clone();
        receiving.account_id = "car".into();
        receiving.transfer_account_id = Some("cash".into());
        receiving.amount = 45000;
        receiving.splits[0].amount = 45000;
        assert_eq!(codes(&with_tx(receiving)), vec![]);
    }

    fn split_payment() -> Transaction {
        // 390.00 principal to the loan and a 60.00 interest expense, one cash debit of 450.00.
        let mut t = transfer("split", "2027-01-20", 45000);
        t.transfer_account_id = None;
        t.transfer_status = None;
        t.splits = vec![
            Split { category_id: Some("auto".into()), amount: -39000, extra: json!({
                "transferAccountId": "car", "transferStatus": "uncleared", "legId": "lg-pay",
                "loanAllocations": [{"version":1,"loanAccountId":"car","kind":"installment","dueDate":"2027-01-20","amount":45000,"costLegIds":["lg-int"]}]
            }).as_object().unwrap().clone().into() },
            Split { category_id: Some("auto".into()), amount: -6000, extra: json!({
                "legId": "lg-int",
                "loanCharge": {"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"sibling","interest":6000}
            }).as_object().unwrap().clone().into() },
        ];
        t
    }

    #[test]
    fn a_split_transfer_owns_its_allocation_and_links_its_sibling_cost_once() {
        let t = split_payment();
        crate::domain::validate(&with_tx(t.clone())).unwrap();
        assert_eq!(codes(&with_tx(t.clone())), vec![]);
        let broken: Vec<(Box<dyn Fn(&mut Transaction)>, IssueCode)> = vec![
            // The credit must be the principal plus the linked cost.
            (Box::new(|t| { t.splits[0].extra.get_mut("loanAllocations").unwrap()[0]["amount"] = json!(39000); }), IssueCode::AllocationSum),
            // A dangling, self or reused cost link.
            (Box::new(|t| { t.splits[0].extra.get_mut("loanAllocations").unwrap()[0]["costLegIds"] = json!(["lg-none"]); }), IssueCode::CostLink),
            (Box::new(|t| { t.splits[0].extra.get_mut("loanAllocations").unwrap()[0]["costLegIds"] = json!(["lg-pay"]); }), IssueCode::CostLink),
            (Box::new(|t| { t.splits[0].extra.get_mut("loanAllocations").unwrap()[0]["costLegIds"] = json!(["lg-int", "lg-int"]); }), IssueCode::CostLink),
            // An unowned sibling charge.
            (Box::new(|t| { t.splits[0].extra.get_mut("loanAllocations").unwrap()[0]["costLegIds"] = json!([]);
                t.splits[0].extra.get_mut("loanAllocations").unwrap()[0]["amount"] = json!(39000); }), IssueCode::CostLink),
            // Both roles on one split, the same role on header and split.
            (Box::new(|t| { t.splits[1].extra.insert("loanAllocations".into(), json!([alloc(6000, None)])); }), IssueCode::OwnerConflict),
            (Box::new(|t| { t.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"statement","interest":45000})); }), IssueCode::OwnerConflict),
            // Charges must add up to their debit; leg IDs must be unique.
            (Box::new(|t| { t.splits[1].extra.get_mut("loanCharge").unwrap()["interest"] = json!(5000); }), IssueCode::ChargeSum),
            (Box::new(|t| { t.splits[1].extra.insert("legId".into(), json!("lg-pay")); }), IssueCode::LegId),
            (Box::new(|t| { t.splits[0].extra.remove("legId"); }), IssueCode::LegId),
            // A charge on the transfer leg itself.
            (Box::new(|t| { t.splits[0].extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"sibling","interest":39000})); }), IssueCode::OwnerConflict),
        ];
        for (i, (change, code)) in broken.into_iter().enumerate() {
            let mut bad = t.clone();
            change(&mut bad);
            assert!(codes(&with_tx(bad)).contains(&code), "case {i}");
        }
        // Reordering the splits keeps the links: they are by leg ID, never by position.
        let mut reordered = t.clone();
        reordered.splits.reverse();
        assert_eq!(codes(&with_tx(reordered)), vec![]);
    }

    #[test]
    fn standalone_and_generated_charges_cover_their_whole_debit() {
        let mut charge = transfer("x", "2027-01-20", 6000);
        charge.account_id = "car".into();
        charge.transfer_account_id = None;
        charge.transfer_status = None;
        charge.splits[0].category_id = None;
        charge.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"statement","interest":5000,"unclassified":1000}));
        assert_eq!(codes(&with_tx(charge.clone())), vec![]);
        let mut generated = charge.clone();
        generated.extra.insert("loanCharge".into(), json!({"version":1,"loanAccountId":"car","dueDate":"2027-01-20","source":"generated","interest":6000}));
        assert!(codes(&with_tx(generated.clone())).contains(&IssueCode::ChargeId));
        generated.id = crate::loan_charges::charge_id("car", "2027-01-20", ChargeComponent::Interest);
        assert_eq!(codes(&with_tx(generated.clone())), vec![]);
        generated.extra.get_mut("loanCharge").unwrap()["interest"] = json!(5000);
        generated.extra.get_mut("loanCharge").unwrap()["fees"] = json!(1000);
        assert!(codes(&with_tx(generated)).contains(&IssueCode::ChargeId), "one component per generated debit");
        let mut credit = charge.clone();
        credit.amount = 6000;
        credit.splits[0].amount = 6000;
        assert!(codes(&with_tx(credit)).contains(&IssueCode::ChargeSum));
    }

    #[test]
    fn adjustments_history_periods_and_pause_reasons_are_checked() {
        let mut b = planned(plan());
        b.extra.get_mut("loans").unwrap()[0]["periodAdjustments"] = json!([
            {"version":1,"id":"adj-1","kind":"waiver","dueDate":"2027-01-20","component":"installment","amount":5000,"reason":"Lender waived"},
            {"version":1,"id":"adj-2","kind":"openingCredit","dueDate":"2027-01-20","component":"interest","amount":6000}
        ]);
        assert_eq!(codes(&b), vec![]);
        assert_eq!(loan_for(&b, "car").unwrap().record.unwrap().period_adjustments.len(), 2);
        let mut dup = b.clone();
        dup.extra.get_mut("loans").unwrap()[0]["periodAdjustments"][1]["id"] = json!("adj-1");
        assert!(codes(&dup).contains(&IssueCode::AdjustmentDuplicate));
        let mut zero = b.clone();
        zero.extra.get_mut("loans").unwrap()[0]["periodAdjustments"][1]["amount"] = json!(0);
        assert!(codes(&zero).contains(&IssueCode::AdjustmentShape));

        let mut h = b.clone();
        h.extra.insert("freshStartHistory".into(), json!({"loanPeriods": [
            {"version":1,"loanAccountId":"car","dueDate":"2027-01-20","paid":45000,"interest":6000,
             "occurrences":[{"scheduleId":"car-transfer","scheduledDate":"2027-01-18","covered":35000}]}
        ]}));
        assert_eq!(codes(&h), vec![]);
        h.extra.get_mut("freshStartHistory").unwrap()["loanPeriods"][0]["occurrences"][0]["covered"] = json!(45001);
        assert!(codes(&h).contains(&IssueCode::PeriodShape), "occurrence coverage is part of the credit");

        let mut s = b.clone();
        s.extra.insert("schedules".into(), json!([{"id":"x","nextDate":"2027-01-18","anchorDate":"2027-01-18","frequency":"monthly",
            "paused":true,"loanPauseReason":"payoff","transaction":transfer("t","2027-01-18",100)}]));
        assert_eq!(codes(&s), vec![]);
        s.extra.get_mut("schedules").unwrap()[0]["loanPauseReason"] = json!("bored");
        assert!(codes(&s).contains(&IssueCode::PauseReason));
    }
}
