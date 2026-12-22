//! One funding result for linked loan goals and dated bills (plan sections 8.5 and 9.7).
//!
//! - **Effective target.** A category whose goal is `LOAN` stores `target: 0`; what it asks for
//!   comes from its loans' plans. `Loans` works it out for the engine, month by month, before the
//!   stored-zero shortcuts in `targets.rs` can skip it: the month's cost (the installment, capped
//!   at payoff, kept after it is paid), what is paid, the open minimums, earlier arrears, scheduled
//!   and unscheduled extra, and what the category's money covers of each, in due order.
//! - **One queue.** A category's loans share one queue: earlier uncovered minimums and still-open
//!   scheduled payments, then this month's minimums and scheduled extras by due date (ties by loan
//!   ID), then unscheduled extras. Money is allocated down it once, so two loans never claim the
//!   same cash. A later month first holds its money for earlier months' open commitments.
//! - **Snooze** drops this month's unscheduled extra only. Minimums, arrears, scheduled payments
//!   and overspending are still funded.
//! - **Removable surplus** is worked out only for the month asked for: what of this month's
//!   assignment the full plan, earlier reservations and schedules don't need. Pure carry is never
//!   removable. Reduce Overfunding uses the same figure (`removable`).
//! - **Reservations** (`reservations`): the immutable result by occurrence for bills and widgets.
//!   Each outflow due through a day, with its category's money allocated in due order: funded,
//!   short (with the gap) or unknown, and the evidence behind it.
//! - **Forecast** (`loan_forecast`): each planned installment's cash beyond what is already
//!   entered or scheduled, once.
//!
//! A month-only context (no day) uses month rules alone: nothing is overdue within the month.
use crate::calendar::{self, CalculationContext};
use crate::domain::*;
use crate::loan_records::{self, keys, LoanRecord, LoanState, PayoffPlan};
use crate::loan_timeline::{self, Installment, Timeline};
use crate::occurrences::{self, Key, Source};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

pub(crate) mod row_words;

/// The loans a category's `LOAN` goal names, when it has one.
pub fn linked_loans(c: &Category) -> Option<Vec<String>> {
    let goal = c.extra.get("goal").filter(|g| g["goal_type"] == keys::GOAL_TYPE_LOAN)?;
    Some(goal.get(keys::LOAN_ACCOUNT_IDS).and_then(Value::as_array).into_iter().flatten()
        .filter_map(|v| v.as_str().map(str::to_owned)).collect())
}

/// Whether a category's target comes from linked loans rather than its stored amount.
pub fn is_linked(c: &Category) -> bool {
    linked_loans(c).is_some()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetKind {
    /// A `LOAN` goal: the plans of its loans.
    #[default]
    Loan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditAction {
    /// Edit the loan's plan, not an amount on the category.
    #[default]
    Plan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Review {
    /// The goal's loans differ from the plans that fund from this category.
    Membership,
    /// A member's plan can't be read or laid out.
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    /// A minimum from an earlier month still unpaid.
    Arrears,
    /// This month's minimum.
    Required,
    /// The part of a still-open scheduled payment beyond the minimum.
    ScheduledExtra,
    /// The plan's extra with no schedule: optional, and snoozable.
    Extra,
}

impl Part {
    fn protected(self) -> bool {
        self != Part::Extra
    }
}

/// One open amount in a category's queue, and what its money covers of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub loan_account_id: String,
    pub due_date: String,
    pub part: Part,
    pub amount: i64,
    pub reserved: i64,
}

/// One loan's share of its category's month.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoanShare {
    pub loan_account_id: String,
    /// The earliest open due date in the queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    /// This month's installment, capped at payoff.
    pub cost: i64,
    /// Credited to this month's installment so far.
    pub paid: i64,
    /// Open in the queue, and what the category covers of it.
    pub open: i64,
    pub reserved: i64,
    pub paid_off: bool,
}

/// What a category's target is when the stored amount can't say: a linked loan goal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveTarget {
    pub kind: TargetKind,
    /// This month's cost: the installments due in it, capped at payoff, kept after payment.
    pub amount: i64,
    pub loan_ids: Vec<String>,
    /// Whether the plan asks for anything this month or has anything open.
    pub active: bool,
    pub snoozed: bool,
    pub edit: EditAction,
    /// Credited to this month's installments.
    pub paid: i64,
    /// Open amounts. This month's minimums, scheduled and unscheduled extra are the rest of
    /// `amount`: `paid + required + scheduled_extra + unscheduled_extra` is the month's cost
    /// (A6-F74). Earlier months' unpaid minimums (`arrears`) and the part of their still-open
    /// scheduled payments beyond the minimum (`earlier_scheduled_extra`) are asked for on top.
    pub arrears: i64,
    pub required: i64,
    pub scheduled_extra: i64,
    pub unscheduled_extra: i64,
    #[serde(default)]
    pub earlier_scheduled_extra: i64,
    /// Scheduled outflows in the category that aren't the loans' payments.
    pub other_scheduled: i64,
    /// A later month: what its money holds for earlier months' commitments, the first of their
    /// due dates, and what is free after that.
    pub held_for_earlier: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_until: Option<String>,
    pub free: i64,
    /// What the category's money leaves uncovered of the minimums and scheduled payments, and of
    /// the unscheduled extra.
    pub unmet_required: i64,
    pub unmet_optional: i64,
    /// A minimum is past due (as of the day, or from an earlier month without one).
    pub overdue: bool,
    pub queue: Vec<QueueItem>,
    pub loans: Vec<LoanShare>,
    /// What of this month's assignment can be removed safely; only for the month asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removable_surplus: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
}

/// The figures a linked category's row takes from its loans for one month.
pub(crate) struct LoanMonth {
    pub needed: i64,
    pub cost: i64,
    pub funded: i64,
    pub target_due: Option<TargetDue>,
    pub effective: EffectiveTarget,
}

impl LoanMonth {
    pub(crate) fn funding(&self) -> crate::targets::Funding {
        crate::targets::Funding {
            needed: self.needed,
            required: self.cost,
            month_target: self.cost,
            // No progress while snoozed, as for any other target (`CategorySummary::target_progress`):
            // snoozed as the row shows it, while nothing protected is left uncovered.
            period: (self.cost > 0 && !self.snoozed()).then_some(TargetPeriod { funded: self.funded, total: self.cost }),
        }
    }
    /// Snoozed shows only while nothing protected is left uncovered.
    pub(crate) fn snoozed(&self) -> bool {
        self.effective.snoozed && self.effective.unmet_required == 0
    }
}

