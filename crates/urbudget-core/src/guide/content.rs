//! What Learn teaches (docs/plans/learn-the-method-2.md): the lessons in four tracks, the
//! glossary, the tours of the main pages and the practice tasks' words. All of it is fixed text
//! in the language in use; nothing here reads a budget.
use serde::Serialize;

use super::{lesson, row, toned, moved, ExampleRow, LessonCard};
use crate::i18n::tr;

/// What Learn shows, for one app.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Learn {
    pub tracks: Vec<Track>,
    pub glossary: Vec<Term>,
    pub tours: Vec<Tour>,
    /// The tours of the transaction, account and target forms (`forms`).
    pub forms: Vec<Tour>,
    pub tasks: Vec<TaskWords>,
    /// What each page's help (the ? beside its title) lists besides its tour (`PAGE_HELP`).
    pub page_help: Vec<PageHelp>,
}

/// A page's help: its lessons and its words, by the ids of this reply's lessons and glossary.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageHelp {
    pub page: &'static str,
    pub lessons: Vec<&'static str>,
    pub terms: Vec<&'static str>,
}

/// An entry of a page's help, for every platform or only some.
struct HelpEntry {
    id: &'static str,
    only: Option<&'static [Platform]>,
}
const fn shared(id: &'static str) -> HelpEntry {
    HelpEntry { id, only: None }
}
/// Each page's help (Budget, Transactions, Accounts, Reports): the union of what the three apps listed (Budget's
/// lessons were 5 on the desktop, 6 on Android and 7 on iPhone; Reports' words 1, 4 and 3), in the
/// apps' order where they agreed. An entry a platform's Learn doesn't have is left out of its list;
/// `only` marks one meant for some platforms alone (none today).
const PAGE_HELP: [(&str, &[HelpEntry], &[HelpEntry]); 4] = [
    (
        "budget",
        &[shared("minute"), shared("numbers"), shared("unassigned"), shared("overspend"), shared("bills"), shared("targets"), shared("weekly")],
        &[
            shared("unassigned"), shared("assigned"), shared("activity"), shared("available"), shared("carried"), shared("overspent"), shared("overspentCard"),
            shared("payment"), shared("target"), shared("needed"), shared("underfunded"), shared("quickAssign"), shared("hidden"),
        ],
    ),
    (
        "transactions",
        &[shared("adding"), shared("importing"), shared("income"), shared("future"), shared("repeating")],
        &[shared("payee"), shared("memo"), shared("split"), shared("cleared"), shared("transfer"), shared("income"), shared("refund"), shared("scheduled"), shared("needsCategory")],
    ),
    (
        "accounts",
        &[shared("accounts"), shared("tracking"), shared("starting"), shared("reconcile"), shared("savingsGoals"), shared("cardDebt"), shared("loans")],
        &[shared("budgetAccount"), shared("trackingAccount"), shared("transfer"), shared("cleared"), shared("reconciled"), shared("adjustment"), shared("savingsGoal"), shared("certificate")],
    ),
    (
        "reports",
        &[shared("reports"), shared("ahead"), shared("savingsGoals")],
        &[shared("cashAge"), shared("income"), shared("activity"), shared("budgetAccount"), shared("trackingAccount"), shared("yield"), shared("lockedMoney"), shared("liquidity")],
    ),
];

fn page_help(platform: Platform, tracks: &[Track], glossary: &[Term]) -> Vec<PageHelp> {
    let shown = |entries: &[HelpEntry], has: &dyn Fn(&str) -> bool| -> Vec<&'static str> {
        entries.iter().filter(|e| e.only.is_none_or(|o| o.contains(&platform)) && has(e.id)).map(|e| e.id).collect()
    };
    let lesson = |id: &str| tracks.iter().flat_map(|t| &t.lessons).any(|l| l.id == id);
    let term = |id: &str| glossary.iter().any(|t| t.id == id);
    PAGE_HELP.iter().map(|(page, lessons, terms)| PageHelp { page, lessons: shown(lessons, &lesson), terms: shown(terms, &term) }).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: &'static str,
    pub title: &'static str,
    pub lessons: Vec<Lesson>,
}

/// A few cards on one idea, and a question to check yourself with.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub id: &'static str,
    pub title: &'static str,
    /// One line under the title in the list.
    pub summary: &'static str,
    pub cards: Vec<LessonCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
    /// The practice task its Try it starts (see `TaskWords`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<&'static str>,
    /// The page whose tour its last card offers ("transactions", "accounts", "reports").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tour: Option<&'static str>,
}

/// One question with three answers. Whatever is chosen, `why` says which is right and why;
/// nothing is scored or kept.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub text: &'static str,
    pub answers: Vec<&'static str>,
    /// Which of `answers` is right.
    pub right: usize,
    pub why: &'static str,
}

/// A word the apps use, in a line or two, with the lesson that explains it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Term {
    pub id: &'static str,
    pub term: &'static str,
    pub text: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lesson: Option<&'static str>,
}

/// A page's or a form's tour: what each stop says. Each app marks its own controls with the stop
/// ids and leaves out a stop it has no control for. A form's `page` is the form's id
/// ("transaction", "account", "target"); its app shows the stops in the order its fields are in.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tour {
    pub page: &'static str,
    pub title: &'static str,
    pub stops: Vec<TourStop>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TourStop {
    pub id: &'static str,
    pub text: &'static str,
}

/// A practice task's words: what to do, and what to notice once it's done (`practice::tasks`
/// says when).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskWords {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub done: &'static str,
}

/// Which app is asking: the desktop says "Click", the phones "Tap", and bank texts are
/// Android's alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Desktop,
    Iphone,
    Android,
}

impl Platform {
    pub fn parse(name: &str) -> Platform {
        match name {
            "ios" | "iphone" => Platform::Iphone,
            "android" => Platform::Android,
            _ => Platform::Desktop,
        }
    }
    fn desktop(self) -> bool {
        self == Platform::Desktop
    }
}

pub fn learn(platform: Platform) -> Learn {
    let (tracks, glossary) = (tracks(platform), glossary());
    let page_help = page_help(platform, &tracks, &glossary);
    Learn { tracks, glossary, tours: tours(platform), forms: forms(platform), tasks: task_words(), page_help }
}

fn card(id: &'static str, title: &'static str, text: &'static str, rows: Vec<ExampleRow>, total: Option<ExampleRow>) -> LessonCard {
    LessonCard { id, title, text, rows, total }
}
fn words(id: &'static str, title: &'static str, text: &'static str) -> LessonCard {
    card(id, title, text, vec![], None)
}
fn ask(text: &'static str, answers: [&'static str; 3], right: usize, why: &'static str) -> Option<Question> {
    Some(Question { text, answers: answers.to_vec(), right, why })
}
fn lesson_of(id: &'static str, title: &'static str, summary: &'static str, cards: Vec<LessonCard>, question: Option<Question>) -> Lesson {
    Lesson { id, title, summary, cards, question, task: None, tour: None }
}
impl Lesson {
    fn task(mut self, task: &'static str) -> Self {
        self.task = Some(task);
        self
    }
    fn tour(mut self, page: &'static str) -> Self {
        self.tour = Some(page);
        self
    }
}

fn tracks(platform: Platform) -> Vec<Track> {
    vec![
        Track { id: "method", title: tr("The method"), lessons: method() },
        Track { id: "cards", title: tr("Cards and debt"), lessons: cards() },
        Track { id: "money", title: tr("Money moving"), lessons: money() },
        Track { id: "app", title: tr("Using UrBudget"), lessons: app(platform) },
    ]
}

