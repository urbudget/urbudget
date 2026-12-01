# Learn the method, part two: from a minute to knowing why

Status: built (2026-12-01) on `claude/learn-the-method-2`, in the engine and on desktop, iPhone and
Android; not released. Builds on [learn-the-method.md](learn-the-method.md), which shipped a
five-card lesson, a tour of Budget and six tips (`c827fd9`, on main). "How it's built" at the end
says what each app does and keeps.

## What's wrong with part one

It teaches the idea and stops there. The five cards say "give every unit a job" and "move money
when you overspend". They never say what the app will do when real life doesn't fit that idea.
Those surprises are where people give up on envelope budgeting:

| What people hit | What UrBudget does (engine) | Explained today? |
| --- | --- | --- |
| "I overspent and didn't cover it. Why did next month's Unassigned drop?" | A category starts next month at 0, and the cash overspending comes out of next month's Unassigned (`engine.rs:345`, `:425`) | Only on the website |
| "I overspent on my card, and Unassigned didn't change" | Card overspending isn't taken from Unassigned; it becomes card debt with nothing set aside for it (`engine.rs:332-337`) | A tooltip on desktop; one label on the phones |
| "Why did my card's category go up when I bought groceries?" | The funded part of a card purchase moves to the card's payment category (`engine.rs:276-331`) | The card tip links to the website |
| "I paid my card. Is that spending?" | It's a transfer: it uses the payment category and lowers the debt (`engine.rs:233-249`) | Desktop's payment dialog only |
| "I already owe 1,500 on this card" | Its payment category starts at 0 and shows the debt as needed (`engine.rs:359-369`) | Desktop's setup walkthrough only |
| "I moved 500 to savings. Why didn't my savings go up?" | Transfers between budget accounts change nothing in the plan; saving is assigning | Nowhere |
| "Where does my paycheck go? And a refund?" | Money in with no category is income for Unassigned; with a category it's a refund to it (`ledger.rs:33-38`, test `domain.rs:849`) | Nowhere |
| "Why does a transfer to my investment account need a category?" | Money crossing out of the budget is spending (`domain.rs:274-276`) | An error message |
| "Unassigned is negative" | More is assigned than there is money; typing an assignment isn't capped (`workflows.rs:363`) | "More is assigned than you have" |
| "I assigned next month's rent and this month's Unassigned dropped" | Money assigned in later months is held back from this one (`engine.rs:19-50`) | A notice on Budget |
| "Reconcile added a transaction" | A difference becomes "Reconciliation adjustment" in Unassigned (`domain.rs:516-577`) | The reconcile dialog |
| "Why is this target asking for 87.50?" | Needed is spread over the months left, and upcoming schedules raise it (`targets.rs:166-257`, `engine.rs:401`) | "87.50 needed" with no why |
| "Where's the purchase I dated next week?" | A typed future date becomes a scheduled transaction (`schedules.rs:433-507`) | Nowhere |

The app half is thin too. Part one's tour covers one page. Transactions, Accounts, Reports,
imports, rules, schedules, targets, sync and the assistant have no tour or lesson. Android has
no setup walkthrough and no checklist at all.

## The idea

People don't learn this by reading about it up front. They learn it when their own numbers
surprise them, and when they can try things where mistakes cost nothing. So part two adds
depth in three places:

1. **Where the surprise happens.** Every number that puzzles people can say how it was made,
   using their own figures. And the tips grow to cover the surprises as they happen.
2. **A place to go deeper.** A Learn page with short lessons in four tracks: the method, cards
   and debt, money moving, and using the app. Each lesson ends with a question to check
   yourself and, where it fits, a "Try it".