struct Member {
    loan: String,
    record: LoanRecord,
    plan: PayoffPlan,
}

struct Group {
    ids: Vec<String>,
    members: Vec<Member>,
    review: Option<Review>,
    incomplete: bool,
}

/// The engine's per-calculation index of linked categories and of plans with their own
/// schedule. Built only when a budget has either.
pub(crate) struct Loans {
    small: Budget,
    groups: HashMap<usize, Group>,
    as_of_month: String,
    as_of_date: Option<String>,
    /// Schedules that aren't paused: a paused one's occurrences cover nothing.
    live: HashSet<String>,
    /// The live schedules plans link, and the plans with one (linked to a category or not).
    linked: HashMap<String, LinkedSchedule>,
    own: Vec<Member>,
    cache: HashMap<(String, String), Option<Timeline>>,
}

/// Whether any saved plan names its own schedule, read without checking the loans.
fn any_linked_schedule(b: &Budget) -> bool {
    b.extra.get(keys::LOANS).and_then(Value::as_array)
        .is_some_and(|l| l.iter().any(|x| x.pointer("/payoffPlan/linkedScheduleId").is_some_and(|v| !v.is_null())))
}

/// What a loan's timelines need of a budget: its accounts, the loan-related transactions and the
/// loan, schedule and Fresh Start records. Replaying a loan then never walks unrelated rows.
fn subset(b: &Budget, loans: &HashSet<String>) -> Budget {
    let touches = |t: &Transaction| loans.contains(&t.account_id)
        || t.transfer_account_id.as_ref().is_some_and(|p| loans.contains(p))
        || t.extra.contains_key(keys::LOAN_ALLOCATIONS) || t.extra.contains_key(keys::LOAN_CHARGE)
        || t.splits.iter().any(|s| crate::ledger::transfer(s).is_some_and(|p| loans.contains(p))
            || s.extra.contains_key(keys::LOAN_ALLOCATIONS) || s.extra.contains_key(keys::LOAN_CHARGE));
    let mut extra = Map::new();
    for key in [keys::LOANS, "schedules", "freshStartHistory"] {
        if let Some(v) = b.extra.get(key) {
            extra.insert(key.into(), v.clone());
        }
    }
    Budget {
        extra,
        schema_version: b.schema_version,
        name: b.name.clone(),
        currency: b.currency.clone(),
        accounts: b.accounts.clone(),
        categories: b.categories.clone(),
        transactions: b.transactions.iter().filter(|t| touches(t)).cloned().collect(),
        assignments: vec![],
    }
}

/// The loan subset of a budget with a payoff plan saved, read without walking unrelated rows.
fn planned_subset(b: &Budget) -> Option<Budget> {
    let loans: HashSet<String> = b.extra.get(keys::LOANS).and_then(Value::as_array).into_iter().flatten()
        .filter(|raw| raw.get(keys::PAYOFF_PLAN).is_some_and(|p| !p.is_null()))
        .filter_map(|raw| raw.get("accountId").and_then(Value::as_str).map(str::to_owned))
        .collect();
    (!loans.is_empty()).then(|| subset(b, &loans))
}

/// `YYYY-MM-DD` of the last day of `month`.
/// A plan's own schedule (`payoffPlan.linkedScheduleId`), as the engine's `upcoming` and schedule
/// posting see it.
#[derive(Clone, Debug)]
pub(crate) struct LinkedSchedule {
    /// The first occurrence `upcoming` and posting still count.
    next: Option<String>,
    /// The category the template's cash comes from: its first categorized split, as the
    /// occurrences reader says.
    category: Option<String>,
    /// One transfer line: a part already covered is entered as the residual. Any other template
    /// is entered whole (`loan_writes::linked_occurrence`).
    whole: bool,
    /// What `upcoming` counts in `category` for each occurrence: a one-line transfer's cash out of
    /// a budget account to the loan. None for any other shape, which `upcoming` keeps as it is.
    share: Option<i64>,
}

impl LinkedSchedule {
    fn of(s: &crate::schedules::Schedule, b: &Budget) -> Self {
        let t = &s.transaction;
        let on_budget = |id: &str| b.accounts.iter().any(|a| a.id == id && a.on_budget());
        let whole = t.transfer_account_id.is_some() && t.splits.len() <= 1;
        let category = t.splits.iter().find_map(|p| p.category_id.clone());
        let out = whole && on_budget(&t.account_id) && t.transfer_account_id.as_deref().is_some_and(|p| !on_budget(p));
        let share = t.splits.first().map(|p| -p.amount).filter(|n| out && category.is_some() && *n > 0);
        LinkedSchedule { next: s.next_date.clone(), category, whole, share }
    }

    /// Whether `upcoming` and posting still count the occurrence on `date`: from the next date on.
    fn counts(&self, date: &str) -> bool {
        self.next.as_deref().is_some_and(|next| date >= next)
    }
}

/// What a plan's own schedule enters for one of its occurrences (`loan_writes::linked_occurrence`):
/// nothing once confirmed payments cover it, the residual of a one-line transfer, and otherwise
/// the whole template.
pub(crate) fn posts(o: &loan_timeline::Occurrence, whole: bool) -> i64 {
    o.posting_amount(o.remaining, whole)
}

/// An installment's open parts: minimum, scheduled extra and unscheduled extra.
fn open_parts(inst: &Installment, schedule_live: bool) -> (i64, i64, i64) {
    let required = inst.required_remaining().max(0);
    let extra = inst.extra_remaining().max(0);
    let scheduled = inst.occurrence.as_ref()
        .filter(|o| schedule_live && !o.posted && !o.skipped)
        .map_or(0, |o| o.remaining);
    let scheduled_extra = extra.min((scheduled - required).max(0));
    (required, scheduled_extra, extra - scheduled_extra)
}