fn method() -> Vec<Lesson> {
    vec![
        lesson_of(
            "minute",
            tr("The method in a minute"),
            tr("Five ideas, about a minute."),
            lesson(),
            ask(
                tr("Your pay arrives. Where does it go first?"),
                [tr("Straight into Savings"), tr("Into Unassigned, to be given jobs"), tr("Into the category you spend most from")],
                1,
                tr("New money waits in Unassigned until you give it jobs. That's how all of it stays planned."),
            ),
        ),
        lesson_of(
            "numbers",
            tr("Three numbers on every category"),
            tr("Assigned, Activity and Available, and what carries over."),
            vec![
                card(
                "assigned",
                tr("Assigned: what you put in"),
                tr("Assigned is what you give a category this month. It's a plan: the money stays in your account until you spend it."),
                vec![row(tr("Checking"), 240_000), moved(tr("Groceries"), 0, 30_000, None), ExampleRow { before: Some(240_000), ..toned(tr("Unassigned"), 210_000, "attention") }],
                None,
            ),
                card(
                    "activity",
                    tr("Activity: what you spent"),
                    tr("Each purchase from the category counts here, and a refund to it counts back."),
                    vec![row(tr("Assigned"), 30_000), row(tr("Activity"), -26_420)],
                    Some(toned(tr("Available"), 3_580, "positive")),
                ),
                card(
                    "available",
                    tr("Available: what's left, and it stays"),
                    tr("Available is what you can still spend. Whatever is left at the end of the month carries over, so next month starts with it."),
                    vec![row(tr("Carried over from last month"), 4_000), row(tr("Assigned"), 30_000), row(tr("Activity"), -26_420)],
                    Some(toned(tr("Available"), 7_580, "positive")),
                ),
                card(
                    "fresh",
                    tr("Each month, Assigned starts at 0"),
                    tr("A new month starts with nothing assigned, but Available keeps what was left. You only add what this month needs."),
                    vec![row(tr("Carried over from last month"), 7_580), row(tr("Assigned"), 0)],
                    Some(toned(tr("Available"), 7_580, "positive")),
                ),
            ],
            ask(
                tr("Groceries has money left at the end of the month. What happens to it?"),
                [tr("It goes back to Unassigned"), tr("It's gone"), tr("It stays in Groceries for next month")],
                2,
                tr("What's left in a category carries over. To use it for something else, move it yourself."),
            ),
        ),
        lesson_of(
            "unassigned",
            tr("Unassigned"),
            tr("The money without a job, and why 0 is the aim."),
            vec![
                card(
                    "rest",
                    tr("It's what no category holds"),
                    tr("Unassigned is the money in your budget accounts, less what your categories hold."),
                    vec![row(tr("In your budget accounts"), 240_000), row(tr("Held in categories"), -233_580)],
                    Some(toned(tr("Unassigned"), 6_420, "attention")),
                ),
                card(
                "zero",
                tr("Aim for 0"),
                tr("At 0, all your money has a job. Money left in Unassigned isn't saved, it's undecided: give it a job, even if the job is saving."),
                vec![moved(tr("Emergency fund"), 0, 6_420, None), ExampleRow { before: Some(6_420), ..toned(tr("Unassigned"), 0, "positive") }],
                None,
            ),
                card(
                    "below",
                    tr("Below 0 is a promise you can't keep"),
                    tr("If Unassigned is below 0, your categories hold more than your accounts do. Take money back from a category, or wait until the money arrives."),
                    vec![row(tr("In your budget accounts"), 240_000), row(tr("Held in categories"), -252_000)],
                    Some(toned(tr("Unassigned"), -12_000, "negative")),
                ),
                card(
                    "later",
                    tr("Money for later months is set aside"),
                    tr("Assign next month's rent now and it's set aside for then, out of this month's Unassigned, so it can't be given a job twice."),
                    vec![row(tr("Unassigned, before"), 150_000), row(tr("Rent, next month"), -150_000)],
                    Some(toned(tr("Unassigned, after"), 0, "positive")),
                ),
            ],
            ask(
                tr("Unassigned is below 0. What does it mean?"),
                [tr("You've assigned more than you have"), tr("Your bank account is overdrawn"), tr("You've spent more than you earned")],
                0,
                tr("It's about the plan, not your bank: your categories hold more than your accounts do. Take some back from a category."),
            ),
        )
        .task("assignAll"),
        lesson_of(
            "overspend",
            tr("When you overspend"),
            tr("Moving money to it, and what happens if you don't."),
            vec![
                card(
                    "red",
                    tr("Red means it ran out"),
                    tr("When spending passes what a category has, its Available goes below 0. It happens to everyone: the plan was a guess."),
                    vec![row(tr("Assigned"), 30_000), row(tr("Activity"), -34_000)],
                    Some(toned(tr("Groceries"), -4_000, "negative")),
                ),
                card(
                    "cover",
                    tr("Move money from another category"),
                    tr("Move money over from a category that has some left. The plan changes; the money you have doesn't."),
                    vec![moved(tr("Groceries"), -4_000, 0, Some("positive")), moved(tr("Fun"), 15_000, 11_000, None)],
                    None,
                ),
                card(
                "cash",
                tr("If you don't, next month pays"),
                tr("Overspending isn't carried as a negative. The category starts next month at 0, and the amount comes out of next month's Unassigned."),
                vec![moved(tr("Groceries"), -4_000, 0, None), moved(tr("Unassigned"), 150_000, 146_000, Some("attention"))],
                None,
            ),
                card(
                "card",
                tr("On a card, it becomes debt"),
                tr("Overspending on a credit card isn't taken from Unassigned. It's new card debt, with nothing set aside to pay it, until you move money to it."),
                vec![toned(tr("Dining out"), -2_500, "negative"), toned(tr("Owed, with nothing set aside"), 2_500, "negative")],
                None,
            ),
            ],
            ask(
                tr("Groceries ends the month overspent from your checking account, and you don't move money to it. What happens next month?"),
                [tr("Groceries starts below 0"), tr("Groceries starts at 0, and Unassigned is lower by the overspending"), tr("Nothing: it's forgotten")],
                1,
                tr("Money that's spent is gone, so next month's Unassigned pays for it. The category gets a fresh start at 0."),
            ),
        )
        .task("cover"),
        lesson_of(
            "bills",
            tr("Bills that don't come monthly"),
            tr("Yearly and irregular costs, a little each month."),
            vec![
                card(
                    "true",
                    tr("Some costs only look rare"),
                    tr("Car insurance, gifts, repairs, a yearly subscription: they come, just not every month. Leave them out of the plan and they turn into emergencies."),
                    vec![row(tr("Car insurance, each year"), 60_000), row(tr("Gifts, in December"), 40_000), row(tr("Car repairs, some time"), 30_000)],
                    None,
                ),
                card(
                "spread",
                tr("Spread them over the months"),
                tr("Divide the cost by the months until it's due, and set that aside each month. The category fills up until the bill comes."),
                vec![row(tr("Each month"), 5_000), row(tr("After 8 months"), 40_000), toned(tr("Ready when it's due"), 60_000, "positive")],
                None,
            ),
                card(
                "target",
                tr("A target does the sum"),
                tr("Give the category a target, an amount by a date or every year, and it works out this month's share. Fund targets fills every category that's short."),
                vec![row(tr("Target, by June"), 60_000), row(tr("Set aside so far"), 25_000), toned(tr("Needed this month, with 4 months to go"), 8_750, "attention")],
                None,
            ),
            ],
            ask(
                tr("A bill comes once a year. What's the easiest way to be ready for it?"),
                [tr("Pay it from Unassigned when it comes"), tr("Put it on a card"), tr("Set aside a twelfth of it each month")],
                2,
                tr("A little each month means the money is there when the bill is, with no scramble."),
            ),
        )
        .task("target"),
        lesson_of(
            "ahead",
            tr("Getting a month ahead"),
            tr("Spending last month's money, not this week's."),
            vec![
                card(
                    "float",
                    tr("Waiting on payday"),
                    tr("When this month's bills wait on this month's pay, every late or small paycheck hurts. The aim is to spend money that came in last month."),
                    vec![row(tr("Rent, due on the 1st"), 150_000), row(tr("Pay, on the 25th"), 240_000)],
                    None,
                ),
                card(
                "next",
                tr("Assign next month early"),
                tr("When this month has what it needs and Unassigned still has money, assign it to next month. A few months on, each month has its money before it starts."),
                vec![row(tr("Next month needs"), 240_000), row(tr("Assigned to it so far"), 80_000), toned(tr("Still to go"), 160_000, "attention")],
                None,
            ),
                words(
                    "age",
                    tr("Cash age shows how far ahead you are"),
                    tr("Cash age is how long money waits in your accounts before it's spent. Over 30 days means you're living on last month's money."),
                ),
            ],
            ask(
                tr("What does it mean to be a month ahead?"),
                [tr("This month is paid for with last month's income"), tr("You've paid next month's bills early"), tr("You have a month of savings")],
                0,
                tr("Once each month has its money before it starts, a late or smaller paycheck doesn't knock the plan over."),
            ),
        )
        .task("ahead"),
        lesson_of(
            "irregular",
            tr("Irregular income"),
            tr("Planning when pay goes up and down."),
            vec![
                card(
                    "lowest",
                    tr("Plan on a lean month"),
                    tr("Work out what a lean month brings in and build the plan to fit it. Anything above that is a bonus to give jobs to."),
                    vec![row(tr("A lean month"), 200_000), row(tr("A good month"), 310_000)],
                    None,
                ),
                card(
                    "order",
                    tr("Fill in order of need"),
                    tr("When money comes in, give it jobs in order: what's due soonest, then essentials, then the rest. What comes later fills what's left."),
                    vec![row(tr("1. Rent"), 150_000), row(tr("2. Groceries"), 40_000), row(tr("3. Fun"), 10_000)],
                    None,
                ),
                card(
                    "slow",
                    tr("A category for slow months"),
                    tr("In good months, set some aside in a category for slow ones. In a slow month, move it back to fill the gap."),
                    vec![moved(tr("Slow months"), 0, 50_000, Some("positive"))],
                    None,
                ),
            ],
            ask(
                tr("Your income changes every month. Which month should the plan be built on?"),
                [tr("Your best month"), tr("A lean month"), tr("An average month")],
                1,
                tr("Plan for less and the extra becomes a choice. A slow month can't break a plan built for it."),
            ),
        ),
        lesson_of(
            "weekly",
            tr("The weekly check-in"),
            tr("Ten minutes a week keeps it true."),
            vec![
                words("in", tr("Add what you spent"), tr("Add what you spent this week, or import your bank's file. A plan only helps when it knows what happened.")),
                words("check", tr("Categorize, check, fix, assign"), tr("Give anything new a category, check an account against your bank now and then, move money to what's red, and assign new money.")),
                words("when", tr("Same time each week"), tr("Pick a day and keep it short. The Weekly check-in on Budget walks you through it.")),
            ],
            ask(
                tr("What keeps a budget working?"),
                [tr("Getting every category exactly right"), tr("Never overspending"), tr("A short check-in every week")],
                2,
                tr("Plans drift. A short, regular check-in keeps the plan close to what happened, so you can trust it."),
            ),
        ),
    ]
}

