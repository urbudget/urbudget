//! Typed loan writes (brief 05, Request 36; Requests 46 and 48 where a schedule is involved):
//! saving a plan, recording and matching payments, waivers, charge repairs, payoff, pausing a
//! linked schedule and posting a residual, with the planned charges a payment brings and what
//! closing an account does to a plan.
//!
//! Every write takes the budget and its JSON parameters, changes a copy and ends in
//! [`loan_records::validate_write`] against the budget it started from: a write can't leave a
//! record it made invalid, and damage that was already there and wasn't touched stays readable.
//! Undo, the revision check and approvals come from brief 01's edit path: a client sends a write
//! as an `edit_budget` step (`{"method": "loanWaive", "params": {…}}`) and previews it with
//! `edit_preview`, whose `sections.loans` is [`section`].
//!
//! A retry is safe: a write that finds its own result already saved (the same transaction ID with
//! the same content, the same adjustment ID with the same fact) changes nothing. The wire shapes
//! are in `docs/plans/2026-12-17-implementation/reports/05-wave2.md`.
use crate::calendar::{self, parse_date};
use crate::domain::*;
use crate::loan_charges::{self, ChargeIndex};
use crate::loan_reads::invalid;
use crate::loan_records::{
    self as records, keys, Adjustment, AdjustmentComponent, AdjustmentKind, Allocation, AllocationKind, Charge,
    ChargeComponent, ChargeSource, LoanRecord, LoanState, PauseReason, PayoffPlan,
};
use crate::loan_timeline::{self, Repair, Timeline};
use crate::schedules::{self, Schedule};
use crate::stored::{self, Kept, StoredLoan};
use crate::{loans, t};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The changing methods this module answers (`commands::apply`).
pub const METHODS: [&str; 14] = [
    "loanSavePlan",
    "loanRemoveTerms",
    "loanRecordPayment",
    "loanAllocate",
    "loanRematch",
    "loanWaive",
    "loanRestoreWaiver",
    "loanRepairCharge",
    "loanConfirmPayoff",
    "loanPause",
    "loanResume",
    "loanPostResidual",
    "loanReshapePayment",
    "loanKeepCoverage",
];

/// Runs one of [`METHODS`] on `b`.
pub fn apply(b: Budget, method: &str, p: &Value) -> Result<Budget, String> {
    match method {
        "loanSavePlan" => save_plan(b, p),
        "loanRemoveTerms" => remove_terms(b, p),
        "loanRecordPayment" => record_payment(b, p),
        "loanAllocate" => allocate(b, p),
        "loanRematch" => rematch(b, p),
        "loanWaive" => waive(b, p),
        "loanRestoreWaiver" => restore_waiver(b, p),
        "loanRepairCharge" => repair_charge(b, p),
        "loanConfirmPayoff" => confirm_payoff(b, p),
        "loanKeepCoverage" => keep_coverage(b, p),
        "loanPause" => pause_schedule(b, p),
        "loanResume" => resume_schedule(b, p),
        "loanPostResidual" => post_residual(b, p),
        "loanReshapePayment" => reshape(b, p),
        _ => Err(format!("Unknown engine method: {method}")),
    }
}

/// The payee of a generated charge: the same untranslated data text as the legacy rows.
pub const CHARGE_PAYEE: &str = "Loan interest & fees";

fn params<T: DeserializeOwned>(method: &str, p: &Value) -> Result<T, String> {
    serde_json::from_value(p.clone()).map_err(|e| format!("Invalid {method}: {e}"))
}

/// The end of every write: the ledger rules, then the loan record rules against the budget the
/// write started from.
fn finish(before: &Budget, after: Budget) -> Result<Budget, String> {
    validate(&after)?;
    records::validate_write(Some(before), &after)?;
    Ok(after)
}

fn valid_day(day: &str) -> Result<(), String> {
    if valid_date(day) { Ok(()) } else { Err(t!("Choose valid dates.")) }
}

// ---------- Loans ----------

/// A readable loan, and where its raw entry sits in `loans[]`.
struct Loan {
    index: usize,
    record: LoanRecord,
}

impl Loan {
    fn plan(&self) -> Result<&PayoffPlan, String> {
        self.record.payoff_plan.as_ref().ok_or_else(|| t!("Missing plan"))
    }
    fn id(&self) -> &str {
        &self.record.account_id
    }
}

/// An account's name, or its ID once it's gone.
pub(crate) fn name_of(b: &Budget, account: &str) -> String {
    b.accounts.iter().find(|a| a.id == account).map_or_else(|| account.to_owned(), |a| a.name.clone())
}

/// The loan on `account`, when it reads and automation may act on it.
fn loan(b: &Budget, account: &str) -> Result<Loan, String> {
    records::writable(b)?;
    let entry = records::loan_for(b, account).ok_or_else(|| t!("Missing loan account"))?;
    match (entry.state, entry.record) {
        (LoanState::Ready, Some(record)) => Ok(Loan { index: entry.index, record }),
        _ => Err(t!("The payoff plan for {name} is invalid.", name = name_of(b, account))),
    }
}

fn timeline(b: &Budget, loan: &str, as_of: &str) -> Result<Timeline, String> {
    loan_timeline::for_loan(b, loan, as_of).map_err(|_| invalid())
}

/// The latest day anything is saved for: the as-of day of a timeline that sees every payment.
fn horizon(b: &Budget, at_least: &str) -> String {
    b.transactions.iter().map(|t| t.date.as_str()).filter(|d| valid_date(d)).chain([at_least]).max().unwrap_or(at_least).to_owned()
}

fn schedules_of(b: &Budget) -> Result<Vec<Schedule>, String> {
    schedules::read(b)
}

fn save_schedules(b: &mut Budget, list: &[Schedule]) {
    stored::save_read(b, list);
}

/// A `legId` that a retry of the same payment gets again: `lg-` and a digest of the payment's ID
/// and the line's place in it.
pub fn derived_leg(payment: &str, line: usize) -> String {
    let digest = Sha256::digest(format!("urbudget:loan-leg:v1\0{payment}\0{line}").as_bytes());
    let hex: String = digest.iter().take(12).map(|b| format!("{b:02x}")).collect();
    format!("{}{hex}", keys::LEG_PREFIX)
}

pub(crate) fn allocation(loan: &str, kind: AllocationKind, amount: i64, due: Option<&str>, costs: Vec<String>) -> Allocation {
    Allocation {
        version: records::VERSION,
        loan_account_id: loan.to_owned(),
        kind,
        amount,
        due_date: due.map(str::to_owned),
        schedule_id: None,
        scheduled_date: None,
        scheduled_amount: None,
        cost_leg_ids: costs,
        extra: Map::new(),
    }
}

/// How a payment is matched to a loan's installments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Match {
    /// No saved allocation: oldest-first replay decides (plan 9.5).
    Derived,
    /// Principal only: closes no installment and brings no charge.
    Principal,
    /// One installment by its original due date; anything above what it still needs is principal.
    Due(String),
}

fn parse_match(plan: &PayoffPlan, raw: Option<&str>) -> Result<Match, String> {
    match raw {
        None | Some("derived") => Ok(Match::Derived),
        Some("principal") => Ok(Match::Principal),
        Some(due) if valid_date(due) && records::on_plan_calendar(plan, due) => Ok(Match::Due(due.to_owned())),
        Some(_) => Err(invalid()),
    }
}

/// What one installment still takes from a payment made on `date`: its open minimum, and its
/// planned extra while its due month hasn't ended.
fn still_needed(t: &Timeline, due: &str, date: &str) -> Option<i64> {
    let i = t.installments.iter().find(|i| i.due_date == due)?;
    let live = parse_date(due).ok().is_some_and(|d| calendar::month_end(d).to_string().as_str() >= date);
    Some(i.required_remaining() + if live { i.extra_remaining() } else { 0 })
}

/// The saved allocations for a match of `gross` (cash plus linked sibling costs), with `costs`
/// linked to the installment part. Excess principal is a separate entry.
fn allocations_for(b: &Budget, loan: &str, m: &Match, gross: i64, date: &str, costs: Vec<String>, cost_total: i64) -> Result<Vec<Allocation>, String> {
    match m {
        Match::Derived if costs.is_empty() => Ok(vec![]),
        Match::Derived => {
            // A linked cost needs a period: the first installment still open on the payment's day.
            let t = timeline(b, loan, date)?;
            let due = t.first_open().map(|i| i.due_date.clone()).ok_or_else(invalid)?;
            allocations_for(b, loan, &Match::Due(due), gross, date, costs, cost_total)
        }
        Match::Principal if costs.is_empty() => Ok(vec![allocation(loan, AllocationKind::PrincipalOnly, gross, None, vec![])]),
        Match::Principal => Err(invalid()),
        Match::Due(due) => {
            let t = timeline(b, loan, &horizon(b, date).max(due.clone()))?;
            let need = still_needed(&t, due, date).ok_or_else(invalid)?;
            let part = gross.min(need).max(cost_total);
            if part <= 0 {
                return Err(invalid());
            }
            let mut out = vec![allocation(loan, AllocationKind::Installment, part, Some(due), costs)];
            if gross > part {
                out.push(allocation(loan, AllocationKind::PrincipalOnly, gross - part, None, vec![]));
            }
            Ok(out)
        }
    }
}

/// A payment that covered more than its first installment keeps doing so once its costs are
/// split out: what `payment_transaction` left as extra principal goes back to `later` first.
fn keep_credits(line: &mut Split, later: &[Allocation]) {
    let mut list = records::split_allocations(line);
    let Some(at) = list.iter().position(|a| a.kind == AllocationKind::PrincipalOnly) else { return };
    let mut rest = list.remove(at);
    for credit in later {
        let amount = credit.amount.min(rest.amount);
        if amount > 0 {
            rest.amount -= amount;
            list.push(Allocation { amount, ..credit.clone() });
        }
    }
    if rest.amount > 0 {
        list.push(rest);
    }
    line.extra.insert(keys::LOAN_ALLOCATIONS.into(), json!(list));
}

// ---------- Planned charges ----------

/// Generates the missing charge components of every installment that one of `ids` (new saved
/// payments) credits for the first time, on the balance before that payment. A period credited
/// before is never charged again here: a charge deleted without evidence stays a repair
/// (`Repair::MissingCharge`) until someone resolves it.
pub fn generate_for_new(b: &mut Budget, ids: &HashSet<String>) -> Result<(), String> {
    let planned = |b: &Budget| b.extra.get(keys::LOANS).and_then(Value::as_array)
        .is_some_and(|l| l.iter().any(|x| x.get(keys::PAYOFF_PLAN).is_some()));
    if ids.is_empty() || !planned(b) {
        return Ok(());
    }
    let mut before = b.clone();
    before.transactions.retain(|t| !ids.contains(&t.id));
    generate(&before, b, ids)
}

/// [`generate_for_new`] with the budget before the change given: periods `before` credited
/// already are left alone.
pub fn generate(before: &Budget, b: &mut Budget, ids: &HashSet<String>) -> Result<(), String> {
    let planned: Vec<String> = records::read_loans(b).into_iter()
        .filter(|l| l.automatic() && l.plan().is_some())
        .filter_map(|l| l.account_id)
        .collect();
    let now = stamp_now();
    for loan in planned {
        let as_of = horizon(b, &horizon(before, "0000-01-01"));
        let Ok(after) = loan_timeline::for_loan(b, &loan, &as_of) else { continue };
        let credited: BTreeMap<String, i64> = loan_timeline::for_loan(before, &loan, &as_of)
            .map(|t| t.installments.iter().map(|i| (i.due_date.clone(), i.credited())).collect())
            .unwrap_or_default();
        let dues: Vec<String> = after.installments.iter()
            .filter(|i| i.first_credit.as_ref().is_some_and(|id| ids.contains(id)))
            .filter(|i| credited.get(&i.due_date).copied().unwrap_or(0) == 0)
            .map(|i| i.due_date.clone())
            .collect();
        for due in dues {
            let rows = missing_components(b, &after, &due, &now);
            b.transactions.extend(rows);
        }
    }
    Ok(())
}