3. **A place to practise.** A practice budget with small tasks the app checks ("Pay the card
   and watch its category"), so the quirks are seen happen, not just described.

Then two pieces turn learning into a habit, which is what keeps people: **a first-month
journey** that follows the five milestones from first-budget-walkthrough.md, and **the weekly
check-in** that plan left for later.

Part one's rules stay: nothing opens by itself except the one tip card, everything closes in
one tap, the switch turns tips off, and nothing leaves the device.

## 1. "How is this worked out?" on every puzzling number

A small **Why?** beside the numbers people ask about. It opens a sheet that shows the sum with
the person's own figures, one sentence on what it means, one action, and a link to the lesson.

| Number | The sum it shows | What it says | Action |
| --- | --- | --- | --- |
| Unassigned | In your budget accounts 2,400.00 − In categories 2,335.80 − Held for January 0 − November's overspending 0 = 64.20 | "64.20 has no job yet. Give it one, or put it toward January." | Assign |
| Unassigned, below 0 | … = −120.00 | "You've assigned 120.00 more than you have. Take it back from a category, or wait until it arrives." | Take it back |
| A category's Available | From November 40.00 + Assigned 300.00 − Spent 264.20 = 75.80 | "75.80 left for Groceries. It stays here next month if you don't spend it." | Move money |
| …overspent in cash | … = −40.00 | "If December ends like this, Groceries starts January at 0 and the 40.00 comes out of January's Unassigned." | Cover it |
| …overspent on a card | … = −25.00, of it on Visa 25.00 | "This 25.00 isn't taken from Unassigned: it's new debt on Visa, with nothing set aside to pay it." | Cover it |
| A card's payment category | From November 0 + Assigned 300.00 + Card purchases covered 64.20 − Paid to Visa 0 = 364.20; Visa owes 1,564.20 | "364.20 is set aside for Visa. The other 1,200.00 is debt from before: put some toward it each month." | Make a payment |
| A target's "needed" | (in the category's sum) | "Its target still needs 87.50 this month", or "…for its target and the 600.00 scheduled" | Assign |

- The engine already has every term: desktop's inspector draws "How Available adds up" and the
  phones' Unassigned sheet lists Carried over and Income. This makes them one engine call,
  `guide::explain(budget, month, subject)`, returning `{ lines, total, says, action?, lesson? }`.
  The three apps show the same thing.
- Where: desktop on the inspector and the Unassigned popover; phones on the category sheet and
  the Unassigned sheet. Cash age is explained in Learn and the glossary instead.

## 2. Tips for the quirks, as they happen

Part one's six tips are for beginners on new budgets. Part two adds tips for the surprises
above. They fire on the event itself, so they're rare and always relevant. Each says what just
happened in this budget, what it means, and links its lesson. Each is shown once per device,
in the same card, under the same switch.

| Tip | Shown when (engine) | Says | Button |
| --- | --- | --- | --- |
| `cardOverspent` | A category is overspent on a card this month | Dining out went 25.00 over on Visa. That isn't taken from Unassigned: it becomes card debt unless you cover it. | Cover it |
| `overspendCarried` | Today's month had its Unassigned lowered by last month's cash overspending | November ended with Groceries 40.00 over, so December's Unassigned is 40.00 lower and Groceries started again at 0. | How overspending works |
| `cardDebt` | An on-budget card's opening balance is below 0 and its payment category holds less | You owe 1,500.00 on Visa from before. Its payment category starts at 0: put something toward it each month, starting with this month's payment. | Assign |
| `cardPaid` | First transfer to a card | Paying Visa is a transfer, not spending: it uses what's set aside in Visa's category and lowers what you owe. | Got it |
| `cardPaidShort` | A card's payment category is below 0 | You paid 300.00 more than Visa's category had. Unless you assign it now, it comes out of next month's Unassigned. | Assign |
| `savingsMove` | First transfer between two budget accounts where the other one is savings | Moving money to Savings doesn't change your plan: both accounts are in your budget. To save, assign money to a category such as Emergency fund. | How saving works |
| `refund` | First money in with a spending category | 30.00 came back to Clothing. Money in with a category goes back into it; pay and other income go to Unassigned. | Got it |
| `leftBudget` | First categorized transfer to a tracking account | 500.00 went to Brokerage, which isn't in your budget, so it counts as spending from Investing. | Got it |
| `negative` | Unassigned below 0 | You've assigned 120.00 more than you have. Take it back from a category, or wait until the money arrives. | Take it back |
| `ahead` | First assignment in a month after today's | You've started January. What's assigned there is held back from December's Unassigned. | Got it |
| `billSoon` | A scheduled outflow in the next 14 days is more than its category's Available | Rent (1,500.00 on the 1st) has 900.00 set aside. Assign the other 600.00 before then. | Assign |
| `yearly` | A category was overspent by more than three times what it has ever been assigned in a month | That looks like a bill that doesn't come every month. A target spreads it out: 600.00 a year is 50.00 a month. | Set a target |
| `toCategorize` | Five or more transactions need a category | 12 transactions need a category. Until they have one, your categories don't show what's left. | Categorize |
| `reconcile` | An account has 20 cleared transactions and has never been reconciled | Check Checking against your bank. Reconcile compares the balances and fixes any difference. | Reconcile |
| `monthEnd` | The last three days of the month, and Unassigned is above 0 | December ends in 3 days with 200.00 unassigned. Give it a job, or put it toward January to get ahead. | Assign |

