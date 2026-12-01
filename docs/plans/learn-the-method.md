# Learn the method: an optional guide for people new to envelope budgeting

Status: built on desktop, iPhone and Android and in the engine (2026-12-01), on
`claude/learn-the-method`; not released. Follows
[first-budget-walkthrough.md](first-budget-walkthrough.md), which sets a budget up; this one
teaches what to do with it afterwards.

## Why

The setup walkthrough (desktop) and the getting-started checklist (iPhone) get a budget made.
Neither says why it works, and nothing in any app explains the method: "How this works" opens
the website. The moments where people give up on envelope budgeting come later, and the apps
are silent at each of them:

| Where people stop | What they think | What the app says today |
| --- | --- | --- |
| Before starting | "Budgeting is tracking what I spent" | Nothing; a link to urbudget.app |
| First overspending | "I failed, the budget is broken" | A red number |
| First paycheck after setup | "Now what?" | Unassigned goes up |
| First new month | "Do I start over?" | An empty month |
| First card purchase | "Why did my card category change?" | A number moves |
| A week without entering anything | Nothing; they've drifted | Nothing |

So the guide is three small things, each optional, each a minute or less, each at the moment it
helps, rather than a course up front.

## The three parts

### 1. How it works (the method in a minute)

Five cards, one idea each, with one running example drawn on the card. Next and Back, and Close
at any point. The example is the same small budget throughout, in the device's or budget's
currency: 1,000 in two accounts.

| | Title | What the card says | Drawn on the card |
| --- | --- | --- | --- |
| 1 | Budget the money you have | Start with what's in your accounts today, not what you expect to earn. | Checking 800, Savings 200: you have 1,000 |
| 2 | Give all of it a job | Put it in categories until nothing is left over. Unassigned shows what's left: aim for 0. | Rent 500, Groceries 300, Fun 150, Car insurance 50; Unassigned 0 |
| 3 | Spend, and move money when you need to | Each purchase comes out of its category. When one goes red, move money from another. Changing the plan is part of the plan. | Groceries 40 over, 40 moved from Fun |
| 4 | Get ready for big bills | A bill of 600 once a year is 50 a month. Set it aside monthly and the money is there when the bill is. | Car insurance: 50 a month, 12 months, 600 |
| 5 | When money comes in, do it again | New money lands in Unassigned: give it jobs, what's due soonest first. What's left in a category stays there next month. | Pay 1,200 arrives, Unassigned 1,200 |

The last card ends with the next thing to do where it's opened: **Create my budget** on the
first screen, **Show me around** on a budget, **Done** elsewhere.

Where it's offered:
- **The first screen**: a quiet link, "New to budgeting? See how it works · 1 min", under
  Create my budget. It replaces the "How this works" link there, which opened the website.
- **The welcome tip** on Budget (below).
- **Help**, always: Settings › Help (desktop), More › Help (phones). The website's guide
  stays there as its own row.

It never opens by itself.

### 2. Show me around (a tour of Budget)

Four or five stops on the Budget page, each a bubble pointing at the real thing, the rest of the
page dimmed. Next, and Close at any point; the page works as usual afterwards. Stops:

| | Points at | Says |
| --- | --- | --- |
| 1 | Unassigned | Money without a job yet. Select it to give it one. When it says 0, all of your money has a job. |
| 2 | A category's Assigned | What you've put in this category this month. Change it any time. |
| 3 | A category's Available | What's left to spend. Green is fine; red means overspent: select it to move money over. |
| 4 | Adding a transaction | Add what you spend, or import your bank's file. Each purchase comes out of its category. |
| 5 | The month | Each month starts with what was left in every category. Come back when money arrives. |

Desktop says "Click", the phones "Tap"; the stops point at each app's own controls. A stop whose
control isn't on screen (no categories yet) is left out.

Offered by the welcome tip and in Help. It never starts by itself.

### 3. Tips at the moment (one card on Budget)

One card at the top of Budget, in the current month, with one sentence, one button and a close.
Each tip is shown once per device (they're about what the person has learned, not the budget),
and only on a budget that is new: its first transaction or assignment is in the last three
months, or it has none. A budget imported from YNAB with years in it never shows them; the
sample budget does, which is the point of a sample.

The engine decides which tip, if any, a budget is at; the apps draw it. In order:

| Tip | Shown when | Says | Button |
| --- | --- | --- | --- |
| `welcome` | Always first on a new budget with accounts | New to envelope budgeting? Learn it in a minute, or take a look around this page. | How it works (and a link: Show me around) |
| `overspent` | A category's Available is below 0 this month | {category} is {amount} over. That happens to everyone: move money from a category that has some left. Changing the plan is part of the plan. | Cover it |
| `newMonth` | Nothing is assigned this month, and an earlier month had assignments | It's {month}. What was left in each category came with you. Now give this month's money its jobs. | Assign |
| `income` | Unassigned is above 0, money came in during the last two weeks, and something was assigned before it | {amount} came in and is waiting for a job. Give it one before you spend it, starting with what's due soonest. | Assign |
| `card` | A purchase on a credit card this month, and the card has a payment category | You paid by card, so the money moved from {category} to {card}. It's set aside for the bill. | How cards work |
| `allAssigned` | Unassigned is 0 and something is assigned this month | All of your money has a job. From here: spend from your categories, and give new money a job when it comes in. | Got it |

- Closing a tip marks it seen; so does its button.
- A tip isn't shown while the setup card is (desktop), or on another month than today's.
- `overspent`'s Cover it opens the app's cover flow for that category; `newMonth`'s and
  `income`'s Assign open Unassigned's move-money popover (desktop) or the Unassigned sheet (phones);
  `card`'s opens the Credit cards part of the apps' own copy of the guide
  (`/getting-started/app/#credit-cards`), the page every app may open: the full site's card
  guide links to checkout and names other platforms.

## Optional, all of it

- **Settings › "Tips for new budgets"**, on by default. Off: no tip cards (the welcome tip
  included). How it works and the tour stay in Help.
- Nothing opens by itself, nothing blocks the page, every piece closes in one click or tap.
- What's been seen is kept on the device (desktop `localStorage`, iPhone `UserDefaults`,
  Android `NativePreferences`), never synced or sent anywhere. The privacy answers don't change.

