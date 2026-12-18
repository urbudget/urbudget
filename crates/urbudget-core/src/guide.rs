//! What the apps teach someone new to envelope budgeting (docs/plans/learn-the-method.md and
//! learn-the-method-2.md): the method in five cards, the tip a budget is at right now, and
//! Learn's lessons, explanations, practice, first month and weekly check-in in the modules
//! below. The apps draw all of it; what it says and when lives here, so desktop, iPhone and
//! Android teach the same thing.
//!
//! Text is in the language in use. Names from the budget are filled in here; amounts and months
//! are left as placeholders for each app to fill in its own money and month formats (`Phrase`).
use chrono::{Months, NaiveDate};
use serde::Serialize;

use crate::domain::{AccountKind, Budget, Cleared};

pub mod content;
pub mod explain;
pub mod journey;
pub mod practice;
use crate::engine;
use crate::i18n::tr;
use crate::ledger::{self, Flow};
use crate::t;

/// How many months, counting this one, a budget's first activity can be back and the budget
/// still gets tips.
const NEW_FOR_MONTHS: u32 = 3;
/// How far back money counts as just arrived, for the `income` tip, and something counts as just
/// happened for the tips about the method's surprises.
const RECENT_DAYS: u64 = 14;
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

/// A sentence with amounts and months for the app to fill in, in its own money and month
/// formats: `{amount}`, `{amount2}` and `{amount3}` stand for `amounts[0..3]` (cents), and
/// `{month}` and `{month2}` for `months[0..2]` ("2026-10"). The apps show amounts in bold.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phrase {
    pub text: String,
    pub amounts: Vec<i64>,
    pub months: Vec<String>,
}

impl Phrase {
    pub fn new(text: String) -> Phrase {
        Phrase { text, amounts: vec![], months: vec![] }
    }
    pub fn amounts(mut self, amounts: Vec<i64>) -> Phrase {
        self.amounts = amounts;
        self
    }
    pub fn months(mut self, months: Vec<String>) -> Phrase {
        self.months = months;
        self
    }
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
            // A total is the sum of the rows above it: here, all of the 1,000.00 the first card had.
            total: Some(toned(tr("All of it has a job"), 100_000, "positive")),
        },
        LessonCard {
            id: "bend",
            title: tr("Spend, and move money when you need to"),
            text: tr("Each purchase comes out of its category. When one goes red, move money over from another. Changing the plan is part of the plan."),
            // What moved, and that Unassigned didn't: a row, not a total, since nothing here adds up to it.
            rows: vec![moved(tr("Groceries"), -4_000, 0, Some("positive")), moved(tr("Fun"), 15_000, 11_000, None), row(tr("Unassigned, unchanged"), 0)],
            total: None,
        },
        LessonCard {
            id: "ahead",
            title: tr("Get ready for big bills"),
            text: tr("A bill that comes once a year, like car insurance, is a little each month. Set that aside monthly, and the money is there when the bill comes."),
            rows: vec![row(tr("Each month"), 5_000), toned(tr("In 12 months"), 60_000, "positive")],
            total: None,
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

/// What a tip's button does. The apps map each kind to their own flow:
/// - "lesson": How it works, the method in a minute
/// - "learn": Learn, open at the tip's `lesson`
/// - "tour": the tour of Budget
/// - "cover": cover the tip's overspent category
/// - "assign": Unassigned's way of giving money jobs
/// - "fund": assign to the tip's category
/// - "target": the tip's category's target
/// - "categorize": what needs a category
/// - "reconcile": reconcile the tip's account
/// - "guide": the site page at `path` (the first version's card tip)
/// - "done": nothing more; the tip is seen
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TipAction {
    pub kind: &'static str,
    pub label: &'static str,
}

/// The one tip a budget is at.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tip {
    /// Which tip (see `tip`). Kept as seen by this id.
    pub id: &'static str,
    pub title: &'static str,
    /// The sentence, with placeholders as in `Phrase`: `{amount}`… for `amounts`, and `{month}`
    /// for `months[0]`, or the month shown when there are none.
    pub text: String,
    pub action: TipAction,
    /// A second, quieter way on (the welcome tip's tour).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<TipAction>,
    /// `amounts[0]`, as the first version's apps read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    pub amounts: Vec<i64>,
    pub months: Vec<String>,
    /// The category the action is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// The account the action is about (reconcile).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    /// The lesson a "learn" action opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lesson: Option<&'static str>,
    /// The site path a "guide" action opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<&'static str>,
}

