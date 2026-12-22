//! A planned loan's installments (plan section 9.5): which payments covered which original due
//! date, what is still due, the period charges, and the projection from the first open
//! installment. Read-only: nothing here posts, advances or repairs anything.
//!
//! - Installments start at the plan's confirmed `firstDueDate` and follow `dueDay`, each month
//!   clamped on its own (January 31 → February 28 → March 31).
//! - Confirmed cash-to-loan payments through the as-of day replay in posting order, ties broken
//!   by transaction ID and then leg ID. An explicit allocation, or a linked schedule occurrence
//!   (paired by zero-based index from `firstScheduleDate` ↔ `firstDueDate`), confines a payment
//!   to its installment. Otherwise money goes to minimums oldest first through the end of its
//!   posting month, then that month's planned extra, then principal.
//! - A planned extra is only live through the end of its due month. A payment that would pay
//!   the next installment, inside seven days before a due date in a later month, with nothing
//!   older open, goes to principal and is flagged for review: it never prepays automatically.
//! - A period's interest and fees are estimated at its first credit, from the balance before
//!   that transfer, unless a charge for it is already saved (`loan_charges::ChargeIndex`).
use crate::calendar::{self, parse_date};
use crate::domain::{AccountKind, Budget, Transaction};
use crate::loan_charges::ChargeIndex;
use crate::loan_records::ChargeComponent;
use crate::loan_records::{
    self, Adjustment, AdjustmentComponent, AdjustmentKind, Allocation, AllocationKind, LoanRecord, PayoffPlan, Period,
};
use crate::loans::{self, First, Terms};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The most installments a timeline lays out (the projection's own limit).
const MAX_INSTALLMENTS: usize = 1200;
/// Days before a due date in a later month inside which an unmarked payment is asked about.
pub const REVIEW_DAYS: i64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Open,
    Partial,
    Covered,
    Skipped,
    Review,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum Review {
    /// An unmarked payment within seven days of the next due date: apply it to that installment
    /// or keep it as extra principal.
    NextInstallment { transaction_id: String, due_date: String },
    /// A scheduled extra entered after its month ended went to principal.
    LateScheduledExtra { transaction_id: String, due_date: String },
    /// A payment without a schedule covered an installment whose linked occurrence is still open.
    OpenOccurrence { due_date: String, schedule_id: String, scheduled_date: String },
    /// A charge whose period is unknown.
    UnknownCharge { transaction_id: String },
}

/// The repair list (plan 9.6): problems with saved charge and coverage evidence, recomputed from
/// what is saved every time the timeline is read. Each is resolved by a typed write
/// (`loanRepairCharge`, `loanAllocate`, `loanWaive`); nothing here changes anything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum Repair {
    /// A paid installment has no saved charge: its estimate is shown but never generated again
    /// automatically. **Use statement**, **Add estimate** or **Waived**.
    MissingCharge { due_date: String, estimate: i64 },
    /// More than one saved charge for one component of an installment (a generated estimate and
    /// a statement, or two writers' rows). Both stay until a confirmed correction.
    ChargeOverlap { due_date: String, component: ChargeComponent, transaction_ids: Vec<String> },
    /// A generated charge for an installment nothing credits any more (its payment was reversed
    /// or moved). It can be removed without a waiver.
    UnneededCharge { due_date: String, transaction_id: String },
    /// A schedule occurrence covered beyond its amount by different saved transactions: a full
    /// posting raced a partial. Both real payments stay; review them together.
    CompetingCoverage { schedule_id: String, scheduled_date: String, transaction_ids: Vec<String> },
}

/// A linked schedule occurrence paired with an installment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    pub schedule_id: String,
    pub scheduled_date: String,
    /// The template's amount.
    pub amount: i64,
    /// Distinct confirmed coverage: allocations naming it, its canonical posting and Fresh Start history.
    pub covered: i64,
    pub remaining: i64,
    /// Whether the canonical `scheduled:{id}:{date}` row exists.
    pub posted: bool,
    /// Passed over: before the schedule's next date and never posted.
    pub skipped: bool,
}

impl Occurrence {
    pub(crate) fn uncovered(&self) -> i64 {
        (self.amount - self.covered).max(0)
    }

    /// Only a single transfer can be reduced. An itemized template must
    /// remain intact, with no posting once the occurrence is covered.
    pub(crate) fn posting_amount(&self, open: i64, whole: bool) -> i64 {
        if open <= 0 { 0 } else if whole { open } else { self.amount }
    }
}

/// Sent with `requiredRemaining` too (its `Serialize` below); `first_credit` and `charge_base` stay here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installment {
    pub index: usize,
    pub due_date: String,
    /// The minimum, less any waiver.
    pub required: i64,
    pub waived: i64,
    /// The plan's extra above the minimum.
    pub planned_extra: i64,
    pub credited_required: i64,
    pub credited_extra: i64,
    /// Saved charges for the period (generated, statement, sibling, legacy month, history, opening credits).
    pub charge_posted: i64,
    /// The estimate for a period paid in part or whole that has no saved charge.
    pub charge_estimated: i64,
    pub occurrence: Option<Occurrence>,
    pub status: Status,
    /// Its original due date is before the as-of day and the minimum is still open.
    pub overdue: bool,
    /// The saved transaction whose payment first credited this installment. Only that payment
    /// generates the period's missing charges (`loan_writes::generate`): a charge deleted
    /// later without evidence is never generated again by another payment.
    pub first_credit: Option<String>,
    /// What was owed before that first payment, before any charge it brings: the base of the
    /// period's interest.
    pub charge_base: Option<i64>,
}