/// The rows that would charge what is still missing of installment `due`: one per component,
/// each under its contract ID, dated with the payment that first credited the installment and
/// added just before it. Empty when anything already covers the period or a charge needs review.
pub(crate) fn missing_components(b: &Budget, t: &Timeline, due: &str, now: &str) -> Vec<Transaction> {
    let loan = t.loan_account_id.as_str();
    let Some(inst) = t.installments.iter().find(|i| i.due_date == due) else { return vec![] };
    let (Some(first), Some(base)) = (inst.first_credit.as_deref(), inst.charge_base) else { return vec![] };
    let Some(payment) = b.transactions.iter().find(|p| p.id == first) else { return vec![] };
    let charges = ChargeIndex::new(b);
    // An ambiguous charge is reviewed before anything is estimated; a legacy month covers it all.
    if !charges.unknown(loan).is_empty() || charges.legacy_month_charged(loan, &due[..7]) > 0 {
        return vec![];
    }
    let Some(record) = records::loan_for(b, loan).and_then(|e| e.record) else { return vec![] };
    let terms = record.terms();
    let plan = t.plan();
    let interest = loans::interest(base, loans::rate_at(&terms, due));
    let (fees, escrow, unclassified) = match plan.monthly_escrow {
        Some(e) => (terms.monthly_fees - e, e, 0),
        None => (0, 0, terms.monthly_fees),
    };
    let charged = |c: ChargeComponent| charges.component_charged(loan, due, c);
    let adjusted = |c: ChargeComponent| record.period_adjustments.iter().any(|a| a.due_date == due && component_of(a.component) == Some(c));
    let added = loans::just_before(payment.created_at().unwrap_or(now));
    let mut out = vec![];
    for (c, value) in [
        (ChargeComponent::Interest, interest),
        (ChargeComponent::Fees, fees),
        (ChargeComponent::Escrow, escrow),
        (ChargeComponent::Unclassified, unclassified),
    ] {
        let other_fees = match c {
            ChargeComponent::Fees | ChargeComponent::Escrow => charged(ChargeComponent::Unclassified) > 0,
            ChargeComponent::Unclassified => charged(ChargeComponent::Fees) > 0 || charged(ChargeComponent::Escrow) > 0,
            ChargeComponent::Interest => false,
        };
        let id = loan_charges::charge_id(loan, due, c);
        if value <= 0 || charged(c) > 0 || other_fees || adjusted(c) || b.transactions.iter().any(|t| t.id == id) {
            continue;
        }
        out.push(charge_row(loan, due, c, value, &payment.date, &added));
    }
    out
}

fn component_of(c: AdjustmentComponent) -> Option<ChargeComponent> {
    match c {
        AdjustmentComponent::Installment => None,
        AdjustmentComponent::Interest => Some(ChargeComponent::Interest),
        AdjustmentComponent::Fees => Some(ChargeComponent::Fees),
        AdjustmentComponent::Escrow => Some(ChargeComponent::Escrow),
        AdjustmentComponent::Unclassified => Some(ChargeComponent::Unclassified),
    }
}

fn adjustment_component(c: ChargeComponent) -> AdjustmentComponent {
    match c {
        ChargeComponent::Interest => AdjustmentComponent::Interest,
        ChargeComponent::Fees => AdjustmentComponent::Fees,
        ChargeComponent::Escrow => AdjustmentComponent::Escrow,
        ChargeComponent::Unclassified => AdjustmentComponent::Unclassified,
    }
}

/// One generated component: a debit on the loan with `loanInterest` and its `loanCharge`.
pub fn charge_row(loan: &str, due: &str, c: ChargeComponent, value: i64, date: &str, created: &str) -> Transaction {
    let mut charge = json!({"version": records::VERSION, "loanAccountId": loan, "dueDate": due, "source": "generated"});
    charge[c.as_str()] = json!(value);
    Transaction {
        id: loan_charges::charge_id(loan, due, c),
        date: date.to_owned(),
        account_id: loan.to_owned(),
        payee: CHARGE_PAYEE.into(),
        memo: format!("Loan {} for {due}", c.as_str()),
        amount: -value,
        status: Cleared::Uncleared,
        splits: vec![Split { category_id: None, amount: -value, extra: Default::default() }],
        transfer_account_id: None,
        transfer_status: None,
        extra: json!({"loanInterest": true, keys::LOAN_CHARGE: charge, "createdAt": created})
            .as_object().cloned().unwrap_or_default().into(),
    }
}

// ---------- loanSavePlan ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TermsEdit {
    pub category_id: String,
    pub annual_rate_basis_points: i64,
    pub monthly_payment: i64,
    pub monthly_fees: i64,
    #[serde(default)]
    pub rate_history: Vec<loans::Rate>,
}

/// A confirmed `LOAN` goal: every loan the category funds after the change, as the person saw it.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Funding {
    pub category_id: String,
    pub loan_account_ids: Vec<String>,
}

/// A monthly transfer from the plan's source to the loan, made and linked in the same change.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSchedule {
    pub id: String,
    /// Its first date, which anchors its day of the month.
    pub first_date: String,
    /// The template's amount; the plan's accepted monthly when absent.
    #[serde(default)]
    pub amount: Option<i64>,
}

fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Ok(Some(Value::deserialize(d)?))
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavePlan {
    pub account_id: String,
    /// New terms; required for a loan with none saved yet.
    #[serde(default)]
    pub terms: Option<TermsEdit>,
    /// The plan as the contract writes it; `null` removes it; absent keeps the saved one.
    #[serde(default, deserialize_with = "present")]
    pub plan: Option<Value>,
    #[serde(default)]
    pub funding: Vec<Funding>,
    #[serde(default)]
    pub schedule: Option<NewSchedule>,
}

/// `loanSavePlan`: terms, plan, `LOAN` goal membership and an optional linked schedule as one
/// change. Every category whose funded loans change needs its confirmed set in `funding`, the
/// same set the change leaves: otherwise the change is refused, so a goal never gains or loses a
/// loan nobody saw.
pub fn save_plan(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: SavePlan = params("loanSavePlan", p)?;
    records::writable(&b)?;
    let before = b.clone();
    let mut b = b;
    let entries: Vec<_> = records::read_loans(&b).into_iter().filter(|l| l.account_id.as_deref() == Some(req.account_id.as_str())).collect();
    if entries.len() > 1 {
        return Err(t!("Invalid loan terms"));
    }
    let index = match entries.first() {
        Some(e) => e.index,
        None => {
            if req.terms.is_none() {
                return Err(t!("Missing loan account"));
            }
            stored::push_loan(&mut b, &StoredLoan::new(&req.account_id)).ok_or_else(|| t!("Invalid loan terms"))?
        }
    };
    if req.terms.is_some() || req.plan.is_some() {
        let mut loan = match &req.terms {
            Some(terms) => {
                let check = loans::Terms {
                    account_id: req.account_id.clone(),
                    category_id: terms.category_id.clone(),
                    annual_rate_basis_points: terms.annual_rate_basis_points,
                    monthly_payment: terms.monthly_payment,
                    monthly_fees: terms.monthly_fees,
                    rate_history: terms.rate_history.clone(),
                };
                loans::check_terms(&check)?;
                // The saved terms replace whatever terms were there, damaged ones included.
                b.extra.get(keys::LOANS).and_then(|l| l.get(index)).and_then(|raw| StoredLoan::with_terms(raw, terms))
            }
            None => stored::loan(&b, index),
        }
        .ok_or_else(invalid)?;
        match &req.plan {
            None => {}
            Some(Value::Null) => loan.payoff_plan = Kept::Absent,
            Some(plan) => {
                // The plan is saved as the app sent it, with the schedule it links.
                let mut plan = plan.clone();
                if let Some(s) = &req.schedule {
                    plan["linkedScheduleId"] = json!(s.id);
                    plan["firstScheduleDate"] = json!(s.first_date);
                }
                if records::parse_versioned::<PayoffPlan>(&plan).valid().is_none() {
                    return Err(t!("The payoff plan for {name} is invalid.", name = name_of(&b, &req.account_id)));
                }
                loan.payoff_plan = Kept::Set(plan);
            }
        }
        stored::put_loan(&mut b, index, &loan).ok_or_else(invalid)?;
    }
    if let Some(s) = &req.schedule {
        add_linked_schedule(&mut b, index, s)?;
    }
    follow_source(&before, &mut b, index)?;
    apply_funding(&before, &mut b, &req.funding)?;
    // Keep the previous funding link on a move. A later replacement of
    // the member set can then release this loan without losing its home.
    if !req.funding.is_empty() {
        if let Some(old)=before.extra.get(keys::LOANS).and_then(|a|a.get(index)).and_then(|l|l["categoryId"].as_str()){
            let loan=&mut b.extra.get_mut(keys::LOANS).ok_or_else(invalid)?[index];
            if loan["categoryId"]!=old{loan["previousFundingCategory"]=Value::String(old.to_owned());}
        }
    }
    finish(&before, b)
}

fn raw_plan(b: &Budget, index: usize) -> Option<PayoffPlan> {
    b.extra.get(keys::LOANS)?.get(index)?.get(keys::PAYOFF_PLAN).and_then(|p| records::parse_versioned(p).valid())
}

/// A plan's payment source changed or was removed: its linked schedule, a whole transfer from the
/// old source, moves to the new source in the same change, or pauses for review when the plan
/// has none. The change's review (`section`) shows the schedule before and after.
fn follow_source(before: &Budget, b: &mut Budget, index: usize) -> Result<(), String> {
    let (Some(old), Some(new)) = (raw_plan(before, index), raw_plan(b, index)) else { return Ok(()) };
    let (Some(old_source), Some(linked)) = (old.source_account_id.as_deref(), new.linked_schedule_id.as_deref()) else { return Ok(()) };
    if new.source_account_id.as_deref() == Some(old_source) || old.linked_schedule_id.as_deref() != Some(linked) {
        return Ok(());
    }
    let mut list = schedules_of(b)?;
    let Some(s) = list.iter_mut().find(|s| s.id == linked) else { return Ok(()) };
    if s.transaction.account_id != old_source || s.transaction.transfer_account_id.is_none() {
        return Ok(());
    }
    match &new.source_account_id {
        Some(source) => s.transaction.account_id = source.clone(),
        None => pause(s, PauseReason::Review),
    }
    save_schedules(b, &list);
    Ok(())
}

/// The monthly transfer a plan links, from its source account, in the loan's category.
fn add_linked_schedule(b: &mut Budget, index: usize, s: &NewSchedule) -> Result<(), String> {
    valid_day(&s.first_date)?;
    let entry = stored::loan(b, index).ok_or_else(invalid)?;
    let plan: PayoffPlan = entry.payoff_plan.get().and_then(|p| records::parse_versioned(p).valid()).ok_or_else(|| t!("Missing plan"))?;
    let loan = entry.account_id;
    let category = Some(entry.category_id).filter(|c| !c.is_empty());
    let source = plan.source_account_id.clone().ok_or_else(|| t!("Choose a cash account and payment category."))?;
    let amount = s.amount.unwrap_or(plan.accepted_monthly);
    if amount <= 0 || amount > records::MAX_MONEY {
        return Err(t!("Invalid scheduled amount"));
    }
    let mut list = schedules_of(b)?;
    if s.id.is_empty() || s.id.len() > 64 || list.iter().any(|x| x.id == s.id) {
        return Err(t!("Invalid or duplicate schedule ID."));
    }
    let template = Transaction {
        extra: Default::default(),
        id: format!("{}:template", s.id),
        date: s.first_date.clone(),
        account_id: source,
        payee: String::new(),
        memo: String::new(),
        amount: -amount,
        status: Cleared::Uncleared,
        splits: vec![Split { extra: Default::default(), category_id: category, amount: -amount }],
        transfer_account_id: Some(loan),
        transfer_status: Some(Cleared::Uncleared),
    };
    list.push(Schedule {
        extra: Map::new(),
        id: s.id.clone(),
        next_date: Some(s.first_date.clone()),
        anchor_date: s.first_date.clone(),
        frequency: "monthly".into(),
        paused: false,
        transaction: template,
    });
    save_schedules(b, &list);
    Ok(())
}

