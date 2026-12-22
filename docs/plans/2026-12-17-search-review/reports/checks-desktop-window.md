# Release checks, desktop window · report (Request 57)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/desktop-window/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

> The `search_bench` example named below was removed on 21 December 2026; it is in Git history before that date.

The checks the desktop column couldn't run while the Mac's screen was locked (`reports/checks-desktop.md`), run in the real window: S02 again, S04, S05, S08 to S11, S13 to S15. Then the six things the iPhone/iPad and Android columns found, checked on the desktop.

**Where and on what:**
- Branch `worktree-agent-afbefe7705aa23142`, from `f1da76e6` (lead/merge then). S11 and the platform follow-ups ran after merging lead/merge at `f56f4fd7` (the binary was rebuilt at `d4833098`; nothing in Rust changed after that). Fixes are the commits listed below. The final commit adds this report.
- Mac (Darwin 27, arm64, 14 cores), Node 24.14.1. Real window: dev builds (`cargo build`, `devUrl` on a QA Vite server on ports 1434 and 1435, never 1420), each with its own `LOCAL_BUDGET_DATA_DIR` in the scratchpad and `URBUDGET_API=http://127.0.0.1:9`, so nothing could sync or reach a server. The baseline for S05 is `ce4c9093` (December without Search) in its own worktree and build.
- Data: synthetic only.
  - The search sample (SAR, today 18 Dec 2026), and a mixed-scripts copy with ألوان للمفروشات, İZMİR Pazarı, Isparta Fırın, Großmarkt STRASSE, おにぎり屋 and Ｆｕｌｌ Ｍａｒｔ (−72.40).
  - The A4 subcategory fixture at schema 3, and the subcategory lines fixture.
  - The release seed (`release-seed.mjs json --lang en --variant release`, today 18 Dec), with two bills added: a water delivery on the 26th and a paused magazine on the 22nd.
  - `shared/fixtures/search-engine.json`'s budget (two Fuel categories, Visa and Mastercard, VTI in two brokerages, two loans) plus a category and a payee named "Available". A copy of it adds a reimbursement linked to its expense, a split store credit and a saved payee default.
  - The shared 50,000-transaction workload (50,611 transactions, 52 keystrokes).
- **The machine was very busy throughout:** other sessions' simulators and emulator kept the load average between about 60 and 350 on 14 cores. Every timing below carries its load, and none should be read as the app's speed on a quiet machine.

**How the window was driven:** through the page, by the QA hook. Clicks are DOM clicks. Typing sets the field through its value setter plus an `input` event. Keys (⌘K, arrows, Tab, Escape) and composition are dispatched `KeyboardEvent`s and `CompositionEvent`s: real key presses were refused (`osascript is not allowed to send keystrokes`). Engine calls were recorded by wrapping the app's own bridge (`api.registerQuery`) and search transport (`setSearchTransport`): same commands, same replies, kept in memory only. React commits were timed through a DevTools hook stub in the QA Vite config. Before each step the window was brought to the front, and the screen-lock state was checked (unlocked throughout).

## Summary

| Check | Status | Evidence |
| --- | --- | --- |
| S02 Transfers | **Passed** | Global search and the Savings register both find only the 30 leg for `account:Savings Reserve` and only the 20 leg for `account:Savings Vault`. Plain "Reserve" on All accounts finds nothing. "Did you mean" keeps `account:` intact. Clearing, matching and reconciling one leg leave the other alone. |
| S04 Attention | **Passed** for December, January and November; **fixed** a labelling defect | The Budget page's Underfunded tab and search's attention read list the same categories with the same counts in all three months. Needs a category: the sidebar's mark (Rewards Card, 2) is search's 2. Fixed: the attention answer's seven links all read "Open". |
| S05 Register performance | **Failed** in dev builds: about 2× slower. **Passed** with an optimized engine and the register fix ("S05 and S15 with an optimized engine": p50 17 against 22 ms, p95 40 against 48 ms) | Rounds 2 and 3, like for like: baseline p50 85 ms, p95 146 ms; candidate p50 162 ms, p95 285 ms (1.9× and 2.0×) at a 1-minute load of 37–83. Half of the candidate's time is its `register_query` call. |
| S08 Subcategories | **Passed** | Food & Drinks Oct $55.00 (Groceries 40, Coffee 5, No subcategory 10); available $445 in the parent; card payment 45 owed, 45 set aside. Duplicate, archived and dangling references follow the resolver. |
| S09 Bills and loans | **Failed, fixed, passed** | The engine's figures were right. The desktop's sentences said "0 bills due" for 3, left the due date out of "Did I pay…?" and gave one loan's payment as everything owed. All fixed. |
| S10 Ambiguity and evidence | **Passed** after three desktop fixes; one engine observation | Plan, shared names, two Fuel, two cards and two loans resolve or ask. Fixed: two VTI holdings looked identical, a payee's receipts were said twice, a split credit counted twice. |
| S11 Destinations | **Passed** for what the seed holds, after two desktop fixes; 2 keys unreachable (engine); 6 unexecuted (no data in the seed) | All 128 desktop keys asked in the window on the release seed. 112 were offered by their name, an alias or a record's name, and 7 more by other words; each opened where it says. Phone-only destinations and First month are never offered, and neither are movement history, snoozing or forecast treatment by name alone. Movement history comes from "How it adds up" on a category. Snoozing and forecast treatment have no way in on the desktop. Fixed: the "looked again" notice vanished at once, and a bill's date link read "Open". |
| S13 Language and access | **Passed** for Arabic and English in the window; 12 locales unexecuted | RTL, large type, mixed scripts and digits, two quick language switches, arrows then typing, Tab both ways, composition, focus back after Escape. |
| S14 Privacy | **Passed** after two desktop fixes | No search wrote the budget. Offline throughout. Practice and update-required files left untouched. Fixed: "Show amounts in this answer" opened the answer; an empty library said part of a budget couldn't be searched. |
| S15 Search performance | **Failed** in dev builds for cold start and warm p95; Go to and Learn passed. **Passed** with an optimized engine (cold 452–508 ms, warm p95 54–55 ms, Go to and Learn p95 45–47 ms) | Cold first result 0.6–10.2 s depending on when search first opens after launch (target under 1 s). Warm p95 233 and 258 ms (target under 200). Go to and Learn p95 60–66 ms (under 100). Refresh after an edit sends an 11 KB patch. 511–530 MB with register and search open, against the baseline's 316–319 MB with the register. |
| Platform follow-ups | **Passed**, all six; one related Budget case found, not fixed | Back from a result returns to a report drill-down and to a register filtered from one. A saved view opens with its filters. ⌘K waits for the add row, Edit category, the target editor, a selection and a tour. Due within isn't on the desktop. Typing after Back adds to the end. Escape steps out of the account picker and otherwise closes search, as the plan says. Found: the Budget page's tab and selection aren't put back. |

## Fixes, each with its test

Each test fails without its fix. All are in `desktop/src/search`. No English was added or changed (`inventory/desktop-window-checks.md` lists the existing strings reused in new places).