fn cards() -> Vec<Lesson> {
    vec![
        lesson_of(
            "cardPay",
            tr("Paying by card"),
            tr("Where the money goes when you use a card."),
            vec![
                card(
                "moves",
                tr("The money moves to the card's category"),
                tr("Buy groceries by card and the same amount moves from Groceries to the card's payment category, set aside for the bill."),
                vec![moved(tr("Groceries"), 30_000, 24_000, None), moved(tr("Credit card payment"), 0, 6_000, Some("positive")), toned(tr("Credit card"), -6_000, "negative")],
                None,
            ),
                words("now", tr("It's spending now"), tr("The spending happens when you buy, not when the bill comes. That's why it comes out of the category straight away.")),
                card(
                    "ready",
                    tr("The bill's money is already there"),
                    tr("When the bill comes, the payment category holds what you spent with money behind it. Pay that, and the card is back to 0."),
                    vec![row(tr("Credit card payment"), 6_000), row(tr("Credit card"), -6_000)],
                    None,
                ),
            ],
            ask(
                tr("You buy dinner by card. What happens to Dining out?"),
                [tr("Nothing until the bill comes"), tr("It goes down now, and the card's payment category goes up"), tr("Unassigned goes down instead")],
                1,
                tr("The money for the bill is set aside the moment you spend, so the bill is never a surprise."),
            ),
        )
        .task("cardBuy"),
        lesson_of(
            "cardBill",
            tr("Paying the bill"),
            tr("A transfer, not spending."),
            vec![
                card(
                    "transfer",
                    tr("It's a transfer"),
                    tr("Paying the card moves money from your checking account to the card. The spending already happened, so the payment isn't spending again."),
                    vec![moved(tr("Checking"), 240_000, 234_000, None), moved(tr("Credit card"), -6_000, 0, None)],
                    None,
                ),
                card(
                    "uses",
                    tr("It uses what's set aside"),
                    tr("The payment comes out of the card's payment category, which goes back down. Your other categories don't change."),
                    vec![moved(tr("Credit card payment"), 6_000, 0, None)],
                    None,
                ),
            ],
            ask(
                tr("How should a card payment be entered?"),
                [tr("As a transfer from checking to the card"), tr("As spending in a Card bills category"), tr("It doesn't need entering")],
                0,
                tr("A payment moves money between your own accounts. Entering it as spending would count the purchases twice."),
            ),
        )
        .task("cardPay"),
        lesson_of(
            "cardDebt",
            tr("Debt from before"),
            tr("A card you already owe on."),
            vec![
                card(
                    "enter",
                    tr("Enter what you owe"),
                    tr("Add the card with what you owe today. The debt is real, but it isn't money you have, so Unassigned doesn't change."),
                    vec![row(tr("Credit card"), -150_000), row(tr("Credit card payment"), 0)],
                    None,
                ),
                card(
                "needed",
                tr("Its category shows what's needed"),
                tr("The payment category starts at 0 and asks for the whole debt. Put something toward it each month; Fund targets fills it after your other needs."),
                vec![moved(tr("Credit card payment"), 0, 30_000, None), toned(tr("Still needed"), 120_000, "attention")],
                None,
            ),
                words("new", tr("Keep money behind new spending"), tr("Use the card only for what your categories have money for. New purchases are then set aside as you go, and only the old debt is left to pay down.")),
            ],
            ask(
                tr("You add a card you already owe money on. What happens to Unassigned?"),
                [tr("It drops by what you owe"), tr("It goes up by what you owe"), tr("Nothing: the debt waits in the card's payment category")],
                2,
                tr("Debt isn't money to plan with, and it isn't taken from what you have. The payment category shows what's needed to pay it off."),
            ),
        ),
        lesson_of(
            "cardOver",
            tr("Overspending on a card"),
            tr("Why Unassigned doesn't change."),
            vec![
                card(
                "debt",
                tr("It becomes debt"),
                tr("When a category hasn't enough for a card purchase, only what it had moves to the payment category. The rest is owed, with nothing behind it."),
                vec![moved(tr("Dining out"), 2_000, -2_500, Some("negative")), moved(tr("Credit card payment"), 0, 2_000, None), toned(tr("Owed, with nothing set aside"), 2_500, "negative")],
                None,
            ),
                words("unassigned", tr("Unassigned doesn't pay for it"), tr("Unlike overspending from your checking account, it isn't taken from next month's Unassigned. It stays as card debt until you move money to it.")),
                card(
                    "cover",
                    tr("Move money to it, and it's set aside"),
                    tr("Move money to the category, and the same amount moves on to the card's payment category, ready for the bill."),
                    vec![moved(tr("Dining out"), -2_500, 0, Some("positive")), moved(tr("Credit card payment"), 2_000, 4_500, None)],
                    None,
                ),
                words("first", tr("Cash comes first"), tr("When a category runs short and has both card and cash spending, its money pays the cash spending first. What's left over is overspent on the card.")),
            ],
            ask(
                tr("Dining out is overspent on a card and you don't move money to it. What happens?"),
                [tr("It's taken from next month's Unassigned"), tr("It stays as card debt, with nothing set aside"), tr("The card is paid from Savings")],
                1,
                tr("Card overspending is borrowing. Move money to it to set the money aside, or plan to pay it down later."),
            ),
        )
        .task("cardOver"),
        lesson_of(
            "cardShort",
            tr("Paying more than is set aside"),
            tr("When a payment is bigger than the card's category."),
            vec![
                card(
                "below",
                tr("The category goes below 0"),
                tr("Pay the card more than its payment category holds, for example toward old debt, and the payment category goes red."),
                vec![row(tr("Paid"), 30_000), moved(tr("Credit card payment"), 10_000, -20_000, Some("negative"))],
                None,
            ),
                card(
                    "next",
                    tr("Next month's Unassigned pays"),
                    tr("Like overspending from your checking account, the difference comes out of next month's Unassigned. Assign it to the payment category before you pay, and nothing is left to catch up."),
                    // Next month: the payment category starts again at 0, and Unassigned covers what it was short.
                    vec![moved(tr("Credit card payment"), -20_000, 0, None), moved(tr("Unassigned"), 50_000, 30_000, Some("attention"))],
                None,
                ),
            ],
            ask(
                tr("You want to pay off old card debt. What's the cleanest way?"),
                [tr("Pay it and see what happens"), tr("Enter the payment as spending"), tr("Assign the amount to the card's payment category, then pay")],
                2,
                tr("Assigning first puts money behind the payment, so the category doesn't go red."),
            ),
        ),
        lesson_of(
            "loans",
            tr("Loans and mortgages"),
            tr("Tracked balances, with a category for the monthly payment."),
            vec![
                words("track", tr("A loan is tracked, not budgeted"), tr("A loan or mortgage is a tracking account: it counts in your net worth, not in the money you plan with.")),
                card(
                    "payment",
                    tr("Its payment is a category"),
                    tr("Assign the monthly payment to the loan's category, like any bill. Paying moves the money from checking to the loan."),
                    vec![row(tr("Mortgage payment"), 120_000)],
                    None,
                ),
                words("interest", tr("Interest is added for you"), tr("Record payment adds the month's interest to the loan, so its balance stays true.")),
            ],
            ask(
                tr("Where does a mortgage's monthly payment come from?"),
                [tr("The mortgage account itself"), tr("Its payment category, like any bill"), tr("Unassigned, when it's due")],
                1,
                tr("Planning the payment like any other bill means its money is there before it's due."),
            ),
        ),
        // Request 36: the payoff screens' examples, with the engine's figures. A 12,000.00 car
        // loan at 6% with a 350.00 minimum due on the 20th from January 2027
        // (shared/fixtures/loan-payoff.json: its minimum, extra and deadline cases); the missed
        // month is X14 on that loan's 450.00 plan (shared/fixtures/loan-funding-x14.json), and
        // the comparison adds a 3,000.00 bike loan at 5% from 600.00 a month.
        lesson_of(
            "payoff",
            tr("Paying a loan off"),
            tr("A payoff plan, paying more, and a missed payment."),
            vec![
                words("plan", tr("A plan asks for each payment"), tr("Set up payoff plan on a loan: when the first payment is due and how much to pay each month. Its payment category's target then comes from the plan, so Budget asks for each payment in time.")),
                card(
                    "split",
                    tr("Interest first, then what you owe"),
                    tr("Each payment first pays the month's interest, and the rest lowers what you owe. Here, the first payment on a loan at 6%."),
                    vec![row(tr("Interest"), 6_000), row(tr("Principal"), 29_000)],
                    Some(row(tr("Payment"), 35_000)),
                ),
                card(
                    "more",
                    tr("Paying more costs less"),
                    tr("The payoff planner shows what Extra each month would do before anything changes. Here, paying more ends the loan 9 payments sooner. Use as my plan makes it yours."),
                    vec![moved(tr("Monthly payment"), 35_000, 45_000, None), moved(tr("Interest until paid off"), 119_675, 91_147, Some("positive"))],
                    None,
                ),
                card(
                    "date",
                    tr("Or choose when it's paid off"),
                    tr("Pay off by works the other way: choose a date, and the planner works out what each month takes. Here, paid off in 24 payments instead of 38."),
                    vec![row(tr("Monthly payment"), 53_185), row(tr("Interest until paid off"), 76_437)],
                    None,
                ),
                card(
                    "missed",
                    tr("A missed minimum comes first"),
                    tr("Miss January's payment and its minimum is still owed: February asks for it first, then for February's own. An extra with no scheduled transfer isn't carried over, since only a minimum can be past due."),
                    vec![
                        row(tr("Unpaid from earlier months"), 35_000),
                        row(tr("Minimum payment"), 35_000),
                        row(tr("Extra payment"), 10_000),
                        row(tr("Set aside so far"), -20_000),
                    ],
                    Some(toned(tr("Needed"), 60_000, "attention")),
                ),
                words("late", tr("Paid late, it still counts"), tr("Record a late payment on the day you make it. It pays the oldest installment still open, and the next one is due as usual.")),
            ],
            ask(
                tr("You missed January's loan payment. What does February ask for first?"),
                [tr("January's minimum"), tr("February's extra"), tr("Nothing, until the lender writes")],
                0,
                tr("A minimum that wasn't paid is still owed, so it comes first. A planned extra with no scheduled transfer is simply dropped."),
            ),
        ),
        lesson_of(
            "debts",
            tr("Several debts"),
            tr("Comparing debts, payment lines, and paying off."),
            vec![
                card(
                    "compare",
                    tr("Which debt first?"),
                    tr("Compare debts pays several debts from one amount a month: every minimum first, then the rest to one debt at a time. Here, a car loan and a smaller bike loan, and the interest each way costs."),
                    vec![row(tr("Minimums only"), 133_570), row(tr("Highest rate first"), 103_344), row(tr("Smallest balance first"), 104_531)],
                    None,
                ),
                words("only", tr("A comparison changes nothing"), tr("Compare debts saves nothing. To pay a debt that way, open its plan and change it there.")),
                words("shared", tr("Two loans, one category"), tr("Two loans can set money aside in the same category. Saving the second plan names the category and every loan it would pay, for you to confirm first.")),
                words("lines", tr("Interest and fees on their own lines"), tr("A payment can include the interest and fees paid with it. Review payment lines, on a loan payment in the register, splits them out or puts them back together.")),
                words("done", tr("Paid off"), tr("When nothing is owed, choose Confirm paid off: the plan ends and its transfers stop. If you paid more than you owed, the credit stays on the loan, where you can see it.")),
            ],
            ask(
                tr("Compare debts shows that highest rate first costs least. What has it changed?"),
                [tr("Each debt's plan"), tr("Your categories' targets"), tr("Nothing: it only compares")],
                2,
                tr("It shows the choices side by side. To pay that way, open a debt's plan and change it there."),
            ),
        ),
    ]
}