/// The loans each category funds: every readable plan with `fundFromCategory`.
/// Read from the raw entries: a plan whose goal isn't saved yet still says where it funds from.
pub(crate) fn funded(b: &Budget) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for raw in b.extra.get(keys::LOANS).and_then(Value::as_array).into_iter().flatten() {
        let plan = raw.get(keys::PAYOFF_PLAN).and_then(|p| records::parse_versioned::<PayoffPlan>(p).valid());
        if let (Some(account), Some(category), Some(plan)) = (raw["accountId"].as_str(), raw["categoryId"].as_str(), plan) {
            if plan.fund_from_category {
                out.entry(category.to_owned()).or_default().insert(account.to_owned());
            }
        }
    }
    out
}

/// The loans a category's `LOAN` target lists; None for any other target.
pub(crate) fn goal_members(c: &Category) -> Option<BTreeSet<String>> {
    crate::funding::linked_loans(c).map(|ids| ids.into_iter().collect())
}

/// Brings every `LOAN` goal to the loans its category funds after the change, only where the
/// person confirmed that set.
fn apply_funding(before: &Budget, b: &mut Budget, confirmed: &[Funding]) -> Result<(), String> {
    let was = funded(before);
    let now = funded(b);
    let mut categories: BTreeSet<String> = was.keys().chain(now.keys()).cloned().collect();
    categories.extend(confirmed.iter().map(|f| f.category_id.clone()));
    for id in categories {
        let want = now.get(&id).cloned().unwrap_or_default();
        let Some(index) = b.categories.iter().position(|c| c.id == id) else {
            if want.is_empty() { continue }
            return Err(invalid());
        };
        let have = goal_members(&b.categories[index]);
        let name = b.categories[index].name.clone();
        let given: Option<BTreeSet<String>> = confirmed.iter().find(|f| f.category_id == id)
            .map(|f| f.loan_account_ids.iter().cloned().collect());
        let unchanged = have.as_ref().map_or(want.is_empty(), |h| *h == want);
        if unchanged && given.as_ref().is_none_or(|g| *g == want) {
            continue;
        }
        if given.as_ref() != Some(&want) {
            return Err(t!("The loans funded from {name} don't match the loans its target lists.", name));
        }
        let category = &mut b.categories[index];
        if want.is_empty() {
            category.extra.remove("goal");
        } else {
            let mut goal = category.extra.get("goal").filter(|g| g["goal_type"] == keys::GOAL_TYPE_LOAN)
                .and_then(Value::as_object).cloned().unwrap_or_default();
            goal.insert("goal_type".into(), json!(keys::GOAL_TYPE_LOAN));
            goal.insert(keys::LOAN_ACCOUNT_IDS.into(), json!(want.iter().collect::<Vec<_>>()));
            category.extra.insert("goal".into(), Value::Object(goal));
            // A loan goal is the whole target: the confirmed change replaces a monthly amount, and
            // that amount's changes from later months (target_changes.rs).
            category.target = 0;
            category.extra.remove(crate::target_changes::KEY);
        }
    }
    Ok(())
}

// ---------- loanRemoveTerms ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveTerms {
    pub account_id: String,
    /// The `LOAN` targets that listed the loan, each with the loans it funds after the change, as
    /// `loanSavePlan` takes them. Left out, they're the sets the change leaves.
    #[serde(default)]
    pub funding: Option<Vec<Funding>>,
}

/// `loanRemoveTerms`: takes a loan's saved details away, its payoff plan with them, as one change,
/// as clearing the details in an account's form does. A loan with none saved is no change, so a
/// retry is safe. Its payments, charges and schedules stay as they are.
///
/// A `LOAN` target can't list a loan that has no plan, and the person asked for the details to
/// go, so every target that funded the loan lets it go in the same change: one left with no loan
/// is removed, as when a plan stops funding from its category (`apply_funding`). The apps used to
/// remove the record alone, which the loan record check then refused for a funded loan; nothing
/// they could remove before is refused here. `funding`, when given, must be those same sets.
pub fn remove_terms(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: RemoveTerms = params("loanRemoveTerms", p)?;
    records::writable(&b)?;
    let before = b.clone();
    let mut b = b;
    let Some(list) = b.extra.get_mut(keys::LOANS).and_then(Value::as_array_mut) else { return Ok(before) };
    let count = list.len();
    list.retain(|l| l.get("accountId").and_then(Value::as_str) != Some(req.account_id.as_str()));
    if list.len() == count {
        return Ok(before);
    }
    let confirmed = req.funding.unwrap_or_else(|| {
        let now = funded(&b);
        before.categories.iter().filter(|c| goal_members(c).is_some_and(|m| m.contains(&req.account_id)))
            .map(|c| Funding { category_id: c.id.clone(), loan_account_ids: now.get(&c.id).into_iter().flatten().cloned().collect() })
            .collect()
    });
    apply_funding(&before, &mut b, &confirmed)?;
    finish(&before, b)
}

// ---------- loanRecordPayment ----------

