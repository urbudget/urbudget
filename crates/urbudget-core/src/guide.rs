//! What the apps teach someone new to envelope budgeting (docs/plans/learn-the-method.md): the
//! method in five cards, and the one tip a new budget is at right now. The apps draw both; what
//! they say and when lives here, so desktop, iPhone and Android teach the same thing.
//!
//! Text is in the language in use. Names from the budget are filled in here; `{amount}` and
//! `{month}` are left in for each app to fill in its own money and month formats.
use chrono::{Months, NaiveDate};
use serde::Serialize;

use crate::domain::{AccountKind, Budget};
use crate::engine;
use crate::i18n::tr;
use crate::ledger::{self, Flow};
use crate::t;

/// How many months, counting this one, a budget's first activity can be back and the budget
/// still gets tips.
const NEW_FOR_MONTHS: u32 = 3;
/// How far back money counts as just arrived, for the `income` tip.
const INCOME_DAYS: u64 = 14;
/// The credit-card part of urbudget.app's guide, which the `card` tip opens: the apps' own copy
/// of the guide, the one page every app may open (no checkout or account links, and no other
/// platforms named).
pub const CARD_GUIDE: &str = "/getting-started/app/#credit-cards";

/// One card of the method: a title, a sentence or two, and a small example to draw.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonCard {
    pub id: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub rows: Vec<ExampleRow>,
    /// The line under the rows that sums them up, when the card has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<ExampleRow>,
}

/// A line of a card's example. Amounts are cents in whatever currency the app shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleRow {
    pub label: &'static str,
    pub amount: i64,
    /// What it was before a change the card shows, drawn as "before → amount".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    /// "positive" (fine, or money arriving), "negative" (overspent) or "attention" (waiting
    /// for a job); none for plain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<&'static str>,
}

fn row(label: &'static str, amount: i64) -> ExampleRow {
    ExampleRow { label, amount, before: None, tone: None }
}
fn toned(label: &'static str, amount: i64, tone: &'static str) -> ExampleRow {
    ExampleRow { tone: Some(tone), ..row(label, amount) }
}
fn moved(label: &'static str, before: i64, amount: i64, tone: Option<&'static str>) -> ExampleRow {
    ExampleRow { before: Some(before), tone, ..row(label, amount) }
}

/// The method in five cards, with one small budget (1,000 in two accounts) running through them.
pub fn lesson() -> Vec<LessonCard> {
    vec![
        LessonCard {
            id: "have",
            title: tr("Budget the money you have"),
            text: tr("Start with what's in your accounts today, not what you expect to earn later. That's the money you plan with."),
            rows: vec![row(tr("Checking"), 80_000), row(tr("Savings"), 20_000)],
            total: Some(toned(tr("You have"), 100_000, "positive")),
        },
        LessonCard {
            id: "jobs",
            title: tr("Give all of it a job"),
            text: tr("Put it into categories until nothing is left over. Unassigned shows what doesn't have a job yet: aim for 0."),
            rows: vec![row(tr("Rent"), 50_000), row(tr("Groceries"), 30_000), row(tr("Fun"), 15_000), row(tr("Car insurance"), 5_000)],
            total: Some(toned(tr("Unassigned"), 0, "positive")),
        },
        LessonCard {
            id: "bend",
            title: tr("Spend, and move money when you need to"),
            text: tr("Each purchase comes out of its category. When one goes red, move money over from another. Changing the plan is part of the plan."),
            rows: vec![moved(tr("Groceries"), -4_000, 0, Some("positive")), moved(tr("Fun"), 15_000, 11_000, None)],
            total: Some(toned(tr("Unassigned"), 0, "positive")),
        },
        LessonCard {
            id: "ahead",
            title: tr("Get ready for big bills"),
            text: tr("A bill that comes once a year, like car insurance, is a little each month. Set that aside monthly, and the money is there when the bill comes."),
            rows: vec![row(tr("Each month"), 5_000), row(tr("In 12 months"), 60_000)],
            total: Some(toned(tr("Car insurance, paid"), 60_000, "positive")),
        },
        LessonCard {
            id: "again",
            title: tr("When money comes in, do it again"),
            text: tr("New money lands in Unassigned. Give it jobs, starting with what's due soonest. Whatever is left in a category stays there for next month."),
            rows: vec![toned(tr("Pay"), 120_000, "positive")],
            total: Some(toned(tr("Unassigned"), 120_000, "attention")),
        },
    ]
}

