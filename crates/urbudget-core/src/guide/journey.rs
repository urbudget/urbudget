//! The habit: the first-month card's five milestones and its summary, and the weekly check-in
//! (docs/plans/learn-the-method-2.md, part 5). Both read the budget as it is now; the apps keep
//! a milestone done once it has been, so it never comes undone.
use std::collections::BTreeSet;

use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;

use super::{action, is_new, Phrase, TipAction};
use crate::calendar::CalculationContext;
use crate::domain::{Budget, Cleared};
use crate::engine;
use crate::i18n::tr;
use crate::t;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Journey {
    pub milestones: Vec<Milestone>,
    /// Once all five are done: the first month in numbers, to show once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Phrase>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub done: bool,
    pub action: TipAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<TipAction>,
    /// The lesson a "learn" action opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lesson: Option<&'static str>,
}

/// The first month's milestones, or none on a budget that isn't new (`is_new`). `ticks` are
/// what the app recorded itself: "accounts" when the person said every account is in, "moved"
/// when they covered an overspent category (money moved between two categories the engine reads
/// itself, `moved_between_categories`), and the id of every milestone it has seen done (it keeps
/// them, so one never comes undone, and the summary follows what it shows).
pub fn journey(budget: &Budget, today: &str, ticks: &[String]) -> Result<Option<Journey>, String> {
    if !is_new(budget, today) {
        return Ok(None);
    }
    let month = today.get(..7).unwrap_or(today);
    let summary = engine::calculate_in(budget, month, &CalculationContext::new(month, today)?)?;
    let ticked = |id: &str| ticks.iter().any(|t| t == id);
    let months: BTreeSet<&str> = budget.assignments.iter().filter(|a| a.amount != 0).map(|a| a.month.as_str()).collect();
    let assigned_now = budget.assignments.iter().any(|a| a.month == month && a.amount != 0);
    let milestone = |id: &'static str, title, text, done: bool, action, other, lesson| Milestone { id, title, text, done: done || ticked(id), action, other, lesson };
    let has_account = budget.accounts.iter().any(|a| !a.archived && a.on_budget());
    let milestones = vec![
        milestone(
            "accounts",
            tr("Add your accounts"),
            tr("Add every account you spend from, cards included, with today's balance."),
            has_account && ticked("accounts"),
            action("addAccount", tr("Add an account")),
            has_account.then(|| action("tick", tr("That's all of them"))),
            None,
        ),
        milestone(
            "assigned",
            tr("Assign all your money"),
            tr("Put your money into categories until Unassigned shows 0."),
            summary.ready_to_assign == 0 && assigned_now,
            action("assign", tr("Assign")),
            None,
            None,
        ),
        milestone(
            "spending",
            tr("Add what you spend"),
            tr("Add purchases as you make them, or import your bank's file."),
            spending_gets_in(budget),
            action("add", tr("Add a transaction")),
            None,
            None,
        ),
        milestone(
            "bent",
            tr("Move money between categories"),
            tr("When a category runs low or goes red, move money to it from one that has some left. Plans change; that's normal."),
            ticked("moved") || moved_between_categories(budget),
            action("learn", tr("How overspending works")),
            None,
            Some("overspend"),
        ),
        milestone(
            "second",
            tr("Plan your second month"),
            tr("When next month starts, assign its money. If you have money left over now, you can assign some to next month early."),
            // Assigning a month with money this one doesn't have leaves that month short: not ahead yet.
            months.len() >= 2 && summary.future_ready_to_assign >= 0,
            action("learn", tr("Getting a month ahead")),
            None,
            Some("ahead"),
        ),
    ];
    let all = milestones.iter().all(|m| m.done);
    Ok(Some(Journey { summary: if all { first_month(budget, &months, month, today)? } else { None }, milestones }))
}

/// Whether money went straight from one category to another (the first month's "The plan bent"),
/// however it was moved (Move money, a tip's or the check-in's Cover, the assistant) and on
/// whichever device: a "move" in the budget's record of money moves that took from one category
/// and gave to another.
fn moved_between_categories(budget: &Budget) -> bool {
    crate::search::moves::read(budget).iter().any(|m| {
        m.kind == crate::search::moves::MoveKind::Move && m.changes.iter().any(|c| c.amount < 0) && m.changes.iter().any(|c| c.amount > 0)
    })
}