/// A cost paid in the same transaction: an expense line beside the transfer, with its sibling
/// charge, linked to the installment it pays.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cost {
    pub component: ChargeComponent,
    pub amount: i64,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub leg_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecordPayment {
    /// The new transaction's ID, chosen by the client before its preview and kept on retry.
    pub id: String,
    pub loan_account_id: String,
    /// The paying account; the plan's source when absent.
    #[serde(default)]
    pub from_account_id: Option<String>,
    /// Everything that leaves the paying account, costs included.
    pub amount: i64,
    pub date: String,
    /// Today on the device: a later `date` becomes a one-time schedule.
    pub as_of_date: String,
    /// The transfer's category; the loan's own when absent.
    #[serde(default)]
    pub category_id: Option<String>,
    /// `"principal"`, an installment's due date, or absent for the replay's own match.
    #[serde(default, rename = "match")]
    pub matched: Option<String>,
    #[serde(default)]
    pub costs: Vec<Cost>,
    /// The transfer line's `legId` when `costs` make it a split.
    #[serde(default)]
    pub leg_id: Option<String>,
    /// **Part payment** of the plan's linked schedule: the occurrence this payment consumes
    /// (up to what it still holds). Its installment is the one the occurrence pays.
    #[serde(default)]
    pub occurrence: Option<OccurrenceRef>,
    #[serde(default)]
    pub payee: Option<String>,
    #[serde(default)]
    pub memo: Option<String>,
    /// For a loan without a plan whose saved category is gone (or was never chosen): this
    /// payment's category becomes the loan's in the same change. A plan's category never moves.
    #[serde(default)]
    pub relink: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OccurrenceRef {
    pub schedule_id: String,
    pub scheduled_date: String,
}

/// An ID the engine makes for scheduled and generated rows, which a client's new row can't take.
fn reserved_id(id: &str) -> bool {
    ["scheduled:", loan_charges::CHARGE_PREFIX, loan_charges::LEGACY_PREFIX].iter().any(|p| id.starts_with(p))
}

/// `loanRecordPayment`: a payment to a loan, as a whole transfer or (with `costs`) a transfer
/// line and its cost lines, with its match saved only when it isn't the replay's own, and the
/// charges for the installments it is the first to credit.
pub fn record_payment(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: RecordPayment = params("loanRecordPayment", p)?;
    validate_payment(&req)?;
    let mut b = b;
    if req.relink {
        relink(&mut b, &req);
    }
    let loan = loan(&b, &req.loan_account_id)?;
    let pending = schedules_of(&b)?;
    let saved = b.transactions.iter().find(|t| t.id == req.id || schedules::from_future_request(t, &req.id))
        .or_else(|| pending.iter().map(|s| &s.transaction).find(|t| t.id == req.id));
    // A loan without a plan keeps the calendar-month rule (`loans::record_through`).
    let Some(plan) = loan.record.payoff_plan.clone() else {
        if req.matched.is_some() || !req.costs.is_empty() || req.occurrence.is_some() {
            return Err(t!("Missing plan"));
        }
        let from = req.from_account_id.clone().ok_or_else(|| t!("Choose a cash account and payment category."))?;
        if let Some(saved) = saved {
            return if same_request(saved, &req, &from, &Match::Derived) { Ok(b) } else { Err(t!("Invalid or duplicate payment.")) };
        }
        let before = b.clone();
        let mut b = b;
        let mut terms = loan.record.terms();
        if let Some(c) = &req.category_id {
            terms.category_id = c.clone();
        }
        loans::record_through(&mut b, &terms, &from, req.amount, &req.date, &req.id, &req.as_of_date)?;
        return finish(&before, b);
    };
    let Some(payment) = planned_payment(&b, &loan, &req, &plan, saved)? else { return Ok(b) };
    let future = req.date > req.as_of_date;
    let before = b.clone();
    let mut b = b;
    b.transactions.push(payment);
    let ids = HashSet::from([req.id.clone()]);
    if future {
        schedules::schedule_future_one(&mut b, &req.as_of_date, &req.id)?;
    } else {
        loans::apply_new_payments_through(&mut b, &ids, &req.as_of_date)?;
    }
    finish(&before, b)
}

/// `relink`: a loan without a plan whose saved category is empty or gone takes the payment's,
/// before the loan is read, so a loan whose category was deleted reads again. Only an ordinary
/// category is taken, so the change can't leave the record needing repair.
fn relink(b: &mut Budget, req: &RecordPayment) {
    let Some(category) = req.category_id.as_deref()
        .filter(|id| b.categories.iter().any(|c| c.id == *id && c.payment_account().is_none())) else { return };
    let Some(entry) = records::loan_for(b, &req.loan_account_id) else { return };
    let saved = entry.raw.get("categoryId").and_then(Value::as_str).unwrap_or_default();
    if entry.raw.get(keys::PAYOFF_PLAN).is_some_and(|p| !p.is_null()) || b.categories.iter().any(|c| c.id == saved) {
        return;
    }
    if let Some(record) = b.extra.get_mut(keys::LOANS).and_then(|l| l.get_mut(entry.index)) {
        record["categoryId"] = json!(category);
    }
}

fn validate_payment(req: &RecordPayment) -> Result<(), String> {
    valid_day(&req.date)?;
    valid_day(&req.as_of_date)?;
    if !(1..=records::MAX_MONEY).contains(&req.amount) || !valid_id(&req.id) || reserved_id(&req.id) {
        return Err(t!("Invalid or duplicate payment."));
    }
    Ok(())
}

/// Preview the same allocations, installment eligibility and occurrence consumption as a new payment.
pub(crate) fn preview_transaction(b: &Budget, req: RecordPayment) -> Result<Transaction, String> {
    validate_payment(&req)?;
    let loan = loan(b, &req.loan_account_id)?;
    if b.transactions.iter().any(|t| t.id == req.id || schedules::from_future_request(t, &req.id))
        || schedules_of(b)?.iter().any(|s| s.transaction.id == req.id) {
        return Err(t!("Invalid or duplicate payment."));
    }
    planned_payment(b, &loan, &req, loan.plan()?, None)?.ok_or_else(invalid)
}

fn planned_payment(b: &Budget, loan: &Loan, req: &RecordPayment, plan: &PayoffPlan, saved: Option<&Transaction>) -> Result<Option<Transaction>, String> {
    let from = req.from_account_id.clone().or(plan.source_account_id.clone())
        .ok_or_else(|| t!("Choose a cash account and payment category."))?;
    let m = parse_match(plan, req.matched.as_deref())?;
    // A retry finds its payment saved (or scheduled, for a later day): the same request changes
    // nothing, a different one under the same ID is refused. Allocations are not recomputed: the
    // ledger may have moved on since the first attempt.
    if let Some(saved) = saved {
        return if same_request(saved, req, &from, &m)
            && saved.payee == req.payee.as_deref().unwrap_or_default()
            && saved.memo == req.memo.as_deref().unwrap_or_default() { Ok(None) } else { Err(t!("Invalid or duplicate payment.")) };
    }
    // A new payment uses only an open budget cash source and existing
    // categories. Match exact retries first, even if that account has closed.
    let valid_category = |id: Option<&str>| {
        let id = id.unwrap_or(&loan.record.category_id);
        b.categories.iter().any(|c| c.id == id)
    };
    if !b.accounts.iter().any(|a| a.id == from && crate::accounts::payment_source(a))
        || !valid_category(req.category_id.as_deref())
        || req.costs.iter().any(|cost| !valid_category(cost.category_id.as_deref())) {
        return Err(t!("Choose a cash account and payment category."));
    }
    let basis = b;
    let (m, occurrence) = match &req.occurrence {
        None => (m, None),
        Some(o) => {
            if plan.linked_schedule_id.as_deref() != Some(o.schedule_id.as_str()) {
                return Err(invalid());
            }
            let t = timeline(basis, loan.id(), &horizon(basis, &req.date).max(o.scheduled_date.clone()))?;
            let (due, open) = t.installments.iter()
                .find_map(|i| i.occurrence.as_ref().filter(|x| x.scheduled_date == o.scheduled_date).map(|x| (i.due_date.clone(), x.remaining)))
                .ok_or_else(invalid)?;
            if open <= 0 {
                return Err(invalid());
            }
            let m = match m {
                Match::Derived => Match::Due(due),
                Match::Due(d) if d == due => Match::Due(d),
                _ => return Err(invalid()),
            };
            (m, Some((o.clone(), open)))
        }
    };
    let future = req.date > req.as_of_date;
    if future && (m != Match::Derived || !req.costs.is_empty()) {
        // A matched or itemized payment is entered when it is paid.
        return Err(t!("Invalid payment date"));
    }
    let payment = payment_transaction(basis, loan, req, &from, &m, occurrence.as_ref())?;
    Ok(Some(payment))
}

/// Whether a saved payment is what `req` asks for: the same day, account, cash, loan, match,
/// occurrence and cost lines.
fn same_request(t: &Transaction, req: &RecordPayment, from: &str, m: &Match) -> bool {
    let loan = req.loan_account_id.as_str();
    let list: Vec<Allocation> = records::header_allocations(t).into_iter()
        .chain(t.splits.iter().flat_map(records::split_allocations))
        .filter(|a| a.loan_account_id == loan).collect();
    let pays = t.transfer_account_id.as_deref() == Some(loan) || t.splits.iter().any(|s| crate::ledger::transfer(s) == Some(loan));
    if t.splits.len() != req.costs.len() + 1 || req.category_id.as_ref().is_some_and(|c| t.splits[0].category_id.as_ref() != Some(c)) {
        return false;
    }
    let costs_match = req.costs.iter().zip(t.splits.iter().skip(1)).all(|(cost, line)| {
        cost.amount > 0 && line.amount == -cost.amount && cost.category_id.as_ref().is_none_or(|c| line.category_id.as_ref() == Some(c))
            && records::split_charge(line).is_some_and(|charge| charge.component(cost.component) == cost.amount)
    });
    let installment = |due: Option<&str>| list.iter().any(|a| a.kind == AllocationKind::Installment && due.is_none_or(|d| a.due_date.as_deref() == Some(d)));
    let matched = match m {
        Match::Derived if req.costs.is_empty() && req.occurrence.is_none() => list.is_empty(),
        Match::Derived => installment(None),
        Match::Principal => !list.is_empty() && list.iter().all(|a| a.kind == AllocationKind::PrincipalOnly),
        Match::Due(d) => installment(Some(d)),
    };
    let occurrence = req.occurrence.as_ref().is_none_or(|o| list.iter().any(|a|
        a.schedule_id.as_deref() == Some(o.schedule_id.as_str()) && a.scheduled_date.as_deref() == Some(o.scheduled_date.as_str())));
    t.date == req.date && t.account_id == from && t.amount == -req.amount && pays && matched && occurrence && costs_match
}

/// The transaction `loanRecordPayment` saves, before charges.
fn payment_transaction(b: &Budget, loan: &Loan, req: &RecordPayment, from: &str, m: &Match, occurrence: Option<&(OccurrenceRef, i64)>) -> Result<Transaction, String> {
    // The installment part consumes the occurrence, up to what it still holds.
    let consume = |list: &mut Vec<Allocation>| {
        if let (Some((o, open)), Some(a)) = (occurrence, list.iter_mut().find(|a| a.kind == AllocationKind::Installment)) {
            a.schedule_id = Some(o.schedule_id.clone());
            a.scheduled_date = Some(o.scheduled_date.clone());
            a.scheduled_amount = Some(a.amount.min(*open));
        }
    };
    let category = req.category_id.clone().or_else(|| Some(loan.record.category_id.clone())).filter(|c| !c.is_empty());
    let mut payment = Transaction {
        extra: json!({"createdAt": stamp_now()}).as_object().cloned().unwrap_or_default().into(),
        id: req.id.clone(),
        date: req.date.clone(),
        account_id: from.to_owned(),
        payee: req.payee.clone().unwrap_or_default(),
        memo: req.memo.clone().unwrap_or_default(),
        amount: -req.amount,
        status: Cleared::Uncleared,
        splits: vec![Split { extra: Default::default(), category_id: category.clone(), amount: -req.amount }],
        transfer_account_id: Some(loan.id().to_owned()),
        transfer_status: Some(Cleared::Uncleared),
    };
    if req.costs.is_empty() {
        let mut list = allocations_for(b, loan.id(), m, req.amount, &req.date, vec![], 0)?;
        consume(&mut list);
        if !list.is_empty() {
            payment.extra.insert(keys::LOAN_ALLOCATIONS.into(), json!(list));
        }
        return Ok(payment);
    }
    // Itemized: the transfer line, then each cost line with its sibling charge.
    let cost_total = req.costs.iter().try_fold(0i64, |s, c| (c.amount > 0).then(|| s.checked_add(c.amount)).flatten()).ok_or_else(invalid)?;
    let principal = req.amount.checked_sub(cost_total).filter(|p| *p > 0).ok_or_else(invalid)?;
    let leg = req.leg_id.clone().unwrap_or_else(|| derived_leg(&req.id, 0));
    let cost_legs: Vec<String> = req.costs.iter().enumerate()
        .map(|(i, c)| c.leg_id.clone().unwrap_or_else(|| derived_leg(&req.id, i + 1))).collect();
    let mut list = allocations_for(b, loan.id(), m, req.amount, &req.date, cost_legs.clone(), cost_total)?;
    consume(&mut list);
    let due = list.iter().find_map(|a| a.due_date.clone()).ok_or_else(invalid)?;
    payment.transfer_account_id = None;
    payment.transfer_status = None;
    let mut transfer = Split { extra: Default::default(), category_id: category, amount: -principal };
    transfer.extra.insert("transferAccountId".into(), json!(loan.id()));
    transfer.extra.insert("transferStatus".into(), json!("uncleared"));
    transfer.extra.insert(keys::LEG_ID.into(), json!(leg));
    transfer.extra.insert(keys::LOAN_ALLOCATIONS.into(), json!(list));
    payment.splits = vec![transfer];
    for (c, leg) in req.costs.iter().zip(cost_legs) {
        let mut charge = json!({"version": records::VERSION, "loanAccountId": loan.id(), "dueDate": due, "source": "sibling"});
        charge[c.component.as_str()] = json!(c.amount);
        let mut line = Split { extra: Default::default(), category_id: c.category_id.clone().or_else(|| Some(loan.record.category_id.clone())).filter(|c| !c.is_empty()), amount: -c.amount };
        line.extra.insert(keys::LEG_ID.into(), json!(leg));
        line.extra.insert(keys::LOAN_CHARGE.into(), charge);
        payment.splits.push(line);
    }
    Ok(payment)
}

// ---------- loanAllocate / loanRematch ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Allocate {
    pub transaction_id: String,
    pub loan_account_id: String,
    /// The transfer line, for a split payment.
    #[serde(default)]
    pub leg_id: Option<String>,
    /// The complete saved allocations for this loan on that owner; empty for the replay's own.
    pub allocations: Vec<Value>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rematch {
    pub transaction_id: String,
    pub loan_account_id: String,
    #[serde(default)]
    pub leg_id: Option<String>,
    /// `"derived"`, `"principal"` or an installment's due date: the answer to **Pay next
    /// installment** is the next due date, to **Keep as extra principal** `"principal"`.
    #[serde(rename = "match")]
    pub matched: String,
}

/// Where a payment's allocations for a loan sit: the header, or one transfer line.
fn owner(t: &Transaction, loan: &str, leg: Option<&str>) -> Result<Option<usize>, String> {
    if t.transfer_account_id.is_some() {
        let pays = t.transfer_account_id.as_deref() == Some(loan) || t.account_id == loan;
        return if pays && leg.is_none() { Ok(None) } else { Err(invalid()) };
    }
    let leg = leg.ok_or_else(invalid)?;
    let i = t.splits.iter().position(|s| records::leg_id(s) == Some(leg)).ok_or_else(invalid)?;
    let s = &t.splits[i];
    if crate::ledger::transfer(s) == Some(loan) || (t.account_id == loan && crate::ledger::transfer(s).is_some()) {
        Ok(Some(i))
    } else {
        Err(invalid())
    }
}

fn owner_allocations(t: &Transaction, at: Option<usize>) -> Vec<Value> {
    let extra = match at { None => &t.extra, Some(i) => &t.splits[i].extra };
    extra.get(keys::LOAN_ALLOCATIONS).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn set_allocations(t: &mut Transaction, at: Option<usize>, list: Vec<Value>) {
    let extra = match at { None => &mut t.extra, Some(i) => &mut t.splits[i].extra };
    if list.is_empty() {
        extra.remove(keys::LOAN_ALLOCATIONS);
    } else {
        extra.insert(keys::LOAN_ALLOCATIONS.into(), Value::Array(list));
    }
}

/// `loanAllocate`: replaces the allocations one payment owner keeps for one loan. Entries for
/// other loans stay; the result passes the ownership rules or nothing is saved. Charges follow
/// for installments it now credits for the first time.
pub fn allocate(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: Allocate = params("loanAllocate", p)?;
    loan(&b, &req.loan_account_id)?.plan()?;
    for a in &req.allocations {
        let ok = records::parse_versioned::<Allocation>(a).valid().is_some_and(|a| a.loan_account_id == req.loan_account_id);
        if !ok {
            return Err(invalid());
        }
    }
    reallocate(b, &req.transaction_id, &req.loan_account_id, req.leg_id.as_deref(), req.allocations)
}

fn reallocate(b: Budget, id: &str, loan: &str, leg: Option<&str>, list: Vec<Value>) -> Result<Budget, String> {
    let index = b.transactions.iter().position(|t| t.id == id).ok_or_else(invalid)?;
    let at = owner(&b.transactions[index], loan, leg)?;
    let mut kept: Vec<Value> = owner_allocations(&b.transactions[index], at).into_iter()
        .filter(|a| a["loanAccountId"] != loan).collect();
    let old: Vec<Value> = owner_allocations(&b.transactions[index], at).into_iter().filter(|a| a["loanAccountId"] == loan).collect();
    if old == list {
        return Ok(b);
    }
    kept.extend(list);
    let before = b.clone();
    let mut b = b;
    let t = &mut b.transactions[index];
    set_allocations(t, at, kept);
    // Sibling costs follow the installment their transfer line now pays.
    if let Some(i) = at {
        let dues: Vec<(String, String)> = records::split_allocations(&t.splits[i]).into_iter()
            .filter(|a| a.loan_account_id == loan)
            .flat_map(|a| { let due = a.due_date.clone(); a.cost_leg_ids.into_iter().filter_map(move |c| Some((c, due.clone()?))) })
            .collect();
        for (cost, due) in dues {
            if let Some(line) = t.splits.iter_mut().find(|s| records::leg_id(s) == Some(cost.as_str())) {
                if let Some(ch) = line.extra.get_mut(keys::LOAN_CHARGE) {
                    ch["dueDate"] = json!(due);
                }
            }
        }
    }
    generate(&before, &mut b, &HashSet::from([id.to_owned()]))?;
    finish(&before, b)
}

/// `loanRematch`: saves a payment's match as one choice: the replay's own, principal only, or
/// one installment (with any excess as principal). Linked costs keep their link.
pub fn rematch(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: Rematch = params("loanRematch", p)?;
    let l = loan(&b, &req.loan_account_id)?;
    let plan = l.plan()?.clone();
    let m = parse_match(&plan, Some(req.matched.as_str()))?;
    let t = b.transactions.iter().find(|t| t.id == req.transaction_id).ok_or_else(invalid)?;
    let at = owner(t, &req.loan_account_id, req.leg_id.as_deref())?;
    let (cash, costs) = match at {
        None => (t.amount.saturating_abs(), vec![]),
        Some(i) => (
            t.splits[i].amount.saturating_abs(),
            records::split_allocations(&t.splits[i]).into_iter().filter(|a| a.loan_account_id == req.loan_account_id)
                .flat_map(|a| a.cost_leg_ids).collect::<Vec<_>>(),
        ),
    };
    let cost_total: i64 = costs.iter()
        .filter_map(|c| t.splits.iter().find(|s| records::leg_id(s) == Some(c.as_str())))
        .map(|s| s.amount.saturating_abs()).sum();
    // The payment's own credit isn't part of what its installment still needs.
    let mut without = b.clone();
    without.transactions.retain(|x| x.id != req.transaction_id);
    let mut list = allocations_for(&without, &req.loan_account_id, &m, cash + cost_total, &t.date, costs, cost_total)?;
    // An occurrence the payment consumed stays consumed by its installment part.
    let occurrence = owner_allocations(t, at).iter().filter_map(|a| records::parse_versioned::<Allocation>(a).valid())
        .find(|a| a.loan_account_id == req.loan_account_id && a.occurrence().is_some());
    if let (Some(o), Some(first)) = (occurrence, list.first_mut()) {
        if first.kind == AllocationKind::Installment && first.due_date == o.due_date {
            first.schedule_id = o.schedule_id.clone();
            first.scheduled_date = o.scheduled_date.clone();
            first.scheduled_amount = o.scheduled_amount.map(|s| s.min(first.amount));
        }
    }
    let list: Vec<Value> = list.iter().map(|a| json!(a)).collect();
    reallocate(b, &req.transaction_id, &req.loan_account_id, req.leg_id.as_deref(), list)
}

// ---------- loanWaive / loanRestoreWaiver ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Waive {
    pub loan_account_id: String,
    /// `adj-` and an opaque ID the client made before its preview, reused on retry.
    pub id: String,
    #[serde(default = "waiver")]
    pub kind: AdjustmentKind,
    pub due_date: String,
    pub component: AdjustmentComponent,
    pub amount: i64,
    #[serde(default)]
    pub reason: Option<String>,
}

fn waiver() -> AdjustmentKind {
    AdjustmentKind::Waiver
}

/// `loanWaive`: an explicit waiver (or opening credit) for one component of one installment.
/// It never moves cash, creates a transaction or reduces principal.
pub fn waive(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: Waive = params("loanWaive", p)?;
    let l = loan(&b, &req.loan_account_id)?;
    let plan = l.plan()?;
    if !records::on_plan_calendar(plan, &req.due_date) || req.amount <= 0 || req.amount > records::MAX_MONEY
        || (req.component == AdjustmentComponent::Installment && req.amount > l.record.monthly_payment)
    {
        return Err(invalid());
    }
    let adjustment = Adjustment {
        version: records::VERSION,
        id: req.id.clone(),
        kind: req.kind,
        due_date: req.due_date.clone(),
        component: req.component,
        amount: req.amount,
        reason: req.reason.clone(),
        extra: Map::new(),
    };
    if let Some(existing) = l.record.period_adjustments.iter().find(|a| a.id == req.id) {
        return if *existing == adjustment { Ok(b) } else { Err(invalid()) };
    }
    let before = b.clone();
    let mut b = b;
    add_adjustment(&mut b, l.index, &adjustment)?;
    finish(&before, b)
}

fn add_adjustment(b: &mut Budget, index: usize, a: &Adjustment) -> Result<(), String> {
    let mut loan = stored::loan(b, index).ok_or_else(invalid)?;
    match loan.period_adjustments {
        Kept::Set(ref mut list) => list.push(json!(a)),
        Kept::Absent => loan.period_adjustments = Kept::Set(vec![json!(a)]),
        Kept::Null => return Err(invalid()),
    }
    stored::put_loan(b, index, &loan).ok_or_else(invalid)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestoreWaiver {
    pub loan_account_id: String,
    pub id: String,
}

/// `loanRestoreWaiver`: takes one adjustment away again; an adjustment already gone is a retry.
pub fn restore_waiver(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: RestoreWaiver = params("loanRestoreWaiver", p)?;
    let l = loan(&b, &req.loan_account_id)?;
    if !l.record.period_adjustments.iter().any(|a| a.id == req.id) {
        return Ok(b);
    }
    let before = b.clone();
    let mut b = b;
    let mut loan = stored::loan(&b, l.index).ok_or_else(invalid)?;
    if let Kept::Set(list) = &mut loan.period_adjustments {
        list.retain(|a| a.get("id").and_then(Value::as_str) != Some(req.id.as_str()));
    }
    if loan.period_adjustments.get().is_some_and(Vec::is_empty) {
        loan.period_adjustments = Kept::Absent;
    }
    stored::put_loan(&mut b, l.index, &loan).ok_or_else(invalid)?;
    finish(&before, b)
}

// ---------- loanRepairCharge ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "action")]
pub enum RepairAction {
    /// **Add estimate**: the missing components of a paid installment, as generation would.
    AddEstimate,
    /// **Use statement**: an existing debit on the loan becomes the installment's statement
    /// charge, and the generated estimates it replaces (listed, as previewed) are removed.
    UseStatement {
        transaction_id: String,
        #[serde(default)]
        interest: i64,
        #[serde(default)]
        fees: i64,
        #[serde(default)]
        escrow: i64,
        #[serde(default)]
        unclassified: i64,
        #[serde(default)]
        replaces: Vec<String>,
    },
    /// A generated estimate corrected under its own key.
    Correct { transaction_id: String, amount: i64 },
    /// A generated estimate removed: with `waive`, its component is waived in the same change;
    /// without, only when nothing credits its installment any more.
    Delete {
        transaction_id: String,
        #[serde(default)]
        waive: bool,
        /// The waiver's `adj-` ID, made before the preview.
        #[serde(default)]
        waiver_id: Option<String>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairCharge {
    pub loan_account_id: String,
    pub due_date: String,
    #[serde(flatten)]
    pub action: RepairAction,
}

fn generated(t: &Transaction, loan: &str, due: &str) -> Option<(ChargeComponent, i64)> {
    let ch = records::header_charge(t).filter(|c| c.source == ChargeSource::Generated && c.loan_account_id == loan && c.due_date == due)?;
    ChargeComponent::ALL.into_iter().find(|c| ch.component(*c) > 0).map(|c| (c, ch.component(c)))
}

/// `loanRepairCharge`: resolves a charge repair for one installment (plan 9.6).
pub fn repair_charge(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: RepairCharge = params("loanRepairCharge", p)?;
    let l = loan(&b, &req.loan_account_id)?;
    if !records::on_plan_calendar(l.plan()?, &req.due_date) {
        return Err(invalid());
    }
    let loan = req.loan_account_id.as_str();
    let due = req.due_date.as_str();
    let before = b.clone();
    let mut b = b;
    match req.action {
        RepairAction::AddEstimate => {
            let t = timeline(&b, loan, &horizon(&b, due))?;
            let rows = missing_components(&b, &t, due, &stamp_now());
            b.transactions.extend(rows);
        }
        RepairAction::UseStatement { transaction_id, interest, fees, escrow, unclassified, replaces } => {
            let index = b.transactions.iter().position(|t| t.id == transaction_id).ok_or_else(invalid)?;
            let row = &b.transactions[index];
            // A generated estimate of any period is never the lender's statement (A3-7): its
            // contract ID stays its own period's, so a statement can only replace it.
            if row.account_id != loan || row.transfer_account_id.is_some() || row.amount >= 0
                || row.splits.iter().any(|s| crate::ledger::transfer(s).is_some())
                || records::header_charge(row).is_some_and(|c| c.source == ChargeSource::Generated)
            {
                return Err(invalid());
            }
            let charge = Charge {
                version: records::VERSION,
                loan_account_id: loan.to_owned(),
                due_date: due.to_owned(),
                source: ChargeSource::Statement,
                interest,
                fees,
                escrow,
                unclassified,
                extra: Map::new(),
            };
            b.transactions[index].extra.insert(keys::LOAN_CHARGE.into(), json!(charge));
            b.transactions[index].extra.insert("loanInterest".into(), json!(true));
            // Only the estimates the person saw replaced go, and only generated ones of this period.
            // One already gone was removed by this same request before: a retry (A3-6).
            for id in &replaces {
                let ok = b.transactions.iter().find(|t| &t.id == id).is_none_or(|t| generated(t, loan, due).is_some());
                if !ok {
                    return Err(invalid());
                }
            }
            b.transactions.retain(|t| !replaces.contains(&t.id));
        }
        RepairAction::Correct { transaction_id, amount } => {
            let index = b.transactions.iter().position(|t| t.id == transaction_id).ok_or_else(invalid)?;
            let (c, _) = generated(&b.transactions[index], loan, due).ok_or_else(invalid)?;
            if amount <= 0 || amount > records::MAX_MONEY {
                return Err(invalid());
            }
            let row = &mut b.transactions[index];
            row.amount = -amount;
            row.splits = vec![Split { category_id: None, amount: -amount, extra: Default::default() }];
            if let Some(ch) = row.extra.get_mut(keys::LOAN_CHARGE) {
                ch[c.as_str()] = json!(amount);
            }
        }
        RepairAction::Delete { transaction_id, waive, waiver_id } => {
            let Some(index) = b.transactions.iter().position(|t| t.id == transaction_id) else {
                // Already removed (A3-6): a retry changes nothing when it was this period's
                // estimate and, with a waiver, that waiver is the one saved for its part.
                let component = ChargeComponent::ALL.into_iter().find(|c| crate::loan_charges::charge_id(loan, due, *c) == transaction_id)
                    .ok_or_else(invalid)?;
                let saved = !waive || waiver_id.as_deref().is_some_and(|id| l.record.period_adjustments.iter()
                    .any(|a| a.id == id && a.due_date == due && component_of(a.component) == Some(component)));
                return if saved { Ok(before) } else { Err(invalid()) };
            };
            let (c, value) = generated(&b.transactions[index], loan, due).ok_or_else(invalid)?;
            let t = timeline(&b, loan, &horizon(&b, due))?;
            let credited = t.installments.iter().find(|i| i.due_date == due).is_some_and(|i| i.credited() > 0);
            if waive && covered_without(&b, &l.record, index, due, c) {
                // Nothing to waive: another saved charge or a waiver already covers the component.
                return Err(invalid());
            }
            if waive {
                let id = waiver_id.filter(|id| id.starts_with(keys::ADJUSTMENT_PREFIX)).ok_or_else(invalid)?;
                add_adjustment(&mut b, l.index, &Adjustment {
                    version: records::VERSION,
                    id,
                    kind: AdjustmentKind::Waiver,
                    due_date: due.to_owned(),
                    component: adjustment_component(c),
                    amount: value,
                    reason: None,
                    extra: Map::new(),
                })?;
            } else if credited && !covered_without(&b, &l.record, index, due, c) {
                // A still-required estimate needs a replacement or a waiver (loan-records.md): a
                // replacement is another saved charge of the same component (a statement the
                // person confirmed, as in a charge overlap), or a waiver already saved.
                return Err(t!("Choose a replacement or waive this charge before removing it."));
            }
            b.transactions.remove(index);
        }
    }
    finish(&before, b)
}

/// Whether one component of an installment stays covered without the row at `index`: another
/// saved charge of that component, or a waiver or opening credit for it.
pub(crate) fn covered_without(b: &Budget, record: &LoanRecord, index: usize, due: &str, c: ChargeComponent) -> bool {
    let mut without = b.clone();
    without.transactions.remove(index);
    ChargeIndex::new(&without).component_charged(&record.account_id, due, c) > 0
        || record.period_adjustments.iter().any(|a| a.due_date == due && component_of(a.component) == Some(c))
}

// ---------- loanKeepCoverage ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeepCoverage {
    pub loan_account_id: String,
    pub schedule_id: String,
    pub scheduled_date: String,
    /// The payment the person says covers the occurrence.
    pub transaction_id: String,
    pub as_of_date: String,
}

/// The saved allocations that credit exactly what `applied` credits, without any schedule
/// occurrence: each installment's part, then principal. Cost lines stay with the first
/// installment part; a payment whose costs would have no installment is refused.
pub(crate) fn plain_allocations(loan: &str, applied: &loan_timeline::Applied, costs: Vec<String>) -> Result<Vec<Allocation>, String> {
    let mut out: Vec<Allocation> = applied.installments.iter().filter(|(_, (r, e))| r + e > 0)
        .map(|(due, (r, e))| allocation(loan, AllocationKind::Installment, r + e, Some(due), vec![])).collect();
    match out.first_mut() {
        Some(first) => first.cost_leg_ids = costs,
        None if !costs.is_empty() => return Err(invalid()),
        None => {}
    }
    if applied.principal > 0 {
        out.push(allocation(loan, AllocationKind::PrincipalOnly, applied.principal, None, vec![]));
    }
    Ok(out)
}

/// `loanKeepCoverage`: answers a `competingCoverage` repair (a full posting raced a partial): the
/// chosen payment keeps the occurrence, and every other payment that also consumed it keeps
/// exactly the installments and principal it credits now, saved explicitly without the
/// occurrence (plan 9.6: "strip match and occurrence metadata from duplicates"). Both real
/// payments stay; nothing is deleted.
pub fn keep_coverage(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: KeepCoverage = params("loanKeepCoverage", p)?;
    valid_day(&req.as_of_date)?;
    let l = loan(&b, &req.loan_account_id)?;
    l.plan()?;
    let t = timeline(&b, l.id(), &req.as_of_date)?;
    let competing = t.repairs.iter().find_map(|r| match r {
        Repair::CompetingCoverage { schedule_id, scheduled_date, transaction_ids }
            if *schedule_id == req.schedule_id && *scheduled_date == req.scheduled_date => Some(transaction_ids.clone()),
        _ => None,
    });
    let Some(ids) = competing else {
        // Already answered (a retry) when the chosen payment still consumes it; otherwise refused.
        return if t.installments.iter().filter_map(|i| i.occurrence.as_ref())
            .any(|o| o.schedule_id == req.schedule_id && o.scheduled_date == req.scheduled_date && o.covered > 0) { Ok(b) } else { Err(invalid()) };
    };
    if !ids.contains(&req.transaction_id) {
        return Err(invalid());
    }
    let mut b = b;
    for other in ids.iter().filter(|id| **id != req.transaction_id) {
        for applied in t.applied.iter().filter(|a| &a.transaction_id == other) {
            let index = b.transactions.iter().position(|x| &x.id == other).ok_or_else(invalid)?;
            let at = owner(&b.transactions[index], l.id(), applied.leg_id.as_deref())?;
            let costs: Vec<String> = owner_allocations(&b.transactions[index], at).iter()
                .filter_map(|a| records::parse_versioned::<Allocation>(a).valid())
                .filter(|a| a.loan_account_id == l.id()).flat_map(|a| a.cost_leg_ids).collect();
            let list = plain_allocations(l.id(), applied, costs)?.iter().map(|a| json!(a)).collect();
            b = reallocate(b, other, l.id(), applied.leg_id.as_deref(), list)?;
        }
    }
    Ok(b)
}

// ---------- loanConfirmPayoff ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfirmPayoff {
    pub loan_account_id: String,
    pub as_of_date: String,
}

/// `loanConfirmPayoff`: **Confirm paid off** for a loan whose saved balance is nothing: its
/// linked schedule pauses for payoff (kept, with its next date) and the plan stays as history.
pub fn confirm_payoff(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: ConfirmPayoff = params("loanConfirmPayoff", p)?;
    valid_day(&req.as_of_date)?;
    let l = loan(&b, &req.loan_account_id)?;
    let plan = l.plan()?.clone();
    let t = timeline(&b, l.id(), &req.as_of_date)?;
    if t.owed() > 0 {
        return Err(t!("This loan still has a balance on that day."));
    }
    let Some(linked) = plan.linked_schedule_id else { return Ok(b) };
    let before = b.clone();
    let mut b = b;
    let mut list = schedules_of(&b)?;
    if let Some(s) = list.iter_mut().find(|s| s.id == linked) {
        pause(s, PauseReason::Payoff);
    }
    save_schedules(&mut b, &list);
    finish(&before, b)
}

fn pause(s: &mut Schedule, reason: PauseReason) {
    s.paused = true;
    s.extra.insert(keys::LOAN_PAUSE_REASON.into(), json!(reason));
}

// ---------- loanPause / loanResume ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pause {
    pub schedule_id: String,
    pub reason: PauseReason,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Resume {
    pub schedule_id: String,
    pub as_of_date: String,
    /// Where it starts again, when occurrences were missed while it was paused.
    #[serde(default)]
    pub next_date: Option<String>,
}

/// The loans a schedule pays into.
fn schedule_loans(b: &Budget, s: &Schedule) -> Vec<String> {
    let t = &s.transaction;
    records::read_loans(b).into_iter().filter_map(|l| l.account_id).filter(|loan| {
        t.transfer_account_id.as_deref() == Some(loan.as_str())
            || (t.account_id == *loan && t.transfer_account_id.is_some())
            || t.splits.iter().any(|x| crate::ledger::transfer(x) == Some(loan.as_str()))
    }).collect()
}

/// `loanPause`: pauses a schedule that pays a loan, saying why (`manual` or `review`).
pub fn pause_schedule(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: Pause = params("loanPause", p)?;
    records::writable(&b)?;
    let mut list = schedules_of(&b)?;
    let s = list.iter_mut().find(|s| s.id == req.schedule_id).ok_or_else(|| t!("Missing schedule ID"))?;
    if schedule_loans(&b, s).is_empty() {
        return Err(invalid());
    }
    if s.paused && records::pause_reason(s) == Some(req.reason) {
        return Ok(b);
    }
    pause(s, req.reason);
    let before = b.clone();
    let mut b = b;
    save_schedules(&mut b, &list);
    finish(&before, b)
}

/// `loanResume`: starts a paused loan schedule again. One that missed occurrences while paused
/// needs the date it starts from: nothing is posted for the gap.
pub fn resume_schedule(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: Resume = params("loanResume", p)?;
    valid_day(&req.as_of_date)?;
    records::writable(&b)?;
    let mut list = schedules_of(&b)?;
    let s = list.iter_mut().find(|s| s.id == req.schedule_id).ok_or_else(|| t!("Missing schedule ID"))?;
    if !s.paused {
        return Ok(b);
    }
    match (&req.next_date, s.next_date.as_deref()) {
        (Some(next), _) => {
            valid_day(next)?;
            let anchor = parse_date(&s.anchor_date)?;
            let day = chrono::Datelike::day(&anchor);
            let on_calendar = s.frequency != "monthly" || parse_date(next).is_ok_and(|d| calendar::clamp_day(d, day) == d);
            if next.as_str() < req.as_of_date.as_str() || !on_calendar {
                return Err(t!("Invalid schedule date"));
            }
            s.next_date = Some(next.clone());
        }
        (None, Some(next)) if next < req.as_of_date.as_str() => {
            return Err(t!("Choose when this schedule starts again."));
        }
        (None, _) => {}
    }
    s.paused = false;
    s.extra.remove(keys::LOAN_PAUSE_REASON);
    let before = b.clone();
    let mut b = b;
    save_schedules(&mut b, &list);
    finish(&before, b)
}

// ---------- Residuals ----------

/// How much of a linked occurrence to post.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Portion {
    /// What the occurrence still holds: its amount less distinct confirmed coverage.
    Residual,
    /// Only the installment's open minimum; the occurrence is resolved with it.
    Required,
}

/// What to enter for one occurrence of a schedule.
#[derive(Debug)]
pub enum Linked {
    /// An ordinary schedule, or an occurrence nothing has covered: the whole template.
    Full,
    /// The residual, under the occurrence's own ID.
    Post(Transaction),
    /// Covered already: nothing to enter, the schedule moves on.
    Covered,
    /// The loan is paid off: nothing to enter, the schedule pauses.
    PaidOff,
    /// Automatic entry waits (plan 9.5): a question about this installment is open, so the
    /// schedule stays at this occurrence until the person answers it.
    Hold,
    /// The loan's history can't be read, so what the occurrence still holds isn't known. Automatic
    /// entry waits, as for `Hold`; the person's own Enter is refused with this reason rather than
    /// doing nothing.
    Unreadable(String),
}

/// The plan-linked loan a schedule pays, when automation may act on it.
fn linked_loan(b: &Budget, schedule: &str) -> Option<LoanRecord> {
    records::read_loans(b).into_iter()
        .filter(|l| l.automatic())
        .find(|l| l.plan().is_some_and(|p| p.linked_schedule_id.as_deref() == Some(schedule)))
        .and_then(|l| l.record)
}

/// The schedules `schedules::apply` has to ask [`linked_occurrence`] about: those a readable
/// plan links.
pub fn linked_schedules(b: &Budget) -> HashSet<String> {
    let any = b.extra.get(keys::LOANS).and_then(Value::as_array)
        .is_some_and(|l| l.iter().any(|x| x.pointer("/payoffPlan/linkedScheduleId").is_some()));
    if !any {
        return HashSet::new();
    }
    records::read_loans(b).into_iter().filter(|l| l.automatic())
        .filter_map(|l| l.plan().and_then(|p| p.linked_schedule_id.clone())).collect()
}

/// What to enter for occurrence `due` of a plan-linked schedule, dated `date`: coverage is read
/// again first, so a partial payment, an import or another device's entry is never paid twice.
/// The residual is bounded by what is owed, and uses the occurrence's canonical ID with its
/// `scheduledAmount`. A template with more than its one transfer line is entered whole.
///
/// `automatic` is the day of an automatic catch-up (`schedules::apply` with nothing selected);
/// the person's own Enter passes none. Automatic entry also (review area 3):
/// - holds the occurrence while a `NextInstallment` or `OpenOccurrence` question names its
///   installment (A3-1, plan 9.5: "Pending review must not suppress a real payment or enable a
///   second automatic posting");
/// - enters no more than the installment still holds, so a payment the person counted toward
///   it is not paid again (A3-1, answered);
/// - enters a late occurrence's scheduled extra on the day it's entered, once the installment's
///   month is over, so the timeline asks about it as it does for `loanPostResidual` (A3-2,
///   plan 9.7: a late scheduled extra is reviewed).
pub fn linked_occurrence(b: &Budget, s: &Schedule, due: &str, date: &str, portion: Portion, automatic: Option<&str>) -> Linked {
    let Some(record) = linked_loan(b, &s.id) else { return Linked::Full };
    let loan = record.account_id.as_str();
    // A late extra can already be queued for today. Looking back to the next nominal
    // due date would forget that payment and its charge when computing the payoff cap.
    let as_of = automatic.unwrap_or(date).max(due);
    let t = match loan_timeline::for_loan(b, loan, as_of) {
        Ok(t) => t,
        Err(_) => return Linked::Unreadable(t!("This loan payment can't be entered until the loan can be read. Open the loan to see what it needs.")),
    };
    let Some(inst) = t.installments.iter().find(|i| i.occurrence.as_ref().is_some_and(|o| o.scheduled_date == due)) else {
        return Linked::Full;
    };
    let Some(occ) = inst.occurrence.as_ref() else { return Linked::Full };
    let owed = inst.payoff_limit(t.owed(), t.terms());
    if owed <= 0 {
        return Linked::PaidOff;
    }
    let mut open = occ.uncovered();
    let mut date = date;
    if let Some(today) = automatic {
        let asked = t.reviews.iter().any(|r| match r {
            loan_timeline::Review::NextInstallment { due_date, .. } => *due_date == inst.due_date,
            loan_timeline::Review::OpenOccurrence { schedule_id, scheduled_date, .. } => *schedule_id == s.id && scheduled_date == due,
            _ => false,
        });
        if asked {
            return Linked::Hold;
        }
        let over = parse_date(&inst.due_date).is_ok_and(|d| calendar::month_end(d).to_string().as_str() < today);
        // The plan's own minimum and extra still open; what is owed (with the charge this posting
        // brings) bounds the amount below, as for every entry.
        let monthly = t.terms().monthly_payment;
        let required = (monthly - inst.waived - inst.credited_required).max(0);
        let extra = ((t.plan().accepted_monthly - monthly).max(0) - inst.credited_extra).max(0);
        if over && required > 0 && open > required {
            date = today;
        } else {
            open = open.min(required + if over { 0 } else { extra });
        }
        // Preserve payment order when today's installment follows a backlogged extra.
        // Replaying them in reverse would calculate interest on the wrong principal.
        if t.applied.iter().any(|p| p.date.as_str() > date &&
            p.installments.keys().any(|d| d < &inst.due_date)) {
            date = today;
        }
    }
    let amount = match portion {
        Portion::Residual => open,
        Portion::Required => inst.required_remaining().min(open),
    }.min(owed);
    if amount <= 0 {
        return Linked::Covered;
    }
    let template = &s.transaction;
    let whole = template.transfer_account_id.is_some() && template.splits.len() <= 1;
    let amount = occ.posting_amount(amount, whole);
    if amount == occ.amount && automatic.is_none_or(|_| date == due) {
        return Linked::Full;
    }
    if amount == occ.amount {
        // The whole occurrence, entered late on the day it's entered (A3-2).
        return Linked::Post(schedules::occurrence(s, due, date));
    }
    let mut entry = schedules::occurrence(s, due, date);
    let sign = if entry.amount < 0 { -1 } else { 1 };
    entry.amount = sign * amount;
    for split in &mut entry.splits {
        split.amount = sign * amount;
    }
    let mut a = allocation(loan, AllocationKind::Installment, amount, Some(&inst.due_date), vec![]);
    a.schedule_id = Some(s.id.clone());
    a.scheduled_date = Some(due.to_owned());
    a.scheduled_amount = Some(amount);
    entry.extra.insert(keys::LOAN_ALLOCATIONS.into(), json!([a]));
    Linked::Post(entry)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PostResidual {
    pub schedule_id: String,
    /// The occurrence: the schedule's next date, as the person saw it.
    pub scheduled_date: String,
    /// The day it is entered: today or earlier.
    pub date: String,
    pub as_of_date: String,
    #[serde(default = "residual")]
    pub portion: Portion,
}

fn residual() -> Portion {
    Portion::Residual
}

/// `loanPostResidual`: enters what a linked occurrence still holds (or only its open minimum)
/// under its canonical ID, and moves the schedule on. Covered already, it only moves on.
pub fn post_residual(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: PostResidual = params("loanPostResidual", p)?;
    valid_day(&req.date)?;
    valid_day(&req.as_of_date)?;
    if req.date > req.as_of_date {
        return Err(t!("Invalid payment date"));
    }
    records::writable(&b)?;
    let mut list = schedules_of(&b)?;
    let index = list.iter().position(|s| s.id == req.schedule_id).ok_or_else(|| t!("Missing schedule ID"))?;
    if list[index].next_date.as_deref() != Some(req.scheduled_date.as_str()) {
        return Err(t!("Invalid scheduled date."));
    }
    let id = format!("scheduled:{}:{}", req.schedule_id, req.scheduled_date);
    if b.transactions.iter().any(|t| t.id == id) {
        return Err(t!("Invalid or duplicate payment."));
    }
    let entry = match linked_occurrence(&b, &list[index], &req.scheduled_date, &req.date, req.portion, None) {
        Linked::PaidOff => return Err(t!("This account has no loan balance to repay on the payment date.")),
        // Only automatic entry holds.
        Linked::Hold => return Err(invalid()),
        Linked::Unreadable(e) => return Err(e),
        Linked::Covered => None,
        Linked::Post(t) => Some(t),
        Linked::Full if req.portion == Portion::Required => return Err(invalid()),
        Linked::Full => Some(schedules::occurrence(&list[index], &req.scheduled_date, &req.date)),
    };
    let before = b.clone();
    let mut b = b;
    let s = &mut list[index];
    s.next_date = schedules::next(&req.scheduled_date, &s.anchor_date, &s.frequency)?;
    list.retain(|s| s.next_date.is_some());
    save_schedules(&mut b, &list);
    if let Some(mut entry) = entry {
        entry.set_created_at(&stamp_now());
        let ids = HashSet::from([entry.id.clone()]);
        b.transactions.push(entry);
        loans::apply_new_payments_through(&mut b, &ids, &req.as_of_date)?;
    }
    finish(&before, b)
}

// ---------- loanReshapePayment ----------

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "shape")]
pub enum Shape {
    /// A whole transfer becomes a principal line and cost lines: the allocation moves to the
    /// transfer line with its period and gross credit, linked to the costs.
    Split {
        costs: Vec<Cost>,
        #[serde(default)]
        leg_id: Option<String>,
        /// Generated estimates of the same period the costs replace, as previewed.
        #[serde(default)]
        replaces: Vec<String>,
    },
    /// A split payment becomes one transfer. Its costs stay grouped by due date,
    /// with the first statement charge under `chargeId` and later ones suffixed by date.
    Collapse { charge_id: String },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reshape {
    pub transaction_id: String,
    pub loan_account_id: String,
    #[serde(flatten)]
    pub shape: Shape,
}

/// `loanReshapePayment`: the one previewed action that converts a gross transfer into a
/// principal line and an expense, or back (loan-records.md, shape changes). Gross credit and the
/// period stay; cash leaving the account stays; nothing is discarded without being kept elsewhere.
pub fn reshape(b: Budget, p: &Value) -> Result<Budget, String> {
    let req: Reshape = params("loanReshapePayment", p)?;
    let l = loan(&b, &req.loan_account_id)?;
    let plan = l.plan()?.clone();
    let index = b.transactions.iter().position(|t| t.id == req.transaction_id).ok_or_else(invalid)?;
    let before = b.clone();
    let mut b = b;
    let loan_id = req.loan_account_id.clone();
    match req.shape {
        Shape::Split { costs, leg_id, replaces } => {
            let t = b.transactions[index].clone();
            if t.transfer_account_id.as_deref() != Some(loan_id.as_str()) || t.amount >= 0 || costs.is_empty() || t.splits.len() != 1 {
                return Err(invalid());
            }
            let gross = -t.amount;
            // The period: the saved match, or the replay's for this payment.
            let mut credits: Vec<Allocation> = records::header_allocations(&t).into_iter()
                .filter(|a| a.kind == AllocationKind::Installment && a.loan_account_id == loan_id && a.due_date.is_some()).collect();
            let saved = credits.first().cloned();
            if credits.is_empty() {
                let tl = timeline(&b, &loan_id, &horizon(&b, &t.date))?;
                let applied = tl.applied.iter().find(|a| a.transaction_id == t.id).ok_or_else(invalid)?;
                credits = applied.installments.iter()
                    .map(|(due, (required, extra))| allocation(&loan_id, AllocationKind::Installment, required + extra, Some(due), vec![])).collect();
            }
            if credits.is_empty() {
                return Err(invalid());
            }
            let due = credits.remove(0).due_date.ok_or_else(invalid)?;
            let req = RecordPayment {
                id: t.id.clone(),
                loan_account_id: loan_id.clone(),
                from_account_id: Some(t.account_id.clone()),
                amount: gross,
                date: t.date.clone(),
                as_of_date: t.date.clone(),
                category_id: t.splits.first().and_then(|s| s.category_id.clone()),
                matched: Some(due.clone()),
                costs,
                leg_id,
                occurrence: None,
                payee: Some(t.payee.clone()),
                memo: Some(t.memo.clone()),
                relink: false,
            };
            let mut without = b.clone();
            without.transactions.remove(index);
            // A consumed occurrence stays consumed by the same amount.
            let occurrence = saved.as_ref().and_then(|a| Some((
                OccurrenceRef { schedule_id: a.schedule_id.clone()?, scheduled_date: a.scheduled_date.clone()? },
                a.scheduled_amount?,
            )));
            let mut reshaped = payment_transaction(&without, &l, &req, &t.account_id, &parse_match(&plan, Some(&due))?, occurrence.as_ref())?;
            keep_credits(&mut reshaped.splits[0], &credits);
            // The same transaction: its ID, status, bank evidence and other keys stay.
            let mut extra = t.extra.clone();
            extra.remove(keys::LOAN_ALLOCATIONS);
            reshaped.extra = extra;
            reshaped.status = t.status;
            // The surviving line keeps its own object (its provider ID, bank evidence, subcategory).
            let mut line = t.splits[0].clone();
            line.amount = reshaped.splits[0].amount;
            for k in ["transferAccountId", keys::LEG_ID, keys::LOAN_ALLOCATIONS] {
                if let Some(v) = reshaped.splits[0].extra.get(k) {
                    line.extra.insert(k.to_owned(), v.clone());
                }
            }
            line.extra.insert("transferStatus".into(), json!(t.transfer_status.unwrap_or(Cleared::Uncleared)));
            reshaped.splits[0] = line;
            for id in &replaces {
                let ok = b.transactions.iter().find(|x| &x.id == id).is_some_and(|x| generated(x, &loan_id, &due).is_some());
                if !ok {
                    return Err(invalid());
                }
            }
            b.transactions[index] = reshaped;
            b.transactions.retain(|x| !replaces.contains(&x.id));
        }
        Shape::Collapse { charge_id } => {
            let t = b.transactions[index].clone();
            let at = t.splits.iter().position(|s| crate::ledger::transfer(s) == Some(loan_id.as_str())).ok_or_else(invalid)?;
            // A payment: money leaves for the loan, and the new row's ID isn't one the engine makes.
            if t.transfer_account_id.is_some() || t.splits.iter().filter(|s| crate::ledger::transfer(s).is_some()).count() != 1
                || t.splits[at].amount >= 0 || reserved_id(&charge_id)
                || !valid_id(&charge_id) || b.transactions.iter().any(|x| x.id == charge_id)
            {
                return Err(invalid());
            }
            let allocations: Vec<Allocation> = records::split_allocations(&t.splits[at]);
            let cost_ids: BTreeSet<String> = allocations.iter().flat_map(|a| a.cost_leg_ids.iter().cloned()).collect();
            let costs: Vec<&Split> = t.splits.iter().filter(|s| records::leg_id(s).is_some_and(|id| cost_ids.contains(id))).collect();
            // Whatever else the transaction holds stays a split: only a transfer and its costs collapse.
            if t.splits.len() != 1 + costs.len() {
                return Err(invalid());
            }
            let mut by_due = BTreeMap::new();
            for s in &costs {
                let ch = records::split_charge(s).ok_or_else(invalid)?;
                // Each cost line is what its charge says it is, so the rows keep the same money.
                if s.amount >= 0 || ch.total() != Some(-s.amount) {
                    return Err(invalid());
                }
                let charge = by_due.entry(ch.due_date.clone()).or_insert_with(|| Charge {
                    version: records::VERSION,
                    loan_account_id: loan_id.clone(),
                    due_date: ch.due_date.clone(),
                    source: ChargeSource::Statement,
                    interest: 0,
                    fees: 0,
                    escrow: 0,
                    unclassified: 0,
                    extra: Map::new(),
                });
                charge.interest += ch.interest;
                charge.fees += ch.fees;
                charge.escrow += ch.escrow;
                charge.unclassified += ch.unclassified;
            }
            let cost_total: i64 = costs.iter().map(|s| s.amount.saturating_abs()).sum();
            let gross = t.splits[at].amount.saturating_abs() + cost_total;
            let mut whole = t.clone();
            let line = &t.splits[at];
            whole.transfer_account_id = Some(loan_id.clone());
            whole.transfer_status = Some(crate::ledger::status(line));
            // The line that survives keeps its object, without the split-only keys.
            let mut header = line.clone();
            header.amount = -gross;
            for k in ["transferAccountId", "transferStatus", keys::LEG_ID, keys::LOAN_ALLOCATIONS, keys::LOAN_CHARGE] {
                if header.extra.contains_key(k) {
                    header.extra.remove(k);
                }
            }
            whole.splits = vec![header];
            whole.amount = -gross;
            let moved: Vec<Value> = allocations.into_iter().map(|mut a| { a.cost_leg_ids.clear(); json!(a) }).collect();
            if !moved.is_empty() {
                whole.extra.insert(keys::LOAN_ALLOCATIONS.into(), Value::Array(moved));
            }
            b.transactions[index] = whole;
            for (index, (due, charge)) in by_due.into_iter().enumerate() {
                let amount = charge.total().ok_or_else(invalid)?;
                // A user-supplied ID may already use all 100 bytes.
                let id = if index == 0 { charge_id.clone() } else {
                    format!("statement:{:x}:{due}", Sha256::digest(charge_id.as_bytes()))
                };
                if !valid_id(&id) || b.transactions.iter().any(|t| t.id == id) { return Err(invalid()); }
                let mut row = charge_row(&loan_id, &due, ChargeComponent::Interest, amount, &t.date, &loans::just_before(t.created_at().unwrap_or(&stamp_now())));
                row.id = id;
                row.extra.insert(keys::LOAN_CHARGE.into(), json!(charge));
                row.memo = t.memo.clone();
                b.transactions.push(row);
            }
        }
    }
    finish(&before, b)
}

// ---------- Accounts ----------

/// An account's part in a loan plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// The loan's own account.
    Loan,
    /// The plan's payment source.
    Source,
}