fn money() -> Vec<Lesson> {
    vec![
        lesson_of(
            "income",
            tr("Pay, refunds and paybacks"),
            tr("Where money coming in goes."),
            vec![
                card(
                    "pay",
                    tr("Pay goes to Unassigned"),
                    tr("Money coming in without a category is income: it lands in Unassigned, waiting for jobs."),
                    vec![toned(tr("Pay"), 240_000, "positive")],
                    Some(toned(tr("Unassigned"), 240_000, "attention")),
                ),
                card(
                    "refund",
                    tr("A refund goes back to its category"),
                    tr("Money coming in with a category goes back into that category. Return a jacket and Clothing gets the money back."),
                    vec![moved(tr("Clothing"), 0, 3_000, Some("positive"))],
                    None,
                ),
                card(
                    "payback",
                    tr("Paid back by a friend"),
                    tr("When someone pays you back for something you paid for, give it the category you spent it from, and the category is whole again."),
                    vec![moved(tr("Dining out"), -4_000, 0, Some("positive"))],
                    None,
                ),
            ],
            ask(
                tr("You return a jacket and get your money back. Which category should the refund have?"),
                [tr("Clothing, where the jacket came from"), tr("Unassigned"), tr("None")],
                0,
                tr("Giving it the category undoes the spending, so the plan shows what you really spent."),
            ),
        )
        .task("refund"),
        lesson_of(
            "saving",
            tr("Saving is a category"),
            tr("Why moving money to savings changes nothing."),
            vec![
                card(
                    "both",
                    tr("Both accounts are in your budget"),
                    tr("Your checking and savings accounts both count as money you have. Moving money between them changes neither Unassigned nor any category."),
                    vec![moved(tr("Checking"), 240_000, 190_000, None), moved(tr("Savings"), 100_000, 150_000, None)],
                    None,
                ),
                card(
                    "assign",
                    tr("Saving is assigning"),
                    tr("To save, give money a saving job: assign it to a category such as Emergency fund. Which account holds it is up to you."),
                    vec![moved(tr("Emergency fund"), 100_000, 150_000, Some("positive"))],
                    None,
                ),
            ],
            ask(
                tr("You move money into your savings account. What changes in your plan?"),
                [tr("Your savings category goes up"), tr("Nothing, until you assign it to a savings category"), tr("Unassigned goes down")],
                1,
                tr("Accounts hold money; categories hold the plan. Saving is a plan, so it's done by assigning."),
            ),
        )
        .task("savings"),
        lesson_of(
            "savingsGoals",
            tr("Savings goals and certificates"),
            tr("What your savings are for, and money that's locked."),
            vec![
                card(
                    "goal",
                    tr("Follow a goal"),
                    tr("On a savings account's page, Link goal shows how far a category has come. It moves nothing: you still save by assigning money to the category."),
                    vec![row(tr("Target"), 300_000), toned(tr("Set aside so far"), 150_000, "positive")],
                    None,
                ),
                words("interest", tr("Interest is income"), tr("Give the account its rate to see what's coming. When the bank pays, use Record interest: the money lands in Unassigned, ready for a job.")),
                words("certificates", tr("Certificates lock money"), tr("A certificate usually pays more because the money stays put until it matures. Add yours to a term deposit account to see each one's rate, the days left and what it should pay.")),
                words("locked", tr("Planned, but not spendable yet"), tr("A certificate can count in your budget and back a category while it's locked. Liquidity shows what you can spend today, and warns you when cash could run short before it matures.")),
            ],
            ask(
                tr("You move money from savings into a certificate that counts in your budget. What changes in your plan?"),
                [tr("Your categories go down"), tr("Nothing, but that money is locked until it matures"), tr("Unassigned goes down")],
                1,
                tr("The certificate still backs your categories. It just can't pay a bill until it matures, and that's what Liquidity watches."),
            ),
        ),
        lesson_of(
            "tracking",
            tr("Budget and tracking accounts"),
            tr("Which accounts you plan with."),
            vec![
                words("budget", tr("Budget accounts"), tr("Checking, savings, cash and credit cards: the money you plan with. All of it needs a job.")),
                words("tracking", tr("Tracking accounts"), tr("Investments, retirement, property and loans count in your net worth, but not in your plan. Their ups and downs don't touch your categories.")),
                card(
                    "crossing",
                    tr("Money leaving the budget needs a category"),
                    tr("Moving money from checking into an investment account takes it out of your plan, so it's spending: give it a category such as Investing."),
                    vec![moved(tr("Investing"), 50_000, 0, None), moved(tr("Brokerage"), 1_000_000, 1_050_000, None)],
                    None,
                ),
            ],
            ask(
                tr("You move money from checking to your brokerage account. Why does it need a category?"),
                [tr("Every transfer needs one"), tr("So it shows in reports"), tr("It leaves the money you plan with")],
                2,
                tr("Between two budget accounts nothing leaves the plan. Into a tracking account it does, like spending."),
            ),
        ),
        lesson_of(
            "starting",
            tr("Starting today"),
            tr("No need to enter the past."),
            vec![
                card(
                    "now",
                    tr("Start with today's balances"),
                    tr("Enter each account with what's in it now. What you spent before today is already out of those balances."),
                    vec![row(tr("Checking, today"), 184_250)],
                    None,
                ),
                words("any", tr("Any day of the month works"), tr("There's no need to wait for the 1st. Give today's money jobs for what's left of this month, and plan next month when it comes.")),
                words("again", tr("If it falls apart, start again"), tr("Weeks behind? Don't enter all of it. Check your accounts against your bank, move money to what's red, and carry on from today.")),
            ],
            ask(
                tr("You start budgeting on the 18th. What should you enter?"),
                [tr("Everything since the 1st"), tr("Today's balances, and spending from now on"), tr("Last year's statements")],
                1,
                tr("The balances already include what happened before. The plan is about the money you have now."),
            ),
        ),
        lesson_of(
            "reconcile",
            tr("Checking against your bank"),
            tr("Cleared, reconciled, and adjustments."),
            vec![
                words("cleared", tr("Cleared means the bank has it"), tr("Mark a transaction cleared once it shows on your bank's statement. Imported ones come in cleared.")),
                words("reconcile", tr("Reconcile to match your bank"), tr("Now and then, enter the balance your bank shows. If the cleared balance matches, everything up to now is locked as reconciled.")),
                card(
                "adjust",
                tr("A difference becomes an adjustment"),
                tr("If it doesn't match and you can't find why, an adjustment makes up the difference. It goes to Unassigned, so look for what it should have been."),
                vec![row(tr("Your bank says"), 184_250), row(tr("UrBudget says"), 186_250), toned(tr("Adjustment"), -2_000, "attention")],
                None,
            ),
            ],
            ask(
                tr("Reconcile adds an adjustment. Where does it show up in your plan?"),
                [tr("In Unassigned"), tr("In a category you choose later"), tr("Nowhere")],
                0,
                tr("An adjustment has no category, so it changes Unassigned. Give it one if you find what it was."),
            ),
        ),
        lesson_of(
            "future",
            tr("Dates in the future"),
            tr("Scheduled, not spent yet."),
            vec![
                words("scheduled", tr("A future date waits"), tr("Enter a purchase with next week's date and it becomes a scheduled transaction. It doesn't touch your balances until its day.")),
                card(
                "needed",
                tr("It counts in what's needed"),
                tr("Scheduled payments raise what their category needs, so you see the rent coming before it lands."),
                vec![row(tr("Rent, scheduled for the 1st"), 150_000), row(tr("Set aside so far"), 90_000), toned(tr("Needed this month"), 60_000, "attention")],
                None,
            ),
            ],
            ask(
                tr("You enter next week's rent today. When does it lower your checking balance?"),
                [tr("Right away"), tr("On its date"), tr("When you mark it cleared")],
                1,
                tr("Until its date it's a plan, kept with your scheduled transactions."),
            ),
        ),
    ]
}