/// Spending is in the budget: something spent was added to a budget account, or a bank file was
/// imported. Its button is Add a transaction, so adding one is what ticks it; keeping it up is
/// the weekly check-in's to ask.
fn spending_gets_in(budget: &Budget) -> bool {
    let budgeted = |id: &str| budget.accounts.iter().any(|a| a.id == id && a.on_budget());
    budget.transactions.iter().any(|t| {
        t.extra.contains_key("bankImportIds")
            || t.extra.contains_key("source")
            || (t.transfer_account_id.is_none() && t.amount < 0 && budgeted(&t.account_id) && !t.id.starts_with("scheduled:"))
    })
}

/// "In October you planned 2,400.00, spent 1,870.40 and carried 529.60 into November."
/// "In October you planned 2,400.00 and spent 1,870.40, leaving 529.60 for November", or while
/// that month is still on, "So far in October …". What's left is planned less everything spent,
/// spending with no category included, so the three add up: it's what the next month gets, what
/// categories hold less the overspending its Unassigned covers.
fn first_month(budget: &Budget, months: &BTreeSet<&str>, today: &str, as_of: &str) -> Result<Option<Phrase>, String> {
    let Some(first) = months.first().copied() else { return Ok(None) };
    let s = engine::calculate_in(budget, first, &CalculationContext::new(first, as_of)?)?;
    let spending = |id: &str| budget.categories.iter().any(|c| c.id == id && c.payment_account().is_none());
    let spent: i64 = (-s.categories.iter().filter(|c| spending(&c.id)).map(|c| c.activity).sum::<i64>() - s.uncategorized).max(0);
    let left = (s.assigned - spent).max(0);
    let next = crate::calendar::shift_month(first, 1).unwrap_or_default();
    let text = if first >= today {
        t!("So far in {month} you've planned {amount} and spent {amount2}, leaving {amount3}.", month = "{month}", amount = "{amount}", amount2 = "{amount2}", amount3 = "{amount3}")
    } else {
        t!("In {month} you planned {amount} and spent {amount2}, leaving {amount3} for {month2}.", month = "{month}", amount = "{amount}", amount2 = "{amount2}", amount3 = "{amount3}", month2 = "{month2}")
    };
    Ok(Some(
        Phrase::new(text)
            .amounts(vec![s.assigned, spent, left])
            .months(vec![first.to_owned(), next]),
    ))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkin {
    pub steps: Vec<Step>,
    /// The line it ends with.
    pub closing: Phrase,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// "spending", "categorize", "reconcile", "cover", "loans" (a budget with a payoff plan only)
    /// or "assign".
    pub id: &'static str,
    pub title: &'static str,
    pub detail: Phrase,
    /// Nothing to do in this step this week. Bringing in spending is done for a day after
    /// something was entered or imported: only the person knows what they spent.
    pub done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<TipAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<TipAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
}

/// How long since an account was checked against the bank before the check-in asks again.
const RECONCILE_DAYS: i64 = 30;

/// The person's day `t` was added on. `createdAt` is UTC and `today` is theirs, so its day can be
/// a day either side: one after today is today (an evening west of UTC), and the day before is
/// today when the entry is dated today (just after midnight east of UTC, with the date the form
/// fills in). Without a `createdAt`, its date.
fn entered_on<'a>(t: &'a crate::domain::Transaction, today: &'a str) -> &'a str {
    match t.created_at().and_then(|at| at.get(..10)) {
        Some(day) if day > today => today,
        Some(day) if t.date == today && days_between(day, today) == Some(1) => today,
        Some(day) => day,
        None => t.date.as_str(),
    }
}

/// The placeholder categories, such as the "Uncategorized" bank imports make, that hold spending
/// until it's given a category (`workflows::placeholder`, the rule Needs a category uses): what
/// they hold is waiting for a category (the check-in's second step), not overspending to cover.
pub fn waiting_categories(budget: &Budget) -> BTreeSet<&str> {
    budget
        .categories
        .iter()
        .filter(|c| c.placeholder())
        .map(|c| c.id.as_str())
        .collect()
}

fn days_between(from: &str, to: &str) -> Option<i64> {
    let parse = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok();
    Some((parse(to)? - parse(from)?).num_days())
}

pub fn checkin(budget: &Budget, today: &str) -> Result<Checkin, String> {
    let month = today.get(..7).unwrap_or(today);
    // Today's month, seen on today: the day funding, loans and occurrences use too.
    let summary = engine::calculate_in(budget, month, &CalculationContext::new(month, today)?)?;
    let budgeted = |id: &str| budget.accounts.iter().any(|a| a.id == id && a.on_budget());
    let step = |id, title, detail, done, action| Step { id, title, detail, done, action, other: None, account_id: None, category_id: None };

    // When something was last entered or imported: the day it was added, or its date where it
    // has no record of that. Scheduled entries post themselves, so they don't count as bringing
    // anything in.
    let last = budget
        .transactions
        .iter()
        .filter(|t| budgeted(&t.account_id) && !t.id.starts_with("scheduled:"))
        .map(|t| entered_on(t, today))
        .filter(|day| *day <= today)
        .max();
    let since = last.and_then(|d| days_between(d, today));
    let spending = Step {
        other: Some(action("import", tr("Import a file"))),
        ..step(
            "spending",
            tr("Add what you spent"),
            Phrase::new(match since {
                None => t!("Nothing entered yet."),
                Some(0) => t!("Last entry today."),
                Some(days) => t!("Last entry {days|# day ago|# days ago}.", days),
            }),
            // Done once something has just been brought in: only the person knows what they spent,
            // so it asks again after a day.
            since.is_some_and(|days| days <= 1),
            Some(action("add", tr("Add a transaction"))),
        )
    };

    // The one Needs-a-category set every count uses (attention.rs): through today, each once.
    let waiting = crate::attention::needs_category(budget, today)?.count;
    let categorize = step(
        "categorize",
        tr("Give everything a category"),
        Phrase::new(if waiting == 0 { t!("Everything has a category.") } else { t!("{waiting|# transaction needs a category|# transactions need a category}.", waiting) }),
        waiting == 0,
        (waiting > 0).then(|| action("categorize", tr("Categorize"))),
    );

    // The account that has gone longest without being checked, among those with something
    // cleared to check.
    let stale = budget
        .accounts
        .iter()
        .filter(|a| !a.archived && a.on_budget())
        .filter_map(|a| {
            let mine = |t: &&crate::domain::Transaction| t.account_id == a.id || t.transfer_account_id.as_deref() == Some(a.id.as_str());
            let status = |t: &crate::domain::Transaction| if t.account_id == a.id { t.status } else { t.transfer_status.unwrap_or(t.status) };
            let cleared = budget.transactions.iter().filter(mine).any(|t| status(t) == Cleared::Cleared);
            let checked = budget.transactions.iter().filter(mine).filter(|t| status(t) == Cleared::Reconciled).map(|t| t.date.as_str()).max();
            let age = checked.and_then(|d| days_between(d, today));
            (cleared && age.is_none_or(|days| days > RECONCILE_DAYS)).then_some((a, age))
        })
        .max_by_key(|(_, age)| age.unwrap_or(i64::MAX));
    let reconcile = match stale {
        Some((account, age)) => Step {
            account_id: Some(account.id.clone()),
            ..step(
                "reconcile",
                tr("Check an account against your bank"),
                Phrase::new(match age {
                    None => t!("{account} hasn't been checked against your bank yet.", account = account.name),
                    Some(days) => t!("{account} was last checked {days|# day ago|# days ago}.", account = account.name, days),
                }),
                false,
                Some(action("reconcile", tr("Reconcile"))),
            )
        },
        None => {
            // Nothing to check yet is different from checked: only say checked when one was.
            let checked = budget.transactions.iter().any(|t| {
                (t.status == Cleared::Reconciled || t.transfer_status == Some(Cleared::Reconciled))
                    && days_between(&t.date, today).is_some_and(|days| days <= RECONCILE_DAYS)
            });
            let said = if checked { t!("Every account with cleared transactions has been checked this month.") } else { t!("Nothing is marked cleared yet, so there's nothing to check.") };
            step("reconcile", tr("Check an account against your bank"), Phrase::new(said), true, None)
        }
    };

    let hidden = |id: &str| budget.categories.iter().any(|c| c.id == id && c.hidden());
    let waiting_ids = waiting_categories(budget);
    let red: Vec<_> = summary.categories.iter().filter(|c| c.available < 0 && !hidden(&c.id) && !waiting_ids.contains(c.id.as_str())).collect();
    let cover = Step {
        category_id: red.first().map(|c| c.id.clone()),
        ..step(
            "cover",
            tr("Fix overspending"),
            Phrase::new(if red.is_empty() { t!("Nothing is overspent.") } else { t!("{count|# category is|# categories are} overspent.", count = red.len()) }),
            red.is_empty(),
            (!red.is_empty()).then(|| action("cover", tr("Move money"))),
        )
    };

    let ready = summary.ready_to_assign;
    let assign = step(
        "assign",
        tr("Assign new money"),
        match ready {
            0 => Phrase::new(t!("All of your money has a job.")),
            n if n > 0 => Phrase::new(t!("{amount} is waiting for a job.", amount = "{amount}")).amounts(vec![n]),
            n => Phrase::new(t!("{amount} more is assigned than you have.", amount = "{amount}")).amounts(vec![-n]),
        },
        ready == 0,
        (ready != 0).then(|| action("assign", tr("Assign"))),
    );

    let mut steps = vec![spending, categorize, reconcile, cover];
    steps.extend(loans(budget, today)?);
    steps.push(assign);
    Ok(Checkin { steps, closing: closing(budget, &summary, today) })
}

/// The loans' step, on a budget with a payoff plan (plan section 9.7): a minimum or scheduled
/// payment its category's money doesn't cover yet, else a payment that needs a look, else a loan
/// paid off whose transfers still run, so its payment can be freed. Only required amounts count
/// here: an optional extra is never past due. Seen on `today`, as Budget's figures are.
fn loans(budget: &Budget, today: &str) -> Result<Option<Step>, String> {
    let planned: Vec<_> = crate::loan_records::read_loans(budget)
        .into_iter()
        .filter(|l| l.plan().is_some())
        .filter_map(|l| Some((l.account_id.clone()?, l.plan()?.linked_schedule_id.clone())))
        .filter(|(id, _)| budget.accounts.iter().any(|a| &a.id == id && !a.archived))
        .collect();
    if planned.is_empty() {
        return Ok(None);
    }
    let month = today.get(..7).unwrap_or(today);
    let summary = engine::calculate_in(budget, month, &crate::calendar::CalculationContext::new(month, today)?)?;
    let name = |id: &str| budget.accounts.iter().find(|a| a.id == id).map_or(String::new(), |a| a.name.clone());
    let step = |detail, done, action, category_id| Step {
        id: "loans",
        title: tr("Check your loan payments"),
        detail,
        done,
        action,
        other: None,
        account_id: None,
        category_id,
    };

    let hidden = |id: &str| budget.categories.iter().any(|c| c.id == id && c.hidden());
    let short: Vec<_> = summary
        .categories
        .iter()
        .filter(|c| !hidden(&c.id))
        .filter_map(|c| c.effective_target.as_ref().filter(|e| e.unmet_required > 0).map(|e| (c, e)))
        .collect();
    if let Some((first, e)) = short.first() {
        let total: i64 = short.iter().map(|(_, e)| e.unmet_required).sum();
        let category = budget.categories.iter().find(|c| c.id == first.id).map_or("", |c| c.name.as_str());
        let detail = match short.len() {
            1 if e.overdue => t!("A minimum payment is past due, and {category} needs {amount} more for it.", category = category, amount = "{amount}"),
            1 => t!("{category} needs {amount} more for a loan's minimum or scheduled payment.", category = category, amount = "{amount}"),
            count => t!("{count|# loan category needs|# loan categories need} {amount} more for minimums and scheduled payments.", count, amount = "{amount}"),
        };
        return Ok(Some(step(Phrase::new(detail).amounts(vec![total]), false, Some(action("fund", tr("Assign"))), Some(first.id.clone()))));
    }

    let look: Vec<_> = planned
        .iter()
        .filter(|(id, _)| match crate::loan_timeline::for_loan(budget, id, today) {
            Ok(t) => !t.reviews.is_empty() || !t.repairs.is_empty(),
            Err(why) => why == crate::loan_timeline::Unavailable::NeedsRepair,
        })
        .collect();
    if let Some((id, _)) = look.first() {
        let detail = match look.len() {
            1 => t!("{account} has a payment or charge that needs a look.", account = name(id)),
            count => t!("{count|# loan has|# loans have} a payment or charge that needs a look.", count),
        };
        return Ok(Some(step(Phrase::new(detail), false, None, None)));
    }

    // Paid off, with its transfer still running: Confirm paid off stops it.
    let running = |schedule: &Option<String>| {
        let Some(schedule) = schedule else { return false };
        crate::schedules::read(budget).unwrap_or_default().iter().any(|s| &s.id == schedule && !s.paused)
    };
    let freed = planned.iter().find(|(id, schedule)| {
        crate::loan_timeline::for_loan(budget, id, today).is_ok_and(|t| t.balance <= 0) && running(schedule)
    });
    if let Some((id, _)) = freed {
        let detail = t!("{account} is paid off. Confirm paid off on it to stop its transfers, and its payment is free for something else.", account = name(id));
        return Ok(Some(step(Phrase::new(detail), false, None, None)));
    }
    Ok(Some(step(Phrase::new(t!("Every loan payment is covered.")), true, None, None)))
}

/// "Groceries has 75.80 left for the 9 days left this month": of the categories with money left,
/// the one spent from most this month.
fn closing(budget: &Budget, summary: &crate::domain::Summary, today: &str) -> Phrase {
    let spending = |id: &str| budget.categories.iter().find(|c| c.id == id && c.payment_account().is_none() && !c.hidden());
    let most = summary.categories.iter().filter(|c| c.activity < 0 && c.available > 0).filter_map(|c| Some((spending(&c.id)?, c))).min_by_key(|(_, c)| c.activity);
    let left = NaiveDate::parse_from_str(today, "%Y-%m-%d").ok().and_then(|d| {
        let next = d.with_day(1)?.checked_add_months(chrono::Months::new(1))?;
        Some((next - Days::new(1) - d).num_days() + 1)
    });
    match (most, left) {
        (Some((category, row)), Some(days)) if row.available > 0 => Phrase::new(t!(
            "{category} has {amount} left for the {days|# day|# days} left this month.",
            category = category.name,
            amount = "{amount}",
            days
        ))
        .amounts(vec![row.available]),
        _ => Phrase::new(t!("That's it for this week.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Assignment, Split, Transaction};
    use crate::test_support::{purchase, sample};

    const TODAY: &str = "2026-10-20";

    fn ticks(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }
    fn done(b: &Budget, ids: &[&str]) -> Vec<&'static str> {
        journey(b, TODAY, &ticks(ids)).unwrap().unwrap().milestones.into_iter().filter(|m| m.done).map(|m| m.id).collect()
    }
    fn spend_on(b: &mut Budget, date: &str) {
        let mut p = purchase();
        p.id = format!("on-{date}");
        p.date = date.into();
        p.account_id = "cash".into();
        p.amount = -1_000;
        p.splits[0].amount = -1_000;
        b.transactions.push(p);
    }

    /// The plan's car loan (loan_records::tests): 12,000.00 at 6%, a 350.00 minimum due on the
    /// 20th from January 2027, and a 450.00 plan funded from Auto.
    fn car(assigned_in_january: i64) -> Budget {
        let mut b = crate::loan_records::tests::planned(crate::loan_records::tests::plan());
        b.assignments.push(Assignment { extra: Default::default(), month: "2027-01".into(), category_id: "auto".into(), amount: assigned_in_january });
        b
    }
    fn loans_step(b: &Budget, today: &str) -> Option<Step> {
        checkin(b, today).unwrap().steps.into_iter().find(|s| s.id == "loans")
    }

    #[test]
    fn a_budget_without_a_payoff_plan_keeps_its_five_steps() {
        let ids: Vec<_> = checkin(&sample(), TODAY).unwrap().steps.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["spending", "categorize", "reconcile", "cover", "assign"]);
        // Loan details alone, with no plan, ask for nothing either.
        assert!(loans_step(&crate::loan_records::tests::car_budget(), "2027-01-10").is_none());
    }

    #[test]
    fn the_check_in_asks_for_an_unmet_minimum_before_assigning() {
        // X14: January's minimum missed with 200 assigned. By February 5 it's past due.
        let b = car(20_000);
        let ids: Vec<_> = checkin(&b, "2027-02-05").unwrap().steps.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["spending", "categorize", "reconcile", "cover", "loans", "assign"]);
        let step = loans_step(&b, "2027-02-05").unwrap();
        assert!(!step.done);
        assert!(step.detail.text.starts_with("A minimum payment is past due"), "{}", step.detail.text);
        // 350 unpaid + February's 350, less the 200 held: only required amounts, never the extra.
        assert_eq!(step.detail.amounts, vec![50_000]);
        assert_eq!((step.action.map(|a| a.kind), step.category_id.as_deref()), (Some("fund"), Some("auto")));
        // Covered in January, before its due day: nothing to do.
        let covered = loans_step(&car(45_000), "2027-01-10").unwrap();
        assert!(covered.done && covered.action.is_none(), "{covered:?}");
        // Only the minimum covered: the optional extra isn't asked for here.
        assert!(loans_step(&car(35_000), "2027-01-10").unwrap().done);
    }

    #[test]
    fn a_payment_that_needs_a_look_or_a_loan_paid_off_with_its_transfer_running() {
        let mut b = car(45_000);
        // A 450 paid two days before the January 20 due date, with no interest saved for it yet:
        // the loan's Needs a look offers Add estimate (a repair), and the check-in says so.
        b.transactions.push(crate::loan_records::tests::transfer("early", "2027-01-18", 45_000));
        let repairs = crate::loan_timeline::for_loan(&b, "car", "2027-01-19").unwrap().repairs;
        assert!(matches!(repairs.as_slice(), [crate::loan_timeline::Repair::MissingCharge { .. }]), "{repairs:?}");
        let step = loans_step(&b, "2027-01-19").unwrap();
        assert_eq!(step.detail.text, "Car loan has a payment or charge that needs a look.");
        assert!(!step.done && step.action.is_none());
        // Paid off by one big transfer while its linked transfer still runs.
        let mut paid = crate::loan_records::tests::planned({
            let mut p = crate::loan_records::tests::plan();
            p["linkedScheduleId"] = serde_json::json!("car-transfer");
            p["firstScheduleDate"] = serde_json::json!("2027-01-18");
            p
        });
        paid.extra.insert("schedules".into(), serde_json::json!([{
            "id": "car-transfer", "nextDate": "2027-01-18", "anchorDate": "2027-01-18", "frequency": "monthly", "paused": false,
            "transaction": crate::loan_records::tests::transfer("template", "2027-01-18", 45_000)
        }]));
        paid.transactions.push(crate::loan_records::tests::transfer("big", "2026-12-10", 1_250_000));
        let step = loans_step(&paid, "2026-12-17").unwrap();
        assert!(step.detail.text.contains("is paid off"), "{step:?}");
        assert!(!step.done);
        // Confirmed: the transfer pauses, and the step is done.
        let confirmed = crate::loan_writes::confirm_payoff(paid, &serde_json::json!({"loanAccountId": "car", "asOfDate": "2026-12-17"})).unwrap();
        assert!(loans_step(&confirmed, "2026-12-17").unwrap().done);
    }

    #[test]
    fn milestones_follow_the_budget_and_the_apps_ticks() {
        let mut b = sample();
        assert_eq!(done(&b, &[]), Vec::<&str>::new());
        assert_eq!(done(&b, &["accounts", "moved"]), ["accounts", "bent"]);
        // Everything assigned.
        let ready = engine::calculate(&b, "2026-10").unwrap().ready_to_assign;
        b.assignments[0].amount += ready;
        assert!(done(&b, &[]).contains(&"assigned"));
        // Three days of spending within a week.
        for day in ["2026-10-02", "2026-10-05", "2026-10-07"] {
            spend_on(&mut b, day);
        }
        assert!(done(&b, &[]).contains(&"spending"));
        // A second month with money this one had left: 100 taken back, then given to November.
        b.assignments[0].amount -= 100;
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "food".into(), amount: 100 });
        let journey = journey(&b, TODAY, &ticks(&["accounts", "moved"])).unwrap().unwrap();
        assert!(journey.milestones.iter().all(|m| m.done));
        let summary = journey.summary.unwrap();
        assert_eq!(summary.months, ["2026-10", "2026-11"]);
        assert_eq!(summary.amounts[0], engine::calculate(&b, "2026-10").unwrap().assigned);
    }

    #[test]
    fn money_moved_between_two_categories_bends_the_plan_without_a_tick() {
        let bent = |moves: serde_json::Value| {
            let mut b = sample();
            b.extra.insert("moneyMoves".into(), moves);
            done(&b, &[]).contains(&"bent")
        };
        // Taken from one category and given to another, however it was moved and on any device.
        assert!(bent(serde_json::json!([{"kind": "move", "month": "2026-10", "changes": [{"categoryId": "fun", "amount": -4000}, {"categoryId": "food", "amount": 4000}]}])));
        // A cover from Unassigned, an assign, a quick assign or nothing moved isn't (the app ticks a cover itself).
        assert!(!bent(serde_json::json!([{"kind": "move", "month": "2026-10", "changes": [{"categoryId": "food", "amount": 4000}]},
            {"kind": "assign", "month": "2026-10", "changes": [{"categoryId": "fun", "amount": -500}]}])));
        assert!(!bent(serde_json::json!([{"kind": "quickAssign", "month": "2026-10", "changes": [{"categoryId": "a", "amount": -100}, {"categoryId": "b", "amount": 100}]}])));
        assert!(!bent(serde_json::json!([])));
        let reply = serde_json::to_value(journey(&{
            let mut b = sample();
            b.extra.insert("moneyMoves".into(), serde_json::json!([{"kind": "move", "month": "2026-10", "changes": [{"categoryId": "fun", "amount": -4000}, {"categoryId": "food", "amount": 4000}]}]));
            b
        }, TODAY, &[]).unwrap()).unwrap();
        let bent = reply["milestones"].as_array().unwrap().iter().find(|m| m["id"] == "bent").unwrap();
        assert_eq!(bent["done"], true);
    }

    #[test]
    fn one_purchase_added_gets_spending_in() {
        let mut b = sample();
        assert!(!done(&b, &[]).contains(&"spending"));
        // What posts itself from a schedule isn't the person bringing anything in.
        let mut scheduled = purchase();
        scheduled.id = "scheduled:rent:2026-10-01".into();
        scheduled.account_id = "cash".into();
        b.transactions.push(scheduled);
        assert!(!done(&b, &[]).contains(&"spending"));
        spend_on(&mut b, "2026-10-19");
        assert!(done(&b, &[]).contains(&"spending"), "Add a transaction is the milestone's button: one purchase ticks it");
        let mut imported = sample();
        let mut p = purchase();
        p.extra.insert("bankImportIds".into(), serde_json::json!(["x"]));
        imported.transactions.push(p);
        assert!(done(&imported, &[]).contains(&"spending"));
    }

    #[test]
    fn next_month_assigned_with_money_this_month_doesnt_have_isnt_ahead() {
        let mut b = sample();
        let ready = engine::calculate(&b, "2026-10").unwrap().ready_to_assign;
        b.assignments[0].amount += ready;
        b.assignments.push(Assignment { extra: Default::default(), month: "2026-11".into(), category_id: "food".into(), amount: 100 });
        assert!(!done(&b, &[]).contains(&"second"), "November is 100 short");
    }

    #[test]
    fn milestones_the_app_kept_stay_done_and_bring_the_summary() {
        let b = sample();
        assert!(engine::calculate(&b, "2026-10").unwrap().ready_to_assign > 0, "the rules alone don't say every milestone is done");
        // The app saw each done and keeps them: all five, and the summary with them.
        let all = ["accounts", "assigned", "spending", "moved", "second"];
        let journey = journey(&b, TODAY, &ticks(&all)).unwrap().unwrap();
        assert!(journey.milestones.iter().all(|m| m.done));
        // Still October: what it says is so far, not over.
        assert!(journey.summary.unwrap().text.starts_with("So far in {month}"));
        // In November, October is over.
        let later = super::journey(&b, "2026-11-03", &ticks(&all)).unwrap().unwrap().summary.unwrap();
        assert!(later.text.starts_with("In {month} you planned"), "{}", later.text);
        // The three add up, spending with no category included.
        let mut loose = b.clone();
        let mut none = purchase();
        none.id = "no-category".into();
        none.account_id = "cash".into();
        none.splits = vec![Split { extra: Default::default(), category_id: None, amount: -5_000 }];
        none.amount = -5_000;
        loose.transactions.push(none);
        let s = super::journey(&loose, TODAY, &ticks(&all)).unwrap().unwrap().summary.unwrap();
        assert_eq!(s.amounts[0] - s.amounts[1], s.amounts[2], "{:?}", s.amounts);
        let with = engine::calculate(&loose, "2026-10").unwrap();
        assert!(with.uncategorized < 0 && s.amounts[1] >= -with.uncategorized);
    }

    #[test]
    fn imported_spending_waiting_for_a_category_isnt_red_to_cover() {
        let mut b = sample();
        b.categories.push(crate::domain::Category {
            id: "uncategorized".into(),
            name: "Uncategorized".into(),
            group: "Needs review".into(),
            ..b.categories[0].clone()
        });
        let mut imported = purchase();
        imported.id = "imported".into();
        imported.account_id = "cash".into();
        imported.splits[0].category_id = Some("uncategorized".into());
        b.transactions.push(imported);
        let c = checkin(&b, TODAY).unwrap();
        let step = |id: &str| c.steps.iter().find(|s| s.id == id).unwrap().clone();
        assert!(!step("categorize").done);
        assert!(step("cover").done, "it's the categorize step's: {:?}", step("cover").detail.text);
    }

    #[test]
    fn no_journey_on_a_budget_with_history() {
        let mut b = sample();
        b.assignments.push(Assignment { extra: Default::default(), month: "2025-01".into(), category_id: "food".into(), amount: 100 });
        assert!(journey(&b, TODAY, &[]).unwrap().is_none());
    }

    #[test]
    fn the_checkin_says_what_each_step_has_to_do() {
        let mut b = sample();
        spend_on(&mut b, "2026-10-17");
        let mut none = purchase();
        none.id = "no-category".into();
        none.account_id = "cash".into();
        none.splits = vec![Split { extra: Default::default(), category_id: None, amount: -5_000 }];
        b.transactions.push(none);
        let c = checkin(&b, TODAY).unwrap();
        let step = |id: &str| c.steps.iter().find(|s| s.id == id).unwrap().clone();
        assert_eq!(step("spending").detail.text, "Last entry 3 days ago.");
        assert_eq!(step("categorize").detail.text, "1 transaction needs a category.");
        assert!(!step("categorize").done);
        // The fixture's purchases are cleared, and none has been reconciled.
        assert!(!step("reconcile").done);
        assert!(step("cover").done);
        assert_eq!(step("assign").detail.amounts.len(), 1);
        // Groceries… here Food, spent from most, has money left for the 12 days to the 31st.
        assert_eq!(c.closing.text, "Food has {amount} left for the 12 days left this month.");
        // A category spent to nothing isn't the one to name.
        let mut gone = b.clone();
        let mut rent = purchase();
        rent.id = "rent".into();
        rent.account_id = "cash".into();
        rent.amount = -19_000;
        rent.splits[0].amount = -19_000;
        gone.transactions.push(rent);
        let food_left = engine::calculate(&gone, "2026-10").unwrap().categories.into_iter().find(|c| c.id == "food").unwrap().available;
        assert_eq!(food_left, 0, "Food is spent to nothing");
        assert_eq!(checkin(&gone, TODAY).unwrap().closing.text, "That's it for this week.");
    }

    #[test]
    fn bringing_in_spending_is_done_for_a_day_after_something_is_added() {
        let mut b = sample();
        spend_on(&mut b, "2026-10-17");
        let step = |b: &Budget| checkin(b, TODAY).unwrap().steps.into_iter().find(|s| s.id == "spending").unwrap();
        assert!(!step(&b).done, "last entered three days ago");
        // A receipt from Saturday, added today: brought in now.
        let mut late = purchase();
        late.id = "late".into();
        late.account_id = "cash".into();
        late.date = "2026-10-17".into();
        late.set_created_at("2026-10-20T08:30:00.000Z");
        b.transactions.push(late);
        assert!(step(&b).done);
        assert_eq!(step(&b).detail.text, "Last entry today.");
        // Added yesterday (UTC can be a day behind the person's evening) still counts; two days doesn't.
        b.transactions.last_mut().unwrap().set_created_at("2026-10-19T21:00:00.000Z");
        assert!(step(&b).done);
        b.transactions.last_mut().unwrap().set_created_at("2026-10-18T09:00:00.000Z");
        assert!(!step(&b).done);
        // UTC is a day either side of the person's day near midnight. West of UTC, an evening
        // entry is stamped tomorrow; east of it, one just after midnight, dated today, yesterday.
        let mut west = purchase();
        west.id = "west".into();
        west.account_id = "cash".into();
        west.date = "2026-10-20".into();
        west.set_created_at("2026-10-21T01:00:00.000Z");
        let mut east = west.clone();
        east.id = "east".into();
        east.set_created_at("2026-10-19T21:02:00.000Z");
        for entry in [west, east] {
            let mut only = b.clone();
            only.transactions.retain(|t| t.id != "late");
            only.transactions.push(entry);
            assert!(step(&only).done);
            assert_eq!(step(&only).detail.text, "Last entry today.");
        }
        // A schedule posting itself today isn't spending brought in.
        let mut posted = purchase();
        posted.id = "scheduled:rent:2026-10-20".into();
        posted.account_id = "cash".into();
        posted.set_created_at("2026-10-20T00:00:01.000Z");
        b.transactions.push(posted);
        assert!(!step(&b).done);
    }

    #[test]
    fn with_nothing_cleared_there_is_nothing_to_check() {
        let c = checkin(&sample(), TODAY).unwrap();
        let reconcile = c.steps.iter().find(|s| s.id == "reconcile").unwrap();
        assert!(reconcile.done);
        assert_eq!(reconcile.detail.text, "Nothing is marked cleared yet, so there's nothing to check.");
    }

    #[test]
    fn an_account_never_checked_is_asked_about() {
        let mut b = sample();
        let mut t = Transaction { status: Cleared::Cleared, ..purchase() };
        t.account_id = "cash".into();
        b.transactions.push(t);
        let c = checkin(&b, TODAY).unwrap();
        let reconcile = c.steps.iter().find(|s| s.id == "reconcile").unwrap();
        assert!(!reconcile.done);
        assert_eq!(reconcile.account_id.as_deref(), Some("cash"));
        assert_eq!(reconcile.detail.text, "Cash hasn't been checked against your bank yet.");
    }
}