- Order: anything that needs fixing first (`negative`, `cardPaidShort`, `toCategorize`, then the
  part-one `overspent`), then what just happened, then the rest. Still one card at a time.
- Part one's beginner tips keep the new-budget rule. **Open question**: should the quirk tips
  show on any budget? They only fire when the thing happens, and a person who has used YNAB for
  years may still not know UrBudget's card rule. (Recommended: yes, any budget.)
- Some of these are better as words in the form, at the moment of entering, not a tip
  afterwards: choosing a category for money coming in ("Money in with a category is a refund to
  it. Pay goes to Unassigned."), and a transfer to a tracking account ("This leaves your budget,
  so it needs a category"). Both get a line under the field on all three apps.

## 3. A Learn page

Help's "How budgeting works" becomes **Learn**: the lessons in four tracks, each lesson three to
six cards in the same player as part one, with the same drawn examples. A tick shows the ones
done on this device. The one-minute lesson stays first, and is still what the first screen and
the welcome tip open.

New in the player:
- **Before and after.** An example can show a step happening (Groceries 300 → 240, Visa
  payment 0 → 60) instead of only the result. Part one's `before` field already draws it.
- **Check yourself.** A last card with one question and three answers. A wrong answer says why;
  it's never graded or counted. For example: "Groceries is 40.00 over at the end of December and
  you don't cover it. What happens in January?" (a) Groceries starts at −40.00 (b) Groceries
  starts at 0 and Unassigned is 40.00 lower ✓ (c) Nothing.
- **Try it**, where the lesson has a practice task (section 4).
- **Read more**, to the matching part of the app's copy of the guide where there is one.

### The method

| Lesson | Teaches | Draws |
| --- | --- | --- |
| The method in a minute | Part one's five cards | as today |
| Three numbers | Assigned is what you put in this month; Activity what you spent; Available what's left, and it carries over. Assigning doesn't move money out of your account. | From November 40 + Assigned 300 − Spent 264.20 = 75.80 |
| Unassigned | It's the money in budget accounts that isn't in a category. Aim for 0. Below 0 means more is promised than exists. Money assigned to later months is held back. | Accounts 2,400 − Categories 2,335.80 = 64.20 |
| When you overspend | Cover it from a category with money left. If you don't: cash comes out of next month's Unassigned and the category restarts at 0; a card's becomes debt. | December Groceries −40 → January Groceries 0, Unassigned −40 |
| Bills that don't come monthly | True expenses: yearly, quarterly, irregular. A target works out the monthly amount. The kinds of target, each with one example. | Car insurance 600 a year: 50 a month, 12 months |
| Getting a month ahead | Assign next month from this month's leftovers until you live on last month's money. What cash age means. | December: January funded 1,800 of 2,400 |
| Irregular income | Budget the lowest month; fill categories in order when money comes. | A month of 2,000, another of 3,100 |
| The weekly check-in | Bring in spending, categorize, check balances, cover red, give new money jobs. Ten minutes. | The five steps |

### Cards and debt

| Lesson | Teaches |
| --- | --- |
| Paying by card | A card purchase moves its money from the category to the card's payment category, set aside for the bill. |
| Paying the bill | A payment is a transfer from your checking to the card, not spending. It uses the payment category and lowers the debt. |
| Debt from before | Enter the card with what you owe. Its payment category starts at 0 and shows the debt as needed: fund it a bit at a time. |
| Overspending on a card | With nothing left in a category, a card purchase is new debt. The category says "overspent on a card". Cover it to set the money aside. When a category is short, its money pays the cash spending first. |
| Paying more than is set aside | The payment category goes below 0, and that comes out of next month's Unassigned unless you assign to it first. |
| Loans and mortgages | A loan is a tracking account with a payment category. Record payment adds the interest. |

### Money moving

| Lesson | Teaches |
| --- | --- |
| Pay, refunds and paybacks | Money in without a category goes to Unassigned; with one, it goes back to that category. |
| Saving is a category | Moving money to a savings account changes nothing in the plan. Assigning to a savings category is what saves. |
| Budget and tracking accounts | Budget accounts hold the money you plan with. Investments, property and loans are tracked for net worth. Money moving out to them needs a category. |
| Starting today | The opening balance is what's there now. Spending before today isn't entered. A budget can start any day of the month. |
| Checking against your bank | Cleared, uncleared, reconciled. Reconcile, and what an adjustment does to Unassigned. |
| Dates in the future | A typed future date becomes a scheduled transaction. It doesn't count until its day, but it raises what its category needs. |

### Using UrBudget

| Lesson | Teaches | With |
| --- | --- | --- |
| Adding a purchase | Amount, payee, category, splits, cleared | Tour of the transaction form |
| Bringing in your bank's file | Import review, "Needs a category", approving, rules that remember payees | Tour of import review |
| Bills that repeat | Scheduled transactions, entering due ones, how they raise "needed" | Tour of Scheduled |
| Targets | The editor's kinds, Quick assign › Underfunded | Tour of the target editor |
| Reports | Spending, net worth, cash age, what each is for | Tour of Reports |
| Your accounts | Kinds, reconcile, closing an account | Tour of Accounts |
| Several devices | Sync, what's encrypted, backups | |
| The assistant | What it can and can't do, that it's an AI model you connect, what it sends | |
| Bank texts (Android) | Reading bank messages into transactions | |
| Coming from YNAB | Same rules, different names: Ready to Assign is Unassigned, Age of Money is cash age, the inspector is the category sheet. What imports and what doesn't (Monthly funding targets come in but can't be made here). | |