fn app(platform: Platform) -> Vec<Lesson> {
    let mut lessons = vec![
        lesson_of(
            "adding",
            tr("Adding what you spend"),
            tr("Amount, payee, category."),
            vec![
                words("parts", tr("Three things to fill in"), tr("The amount, who you paid, and the category it comes out of. The account and the date fill themselves in.")),
                card(
                    "split",
                    tr("One receipt, several categories"),
                    tr("Groceries and a gift on one receipt: split it, and each part comes out of its own category."),
                    vec![row(tr("Groceries"), -4_200), row(tr("Gifts"), -1_800)],
                    Some(row(tr("Paid"), -6_000)),
                ),
                words("cleared", tr("Cleared or not"), tr("New entries can start cleared or not, as you choose in Settings. Clear them once your bank shows them.")),
            ],
            ask(
                tr("One payment covers groceries and a gift. What do you do?"),
                [tr("Pick the bigger category"), tr("Split it between the two categories"), tr("Enter it twice")],
                1,
                tr("A split keeps one payment, matching your bank, while each category gets its part."),
            ),
        )
        .tour("transactions"),
        // Request 35: the plan's A4 example. Food has 500 assigned; one card receipt has 45 of
        // groceries and a 5 coffee, 10 of cash spending has no detail, and 5 of groceries comes
        // back as a refund. Food spends 55 and has 445 left; Groceries 40, Coffee 5, plain 10.
        lesson_of(
            "subcategories",
            tr("Subcategories"),
            tr("More detail inside a category, with one pot of money."),
            vec![
                card(
                    "labels",
                    tr("Labels inside a category"),
                    tr("Food can have subcategories such as Groceries and Coffee. They say what the spending was for, while the money, the target and Available stay Food's."),
                    vec![row(tr("Assigned"), 50_000), row(tr("Activity"), -5_500)],
                    Some(toned(tr("Available"), 44_500, "positive")),
                ),
                // Request 35 (owner's decision, 18 Dec 2026): the budget shows them as rows.
                words(
                    "budget",
                    tr("On the budget, under their category"),
                    if platform == Platform::Desktop {
                        tr("On Budget, a category's subcategories are rows under it, each with what it spent this month, then No subcategory for the rest. The arrow before the category's name shows or hides them. To add one, click Add subcategory under them, or right-click the category and choose Add subcategory….")
                    } else {
                        tr("On Budget, a category's subcategories are rows under it, each with what it spent this month, then No subcategory for the rest. The arrow before the category's name shows or hides them. To add one, tap Add subcategory under them, or long-press the category and choose Add subcategory….")
                    },
                ),
                card(
                    "receipt",
                    tr("One receipt, two subcategories"),
                    tr("Groceries and a coffee on one card receipt: split it into Food › Groceries and Food › Coffee. Both parts come out of Food."),
                    vec![row(tr("Groceries"), -4_500), row(tr("Coffee"), -500)],
                    Some(row(tr("Paid"), -5_000)),
                ),
                card(
                    "plain",
                    tr("No subcategory is fine"),
                    tr("Spending in Food without a subcategory is still Food's. Reports show it as No subcategory, beside the others, and a refund to Groceries counts back there."),
                    vec![row(tr("Groceries"), -4_000), row(tr("Coffee"), -500), row(tr("No subcategory"), -1_000)],
                    Some(row(tr("Activity"), -5_500)),
                ),
                card(
                    "change",
                    tr("Changing a subcategory moves no money"),
                    tr("Move the coffee to Groceries and only the breakdown changes. Food's Available stays where it was, so there's nothing to cover."),
                    vec![moved(tr("Coffee"), -500, 0, None), moved(tr("Groceries"), -4_000, -4_500, None), row(tr("Available"), 44_500)],
                    None,
                ),
                words("archive", tr("Archive what you stop using"), tr("An archived subcategory leaves the lists you pick from, but past spending keeps it, and reports still show it. Restore it to use it again.")),
            ],
            ask(
                tr("You label a coffee Food › Coffee. Where does the money come from?"),
                [tr("A balance of its own for Coffee"), tr("Food's Available"), tr("Unassigned")],
                1,
                tr("A subcategory is detail inside Food. Its spending comes out of Food's money, and Food's Available shows what's left."),
            ),
        ),
        lesson_of(
            "subcategoriesMore",
            tr("More on subcategories"),
            tr("Folding a category in, rules, devices and files."),
            vec![
                card(
                    "replace",
                    tr("Fold a category into another"),
                    tr("Delete Coffee and move its history into Food: its transactions, scheduled transactions and assigned money go to Food, so Food's Available takes on what Coffee had, even below 0."),
                    vec![row(tr("Food, before"), 47_500), row(tr("Coffee"), -1_500)],
                    Some(toned(tr("Food, after"), 46_000, "positive")),
                ),
                words("keep", tr("Keep it as a subcategory"), tr("Choose to keep Coffee as a subcategory of Food, and the moved spending reads Food › Coffee. Otherwise it's Food's own spending, with no subcategory. The money is the same either way.")),
                words(
                    "suggest",
                    tr("Payees and rules can fill it in"),
                    if platform == Platform::Android {
                        tr("A payee's default subcategory, or a rule's, fills in with the category. Bank texts show a rule's subcategory in the row's editor: keep it, pick another, or choose No subcategory.")
                    } else {
                        tr("A payee's default subcategory, or a rule's, fills in with the category. Change it like any other field.")
                    },
                ),
                words("sync", tr("Two devices, two choices"), tr("If two devices give the same purchase different subcategories, sync keeps one and saves the other device's version in a backup you can open from Backups.")),
                words("files", tr("Files and subcategories"), tr("A full backup keeps subcategories. The register's CSV export leaves them out; a category's breakdown in the Spending report has its own Export CSV with them.")),
                words("ynab", tr("Refreshing from YNAB"), tr("YNAB has no subcategories. Merging with YNAB keeps yours where the category is unchanged; replacing the budget starts from YNAB's version, without them, and keeps the budget before in a backup.")),
            ],
            ask(
                tr("You delete Coffee and move its history into Food. Where does Coffee's assigned money go?"),
                [tr("Back to Unassigned"), tr("Nowhere: it's deleted with Coffee"), tr("To Food, with Coffee's spending")],
                2,
                tr("Its money and its spending move together, so Food's Available is what the two had between them."),
            ),
        ),
        lesson_of(
            "importing",
            tr("Bringing in your bank's file"),
            tr("Import, review, and rules."),
            vec![
                words("review", tr("Nothing lands without review"), tr("Choose your bank's file: CSV, Excel, OFX, QIF and others. You see every row before it's added, and ones already here are left out.")),
                words("categorize", tr("New ones need a category"), tr("Imported spending waits under Needs a category. Until it has one, your categories don't show what's really left.")),
                words("rules", tr("Rules remember"), tr("Give a payee a category once and later imports from it follow. Change them in Payees & rules.")),
            ],
            ask(
                tr("Imported transactions wait under Needs a category. Why does it matter?"),
                [tr("They aren't counted in your accounts"), tr("It doesn't"), tr("Until they have one, your categories don't show what's left")],
                2,
                tr("The money has left your account, but no category knows yet. A category puts the spending where it belongs."),
            ),
        ),
        lesson_of(
            "repeating",
            tr("Bills that repeat"),
            tr("Scheduled transactions."),
            vec![
                words("schedule", tr("Schedule it once"), tr("Rent, subscriptions, pay: enter each once with how often it repeats, and it's added on its day.")),
                words("upcoming", tr("They count in what's needed"), tr("Upcoming payments raise their category's Needed, so you set money aside for them in time.")),
            ],
            None,
        ),
        lesson_of(
            "targets",
            tr("Targets"),
            tr("Telling each category what it needs."),
            vec![
                words("kinds", tr("Four kinds"), tr("Set aside an amount each time, refill up to an amount, keep a balance, or reach a balance by a date.")),
                words("needed", tr("Needed is this month's share"), tr("A category shows what its target still needs this month. Funded means it's done for now.")),
                words("quick", tr("Fund targets fills the gaps"), tr("Fund targets gives every category what its target needs, as far as Unassigned goes, with card debt last.")),
            ],
            None,
        ),
        lesson_of(
            "reports",
            tr("Reports"),
            tr("Where the money went, and where you stand."),
            vec![
                words("spending", tr("Spending"), tr("See where your money went by category and by payee, month by month.")),
                words("worth", tr("Net worth"), tr("What you have less what you owe, tracking accounts included, over time.")),
                words("age", tr("Cash age"), tr("How long your money waits before it's spent. Older is calmer.")),
            ],
            None,
        )
        .tour("reports"),
        search_lesson(platform),
        lesson_of(
            "accounts",
            tr("Your accounts"),
            tr("Kinds, balances and closing."),
            vec![
                words("kinds", tr("Choose the kind with care"), tr("An account's kind decides how it counts: in the budget, as a card, or tracked. It can't be changed later.")),
                words("close", tr("Closing an account"), tr("Bring its balance to 0 with a transfer first, then close it. Its history stays.")),
            ],
            None,
        )
        .tour("accounts"),
        lesson_of(
            "devices",
            tr("Several devices"),
            tr("Sync and backups."),
            vec![
                words("sync", tr("Sync keeps devices together"), tr("With sync, the same budget is on your phone and your computer. It's encrypted on your device before it leaves.")),
                words("backup", tr("Backups are files you keep"), tr("Export a full backup whenever you like. Any UrBudget app can open it.")),
            ],
            None,
        ),
        lesson_of(
            "assistant",
            tr("The assistant"),
            tr("An AI model you connect, to ask and to help."),
            vec![
                words("what", tr("What it does"), tr("Ask about your budget in your own words, or ask it to assign, move or categorize. Each change is shown for you to approve.")),
                words("how", tr("Your data and the model"), tr("It's an AI model you connect with your own account or key. Your questions, and the parts of your budget it needs to answer them, go to that model's provider.")),
            ],
            None,
        ),
    ];
    if platform == Platform::Android {
        lessons.push(lesson_of(
            "texts",
            tr("Bank texts"),
            tr("Messages from your bank, read into transactions."),
            vec![
                words("read", tr("Your bank's texts become entries"), tr("With your permission, the app reads the messages your bank sends and turns them into transactions for you to review.")),
                words("needs", tr("What it needs"), tr("The assistant connected, and access to your messages. It asks before reading anything.")),
            ],
            None,
        ));
    }
    lessons.push(lesson_of(
        "ynab",
        tr("Coming from YNAB"),
        tr("The same rules, some different names."),
        vec![
            words("names", tr("Different names"), tr("Ready to Assign is Unassigned here, and Age of Money is cash age. A category's details take the inspector's place.")),
            words("same", tr("The same rules"), tr("Overspending from cash comes out of next month, card overspending becomes debt, and card purchases move money to the payment category.")),
            words("import", tr("Bring your budget"), tr("Import from YNAB with its API or its export files. Targets come along; Monthly funding targets are kept, but new ones can't be made here.")),
        ],
        None,
    ));
    lessons
}