impl Loans {
    /// The index for `b`, or None when no category has a linked goal and no plan its own schedule.
    pub(crate) fn new(b: &Budget, as_of_month: &str, as_of_date: Option<&str>) -> Option<Self> {
        let linked: Vec<(usize, Vec<String>)> = b.categories.iter().enumerate()
            .filter_map(|(i, c)| linked_loans(c).map(|ids| (i, ids))).collect();
        let scheduled = any_linked_schedule(b);
        if linked.is_empty() && !scheduled {
            return None;
        }
        let linked_ids: HashSet<&str> = linked.iter().map(|(i, _)| b.categories[*i].id.as_str()).collect();
        let mut loans: HashSet<String> = linked.iter().flat_map(|(_, ids)| ids.iter().cloned()).collect();
        for raw in b.extra.get(keys::LOANS).and_then(Value::as_array).into_iter().flatten() {
            let own_schedule = raw.pointer("/payoffPlan/linkedScheduleId").is_some_and(|v| !v.is_null());
            if own_schedule || raw.get("categoryId").and_then(Value::as_str).is_some_and(|c| linked_ids.contains(c)) {
                if let Some(account) = raw.get("accountId").and_then(Value::as_str) {
                    loans.insert(account.to_owned());
                }
            }
        }
        let small = subset(b, &loans);
        let entries = loan_records::read_loans(&small);
        let declared: Vec<_> = entries.iter().filter_map(loan_records::LoanEntry::declared_record).collect();
        let mut members = loan_records::funding_members(declared.iter().map(|record| record.as_ref()));
        let mut groups = HashMap::new();
        for (index, ids) in linked {
            let cat = &b.categories[index];
            let expected = members.remove(&cat.id).unwrap_or_default();
            let named: BTreeSet<_> = ids.iter().cloned().collect();
            let mut group = Group { ids: ids.clone(), members: vec![], review: None, incomplete: false };
            if expected != named || named.is_empty() {
                group.review = Some(Review::Membership);
            } else {
                for loan in &ids {
                    let mut found = entries.iter().filter(|e| e.account_id.as_deref() == Some(loan.as_str()));
                    let entry = found.next().filter(|_| found.next().is_none());
                    match entry.and_then(|e| Some((e.record.clone()?, e.plan()?.clone()))) {
                        Some((record, plan)) => group.members.push(Member { loan: loan.clone(), record, plan }),
                        None => group.incomplete = true,
                    }
                }
                if group.members.is_empty() {
                    group.review = Some(Review::Unavailable);
                }
            }
            groups.insert(index, group);
        }
        let schedules: Vec<_> = crate::schedules::read(&small).unwrap_or_default().into_iter().filter(|s| !s.paused).collect();
        let named: HashSet<&str> = entries.iter().filter_map(|e| e.plan()?.linked_schedule_id.as_deref()).collect();
        let shapes: HashMap<String, LinkedSchedule> = schedules.iter().filter(|s| named.contains(s.id.as_str()))
            .map(|s| (s.id.clone(), LinkedSchedule::of(s, &small))).collect();
        let own = entries.iter()
            .filter_map(|e| Some((e.record.clone()?, e.plan()?.clone())))
            .filter(|(_, plan)| plan.linked_schedule_id.as_ref().is_some_and(|id| shapes.contains_key(id)))
            .map(|(record, plan)| Member { loan: record.account_id.clone(), record, plan })
            .collect();
        let live = schedules.into_iter().map(|s| s.id).collect();
        Some(Self {
            small,
            live,
            linked: shapes,
            own,
            groups,
            as_of_month: as_of_month.to_owned(),
            as_of_date: as_of_date.filter(|d| d.starts_with(as_of_month)).map(str::to_owned),
            cache: HashMap::new(),
        })
    }

    /// Whether `c` is a linked category this index answers for.
    pub(crate) fn has(&self, c: usize) -> bool {
        self.groups.contains_key(&c)
    }

    /// `upcoming` (`schedules::UpcomingIndex`) counts each occurrence of a plan's own schedule at
    /// its template. What the schedule enters is what confirmed payments leave of it
    /// (`loan_writes::linked_occurrence`): after a 150 part payment of a 450 occurrence, 300. This
    /// takes the covered part back off `upcoming` in the template's category, so the row, Quick
    /// assign and Reduce Overfunding see the same commitment as the reservations, the widgets and
    /// posting. Only months from the schedule's next date, which `upcoming` counts, read a timeline.
    /// `upcoming` holds the occurrences due from `from` through `month`.
    pub(crate) fn adjust_upcoming(&mut self, from: &str, month: &str, upcoming: &mut HashMap<String, i64>) {
        let Self { small, linked, own, cache, as_of_month, .. } = self;
        let Some(through) = calendar::last_day(month) else { return };
        for m in own.iter() {
            let Some(s) = m.plan.linked_schedule_id.as_ref().and_then(|id| linked.get(id)) else { continue };
            let (Some(category), Some(share), Some(next)) = (s.category.as_deref(), s.share, s.next.as_deref()) else { continue };
            if next.get(..7).is_none_or(|first| month < first) {
                continue;
            }
            let timeline = cache.entry((m.loan.clone(), through.clone()))
                .or_insert_with(|| loan_timeline::build_for_month(small, &m.record, &m.plan, &through, as_of_month).ok());
            let Some(t) = timeline.as_ref() else { continue };
            // A posted occurrence isn't in `upcoming` at all (schedules::UpcomingIndex).
            let covered: i64 = t.installments.iter().filter_map(|i| i.occurrence.as_ref())
                .filter(|o| !o.posted && s.counts(&o.scheduled_date)
                    && o.scheduled_date.get(..7).is_some_and(|due| (from..=month).contains(&due)))
                .map(|o| (o.amount - posts(o, s.whole)).clamp(0, share))
                .sum();
            if let Some(n) = upcoming.get_mut(category).filter(|_| covered > 0) {
                *n = (*n - covered).max(0);
            }
        }
    }