That's about 30 lessons, roughly 110 cards and 30 questions, each in English and Arabic. The
website's guides (credit cards, overspending, sinking funds, irregular income, paycheck) are
the starting copy, so the two say the same thing.

### Tours of every page

Part one's tour engine takes stops for any page. A **?** in each main page's header opens that
page's help: its tour, its lessons, and the words on it from the glossary. Tours for
Transactions, Accounts, Reports, Scheduled, Payees & rules and import review. The **?** is always
there; nothing starts by itself.

### Glossary

About 25 words, one or two lines each, searchable, at the end of Learn and in each page's
help: Unassigned, Assigned, Activity, Available, carried over, overspent, overspent on a card,
payment category, budget account, tracking account, transfer, refund, split, cleared,
reconciled, reconciliation adjustment, target, needed, underfunded, scheduled, cash age, hidden
category, Uncategorized, rule, Quick assign.

## 4. A practice budget

**Practice** is a budget to try things in: the sample budget (three accounts with a card, ten
categories), with one category overspent, marked Practice on every screen, never synced, reset with one tap.
A lesson's **Try it** opens it with a task bar at the top. The engine checks each task against
the budget and says what to notice when it's done.

| Task | Done when (engine) | Then it says |
| --- | --- | --- |
| Give every unit a job | Unassigned is 0 | All of it has a job. That's the whole method; the rest is keeping it that way. |
| Cover the overspending | No category below 0 | You moved money from one plan to another. That's normal. |
| Buy dinner by card | A card outflow categorized to Dining out | Dining out went down, and the card's payment category went up by the same amount. |
| Pay the card | A transfer to the card | The payment category went down and so did the debt. Your spending didn't change. |
| Overspend on the card | A category overspent on a card | Unassigned didn't move. Look at the card: the debt grew, with nothing set aside. |
| Overspend in cash, then look at next month | A category overspent in cash, and the next month opened | The category starts at 0, and next month's Unassigned is lower by the overspending. |
| Move money to savings | A transfer from checking to savings | Unassigned and every category stayed the same. Now assign to Saving for later. |
| Set a target for a yearly bill | A yearly target on any category | It worked out the monthly amount for you. |
| Get a refund | Money in with a category | It went back to that category, not to Unassigned. |
| Fund next month | An assignment in next month | This month's Unassigned went down by the same amount: it's held for next month. |