impl Serialize for Installment {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        /// The installment as sent: its fields (a new one goes here too), and what of the minimum
        /// is still due.
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire<'a> {
            index: usize,
            due_date: &'a str,
            required: i64,
            waived: i64,
            planned_extra: i64,
            credited_required: i64,
            credited_extra: i64,
            charge_posted: i64,
            charge_estimated: i64,
            #[serde(skip_serializing_if = "Option::is_none")]
            occurrence: Option<&'a Occurrence>,
            status: Status,
            overdue: bool,
            /// What of the minimum is still due: `max(0, required − creditedRequired)`.
            required_remaining: i64,
        }
        Wire {
            index: self.index,
            due_date: &self.due_date,
            required: self.required,
            waived: self.waived,
            planned_extra: self.planned_extra,
            credited_required: self.credited_required,
            credited_extra: self.credited_extra,
            charge_posted: self.charge_posted,
            charge_estimated: self.charge_estimated,
            occurrence: self.occurrence.as_ref(),
            status: self.status,
            overdue: self.overdue,
            required_remaining: self.required_remaining(),
        }
        .serialize(serializer)
    }
}

impl Installment {
    /// A first payment also incurs this period's interest and fees.
    pub(crate) fn payoff_limit(&self, owed: i64, terms: &loans::Terms) -> i64 {
        if owed > 0 && self.credited() == 0 && self.charge_posted == 0 && self.charge_estimated == 0 {
            owed.saturating_add(loans::interest(owed, loans::rate_at(terms, &self.due_date)) + terms.monthly_fees)
        } else { owed.max(0) }
    }

    pub fn required_remaining(&self) -> i64 {
        (self.required - self.credited_required).max(0)
    }
    pub fn extra_remaining(&self) -> i64 {
        (self.planned_extra - self.credited_extra).max(0)
    }
    pub fn credited(&self) -> i64 {
        self.credited_required + self.credited_extra
    }
}

/// How one replayed payment was applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub transaction_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg_id: Option<String>,
    pub date: String,
    pub amount: i64,
    /// Due date → (required, extra) credited.
    pub installments: BTreeMap<String, (i64, i64)>,
    pub principal: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub loan_account_id: String,
    pub as_of_date: String,
    /// What is owed from saved rows through the as-of day.
    pub balance: i64,
    /// Estimates for credited periods without a saved charge.
    pub estimated_charges: i64,
    pub installments: Vec<Installment>,
    pub applied: Vec<Applied>,
    pub reviews: Vec<Review>,
    /// Saved evidence that needs a repair (see [`Repair`]).
    pub repairs: Vec<Repair>,
    /// The layout hit its limit before the as-of day.
    pub incomplete: bool,
    #[serde(skip)]
    plan: PayoffPlan,
    #[serde(skip)]
    terms: Terms,
}

/// Why no timeline or estimate can be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unavailable {
    NoLoan,
    NoPlan,
    NeedsRepair,
    NewerVersion,
    InvalidDate,
    NotAmortizing,
    Infeasible,
    PaidOff,
    Incomplete,
}

/// The timeline of a saved loan's saved plan.
pub fn for_loan(b: &Budget, loan: &str, as_of: &str) -> Result<Timeline, Unavailable> {
    let entry = loan_records::loan_for(b, loan).ok_or(Unavailable::NoLoan)?;
    match entry.state {
        loan_records::LoanState::Unsupported => return Err(Unavailable::NewerVersion),
        loan_records::LoanState::Repair => return Err(Unavailable::NeedsRepair),
        loan_records::LoanState::Ready => {}
    }
    let record = entry.record.ok_or(Unavailable::NeedsRepair)?;
    let plan = record.payoff_plan.clone().ok_or(Unavailable::NoPlan)?;
    build(b, &record, &plan, as_of)
}

struct Pay {
    key: (String, String, String),
    transaction_id: String,
    leg_id: Option<String>,
    date: String,
    /// Credited to installments: the gross allocation total when explicit, else the transfer.
    amount: i64,
    allocations: Vec<Allocation>,
    occurrence: Option<(String, String)>,
    eligible: bool,
}