impl Tip {
    fn new(id: &'static str, title: &'static str, text: String, action: TipAction) -> Tip {
        Tip { id, title, text, action, other: None, amount: None, amounts: vec![], months: vec![], category_id: None, account_id: None, lesson: None, path: None }
    }
    fn amounts(mut self, amounts: Vec<i64>) -> Tip {
        self.amount = amounts.first().copied();
        self.amounts = amounts;
        self
    }
    fn months(mut self, months: Vec<String>) -> Tip {
        self.months = months;
        self
    }
    fn category(mut self, id: &str) -> Tip {
        self.category_id = Some(id.to_owned());
        self
    }
    fn lesson(mut self, lesson: &'static str) -> Tip {
        self.lesson = Some(lesson);
        self
    }
}

fn action(kind: &'static str, label: &'static str) -> TipAction {
    TipAction { kind, label }
}

/// A tip that opens a lesson.
fn learn(id: &'static str, title: &'static str, text: String, label: &'static str, lesson: &'static str) -> Tip {
    Tip::new(id, title, text, action("learn", label)).lesson(lesson)
}

fn month_of(date: &str) -> &str {
    date.get(..7).unwrap_or(date)
}

fn first_of(month: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

fn month_after(month: &str, n: u32) -> Option<String> {
    first_of(month)?.checked_add_months(Months::new(n)).map(|d| d.format("%Y-%m").to_string())
}
fn month_before(month: &str) -> Option<String> {
    first_of(month)?.checked_sub_months(Months::new(1)).map(|d| d.format("%Y-%m").to_string())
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

/// How many cleared transactions an account has before the `reconcile` tip suggests checking
/// it against the bank.
const RECONCILE_AFTER: usize = 20;
/// How many transactions waiting for a category before `toCategorize` says so.
const CATEGORIZE_AFTER: usize = 5;
/// How many days before the month ends `monthEnd` comes.
const MONTH_END_DAYS: i64 = 3;

/// The first tip in order that `budget` is at in `month` (today's) and that isn't in `seen`.
///
/// Two kinds. The first version's tips are for beginners, on new budgets only (`is_new`):
/// welcome, overspent, cardDebt, newMonth, income, card and allAssigned. The rest are the
/// method's surprises, shown on any budget, and only when the thing has just happened (in the
/// last two weeks, or this month), so a budget with years in it doesn't get a run of them.
/// None without an account (setup has that page).
pub fn tip(budget: &Budget, month: &str, today: &str, seen: &[String]) -> Result<Option<Tip>, String> {
    let open = |id: &str| !seen.iter().any(|s| s == id);
    if !budget.accounts.iter().any(|a| !a.archived && a.on_budget()) {
        return Ok(None);
    }
    let new = is_new(budget, today);
    if new && open("welcome") {
        // Someone who has just been through How budgeting works (the apps pass "minuteDone" with
        // the seen tips) is offered the page first, the method again second.
        if seen.iter().any(|s| s == "minuteDone") {
            return Ok(Some(Tip {
                other: Some(action("lesson", tr("How it works"))),
                ..Tip::new("welcome", tr("Welcome to your budget"), t!("Take a short tour of this page, or go over the method again."), action("tour", tr("Show me around")))
            }));
        }
        return Ok(Some(Tip {
            other: Some(action("tour", tr("Show me around"))),
            ..Tip::new("welcome", tr("New to envelope budgeting?"), t!("Learn the method in a minute, or take a look around this page."), action("lesson", tr("How it works")))
        }));
    }
    // The month shown, seen on today: the day funding, loans and occurrences use too.
    let summary = engine::calculate_in(budget, month, &crate::calendar::CalculationContext::new(month, today)?)?;
    let assigned_now = budget.assignments.iter().any(|a| a.month == month && a.amount != 0);
    let shown = |id: &str| budget.categories.iter().find(|c| c.id == id && !hidden(c));
    let rows = || summary.categories.iter().filter_map(|row| Some((shown(&row.id)?, row)));
    let account = |id: &str| budget.accounts.iter().find(|a| a.id == id);
    let recent = |date: &str| recently(date, today);

    if open("negative") && summary.ready_to_assign < 0 {
        return Ok(Some(
            Tip::new(
                "negative",
                tr("More is assigned than you have"),
                t!("You've assigned {amount} more than you have. Take it back from a category, or wait until the money arrives.", amount = "{amount}"),
                action("assign", tr("Take it back")),
            )
            .amounts(vec![-summary.ready_to_assign])
            .lesson("unassigned"),
        ));
    }
    if open("cardPaidShort") {
        if let Some((category, row)) = rows().find(|(c, row)| c.payment_account().is_some() && row.available < 0) {
            let card = category.payment_account().and_then(account).map_or(category.name.as_str(), |a| a.name.as_str());
            return Ok(Some(
                Tip::new(
                    "cardPaidShort",
                    tr("Paid more than was set aside"),
                    t!("You paid {card} {amount} more than you'd set aside for it. Unless you move money to it, that comes out of next month's Unassigned.", card = card, amount = "{amount}"),
                    action("cover", tr("Move money")),
                )
                .amounts(vec![-row.available])
                .category(&category.id)
                .lesson("cardShort"),
            ));
        }
    }
    if open("cardOverspent") {
        if let Some((category, row)) = rows().find(|(c, row)| c.payment_account().is_none() && row.credit_overspending > 0) {
            return Ok(Some(
                Tip::new(
                    "cardOverspent",
                    tr("Overspent on a card"),
                    t!("{category} went {amount} over on a card. That's new card debt with nothing set aside for it, until you move money to {category}.", category = category.name, amount = "{amount}"),
                    action("cover", tr("Move money")),
                )
                .amounts(vec![row.credit_overspending])
                .category(&category.id)
                .lesson("cardOver"),
            ));
        }
    }
    if new && open("overspent") {
        // The first in the budget's own order, as the page lists them.
        // Not the import's holding category: what's there waits for a category (toCategorize).
        let waiting = journey::waiting_categories(budget);
        let over = budget.categories.iter().filter(|c| !hidden(c) && !waiting.contains(c.id.as_str())).find_map(|c| {
            let row = summary.categories.iter().find(|s| s.id == c.id)?;
            (row.available < 0).then(|| (c, -row.available))
        });
        if let Some((category, amount)) = over {
            return Ok(Some(
                Tip::new(
                    "overspent",
                    tr("Overspending happens"),
                    t!("{category} is {amount} over. Move money from a category that has some left: changing the plan is part of the plan.", category = category.name, amount = "{amount}"),
                    action("cover", tr("Move money")),
                )
                .amounts(vec![amount])
                .category(&category.id)
                .lesson("overspend"),
            ));
        }
    }
    if open("overspendCarried") {
        if let Some((previous, amount)) = carried_overspending(budget, month, today)? {
            return Ok(Some(
                learn(
                    "overspendCarried",
                    tr("Last month's overspending"),
                    t!("{month} ended {amount} overspent, so this month's Unassigned is {amount} lower, and the overspent categories started again at 0.", month = "{month}", amount = "{amount}"),
                    tr("How overspending works"),
                    "overspend",
                )
                .amounts(vec![amount])
                .months(vec![previous]),
            ));
        }
    }
    if open("toCategorize") {
        let waiting = crate::attention::needs_category(budget, today)?.count;
        if waiting >= CATEGORIZE_AFTER {
            return Ok(Some(
                Tip::new(
                    "toCategorize",
                    tr("Waiting for a category"),
                    t!("{waiting|# transaction needs a category|# transactions need a category}. Until then, your categories don't show what's left.", waiting),
                    action("categorize", tr("Categorize")),
                )
                .lesson("importing"),
            ));
        }
    }
    if open("billSoon") {
        if let Some((category, row)) = rows().find(|(c, row)| c.payment_account().is_none() && row.upcoming > row.available.max(0)) {
            let set = row.available.max(0);
            return Ok(Some(
                Tip::new(
                    "billSoon",
                    tr("A bill on the way"),
                    t!("{category} has {amount} scheduled this month and {amount2} set aside. Assign the other {amount3} before it's due.", category = category.name, amount = "{amount}", amount2 = "{amount2}", amount3 = "{amount3}"),
                    action("fund", tr("Assign")),
                )
                .amounts(vec![row.upcoming, set, row.upcoming - set])
                .category(&category.id)
                .lesson("future"),
            ));
        }
    }
    if new && open("cardDebt") {
        // A card added with debt, while its payment category doesn't yet cover what's owed.
        let debt = budget.accounts.iter().filter(|a| !a.archived && a.on_budget() && a.kind == AccountKind::Credit && a.opening_balance < 0).find_map(|a| {
            let payment = budget.categories.iter().find(|c| c.payment_account() == Some(a.id.as_str()))?;
            let owed = summary.accounts.iter().find(|s| s.id == a.id).map_or(0, |s| -s.balance);
            let set = summary.categories.iter().find(|c| c.id == payment.id).map_or(0, |c| c.available);
            (set < owed).then_some((a, payment))
        });
        if let Some((card, payment)) = debt {
            return Ok(Some(
                Tip::new(
                    "cardDebt",
                    tr("Debt from before"),
                    t!("You owed {amount} on {card} when you added it. Nothing is set aside for that yet: assign something toward it each month.", card = card.name, amount = "{amount}"),
                    action("fund", tr("Assign")),
                )
                .amounts(vec![-card.opening_balance])
                .category(&payment.id)
                .lesson("cardDebt"),
            ));
        }
    }
    if new && open("newMonth") && !assigned_now && budget.assignments.iter().any(|a| a.amount != 0 && a.month.as_str() < month) {
        return Ok(Some(
            Tip::new(
                "newMonth",
                tr("A new month"),
                t!("It's {month}. What was left in each category came with you. Now give this month's money its jobs.", month = "{month}"),
                action("assign", tr("Assign")),
            )
            .months(vec![month.to_owned()]),
        ));
    }
    if new && open("income") && summary.ready_to_assign > 0 && budget.assignments.iter().any(|a| a.amount != 0) && income_lately(budget, today) {
        return Ok(Some(
            Tip::new(
                "income",
                tr("New money"),
                t!("{amount} is waiting for a job. Give it one before you spend it, starting with what's due soonest.", amount = "{amount}"),
                action("assign", tr("Assign")),
            )
            .amounts(vec![summary.ready_to_assign]),
        ));
    }
    if new && open("card") {
        if let Some(card) = card_purchase(budget, month) {
            return Ok(Some(learn(
                "card",
                tr("Paying by card"),
                t!("When you pay by card, the money for it moves from the category to {card}, so it's ready when the bill comes.", card = card),
                tr("How cards work"),
                "cardPay",
            )));
        }
    }
    // What just happened, in the last two weeks.
    let moves = || budget.transactions.iter().filter(|t| recent(&t.date)).filter_map(|t| Some((t, account(&t.account_id)?, account(t.transfer_account_id.as_deref()?)?)));
    if open("cardPaid") {
        let paid = moves().find_map(|(t, a, b)| {
            let (from, to) = if t.amount < 0 { (a, b) } else { (b, a) };
            (from.on_budget() && from.kind == AccountKind::Cash && to.on_budget() && to.kind == AccountKind::Credit).then_some(to)
        });
        if let Some(card) = paid {
            return Ok(Some(learn(
                "cardPaid",
                tr("Paying a card"),
                t!("Paying {card} is a transfer, not spending: it uses the money you set aside for the card and lowers what you owe.", card = card.name),
                tr("How card payments work"),
                "cardBill",
            )));
        }
    }
    if open("savingsMove") {
        let saved = moves().find_map(|(t, a, b)| {
            let (from, to) = if t.amount < 0 { (a, b) } else { (b, a) };
            (from.on_budget() && to.on_budget() && from.kind == AccountKind::Cash && account_type(to) == Some("savings") && account_type(from) != Some("savings")).then_some(to)
        });
        if let Some(savings) = saved {
            return Ok(Some(learn(
                "savingsMove",
                tr("Moving money to savings"),
                t!("Moving money to {account} doesn't change your plan: both accounts are in your budget. To save, assign money to a savings category.", account = savings.name),
                tr("How saving works"),
                "saving",
            )));
        }
    }
    if open("refund") {
        let back = budget.transactions.iter().filter(|t| recent(&t.date) && t.transfer_account_id.is_none() && account(&t.account_id).is_some_and(|a| a.on_budget())).find_map(|t| {
            t.splits.iter().find_map(|s| {
                let category = shown(s.category_id.as_deref()?)?;
                (s.amount > 0 && category.payment_account().is_none() && ledger::classify(t, s, s.amount) != Flow::Income).then_some((category, s.amount))
            })
        });
        if let Some((category, amount)) = back {
            return Ok(Some(
                learn(
                    "refund",
                    tr("Money back"),
                    t!("{amount} came back to {category}. Money coming in with a category goes back into it; pay and other income go to Unassigned.", category = category.name, amount = "{amount}"),
                    tr("Where money coming in goes"),
                    "income",
                )
                .amounts(vec![amount]),
            ));
        }
    }
    if open("leftBudget") {
        let left = moves().find_map(|(t, a, b)| {
            let (from, to, amount) = if t.amount < 0 { (a, b, -t.amount) } else { (b, a, t.amount) };
            if !(from.on_budget() && !to.on_budget()) {
                return None;
            }
            let category = t.splits.iter().find_map(|s| shown(s.category_id.as_deref()?))?;
            Some((to, category, amount))
        });
        if let Some((to, category, amount)) = left {
            return Ok(Some(
                learn(
                    "leftBudget",
                    tr("Money leaving your budget"),
                    t!("{amount} went to {account}, which isn't in your budget, so it counts as spending from {category}.", account = to.name, category = category.name, amount = "{amount}"),
                    tr("Budget and tracking accounts"),
                    "tracking",
                )
                .amounts(vec![amount]),
            ));
        }
    }
    if open("yearly") {
        let most = |id: &str| budget.assignments.iter().filter(|a| a.category_id == id).map(|a| a.amount).max().unwrap_or(0);
        let big = rows().find(|(c, row)| {
            let usual = most(&c.id);
            // No target this month: neither the base nor a change from a later month (target_changes.rs).
            let c = crate::targets::for_month(c, month);
            c.payment_account().is_none() && c.target == 0 && c.extra.get("goal").is_none_or(serde_json::Value::is_null) && usual > 0 && -row.available >= usual * 3
        });
        if let Some((category, _)) = big {
            return Ok(Some(
                Tip::new(
                    "yearly",
                    tr("A bill that doesn't come monthly?"),
                    t!("{category} went far over what it usually gets. If it's a bill that comes once a year or now and then, a target spreads it over the months.", category = category.name),
                    action("target", tr("Set a target")),
                )
                .category(&category.id)
                .lesson("bills"),
            ));
        }
    }
    // Not while a later month is short: then nothing is held back, it's more than there is.
    if open("ahead") && summary.future_shortfalls.is_empty() {
        if let Some(later) = budget.assignments.iter().filter(|a| a.month.as_str() > month && a.amount != 0).map(|a| a.month.as_str()).min() {
            return Ok(Some(
                learn(
                    "ahead",
                    tr("Assigned ahead"),
                    t!("You've already assigned some money to {month}. It's set aside for then, so it's not in this month's Unassigned.", month = "{month}"),
                    tr("Getting a month ahead"),
                    "ahead",
                )
                .months(vec![later.to_owned()]),
            ));
        }
    }
    if open("reconcile") {
        let unchecked = budget.accounts.iter().filter(|a| !a.archived && a.on_budget()).find(|a| {
            let status = |t: &crate::domain::Transaction| {
                if t.account_id == a.id { Some(t.status) } else if t.transfer_account_id.as_deref() == Some(a.id.as_str()) { t.transfer_status } else { None }
            };
            let statuses: Vec<_> = budget.transactions.iter().filter_map(status).collect();
            statuses.iter().filter(|s| **s == Cleared::Cleared).count() >= RECONCILE_AFTER && !statuses.contains(&Cleared::Reconciled)
        });
        if let Some(a) = unchecked {
            return Ok(Some(Tip {
                account_id: Some(a.id.clone()),
                ..Tip::new(
                    "reconcile",
                    tr("Check it against your bank"),
                    t!("Check that {account} matches your bank. Reconcile compares the two balances and helps you fix any difference.", account = a.name),
                    action("reconcile", tr("Reconcile")),
                )
                .lesson("reconcile")
            }));
        }
    }
    if open("monthEnd") && summary.ready_to_assign > 0 {
        let left = NaiveDate::parse_from_str(today, "%Y-%m-%d").ok().and_then(|d| {
            let end = first_of(month_of(today))?.checked_add_months(Months::new(1))? - chrono::Days::new(1);
            Some((end - d).num_days())
        });
        if let (Some(days), Some(next)) = (left, month_after(month, 1)) {
            if (0..MONTH_END_DAYS).contains(&days) {
                return Ok(Some(
                    Tip::new(
                        "monthEnd",
                        tr("The month is nearly over"),
                        t!("{amount} still has no job. Give it one, or put it toward {month} to get ahead.", amount = "{amount}", month = "{month}"),
                        action("assign", tr("Assign")),
                    )
                    .amounts(vec![summary.ready_to_assign])
                    .months(vec![next])
                    .lesson("ahead"),
                ));
            }
        }
    }
    if new && open("allAssigned") && summary.ready_to_assign == 0 && assigned_now {
        return Ok(Some(Tip::new(
            "allAssigned",
            tr("All of your money has a job"),
            t!("That's a budget. From here, spend from your categories, and give new money a job when it comes in."),
            action("done", tr("Got it")),
        )));
    }
    Ok(None)
}

/// What last month's uncovered overspending took from this month's Unassigned, when there was
/// any and last month was in the budget's life.
fn carried_overspending(budget: &Budget, month: &str, today: &str) -> Result<Option<(String, i64)>, String> {
    let Some(previous) = month_before(month) else { return Ok(None) };
    let started = budget.transactions.iter().map(|t| month_of(&t.date)).chain(budget.assignments.iter().map(|a| a.month.as_str())).min();
    if started.is_none_or(|first| first > previous.as_str()) {
        return Ok(None);
    }
    let s = engine::calculate_in(budget, &previous, &crate::calendar::CalculationContext::new(&previous, today)?)?;
    let cash: i64 = s.categories.iter().map(|c| (-c.available - c.credit_overspending).max(0)).sum::<i64>() - (s.uncategorized + s.uncategorized_credit);
    Ok((cash > 0).then_some((previous, cash)))
}

fn account_type(account: &crate::domain::Account) -> Option<&str> {
    account.extra.get("accountType").and_then(serde_json::Value::as_str)
}

/// In the last two weeks, up to today.
fn recently(date: &str, today: &str) -> bool {
    let Ok(now) = NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return false };
    let from = (now - chrono::Days::new(RECENT_DAYS)).to_string();
    date > from.as_str() && date <= today
}

fn hidden(category: &crate::domain::Category) -> bool {
    category.extra.get("hidden").and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// Whether money came into the budget (income to Unassigned) in the last two weeks.
fn income_lately(budget: &Budget, today: &str) -> bool {
    let Ok(now) = NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return false };
    let from = (now - chrono::Days::new(RECENT_DAYS)).to_string();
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
        // Just through How budgeting works: the page first, the method again second.
        let t = tip(&b, MONTH, TODAY, &["minuteDone".to_owned()]).unwrap().unwrap();
        assert_eq!((t.id, t.action.kind, t.other.map(|o| o.kind)), ("welcome", "tour", Some("lesson")));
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
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome", "cardDebt"])).unwrap().unwrap();
        assert_eq!(t.id, "newMonth");
        assert_eq!(t.months, [MONTH]);
        assert!(t.text.contains("{month}"));
        // Not before anything was ever assigned.
        b.assignments.clear();
        assert_ne!(tip_id(&b, &["welcome", "cardDebt"]), Some("newMonth"));
    }

    #[test]
    fn money_that_came_in_lately_and_waits_for_a_job() {
        let mut b = sample();
        b.transactions.push(income("2026-10-15", 50_000));
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome", "cardDebt"])).unwrap().unwrap();
        assert_eq!(t.id, "income");
        assert_eq!(t.amount, Some(engine::calculate(&b, MONTH).unwrap().ready_to_assign));
        // Money from a month ago isn't news.
        let mut late = sample();
        late.transactions.push(income("2026-09-20", 50_000));
        assert_ne!(tip_id(&late, &["welcome", "cardDebt"]), Some("income"));
    }

    #[test]
    fn a_card_purchase_names_the_payment_category() {
        let mut b = sample();
        assign(&mut b, MONTH, "food", 100_000 - 10_000); // All of the cash has a job.
        b.transactions.push(purchase()); // 50.00 of Food on the card.
        let t = tip(&b, MONTH, TODAY, &seen(&["welcome", "overspent", "income", "cardDebt"])).unwrap().unwrap();
        assert_eq!(t.id, "card");
        assert!(t.text.contains("Card payment"), "{}", t.text);
        assert_eq!((t.action.kind, t.lesson), ("learn", Some("cardPay")));
    }

    #[test]
    fn all_assigned_when_unassigned_is_zero() {
        let mut b = sample();
        // Cash 1,000.00; the card's 100.00 owed isn't money to assign.
        let ready = engine::calculate(&b, MONTH).unwrap().ready_to_assign;
        assign(&mut b, MONTH, "food", 20_000 + ready);
        assert_eq!(engine::calculate(&b, MONTH).unwrap().ready_to_assign, 0);
        assert_eq!(tip_id(&b, &["welcome", "cardDebt"]), Some("allAssigned"));
        // Each shows once.
        assert_eq!(tip_id(&b, &["welcome", "cardDebt", "allAssigned"]), None);
    }

    // The method's surprises (learn-the-method-2.md).

    const BEGINNER: &[&str] = &["welcome", "overspent", "cardDebt", "newMonth", "income", "card", "allAssigned"];

    fn entry(id: &str, date: &str, account: &str, amount: i64, category: Option<&str>, to: Option<&str>) -> crate::domain::Transaction {
        crate::domain::Transaction {
            extra: Default::default(),
            id: id.into(),
            date: date.into(),
            account_id: account.into(),
            payee: "Somewhere".into(),
            memo: String::new(),
            amount,
            status: Cleared::Uncleared,
            splits: vec![Split { extra: Default::default(), category_id: category.map(Into::into), amount }],
            transfer_account_id: to.map(Into::into),
            transfer_status: to.map(|_| Cleared::Uncleared),
        }
    }
    fn with_accounts(b: &mut Budget) {
        let mut savings = b.accounts[0].clone();
        savings.id = "savings".into();
        savings.name = "Savings".into();
        savings.opening_balance = 0;
        savings.extra.insert("accountType".into(), serde_json::json!("savings"));
        let mut brokerage = b.accounts[0].clone();
        brokerage.id = "brokerage".into();
        brokerage.name = "Brokerage".into();
        brokerage.kind = AccountKind::Tracking;
        b.accounts.extend([savings, brokerage]);
    }
    /// The quirk tip a budget is at, with every beginner tip seen, as on a budget with years in it.
    fn quirk(b: &Budget) -> Option<Tip> {
        tip(b, MONTH, TODAY, &seen(BEGINNER)).unwrap()
    }

    #[test]
    fn quirk_tips_show_on_a_budget_with_history_too() {
        let mut b = sample();
        assign(&mut b, "2019-01", "food", 100);
        assert!(!is_new(&b, TODAY));
        b.transactions.push(entry("big", "2026-10-18", "card", -30_000, Some("food"), None));
        assert_eq!(tip_id(&b, &[]), Some("cardOverspent"));
    }

    #[test]
    fn debt_from_before_only_while_its_not_covered() {
        let mut b = sample();
        b.assignments.clear();
        assert_eq!(tip_id(&b, &["welcome"]), Some("cardDebt"));
        // The card's 100.00 owed, all set aside.
        assign(&mut b, MONTH, "payment", 10_000);
        assert_ne!(tip_id(&b, &["welcome"]), Some("cardDebt"));
    }

    #[test]
    fn more_assigned_than_there_is_comes_first() {
        let mut b = sample();
        assign(&mut b, MONTH, "food", 130_000);
        let t = quirk(&b).unwrap();
        assert_eq!((t.id, t.amounts.as_slice()), ("negative", &[30_000][..]));
    }

    #[test]
    fn overspending_on_a_card_is_its_own_tip() {
        let mut b = sample();
        b.transactions.push(entry("big", "2026-10-18", "card", -25_000, Some("food"), None));
        let t = quirk(&b).unwrap();
        assert_eq!(t.id, "cardOverspent");
        assert_eq!(t.amounts, [5_000]);
        assert_eq!(t.lesson, Some("cardOver"));
    }

    #[test]
    fn paying_a_card_beyond_its_category() {
        let mut b = sample();
        b.transactions.push(entry("pay", "2026-10-18", "cash", -10_000, None, Some("card")));
        let t = quirk(&b).unwrap();
        assert_eq!(t.id, "cardPaidShort");
        assert_eq!(t.category_id.as_deref(), Some("payment"));
        assert!(t.text.starts_with("You paid Card {amount}"), "{}", t.text);
        // Once seen, the payment itself is explained.
        assert_eq!(tip(&b, MONTH, TODAY, &seen(&[BEGINNER, &["cardPaidShort"]].concat())).unwrap().map(|t| t.id), Some("cardPaid"));
    }

    #[test]
    fn last_months_overspending_shows_this_month() {
        let mut b = sample();
        assign(&mut b, "2026-09", "food", 1_000);
        b.transactions.push(entry("sept", "2026-09-10", "cash", -4_000, Some("food"), None));
        let t = quirk(&b).unwrap();
        assert_eq!(t.id, "overspendCarried");
        assert_eq!(t.amounts, [3_000]);
        assert_eq!(t.months, ["2026-09"]);
    }

    #[test]
    fn transactions_waiting_for_a_category() {
        let mut b = sample();
        for n in 0..5 {
            b.transactions.push(entry(&format!("n{n}"), &format!("2026-10-0{}", n + 1), "cash", -100, None, None));
        }
        assert_eq!(quirk(&b).unwrap().id, "toCategorize");
        b.transactions.pop();
        assert_ne!(quirk(&b).map(|t| t.id), Some("toCategorize"));
    }

    #[test]
    fn what_just_happened_with_money_moving() {
        let mut b = sample();
        with_accounts(&mut b);
        b.transactions.push(entry("save", "2026-10-18", "cash", -5_000, None, Some("savings")));
        assert_eq!(quirk(&b).map(|t| t.id), Some("savingsMove"));
        let mut b = sample();
        b.transactions.push(entry("back", "2026-10-18", "cash", 2_000, Some("food"), None));
        let t = quirk(&b).unwrap();
        assert_eq!((t.id, t.amounts.as_slice()), ("refund", &[2_000][..]));
        let mut b = sample();
        with_accounts(&mut b);
        b.transactions.push(entry("invest", "2026-10-18", "cash", -5_000, Some("food"), Some("brokerage")));
        let t = quirk(&b).unwrap();
        assert_eq!(t.id, "leftBudget");
        assert!(t.text.contains("Brokerage") && t.text.contains("Food"), "{}", t.text);
        // Old news isn't.
        let mut b = sample();
        b.transactions.push(entry("back", "2026-09-01", "cash", 2_000, Some("food"), None));
        assert_eq!(quirk(&b).map(|t| t.id), None);
    }

    #[test]
    fn a_big_one_off_suggests_a_target() {
        let mut b = sample();
        b.categories[0].target = 0;
        b.transactions.push(entry("insurance", "2026-10-18", "cash", -90_000, Some("food"), None));
        let t = tip(&b, MONTH, TODAY, &seen(&[BEGINNER, &["toCategorize"]].concat())).unwrap().unwrap();
        assert_eq!((t.id, t.action.kind), ("yearly", "target"));
    }

    #[test]
    fn money_assigned_ahead_and_a_month_ending_with_some_left() {
        let mut b = sample();
        assign(&mut b, "2026-12", "food", 1_000);
        let t = quirk(&b).unwrap();
        assert_eq!((t.id, t.months.as_slice()), ("ahead", &["2026-12".to_owned()][..]));
        let b = sample();
        let end = tip(&b, MONTH, "2026-10-30", &seen(BEGINNER)).unwrap().unwrap();
        assert_eq!((end.id, end.months.as_slice()), ("monthEnd", &["2026-11".to_owned()][..]));
        assert_eq!(tip(&b, MONTH, "2026-10-27", &seen(BEGINNER)).unwrap(), None);
    }

    #[test]
    fn an_account_with_plenty_cleared_and_never_reconciled() {
        let mut b = sample();
        for n in 0..20 {
            let mut t = entry(&format!("c{n}"), "2026-08-01", "cash", -10, Some("food"), None);
            t.status = Cleared::Cleared;
            b.transactions.push(t);
        }
        let t = quirk(&b).unwrap();
        assert_eq!((t.id, t.account_id.as_deref()), ("reconcile", Some("cash")));
    }
}