- Engine: `guide::practice_budget(currency, today)` builds it from `sample_budget`, and
  `guide::task(budget, id)` says whether a task is done.
- The person's own budgets aren't touched. Leaving Practice reopens the budget they came from.
- Each app already opens and switches budgets; Practice is one more budget in the library,
  shown apart and named in the app's language.

## 5. The first month, and the weekly check-in

**Your first month** replaces the iPhone's checklist and the desktop's setup card once setup is
done, and gives Android one. It follows the five milestones from first-budget-walkthrough.md,
each with its lesson:

| | Milestone | Done when (engine) | Lesson |
| --- | --- | --- | --- |
| 1 | Your money is in | There's a budget account, and the person ticked "That's all of them" | Debt from before |
| 2 | All of it has a job | Unassigned reached 0 | Unassigned |
| 3 | Spending gets in | Transactions entered on three days in a week, or one import | The weekly check-in |
| 4 | The plan bent | An overspent category was covered | When you overspend |
| 5 | A second month | Next month was funded | Getting a month ahead |

When all five are done, a **first month** summary replaces it once: what was planned, spent,
covered and carried into the new month. Then the card is gone for good.

**The weekly check-in**: one button on Budget, offered by the first-month card from milestone 3
on, that walks the routine in order and skips steps with nothing to do:

1. Bring in spending (the import page, or "Add what you spent this week").
2. Categorize (the "Needs a category" list).
3. Check one account against the bank (Reconcile), if it's been a month.
4. Cover what's red.
5. Give new money its jobs.

It ends with one line: "Done for this week. Groceries has 75.80 left for 9 days." On the
phones, the opt-in weekly reminder from first-budget-walkthrough.md opens it.

## Where the engine and the apps change

- `guide.rs` grows into a module:
  - `lessons()`, the tracks, lessons, cards and questions
  - `explain()`
  - `tip()` with the new tips
  - `practice_budget()` and `task()`
  - `milestones()`
  - the check-in's steps

  The content stays in the engine, so the three apps teach the same thing, and the Arabic goes
  in `i18n/arabic.rs`.
- Each app gets:
  - the Learn page
  - the explain sheet
  - a question card and a Try it button in the lesson player
  - the practice task bar
  - a **?** per page with more tour stops
  - the glossary
  - the first-month card and the check-in
- Kept on the device: the lessons done, tips seen, tasks done and the practice budget. Nothing
  new is sent, so the privacy answers don't change.

## Order of work

Each step ships on its own, on all three apps.

1. **Explain and catch the quirks**: the `explain()` sheet; the cards-and-debt and overspending
   tips (`cardOverspent`, `overspendCarried`, `cardDebt`, `cardPaid`, `cardPaidShort`,
   `negative`); the in-form lines; and the Learn page with The method and Cards and debt.
   This covers most of what the table at the top says people hit.
2. **The rest of Learn**: Money moving, Using UrBudget with page tours and the **?**, Coming
   from YNAB, the glossary, the questions, and the remaining tips.
