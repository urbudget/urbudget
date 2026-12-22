//! One bounded, read-only list of what is coming due: ordinary schedule occurrences and planned
//! loan installments, for Forecast and funding (07), widgets (09) and imports (04).
//!
//! - An item is keyed by schedule ID and original due date, or by loan account and original
//!   due date. It carries its source, parent category, amount, what is covered, what remains and
//!   its status. Nothing is advanced, posted or repaired here.
//! - A loan installment paired with a linked schedule occurrence is split without double
//!   counting: the occurrence carries the scheduled cash (required and any scheduled extra), and
//!   the installment item carries only the planned part outside it (an unscheduled extra, or a
//!   minimum with no schedule).
//! - An unentered outflow due on or before the as-of day projects to the next day
//!   (`calendar::projection_date`). Older ones are grouped per schedule or loan as arrears.
//! - The walk stops at 10,000 occurrences per schedule and 1,000,000 in all, as the Forecast
//!   does, and says so in `incomplete`, as it does for a recurrence that can't be read.
use crate::calendar::{self, CalculationContext};
use crate::domain::Budget;
use crate::loan_timeline::{self, Status, Timeline};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_PER_SCHEDULE: usize = 10_000;
pub const MAX_OCCURRENCES: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum Key {
    Schedule { schedule_id: String, due_date: String },
    Loan { loan_account_id: String, due_date: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// An ordinary schedule's occurrence.
    Schedule,
    /// A schedule occurrence linked to a loan plan.
    LoanSchedule,
    /// A loan installment's planned part outside any schedule.
    LoanPlan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub key: Key,
    pub source: Source,
    pub due_date: String,
    /// When the cash is expected: the due date, or the next day for one already due.
    pub projection_date: String,
    pub account_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_account_id: Option<String>,
    /// The category the money comes from: the template's (its first categorized split), or the loan's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// Signed as a transaction: negative for an outflow.
    pub amount: i64,
    /// Magnitudes in the amount's direction.
    pub covered: i64,
    pub remaining: i64,
    /// Of `remaining`: the scheduled part and the part only planned (loan extras, unscheduled minimums).
    pub scheduled: i64,
    pub planned: i64,
    /// Of `remaining`: the loan minimum; the rest is extra.
    pub required: i64,
    pub status: Status,
    pub overdue: bool,
    /// The installment a linked occurrence pays, or the occurrence linked to an installment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linked: Option<Key>,
    /// A bill split over several categories (`category_id` none): each category and its part of
    /// the whole amount, for reservations to take from each. Empty otherwise. Not on the wire.
    #[serde(skip)]
    pub shares: Vec<(String, i64)>,
}

/// Older unentered occurrences of one schedule, or open minimums of one loan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrears {
    pub source: Source,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loan_account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    pub count: usize,
    pub earliest: String,
    pub latest: String,
    /// Remaining magnitude, in the amount's direction.
    pub total: i64,
    pub inflow: bool,
    pub projection_date: String,
    /// Each occurrence it groups, oldest first, for a reader that shows them one by one on their
    /// own due dates (the widgets). Not on the wire: `count`, `earliest` and `total` are.
    #[serde(skip)]
    pub missed: Vec<Missed>,
    /// As an item's: a split bill's categories and their parts of one occurrence. Not on the wire.
    #[serde(skip)]
    pub shares: Vec<(String, i64)>,
}