/// Search UrBudget (Request 57): where each app opens it, what it finds, questions, what stays on
/// the device, and coming back. The iPhone's words name no other app.
fn search_lesson(platform: Platform) -> Lesson {
    let open = match platform {
        Platform::Desktop => tr("Click Search UrBudget at the top of the sidebar, or press Ctrl+K (⌘K on a Mac), on any page. The field is ready to type in."),
        Platform::Iphone => tr("Tap More, then the search field at the top, and type. On iPad with a keyboard, ⌘K opens it too."),
        Platform::Android => tr("Tap More, then the search field at the top, and type. With a keyboard, Ctrl+K opens it too."),
    };
    let (stays, stays_text) = if platform.desktop() {
        (
            tr("It stays on this computer"),
            tr("Search reads only the budget open on this computer. What you type isn't sent anywhere, not even to the assistant, and no history of it is kept. With Hide amounts on, amounts in the results stay hidden until you show one."),
        )
    } else {
        (
            tr("It stays on this device"),
            tr("Search reads only the budget open on this device. What you type isn't sent anywhere, not even to the assistant, and no history of it is kept. With Hide amounts on, amounts in the results stay hidden until you show one."),
        )
    };
    let back = if platform.desktop() {
        tr("Open a result, then go back with Alt+Left (⌘[ on a Mac): search is as you left it, words and all. Escape closes it and returns you to the page you started on.")
    } else {
        tr("Open a result, then go back: search is as you left it, words and all. Closing it returns you to the page you started on.")
    };
    lesson_of(
        "search",
        tr("Search UrBudget"),
        tr("Find anything, or ask about your budget."),
        vec![
            words("open", tr("One step from any page"), open),
            words("finds", tr("What it finds"), tr("Purchases by payee, memo or amount; payees, categories, accounts, bills, loans and saved views; pages, settings and forms; and Learn's lessons and words. A form opens for you to check: searching never changes your budget.")),
            words("ask", tr("Ask a question"), tr("Type a question, such as how much you spent on eating out last month or what's due this week. The answer comes first, with its dates and a link to the transactions behind it. If a name fits two things, it asks which one you mean.")),
            words("private", stays, stays_text),
            words("back", tr("Back to where you were"), back),
        ],
        None,
    )
}

fn glossary() -> Vec<Term> {
    let term = |id, term, text, lesson| Term { id, term, text, lesson };
    vec![
        term("unassigned", tr("Unassigned"), tr("Money in your budget accounts that no category holds yet. Give it jobs until it's 0."), Some("unassigned")),
        term("assigned", tr("Assigned"), tr("What you put in a category this month. Changing it moves money between the category and Unassigned."), Some("numbers")),
        term("activity", tr("Activity"), tr("What was spent from a category this month, less any refunds to it."), Some("numbers")),
        term("available", tr("Available"), tr("What a category has left to spend. It carries over to next month."), Some("numbers")),
        term("carried", tr("Carried over"), tr("What a category had left at the end of last month. Overspending isn't carried: the category starts again at 0."), Some("numbers")),
        term("overspent", tr("Overspent"), tr("A category whose Available is below 0. Fix it by moving money from another category."), Some("overspend")),
        term("overspentCard", tr("Overspent on a card"), tr("Card spending a category didn't have the money for. It's new card debt, not taken from Unassigned."), Some("cardOver")),
        term("payment", tr("Payment category"), tr("A card's own category, holding the money set aside to pay it. Card purchases move money into it; payments use it."), Some("cardPay")),
        term("budgetAccount", tr("Budget account"), tr("An account whose money you plan with: checking, savings, cash or a credit card."), Some("tracking")),
        term("trackingAccount", tr("Tracking account"), tr("An account counted in your net worth but not in your plan, such as investments, property or a loan."), Some("tracking")),
        term("transfer", tr("Transfer"), tr("Money moving between your own accounts. Between two budget accounts it needs no category."), Some("tracking")),
        term("income", tr("Income"), tr("Money coming in without a category. It lands in Unassigned."), Some("income")),
        term("refund", tr("Refund"), tr("Money coming back with a category. It goes back into that category, not to Unassigned."), Some("income")),
        term("payee", tr("Payee"), tr("Who you paid, or who paid you. Each payee remembers its usual category."), Some("adding")),
        term("memo", tr("Memo"), tr("A note on a transaction, for yourself. Search finds it."), Some("adding")),
        term("split", tr("Split transaction"), tr("One transaction divided between several categories."), Some("adding")),
        term("cleared", tr("Cleared"), tr("A transaction your bank has. Uncleared ones haven't reached your bank yet."), Some("reconcile")),
        term("reconciled", tr("Reconciled"), tr("Checked against your bank's balance, and locked."), Some("reconcile")),
        term("adjustment", tr("Reconciliation adjustment"), tr("What Reconcile adds when your balance and the bank's don't match. It changes Unassigned."), Some("reconcile")),
        term("target", tr("Target"), tr("What a category should have: an amount each month, by a date, or a balance to keep."), Some("bills")),
        term("needed", tr("Needed"), tr("What a category's target, or a payment scheduled from it, still asks for this month."), Some("bills")),
        term("underfunded", tr("Underfunded"), tr("Categories that need more this month. Fund targets can fill them."), Some("targets")),
        term("scheduled", tr("Scheduled transaction"), tr("One that repeats, or one dated in the future. It's entered on its day."), Some("future")),
        term("cashAge", tr("Cash age"), tr("How many days, on average, your money waited between coming in and being spent."), Some("ahead")),
        term("needsCategory", tr("Needs a category"), tr("Spending that hasn't been given a category yet. Until it has one, it counts as overspending."), Some("importing")),
        term("subcategory", tr("Subcategory"), tr("Detail inside a category, such as Food › Coffee. Its spending comes out of the category's money."), Some("subcategories")),
        term("payoffPlan", tr("Payoff plan"), tr("A loan's plan: when each payment is due and how much. Its payment category's target comes from it."), Some("payoff")),
        term("hidden", tr("Hidden category"), tr("A category kept out of sight. It keeps its money and its history."), None),
        term("quickAssign", tr("Fund targets"), tr("Gives categories what their targets still need this month, from Unassigned, in one step."), Some("targets")),
        term("savingsGoal", tr("Savings goal"), tr("A category followed on the savings account you keep it in. Linking one moves no money."), Some("savingsGoals")),
        term("yield", tr("Yield"), tr("The interest an account paid, as a share of its average balance over the months shown."), Some("savingsGoals")),
        term("certificate", tr("Certificate"), tr("Money a bank keeps until a set date, usually for a set rate. Taking it out early often costs some of the interest."), Some("savingsGoals")),
        term("lockedMoney", tr("Locked money"), tr("Money in a certificate that hasn't matured. It can back a category, but it can't pay a bill yet."), Some("savingsGoals")),
        term("liquidity", tr("Liquidity"), tr("What you can spend today, and whether it lasts until your certificates mature."), Some("savingsGoals")),
    ]
}