/// What an account edit does to its linked schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ScheduleEffect {
    /// Nothing changes.
    None,
    /// Closing pauses it with reason `closed`.
    Pause,
    /// Reopening keeps it paused for review: it never resumes on its own.
    Review,
}

/// One loan plan an account edit touches (`accountUpdatePreview`'s `Impact.loans`).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoanEffect {
    pub loan_account_id: String,
    pub role: Role,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    pub schedule: ScheduleEffect,
    /// The plan's payment source is closed after the edit: choose another before paying from it.
    pub needs_source: bool,
}

/// What closing or reopening `account` (closed before and after as given) does to the plans it
/// is the loan or the source of, in `b`. An ordinary schedule is left alone, as before.
pub fn account_effects(b: &Budget, account: &str, archived_before: bool, archived_after: bool) -> Vec<LoanEffect> {
    if archived_before == archived_after || !b.extra.get(keys::LOANS).and_then(Value::as_array).is_some_and(|l| !l.is_empty()) {
        return vec![];
    }
    let schedules = schedules::read(b).unwrap_or_default();
    let mut out = vec![];
    for e in records::read_loans(b) {
        let (Some(loan), Some(plan)) = (e.account_id.clone(), e.plan().cloned()) else { continue };
        let role = if loan == account {
            Role::Loan
        } else if plan.source_account_id.as_deref() == Some(account) {
            Role::Source
        } else {
            continue;
        };
        let linked = plan.linked_schedule_id.as_ref().and_then(|id| schedules.iter().find(|s| &s.id == id));
        let touches = linked.is_some_and(|s| {
            let t = &s.transaction;
            t.account_id == account || t.transfer_account_id.as_deref() == Some(account)
                || t.splits.iter().any(|x| crate::ledger::transfer(x) == Some(account))
        });
        let schedule = match (linked, archived_before, archived_after) {
            (Some(s), false, true) if touches && !(s.paused && records::pause_reason(s).is_some_and(|r| r != PauseReason::Closed)) => ScheduleEffect::Pause,
            (Some(s), true, false) if touches && records::pause_reason(s) == Some(PauseReason::Closed) => ScheduleEffect::Review,
            _ => ScheduleEffect::None,
        };
        out.push(LoanEffect {
            loan_account_id: loan,
            role,
            schedule_id: linked.map(|s| s.id.clone()),
            schedule,
            needs_source: role == Role::Source && archived_after,
        });
    }
    out
}