    /// The linked category `c`'s figures in `month`, from its row's money. `removable` works out
    /// the removable surplus too (the month asked for only).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn month(&mut self, cat: &Category, c: usize, month: &str, assigned: i64, available: i64,
        carried: i64, upcoming: i64) -> Option<LoanMonth> {
        let Self { small, groups, as_of_month, as_of_date, live, linked, cache, .. } = self;
        let group = groups.get(&c)?;
        let mut effective = EffectiveTarget {
            loan_ids: group.ids.clone(),
            snoozed: crate::targets::snoozed_in(cat, month),
            review: group.review,
            incomplete: group.incomplete,
            ..Default::default()
        };
        // A plan that can't be read asks nothing, but the category's scheduled bills still do, as
        // its row's Needed says: limited Quick Assign funds them too (underfunded_requests).
        let quiet = |mut effective: EffectiveTarget| {
            effective.removable_surplus = Some(0);
            effective.other_scheduled = upcoming;
            Some(LoanMonth { needed: 0, cost: 0, funded: 0, target_due: None, effective })
        };
        if group.review.is_some() {
            return quiet(effective);
        }
        let Some(through) = calendar::last_day(month) else { return quiet(effective) };
        let future = month > as_of_month.as_str();
        // (part, loan, due, amount, month): every open amount through `month`.
        let mut items: Vec<(Part, String, String, i64)> = vec![];
        let mut earlier: Vec<(String, i64)> = vec![];
        let mut cost = 0i64;
        let mut paid = 0i64;
        let mut shares = vec![];
        let mut linked_open = 0i64;
        for m in &group.members {
            let key = (m.loan.clone(), through.clone());
            let timeline = cache.entry(key)
                .or_insert_with(|| loan_timeline::build_for_month(small, &m.record, &m.plan, &through, as_of_month).ok());
            let Some(t) = timeline.as_ref() else {
                effective.incomplete = true;
                continue;
            };
            let schedule_live = m.plan.linked_schedule_id.as_ref().is_some_and(|id| live.contains(id));
            // The plan's own schedule when it pays from this category.
            let own = m.plan.linked_schedule_id.as_ref().and_then(|id| linked.get(id))
                .filter(|s| s.category.as_deref() == Some(cat.id.as_str()));
            // What it enters this month for installments due by then: `upcoming` holds it
            // (`adjust_upcoming`), and the queue below asks for it. An occurrence paired with a
            // later installment (December 30 for January 1, X22) stays with the other schedules:
            // its month asks for it, as its cash leaves then.
            if let Some(s) = own {
                linked_open += t.installments.iter()
                    .filter(|i| i.due_date.get(..7).is_some_and(|k| k <= month))
                    .filter_map(|i| i.occurrence.as_ref())
                    .filter(|o| o.scheduled_date.starts_with(month) && s.counts(&o.scheduled_date))
                    .map(|o| posts(o, s.whole)).sum::<i64>();
            }
            let owed = t.owed().max(0);
            let mut cap = owed;
            let mut share = LoanShare { loan_account_id: m.loan.clone(), ..Default::default() };
            for inst in t.installments.iter().filter(|i| i.due_date.get(..7).is_some_and(|k| k <= month)) {
                let key = &inst.due_date[..7];
                if inst.required_remaining() > 0 || (key >= as_of_month.as_str() && inst.extra_remaining() > 0) {
                    cap = inst.payoff_limit(cap, t.terms());
                }
                if key == month {
                    let whole = inst.required + inst.planned_extra;
                    share.paid += inst.credited();
                    share.cost += whole.min(cap.saturating_add(inst.credited()));
                }
                let (required, scheduled_extra, extra) = open_parts(inst, schedule_live);
                // Open amounts never pass what is owed, in due order.
                let mut push = |items: &mut Vec<(Part, String, String, i64)>, part: Part, amount: i64| {
                    let amount = amount.min(cap);
                    cap -= amount;
                    if amount > 0 {
                        items.push((part, m.loan.clone(), inst.due_date.clone(), amount));
                    }
                };
                let before_as_of = key < as_of_month.as_str();
                if key < month {
                    // Earlier months: an unscheduled extra lapses with its month, unless it is still
                    // ahead of the as-of month (a later month holds money for it).
                    let lapsed = before_as_of || !future;
                    let first = items.len();
                    push(&mut items, if lapsed { Part::Arrears } else { Part::Required }, required);
                    push(&mut items, Part::ScheduledExtra, scheduled_extra);
                    if !lapsed && !crate::targets::snoozed_in(cat, key) {
                        push(&mut items, Part::Extra, extra);
                    }
                    if future {
                        // Held by a later month, not part of its own request.
                        for (_, _, due, amount) in items.drain(first..) {
                            earlier.push((due, amount));
                        }
                    }
                } else {
                    // Paid by an occurrence of an earlier month still to come (December 30 for
                    // January 1): that month asks for it, so a later one holds it from what that
                    // month leaves, as for an earlier month's installment, and doesn't ask again.
                    let paired = inst.occurrence.as_ref().zip(own).filter(|(o, s)| future && schedule_live && !o.posted && !o.skipped
                        && s.counts(&o.scheduled_date)
                        && o.scheduled_date.get(..7).is_some_and(|k| k >= as_of_month.as_str() && k < month));
                    let (mut required, mut scheduled_extra) = (required, scheduled_extra);
                    if let Some((o, s)) = paired {
                        let enters = posts(o, s.whole);
                        let first = items.len();
                        push(&mut items, Part::Required, required.min(enters));
                        push(&mut items, Part::ScheduledExtra, scheduled_extra.min((enters - required).max(0)));
                        for (_, _, due, amount) in items.drain(first..) {
                            earlier.push((due, amount));
                        }
                        scheduled_extra -= scheduled_extra.min((enters - required).max(0));
                        required -= required.min(enters);
                    }
                    push(&mut items, Part::Required, required);
                    push(&mut items, Part::ScheduledExtra, scheduled_extra);
                    let before = items.len();
                    push(&mut items, Part::Extra, extra);
                    effective.unscheduled_extra += items[before..].iter().map(|i| i.3).sum::<i64>();
                    if effective.snoozed {
                        // Snooze drops this month's unscheduled extra from the request only.
                        items.truncate(before);
                    }
                }
            }
            share.paid_off = owed == 0;
            cost += share.cost;
            paid += share.paid;
            shares.push(share);
        }
        items.sort_by(|a, b| (!a.0.protected(), &a.2, &a.1, a.0).cmp(&(!b.0.protected(), &b.2, &b.1, b.0)));
        let held: i64 = earlier.iter().map(|(_, n)| n).sum();
        // Only what came in from earlier months can pay their installments: money assigned in this
        // month isn't there before it starts, and an earlier month left short overspends itself.
        let reserve = if future { available.max(0).min(held).min(carried.max(0)) } else { 0 };
        // Of it, what holds this month's own installments (those an earlier occurrence pays), held
        // after earlier months' in due order.
        let held_before: i64 = earlier.iter().filter(|(due, _)| !due.starts_with(month)).map(|(_, n)| n).sum();
        let held_now = (reserve - held_before).clamp(0, held - held_before);
        let pool = available - reserve;
        // Unrelated commitments, once: `upcoming` less what the plans' own schedules enter.
        let other = (upcoming - linked_open).max(0);
        let mut left = pool.max(0);
        let mut queue = vec![];
        for (part, loan, due, amount) in items {
            let reserved = amount.min(left);
            left -= reserved;
            queue.push(QueueItem { loan_account_id: loan, due_date: due, part, amount, reserved });
        }
        let request: i64 = queue.iter().map(|q| q.amount).sum();
        let sum = |pick: &dyn Fn(&QueueItem) -> bool, value: &dyn Fn(&QueueItem) -> i64| -> i64 {
            queue.iter().filter(|q| pick(q)).map(value).sum()
        };
        effective.arrears = sum(&|q| q.part == Part::Arrears, &|q| q.amount);
        effective.required = sum(&|q| q.part == Part::Required, &|q| q.amount);
        // An earlier month's open scheduled payment is that month's, not part of this one's cost.
        let this_month = |q: &QueueItem| q.due_date.starts_with(month);
        effective.scheduled_extra = sum(&|q| q.part == Part::ScheduledExtra && this_month(q), &|q| q.amount);
        effective.earlier_scheduled_extra = sum(&|q| q.part == Part::ScheduledExtra && !this_month(q), &|q| q.amount);
        effective.unmet_required = sum(&|q| q.part.protected(), &|q| q.amount - q.reserved);
        effective.unmet_optional = sum(&|q| !q.part.protected(), &|q| q.amount - q.reserved);
        let reserved_now = sum(&|q| q.due_date.starts_with(month), &|q| q.reserved);
        for share in &mut shares {
            let mine = |q: &&QueueItem| q.loan_account_id == share.loan_account_id;
            share.open = queue.iter().filter(mine).map(|q| q.amount).sum();
            share.reserved = queue.iter().filter(mine).map(|q| q.reserved).sum();
            share.due_date = queue.iter().filter(mine).map(|q| q.due_date.clone()).min();
        }
        let funded = cost.min(paid + reserved_now + held_now).max(0);
        let day_overdue = as_of_date.as_deref().filter(|_| month == as_of_month.as_str()).is_some_and(|day|
            queue.iter().any(|q| q.part == Part::Required && q.due_date.as_str() < day));
        effective.overdue = effective.arrears > 0 || day_overdue;
        effective.amount = cost;
        effective.paid = paid;
        effective.other_scheduled = other;
        effective.held_for_earlier = reserve;
        effective.held_until = earlier.iter().map(|(d, _)| d.clone()).min().filter(|_| reserve > 0);
        effective.free = if future { pool } else { available };
        effective.active = cost > 0 || !queue.is_empty();
        let target_due = queue.iter().map(|q| q.due_date.clone()).min()
            .map(|date| TargetDue { date, monthly: false });
        // Every month, not only the last one calculated: otherwise an earlier month's row falls
        // back to the general rule (targets::removable) and the Planner calls the loan overfunded.
        // The full plan, snooze or not, the earlier months' reservation and other schedules,
        // and never below what the month's schedules take, the plan's own included when it
        // pays more than the plan asks: taking that would only be asked back. Nothing while a
        // loan of the category can't be read, as its share isn't known.
        let unsnoozed = if effective.snoozed { effective.unscheduled_extra } else { 0 };
        let protect = (reserve + request + unsnoozed + other).max(reserve + upcoming);
        effective.removable_surplus = Some(if effective.incomplete { 0 } else { (available - protect).clamp(0, assigned.max(0)) });
        effective.queue = queue;
        effective.loans = shares;
        Some(LoanMonth { needed: (request + other - pool).max(0), cost, funded, target_due, effective })
    }
}