fn tours(platform: Platform) -> Vec<Tour> {
    let d = platform.desktop();
    vec![
        Tour {
            page: "transactions",
            title: tr("Tour of Transactions"),
            stops: vec![
                TourStop { id: "add", text: tr("Add what you spend here. Each purchase comes out of its category.") },
                TourStop { id: "search", text: tr("Find transactions by payee, memo, category or amount.") },
                TourStop {
                    id: "row",
                    text: if d { tr("Click a transaction to change it, split it or mark it cleared.") } else { tr("Tap a transaction to change it, split it or mark it cleared.") },
                },
            ],
        },
        Tour {
            page: "accounts",
            title: tr("Tour of Accounts"),
            stops: vec![
                TourStop { id: "list", text: tr("Your accounts and what's in each. Budget accounts count in your plan; tracking accounts only in your net worth.") },
                TourStop { id: "add", text: tr("Add another account, card or loan here.") },
            ],
        },
        Tour {
            page: "reports",
            title: tr("Tour of Reports"),
            stops: vec![
                TourStop { id: "pick", text: tr("Choose what to look at: spending, income, net worth and more.") },
                TourStop { id: "range", text: tr("Change the months it covers.") },
            ],
        },
    ]
}

/// What each field of the three forms is for, from a form's ? or the first time it opens from the
/// guide or in practice. Six stops at most: the form is the person's, and they came to fill it in.
fn forms(platform: Platform) -> Vec<Tour> {
    let stop = |id, text| TourStop { id, text };
    // Desktop has a Transfer button; on the phones the other account is picked as the payee.
    vec![
        Tour {
            page: "transaction",
            title: tr("Filling in a transaction"),
            stops: vec![
                stop("amount", tr("How much it was. Money out is spending; money in is pay or a refund.")),
                stop("payee", tr("Who you paid, or who paid you. Pick one you've used before and its usual category fills in.")),
                stop("category", tr("The category it comes out of: its Available goes down by the amount. Pay and other income go to Unassigned instead.")),
                stop(
                    "transfer",
                    if platform.desktop() {
                        tr("Paying a card or moving money to savings? That's a transfer between your own accounts, not spending: choose Transfer.")
                    } else {
                        tr("Paying a card or moving money to savings? That's a transfer between your own accounts, not spending: pick the other account as the payee.")
                    },
                ),
                stop("split", tr("One payment for several things, like groceries and a gift? Split it, and each part comes out of its own category.")),
                stop("cleared", tr("Mark it cleared once your bank shows it. Reconcile checks the cleared ones against your bank's balance.")),
            ],
        },
        Tour {
            page: "account",
            title: tr("Adding an account"),
            stops: vec![
                stop(
                    "type",
                    tr("Budget accounts, like checking, savings, cash and credit cards, hold the money you plan with. Tracking accounts, like investments or a mortgage, only count in your net worth. Moving an account between budget, credit card and tracking later means making a new one."),
                ),
                stop("balance", tr("Its balance to start from: for a new account, what your bank shows today. For a card or loan, enter what you owe.")),
                stop("netWorth", tr("Leave it on to count this account in your net worth. Turn it off for money you aren't counting on yet, like a loan to a friend.")),
            ],
        },
        Tour {
            page: "target",
            title: tr("Setting a target"),
            stops: vec![
                stop(
                    "behavior",
                    tr("Set aside puts the whole amount in every period. Refill up to tops it up, counting what's left. Maintain keeps at least that much. Reach by a date saves up to it by then."),
                ),
                stop("amount", tr("How much each period, or the total to reach.")),
                stop("repeat", tr("How often it comes round. For a yearly bill, each month asks for its share, so it's all there when the bill comes.")),
                stop("due", tr("When it's due. What it still needs this month shows on the category, and Fund targets can fill it.")),
                // Request 59: "Change from a later month…" and the changes ahead.
                stop("changes", tr("A change from a later month gives the target a new amount from that month on; earlier months keep the target they had. An older UrBudget shows the earlier target in those months.")),
            ],
        },
    ]
}