/// One occurrence an arrears group holds: its original due date and what remains of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missed {
    pub due_date: String,
    pub remaining: i64,
    /// The loan installment a linked schedule's occurrence pays, keyed by its original due date
    /// (plan 4.8): a schedule and its loan count once. None for an ordinary occurrence, or a
    /// linked schedule's date with no installment.
    pub installment: Option<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Incomplete {
    /// The schedules couldn't be read.
    Schedules,
    /// A schedule's recurrence couldn't be followed.
    Recurrence,
    /// A schedule passed 10,000 occurrences in the window.
    PerSchedule,
    /// The window passed 1,000,000 occurrences.
    Total,
    /// A planned loan's installments couldn't be laid out.
    Loan,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Occurrences {
    pub as_of_date: String,
    pub through: String,
    pub items: Vec<Item>,
    pub arrears: Vec<Arrears>,
    pub incomplete: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<Incomplete>,
}

impl Occurrences {
    fn stop(&mut self, why: Incomplete) {
        self.incomplete = true;
        if !self.reasons.contains(&why) {
            self.reasons.push(why);
        }
    }
}

/// Everything due from the context's day through `through` (inclusive), plus grouped arrears.
pub fn read(b: &Budget, context: &CalculationContext, through: &str) -> Result<Occurrences, String> {
    context.validate()?;
    let today = context.today()?;
    let tomorrow = context.tomorrow()?;
    calendar::parse_date(through)?;
    let as_of = context.as_of_date.clone();
    let mut out = Occurrences { as_of_date: as_of.clone(), through: through.to_owned(), ..Default::default() };

    // Planned loans first: their linked schedules' occurrences take their coverage from here.
    let mut timelines: HashMap<String, Timeline> = HashMap::new();
    for entry in crate::loan_records::read_loans(b) {
        let (Some(account), true) = (entry.account_id.clone(), entry.plan().is_some()) else { continue };
        match loan_timeline::for_loan(b, &account, &as_of) {
            Ok(t) => { timelines.insert(account, t); }
            Err(_) => out.stop(Incomplete::Loan),
        }
    }
    let linked: HashMap<String, String> = timelines.iter()
        .filter_map(|(loan, t)| Some((t.plan().linked_schedule_id.clone()?, loan.clone())))
        .collect();

    let schedules = match crate::schedules::read(b) {
        Ok(s) => s,
        Err(_) => {
            out.stop(Incomplete::Schedules);
            vec![]
        }
    };
    // The entries a schedule posted, looked up once per read rather than per occurrence: a long
    // gap of missed dates in a large budget made this read take seconds.
    let posted: HashSet<_> = crate::schedules::posted_occurrences(b).collect();
    let mut total = 0usize;
    let mut arrears: BTreeMap<(String, bool), Arrears> = BTreeMap::new();
    for s in schedules.iter().filter(|s| !s.paused) {
        let template = &s.transaction;
        let loan = linked.get(&s.id).and_then(|l| timelines.get(l).map(|t| (l, t)));
        // One category's bill, or a loan's (whose plan reads its own category). A bill split over
        // several categories has no one category to hold its whole amount, as widgets read it:
        // charging all of it to the first would mark that category's other bills short.
        let mut named = template.splits.iter().filter_map(|p| p.category_id.as_deref());
        let category = named.next().map(str::to_owned)
            .filter(|first| loan.is_some() || named.all(|c| c == first.as_str()));
        // Its parts then, each category's money out, for each category to hold its own.
        let mut parts = BTreeMap::<String, i64>::new();
        for p in template.splits.iter().filter(|_| category.is_none() && loan.is_none()) {
            if let Some(c) = &p.category_id { *parts.entry(c.clone()).or_default() -= p.amount; }
        }
        let shares: Vec<(String, i64)> = parts.into_iter().filter(|(_, n)| *n > 0).collect();
        let mut due = s.next_date.clone();
        let mut count = 0usize;
        while let Some(date) = due.clone() {
            if date.as_str() > through {
                break;
            }
            count += 1;
            total += 1;
            if count > MAX_PER_SCHEDULE {
                out.stop(Incomplete::PerSchedule);
                break;
            }
            if total > MAX_OCCURRENCES {
                out.stop(Incomplete::Total);
                break;
            }
            let magnitude = template.amount.saturating_abs();
            // A loan-linked occurrence: what distinct confirmed allocations already covered.
            let pairing = loan.and_then(|(l, t)| {
                let inst = t.installments.iter().find(|i| i.occurrence.as_ref().is_some_and(|o| o.scheduled_date == date))?;
                Some((l, inst))
            });
            let (covered, remaining, required, status, linked_key, overdue) = match pairing {
                Some((l, inst)) => {
                    let occ = inst.occurrence.as_ref().expect("paired");
                    let remaining = occ.remaining.min(magnitude);
                    let status = if remaining == 0 { Status::Covered } else if occ.covered > 0 { Status::Partial } else { Status::Open };
                    let status = if inst.status == Status::Review { Status::Review } else { status };
                    (occ.covered.min(magnitude - remaining), remaining, remaining.min(inst.required_remaining()), status,
                        Some(Key::Loan { loan_account_id: l.clone(), due_date: inst.due_date.clone() }), inst.overdue)
                }
                None => {
                    if posted.contains(&(s.id.as_str(), date.as_str())) {
                        (magnitude, 0, 0, Status::Covered, None, false)
                    } else {
                        (0, magnitude, 0, Status::Open, None, false)
                    }
                }
            };
            if date < as_of {
                if remaining > 0 {
                    let entry = arrears.entry((s.id.clone(), false)).or_insert_with(|| Arrears {
                        source: if pairing.is_some() { Source::LoanSchedule } else { Source::Schedule },
                        schedule_id: Some(s.id.clone()),
                        loan_account_id: None,
                        category_id: category.clone(),
                        count: 0,
                        earliest: date.clone(),
                        latest: date.clone(),
                        total: 0,
                        inflow: template.amount > 0,
                        projection_date: tomorrow.clone(),
                        missed: vec![],
                        shares: shares.clone(),
                    });
                    // A group with any date that pays an installment is the loan's too.
                    if let Some((l, _)) = pairing {
                        entry.source = Source::LoanSchedule;
                        entry.loan_account_id = Some(l.clone());
                    }
                    entry.count += 1;
                    entry.latest = date.clone();
                    entry.total = entry.total.saturating_add(remaining);
                    entry.missed.push(Missed { due_date: date.clone(), remaining, installment: linked_key.clone() });
                }
            } else {
                let projection = calendar::parse_date(&date)
                    .and_then(|d| calendar::projection_date(d, today))
                    .map(|d| d.to_string())
                    .unwrap_or_else(|_| date.clone());
                out.items.push(Item {
                    key: Key::Schedule { schedule_id: s.id.clone(), due_date: date.clone() },
                    source: if pairing.is_some() { Source::LoanSchedule } else { Source::Schedule },
                    due_date: date.clone(),
                    projection_date: if remaining > 0 && template.amount < 0 { projection } else { date.clone() },
                    account_id: template.account_id.clone(),
                    transfer_account_id: template.transfer_account_id.clone(),
                    category_id: category.clone(),
                    amount: template.amount.signum() * (covered + remaining),
                    covered,
                    remaining,
                    scheduled: remaining,
                    planned: 0,
                    required,
                    status,
                    overdue,
                    linked: linked_key,
                    shares: shares.clone(),
                });
            }
            due = match crate::schedules::next(&date, &s.anchor_date, &s.frequency) {
                Ok(next) => next,
                Err(_) => {
                    out.stop(Incomplete::Recurrence);
                    None
                }
            };
        }
    }

    // Each planned installment's part outside its linked occurrence.
    for (loan, t) in &timelines {
        let category = crate::loan_records::loan_for(b, loan).and_then(|l| l.record).map(|r| r.category_id).filter(|c| !c.is_empty());
        let source_account = t.plan().source_account_id.clone().unwrap_or_default();
        for inst in &t.installments {
            if inst.due_date.as_str() > through {
                break;
            }
            let occurrence_open = inst.occurrence.as_ref().is_some_and(|o| !o.posted && !o.skipped && o.remaining > 0);
            let carried = inst.occurrence.as_ref().filter(|_| occurrence_open).map_or(0, |o| o.remaining);
            let extra_live = t.extra_live(inst);
            let open = inst.required_remaining() + if extra_live { inst.extra_remaining() } else { 0 };
            let planned = (open - carried).max(0);
            let required = (inst.required_remaining() - carried.min(inst.required_remaining())).max(0);
            if inst.due_date < as_of {
                if required > 0 {
                    let entry = arrears.entry((loan.clone(), true)).or_insert_with(|| Arrears {
                        source: Source::LoanPlan,
                        schedule_id: None,
                        loan_account_id: Some(loan.clone()),
                        category_id: category.clone(),
                        count: 0,
                        earliest: inst.due_date.clone(),
                        latest: inst.due_date.clone(),
                        total: 0,
                        inflow: false,
                        projection_date: tomorrow.clone(),
                        missed: vec![],
                        shares: vec![],
                    });
                    entry.count += 1;
                    entry.latest = inst.due_date.clone();
                    entry.total = entry.total.saturating_add(required);
                    entry.missed.push(Missed { due_date: inst.due_date.clone(), remaining: required, installment: Some(Key::Loan { loan_account_id: loan.clone(), due_date: inst.due_date.clone() }) });
                }
                // The current month's extra stays an item until its month ends.
                if !(extra_live && planned > required) {
                    continue;
                }
            }
            let planned = if inst.due_date < as_of { planned - required } else { planned };
            if planned == 0 && inst.status != Status::Review {
                continue;
            }
            let projection = calendar::parse_date(&inst.due_date)
                .and_then(|d| calendar::projection_date(d, today))
                .map(|d| d.to_string())
                .unwrap_or_else(|_| inst.due_date.clone());
            out.items.push(Item {
                key: Key::Loan { loan_account_id: loan.clone(), due_date: inst.due_date.clone() },
                source: Source::LoanPlan,
                due_date: inst.due_date.clone(),
                projection_date: projection,
                account_id: source_account.clone(),
                transfer_account_id: Some(loan.clone()),
                category_id: category.clone(),
                amount: -(inst.required + inst.planned_extra),
                covered: inst.credited(),
                remaining: planned,
                scheduled: 0,
                planned,
                required: if inst.due_date < as_of { 0 } else { required },
                status: inst.status,
                overdue: inst.overdue,
                linked: inst.occurrence.as_ref().map(|o| Key::Schedule { schedule_id: o.schedule_id.clone(), due_date: o.scheduled_date.clone() }),
                shares: vec![],
            });
        }
    }
    out.items.sort_by(|a, b| (&a.projection_date, &a.key).cmp(&(&b.projection_date, &b.key)));
    out.arrears = arrears.into_values().collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loan_records::tests::{planned, plan, transfer};
    use serde_json::json;

    fn ctx(day: &str) -> CalculationContext {
        CalculationContext::new(&day[..7], day).unwrap()
    }

    fn bills(next: &str) -> Budget {
        let mut b = crate::test_support::sample();
        let mut rent = crate::test_support::purchase();
        rent.amount = -100000;
        rent.splits[0].amount = -100000;
        b.extra.insert("schedules".into(), json!([
            {"id": "rent", "nextDate": next, "anchorDate": "2027-01-01", "frequency": "monthly", "paused": false, "transaction": rent},
            {"id": "paused", "nextDate": next, "anchorDate": "2027-01-01", "frequency": "monthly", "paused": true, "transaction": rent},
        ]));
        b
    }

    #[test]
    fn ordinary_schedules_project_due_items_to_tomorrow_and_group_older_arrears() {
        // Auto-entry off since November: three older rent occurrences are open.
        let b = bills("2026-11-01");
        let before = b.clone();
        let o = read(&b, &ctx("2027-01-01"), "2027-03-31").unwrap();
        assert_eq!(b, before, "reading advances nothing");
        assert_eq!(o.arrears, vec![Arrears {
            source: Source::Schedule, schedule_id: Some("rent".into()), loan_account_id: None, category_id: Some("food".into()),
            count: 2, earliest: "2026-11-01".into(), latest: "2026-12-01".into(), total: 200000, inflow: false,
            projection_date: "2027-01-02".into(),
            missed: vec![Missed { due_date: "2026-11-01".into(), remaining: 100000, installment: None }, Missed { due_date: "2026-12-01".into(), remaining: 100000, installment: None }],
            shares: vec![],
        }]);
        let dates: Vec<_> = o.items.iter().map(|i| (i.due_date.as_str(), i.projection_date.as_str(), i.status)).collect();
        assert_eq!(dates, [("2027-01-01", "2027-01-02", Status::Open), ("2027-02-01", "2027-02-01", Status::Open), ("2027-03-01", "2027-03-01", Status::Open)]);
        assert!(!o.incomplete);
    }

    #[test]
    fn the_walk_is_bounded_and_says_when_it_stopped() {
        let mut b = bills("2027-01-01");
        b.extra.get_mut("schedules").unwrap()[0]["frequency"] = json!("daily");
        let o = read(&b, &ctx("2027-01-01"), "2057-01-01").unwrap();
        assert!(o.incomplete && o.reasons.contains(&Incomplete::PerSchedule));
        assert_eq!(o.items.len(), MAX_PER_SCHEDULE);
        let mut bad = bills("2027-01-01");
        bad.extra.get_mut("schedules").unwrap()[0]["frequency"] = json!("fortnightly-ish");
        let o = read(&bad, &ctx("2027-01-01"), "2027-03-01").unwrap();
        assert!(o.incomplete && o.reasons.contains(&Incomplete::Recurrence));
    }

    fn fixture(template: i64) -> Budget {
        let mut p = plan();
        p["linkedScheduleId"] = json!("car-transfer");
        p["firstScheduleDate"] = json!("2027-01-18");
        let mut b = planned(p);
        b.extra.insert("schedules".into(), json!([{
            "id": "car-transfer", "nextDate": "2027-01-18", "anchorDate": "2027-01-18", "frequency": "monthly",
            "paused": false, "transaction": transfer("template", "2027-01-18", template)
        }]));
        let mut partial = transfer("partial", "2027-01-17", 15000);
        partial.extra.insert("loanAllocations".into(), json!([{"version":1,"loanAccountId":"car","kind":"installment",
            "dueDate":"2027-01-20","amount":15000,"scheduleId":"car-transfer","scheduledDate":"2027-01-18","scheduledAmount":15000}]));
        b.transactions.push(partial);
        b
    }

    #[test]
    fn a_linked_partial_splits_scheduled_and_planned_cash_without_double_counting() {
        // Fixture A: 200 still scheduled, a separate 100 planned extra.
        let o = read(&fixture(35000), &ctx("2027-01-17"), "2027-01-31").unwrap();
        let jan: Vec<_> = o.items.iter().filter(|i| i.due_date <= "2027-01-20".to_owned()).collect();
        assert_eq!(jan.len(), 2);
        let (occ, plan) = (jan.iter().find(|i| i.source == Source::LoanSchedule).unwrap(), jan.iter().find(|i| i.source == Source::LoanPlan).unwrap());
        assert_eq!((occ.covered, occ.remaining, occ.required, occ.status), (15000, 20000, 20000, Status::Partial));
        assert_eq!((plan.remaining, plan.planned, plan.required), (10000, 10000, 0));
        assert_eq!(occ.key, Key::Schedule { schedule_id: "car-transfer".into(), due_date: "2027-01-18".into() });
        assert_eq!(plan.key, Key::Loan { loan_account_id: "car".into(), due_date: "2027-01-20".into() });
        // Fixture B: one 300 occurrence carries the minimum and the scheduled extra.
        let o = read(&fixture(45000), &ctx("2027-01-17"), "2027-01-31").unwrap();
        let jan: Vec<_> = o.items.iter().filter(|i| i.due_date <= "2027-01-20".to_owned()).collect();
        assert_eq!(jan.len(), 1);
        assert_eq!((jan[0].remaining, jan[0].required, jan[0].scheduled), (30000, 20000, 30000));
        // After January 31 the B occurrence is still open from its original date, and the loan
        // has no second claim on it.
        let o = read(&fixture(45000), &ctx("2027-02-01"), "2027-02-28").unwrap();
        assert_eq!(o.arrears.len(), 1);
        assert_eq!((o.arrears[0].schedule_id.as_deref(), o.arrears[0].total, o.arrears[0].projection_date.as_str()), (Some("car-transfer"), 30000, "2027-02-02"));
        assert!(o.items.iter().all(|i| i.source != Source::LoanPlan || i.due_date != "2027-01-20"));
    }

    /// Plan 4.8: a linked schedule's arrears name their loan, and each missed date keeps the
    /// installment it pays, so the schedule and the loan count it once. A date from before the
    /// plan's first installment pays none.
    #[test]
    fn a_linked_schedules_arrears_carry_the_loan_and_each_dates_installment() {
        let mut b = fixture(45000);
        b.extra.get_mut("schedules").unwrap()[0]["nextDate"] = json!("2026-12-18");
        b.extra.get_mut("schedules").unwrap()[0]["anchorDate"] = json!("2026-12-18");
        let o = read(&b, &ctx("2027-02-01"), "2027-02-28").unwrap();
        let group = o.arrears.iter().find(|a| a.schedule_id.as_deref() == Some("car-transfer")).unwrap();
        assert_eq!((group.source, group.loan_account_id.as_deref(), group.count), (Source::LoanSchedule, Some("car"), 2));
        let missed: Vec<(&str, Option<&Key>)> = group.missed.iter().map(|m| (m.due_date.as_str(), m.installment.as_ref())).collect();
        let january = Key::Loan { loan_account_id: "car".into(), due_date: "2027-01-20".into() };
        assert_eq!(missed, vec![("2026-12-18", None), ("2027-01-18", Some(&january))]);
        // Counted once: the loan's own arrears hold no claim on the January installment.
        let loan_dates: Vec<&str> = o.arrears.iter().filter(|a| a.schedule_id.is_none()).flat_map(|a| a.missed.iter().map(|m| m.due_date.as_str())).collect();
        assert!(!loan_dates.contains(&"2027-01-20"), "{loan_dates:?}");
        // An ordinary schedule's arrears name no loan.
        let plain = read(&bills("2026-11-01"), &ctx("2027-01-01"), "2027-01-31").unwrap();
        assert!(plain.arrears.iter().all(|a| a.loan_account_id.is_none() && a.missed.iter().all(|m| m.installment.is_none())));
    }
}