/// What Reduce Overfunding can take from a linked category in the month its summary is for.
pub fn removable(row: &CategorySummary) -> Option<i64> {
    row.effective_target.as_ref().and_then(|e| e.removable_surplus)
}

/// Limited Underfunded's requests for a linked category, each cumulative over the category's
/// Assigned: (stage, due date, amount). Stage 0 is the deficit alone, and the category stays in
/// later stages; stage 1 covers arrears, minimums and scheduled payments by due date. The last
/// amount is the whole request with unscheduled extras, for the pass after card payments.
pub(crate) fn underfunded_requests(row: &CategorySummary, other_due: Option<&str>) -> Option<(Vec<(u8, String, i64)>, i64)> {
    let e = row.effective_target.as_ref()?;
    let deficit = (-row.available).max(0);
    let pool = if e.held_for_earlier > 0 { e.free } else { row.available }.max(0);
    let mut out = vec![];
    if deficit > 0 {
        out.push((0, String::new(), deficit));
    }
    // The protected installments and the category's other bills in date order, each request
    // what's due by then: a bill due before the loan keeps its own place. `other_due` is the
    // category's earliest scheduled date, else they come after the installments.
    let mut due: Vec<(String, u8, i64)> = e.queue.iter().filter(|q| q.part.protected())
        .map(|q| (q.due_date.clone(), 0, q.amount)).collect();
    if e.other_scheduled > 0 {
        let last = e.queue.iter().map(|q| q.due_date.clone()).max().unwrap_or_default();
        due.push((other_due.map_or(last, str::to_owned), 1, e.other_scheduled));
    }
    due.sort();
    let mut cumulative = 0i64;
    for (date, _, amount) in due {
        cumulative += amount;
        out.push((1, date, deficit + (cumulative - pool).max(0)));
    }
    let optional: i64 = e.queue.iter().filter(|q| !q.part.protected()).map(|q| q.amount).sum();
    Some((out, deficit + (cumulative + optional - pool).max(0)))
}

/// A loan's funding today, for `LoanRead`: (funded, remaining). Funded is what is paid on its
/// current installment plus what its category holds for it; remaining is what is still open and
/// not covered.
pub fn loan_share(b: &Budget, context: &CalculationContext, loan: &str) -> Option<(i64, i64)> {
    let summary = crate::engine::calculate_in(b, &context.as_of_month, context).ok()?;
    summary.categories.iter().filter_map(|r| r.effective_target.as_ref())
        .flat_map(|e| e.loans.iter())
        .find(|s| s.loan_account_id == loan)
        .map(|s| (s.paid + s.reserved, (s.open - s.reserved).max(0)))
}

// ---------------------------------------------------------------------------------------------
// Reservations by occurrence

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Funded,
    Short,
    Unknown,
}

/// What a status rests on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    /// Nothing left to pay.
    Paid,
    /// The category's money in the as-of month.
    Available,
    /// Money carried from the as-of month covers it.
    Carry,
    /// An assignment in its month.
    Assignment,
    /// A posted transaction in its category in its month.
    Posting,
    /// Nothing to judge it by: no category, an inflow, or a later month with no funding yet.
    None,
}

/// One occurrence's funding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reservation {
    pub key: Key,
    pub source: Source,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    pub due_date: String,
    pub projection_date: String,
    /// Magnitude still to pay, and what the category's money holds for it.
    pub remaining: i64,
    pub reserved: i64,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortfall: Option<i64>,
    pub evidence: Evidence,
    pub overdue: bool,
}

/// Older open occurrences of one schedule or loan, funded as one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrearsReservation {
    #[serde(flatten)]
    pub arrears: occurrences::Arrears,
    pub reserved: i64,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortfall: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reservations {
    pub as_of_date: String,
    pub through: String,
    pub items: Vec<Reservation>,
    pub arrears: Vec<ArrearsReservation>,
    pub incomplete: bool,
}