3. **Practice**: the practice budget and its ten tasks.
4. **The habit**: Your first month, the first-month summary, the weekly check-in and the phone
   reminder.

## Small fixes found while looking

- The website's credit card guide says to give the payment category a "Monthly funding target",
  which the target editor only keeps for imported targets (`TargetFields.tsx:75`).
- The desktop README describes a five-step checklist; desktop shows the setup card.
- Paying a card more than its payment category holds is read from `engine.rs:305-307` to come
  out of next month's Unassigned, but no test covers it. Add one before the lesson says so.

## How we'll know

As in part one: the weekly cohorts by first-open date (`app_usage`, `kind = 'week'`) for copies
first opened before and after each step, with no new counts. Lessons done and tips seen stay on
the device.

## Open questions

1. Should the quirk tips show on any budget, or only new ones like part one's?
2. Practice as its own budget in the library, or tasks laid over the sample budget the person
   may already have open?
3. Questions at the end of lessons: in, or left out as too much like school?
4. Where should step 1 start: all three apps at once as part one did, or desktop first?

## How it's built (2026-12-01)

The open questions were settled by "do them all": quirk tips show on any budget (the engine
only raises them when the thing just happened), practice is the sample budget under the name
Practice, lessons end with a question, and all three apps ship together.

### The engine (`crates/urbudget-core/src/guide*.rs`)