/// Payments into `loan`: a whole transfer, or each split transfer leg.
fn payments(b: &Budget, loan: &str) -> Vec<Pay> {
    let kinds: HashMap<&str, (AccountKind, bool)> = b.accounts.iter().map(|a| (a.id.as_str(), (a.kind, a.on_budget()))).collect();
    let cash = |id: &str| kinds.get(id).is_some_and(|(k, on)| *k == AccountKind::Cash && *on);
    let occurrence = |t: &Transaction| Some((
        t.extra.get("scheduleId")?.as_str()?.to_owned(),
        t.extra.get("scheduledDate")?.as_str()?.to_owned(),
    ));
    let mut out = vec![];
    for t in &b.transactions {
        // (peer, signed amount seen from t.account_id, allocations, leg)
        let mut legs: Vec<(&str, i64, Vec<Allocation>, Option<String>)> = vec![];
        if let Some(peer) = t.transfer_account_id.as_deref() {
            legs.push((peer, t.amount, loan_records::header_allocations(t), None));
        } else {
            for (i, s) in t.splits.iter().enumerate() {
                if let Some(peer) = crate::ledger::transfer(s) {
                    let leg = loan_records::leg_id(s).map(str::to_owned).unwrap_or_else(|| format!("#{i:04}"));
                    legs.push((peer, s.amount, loan_records::split_allocations(s), Some(leg)));
                }
            }
        }
        for (peer, amount, allocations, leg) in legs {
            let (into_loan, payer) = if peer == loan && amount < 0 {
                (-amount, t.account_id.as_str())
            } else if t.account_id == loan && amount > 0 && peer != loan {
                (amount, peer)
            } else {
                continue;
            };
            let allocations: Vec<Allocation> = allocations.into_iter().filter(|a| a.loan_account_id == loan).collect();
            let credited = if allocations.is_empty() { into_loan } else { allocations.iter().map(|a| a.amount).sum() };
            out.push(Pay {
                key: (t.date.clone(), t.id.clone(), leg.clone().unwrap_or_default()),
                transaction_id: t.id.clone(),
                leg_id: leg,
                date: t.date.clone(),
                amount: credited,
                allocations,
                occurrence: occurrence(t),
                eligible: cash(payer),
            });
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

/// Every saved row that changes what `loan` owes, keyed for ordering: (key, owed change, charge
/// due date when the row is a planned charge).
fn loan_moves(b: &Budget, loan: &str, through: &str) -> Vec<((String, String, String), i64)> {
    let mut out = vec![];
    for t in &b.transactions {
        if t.date.as_str() > through {
            continue;
        }
        let mut add = |leg: String, owed: i64| out.push(((t.date.clone(), t.id.clone(), leg), owed));
        if t.account_id == loan {
            if t.transfer_account_id.is_some() || t.splits.iter().all(|s| crate::ledger::transfer(s).is_none()) {
                add(String::new(), -t.amount);
            } else {
                for (i, s) in t.splits.iter().enumerate() {
                    let leg = loan_records::leg_id(s).map(str::to_owned).unwrap_or_else(|| format!("#{i:04}"));
                    add(leg, -s.amount);
                }
            }
        } else if t.transfer_account_id.as_deref() == Some(loan) {
            add(String::new(), t.amount);
        } else {
            for (i, s) in t.splits.iter().enumerate() {
                if crate::ledger::transfer(s) == Some(loan) {
                    let leg = loan_records::leg_id(s).map(str::to_owned).unwrap_or_else(|| format!("#{i:04}"));
                    add(leg, s.amount);
                }
            }
        }
    }
    out.sort();
    out
}

/// The schedule date paired with installment `index`, when the plan links one.
pub fn paired_schedule_date(plan: &PayoffPlan, index: usize, anchor_day: u32) -> Option<String> {
    let first = parse_date(plan.first_schedule_date.as_deref()?).ok()?;
    calendar::monthly_date(first, anchor_day, u32::try_from(index).ok()?).ok().map(|d| d.to_string())
}

/// The installment a linked schedule occurrence pays, by zero-based index.
fn paired_index(plan: &PayoffPlan, anchor_day: u32, scheduled: &str) -> Option<usize> {
    let first = parse_date(plan.first_schedule_date.as_deref()?).ok()?;
    let date = parse_date(scheduled).ok()?;
    let index = usize::try_from(calendar::months_between(first, date)).ok()?;
    (paired_schedule_date(plan, index, anchor_day)? == scheduled).then_some(index)
}

/// Lays out and replays the installments of `plan` (saved or previewed) as of `as_of`.
pub fn build(b: &Budget, record: &LoanRecord, plan: &PayoffPlan, as_of: &str) -> Result<Timeline, Unavailable> {
    build_for_month(b, record, plan, as_of, as_of.get(..7).unwrap_or_default())
}

/// Replay saved activity through the horizon, but let planned extras lapse only
/// before the month the user is planning from. Extending a forecast must not
/// revive principal already reserved for extras earlier in the same forecast.
pub(crate) fn build_for_month(b: &Budget, record: &LoanRecord, plan: &PayoffPlan, as_of: &str, planning_month: &str) -> Result<Timeline, Unavailable> {
    let today = parse_date(as_of).map_err(|_| Unavailable::InvalidDate)?;
    let live_from = planning_month.min(&as_of[..7]);
    let first = parse_date(&plan.first_due_date).map_err(|_| Unavailable::InvalidDate)?;
    let terms = record.terms();
    loans::check_terms(&terms).map_err(|_| Unavailable::NeedsRepair)?;
    let loan = record.account_id.as_str();
    let account = b.accounts.iter().find(|a| a.id == loan).ok_or(Unavailable::NoLoan)?;
    let charges = ChargeIndex::new(b);
    let schedule = plan.linked_schedule_id.as_ref()
        .and_then(|id| crate::schedules::read(b).ok()?.into_iter().find(|s| &s.id == id));
    let anchor_day = schedule.as_ref().and_then(|s| parse_date(&s.anchor_date).ok()).map(|d| chrono::Datelike::day(&d));
    // The dates the linked schedule posted, read once per timeline rather than by formatting an
    // id against every transaction for every installment (the same fix as occurrences::read).
    let posted_dates: HashSet<&str> = schedule.as_ref().map(|s| {
        crate::schedules::posted_occurrences(b)
            .filter_map(|(id, date)| (id == s.id).then_some(date)).collect()
    }).unwrap_or_default();

    let pays: Vec<Pay> = payments(b, loan).into_iter().filter(|p| p.date.as_str() <= as_of).collect();
    let moves = loan_moves(b, loan, as_of);
    let mut prefix = Vec::with_capacity(moves.len() + 1);
    prefix.push(-account.opening_balance);
    for (_, owed) in &moves {
        prefix.push(prefix.last().copied().unwrap_or(0).saturating_add(*owed));
    }
    let owed_before = |key: &(String, String, String)| prefix[moves.partition_point(|(k, _)| k < key)];
    let balance = *prefix.last().unwrap_or(&0);

    // Lay out installments through the as-of month, and far enough for every explicit match.
    let last_month_needed = pays.iter()
        .flat_map(|p| p.allocations.iter().filter_map(|a| a.due_date.clone()))
        .chain([calendar::month_end(today).to_string()])
        .max().unwrap_or_default();
    let mut installments = vec![];
    let mut incomplete = false;
    let history: Vec<Period> = loan_records::parse_list::<Period>(
        b.extra.get("freshStartHistory").and_then(|h| h.get(loan_records::keys::LOAN_PERIODS)),
    ).unwrap_or_default().into_iter().filter_map(loan_records::Parsed::valid).filter(|p| p.loan_account_id == loan).collect();
    loop {
        let index = installments.len();
        if index >= MAX_INSTALLMENTS {
            incomplete = true;
            break;
        }
        let Ok(due) = calendar::monthly_date(first, plan.due_day, index as u32) else { incomplete = true; break };
        let due = due.to_string();
        // Through the last month needed, and the next installment after it.
        if installments.last().is_some_and(|i: &Installment| i.due_date > last_month_needed) {
            break;
        }
        let adjustments = |kind: AdjustmentKind, component: AdjustmentComponent| -> i64 {
            record.period_adjustments.iter().filter(|a: &&Adjustment| a.kind == kind && a.component == component && a.due_date == due)
                .map(|a| a.amount).sum()
        };
        let waived = adjustments(AdjustmentKind::Waiver, AdjustmentComponent::Installment).min(terms.monthly_payment);
        let posted = charges.due_charged(loan, &due)
            + charges.legacy_month_charged(loan, &due[..7])
            + [AdjustmentComponent::Interest, AdjustmentComponent::Fees, AdjustmentComponent::Escrow, AdjustmentComponent::Unclassified]
                .into_iter().map(|c| adjustments(AdjustmentKind::Waiver, c) + adjustments(AdjustmentKind::OpeningCredit, c)).sum::<i64>();
        let occurrence = schedule.as_ref().zip(anchor_day).and_then(|(s, day)| {
            let date = paired_schedule_date(plan, index, day)?;
            let posted = posted_dates.contains(date.as_str());
            let skipped = !posted && s.next_date.as_deref().is_none_or(|next| date.as_str() < next);
            Some(Occurrence {
                schedule_id: s.id.clone(),
                scheduled_date: date,
                amount: s.transaction.amount.saturating_abs(),
                covered: 0,
                remaining: 0,
                posted,
                skipped,
            })
        });
        installments.push(Installment {
            index,
            due_date: due,
            required: terms.monthly_payment - waived,
            waived,
            planned_extra: (plan.accepted_monthly - terms.monthly_payment).max(0),
            credited_required: 0,
            credited_extra: 0,
            charge_posted: posted,
            charge_estimated: 0,
            occurrence,
            status: Status::Open,
            overdue: false,
            first_credit: None,
            charge_base: None,
        });
    }

    let mut reviews = vec![];
    let mut estimates = 0i64;
    // Opening credits and Fresh Start history come first, as the oldest facts.
    for inst in &mut installments {
        let opening: i64 = record.period_adjustments.iter()
            .filter(|a| a.kind == AdjustmentKind::OpeningCredit && a.component == AdjustmentComponent::Installment && a.due_date == inst.due_date)
            .map(|a| a.amount).sum::<i64>()
            + history.iter().filter(|p| p.due_date == inst.due_date).map(|p| p.paid).sum::<i64>();
        credit(inst, opening, true);
        if let Some(occ) = &mut inst.occurrence {
            occ.covered += history.iter().filter(|p| p.due_date == inst.due_date)
                .flat_map(|p| &p.occurrences)
                .filter(|o| o.schedule_id == occ.schedule_id && o.scheduled_date == occ.scheduled_date)
                .map(|o| o.covered).sum::<i64>();
        }
    }
    let index_of: HashMap<String, usize> = installments.iter().map(|i| (i.due_date.clone(), i.index)).collect();
    let review_from = first.checked_sub_signed(chrono::Duration::days(REVIEW_DAYS)).map(|d| d.to_string()).unwrap_or_default();
    let mut seen_allocations = HashSet::new();
    let mut applied = vec![];
    // Installment index → the saved transactions covering its linked occurrence.
    let mut contributors: HashMap<usize, std::collections::BTreeSet<String>> = HashMap::new();
    for pay in &pays {
        let posting = parse_date(&pay.date).map_err(|_| Unavailable::InvalidDate)?;
        let month_end = calendar::month_end(posting).to_string();
        let mut trace = Applied {
            transaction_id: pay.transaction_id.clone(),
            leg_id: pay.leg_id.clone(),
            date: pay.date.clone(),
            amount: pay.amount,
            installments: BTreeMap::new(),
            principal: 0,
        };
        let before: Vec<i64> = installments.iter().map(Installment::credited).collect();
        let linked = plan.linked_schedule_id.as_deref();
        let pairing = pay.occurrence.as_ref()
            .filter(|(id, _)| Some(id.as_str()) == linked)
            .and_then(|(_, date)| anchor_day.and_then(|day| paired_index(plan, day, date)));
        if !pay.allocations.is_empty() {
            for a in &pay.allocations {
                // Exact retries of one allocation count once.
                if !seen_allocations.insert((pay.transaction_id.clone(), pay.leg_id.clone(), a.due_date.clone(), a.schedule_id.clone(), a.scheduled_date.clone())) {
                    continue;
                }
                match (a.kind, a.due_date.as_ref().and_then(|d| index_of.get(d))) {
                    (AllocationKind::Installment, Some(&i)) => {
                        let inst = &mut installments[i];
                        let live = pay.date.as_str() <= calendar::month_end(parse_date(&inst.due_date).unwrap_or(posting)).to_string().as_str();
                        let (r, e) = credit(inst, a.amount, live);
                        trace.principal += a.amount - r - e;
                        if !live && a.occurrence().is_some() && a.amount - r > 0 {
                            reviews.push(Review::LateScheduledExtra { transaction_id: pay.transaction_id.clone(), due_date: inst.due_date.clone() });
                        }
                        add(&mut trace, &inst.due_date, r, e);
                        if let (Some(occ), Some((sid, sdate, amount))) = (&mut inst.occurrence, a.occurrence()) {
                            if occ.schedule_id == sid && occ.scheduled_date == sdate {
                                occ.covered += amount;
                                contributors.entry(inst.index).or_default().insert(pay.transaction_id.clone());
                            }
                        }
                    }
                    // Principal only, or a due date before the plan's first installment.
                    _ => trace.principal += a.amount,
                }
            }
        } else if let Some(i) = pairing.filter(|i| *i < installments.len()) {
            let inst = &mut installments[i];
            let live = pay.date.as_str() <= calendar::month_end(parse_date(&inst.due_date).unwrap_or(posting)).to_string().as_str();
            let (r, e) = credit(inst, pay.amount, live);
            trace.principal += pay.amount - r - e;
            if !live && pay.amount - r > 0 && inst.planned_extra > 0 {
                reviews.push(Review::LateScheduledExtra { transaction_id: pay.transaction_id.clone(), due_date: inst.due_date.clone() });
            }
            add(&mut trace, &inst.due_date.clone(), r, e);
            if let Some(occ) = &mut inst.occurrence {
                occ.covered += pay.amount;
                contributors.entry(inst.index).or_default().insert(pay.transaction_id.clone());
            }
        } else if pay.eligible && (pay.date[..7] >= *plan.effective_month || pay.date >= review_from) {
            let mut rest = pay.amount;
            let older_open = installments.iter().any(|i| i.due_date <= month_end && i.required_remaining() > 0);
            for inst in installments.iter_mut().filter(|i| i.due_date <= month_end) {
                let r = rest.min(inst.required_remaining());
                if r > 0 {
                    inst.credited_required += r;
                    rest -= r;
                    add(&mut trace, &inst.due_date.clone(), r, 0);
                    // Only once its date has come: a transfer due later isn't missing yet, and the
                    // catch-up that would enter it reads the timeline as of that date, so it's
                    // still held for the question then (`loan_writes::linked_occurrence`).
                    if let Some(occ) = inst.occurrence.as_ref()
                        .filter(|o| !o.posted && !o.skipped && o.covered < o.amount && o.scheduled_date.as_str() <= as_of)
                    {
                        reviews.push(Review::OpenOccurrence {
                            due_date: inst.due_date.clone(),
                            schedule_id: occ.schedule_id.clone(),
                            scheduled_date: occ.scheduled_date.clone(),
                        });
                    }
                }
            }
            if let Some(inst) = installments.iter_mut().find(|i| i.due_date.starts_with(&pay.date[..7])) {
                let e = rest.min(inst.extra_remaining());
                if e > 0 {
                    inst.credited_extra += e;
                    rest -= e;
                    add(&mut trace, &inst.due_date.clone(), 0, e);
                }
            }
            if !older_open && rest > 0 {
                if let Some(next) = installments.iter().find(|i| i.due_date > month_end) {
                    let days = parse_date(&next.due_date).map(|d| calendar::days_between(posting, d)).unwrap_or(i64::MAX);
                    if next.required_remaining() > 0 && rest >= next.required_remaining() && days <= REVIEW_DAYS {
                        reviews.push(Review::NextInstallment { transaction_id: pay.transaction_id.clone(), due_date: next.due_date.clone() });
                    }
                }
            }
            trace.principal += rest;
        } else {
            // Before the plan, or money from outside the budget without a confirmed match.
            continue;
        }
        // Periods first credited by this payment are charged on the balance before it, before
        // any charge it brings, each at its own due date's rate.
        let newly: Vec<usize> = installments.iter().filter(|i| before[i.index] == 0 && i.credited() > 0).map(|i| i.index).collect();
        if !newly.is_empty() {
            let own: i64 = newly.iter().map(|i| saved_before(&charges, loan, &installments[*i].due_date, &pay.key)).sum();
            let owed = owed_before(&pay.key).saturating_add(estimates).saturating_sub(own).max(0);
            for i in newly {
                let inst = &mut installments[i];
                inst.first_credit = Some(pay.transaction_id.clone());
                inst.charge_base = Some(owed);
                if inst.charge_posted == 0 {
                    inst.charge_estimated = loans::interest(owed, loans::rate_at(&terms, &inst.due_date)) + terms.monthly_fees;
                    estimates = estimates.saturating_add(inst.charge_estimated);
                }
            }
        }
        applied.push(trace);
    }
    for fact in charges.unknown(loan) {
        reviews.push(Review::UnknownCharge { transaction_id: fact.transaction_id.clone() });
    }
    let repairs = repairs(&charges, loan, as_of, &installments, &index_of, &contributors);
    let review_dues: HashSet<String> = reviews.iter().filter_map(|r| match r {
        Review::NextInstallment { due_date, .. } | Review::OpenOccurrence { due_date, .. } => Some(due_date.clone()),
        _ => None,
    }).collect();
    // The smaller last installment (plan 9.5, A3-9): what's still asked of the installments, in
    // due order, never exceeds what's owed, so a loan paid off by a smaller last payment has
    // nothing overdue and nothing left to ask for. The planned extra of a month not yet over
    // counts after its minimum, as funding and the projection count it.
    let mut left = balance.saturating_add(estimates).max(0);
    for inst in &mut installments {
        let open = inst.required_remaining();
        let live = inst.due_date.get(..7) >= Some(live_from);
        if open > 0 || (live && inst.extra_remaining() > 0) {
            left = inst.payoff_limit(left, &terms);
        }
        if let Some(occ) = &mut inst.occurrence {
            occ.remaining = if occ.posted || occ.skipped { 0 } else { occ.uncovered().min(left) };
        }
        let kept = open.min(left);
        inst.required -= open - kept;
        left -= kept;
        if live {
            let extra = inst.extra_remaining();
            let kept = extra.min(left);
            inst.planned_extra -= extra - kept;
            left -= kept;
        }
    }
    for inst in &mut installments {
        inst.overdue = inst.due_date.as_str() < as_of && inst.required_remaining() > 0;
        inst.status = if review_dues.contains(&inst.due_date) {
            Status::Review
        } else if inst.required_remaining() == 0 {
            Status::Covered
        } else if inst.occurrence.as_ref().is_some_and(|o| o.skipped) && inst.credited() == 0 {
            Status::Skipped
        } else if inst.credited() > 0 {
            Status::Partial
        } else {
            Status::Open
        };
    }
    Ok(Timeline {
        loan_account_id: loan.to_owned(),
        as_of_date: as_of.to_owned(),
        balance,
        estimated_charges: estimates,
        installments,
        applied,
        reviews,
        repairs,
        incomplete,
        plan: plan.clone(),
        terms,
    })
}

/// The repair list from saved evidence, in a stable order.
fn repairs(
    charges: &ChargeIndex,
    loan: &str,
    as_of: &str,
    installments: &[Installment],
    index_of: &HashMap<String, usize>,
    contributors: &HashMap<usize, std::collections::BTreeSet<String>>,
) -> Vec<Repair> {
    let mut out = vec![];
    for inst in installments {
        if inst.first_credit.is_some() && inst.charge_posted == 0 && inst.charge_estimated > 0 {
            out.push(Repair::MissingCharge { due_date: inst.due_date.clone(), estimate: inst.charge_estimated });
        }
    }
    // Saved components, by installment and component, from distinct rows.
    let mut by_component: BTreeMap<(String, ChargeComponent), std::collections::BTreeSet<String>> = BTreeMap::new();
    for fact in charges.for_loan(loan).filter(|f| f.posted.as_str() <= as_of) {
        let (crate::loan_charges::ChargePeriod::Due(due), Some(ch)) = (&fact.period, &fact.charge) else { continue };
        for c in ChargeComponent::ALL.into_iter().filter(|c| ch.component(*c) > 0) {
            by_component.entry((due.clone(), c)).or_default().insert(fact.transaction_id.clone());
        }
        let credited = index_of.get(due).map(|i| installments[*i].credited());
        if ch.source == loan_records::ChargeSource::Generated && credited == Some(0) {
            out.push(Repair::UnneededCharge { due_date: due.clone(), transaction_id: fact.transaction_id.clone() });
        }
    }
    for ((due, component), ids) in by_component {
        if ids.len() > 1 {
            out.push(Repair::ChargeOverlap { due_date: due, component, transaction_ids: ids.into_iter().collect() });
        }
    }
    for inst in installments {
        let (Some(occ), Some(ids)) = (&inst.occurrence, contributors.get(&inst.index)) else { continue };
        if occ.covered > occ.amount && ids.len() > 1 {
            out.push(Repair::CompetingCoverage {
                schedule_id: occ.schedule_id.clone(),
                scheduled_date: occ.scheduled_date.clone(),
                transaction_ids: ids.iter().cloned().collect(),
            });
        }
    }
    out
}

/// Credits `amount` to an installment: the minimum, then (while `extra_live`) the planned extra.
/// Returns (required, extra); the rest is principal.
fn credit(inst: &mut Installment, amount: i64, extra_live: bool) -> (i64, i64) {
    let r = amount.min(inst.required_remaining()).max(0);
    inst.credited_required += r;
    let e = if extra_live { (amount - r).min(inst.extra_remaining()).max(0) } else { 0 };
    inst.credited_extra += e;
    (r, e)
}

fn add(trace: &mut Applied, due: &str, r: i64, e: i64) {
    if r + e > 0 {
        let entry = trace.installments.entry(due.to_owned()).or_default();
        entry.0 += r;
        entry.1 += e;
    }
}

/// Saved charges for `due` already in the balance before `key`: a transfer's own charges don't
/// change the balance its interest is figured on.
fn saved_before(charges: &ChargeIndex, loan: &str, due: &str, key: &(String, String, String)) -> i64 {
    charges.for_loan(loan)
        .filter(|f| f.period.month() == Some(&due[..7]) && f.split_index.is_none())
        .filter(|f| (f.posted.as_str(), f.transaction_id.as_str()) < (key.0.as_str(), key.1.as_str()))
        .map(|f| f.amount)
        .sum()
}

/// The regular amount, first installment and payoff from the first open installment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimate {
    pub regular_monthly: i64,
    pub first_due_date: String,
    pub first_remaining: i64,
    pub payoff_date: String,
    pub payments_left: usize,
    pub last_amount: i64,
    pub remaining_interest: i64,
    pub remaining_fees: i64,
    /// What the solver needed before the plan's minimum applied (deadline mode).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solved_monthly: Option<i64>,
}

impl Timeline {
    pub fn plan(&self) -> &PayoffPlan {
        &self.plan
    }
    pub fn terms(&self) -> &Terms {
        &self.terms
    }

    /// The first installment still to pay: its minimum is open, or its month hasn't ended and
    /// the planned extra is still owed.
    pub fn first_open(&self) -> Option<&Installment> {
        self.installments.iter().find(|i| i.required_remaining() > 0 || (i.extra_remaining() > 0 && self.extra_live(i)))
    }

    /// Whether an installment's planned extra can still be paid: its due month hasn't ended.
    pub fn extra_live(&self, i: &Installment) -> bool {
        parse_date(&i.due_date).is_ok_and(|d| calendar::month_end(d).to_string() >= self.as_of_date)
    }

    /// The next installment after every laid-out one, for a timeline that is fully paid so far.
    fn next_due(&self) -> Option<String> {
        let first = parse_date(&self.plan.first_due_date).ok()?;
        calendar::monthly_date(first, self.plan.due_day, self.installments.len() as u32).ok().map(|d| d.to_string())
    }

    /// What is owed for the projection: saved rows plus estimates not yet saved.
    pub fn owed(&self) -> i64 {
        self.balance.saturating_add(self.estimated_charges)
    }

    /// Where the projection starts: (due date, credited, charged). `loanCompare` starts a planned
    /// debt here too, so its months are the plan's.
    pub fn start(&self) -> Option<(String, i64, bool)> {
        match self.first_open() {
            Some(i) => Some((i.due_date.clone(), i.credited(), i.charge_posted > 0 || i.charge_estimated > 0)),
            None => Some((self.next_due()?, 0, false)),
        }
    }

    /// Projects with `regular` each month (and `lump` with the first open installment).
    pub fn project(&self, regular: i64, lump: i64) -> Result<(Estimate, loans::Projection), Unavailable> {
        let owed = self.owed();
        if owed <= 0 {
            return Err(Unavailable::PaidOff);
        }
        if self.incomplete {
            return Err(Unavailable::Incomplete);
        }
        let (due, credited, charged) = self.start().ok_or(Unavailable::Incomplete)?;
        let first = First { payment: (regular - credited).max(0).saturating_add(lump), credited, charged };
        let mut projection = loans::project_installments(owed, &self.terms, &due, regular, first)
            .map_err(|_| Unavailable::NotAmortizing)?;
        // A missed installment is paid from the as-of day, never on a day already past (plan 9.8:
        // an overdue amount sits at the first projection point); later installments keep their
        // own due dates. Each row's amount stays its installment's, so only the dates move.
        // A February first payment can be clamped from a chosen day of 29–31.
        let anchor = parse_date(&due).map_err(|_| Unavailable::Incomplete)?;
        for (offset, row) in projection.schedule.iter_mut().enumerate().skip(1) {
            row.date = calendar::monthly_date(anchor, self.plan.due_day, offset as u32)
                .map_err(|_| Unavailable::Incomplete)?.to_string();
        }
        for row in projection.schedule.iter_mut().take_while(|r| r.date < self.as_of_date) {
            row.date = self.as_of_date.clone();
        }
        projection.regroup();
        if let Some(row) = projection.schedule.last() {
            projection.payoff_date = row.date.clone();
        }
        let last = projection.schedule.last().map_or(0, |r| r.payment);
        Ok((Estimate {
            regular_monthly: regular,
            first_due_date: due,
            first_remaining: projection.schedule.first().map_or(0, |r| r.payment),
            payoff_date: projection.payoff_date.clone(),
            payments_left: projection.months,
            last_amount: last,
            remaining_interest: projection.total_interest,
            remaining_fees: projection.total_fees,
            solved_monthly: None,
        }, projection))
    }

    /// The plan's estimate: its accepted monthly, or for a deadline the least whole-cent
    /// payment that meets it, never below the minimum.
    pub fn estimate(&self, lump: i64) -> Result<Estimate, Unavailable> {
        match (self.plan.mode, self.plan.payoff_by.as_deref()) {
            (loan_records::PlanMode::Deadline, Some(by)) => {
                let (due, credited, charged) = self.start().ok_or(Unavailable::Incomplete)?;
                if self.owed() <= 0 {
                    return Err(Unavailable::PaidOff);
                }
                let solved = loans::payment_by_date_from(self.owed(), &self.terms, &due, by, lump, credited, charged)
                    .map_err(|_| Unavailable::Infeasible)?;
                let regular = solved.max(self.terms.monthly_payment);
                let mut estimate = self.project(regular, lump)?.0;
                estimate.solved_monthly = Some(solved);
                Ok(estimate)
            }
            _ => Ok(self.project(self.plan.accepted_monthly.max(self.terms.monthly_payment), lump)?.0),
        }
    }

    /// The amount to suggest now: what the first open installment still needs, its live extra included.
    pub fn suggested_payment(&self) -> i64 {
        self.first_open().map_or(0, |i| i.required_remaining() + if self.extra_live(i) { i.extra_remaining() } else { 0 })
    }
}

/// Fresh Start: the installment facts of planned loans whose payments and charges `next` no
/// longer holds, added to the summaries carried from earlier Fresh Starts. Each removed fact is
/// folded once: a payment or charge a prior Fresh Start removed is already gone from `source`.
pub fn fold_removed(source: &Budget, next: &Budget, prior: Vec<Value>) -> Vec<Value> {
    let kept: HashSet<&str> = next.transactions.iter().map(|t| t.id.as_str()).collect();
    let removed: HashSet<&str> = source.transactions.iter().map(|t| t.id.as_str()).filter(|id| !kept.contains(id)).collect();
    if removed.is_empty() {
        return prior;
    }
    // Valid prior summaries by key; anything unreadable is kept as it was.
    let mut periods: BTreeMap<(String, String), Period> = BTreeMap::new();
    let mut other = vec![];
    for raw in prior {
        match loan_records::parse_versioned::<Period>(&raw) {
            loan_records::Parsed::Valid(p) => {
                let key = (p.loan_account_id.clone(), p.due_date.clone());
                match periods.get_mut(&key) {
                    Some(existing) => merge(existing, &p),
                    None => { periods.insert(key, p); }
                }
            }
            _ => other.push(raw),
        }
    }
    let through = source.transactions.iter().filter(|t| removed.contains(t.id.as_str()))
        .map(|t| t.date.clone()).max().unwrap_or_default();
    for entry in loan_records::read_loans(source) {
        let (Some(record), true) = (entry.record.as_ref(), entry.automatic()) else { continue };
        let Some(plan) = record.payoff_plan.as_ref() else { continue };
        let Ok(timeline) = build(source, record, plan, &through) else { continue };
        let loan = &record.account_id;
        for applied in timeline.applied.iter().filter(|a| removed.contains(a.transaction_id.as_str())) {
            for (due, (r, e)) in &applied.installments {
                period_mut(&mut periods, loan, due).paid += r + e;
            }
        }
        // Occurrence coverage by removed allocations and removed canonical postings.
        for t in source.transactions.iter().filter(|t| removed.contains(t.id.as_str())) {
            let mut allocations = loan_records::header_allocations(t);
            allocations.extend(t.splits.iter().flat_map(loan_records::split_allocations));
            for a in allocations.iter().filter(|a| &a.loan_account_id == loan) {
                if let (Some(due), Some((sid, sdate, amount))) = (a.due_date.as_deref(), a.occurrence()) {
                    add_occurrence(period_mut(&mut periods, loan, due), sid, sdate, amount);
                }
            }
            if allocations.is_empty() {
                if let (Some(sid), Some(sdate)) = (t.extra.get("scheduleId").and_then(Value::as_str), t.extra.get("scheduledDate").and_then(Value::as_str)) {
                    if plan.linked_schedule_id.as_deref() == Some(sid) {
                        if let Some(inst) = timeline.installments.iter().find(|i| i.occurrence.as_ref().is_some_and(|o| o.scheduled_date == sdate)) {
                            add_occurrence(period_mut(&mut periods, loan, &inst.due_date), sid, sdate, t.amount.saturating_abs());
                        }
                    }
                }
            }
            // Removed planned charges, by component.
            for fact in crate::loan_charges::classify(t).into_iter().filter(|f| &f.loan_account_id == loan) {
                if let (crate::loan_charges::ChargePeriod::Due(due), Some(ch)) = (&fact.period, &fact.charge) {
                    let period = period_mut(&mut periods, loan, due);
                    period.interest += ch.component(ChargeComponent::Interest);
                    period.fees += ch.component(ChargeComponent::Fees);
                    period.escrow += ch.component(ChargeComponent::Escrow);
                    period.unclassified += ch.component(ChargeComponent::Unclassified);
                }
            }
        }
    }
    periods.into_values()
        .filter(|p| p.paid + p.interest + p.fees + p.escrow + p.unclassified > 0 || !p.occurrences.is_empty() || !p.extra.is_empty())
        .map(|p| serde_json::to_value(p).unwrap_or_default())
        .chain(other)
        .collect()
}

fn period_mut<'a>(periods: &'a mut BTreeMap<(String, String), Period>, loan: &str, due: &str) -> &'a mut Period {
    periods.entry((loan.to_owned(), due.to_owned())).or_insert_with(|| Period {
        version: loan_records::VERSION,
        loan_account_id: loan.to_owned(),
        due_date: due.to_owned(),
        paid: 0, interest: 0, fees: 0, escrow: 0, unclassified: 0,
        occurrences: vec![],
        extra: Default::default(),
    })
}

fn add_occurrence(period: &mut Period, schedule_id: &str, scheduled_date: &str, covered: i64) {
    match period.occurrences.iter_mut().find(|o| o.schedule_id == schedule_id && o.scheduled_date == scheduled_date) {
        Some(o) => o.covered += covered,
        None => period.occurrences.push(loan_records::PeriodOccurrence {
            schedule_id: schedule_id.to_owned(),
            scheduled_date: scheduled_date.to_owned(),
            covered,
            extra: Default::default(),
        }),
    }
}

fn merge(into: &mut Period, from: &Period) {
    into.paid += from.paid;
    into.interest += from.interest;
    into.fees += from.fees;
    into.escrow += from.escrow;
    into.unclassified += from.unclassified;
    for o in &from.occurrences {
        add_occurrence(into, &o.schedule_id, &o.scheduled_date, o.covered);
    }
}

#[cfg(test)]
mod tests;