impl Reservations {
    /// The reservation of the schedule occurrence due on `due_date`, as a widget's bill names it.
    pub fn schedule(&self, schedule_id: &str, due_date: &str) -> Option<&Reservation> {
        self.items.iter().find(|r| matches!(&r.key, Key::Schedule { schedule_id: s, due_date: d } if s == schedule_id && d == due_date))
    }
}

#[derive(Clone, Copy)]
struct State {
    /// The as-of month's Available not yet allocated, or after a later month with its own
    /// funding, what that month has left.
    left: i64,
    /// What open items allocated so far hold.
    held: i64,
    /// What earlier open items still need beyond what they hold: a later month's money pays
    /// them first.
    short: i64,
}

/// A split bill's `remaining` over its categories by their shares (occurrences::Item::shares):
/// each its own part when the whole bill is open, else in proportion. Empty with no shares. A
/// part with no category is no category's to hold.
fn split(shares: &[(String, i64)], remaining: i64) -> Vec<(&str, i64)> {
    let whole: i64 = shares.iter().map(|(_, n)| n).sum();
    shares.iter().map(|(c, n)| (c.as_str(), if remaining >= whole || whole == 0 { *n } else {
        (*n as i128 * remaining as i128 / whole as i128) as i64
    })).collect()
}

fn verdict(remaining: i64, reserved: i64) -> (Status, Option<i64>) {
    if reserved >= remaining { (Status::Funded, Some(0)) } else { (Status::Short, Some(remaining - reserved)) }
}

/// Every outflow due from the context's day through `through`, and the grouped arrears, with
/// each category's money allocated once in due order (plan section 8.5):
///
/// - Arrears and the as-of month's items share the category's Available in that month.
/// - A later month's item is funded when carry left over covers it. Otherwise it is short only
///   with funding evidence in its month (an assignment or a posting): its month's Available less
///   what earlier open items hold. Without evidence it is unknown and keeps the carry it has.
pub fn reservations(b: &Budget, context: &CalculationContext, through: &str) -> Result<Reservations, String> {
    History::read(b, context, through)?.reserve()
}

/// One immutable calculation. Callers cannot substitute another revision, day,
/// or list of occurrences when calculating reservations from this history.
pub struct History<'a> {
    budget: &'a Budget,
    context: CalculationContext,
    occurrences: occurrences::Occurrences,
    last: String,
    months: std::collections::BTreeMap<String, Summary>,
}

impl<'a> History<'a> {
    pub fn read(b: &'a Budget, context: &CalculationContext, through: &str) -> Result<Self, String> {
        let occ = occurrences::read(b, context, through)?;
        Self::build(b, context, occ).map_err(|(_,e)| e)
    }