/// Applies [`account_effects`] to a budget an account edit produced: a closing pauses each
/// linked schedule it touches (`closed`), a reopening turns those pauses into `review`. A manual
/// pause stays as it is.
pub fn apply_account_effects(after: &mut Budget, account: &str, archived_before: bool) -> Result<(), String> {
    let archived = after.accounts.iter().find(|a| a.id == account).is_some_and(|a| a.archived);
    let effects = account_effects(after, account, archived_before, archived);
    if effects.iter().all(|e| e.schedule == ScheduleEffect::None) {
        return Ok(());
    }
    let mut list = schedules::read(after)?;
    for e in effects {
        let Some(s) = e.schedule_id.as_ref().and_then(|id| list.iter_mut().find(|s| &s.id == id)) else { continue };
        match e.schedule {
            ScheduleEffect::Pause => pause(s, PauseReason::Closed),
            ScheduleEffect::Review => pause(s, PauseReason::Review),
            ScheduleEffect::None => {}
        }
    }
    save_schedules(after, &list);
    Ok(())
}

// ---------- Review section ----------

/// What a change does to loan records, for `edit_preview`'s `sections.loans`: plans, linked
/// schedules, payment and charge evidence, adjustments and what each loan owes (saved rows), as
/// before and after. None when the change touches no loan record. Part of the preview key.
pub fn section(before: &Budget, after: &Budget) -> Option<Value> {
    let loans = |b: &Budget| -> BTreeMap<String, Value> {
        b.extra.get(keys::LOANS).and_then(Value::as_array).into_iter().flatten()
            .filter_map(|l| Some((l.get("accountId")?.as_str()?.to_owned(), l.clone()))).collect()
    };
    let (was, now) = (loans(before), loans(after));
    if was.is_empty() && now.is_empty() {
        return None;
    }
    let mut plans = vec![];
    let mut adjustments = vec![];
    for id in was.keys().chain(now.keys()).collect::<BTreeSet<_>>() {
        let field = |m: &BTreeMap<String, Value>, k: &str| m.get(id).and_then(|l| l.get(k)).cloned().unwrap_or(Value::Null);
        let (p0, p1) = (field(&was, keys::PAYOFF_PLAN), field(&now, keys::PAYOFF_PLAN));
        if p0 != p1 {
            plans.push(json!({"loanAccountId": id, "before": p0, "after": p1}));
        }
        let (a0, a1) = (field(&was, keys::PERIOD_ADJUSTMENTS), field(&now, keys::PERIOD_ADJUSTMENTS));
        if a0 != a1 {
            let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
            let (l0, l1) = (list(&a0), list(&a1));
            adjustments.push(json!({"loanAccountId": id,
                "added": l1.iter().filter(|a| !l0.contains(a)).collect::<Vec<_>>(),
                "removed": l0.iter().filter(|a| !l1.contains(a)).collect::<Vec<_>>()}));
        }
    }
    let loan_ids: HashSet<String> = was.keys().chain(now.keys()).cloned().collect();
    let evidence = |t: &Transaction| -> Value {
        let mut parts = vec![];
        for k in [keys::LOAN_ALLOCATIONS, keys::LOAN_CHARGE] {
            if let Some(v) = t.extra.get(k) {
                parts.push(json!({"owner": "header", k: v}));
            }
        }
        for s in &t.splits {
            for k in [keys::LOAN_ALLOCATIONS, keys::LOAN_CHARGE] {
                if let Some(v) = s.extra.get(k) {
                    parts.push(json!({"owner": records::leg_id(s), k: v}));
                }
            }
        }
        json!({"date": t.date, "amount": t.amount, "evidence": parts})
    };
    let touches = |t: &Transaction| {
        loan_ids.contains(&t.account_id) || t.transfer_account_id.as_ref().is_some_and(|x| loan_ids.contains(x))
            || t.splits.iter().any(|s| crate::ledger::transfer(s).is_some_and(|x| loan_ids.contains(x)))
            || t.extra.contains_key(keys::LOAN_ALLOCATIONS) || t.extra.contains_key(keys::LOAN_CHARGE)
            || t.splits.iter().any(|s| s.extra.contains_key(keys::LOAN_ALLOCATIONS) || s.extra.contains_key(keys::LOAN_CHARGE))
    };
    let index = |b: &Budget| -> BTreeMap<String, Value> {
        b.transactions.iter().filter(|t| touches(t)).map(|t| (t.id.clone(), evidence(t))).collect()
    };
    let (t0, t1) = (index(before), index(after));
    let mut transactions = vec![];
    for id in t0.keys().chain(t1.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (t0.get(id), t1.get(id));
        if x != y {
            transactions.push(json!({"transactionId": id, "before": x, "after": y}));
        }
    }
    let linked: HashSet<String> = [before, after].iter().flat_map(|b| records::read_loans(b))
        .filter_map(|l| l.plan().and_then(|p| p.linked_schedule_id.clone())).collect();
    let sched = |b: &Budget| -> BTreeMap<String, Value> {
        schedules::read(b).unwrap_or_default().into_iter().filter(|s| linked.contains(&s.id) || !schedule_loans(b, s).is_empty())
            .map(|s| (s.id.clone(), json!({"paused": s.paused, "loanPauseReason": records::pause_reason(&s),
                "nextDate": s.next_date, "accountId": s.transaction.account_id, "amount": s.transaction.amount})))
            .collect()
    };
    let (s0, s1) = (sched(before), sched(after));
    let mut schedules_changed = vec![];
    for id in s0.keys().chain(s1.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (s0.get(id), s1.get(id));
        if x != y {
            schedules_changed.push(json!({"scheduleId": id, "before": x, "after": y}));
        }
    }
    let goals = |b: &Budget| -> BTreeMap<String, Value> {
        b.categories.iter().filter_map(|c| Some((c.id.clone(), json!(goal_members(c)?)))).collect()
    };
    let (g0, g1) = (goals(before), goals(after));
    let mut funding = vec![];
    for id in g0.keys().chain(g1.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (g0.get(id), g1.get(id));
        if x != y {
            funding.push(json!({"categoryId": id, "before": x, "after": y}));
        }
    }
    if plans.is_empty() && adjustments.is_empty() && transactions.is_empty() && schedules_changed.is_empty() && funding.is_empty() {
        return None;
    }
    let owed = |b: &Budget, id: &str| loans::owed(b, id, |_| true);
    let mut balances = vec![];
    for id in was.keys().chain(now.keys()).collect::<BTreeSet<_>>() {
        let (x, y) = (owed(before, id), owed(after, id));
        if x != y {
            balances.push(json!({"loanAccountId": id, "before": x, "after": y}));
        }
    }
    Some(json!({
        "version": 1,
        "plans": plans,
        "funding": funding,
        "schedules": schedules_changed,
        "transactions": transactions,
        "adjustments": adjustments,
        "owed": balances,
    }))
}

#[cfg(test)]
mod tests;