fn task_words() -> Vec<TaskWords> {
    let task = |id, title, hint, done| TaskWords { id, title, hint, done };
    vec![
        task("assignAll", tr("Assign all the money"), tr("Assign what's in Unassigned until it shows 0."), tr("All of it has a job. That's the whole method; the rest is keeping it that way.")),
        task("cover", tr("Fix the overspending"), tr("A category is red. Move money to it from one that has some left."), tr("You moved money from one plan to another. That's normal: the plan is a guess, and it bends.")),
        task("cardBuy", tr("Buy dinner by card"), tr("Add a purchase on the Credit card with the category Dining out."), tr("Dining out went down, and the card's payment category went up by the same amount: the bill's money is set aside.")),
        task("cardPay", tr("Pay the card"), tr("Add a transfer from the Everyday account to the Credit card."), tr("The payment category went down, and so did what you owe. Your spending didn't change: the purchases were already counted.")),
        task("cardOver", tr("Overspend on the card"), tr("Buy something by card for more than its category has left."), tr("Unassigned didn't move. The extra is new debt on the card, with nothing set aside for it.")),
        task("cashOver", tr("Overspend from the Everyday account"), tr("Spend more than a category has from the Everyday account, then look at next month."), tr("Next month, that category starts at 0 and Unassigned is lower by the overspending.")),
        task("savings", tr("Move money to savings"), tr("Add a transfer from the Everyday account to Savings."), tr("Unassigned and every category stayed the same: both accounts are in your budget. To save, assign money to Peace of mind.")),
        task("target", tr("Plan for a yearly bill"), tr("Give a category a target that repeats every year, or one with a date."), tr("It works out this month's share and shows it as needed.")),
        task("refund", tr("Get a refund"), tr("Add money coming in to the Everyday account, with a category."), tr("It went back into that category, not to Unassigned.")),
        task("ahead", tr("Assign next month early"), tr("Go to next month and assign some of what's in Unassigned there. If it shows 0 or less, take a little back from a category first."), tr("This month's Unassigned went down by the same amount: it's held for next month.")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn all(platform: Platform) -> Vec<Lesson> {
        tracks(platform).into_iter().flat_map(|t| t.lessons).collect()
    }

    #[test]
    fn lessons_are_unique_and_links_point_at_real_ones() {
        let ids: Vec<&str> = all(Platform::Android).iter().map(|l| l.id).collect();
        assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len(), "a lesson id is used twice");
        for term in glossary() {
            if let Some(lesson) = term.lesson {
                assert!(ids.contains(&lesson), "{} links to {lesson}", term.id);
            }
        }
        let tasks: Vec<_> = task_words().iter().map(|t| t.id).collect();
        let pages: Vec<_> = tours(Platform::Desktop).iter().map(|t| t.page).collect();
        for lesson in all(Platform::Android) {
            assert!(!lesson.cards.is_empty(), "{} has no cards", lesson.id);
            let cards: HashSet<_> = lesson.cards.iter().map(|c| c.id).collect();
            assert_eq!(cards.len(), lesson.cards.len(), "{} repeats a card id", lesson.id);
            if let Some(task) = lesson.task {
                assert!(tasks.contains(&task), "{} starts {task}", lesson.id);
            }
            if let Some(page) = lesson.tour {
                assert!(pages.contains(&page), "{} tours {page}", lesson.id);
            }
            if let Some(q) = &lesson.question {
                assert_eq!(q.answers.len(), 3);
                assert!(q.right < 3);
            }
        }
    }

    #[test]
    fn form_tours_are_the_three_forms_with_few_stops_each() {
        let forms = forms(Platform::Iphone);
        assert_eq!(forms.iter().map(|f| f.page).collect::<Vec<_>>(), ["transaction", "account", "target"]);
        for form in &forms {
            let ids: HashSet<_> = form.stops.iter().map(|s| s.id).collect();
            assert_eq!(ids.len(), form.stops.len(), "{} repeats a stop", form.page);
            assert!(!form.stops.is_empty() && form.stops.len() <= 6, "{} has {} stops", form.page, form.stops.len());
        }
        // Request 59: the target form's tour explains a change from a later month.
        let target = forms.iter().find(|f| f.page == "target").unwrap();
        assert_eq!(target.stops.iter().map(|s| s.id).collect::<Vec<_>>(), ["behavior", "amount", "repeat", "due", "changes"]);
        let learn = learn(Platform::Iphone);
        assert_eq!(learn.forms, forms);
        assert!(learn.glossary.iter().any(|t| t.id == "payee") && learn.glossary.iter().any(|t| t.id == "memo"));
    }

    #[test]
    fn a_cards_total_is_the_sum_of_the_rows_above_it() {
        // The apps draw a total under a rule, as a sum. A change (before → after) or a result
        // worked out some other way is a row instead.
        for platform in [Platform::Desktop, Platform::Iphone, Platform::Android] {
            for lesson in all(platform) {
                for card in &lesson.cards {
                    let Some(total) = &card.total else { continue };
                    assert!(total.before.is_none() && card.rows.iter().all(|r| r.before.is_none()), "{}/{}: a change isn't a sum", lesson.id, card.id);
                    assert_eq!(card.rows.iter().map(|r| r.amount).sum::<i64>(), total.amount, "{}/{}: the total isn't its rows' sum", lesson.id, card.id);
                }
            }
        }
    }

    /// The payoff lessons quote the engine: shared/fixtures/loan-payoff.json (checked against the
    /// engine by `loan_views` tests) and the X14 missed month (loan-funding-x14.json, by `funding`).
    #[test]
    fn the_payoff_lessons_quote_the_engines_fixtures() {
        let payoff: serde_json::Value = serde_json::from_str(include_str!("../../../../shared/fixtures/loan-payoff.json")).unwrap();
        let x14: serde_json::Value = serde_json::from_str(include_str!("../../../../shared/fixtures/loan-funding-x14.json")).unwrap();
        let expect = |name: &str, pointer: &str| {
            let case = payoff["cases"].as_array().unwrap().iter().find(|c| c["name"].as_str().unwrap().starts_with(name)).unwrap();
            case["expect"][pointer].as_i64().unwrap_or_else(|| panic!("{name} {pointer}"))
        };
        let lessons = all(Platform::Desktop);
        let card = |lesson: &str, card: &str| lessons.iter().find(|l| l.id == lesson).unwrap().cards.iter().find(|c| c.id == card).unwrap().clone();
        let amounts = |c: LessonCard| c.rows.iter().map(|r| (r.before, r.amount)).collect::<Vec<_>>();
        let split = card("payoff", "split");
        assert_eq!(amounts(split.clone()), [(None, expect("Minimum", "/current/schedule/0/interest")), (None, expect("Minimum", "/current/schedule/0/principal"))]);
        assert_eq!(split.total.unwrap().amount, expect("Minimum", "/quote/firstOpen/required"));
        assert_eq!(amounts(card("payoff", "more")), [
            (Some(expect("Minimum", "/quote/estimate/regularMonthly")), 45_000),
            (Some(expect("Minimum", "/quote/estimate/remainingInterest")), expect("Extra", "/quote/projected/remainingInterest")),
        ]);
        assert_eq!(expect("Minimum", "/current/months") - expect("Extra", "/projected/months"), 9, "the card says 9 payments sooner");
        assert_eq!(amounts(card("payoff", "date")), [(None, expect("Deadline:", "/quote/estimate/solvedMonthly")), (None, expect("Deadline:", "/quote/estimate/remainingInterest"))]);
        assert_eq!((expect("Deadline:", "/quote/estimate/paymentsLeft"), expect("Minimum", "/quote/estimate/paymentsLeft")), (24, 38), "the card says 24 instead of 38");
        let missed = x14["variants"].as_array().unwrap().iter().find(|v| v["name"] == "unscheduled").unwrap();
        let e = &missed["row"]["effectiveTarget"];
        assert_eq!(amounts(card("payoff", "missed")), [
            (None, e["arrears"].as_i64().unwrap()),
            (None, e["required"].as_i64().unwrap()),
            (None, e["unscheduledExtra"].as_i64().unwrap()),
            (None, -missed["row"]["available"].as_i64().unwrap()),
        ]);
        assert_eq!(card("payoff", "missed").total.unwrap().amount, missed["expected"]["needed"].as_i64().unwrap());
        let total = |name: &str| expect(name, "/total/interest");
        let only = payoff["cases"].as_array().unwrap().iter().find(|c| c["name"] == "Two debts, highest rate first").unwrap()["expect"]["/minimumsOnly/interest"].as_i64().unwrap();
        assert_eq!(amounts(card("debts", "compare")), [(None, only), (None, total("Two debts, highest")), (None, total("Two debts, smallest"))]);
    }

    #[test]
    fn the_right_answer_isnt_always_in_the_same_place() {
        let places: HashSet<_> = all(Platform::Desktop).iter().filter_map(|l| l.question.as_ref()).map(|q| q.right).collect();
        assert_eq!(places.len(), 3);
    }

    #[test]
    fn bank_texts_are_androids_and_tours_say_click_or_tap() {
        assert!(all(Platform::Android).iter().any(|l| l.id == "texts"));
        assert!(!all(Platform::Iphone).iter().any(|l| l.id == "texts"));
        assert!(!all(Platform::Desktop).iter().any(|l| l.id == "texts"));
        let row = |p| tours(p)[0].stops.iter().find(|s| s.id == "row").unwrap().text;
        assert!(row(Platform::Desktop).starts_with("Click"));
        assert!(row(Platform::Iphone).starts_with("Tap"));
        // Subcategory suggestions from bank texts are Android's too.
        let suggest = |p| all(p).into_iter().find(|l| l.id == "subcategoriesMore").unwrap().cards.into_iter().find(|c| c.id == "suggest").unwrap().text;
        assert!(suggest(Platform::Android).contains("Bank texts"));
        assert!(!suggest(Platform::Iphone).contains("Bank texts") && !suggest(Platform::Desktop).contains("Bank texts"));
        // Request 35: the budget's subcategory rows, added by a click on desktop and a tap on phones.
        let budget = |p| all(p).into_iter().find(|l| l.id == "subcategories").unwrap().cards.into_iter().find(|c| c.id == "budget").unwrap().text;
        assert!(budget(Platform::Desktop).contains("right-click"));
        assert!(budget(Platform::Iphone).contains("long-press") && budget(Platform::Android).contains("long-press"));
    }

    #[test]
    fn examples_that_show_a_sum_add_up() {
        let lessons = all(Platform::Desktop);
        let card = |lesson: &str, card: &str| {
            lessons.iter().find(|l| l.id == lesson).unwrap().cards.iter().find(|c| c.id == card).unwrap().clone()
        };
        let sums = |c: LessonCard| (c.rows.iter().map(|r| r.amount).sum::<i64>(), c.total.unwrap().amount);
        for (lesson, id) in [("numbers", "activity"), ("numbers", "available"), ("numbers", "fresh"), ("unassigned", "rest"), ("unassigned", "below"), ("unassigned", "later"), ("adding", "split"), ("subcategories", "labels"), ("subcategories", "receipt"), ("subcategories", "plain"), ("subcategoriesMore", "replace"), ("payoff", "split"), ("payoff", "missed")] {
            let (rows, total) = sums(card(lesson, id));
            assert_eq!(rows, total, "{lesson}/{id}");
        }
        // Money moved, not made: a cover's changes cancel out, and a card purchase moves exactly
        // its amount.
        let change = |c: LessonCard| c.rows.iter().map(|r| r.amount - r.before.unwrap_or(r.amount)).sum::<i64>();
        assert_eq!(change(card("overspend", "cover")), 0);
        assert_eq!(change(card("cardPay", "moves")), 0);
        // A4: changing a subcategory moves no money, and the breakdown adds up to Food's spending.
        assert_eq!(change(card("subcategories", "change")), 0);
        assert_eq!(card("subcategories", "plain").total.unwrap().amount, card("subcategories", "labels").rows[1].amount);
        // Covering a card overspend: what the category gets moves on to the payment category.
        let cover = card("cardOver", "cover");
        let moved = |r: &ExampleRow| r.amount - r.before.unwrap_or(r.amount);
        assert_eq!(moved(&cover.rows[0]), moved(&cover.rows[1]));
        // A dated target's share: what's left over the months to go.
        let t = card("bills", "target");
        assert_eq!((t.rows[0].amount - t.rows[1].amount) / 4, t.rows[2].amount);
    }

    #[test]
    fn each_pages_help_lists_only_lessons_and_words_its_platform_has() {
        for platform in [Platform::Desktop, Platform::Iphone, Platform::Android] {
            let learn = learn(platform);
            assert_eq!(learn.page_help.iter().map(|h| h.page).collect::<Vec<_>>(), ["budget", "transactions", "accounts", "reports"]);
            let lessons: HashSet<&str> = learn.tracks.iter().flat_map(|t| &t.lessons).map(|l| l.id).collect();
            let terms: HashSet<&str> = learn.glossary.iter().map(|t| t.id).collect();
            for help in &learn.page_help {
                assert!(help.lessons.iter().all(|id| lessons.contains(id)) && help.terms.iter().all(|id| terms.contains(id)), "{}", help.page);
            }
            // Every entry of the lists is on every platform today: none is lost.
            for (page, lessons, terms) in PAGE_HELP {
                let help = learn.page_help.iter().find(|h| h.page == page).unwrap();
                assert_eq!((help.lessons.len(), help.terms.len()), (lessons.len(), terms.len()), "{page}");
            }
        }
        let budget = &learn(Platform::Desktop).page_help[0];
        assert_eq!(budget.lessons, ["minute", "numbers", "unassigned", "overspend", "bills", "targets", "weekly"]);
        // An entry for some platforms only, or one a platform lacks, is left out of the others'.
        let only: &[HelpEntry] = &[HelpEntry { id: "texts", only: Some(&[Platform::Android]) }, shared("texts"), shared("minute")];
        let probe = |platform| {
            let learn = learn(platform);
            let has = |id: &str| learn.tracks.iter().flat_map(|t| &t.lessons).any(|l| l.id == id);
            only.iter().filter(|e| e.only.is_none_or(|o| o.contains(&platform)) && has(e.id)).map(|e| e.id).collect::<Vec<_>>()
        };
        assert_eq!(probe(Platform::Android), ["texts", "texts", "minute"]);
        assert_eq!(probe(Platform::Iphone), ["minute"]);
    }
}
