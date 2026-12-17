# Help · Help, guide and assistant guidance · wave 3 report

Requests 35 (Subcategories) and 36 (Loan payoff plans), and the help for this release's other
Requests (37–56: C01–C06, B01–B08, F05, F07, F08, F11, F16, F18, F19). All examples and test data
are synthetic: the plan's A4 Food, Groceries and Coffee, and the car and bike loans of
`shared/fixtures/loan-payoff.json` and `shared/fixtures/loan-funding-x14.json`.

## 1. Branch and commits

Branch `worktree-agent-a14a75aa6f3a0922f`, worktree `.claude/worktrees/agent-a14a75aa6f3a0922f`,
based on the integration commit `20b58fc9`. `818cac36` (06's payoff screens) is merged in, as
the coordinator asked. Nothing was pushed, and no PR was opened.

| Commit | Summary |
| --- | --- |
| `b6a4bd94` | Learn: subcategory lessons on the A4 example (Request 35) |
| `17da18c0` | Desktop: Learn more from a category's subcategories opens their lesson (Request 35) |
| `f672ca33` | iOS: Learn more from a category's subcategories opens their lesson (Request 35) |
| `f9a63b3e` | Android: Learn more from a category's subcategories opens their lesson (Request 35) |
| `b5037832` | Merge of `818cac36`. One conflict: the imports of `desktop/src/subcategoryEditors.test.tsx`. Both sides were kept. |
| `fd8ba960` | Learn: paying a loan off and several debts, on the engine's figures (Request 36) |
| `d8d3f93a` | Explain this number and the weekly check-in for linked loan targets (Request 36) |
| `0fa3e170` | Assistant guide: subcategories, payoff plans, Forecast, protection and hidden amounts (Requests 35, 36, 37–56) |
| `33332fac` | Desktop: Explain this number sees today, as Budget does (Request 36) |
| `2121cc9c` | iOS: Explain this number sees today, and the check-in's loan step opens Move money (Request 36) |
| `09fbbd50` | Android: Explain this number sees today, as Budget does (Request 36) |
| `f3364743` | Help: bank texts' subcategory can be picked in the row's editor (Request 35) |
| (this commit) | This report and `inventory/help.md` |

No Swift file was added, so neither `xcodegen` nor `project.pbxproj` was touched. No
`*.xcstrings` change is committed. No Android string was added.

## 2. Delivered

**Engine: Learn lessons** (`crates/urbudget-core/src/guide/content.rs`). Every app shows them through
its existing Learn renderer.
- **Subcategories** (`subcategories`, app track, after "Adding what you spend"). It uses the plan's A4
  example:
  - Food: Assigned 500, Activity −55, Available 445;
  - one receipt split into Groceries −45 and Coffee −5;
  - No subcategory −10 beside Groceries −40 and Coffee −5;
  - changing Coffee to Groceries moves no money;
  - archive and restore.
  Its question asks where a Food › Coffee purchase's money comes from.
- **More on subcategories** (`subcategoriesMore`):
  - deleting Coffee into Food (Food 475 and Coffee −15 make 460);
  - "Keep it as a subcategory";
  - payee and rule defaults (Android adds the bank-text review: keep the rule's subcategory, pick another, or choose No subcategory);
  - sync conflicts kept in a backup;
  - files (the register's CSV export leaves subcategories out; the Spending breakdown's own Export CSV keeps them; full backups keep them);
  - YNAB merge versus replace.
- **Paying a loan off** (`payoff`, cards track, after "Loans and mortgages"):
  - the plan;
  - interest first (60 + 290 = 350);
  - Extra each month (350 → 450 a month; interest until paid off 1,196.75 → 911.47; 9 payments sooner);
  - Pay off by (531.85 a month; 764.37 interest; 24 payments instead of 38);
  - a missed minimum (X14's February: unpaid 350, minimum 350, extra 100, set aside 200, needed 600);
  - a late payment.
- **Several debts** (`debts`):
  - Compare debts (interest: minimums only 1,335.70, highest rate first 1,033.44, smallest balance first 1,045.31);
  - "a comparison changes nothing";
  - two loans sharing one category;
  - Review payment lines;
  - Confirm paid off, with the credit that stays.
- **Glossary**: `subcategory` and `payoffPlan`, linked to the lessons above.
- **Where the numbers come from.** Every lesson number comes from the fixtures and is asserted
  there by `the_payoff_lessons_quote_the_engines_fixtures`. Every card's total is the sum of its
  rows. No lesson needed a case the fixtures don't have.

**Engine: Explain this number** (`guide/explain.rs`). This covers a category whose target is a loan plan (07's
effective target):
- what's set aside;
- what's held for an earlier due date and what's free;
- arrears, asked for first;
- the minimums and scheduled payments still needed;
- the optional extra, never past due and not carried over, or snoozed;
- covered;
- a membership mismatch;
- an incomplete plan;
- "A minimum payment is past due … Forecast lists it under Due now".

The lesson link is `payoff`. The action is Assign when something required, or an unsnoozed extra, is unfunded.
`explain_on` takes the day. The clients send today, so day rules such as a past-due minimum
match Budget's figures. Without a day it stays month-only, as before.

**Engine: weekly check-in** (`guide/journey.rs`). A loans step appears only in a budget with a payoff
plan on an open loan. It sits between Cover overspending and Assign, and asks for one of these, in order:
1. a category short for a minimum or scheduled payment, with past due said first (action `fund`, Assign, on the category);
2. a loan with a review or repair that needs a look (no action: the loan screen has the fixes);
3. a paid-off loan whose linked transfer still runs (Confirm paid off);
4. otherwise, done.

**Clients**
- **Desktop.** "Learn more" in the category panel's Subcategories section opens the lesson
  (`openLearn("subcategories")`). `guideExplain` sends `asOfDate` (bridge and Tauri). The check-in's
  `fund` action already opened Assign.
- **iPhone and iPad.** "Learn more" in the Subcategories page's footer opens the lesson in a sheet.
  `Guide.explain` sends `asOfDate`. The check-in sheet's `fund` action opens Move money into the
  category. Before this change it did nothing on iOS.
- **Android.** "Learn more" under the Subcategories editor's explanation opens the lesson.
  `rememberExplanation` sends `asOfDate`. The check-in's `fund` already went to `guideAct`.

**Assistant guide** (`crates/urbudget-services/src/assistant/guide.md`, 61 topics, up from 55)
- **New topics:**
  - `subcategories`: what they are, and the manager, picker, breakdowns, payee and rule fields and bank texts on each app. It also covers the Coffee question: the assistant finds the category's id with `get_setup`, then its subcategories' ids with `get_setup` and `parentCategoryId`, then reads `get_report` with `parentCategoryId` and the subcategory, or `find_transactions` with the category and subcategory.
  - `payoff-plan`
  - `forecast`: Due now and Forecast treatment.
  - `reconciled-protection`: F05.
  - `hide-amounts`: F16.
  - `saved-views`: F07.
- **Updated topics:**
  - `map`: the desktop sidebar's Cash, Credit, Tracking and Closed (C01/C04);
  - `learn`: F18's Day and Time, and the check-in's loan step;
  - `quick-assign`: F08;
  - `targets`: F11's treatment, and Edit plan for linked loans;
  - `categories`: deleting into a subcategory, and a plan's category;
  - `add-account`: C02's Money owed and Positive balance, and C06;
  - `credit-cards`: C03's source, and C05's rename;
  - `reconcile`, `loans`, `payees-rules`, `split-transaction`, `export-csv`, `ynab-import`, `bank-texts` and `search-filter`;
  - `widgets`: F19's Due within, and B08's overdue bills.
- **Tests** (`guide.rs`): its `EXPECTED` list has 61 ids, and nine new questions must find their entry.

**Getting started** (`web/public/getting-started/index.html`): unchanged. The page describes no step
that this release changes:
- adding a card "with today's balance" holds under C02 (Money owed is the default);
- paying a card from checking matches C03;
- the weekly routine and the YNAB paragraph stay true.

## 3. Contracts published

- `urbudget_core::guide::explain::explain_on(budget, month, subject, today: Option<&str>)`.
  `explain()` is `explain_on(…, None)`.
- Command `guideExplain` takes an optional `asOfDate` (`YYYY-MM-DD`). Tauri `guide_explain` takes `asOfDate`.
- Check-in step id `loans`, title "Check your loan payments":
  - action `{kind: "fund", label: "Assign", categoryId}` when short;
  - no action for "needs a look", paid off, or done.
- Lesson ids `subcategories`, `subcategoriesMore`, `payoff` and `debts`. Glossary ids `subcategory` and `payoffPlan`.
  Explanations of linked loan categories link to lesson `payoff`.
- Assistant guide topic ids: `subcategories`, `payoff-plan`, `forecast`, `reconciled-protection`,
  `hide-amounts` and `saved-views`.

## 4. Shared-file edits

Each hunk is small and opens Learn's lesson or passes today's date:
- `desktop/src/SubcategoryManager.tsx` (03a/08): imports `GraduationCap` and `openLearn`. After the explanation it adds a `link-button subcategory-learn` "Learn more".
- `desktop/src/subcategories.css`: one rule for `.subcategory-learn`.
- `desktop/src/subcategoryEditors.test.tsx`: imports `onGuideOpen`. One test: "opens Learn's subcategories lesson from Learn more".
- `ios/UrBudget/Screens/Budget/SubcategoriesView.swift` (03a): `@State lesson`. The footer's "Learn more" button (`subcategory-learn`) opens a `.sheet(item:)` with `GuideLesson`.
- `android/.../ui/SubcategoryViews.kt` `SubcategoriesEditor` (03a): `LocalGuide.current`. A `TextButton` "Learn more" (`subcategory-learn`) sits under the explanation.
- `crates/urbudget-core/src/commands.rs`: the `guideExplain` arm passes `asOfDate`.
- `desktop/src/bridge.ts` and `desktop/src-tauri/src/lib.rs`: `guideExplain` and `guide_explain` pass `asOfDate`.
- `ios/UrBudget/Screens/Budget/GuideLearn.swift` and `GuideJourney.swift`: `asOfDate`, and the `fund` case.
- `android/.../ui/LearnViews.kt` `rememberExplanation`: `asOfDate`.

## 5. Checks

None of the 92 primary checks is mine. My acceptance is the plan's help requirements and `guide.rs`'s tests.

| Check | Result | Evidence |
| --- | --- | --- |
| Assistant guide: every topic on every app, every bold label in that app's text, questions find their entries | passed | `cargo test -p urbudget-services assistant::guide`: 3 passed (61 topics; 29 ranking questions, 9 of them new) |
| Lessons quote the engine's fixtures exactly | passed | `guide::content::tests::the_payoff_lessons_quote_the_engines_fixtures` |
| Lesson cards add up; glossary links; Android-only bank-text card | passed | `cargo test -p urbudget-core --lib guide`: 55 passed |
| Explain this number for linked loans (missed minimum with or without a day, a later month's held money, snoozed extra) | passed | `explain::tests` (three new tests, inside the 55) |
| Check-in loans step (no plan: five steps; unmet minimum; needs a look; paid off with a running transfer; done after Confirm paid off) | passed | `journey::tests` (three new tests, inside the 55) |
| "Learn more" opens the lesson on desktop | passed | `subcategoryEditors.test.tsx` (in the 1,374 desktop passes) |
| "Learn more" on iPhone and Android, and the iOS check-in's `fund` → Move money | unexecuted | Compiled and covered by the suites below, but no test taps them. Visual checks are the lead's. |

## 6. Tests run

- **Rust**, from `crates/`: `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services`.
  - 1,370 passed, 3 ignored.
  - 1 expected failure: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`. This branch adds 115 keys to it (110 unique), listed in `inventory/help.md`.
  - Afterwards, the bank-text wording change was rerun with `guide` (55 passed) and `assistant::guide` (3 passed).
- **Desktop**: `npx tsc --noEmit -p tsconfig.json` had no errors. `npx vitest run` gave 1,374 passed and 13 expected failures (`src/i18n/catalog.test.ts`, one per language). No desktop key is new.
- **Tauri**: `cargo check --locked` in `desktop/src-tauri` passed. Its one warning (`StoreInstallStatus` never constructed) is not from this branch.
- **Android**: `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` ran 713 tests. The 1 failure is the expected `StringResourcesTest.everyStringIsTranslated`; no Android string is new here.
- **iOS**: `xcodebuild … -destination id=<UrBudget-help> -derivedDataPath build/dd … test` ran 519 tests with 0 failures (TEST SUCCEEDED).

## 7. UI references used

- **Desktop "Learn more":** the panel's existing `link-button` style with the `GraduationCap` icon, as other Learn links use, through `openLearn` (`guideState.ts`).
- **iPhone:** the `GuideLessonRequest` and `GuideLesson` sheet that other pages use, in a borderless footnote button.
- **Android:** `LocalGuide.current.openLearn`, with the `guide_learn_more` text button that other screens use.
- **Lessons, explanations and the check-in:** these use the existing card, row and step components, and add no new UI.
- **Amounts:** they go through each app's existing money formatting in Learn, so brief 10's privacy masks apply as they do to every lesson.

## 8. Outstanding work and dependencies

- **Translation (Gemini):** the 115 Rust keys in `inventory/help.md`. `web/scripts/app-guide.mjs` was not run; it runs after Gemini.
- **Brief 06's unfinished work.** At `818cac36` the lessons describe only what exists. Waivers, repair one-tap fixes and the phones' Forecast "Open plan" are not in any lesson.
  - The assistant guide's `payoff-plan` and `forecast` mention **Open plan** on the desktop only. When 06 adds it to the phones, add it to their steps.
  - The "Needs a look" buttons listed are those at `818cac36`. Update them if 06's repair actions rename them.
  - The check-in's "needs a look" step has no button. It relies on the loan screen's fixes, which 06 is still extending.
- **Lead's visual checks:** the three "Learn more" links, the four lessons, Explain this number on a linked loan category, and the check-in's loans step on each app.
- **The iOS check-in `fund` mapping** has no automated test. A tap test would need a simulator, which this brief doesn't drive.

## 9. Defects found elsewhere, and help–UI disagreements for Gemini

- **YNAB replace doesn't warn that subcategories are lost.** YNAB has none; the budget before is kept in a backup. No YNAB import screen mentions subcategories (`desktop/src/YnabImport.tsx`, `ios/UrBudget/Screens/Imports/YnabImportView.swift`, `android/.../ui/YnabImportDialog.kt`). The lesson and the assistant guide say it, but the screen doesn't.
- **iPhone's planner has no "What if" heading.** Desktop and Android show it; the iPhone's section is "Payoff planner". The lessons avoid "What if". The assistant guide uses it in bold only for desktop and Android.
- **01's inventory wording differs from the switch.** Its context for the edit-review message names the switch "Ask before changing reconciled entries"; the switch reads "Ask before reconciled entries change". The help quotes the switch.
- **Plan form labels.** The help quotes the visible "Pay" and its options ("More each month", "Enough to pay it off by a date"). The desktop select's accessible name is "How much to pay", and the planner's own field is "Pay off by". These are different controls, not a defect.
- **Fixed upstream.** Earlier in this work, Android's bank-text review could only keep or drop a rule's subcategory. At `818cac36` (`25bcb479`) a row's editor can pick any of the category's subcategories. The Android lesson card and the assistant guide were corrected to say so (`f3364743`).