/// What a tip's button does. The apps map each kind to their own flow.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TipAction {
    /// "lesson", "tour", "cover", "assign", "guide" or "done".
    pub kind: &'static str,
    pub label: &'static str,
}

/// The one tip a budget is at.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tip {
    /// Which tip: "welcome", "overspent", "newMonth", "income", "card" or "allAssigned". Kept as
    /// seen by this id.
    pub id: &'static str,
    pub title: &'static str,
    /// The sentence, with `{amount}` and `{month}` for the app to fill in where they appear.
    pub text: String,
    pub action: TipAction,
    /// A second, quieter way on (the welcome tip's tour).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<TipAction>,
    /// The amount `{amount}` stands for, in cents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// The category the action is about (the overspent one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// The site path the `guide` action opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<&'static str>,
}

fn action(kind: &'static str, label: &'static str) -> TipAction {
    TipAction { kind, label }
}

fn month_of(date: &str) -> &str {
    date.get(..7).unwrap_or(date)
}

fn first_of(month: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

/// Whether a budget is new enough for tips: its first transaction or assignment is in this
/// month or the two before it, or it has neither. One brought over with history never is.
pub fn is_new(budget: &Budget, today: &str) -> bool {
    let first = budget
        .transactions
        .iter()
        .map(|t| month_of(&t.date))
        .chain(budget.assignments.iter().filter(|a| a.amount != 0).map(|a| a.month.as_str()))
        .min();
    let Some(first) = first else { return true };
    let (Some(first), Some(now)) = (first_of(first), first_of(month_of(today))) else { return false };
    now.checked_sub_months(Months::new(NEW_FOR_MONTHS - 1)).is_some_and(|start| first >= start)
}

/// The first tip in order that `budget` is at in `month` (today's) and that isn't in `seen`;
/// none on a budget that isn't new, or that has no accounts yet (setup has that page).
pub fn tip(budget: &Budget, month: &str, today: &str, seen: &[String]) -> Result<Option<Tip>, String> {
    let open = |id: &str| !seen.iter().any(|s| s == id);
    if !budget.accounts.iter().any(|a| !a.archived && a.on_budget()) || !is_new(budget, today) {
        return Ok(None);
    }
    if open("welcome") {
        return Ok(Some(Tip {
            id: "welcome",
            title: tr("New to envelope budgeting?"),
            text: t!("Learn the method in a minute, or take a look around this page."),
            action: action("lesson", tr("How it works")),
            other: Some(action("tour", tr("Show me around"))),
            amount: None,
            category_id: None,
            path: None,
        }));
    }
    let summary = engine::calculate(budget, month)?;
    let assigned_now = budget.assignments.iter().any(|a| a.month == month && a.amount != 0);
    let plain = |id, title, text: String, action, amount| Tip { id, title, text, action, other: None, amount, category_id: None, path: None };

    if open("overspent") {
        // The first in the budget's own order, as the page lists them.
        let over = budget.categories.iter().filter(|c| !hidden(c)).find_map(|c| {
            let row = summary.categories.iter().find(|s| s.id == c.id)?;
            (row.available < 0).then(|| (c, -row.available))
        });
        if let Some((category, amount)) = over {
            return Ok(Some(Tip {
                category_id: Some(category.id.clone()),
                ..plain(
                    "overspent",
                    tr("Overspending happens"),
                    t!("{category} is {amount} over. Move money from a category that has some left: changing the plan is part of the plan.",
                        category = category.name, amount = "{amount}"),
                    action("cover", tr("Cover it")),
                    Some(amount),
                )
            }));
        }
    }
    if open("newMonth") && !assigned_now && budget.assignments.iter().any(|a| a.amount != 0 && a.month.as_str() < month) {
        return Ok(Some(plain(
            "newMonth",
            tr("A new month"),
            t!("It's {month}. What was left in each category came with you. Now give this month's money its jobs.", month = "{month}"),
            action("assign", tr("Assign")),
            None,
        )));
    }
    if open("income") && summary.ready_to_assign > 0 && budget.assignments.iter().any(|a| a.amount != 0) && income_lately(budget, today) {
        return Ok(Some(plain(
            "income",
            tr("New money"),
            t!("{amount} is waiting for a job. Give it one before you spend it, starting with what's due soonest.", amount = "{amount}"),
            action("assign", tr("Assign")),
            Some(summary.ready_to_assign),
        )));
    }
    if open("card") {
        if let Some(card) = card_purchase(budget, month) {
            return Ok(Some(Tip {
                path: Some(CARD_GUIDE),
                ..plain(
                    "card",
                    tr("Paying by card"),
                    t!("When you pay by card, the money for it moves from the category to {card}, so it's ready when the bill comes.", card = card),
                    action("guide", tr("How cards work")),
                    None,
                )
            }));
        }
    }
    if open("allAssigned") && summary.ready_to_assign == 0 && assigned_now {
        return Ok(Some(plain(
            "allAssigned",
            tr("All of your money has a job"),
            t!("That's a budget. From here, spend from your categories, and give new money a job when it comes in."),
            action("done", tr("Got it")),
            None,
        )));
    }
    Ok(None)
}

fn hidden(category: &crate::domain::Category) -> bool {
    category.extra.get("hidden").and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// Whether money came into the budget (income to Unassigned) in the last two weeks.
fn income_lately(budget: &Budget, today: &str) -> bool {
    let Ok(now) = NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return false };
    let from = (now - chrono::Days::new(INCOME_DAYS)).to_string();
    let budgeted = |id: &str| budget.accounts.iter().any(|a| a.id == id && a.on_budget());
    budget.transactions.iter().any(|t| {
        t.date.as_str() > from.as_str()
            && t.date.as_str() <= today
            && t.transfer_account_id.is_none()
            && budgeted(&t.account_id)
            && t.splits.iter().any(|s| s.amount > 0 && ledger::classify(t, s, s.amount) == Flow::Income)
    })
}

/// The payment category's name for a card that was spent on, by category, this month.
fn card_purchase(budget: &Budget, month: &str) -> Option<String> {
    budget.transactions.iter().filter(|t| month_of(&t.date) == month && t.transfer_account_id.is_none()).find_map(|t| {
        budget.accounts.iter().find(|a| a.id == t.account_id && a.kind == AccountKind::Credit)?;
        let spent = t.splits.iter().any(|s| {
            s.amount < 0
                && s.category_id.as_deref().is_some_and(|id| budget.categories.iter().any(|c| c.id == id && c.payment_account().is_none()))
        });
        let payment = budget.categories.iter().find(|c| c.payment_account() == Some(t.account_id.as_str()))?;
        spent.then(|| payment.name.clone())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Assignment, Split};
    use crate::test_support::{purchase, sample};

    const TODAY: &str = "2026-10-20";
    const MONTH: &str = "2026-10";

    fn seen(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| (*s).to_owned()).collect()
    }
    fn tip_id(budget: &Budget, seen_ids: &[&str]) -> Option<&'static str> {
        tip(budget, MONTH, TODAY, &seen(seen_ids)).unwrap().map(|t| t.id)
    }
    fn assign(budget: &mut Budget, month: &str, category: &str, amount: i64) {
        budget.assignments.retain(|a| !(a.month == month && a.category_id == category));
        budget.assignments.push(Assignment { extra: Default::default(), month: month.into(), category_id: category.into(), amount });
    }
    fn income(date: &str, amount: i64) -> crate::domain::Transaction {
        let mut t = purchase();
        t.id = format!("pay-{date}");
        t.date = date.into();
        t.account_id = "cash".into();
        t.amount = amount;
        t.splits = vec![Split { extra: Default::default(), category_id: None, amount }];
        t
    }

    #[test]
    fn the_lesson_has_five_cards_and_each_example_adds_up() {
        let cards = lesson();
        assert_eq!(cards.iter().map(|c| c.id).collect::<Vec<_>>(), ["have", "jobs", "bend", "ahead", "again"]);
        // What the first card has is what the second gives jobs to, to the cent.
        let have = cards[0].rows.iter().map(|r| r.amount).sum::<i64>();
        assert_eq!(Some(have), cards[0].total.as_ref().map(|r| r.amount));
        assert_eq!(have, cards[1].rows.iter().map(|r| r.amount).sum::<i64>());
        // Money moved, not made: the third card's changes cancel out.
        let change: i64 = cards[2].rows.iter().map(|r| r.amount - r.before.unwrap_or(r.amount)).sum();
        assert_eq!(change, 0);
        // Twelve months of the monthly amount is the bill.
        assert_eq!(cards[3].rows[0].amount * 12, cards[3].rows[1].amount);
    }

    #[test]
    fn a_budget_is_new_for_three_months_from_its_first_activity() {
        let mut b = sample();
        b.assignments.clear();
        assert!(is_new(&b, TODAY), "nothing in it yet");
        assign(&mut b, "2026-08", "food", 100);
        assert!(is_new(&b, TODAY), "August is within three months of October");
        assign(&mut b, "2026-07", "food", 100);
        assert!(!is_new(&b, TODAY), "July is a fourth month back");
        let mut imported = sample();
        let mut old = purchase();
        old.date = "2019-03-02".into();
        imported.transactions.push(old);
        assert!(!is_new(&imported, TODAY), "years of history");
    }

    #[test]
    fn no_tips_without_accounts_or_on_an_old_budget() {
        let mut b = sample();
        b.accounts.clear();
        assert_eq!(tip_id(&b, &[]), None);
        let mut old = sample();
        assign(&mut old, "2025-01", "food", 100);
        assert_eq!(tip_id(&old, &[]), None);
    }

    #[test]
    fn welcome_comes_first_and_offers_the_tour_too() {
        let b = sample();
        let t = tip(&b, MONTH, TODAY, &[]).unwrap().unwrap();
        assert_eq!(t.id, "welcome");
        assert_eq!(t.action.kind, "lesson");
        assert_eq!(t.other.map(|o| o.kind), Some("tour"));
    }

    #[test]
    fn overspending_names_the_category_and_how_much() {
        let mut b = sample();
        let mut p = purchase();
        p.account_id = "cash".into();
        p.amount = -25_000; // Food has 20,000.
        p.splits[0].amount = -25_000;
        b.transactions.push(p);
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome"])).unwrap().unwrap();
        assert_eq!(t.id, "overspent");
        assert_eq!(t.amount, Some(5_000));
        assert_eq!(t.category_id.as_deref(), Some("food"));
        assert!(t.text.starts_with("Food is {amount} over."), "{}", t.text);
        // Covered, it moves on.
        assign(&mut b, MONTH, "food", 25_000);
        assert_ne!(tip_id(&b, &["welcome"]), Some("overspent"));
    }

    #[test]
    fn a_new_month_with_nothing_assigned() {
        let mut b = sample();
        b.assignments = vec![];
        assign(&mut b, "2026-09", "food", 20_000);
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome"])).unwrap().unwrap();
        assert_eq!(t.id, "newMonth");
        assert!(t.text.contains("{month}"));
        // Not before anything was ever assigned.
        b.assignments.clear();
        assert_ne!(tip_id(&b, &["welcome"]), Some("newMonth"));
    }

    #[test]
    fn money_that_came_in_lately_and_waits_for_a_job() {
        let mut b = sample();
        b.transactions.push(income("2026-10-15", 50_000));
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome"])).unwrap().unwrap();
        assert_eq!(t.id, "income");
        assert_eq!(t.amount, Some(engine::calculate(&b, MONTH).unwrap().ready_to_assign));
        // Money from a month ago isn't news.
        let mut late = sample();
        late.transactions.push(income("2026-09-20", 50_000));
        assert_ne!(tip_id(&late, &["welcome"]), Some("income"));
    }

    #[test]
    fn a_card_purchase_names_the_payment_category() {
        let mut b = sample();
        assign(&mut b, MONTH, "food", 100_000 - 10_000); // All of the cash has a job.
        b.transactions.push(purchase()); // 50.00 of Food on the card.
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome", "overspent", "income"])).unwrap().unwrap();
        assert_eq!(t.id, "card");
        assert!(t.text.contains("Card payment"), "{}", t.text);
        assert_eq!(t.path, Some(CARD_GUIDE));
    }

    #[test]
    fn all_assigned_when_unassigned_is_zero() {
        let mut b = sample();
        // Cash 1,000.00; the card's 100.00 owed isn't money to assign.
        let ready = engine::calculate(&b, MONTH).unwrap().ready_to_assign;
        assign(&mut b, MONTH, "food", 20_000 + ready);
        assert_eq!(engine::calculate(&b, MONTH).unwrap().ready_to_assign, 0);
        assert_eq!(tip_id(&b, &["welcome"]), Some("allAssigned"));
        // Each shows once.
        assert_eq!(tip_id(&b, &["welcome", "allAssigned"]), None);
    }
}