1. **Answer sentences read the engine's figures** (`13181e2f`, S09). `billsDue` counted from a `count` figure the engine doesn't send ("0 bills due, $407.00 in all" for 3). `linkedEntry`/`noLinkedEntry` read the date from `date` instead of `due` (": linked entry", "No linked entry found for"). `loanOwed` showed the first loan's `required` instead of `totalRequired`/`totalArrears`/`totalExtra` ($320/$0/$0 instead of $655/$150/$65). Test: `answers.test.tsx`, "answer sentences read the engine's figures".
2. **Related links say where they go** (`220c7aed`, S04). The attention answer's links (one per group) and the `available`, `moves`, `payCard` and `shortBills` links all read "Open". They now use the group's name and the destination's own title. Test: `answers.test.tsx`, "related links say where they go".
3. **Holdings name their account; a payee's receipts said once; refunds counted by transaction** (`e9116c9c`, `8201cf43`, S10). Tests: `search.test.tsx` "tells two holdings of one symbol apart by their accounts"; `answers.test.tsx` "refunds" and "a payee's category".
4. **Showing an answer's amounts no longer opens the answer** (`6a774682`, S14). The reveal button sits in the row's cell and its click went on to open the row (Reports' Groceries dialog). Test: `search.test.tsx`, "masks amounts before the first paint…", extended: the dialog stays, nothing is resolved, the amount shows.
5. **No budget, no "couldn't be searched"** (`694d2745`, S14). With no budget open (access `noBudget`) the engine reports the budget's sources unavailable by design. The dialog then said "No matches so far. Some of your budget couldn't be searched." or "Some results may be missing." and offered "Try searching again". It now counts those sources only while a budget is open. Test: `search.test.tsx`, "with no budget, says no matches and nothing about a budget it couldn't search".
6. **"That result changed, so search looked again." stays until the person types** (`292753b3`, S11). The notice was cleared by the very query it asks again, so it showed for one frame. In the window, choosing "Forecast gaps" on a budget with none looked like nothing happened. Test: `search.test.tsx`, "keeps saying why it looked again once the page it asked for is in, until the person types" (fails without the fix at the check made 400 ms later).
7. **A bill's link to its next date says so** (`3a193baf`, S11). The engine's `occurrence` role had no label and read "Open" (the release seed's Student Loan payment). It now reads "Scheduled date", the title the desktop already gives `schedules.occurrence`. Test: `answers.test.tsx`, "related links say where they go", extended.

## Per check

### S02 Transfers (recheck)

Sample budget, the Checking → Savings move split into Vault 20 and Reserve 30.

- **Global search:** `account:Savings Reserve` → best match the `legs` transaction with lines `[legs:1]` (−30), memo "Reserve" matched. `account:Savings Vault` → `[legs:0]` (−20). `acct:sav reserve` → `legs:1`. "Reserve" and "Vault" on All accounts → "No matches". `account:Checking Mapel` → "Search for account:Checking Maple instead" (the prefix intact). `account:Savings Vualt` → no matches and no suggestion: allowed by the engine's rule, which only forbids field-changing corrections.
- **Opening it:** the Checking register, the `legs` row marked inspected, and only the 30 line marked (2.4 s). Nothing was selected and focus stayed on the page. It opens on the paying side (Checking), not on the Savings receiving row. Once, with the window behind another, the row was selected instead ("1 selected"). That didn't happen in three runs with the window in front.
- **Savings register:** empty field "1 transaction · 2 receiving rows". `account:Savings Reserve`, "Reserve", "30" and `is:red` → only the Reserve row. "Vault" → only the Vault row. "50" → both. Running balances 20.00 then 50.00.
- **Independent clearing:** toggling Reserve's cleared mark left Vault and the Checking side unchanged.
- **Bank matching:** a CSV into Savings with +30 and +20 on 14 Dec. Each row offered "Match: Move funds · Split 2" or "Split 1". After import, still 1 transaction · 2 receiving rows, Reserve cleared by its match, Checking unchanged.
- **Reconciliation:** Savings at 50.00 reconciled both legs. Checking's side stayed "cleared". Search still finds the Reserve leg afterwards.

### S04 Attention across surfaces

Release seed as of 18 Dec 2026.

| Month (as of) | Budget page, Underfunded tab | Search (attention read, `underfunded`) | Same? |
| --- | --- | --- | --- |
| December (18 Dec) | 3: Student & Personal Loans $230, Rewards Card $28.55, Coffee & Cafés $45 | 3: the same three, same amounts | Yes |
| January (1 Jan) | 14 | 14, the same categories and amounts | Yes |
| November (30 Nov) | 5: Student & Personal Loans $150, Rewards Card $320, Coffee & Cafés $85, Guilt-Free Fun $45, Dining Out $40 | 5, the same | Yes |

- The tab still counts on the client (`categoryState(...).status === "underfunded"`), and the engine counts `needed > 0`, so the two rules can still part. On this seed they agree in all three months: no category has a goal under review or an incomplete target, which is where they would differ (the engine lists those without counting them).
- Search's answer reads "Overspent: 1 · Underfunded: 3 · Overdue bills: 2 · Funding to review: 1 · Needs a category: 2 · Unapproved: 1 · Loans to review: 1". Its Underfunded link opens the Budget page on the Underfunded tab (selected, "Underfunded 3") showing exactly the three.
- **Needs a category:** the sidebar marks Rewards Card "2 need a category". Search's group has 2 transactions, both on `acc-card` (Rewards Card): SQ *CORNER COFFEE 0412 $5.40 and NEIGHBORHOOD MARKET #0091 $23.15. Its link opens All transactions filtered to exactly those two. The Budget page's banner says the same 2.
- Other months are read through the attention read with that month's as-of date. Search itself always answers for today.
- **Fixed:** the seven links under the answer all read "Open" (fix 2).

### S05 Register performance

- **Set up:**
  - Baseline `ce4c9093` and the candidate (this branch, lead/merge `f1da76e6` plus the fixes above; none touch the register), each in its own worktree, build and data folder.
  - The same `budget-50k.json` (50,611 transactions) imported into each, run one app at a time, alternating.
  - Each round types the workload's 52 keystrokes into All transactions' search field. First a calibration pass records, for each keystroke, the count the register settles on. Then two timed passes, then an edit pass, where the second keystroke of each phrase follows a click on the first row's cleared mark (an edit that saves at once).
  - A sample runs from setting the field to the last React commit once the count shows the calibrated value, React is idle (`pendingLanes` 0) and nothing commits for 60 ms. On the candidate it also waits for the `register_query` reply for that text. The window was brought to the front before each pass.
- **Rounds** (load is the 1-minute average before and after the two timed passes):

  | Round | Build | Load | Timed p50 | Timed p95 | Edit pass: from the click to the next keystroke settled, p50 / max | Edit pass, other keystrokes p50 / p95 |
  | --- | --- | --- | --- | --- | --- | --- |
  | 1 | candidate | 74 → 80 (15-min 180) | 426, 471 | 844, 822 | 3,077 / 7,868 | 333 / 617 |
  | 1 | baseline | 92 → 153 | spoiled | spoiled | 1,453 / 6,868 | 101 / 185 |
  | 2 | baseline | 68 → 49 | 79, 85 | 141, 142 | 1,480 / 1,943 | 100 / 186 |
  | 2 | candidate | 56 → 50 | 151, 174 | 325, 284 | 1,024 / 3,963 | 180 / 352 |
  | 3 | baseline | 42 → 36 | 86, 87 | 153, 154 | 1,879 / 3,016 | 117 / 241 |
  | 3 | candidate | 83 → 66 | 147, 147 | 285, 285 | 936 / 5,542 | 190 / 431 |

- **Round 1 doesn't count, for either build:**
  - On the baseline the calibration read the first phrase ("M", "Ma", "Mark") before the register had added its 2,700 scheduled rows. The timed passes then waited for counts that never came (4 timeouts a pass).
  - The calibration now reads the count again after 1.5 s; every later round had no timeouts.
  - The candidate's round 1 ran straight after its import, in the same app run, with the 5- and 15-minute load at 125–180.
- **Result (rounds 2 and 3, 208 timed keystrokes each):** baseline p50 85 ms, p95 146 ms; candidate p50 162 ms, p95 285 ms. The candidate is 1.9× at p50 and 2.0× at p95. The gap holds in round 2, where the two loads were alike (49–68 and 50–56). S05 requires no p95 regression, so it **fails**.
- **Why:** the candidate's `register_query` call alone took p50 82 ms, p95 229 ms, max 341 ms (212 calls, round 2). Per keystroke, the candidate commits the field, then the deferred text, then sends `register_query` from an effect, then renders the matches (`useRegisterMatch.ts`): a round trip and one more render than the baseline, which filters inside one deferred render.
- **Edits:** the keystroke after an edit settled in p50 1,550 ms on the baseline and 936 ms on the candidate (14 each; max 3,016 and 5,542). Both include saving the 50,000-transaction budget; no keystroke was lost or timed out.
- **Counts differ by design:** the candidate matches through the shared matcher, so a keystroke can match a different number of rows ("Ma": 12,678 against 12,381 on the baseline). The rows each build renders aren't identical.
- **Memory, All transactions open:** baseline 316–319 MB; candidate 272–308 MB on opening, 365–410 MB after typing.

### S08 Subcategories

A4 fixture at schema 3:
- "How much did I spend on Food & Drinks in October?" → $55.00 across 3. It opens Reports' breakdown: Groceries 40 (2), Coffee 5 (1), No subcategory 10 (1).
- Groceries $40.00 (2) and Coffee $5.00 (1) open All transactions' "Search results" with 2 and 1 transactions. The contributing split line isn't expanded or lit in that view; the contract asks only for membership.
- "How much is left in groceries?" and "…in coffee?" → $445.00 available in Food & Drinks (December), as `availableInParent`.
- "Why is my card payment short?" → 45 set aside, 45 owed, 0 short.
- "coffee" lists the child with its path, Everyday › Food & Drinks › Coffee. The archived "Old label" row is marked inactive.

Subcategory lines fixture (duplicate, archived and dangling references):
- coffee in October = $2.00 across 2 (`r-boundary`, `r-valid`).
- Food & Drinks = $11.00 across 8, equal to Reports' breakdown (Groceries 3.00, Coffee 2.00, Old label · Archived 1.00, No subcategory 5.00).
- "Copy one" (a duplicated id) and "Orphan" (deleted parent) find nothing, as the resolver says. "Stray" shows under Imported › Uncategorized.
- "snacks" asks which one (Snacks or "snacks "). The dialog shows the two choices and then the Categories group repeating the same two rows. That's the dialog's layout for every Choose one (also VTI and Fuel below), noted, not a defect.

### S09 Bills and loans

Release seed as of 18 Dec, with a water bill on the 26th and a paused magazine on the 22nd added.

| Question | Engine figures | Window, after fix 1 |
| --- | --- | --- |
| What's due in the next 7 days? | 18–25 Dec, total 407.00, count 3 (student loan 20th 250, streaming 21st 22, insurance 25th 135); arrears personal loan (28 Nov, 150) and auto loan | "3 bills due, $407.00 in all", 12/18/2026 to 12/25/2026 (it said "0 bills due"). The 26th and the paused bill are left out. |
| What's due today? | 18 Dec only, 0.00, arrears apart | One day, not widened |
| Which bills are short? | 1: student loan 80.00 | "1 bill is short", opens Bills to fund |
| Did I pay Shield Auto Insurance? | `noLinkedEntry`, due 25 Dec, 135 | "No linked entry found for 12/25/2026" (the date was missing) |
| Did I pay Mobile phone plan? | `linkedEntry`, 17 Dec | "12/17/2026: linked entry" (it read ": linked entry"); opens the register on the 17 Dec entry |
| When will I pay off Student Loan? | June 2031, 55 payments | Opens the Student Loan page: paid off Jun 2031, $185 due 20 Dec |
| When will I finish my loan? | Choose one of 3 loans | Asks |
| What do I owe this month? | totalRequired 655, totalArrears 150, totalExtra 65 | "$655.00 due this month, $150.00 overdue, $65.00 optional extra" (it said $320/$0/$0) |
| What do I owe on Personal Loan? | 150 due, 150 overdue | Same |
| Extra payment on Auto Loan | `loans.scenario` | Opens the scenario |

### S10 Ambiguity and evidence

Engine fixture plus "Available":
- **Plan:** "Plan" offers Set up a payoff plan, Export the plan for YNAB, Edit payoff plan, the practice task, the word and a lesson, each its own row. "payoff plan" and "export plan" each go to the one place. "plan billing" finds nothing (the desktop has no plan or billing page) and suggests "plan Filling", which is the engine's suggestion and not useful.
- **"Available":** the category, the payee and the word, each its own row.
- **Fuel:** two Fuel categories, told apart by their group (Everyday, Travel). "How much did I spend on fuel?" → Choose one. Engine observation: both rows read "Fuel 1", because the engine gives an ordinal to every category whose name repeats anywhere, and both are first in their group. The path already tells them apart, so the ordinal adds a misleading "1". "How much did I spend on Travel › Fuel?" finds nothing: the path isn't understood as a subject.
- **Cards:** "Visa" → the account and its payment category. "Why is my card payment short?" → Choose one, Visa or Mastercard.
- **Loans:** "When will I finish my loan?" → Choose one, Mortgage or Car loan.
- **VTI in two brokerages:** **fixed** (fix 3). Both rows read "VTI · Holding" with only their values to tell them apart; they now name Brokerage A and Brokerage B.
- **Payee default and evidence:**
  - Before fix 3: "What would Maple Market get?" said "Today Maple Market gets Groceries (from its receipts). Its receipts were saved in Groceries, Groceries."; it now stops after the first sentence.
  - With a saved default of Household and receipts in Groceries: "Today Maple Market gets Household (its saved default). Its receipts were saved in Groceries."
  - A payee with no category: "Corner kiosk has no category yet."
- **Credits:**
  - "Where did my refund go?" lists the month's credits.
  - The one linked to its expense (Colleague payback → Team dinner) offers "Reimburses", which opens Team dinner. The unlinked ones (Grove refund, Store credit) offer nothing: no pairing is made up.
  - **Fixed** (fix 3): a store credit split across two categories made "4 refunds" for 3 transactions.
  - The refund sentence names its period and the row then repeats it ("1 refund in 01/12/2026 to 31/12/2026 01/12/2026 to 31/12/2026"): noted, not changed (it needs new English).

### S11 Destinations

- **How:** every destination of `shared/fixtures/search-destinations.json` listed for the desktop (128), in the candidate window on the release seed (today 18 Dec 2026, lead/merge `f56f4fd7`).
  - For each key: ask its English title, then up to two aliases. For a key that needs a record (`required`, plus `requiredOn.desktop`), then ask record names from the seed (Groceries, Rewards Card, Student Loan, Auto Loan and others).
  - Find the key wherever the page offers it (best match, a choice, a group's row or a row's Related link), click it, and record the page, the dialog, what has focus and the landing mark.
  - Before each key, the driver checked that search could open.
- **Offered and opened, 112 of 128,** by the first words tried. They landed as follows:
  - 17 on Reports at the named report.
  - 23 on the Budget page or its parts (Unassigned, Quick assign, Add a category, the hidden group, the target editor).
  - 13 on registers, filtered as named.
  - 32 on Settings & data at the named row.
  - 5 on Learn, 2 on Payees & rules, 3 on the import page.
  - 9 opened their dialog (Edit account, Pay a card, Reconcile, New budget, Budgets, Practice budget, Trash and others).
  - 50 put focus on the thing named; 35 lit their landing mark.
- **The account picker:** 10 actions open with a choice of account inside search (Close or reopen, Edit account, Card payment, Pay a card, Reconcile, and five loan actions). Choosing one, followed through for six, opens that account's form: Edit account for Everyday Checking, Pay Rewards Card, Reconcile Everyday Checking, Pay Auto Loan with focus on the amount.
- **Reached by other words, 7:**
  - `budget.explain` and `budget.moves`: "how does Groceries add up" gives the answer, and its Related "Movement history" opens Groceries' moves popover for December (`s11-moves-from-how-it-adds-up.png`).
  - `budget.group`: "Monthly Bills".
  - `transactions.query`: "See all matching transactions" under "Market" opens All transactions with "Market" in its field (12).
  - `transactions.savedView`: a saved view's name (follow-up 2 below).
  - `budget.categoryNote` and `accounts.note`: the seed has no notes. With one added to Groceries and one to Everyday Checking, the note's words find them.
    - The category note lands on the notes field, focused and marked.
    - The account note opens Edit account, but with focus on the account's name, not its notes (finding below).
- **Category-only keys (the lead's question):**
  - `budget.moves`, `budget.snooze` and `budget.forecastTreatment` are never offered by their names: title and every alias, 9 questions, none offered.
  - Movement history comes with a category, from "How it adds up". It isn't among a category result's own Related links (Spending this month, How it adds up, Activity, Target).
  - **Snoozing and forecast treatment can't be reached on the desktop.** No hit or Related link anywhere in the engine carries `budget.snooze` or `budget.forecastTreatment` with a category. Questions that name one find nothing at all: "snooze Groceries", "Groceries forecast treatment", "forecast treatment for Groceries", even "Groceries movement history".
  - The desktop's route for both (`onCategory("target")`) would open the target editor, which has both controls (`TargetFields`). Engine work; reported below.
- **Never offered on the desktop:**
  - The nine keys without the desktop: 4 phone-only destinations, First month, Widgets, Due within, Check-in reminder, bank messages. Asked by title and every alias, 27 questions, none offered (`s11-extra.json` in the run).
  - `account.billing` isn't offered: the billing capability needs a signed-in account, and the window is offline. That's correct.
- **Unexecuted, no data in the seed:**
  - `investments.holding`: no holdings ("VTI" finds nothing).
  - `investments.currencies`: no foreign-currency account.
  - `sync.review`: offline, nothing to review.
  - `imports.review`: nothing to review.
  - `savedViews.repair` and `transactions.savedViewRepair`: no broken view.
- **Search refused to open once:** after `budget.target` left the target editor open, ⌘K said "Save or cancel the edit first, then search." (the S06 guard, as designed). The sweep reloaded the window and went on.
- **Defects found:**
  - **Fixed (fix 6):** "Forecast gaps" on a budget with none.
    - The engine offers it by name in Go to. The desktop opens attention groups only from the shared read, and an empty group is "asked again", so the same row came back.
    - The notice that should say so vanished in the same frame (`s11-forecast-gaps-no-notice-defect.png`; after the fix, `s11-forecast-gaps-notice-fixed.png`).
    - The notice now stays, but the row still can't open: see the lead's item 6.
  - **Fixed (fix 7):** a bill's "Scheduled date" link read "Open".
  - **Reported (engine):** a schedule with no payee (the seed's Student Loan payment) has no name in search: an empty title. Its "Payee history" link carries `payee: ""`, which can't open, and search asks again (`s11-unnamed-bill-open-label-defect.png`).
  - **Reported (desktop, `routes.ts`, not fixed):** an account note's result opens Edit account with focus on the name. The category note lands on its notes field. `accounts.note` would need the account dialog to take an anchor.

### Platform follow-ups (the D column's notes for the iPhone/iPad and Android findings)

Checked in the candidate window on the release seed after merging lead/merge `f56f4fd7`.

1. **Back after a drill-down: passed** for both cases asked.
   - **From a report drill-down:** Reports › Spending › "All groups / Monthly Bills".
     - Search "Theme", open it (Settings & data), Back: search with "Theme".
     - Escape: Reports at "All groups / Monthly Bills".
   - **From a register filtered from a report:** Monthly Bills › Rent › Open in register gives All transactions with 1 Dec to 31 Dec, the "Report transactions" filter, "Back to Rent" and 1 transaction.
     - The same trip, and one to a transaction on another register ("Market", Rewards Card), both come back to that register with its filters, its count and "Back to Rent".
     - "Back to Rent" then opens the report's Rent dialog.
   - **Not asked, found:** the Budget page's own tab and selection aren't kept.
     - Steps: on Budget, the Underfunded tab (3 rows) with Coffee & Cafés selected and its inspector open. Search "Theme", open it, Back, Escape.
     - Result: Budget comes back on All (16 rows) with nothing selected.
     - Why: the window's origin (`App.tsx` `searchOrigin`) keeps the page, account, register filter, month and report, not the Budget page's tab or selection, and the page unmounts on the trip.
     - This is the desktop's version of iOS fix 13's Budget drill-down. Not fixed: it needs the Budget page to say its tab and selection and take them back (`BudgetPage.tsx`, `Guide.tsx`'s action, `App.tsx`), and the Budget page is being changed for its Underfunded count.
2. **Saved view result: passed.**
   - Saved "Card market runs" on Rewards Card with "Market" in its field (12 of the card's transactions).
   - From Budget, "Card market runs" offers the view. Choosing it opens Rewards Card with "Market" in the field, 12 transactions, and the Views button naming the view (`x2-saved-view-opened.png`).
3. **⌘K over an editor: passed** in every place tried. Each time: no search, the reason said, the draft and focus kept.
   - The inline Add transaction row with a payee and 12.34 typed: "Save or cancel the edit first, then search." The draft was then cancelled; 128 transactions as before.
   - Edit category with its name changed.
   - The target editor with 655.00 typed.
   - Two register rows selected: "Clear the selection first, then search.", still 2 selected.
   - The Transactions tour on step 1 of 3: "Finish or close the tour first, then search."
   - Captures: `x3-cmdk-*.png`.
   - The desktop's tour rows in search open Learn, not the tour itself, so a tour runs only when started from Learn.
4. **Due within: passed (not on the desktop).** The desktop has no Due within setting, and `settings.dueWithin` isn't a desktop key. "Due within", "due within", "bill warnings" and "short bill warnings" offer nothing.
5. **Typing after coming back: passed.**
   - After Back from a result, the field has focus with the caret at the end: 5 of 5 for "Theme", 6 of 6 for "Market".
   - Text inserted at the caret, as a key press puts it, gives "Theme x" and "Market x".
6. **Escape: passed, as the desktop's plan has it; differs from Android's fix.**
   - On the desktop, Escape is search's Back: Back's keys hand an open dialog's Back to its Escape (`ui/back.ts`).
   - Escape with the account picker showing returns to the results ("Reconcile"). Escape again closes search and gives focus back to the launcher.
   - After a trip, Escape closes search and puts the window back where search was opened (follow-up 1).
   - With a row's Related open, or a group expanded ("Show all 12"), one Escape closes search. It doesn't step back through Related, then the group, as Android's Back now does. The plan says "Escape closes search" on the desktop, so I left it; say if the desktop should step back like the phones.

The engine follow-up's two changes (a group's total including the best match, `transactions.needsCategory`'s `to` date) weren't checked here, as asked.

### S13 Language and access

- **Arabic:** `setPref("language", "ar")` turns the window right to left (`dir="rtl"`, `lang="ar"`) with the dialog mirrored. Search's own new strings ("Go to", "Best match", "Related", "See all matching transactions", the field's prompt) still show in English, pending translation, as `i18n/catalog.test.ts` expects.
- **Mixed scripts** (mixed-scripts sample, in Arabic):

  | Query | Finds |
  | --- | --- |
  | بقالة | The memo بَقَّالَة, with its diacritics |
  | ألوان | ألوان للمفروشات, payee and transaction |
  | `٧٢٫٤٠`, `７２．４０` and `72.40` | Both −72.40 transactions |
  | izmir and İZMİR | İZMİR Pazarı |
  | ısparta and ISPARTA | Isparta Fırın |
  | strasse and Großmarkt | Großmarkt STRASSE |
  | おにぎり | おにぎり屋 |
  | `Ｆｕｌｌ Ｍａｒｔ` and full mart | Ｆｕｌｌ Ｍａｒｔ |

- **Large type** (page zoom 1.3, as the capture harness emulates it): in Arabic the dialog and its rows fit the window (832 of 1360 px wide), with nothing clipped or overflowing.
- **Two quick language switches** while a query was on its way (typing, then en → ar 10 ms later and back 15 ms after that, both directions): the rows shown were in the final language, the direction followed, the field kept its text, and the replies carried the new language epoch.
- **Keyboard:** arrows moved the active row while focus stayed in the field, and typing went on at once. Tab cycled field → scope → Related → Close → field and Shift+Tab the reverse; it never left the dialog. Escape closed search and put focus back in the register's search field where search began.
- **Composition:** a query is sent mid-composition. That's allowed: Enter and Escape are what's left to the input method, by design. The final text's rows show.
- **Not executed:** the 12 other locales (their search strings aren't translated yet), screen readers, real key presses.
- **Finding, not fixed:** while amounts are hidden, an answer's "Show amounts in this answer" button isn't in the dialog's Tab cycle, so it can't be reached from the keyboard. The global Hide amounts setting still works.

### S14 Privacy

- **No write:** on the mixed-scripts budget, six searches with their pages opened (register, Reports, Budget) and six answers left `metadata` (revision 2, saved 15:51:17 UTC), `user_version` 3 and both files' times and sizes unchanged.
- **Offline:** the app process held no network socket. Every search, answer and page ran with the API pointed at a closed port.
- **Practice:** the practice budget, started from Learn. Searches there, and opening a practice task's result (it goes to Learn), left its revision, file and task progress unchanged ("Task 1 of 10").
- **Update required:** one budget's file was set to `user_version` 5 with the app stopped. The library then marks it `updateRequired`. Opening it is refused ("Couldn't open that budget: This database was created by a newer UrBudget version.") and the window stays on the open budget. The file's hash, `user_version` (5) and revision (1) were unchanged afterwards: nothing upgraded or wrote it.
- **Empty library** (a fresh data folder): the zero-query view offers only New budget, Budgets, Practice budget, Learn and Start here. Typing finds app places and Learn. **Fixed** (fix 5): until then a budget word said "No matches so far. Some of your budget couldn't be searched." and offered "Try searching again".
- **Hide amounts switched on mid-query:** the rows mask at once ("•••", "Amount hidden"), the field keeps its text, and search stays open. **Fixed** (fix 4): "Show amounts in this answer" opened the answer. Now it shows that answer's amounts. When the window goes to the background, search is covered and masked again; when it comes back the cover goes and the reveal has ended.
- **Memo previews and handoff:** with amounts hidden, a memo match reads "Matched memo" without the memo. Opening it lands on the register's row, inspected and not selected; the register shows that row's own memo, as it always does.
- **Logs:** the app's and Vite's logs hold none of the typed queries.

### S15 Search performance

Candidate only (the baseline has no search), on the 50,000-transaction budget, All transactions open, each round in a freshly started app.

| Measure | Round 1 (load 66 → 44) | Round 2 (load 22 → 20) | Target |
| --- | --- | --- | --- |
| Cold: dialog open | 23 ms | 27 ms | |
| Cold: `search_open` | 15 ms | 4,229 ms (12 s after the page loaded) | |
| Cold: first result | 620 ms | 4,944 ms | under 1 s |
| Warm, 104 keystrokes | p50 72, p95 233, max 537 ms | p50 105, p95 258, max 525 ms | p95 under 200 ms |
| Go to scope, 20 words | not measured (wrong tab name in the driver) | p50 54, p95 66 ms | p95 under 100 ms |
| Learn scope, 20 words | p50 51, p95 62 ms | p50 52, p95 60 ms | p95 under 100 ms |
| Refresh after an edit (3) | `search_refresh` 622–1,591 ms; answer 1.3–3.4 s | 204–2,463 ms; answer 1.1–3.9 s | |
| Patch sent by refresh | 10.8–11.3 KB | 10.8–11.3 KB | no ledger clone |
| Memory with register and search open | 511 MB | 530 MB | |

- **Cold start depends on when search first opens.** An earlier run of the same driver, right after launch at load 80, took 10.2 s to its first result:
  - `search_open` took 1.9 s.
  - The budget source then answered "loading" for 2.8 s more, with the dialog asking again every 300 ms (9 times).
  - The first query after that took 5.4 s on its own.

  In round 1 the session was already open (15 ms) and the first result came in 620 ms. The target is met only when search opens once the budget's index is already built. This is engine and session work; nothing on the desktop side waits needlessly.
- **Warm:** the slowest keystrokes are the short prefixes that match most of the ledger ("Ma" and "Mar": 320–540 ms). Long or rare phrases stay near the median.
- **Cancellation:** not really tested. The ten states ("c" … "cash wallet") were meant to go 5 ms apart, but the window's timers spaced them 45–60 ms. The dialog's 40 ms debounce still sent one query (for "cash wallet"), so there was nothing to supersede or refuse. The session tests cover a late reply being refused.
- **Concurrent save:** each refresh step's edit saves the 50,000-transaction budget while search refreshes. No error, and the answer came after the refresh, on the new revision.
- **No ledger clone per keystroke:** each keystroke's `search_query` carries only the query; the budget travels once with `search_open` (10.8 KB of context) and as an 11 KB patch with each refresh. Whether the engine clones anything internally can't be seen from the window. Memory with register and search open (511–530 MB) is about 120–150 MB above the candidate's register alone (365–410 MB), and about 200 MB above the baseline's register (316–319 MB).

## Window follow-ups

The defects above (6 to 9) and S11's, fixed after these checks. Each has a test that fails without its fix, except Escape's (7), which pins what already held.

1. **Snoozing and forecast treatment reach the desktop with a category** (defect 7).
   - Engine (`search/run.rs`): a category row links `snooze` (a target this month, not a card's payment category) and `forecastTreatment` (a target the Forecast can recast, or a choice saved on it). A query naming a category and one of its places, in either order ("snooze rent", "rent forecast treatment", "groceries movement history"), offers the place with that `categoryId`: a Go to row `destination:{key}:{categoryId}` under the category's path. Bare names are still the phones' only (`registry::NEEDS_ON`, now with `Spec::on_a_category`).
   - Desktop: `budget.snooze` opens the category's target editor on its "Snooze target this month" box, `budget.forecastTreatment` on its Forecast treatment field (`data-search-anchor` on both in `TargetFields.tsx` and `TargetEditor.tsx`). The links read "Snooze a target" and "Forecast treatment"; the row's detail is the category's whole path.
   - Phones: they already open both with a category. Android's links read as its Go to titles them (`RelatedTitles` in `SearchViews.kt`); iPhone's fall back to the handler's title already.
   - Tests: `search::checks::window_snoozing_and_forecast_treatment_come_with_a_category`; desktop `search.test.tsx` "opens snoozing and forecast treatment on the category's target editor…" and `anchors.test.ts` "lands snoozing and forecast treatment on their own fields…"; Android `SearchRoutesTest.aCategorysSnoozeAndForecastTreatmentLinksHaveTheirPlacesWords`.
2. **An empty attention group isn't offered by name** (defect 6). Go to leaves out the budget's own attention groups the read found complete and empty, as the attention answer leaves out their links and as a client's group with nothing to review is never offered. "Forecast gaps" on a budget with none offers nothing; a group with members is offered as before. Test: `search::checks::window_an_empty_attention_group_isnt_offered_by_name`.
3. **A scheduled payment with no payee is named** (defect 8). Rows, "Did I pay" choices and answers name it as the clients' lists do, from the engine's own catalog in the request's language: a transfer "Transfer: {account}"; any other "No payee" on the desktop (its Scheduled list) and "Scheduled transaction" on the phones (their Schedules page). It has no "Payee history" link. Test: `search::checks::window_a_schedule_with_no_payee_is_named_and_offers_no_payee_history`.
4. **Unapproved and Flagged are dated.** `transactions.unapproved` and `transactions.flagged` take an optional `to` (fixture regenerated): the attention answer's links carry the read's as-of day, Go to's the context's day, as Needs a category's do. The desktop opens the chip through that day, entered only (a scheduled template is unapproved to the matcher, so without it an overdue schedule was listed); without a day, the chip as before. Android and iPhone map `to` to the register's end day already: no phone change.
   - Tests: `search::checks::window_unapproved_and_flagged_open_through_the_day_they_count` (the register's chip through the day lists exactly the read's members; an entry dated later isn't); desktop `search.test.tsx` "opens Unapproved and Flagged through the day…" and `Register.test.tsx` "opens search's dated Unapproved on exactly what it counts…"; Android `SearchRoutesTest.unapprovedAndFlaggedOpenThroughTheDayTheEngineCounted`.
5. **An account note's result focuses the notes** (defect 9). `accounts.note` opens the account's form with `note: true`, and the form starts in Account notes. Tests: `search.test.tsx` "opens an account note's result on the account's notes"; `accounts.test.tsx` "starts in the notes when search opens an account's note".
6. **Budget keeps its tab and selection through a trip** (follow-up 1's finding). The Budget page tells the app its view (with an attention group's members) and selection; search's origin keeps them when it was opened on Budget, and closing search after a trip asks Budget to put them back (a `restore` budget action), selecting only categories still there. Test: `BudgetPage.test.tsx` "comes back from a trip through search with its view and selection".
7. **Escape** (follow-up 6). Kept: one Escape closes search with Related open or a group expanded; only the account picker closes first. `contract.md` section 4 now says the desktop's Escape closes in one step while Android's Back steps out. Test: `search.test.tsx` "closes with one Escape even with Related open or a group expanded".

No new user-visible English: the engine's names are its catalog's existing strings, the desktop's and Android's labels are their existing titles.

Phones: no Swift change. iPhone already opens both places with a category, titles an unknown related role by its handler, and maps `to` to the register's end day; `SearchRoutesTests`, `SearchRegisterTests`, `SearchWordsTests` and `SearchEngineTests` read the regenerated fixture and the engine's new links. Android's one change is the two related titles.

Commands for these follow-ups (from `crates/`, `desktop/` and `android/`):
- `cargo test -p urbudget-core search`: all pass but `every_locale_has_phrases_for_every_intent` (expected until translation). `cargo test -p urbudget-services search`: 12 pass (`a_newer_request_supersedes_a_running_one` failed once while the Android build ran, and passed alone and in the next full run).
- `npx vitest run src/search src/BudgetPage src/routes src/accounts.test.tsx src/registerHandoff.test.ts`: 11 files, 143 tests pass (S12's Back test failed once in a full run under load and passed alone and in the next full run). `src/Register.test.tsx`, the target editor's tests: pass. `npx tsc --noEmit -p tsconfig.json`: clean.
- `gradlew :app:testDebugUnitTest --tests '*Search*'` (JVM): 47 tests, 0 failures.

## S05 and S15 with an optimized engine

S05 and S15 above ran dev builds. Here they run again on release builds of both, and the register's extra render is removed.

**Set up:**
- **Builds:** `cargo build --release --manifest-path desktop/src-tauri/Cargo.toml` of `ce4c9093` (baseline) and `482b9288` (candidate, lead/merge then), each with its own `CARGO_TARGET_DIR` in the scratchpad.
  - No custom-protocol feature: each loads its frontend from its own QA Vite server (1436 and 1437), set at build time with `TAURI_CONFIG` `devUrl`.
  - Both with `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true`, as `npm run qa -- --release` builds (`desktop/scripts/qa/desktop.mjs`). Without it, a release build ignores `LOCAL_BUDGET_DATA_DIR` and `URBUDGET_API` and would open the Mac's own budget and reach urbudget.app. Optimization is level 3 and overflow checks are off.
  - The native benchmark shows the assertions cost nothing measurable in the matcher: p50 5.3 ms and p95 6.2 ms either way.
- **Frontends:** the baseline's own, and two candidates on the same candidate binary, served one at a time on 1437:
  - "candidate": `482b9288` as it was.
  - "fixed": `ebc108a1`, the change below.
- **Data and driver:**
  - The same workload: 50,611 transactions, 52 keystrokes, sha256 `6b267b9c…0537e`. Each build had its own data folder, with `URBUDGET_API=http://127.0.0.1:9`.
  - The window check's S05 driver: calibration, two timed passes, and an edit pass.
  - Typing and keys were simulated in the page as before (value setter plus `input` event; ⌘K dispatched). No real key was pressed.
  - Rounds were interleaved, with the order rotated each round.
- **The earlier dev builds weren't running an unoptimized matcher.** `[profile.dev.package."*"] opt-level = 3` in `desktop/src-tauri/Cargo.toml` applies to path dependencies too; a throwaway workspace confirmed it. So urbudget-core and urbudget-services were already at level 3. Only the desktop crate ran at level 0: its command glue, and the serialization and IPC code it instantiates. That glue is where the dev build's `register_query` lost its time: p50 82 ms from the page there, 7 ms here.

### The engine alone

- **Register matcher, native** (`register_bench`, the 52 keystrokes, resolving, querying and writing the reply's JSON):
  - Per keystroke: p50 5.3 ms, p95 6.2 ms, max 7.0 ms.
  - Prepare: 77–93 ms. Largest reply: 21.8 KB.
  - Load 24. At load 210: p50 6.2 ms, p95 7.2 ms.
- **`register_query` from the page,** the window check's way: the app's own `api.registerQuery` wrapped, one call per keystroke (104 per round).
  - Light load: p50 7 ms, p95 8–9 ms, max 22 ms.
  - Under synthetic load: p50 8–9 ms, p95 13–15 ms.
- **Search, native** (`search_bench`, load 13):
  - `search_open`: 6–8 ms.
  - Index ready 89–98 ms after the open; first budget result at 170–181 ms.
  - Warm typing: p50 6.7 ms, p95 9.5 ms.

### What changed (`ebc108a1`)

Each keystroke used to cost four steps (`Register.tsx`, `useRegisterMatch.ts`):
1. The field's render.
2. A deferred render of its text.
3. `register_query`, sent from that render's effect.
4. A render of the answer.

Both renders after the field's worked out the list. Now:
- **One engine call per keystroke:** the field's text is asked as it changes.
- **One list render per keystroke:** the last matches stay, marked not current, with the count busy, until the next arrive. The answer is set in a transition typing can interrupt.
- **No stale answer:** a reply to an older query is never shown after a newer one was asked.
- **Reset follows the answer:** the scroll and selection reset when another query's matches arrive (`match.key`), not on each keystroke.
- **Tests:** `useRegisterMatch.test.tsx` covers:
  - one call per change of the field, and only the reply to the query still asked is shown;
  - one register render per answer;
  - clearing asks nothing.

  All three fail on `482b9288`, which takes three register renders while typing and isn't busy while a reply is out.

### S05 rounds

Light load. Load is the 1-minute average before and after the timed passes, with the 15-minute average in brackets.

| Round | Build | Load | Timed p50 | Timed p95 | `register_query` p50 / p95 / max | Edit: click to the next keystroke settled, p50 / max (7) | Edit pass, other keystrokes p50 / p95 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | candidate | 4.0 → 3.8 (40) | 22, 21 | 45, 48 | 7 / 9 / 12 | 507 / 532 | 21 / 40 |
| 1 | baseline | 3.2 → 3.0 (35) | 22, 20 | 52, 54 | | 646 / 692 | 26 / 59 |
| 1 | fixed | 3.3 → 3.3 (31) | 17, 18 | 43, 39 | 7 / 9 / 9 | 492 / 522 | 17 / 47 |
| 2 | baseline | 2.9 → 3.1 (28) | 23, 21 | 46, 48 | | 561 / 620 | 23 / 50 |
| 2 | fixed | 2.9 → 3.0 (25) | 17, 17 | 42, 42 | 7 / 8 / 11 | 495 / 535 | 17 / 41 |
| 2 | candidate | 2.9 → 2.8 (22) | 22, 21 | 45, 46 | 7 / 8 / 13 | 488 / 521 | 21 / 43 |
| 3 | fixed | 2.8 → 2.7 (20) | 17, 18 | 44, 38 | 7 / 8 / 11 | 506 / 519 | 17 / 39 |
| 3 | candidate | 2.7 → 2.9 (17) | 21, 21 | 50, 48 | 7 / 8 / 22 | 498 / 524 | 20 / 43 |
| 3 | baseline | 2.7 → 2.8 (16) | 22, 23 | 50, 46 | | 572 / 635 | 24 / 49 |

All three rounds, 312 timed keystrokes each, no timeouts:

| Build | p50 | p95 |
| --- | --- | --- |
| Baseline | 22 ms | 48 ms |
| Candidate | 22 ms | 47 ms |
| Fixed | 17 ms | 40 ms |

**Under a synthetic load.** 28 busy processes ran on the 14 cores, alongside the other sessions' work. Timed passes only, two rounds, interleaved:

| Round | Build | Load | Timed p50 | Timed p95 | `register_query` p50 / p95 / max |
| --- | --- | --- | --- | --- | --- |
| L1 | baseline | 35 → 39 | 24, 23 | 52, 49 | |
| L1 | fixed | 66 → 68 | 20, 20 | 43, 42 | 8 / 13 / 16 |
| L1 | candidate | 72 → 71 | 26, 26 | 49, 53 | 9 / 14 / 15 |
| L2 | candidate | 62 → 66 | 24, 21 | 52, 48 | 8 / 13 / 16 |
| L2 | fixed | 48 → 47 | 21, 23 | 48, 42 | 8 / 15 / 16 |
| L2 | baseline | 43 → 43 | 24, 23 | 52, 53 | |

Pooled over 208 keystrokes each:

| Build | p50 | p95 |
| --- | --- | --- |
| Baseline | 24 ms | 51 ms |
| Candidate | 25 ms | 50 ms |
| Fixed | 21 ms | 43 ms |

macOS keeps the window's threads ahead of plain busy processes, so this load slows the app far less than the other sessions' simulators did.

**At load 230,** in a trial before the fix (one round, not counted):

| Build | Timed p50 | Timed p95 | `register_query` p50 / p95 |
| --- | --- | --- | --- |
| Baseline | 87, 93 ms | 159, 172 ms | |
| Candidate | 121, 108 ms | 222, 185 ms | 57 / 116 and 46 / 122 ms |

The unfixed candidate fell behind under heavy contention. The machine had quietened before the fixed frontend was ready, so it wasn't run at that load.

**Edits.** From the click to the next keystroke settled, at p50:

| Build | p50 |
| --- | --- |
| Baseline | 561–646 ms |
| Candidate | 488–507 ms |
| Fixed | 492–506 ms |

Where the fixed build's time goes, from the bridge and React commits:
1. The edit's render: 210–270 ms. The register works out its 50,000 rows again, as the baseline's does, where it takes 358–384 ms.
2. `register_prepare` for the new revision: about 160 ms, queued behind the edit's draft patch.
3. The query: 7 ms.
4. The answer's render: about 15 ms.

A later prepare could take the edit's patch instead of reading the whole revision again. That would be an engine change and is not made here.

**Rounds not counted:**
- The first set of three rounds. The baseline's data folder held a recovery draft left by a trial run that was stopped mid-save, so the baseline refused every edit-pass edit. Its typing matched the rounds above (p50 22–23 ms, p95 46–52 ms). The draft was removed, the driver now waits for a save before quitting, and all three builds ran again.
- The trial runs.

**Verdict: S05 passes with the fix.** Against the baseline on the same workload, at the same load:
- p50: 17 ms against 22 ms.
- p95: 40 ms against 48 ms.
- Under the synthetic load: 21 ms against 24 ms, and 43 ms against 51 ms.
- Every round's p95 is at or below the baseline's in the same round.

Without the fix the candidate equals the baseline at light load (p50 22 against 22 ms, p95 47 against 48 ms). It was 1.2–1.4× slower at load 230.

### S15 rounds

The fixed frontend: its search code is the candidate's. All transactions was open, and each round ran in a freshly started app.
- **"Launch":** ⌘K as soon as All transactions shows, about 3.6 s after the app starts.
- **"Settled":** ⌘K once React has been quiet for 3 s and then 20 s more.
- **First result:** the commit that shows the first page whose budget source is complete. The trials are when the dialog asked: a "loading" answer, then the complete one and how long it took.
- **Warm:** the 52 keystrokes twice, with the dialog's 40 ms debounce included. Go to and Learn are 20 words each.

| Round | Mode | Load | Dialog | `search_open` | First result (trials) | Warm p50 / p95 / max | Go to p50 / p95 | Learn p50 / p95 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | launch | 3.4 | 5 ms | 48 ms | 497 ms (loading at 95; complete at 398, in 96) | 52 / 55 / 122 | 43 / 45 | 44 / 47 |
| 1 | settled | 3.3 | 6 ms | 6 ms | 452 ms (54; 357, in 93) | 52 / 54 / 57 | 43 / 45 | 44 / 46 |
| 2 | launch | 4.7 | 7 ms | 52 ms | 508 ms (101; 404, in 100) | 52 / 55 / 64 | 43 / 45 | 44 / 47 |
| 2 | settled | 3.5 | 7 ms | 7 ms | 452 ms (55; 357, in 92) | 52 / 54 / 56 | 43 / 45 | 44 / 47 |
| 3 | launch | 4.7 | 4 ms | 49 ms | 502 ms (96; 398, in 101) | 53 / 55 / 109 | 44 / 45 | 44 / 47 |
| 3 | settled | 4.4 | 7 ms | 7 ms | 456 ms (55; 358, in 94) | 52 / 55 / 56 | 43 / 45 | 44 / 46 |

**What the cold result waits for.** Nothing waits on a lock or on work it doesn't need. In order:
1. `search_open` returns with the budget "loading": 48–52 ms right after launch, behind the launch's own reads in the bridge queue; 6–7 ms once settled.
2. The index builds on its own thread in about 90 ms (native).
3. The dialog asks again only 300 ms after its first try (`SearchDialog.tsx`). About 200 ms of the cold result is that wait, after the index is already built.
4. The first complete query then takes 92–101 ms, against 9 ms warm, while it fills the session's answer caches (about 80 ms natively).

At load 113–187, in trials before the fix with the same engine, the first result came in 0.78 s and 3.96 s. In the 3.96 s trial:
- `search_open` took 1.3 s.
- Three tries came back "loading".
- The first complete query took 1.6 s.

That is CPU starvation, not a lock.

Nothing was changed here. Asking again after about 100 ms instead of 300 would bring the cold result to about 0.3 s, but the dialog is outside this change's scope. The caches belong to the answers.

**Verdict: S15 passes.**

| Measure | Result | Target |
| --- | --- | --- |
| Cold first result | 452–508 ms | under 1 s |
| Warm budget p95 | 54–55 ms | under 200 ms |
| Go to p95 | 45 ms | under 100 ms |
| Learn p95 | 46–47 ms | under 100 ms |

The window check's misses came from the dev build and the load.

**Commands** (from `crates/` and `desktop/`, after merging lead/merge at `29e0801c`):
- `CARGO_INCREMENTAL=0 cargo test -p urbudget-core register`: 14 pass.
- `CARGO_INCREMENTAL=0 cargo test -p urbudget-core search`: 81 pass, and `every_locale_has_phrases_for_every_intent` fails, as expected until translation (no Rust changed here).
- `npx vitest run src/useRegisterMatch src/register src/search src/Register src/subcategoryRegister src/savedViewsSchema2 src/privacySweep.register --testTimeout=60000`: 15 files, 239 tests pass, the typing bench skipped. This includes `Register.test.tsx`'s dated Unapproved test for the `entered` flag.
- `npx tsc --noEmit -p tsconfig.json`: clean.

## Defects for the lead

1. **Engine (S10):** categories whose name repeats in different groups all get ordinal 1 ("Fuel 1" twice). Give the ordinal only where the path doesn't already tell them apart, or number them across groups.
2. **Engine (S10):** "plan billing" suggests "plan Filling".
3. **Engine (S04), unchanged:** the Budget page's Underfunded tab still counts by its own rule on the client. The counts agreed on the release seed in three months, so this is a risk, not an observed difference.
4. **Register (S05): typing into All transactions is about 2× slower than December's.** p95 285 ms against 146 ms on 50,000 transactions.
   - Half of it is `register_query` (p50 82 ms, p95 229 ms). The rest is the extra round trip and render in `useRegisterMatch.ts`.
   - Not fixed here: it's the shared matcher's cost and the hook's design, more than a check's fix.
5. **Engine (S15): cold start and warm p95.**
   - Search opened right after launch waited 1.9 s for `search_open`. Its budget source then stayed "loading" for 2.8 s more, and the first query took 5.4 s.
   - Warm p95 was 233 and 258 ms, against 200, with short prefixes the slowest ("Ma", "Mar").
6. **Engine (S11): attention groups are offered by name when they're empty.**
   - "Forecast gaps" on a budget with none is offered in Go to. The desktop opens attention groups member by member from the shared read and asks again when a group is empty, so the row can't open.
   - Since fix 6 the dialog says it looked again, but offers the same row.
   - Either the engine leaves an empty group out (as the attention answer's links already do), or the desktop opens the place itself for a group the read says is empty. The second would change the tested rule "a group that's gone is asked again".
7. **Engine (S11): snoozing and forecast treatment can't be reached on the desktop.** They need a category there, and nothing offers them with one (S11 above).
8. **Engine (S11): a schedule without a payee** has an empty title, and a "Payee history" link with `payee: ""` that can't open.
9. **Desktop, not fixed:**
   - An account note's result focuses the account's name, not its notes (`routes.ts`).
   - The Budget page's tab and selection aren't put back after a trip (follow-up 1).
   - Escape doesn't step back through Related and an expanded group like Android's Back (follow-up 6; the plan says it closes).

## Commands

- `npx vitest run src/search --testTimeout=60000` (in `desktop/`): 7 files, 55 tests, all passing at the final commit.
  - Before merging lead/merge, two tests failed at HEAD with or without these changes. One was the route matrix's `accounts.reconciledConfirm`; the other was S12's 1 s `waitFor` under load. The merge's desktop follow-up fixed the first, and the second passes.
  - None timed out.
- `npx tsc --noEmit -p .` (in `desktop/`): clean.
- `npx vitest run src/i18n/catalog.test.ts`: fails in every language, as before these checks. Search's English isn't translated yet (English-only rule). No new string came from these fixes.
- `cargo build --manifest-path desktop/src-tauri/Cargo.toml` (dev profile), each with its own `CARGO_TARGET_DIR` in the scratchpad: the baseline at `ce4c9093`, the candidate, and the candidate again after merging lead/merge `d4833098`.
- The window drivers (QA hook scripts, S05 and S15 timers, the S11 sweep) stayed in the scratchpad and were deleted with it.

## Captures

`captures/desktop-window/`, all synthetic, from the dev window, all 1150 px wide.
- S02: `s02-reserve-30-leg-lit`, `s02-bank-match-legs`.
- S04: `s04-attention-links-all-open-defect`, `s04-attention-links-fixed`, `s04-underfunded-opened-from-search`, `s04-needs-category-opened-from-search`.
- S09: `s09-bills-due-fixed`.
- S10: `s10-vti-holdings-with-accounts`, `s10-fuel-choose-one`, `s10-available-shared-name`.
- S11: `s11-moves-from-how-it-adds-up`, `s11-forecast-gaps-no-notice-defect`, `s11-forecast-gaps-notice-fixed`, `s11-unnamed-bill-open-label-defect`, `s11-bill-scheduled-date-fixed`.
- S13: `s13-arabic-rtl-digits`, `s13-arabic-large-type`.
- S14: `s14-reveal-opened-answer-defect`, `s14-memo-handoff-hidden`, `s14-update-required-refused`, `s14-empty-library-zero-query`.
- Follow-ups: `x2-saved-view-opened`, and `x3-cmdk-inline-add-refused`, `x3-cmdk-category-dialog-refused`, `x3-cmdk-target-editor-refused`, `x3-cmdk-selection-refused`, `x3-cmdk-tour-refused`. The ⌘K captures were taken after its toast had gone; they show the draft kept and no search.