## The engine

`crates/urbudget-core/src/guide.rs`, so the three apps can't differ in what they teach:

- `guide::lesson()`: the five cards, in the language in use: `{ id, title, text, rows, total? }`,
  where `rows` and `total` are `{ label, amount, before?, tone? }` in cents (`before` drawn as
  "before → amount"; `tone` "positive", "negative" or "attention"). The apps draw them.
- `guide::tip(budget, month, today, seen) -> Option<Tip>`: the first tip in the table's order
  that applies and isn't in `seen`. `Tip { id, title, text, action, amount?, categoryId? }`.
  The text is in the language in use, with the budget's names filled in; `{amount}` and
  `{month}` are left for the app to fill in its own money and month formats.
- `guide::is_new(budget, today)`: the three-month rule.
- Read commands `guideLesson` and `guideTip` (`commands::read`, so both phones get them), and
  Tauri commands `guide_lesson` and `guide_tip`.
- Arabic in `i18n/arabic.rs`, by `docs/LOCALIZATION.md`.

## Each app

| | Desktop | iPhone | Android |
| --- | --- | --- | --- |
| How it works | A dialog | A sheet | A full-screen page |
| Tour | Bubbles over the Budget page | An overlay on Budget | An overlay on Budget |
| Tips | A card in the Budget page's pinned area, beside the setup card's place | A card at the top of the budget list | A card at the top of the budget list |
| First screen link | `Welcome.tsx` first run | `WelcomeView` | The new-budget welcome |
| Help and the switch | Settings › General | More › Settings | More › Settings |

## The apps' own words

The engine writes the cards and the tips. Each app's catalog has the rest, the same on all
three. Desktop says "Click"/«انقر» where the phones say "Tap"/«اضغط».

| English | Arabic |
| --- | --- |
| How budgeting works (the lesson's title and its Help row) | كيف تعمل الميزانية |
| The method in five cards, about a minute. | الطريقة في خمس بطاقات، في نحو دقيقة. |
| New to budgeting? See how it works (first screen) | جديد على الميزانية؟ تعرّف على طريقتها |
| 1 min | دقيقة واحدة |
| Tour of the Budget page (Help row) | جولة في صفحة الميزانية |
| Where things are on Budget, in five stops. | أماكن الأشياء في صفحة الميزانية، في خمس محطات. |
| Tips for new budgets (the switch) | نصائح للميزانيات الجديدة |
| A short tip on Budget at moments that matter, like your first overspending or a new month. | نصيحة قصيرة في صفحة الميزانية في اللحظات المهمة، مثل أول تجاوز للإنفاق أو بداية شهر جديد. |
| {step} of {total} (lesson and tour) | {step} من {total} |
| Next · Back · Done · Close · Create my budget · Show me around | existing entries; Show me around: جولة في الصفحة |
| Hide tip (the tip's close, for screen readers) | إخفاء النصيحة |

The tour's stops:

| Stop | English (phones) | Arabic (phones) |
| --- | --- | --- |
| Unassigned | Unassigned is money without a job yet. Tap it to give it one. When it says 0, all of your money has a job. | «غير المخصَّص» هو المال الذي لم تُحدَّد له مهمة بعد. اضغط عليه لتحدّد له مهمة. وعندما يصل إلى 0 يكون لكل مالك مهمة. |
| Assigned | Assigned is what you've put in this category this month. Tap it to change it. | «المخصَّص» هو ما وضعته في هذه الفئة هذا الشهر. اضغط عليه لتغييره. |
| Available | Available is what's left to spend. Green is fine; red means overspent: tap it to move money over. | «المتاح» هو ما تبقى للإنفاق. الأخضر يعني أن الأمور بخير، والأحمر يعني تجاوز الإنفاق: اضغط عليه لتنقل إليه مالًا. |
| Adding | Add what you spend here. Each purchase comes out of its category. | أضف ما تنفقه من هنا. تُخصم كل عملية شراء من فئتها. |
| Month | Each month starts with what was left in every category. Come back when money comes in. | يبدأ كل شهر بما تبقى في كل فئة. عُد عندما يصلك مال جديد. |

What's kept on the device: the switch and the tips seen (their ids, comma-separated). The
phones keep them as `guide.tips` (on unless "off") and `guide.seen`; desktop keeps the switch
with its other preferences (`lb:prefs`, `tips`) and the ids as `lb:guide:seen`.

## How we'll know

The apps count first opens and weeks in use, with no identifier, and nothing per step. The
admin page's weekly cohorts (`app_usage`, `kind = 'week'` by `cohort`) compare copies first
opened before and after the release with the guide: the share still opening the app in weeks 2,
4 and 8. No new counts, so nothing about privacy changes.

## Next, not in this change

- **A weekly check-in**: one button on Budget that walks the routine (bring in spending,
  categorize, cover red, assign new money), with the phones' weekly reminder from
  first-budget-walkthrough.md. The strongest habit-forming piece, and the biggest.
- **"Welcome back"** after a week or more without opening: what changed, and the one thing to do.
- The setup walkthrough on the phones (first-budget-walkthrough.md, steps 5 and 6).