    fn build(b: &'a Budget, context: &CalculationContext, occ: occurrences::Occurrences)
        -> Result<Self,(occurrences::Occurrences,String)> {
        let as_of = context.as_of_month.as_str();
        let last = occ.through.get(..7).filter(|m| *m > as_of).unwrap_or(as_of).to_owned();
        let months = match crate::engine::calculate_history_in(b, &last, context) {
            Ok(months) => months,
            Err(e) => return Err((occ,e)),
        };
        Ok(Self { budget:b, context: context.clone(), occurrences:occ, last, months })
    }

    pub fn months(&self) -> &std::collections::BTreeMap<String, Summary> { &self.months }
    pub fn occurrences(&self) -> &occurrences::Occurrences { &self.occurrences }
    pub fn summary(&self, month:&str) -> Result<Summary,String> {
        match self.months.get(month) {
            Some(summary) => crate::engine::hold_back_future(self.budget, month, &self.context.as_of_month, summary.clone()),
            None => crate::engine::calculate_in(self.budget, month, &self.context),
        }
    }
    pub fn reserve(&self) -> Result<Reservations,String> { allocate(self) }
}

// Attention can show overdue bills even if calculating funding failed.
pub(crate) fn bills(b:&Budget, context:&CalculationContext, through:&str)
    -> Result<(occurrences::Occurrences,Result<Reservations,String>),String> {
    let occ = occurrences::read(b,context,through)?;
    match History::build(b,context,occ) {
        Err((occ,e)) => Ok((occ,Err(e))),
        Ok(history) => {
            let funded = history.reserve();
            Ok((history.occurrences,funded))
        }
    }
}

fn allocate(history:&History<'_>) -> Result<Reservations,String> {
    let b = history.budget;
    let context = &history.context;
    let occ = history.occurrences();
    let as_of = context.as_of_month.clone();
    let last = history.last.clone();
    let history = &history.months;
    // The history starts at the budget's first assignment or transaction: a month before that (a
    // new budget with only schedules) has 0 in every category, not an unknown amount.
    let first = history.keys().next().cloned();
    let available = |month: &str, category: &str| match history.get(month) {
        Some(s) => s.categories.iter().find(|c| c.id == category).map(|c| c.available),
        None if first.as_deref().is_none_or(|f| month < f) => b.categories.iter().any(|c| c.id == category).then_some(0),
        None => None,
    };
    let mut evidence: HashMap<(String, String), Evidence> = HashMap::new();
    for a in b.assignments.iter().filter(|a| a.month > as_of && a.amount != 0) {
        evidence.entry((a.category_id.clone(), a.month.clone())).or_insert(Evidence::Assignment);
    }
    for t in b.transactions.iter().filter(|t| t.date.get(..7).is_some_and(|m| m > as_of.as_str() && m <= last.as_str())) {
        for s in t.splits.iter() {
            if let Some(c) = &s.category_id {
                evidence.entry((c.clone(), t.date[..7].to_owned())).or_insert(Evidence::Posting);
            }
        }
    }
    // Each category's months with their own Available, in order, for an item in a later month.
    let mut evidenced: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (c, m) in evidence.keys() {
        evidenced.entry(c.as_str()).or_default().insert(m.as_str());
    }
    let mut states: HashMap<String, State> = HashMap::new();
    let state = |states: &mut HashMap<String, State>, category: &str| -> State {
        *states.entry(category.to_owned()).or_insert_with(|| State {
            left: available(&as_of, category).unwrap_or(0).max(0), held: 0, short: 0,
        })
    };
    let mut out = Reservations { as_of_date: occ.as_of_date.clone(), through: occ.through.clone(), incomplete: occ.incomplete, ..Default::default() };
    // Arrears first, earliest first: they are the oldest claims on the money.
    let mut arrears = occ.arrears.clone();
    arrears.sort_by(|a, b| (&a.earliest, &a.schedule_id, &a.loan_account_id).cmp(&(&b.earliest, &b.schedule_id, &b.loan_account_id)));
    for a in arrears {
        // One category's, or a split bill's parts, each from its own category.
        let parts: Vec<(&str, i64)> = match a.category_id.as_deref() {
            Some(c) => vec![(c, a.total)],
            None => split(&a.shares, a.total),
        };
        let known = !a.inflow && !parts.is_empty() && parts.iter().all(|(c, _)| available(&as_of, c).is_some());
        let (reserved, status, shortfall) = if known {
            let (mut reserved, wanted) = (0, parts.iter().map(|(_, n)| n).sum::<i64>());
            for (c, total) in parts {
                let mut s = state(&mut states, c);
                let part = total.min(s.left);
                s.left -= part;
                s.held += part;
                s.short += total - part;
                states.insert(c.to_owned(), s);
                reserved += part;
            }
            let (status, gap) = verdict(wanted, reserved);
            (reserved, status, gap)
        } else {
            (0, Status::Unknown, None)
        };
        out.arrears.push(ArrearsReservation { arrears: a, reserved, status, shortfall });
    }
    // Then by month, protected before optional, then by due date and key.
    let mut items = occ.items.clone();
    items.sort_by(|a, b| {
        let rank = |i: &occurrences::Item| (i.due_date.get(..7).map(str::to_owned), i.source == Source::LoanPlan && i.required == 0);
        (rank(a), &a.due_date, &a.key).cmp(&(rank(b), &b.due_date, &b.key))
    });
    let mut month_free: HashMap<(String, String), i64> = HashMap::new();
    // One category's part of an item due in `month`: what its money holds for `remaining`.
    let reserve = |states: &mut HashMap<String, State>, month_free: &mut HashMap<(String, String), i64>,
                   c: &str, remaining: i64, month: &str| -> (i64, Status, Option<i64>, Evidence) {
        let c = c.to_owned();
        let month = month.to_owned();
        let mut s = state(states, &c);
        let result = if month <= as_of {
                let reserved = remaining.min(s.left);
                s.left -= reserved;
                s.held += reserved;
                let (status, gap) = verdict(remaining, reserved);
                (reserved, status, gap, Evidence::Available)
            } else if let Some(proof) = evidence.get(&(c.clone(), month.clone())).copied() {
                // A month with its own assignments or postings has its own Available, which can
                // be less than what carried in: it pays what earlier items hold or still need
                // first, and what it has left carries on to the months after.
                let (held, short) = (s.held, s.short);
                let free = month_free.entry((c.clone(), month.clone()))
                    .or_insert_with(|| (available(&month, &c).unwrap_or(0) - held - short).max(0));
                let reserved = remaining.min(*free);
                *free -= reserved;
                s.left = *free;
                s.held += reserved;
                let (status, gap) = verdict(remaining, reserved);
                (reserved, status, gap, proof)
            } else if {
                // A month between with its own assignments or postings (money moved out, say)
                // left only what it has: what carries on to this one is no more than that.
                let between = evidenced.get(c.as_str()).and_then(|months| months.range(..month.as_str()).next_back())
                    .filter(|m| **m > as_of.as_str());
                if let Some(between) = between {
                    let (held, short) = (s.held, s.short);
                    let free = *month_free.entry((c.clone(), (*between).to_owned()))
                        .or_insert_with(|| (available(between, &c).unwrap_or(0) - held - short).max(0));
                    s.left = s.left.min(free);
                }
                s.left >= remaining
            } {
                s.left -= remaining;
                s.held += remaining;
                (remaining, Status::Funded, Some(0), Evidence::Carry)
            } else {
                // No funding yet in its month: unknown, keeping what carry already holds for it.
                let reserved = s.left.min(remaining);
                s.left -= reserved;
                s.held += reserved;
                (reserved, Status::Unknown, None, Evidence::None)
            };
        s.short += remaining - result.0;
        states.insert(c, s);
        result
    };
    for i in items {
        let month = i.due_date.get(..7).unwrap_or_default().to_owned();
        // One category's, or a split bill's parts, each from its own category.
        let parts: Vec<(&str, i64)> = match i.category_id.as_deref() {
            Some(c) => vec![(c, i.remaining)],
            None => split(&i.shares, i.remaining),
        };
        let known = i.amount < 0 && !parts.is_empty() && parts.iter().all(|(c, _)| available(&as_of, c).is_some());
        let (reserved, status, shortfall, evidence) = if i.remaining == 0 {
            (0, Status::Funded, Some(0), Evidence::Paid)
        } else if known {
            let (mut reserved, mut gap, mut short, mut unknown, mut proof) = (0, 0, false, false, None);
            for (c, remaining) in parts {
                let (part, status, part_gap, part_proof) = reserve(&mut states, &mut month_free, c, remaining, &month);
                reserved += part;
                proof.get_or_insert(part_proof);
                match status {
                    Status::Short => { short = true; gap += part_gap.unwrap_or(0); }
                    Status::Unknown => unknown = true,
                    _ => {}
                }
            }
            if short { (reserved, Status::Short, Some(gap), proof.unwrap_or(Evidence::None)) }
            else if unknown { (reserved, Status::Unknown, None, Evidence::None) }
            else { (reserved, Status::Funded, Some(0), proof.unwrap_or(Evidence::None)) }
        } else {
            (0, Status::Unknown, None, Evidence::None)
        };
        out.items.push(Reservation {
            key: i.key,
            source: i.source,
            category_id: i.category_id,
            due_date: i.due_date,
            projection_date: i.projection_date,
            remaining: i.remaining,
            reserved,
            status,
            shortfall,
            evidence,
            overdue: i.overdue,
        });
    }
    out.items.sort_by(|a, b| (&a.projection_date, &a.key).cmp(&(&b.projection_date, &b.key)));
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Forecast

/// A planned loan payment's cash beyond what is entered or scheduled for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoanPayment {
    pub loan_account_id: String,
    pub category_id: Option<String>,
    pub source_account_id: Option<String>,
    /// The original due date (the earliest and latest, for grouped arrears) and when the cash moves.
    pub due_date: String,
    pub latest: String,
    pub date: String,
    /// Magnitude.
    pub amount: i64,
    /// How many installments it stands for: more than one for grouped arrears.
    pub count: usize,
}

/// What the Forecast takes from planned loans (plan 9.8), from one timeline per loan.
#[derive(Debug, Default)]
pub(crate) struct LoanForecast {
    /// Each installment's cash beyond what is entered or scheduled for it.
    pub payments: Vec<LoanPayment>,
    pub incomplete: bool,
    /// What a plan's own schedule enters for each of its occurrences, by (schedule ID, scheduled
    /// date): the template less what confirmed payments cover, as posting does. An occurrence not
    /// listed is entered whole.
    pub posts: HashMap<(String, String), i64>,
}

/// Each planned loan's installments from the context's day through `through`, less what entered
/// transactions (future-dated ones included) and its linked schedule's open occurrences already
/// cover: a 350 schedule and a 450 plan leave 100 here, never 450 again. Minimums still unpaid from
/// before the day are grouped into one payment per loan on the first future day. An unscheduled
/// extra lapses when its month ends. Totals are capped at what is owed.
#[cfg(test)]
pub(crate) fn loan_projection(b: &Budget, today: &str, through: &str) -> (Vec<LoanPayment>, bool) {
    let f = loan_forecast(b, today, through);
    (f.payments, f.incomplete)
}

/// [`loan_projection`], and what each occurrence of a plan's own schedule will enter: after a
/// 150 part payment of a 450 occurrence, 300 (and then 300 is all the installment needs).
pub(crate) fn loan_forecast(b: &Budget, today: &str, through: &str) -> LoanForecast {
    let mut out = LoanForecast::default();
    let Ok(day) = calendar::parse_date(today) else { return LoanForecast { incomplete: true, ..out } };
    let Ok(tomorrow) = calendar::next_day(day).map(|d| d.to_string()) else { return LoanForecast { incomplete: true, ..out } };
    let Some(small) = planned_subset(b) else { return out };
    let entries: Vec<_> = loan_records::read_loans(&small).into_iter().filter(|e| e.plan().is_some()).collect();
    let schedules = crate::schedules::read(&small).unwrap_or_default();
    for entry in entries {
        let (Some(record), Some(plan)) = (entry.record.as_ref(), entry.plan()) else { continue };
        let Ok(t) = loan_timeline::build_for_month(&small, record, plan, through, today.get(..7).unwrap_or_default()) else {
            out.incomplete = true;
            continue;
        };
        if t.incomplete {
            out.incomplete = true;
        }
        let own = plan.linked_schedule_id.as_ref()
            .and_then(|id| schedules.iter().find(|s| &s.id == id && !s.paused))
            .map(|s| LinkedSchedule::of(s, &small));
        let schedule_live = own.is_some();
        for o in t.installments.iter().filter_map(|i| i.occurrence.as_ref()) {
            if let Some(s) = own.as_ref().filter(|s| s.counts(&o.scheduled_date)) {
                out.posts.insert((o.schedule_id.clone(), o.scheduled_date.clone()), posts(o, s.whole));
            }
        }
        let category = Some(record.category_id.clone()).filter(|c| !c.is_empty());
        let mut cap = t.owed().max(0);
        let mut backlog: Option<LoanPayment> = None;
        for inst in t.installments.iter().filter(|i| i.due_date.as_str() <= through) {
            let lapsed = calendar::parse_date(&inst.due_date).map(|d| calendar::month_end(d).to_string().as_str() < today).unwrap_or(true);
            let (required, scheduled_extra, extra) = open_parts(inst, schedule_live);
            // What the schedule will enter for this installment's occurrence.
            let scheduled = inst.occurrence.as_ref().zip(own.as_ref()).filter(|(o, _)| !o.posted && !o.skipped)
                .map_or(0, |(o, s)| posts(o, s.whole));
            let open = required + scheduled_extra + if lapsed { 0 } else { extra };
            if open.max(scheduled) > 0 {
                cap = inst.payoff_limit(cap, t.terms());
            }
            let total = open.max(scheduled).min(cap);
            cap -= total;
            let amount = (total - scheduled).max(0);
            if amount == 0 {
                continue;
            }
            let payment = |date: String| LoanPayment {
                loan_account_id: record.account_id.clone(),
                category_id: category.clone(),
                source_account_id: plan.source_account_id.clone(),
                due_date: inst.due_date.clone(),
                latest: inst.due_date.clone(),
                date,
                amount,
                count: 1,
            };
            if inst.due_date.as_str() < today {
                match &mut backlog {
                    Some(p) => {
                        p.amount += amount;
                        p.count += 1;
                        p.latest = inst.due_date.clone();
                    }
                    None => backlog = Some(payment(tomorrow.clone())),
                }
            } else {
                out.payments.push(payment(inst.due_date.as_str().max(tomorrow.as_str()).to_owned()));
            }
        }
        out.payments.extend(backlog);
    }
    out.payments.sort_by(|a, b| (&a.date, &a.loan_account_id, &a.due_date).cmp(&(&b.date, &b.loan_account_id, &b.due_date)));
    out
}

/// What the Forecast's estimates need to know of planned loans (plans the Forecast projects:
/// readable, linked to a category or not).
#[derive(Clone, Debug, Default)]
pub(crate) struct PlannedLoans {
    /// Every planned loan's account, paid off or not: payments to them in the history are what
    /// the plans now stand for (plan 9.8).
    pub accounts: HashSet<String>,
    /// Their own schedules, left out of the generic scheduled spending.
    pub schedules: HashSet<String>,
    /// The categories planned loans still owing pay from, and linked goals' categories. The plan's
    /// payment is the Forecast's one outflow there, so a target of the category adds nothing to
    /// it (plan 8.6: no target may duplicate a planned outflow; 9.1: a category that only Link
    /// target would make the plan drive can keep its own target for funding).
    pub categories: HashSet<String>,
}

/// The planned loans of `b`, read without walking unrelated rows.
pub(crate) fn planned_loans(b: &Budget) -> PlannedLoans {
    let mut out = PlannedLoans {
        categories: b.categories.iter().filter(|c| is_linked(c)).map(|c| c.id.clone()).collect(),
        ..Default::default()
    };
    let Some(small) = planned_subset(b) else { return out };
    let entries: Vec<_> = loan_records::read_loans(&small).into_iter().filter(|e| e.state == LoanState::Ready).collect();
    // What each loan account holds from saved rows: a plan whose loan is paid off pays nothing more.
    let balances = crate::accounts::balances(&small).unwrap_or_default();
    for entry in &entries {
        let Some(record) = entry.record.as_ref() else { continue };
        let Some(plan) = record.payoff_plan.as_ref() else { continue };
        out.accounts.insert(record.account_id.clone());
        if let Some(id) = &plan.linked_schedule_id {
            out.schedules.insert(id.clone());
        }
        let owing = balances.get(record.account_id.as_str()).is_some_and(|n| *n < 0);
        if owing && !record.category_id.is_empty() {
            out.categories.insert(record.category_id.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests;