| Call | Params | Returns | Where |
| --- | --- | --- | --- |
| `guideLearn` / `guide_learn` | `platform`: "desktop", "ios", "android" | `Learn { tracks[{id,title,lessons[{id,title,summary,cards,question?,task?,tour?}]}], glossary[{id,term,text,lesson?}], tours[{page,title,stops[{id,text}]}], tasks[{id,title,hint,done}] }` | `guide/content.rs`; no budget |
| `practiceBudget` / `practice_budget` | `month`, `today`, `currency?` | a budget (the sample, named Practice) | `guide/practice.rs`; no budget |
| `guideTip` / `guide_tip` | `month`, `today`, `seen` | `Tip?` with `amounts`, `months`, `categoryId?`, `accountId?`, `lesson?` | `guide.rs` |
| `guideExplain` / `guide_explain` | `month`, `subject`: `{kind:"unassigned"}` or `{kind:"category",id}` | `{ title, lines[{label,amount}], total{label,amount}, says[Phrase], action?, lesson, categoryId? }` | `guide/explain.rs` |
| `guideTasks` / `guide_tasks` | `month` (today's) | `[{id, done}]` | `guide/practice.rs` |
| `guideJourney` / `guide_journey` | `today`, `ticks` | `{ milestones[{id,title,text,done,action,other?,lesson?}], summary?: Phrase }` or null | `guide/journey.rs` |
| `guideCheckin` / `guide_checkin` | `today` | `{ steps[{id,title,detail:Phrase,done,action?,other?,accountId?,categoryId?}], closing: Phrase }` | `guide/journey.rs` |

`Phrase` is `{ text, amounts, months }`: the app replaces `{amount}`, `{amount2}`, `{amount3}`
with `amounts[0..3]` in its money format (bold), and `{month}`, `{month2}` with `months[0..2]`
("2026-10") as month names. A tip's `{month}` with no `months` is the month shown.

Action kinds (tips, explanations, milestones, check-in steps), each mapped to the app's own flow:
`lesson` (the minute lesson), `learn` (Learn at `lesson`), `tour` (Budget's tour), `cover` (cover
`categoryId`), `assign` (Unassigned's assign flow), `fund` (assign to `categoryId`), `target`
(`categoryId`'s target), `categorize` (what needs a category), `reconcile` (reconcile
`accountId`), `add` (a new transaction), `import` (import a bank file), `addAccount`, `tick`
(record the milestone's tick), `done` (nothing more).

### Every app

- **Help** (Settings on desktop, More › Settings on the phones): Learn (opens the Learn page),
  Tour of the Budget page, Weekly check-in, How this works (the website), Tips for new budgets,
  and on the phones Weekly check-in reminder.
- **Learn page**: Practice card at the top; the four tracks with each lesson's title, summary
  and a tick once done on this device; Glossary at the end (searchable; a term shows its text
  and a link to its lesson).
- **Lesson player** (part one's, generalized): the lesson's cards, then its question (three
  answers; choosing one marks it right or not and shows `why`); the last step offers Try it
  (`task`) or Show me around (`tour`) beside Done. A lesson is done once its last step is shown.
  The minute lesson keeps part one's endings when opened from the first screen or the welcome tip.
- **How it adds up**: lines, a rule, the total, the sentences, the action and Learn more. Desktop
  shows it in the inspector (category) and from the Unassigned popover; the phones in the
  category sheet and the Unassigned sheet.
- **Tip card**: as part one, with the new action kinds and placeholders.
- **Practice**: the Learn page's card makes the practice budget (or opens it) and remembers the
  budget to come back to. While it's open, a bar at the top of Budget shows the task (title,
  hint, "Task 3 of 10"), Tasks (all ten with ticks, any can be picked), Leave practice and Start
  over. When the engine says the task is done, the bar shows its `done` text and Next task. The
  practice budget is never synced.
- **Your first month**: a compact card on Budget under the tip card, in today's month, while
  `guideJourney` returns one and it hasn't been hidden: "Your first month · 2 of 5" and the next
  milestone with its action; open, all five with ticks. Milestones stay done once done. The
  apps record the `accounts` tick ("That's all of them") and the `moved` tick (any cover or move
  of money between categories). With all five done it shows the summary once, then never again.
  It takes the place of desktop's setup card once setup is done, and of the iPhone's checklist.
- **Weekly check-in**: a sheet with the five steps (a tick when done, the detail, the action),
  the closing line, and Done. From Budget's menu, Help, and the first-month card. The phones'
  reminder (off by default; Sundays at 18:00 local) opens it.
- **Page help**: a ? on Budget, Transactions, Accounts and Reports opens that page's tour (when
  any stop is on screen), its lessons and its words from the glossary.
- **In the transaction form**: money in with a category says it's a refund; a transfer to a
  tracking account says it needs a category.

### Tested (2026-12-01)

- Engine: 701 tests across the core and transport crates, 48 of them the guide's and the
  Arabic check (every lesson link resolves, examples add up, each tip fires and doesn't, each
  explanation's lines sum to the number shown, every practice task is done by doing it).
- Desktop: 1,092 tests; walked in a real window on a fresh data folder: How Unassigned adds up,
  a lesson to its question, Try it into Practice, a task ticking itself, Start over and Leave
  practice, the check-in, page help and the Transactions tour, in English light and Arabic dark.
- iPhone: 311 tests; walked in a simulator, English and Arabic, light and dark, every piece but
  tapping the reminder and doing a task by hand (both covered by tests).
- Android: 516 tests; walked on an emulator, English and Arabic, light and dark, including four
  practice tasks, the reminder (refused and allowed) and both form lines.
- Found and fixed on the way: the card-debt tip showing when the debt was covered; the first-
  month card on the sample and practice budgets; a tour outliving its page; "Start over"
  forgetting the budget to go back to; an overspent category also speaking of its target; the
  check-in calling never-checked accounts "checked"; Arabic gluing «لـ» onto names; dimmed
  answers; a cut-off Transactions title on the iPhone.

### Where the apps differ, on purpose

- **Practice** shows no tips and no first-month card on the phones, where the task bar takes the
  top of Budget; desktop keeps the tips (they teach there too) and hides only the first-month
  card, on Practice and on the sample budget alike.
- **How it adds up** on the phones leaves out the action the sheet already has as a button
  (Assign in the Unassigned sheet, Cover in a category's); desktop shows it in the inspector,
  where there's no such button, and opens the full sum for Unassigned from its popover.
- **A lesson from a tip** (or Try it) opens the lesson itself on the phones; desktop opens it
  inside Learn, with a way back to the list.
- **The Transactions tour** has no search stop on the iPhone, whose search field sits in the
  system bar and can't be pointed at.
- **Page help**: desktop has a ? on Budget, Transactions and Reports, and its accounts' tour
  comes from the accounts lesson (accounts are in the sidebar on every page); the phones have
  it on all four tabs, in the ⋯ menu where a ? would crowd the title.

### Kept on the device

| | Desktop (`localStorage`) | Phones |
| --- | --- | --- |
| Tips seen | `lb:guide:seen` | `guide.seen` |
| Lessons done | `lb:guide:lessons` | `guide.lessons` |
| Practice budget, and the one to go back to | `lb:guide:practice`, `lb:guide:practiceFrom` | `guide.practice`, `guide.practiceFrom` |
| Tasks done | `lb:guide:tasks` | `guide.tasks` |
| Milestones done, ticks, first month hidden (each per budget: the key ends `:<budget id>` on desktop, `.<budget key>` on the phones) | `lb:guide:milestones`, `lb:guide:ticks`, `lb:guide:journeyHidden` | `guide.milestones`, `guide.ticks`, `guide.journeyHidden` |
| Reminder | | `guide.reminder` |

Lists are comma-separated ids. None of it is synced.

### The apps' own words

| English | Arabic |
| --- | --- |
| Learn | تعلّم |
| Learn how budgeting works (Help row) | تعلّم طريقة الميزانية |
| Lessons on the method, cards and debt, and the app. | دروس عن الطريقة والبطاقات والديون والتطبيق. |
| Practice (a label: "Practice · Task 3 of 10") | التدريب |
| Practice budget | ميزانية التدريب |
| A budget to try things in, with tasks that check themselves. | ميزانية تجرّب فيها ما تشاء، مع مهام تتحقق من نفسها. |
| Try it | جرّبها |
| Check yourself | اختبر نفسك |
| That's right | صحيح |
| Not quite | ليس تمامًا |
| Glossary | المصطلحات |
| The words the app uses, in a line or two. | الكلمات التي يستخدمها التطبيق، في سطر أو اثنين. |
| Search the glossary | ابحث في المصطلحات |
| Learn more | اعرف المزيد |
| How it adds up | كيف يتكوّن |
| {done} of {total} | {done} من {total} |
| Task {step} of {total} | المهمة {step} من {total} |
| Tasks | المهام |
| Next task | المهمة التالية |
| Leave practice | اخرج من التدريب |
| Start over | ابدأ من جديد |
| All done: you've tried every task. | انتهيت: جرّبت كل المهام. |
| The practice budget isn't synced. | ميزانية التدريب لا تُزامَن. |
| Your first month | شهرك الأول |
| Next: {step} | التالي: {step} |
| Hide | إخفاء |
| Your first month is done | اكتمل شهرك الأول |
| Weekly check-in | المراجعة الأسبوعية |
| Five steps, about ten minutes. | خمس خطوات، في نحو عشر دقائق. |
| Weekly check-in reminder | تذكير بالمراجعة الأسبوعية |
| Sundays at 6 pm, on this phone. | أيام الأحد الساعة 6 مساءً، على هذا الهاتف. |
| A few minutes with your budget: bring in what you spent and give new money its jobs. (the notification) | دقائق قليلة مع ميزانيتك: أضف ما أنفقته وحدّد مهام المال الجديد. |
| Help with this page | مساعدة في هذه الصفحة |
| Tour of this page | جولة في هذه الصفحة |
| Lessons | الدروس |
| Words on this page | كلمات في هذه الصفحة |
| Money in with a category is a refund to it. Pay and other income go to Unassigned. | المال الوارد مع فئة يُعدّ استردادًا لها. أما الراتب وغيره من الدخل فيذهب إلى «غير المخصَّص». |
| This leaves your budget, so it needs a category, like spending. | هذا المبلغ يخرج من ميزانيتك، لذا يحتاج إلى فئة كالإنفاق. |
