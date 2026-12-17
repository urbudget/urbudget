# 06 · The payoff experience · wave 3 report

Request 36 (the payoff experience) and Request 41 (C06: which accounts are loans). All data in tests and fixtures is synthetic.

## 1. Branch and commits

Branch `worktree-agent-a1863959a7a73701d`, worktree `.claude/worktrees/agent-a1863959a7a73701d`. It is based on the integration commit `1c45906d`, and the coordinator's `13468853` and `051f3a42` are merged in. Nothing was pushed or merged elsewhere.

| Commit | Summary |
| --- | --- |
| `bbd15656` | Engine: payoff schedule, plan setup, debt comparison and uncharged-payment reads (Request 36, Request 41) |
| `12583531` | Desktop: loan reads and typed writes through the engine, and the quote types (Request 36) |
| `356af233` | Merge of `13468853` (03a, 03b, 07 and 04 wave 2), as the coordinator asked |
| `4077a1c0` | Engine: the loan-payment review sheet's read, and the editors point to it (Request 36) |
| `b4a16975` | Desktop: the payoff experience on the engine's quotes, plans, payments, comparison and payment lines (Request 36) |
| `6df6a40e` | Engine: the payment-lines sheet's read is reachable through `commands::read` (Request 36) |
| `4ae420a6` | iPhone and iPad: the payoff experience (Request 36, Request 41) |
| `7111bfc9` | Desktop: a loan payment dated ahead goes to the next installment, without match or costs (Request 36) |
| `9078d87f` | Android: the payoff experience (Request 36, Request 41) |
| `4830fd48` | Merge of `051f3a42` (the imports integration pass), as the coordinator asked |
| `cfeb20b7` | Engine: a lender's row on a planned loan becomes one installment's statement, split by the person (Request 36) |
| `530b3d86` | Desktop: the loan screens answer the questions imports raise (Request 36) |
| `60c4b5c1` | Android: the loan screens answer the questions imports raise (Request 36) |
| `0631d721` | iPhone and iPad: the loan screens answer the questions imports raise (Request 36) |
| (this commit) | This report and `inventory/06.md` |

Merge conflicts:
- `4830fd48`, the `commands.rs` test method list: both sides were kept ("widgetUsualChild" and the `loan_views::METHODS` chain).
- `4830fd48`, `strings.xml`: 04's keys come first, then the Brief 06 block.
- The duplicate `subcategory_none` from `13468853` is gone after this merge.

## 2. Delivered by platform

The rule everywhere: **every figure comes from 05's quote** (`loanSummary`, `loanPlanPreview`, `loanPaymentPreview`) or 06's reads, and is bound to the quote's local date and revision. Every write is a 05 typed write. It goes through `editPreview` and 01's review (desktop `actions.change`, iOS `store.committing`, Android `vm.runCommand`). A declined review saves nothing and shows no error. "Paid off" shows only when the quote's `unavailable` is `paidOff`, with Confirm paid off (`loanConfirmPayoff`). A credit on a paid-off loan stays visible.

**Engine (`crates/urbudget-core/src/loan_views.rs`, new; `commands.rs` read arm; desktop `loan_read` allow list)**

Six reads that change nothing:
- **`loanSchedule`**: the saved plan's quote and a separate balance-only or what-if projection. The scenario takes extra, lump sum, accepted monthly or pay off by.
- **`loanPlanSetup`**: what a plan would be saved with:
  - a suggested first due date and where it came from;
  - the target the loan goal would replace;
  - every member of a shared category, by name, and the funding before and after.
- **`loanCompare`**: several debts from one fixed monthly limit:
  - minimums first, then highest rate or smallest balance;
  - the order is fixed at the start, with stable tie breaks;
  - "short" when the limit doesn't cover the minimums.
- **`loanUncharged`**: payments without interest, by 05's charge classifier, never by a flag.
- **`loanReshapeSetup`**: the payment-lines review sheet (03a's proposal). It asks for each cost line's charge type and the estimates it replaces, or collapses lines. The preview carries 01's review section.
- **`loanStatementSetup`**: a lender's charge that says no month. It returns the installments it could be the statement of (nearest first), that installment's estimates, and a preview once the parts add up to the charge.

**Desktop**
- **One plan for every entry point.** Accounts, register header, Budget's category loan section, 07's TargetEditor "Edit plan" and Forecast's planned loan row ("Open plan") all open the same `LoanPlanForm` through `actions.setup`.
- **`loanQuote.ts`**: words for every `unavailable` code, review, repair, installment state and reservation.
- **`LoanHeader.tsx`**: the header reads the quote. It explains the next installment as upcoming, partly paid, late or paid, separately from funding (funded or remaining, from 07). Under "Needs a look", each review or repair has its fix:
  - Add estimate and Remove estimate (`loanRepairCharge`);
  - Keep for the next installment and Count as extra principal (`loanRematch`);
  - "Split into a statement…" (the new `LoanStatement` dialog: `loanStatementSetup`, then `loanRepairCharge` `useStatement`);
  - "Enter the transfer" (`loanPostResidual`) and "Skip it: a payment stood in for it" (`applySchedules` with skip).
- **`LoanPlanForm.tsx`**: one form for setting up and editing a plan.
  - It covers the first due date, the required amount, more each month, or a payoff date (the engine solves the monthly).
  - It shows each changed category with its members and the target it replaces. Each must be confirmed by name.
  - Pay from and the monthly transfer are separate choices from funding. A first transfer after the first due date is flagged.
  - It also has pause/resume and Remove plan.
  - A category chosen for a single payment never relinks the plan.
- **`LoanPlanner.tsx`**: the saved plan, what the category holds for the next installments (07's `fundingReservations`, this loan's only), and a what-if that never saves. "Use as my plan" opens the form seeded with the what-if.
- **`LoanCompare.tsx`**: the comparison. It only reads, and opens a debt's plan only when asked.
- **`LoanPayment.tsx`**:
  - On a planned loan, a payment chooses what it counts toward (next installment or extra principal) and the interest and fees paid with it. The engine's preview shows where it goes.
  - A payment dated ahead goes to the next installment. It sends no match or costs, because the engine refuses those for a future date.
- **`LoanReshape.tsx`**: "Review payment lines" (`loanReshapePayment`), opened from the register's row menu (`Register.tsx`); and "Split the lender's charge".
- Old client math was removed from `Planning.tsx`, `LoanPlanner.tsx`, `LoanHeader.tsx` and `LoanPayment.tsx`. `LoanDetails.tsx` and `TargetFields.tsx` had no payoff math of their own left to replace.

**iPhone and iPad**
- **`LoanPayoffViews.swift`** (new):
  - `LoanQuote` (the quote's words);
  - `LoanIssuesSection`, with the same fixes as desktop, including the statement sheet and the open-occurrence answers;
  - `LoanPlanForm`, `LoanCompareView`, `LoanReshapeSheet` and `LoanStatementSheet`.
- **`LoanPlannerView.swift`**:
  - `LoanEditor(opening:)` and `planOf` are the one entry point, used from Accounts, the register, the category sheet and the Balance sheet;
  - the planner reads `loanSchedule`;
  - `LoanPaymentSheet`'s planned path has the same match, costs, preview and dated-ahead rule as desktop.
- **`PlanningMath.swift`**: the client payoff math is gone. `paymentsWithoutInterest` uses `loanUncharged`, so it goes by the core classifier.
- **Register (`TransactionsList.swift`)**: the loan card reads the quote, and "Review payment lines…" is on a planned payment.
- **Category sheet**: "Edit plan" and "Set up payoff plan" open the plan.
- **Balance sheet (`ReportBodies.swift` `ReportLoanAwareRow`)**: a loan's line opens its register. Holding it offers Loan details & payoff and Record payment.

**Android**
- **`ui/LoanPayoff.kt`** (new):
  - `LoanQuote`;
  - `LoanIssues`, with the same fixes, including the statement sheet and the open-occurrence answers;
  - `LoanPlanSheet`, `LoanCompareSheet`, `LoanReshapeSheet` and `LoanStatementSheet`.
- **`ui/LoanHeader.kt`**:
  - the client projection (`Projection`, `rememberProjection`, `payoffText`) is removed;
  - the header, the category loan and the payment sheet read the quote;
  - Confirm paid off.
- **`ui/LoanPlanner.kt`**: reads `loanSchedule` with a separate scenario, the funding figure and reservations. It has "Use as my plan" and Compare debts.
- **`BudgetViewModel.recordLoanPayment`**: a payment saved with a category relink only when the loan had none.
- **Register**: "Review payment lines…" in the one-row bulk dialog.
- **Balance sheet (`ReportViews.kt`, `ReportsScreen.kt`, `ReportMath.kt`)**: a loan's row opens `LoanRowActions`, with Open register, Loan details & payoff and Record payment.
- **`PlanningMath.kt`**: `paysInto` and `nextLoanPayment` are removed.
- **`ui/LoanDetails.kt`** is a form only, with no payoff math to replace.

**Completion evidence.** The fixture is `shared/fixtures/loan-payoff.json`. It has 13 cases:
- minimum, extra, lump sum, deadline, and a deadline already met;
- two missed-period cases;
- two shared-funding cases;
- highest rate, smallest balance, and too little for the minimums;
- a payoff with a balance credit.

Each runs with exact cents in Rust (`every_payoff_fixture_case_gives_its_exact_cents`) and on iOS through `NativeCore`. Android and desktop test the same quotes' words and parameters. One save (`loanSavePlan` with its confirmed funding set) is exercised on all three clients:
- desktop `LoanPlan.test.tsx`;
- iOS `testAPlanIsSavedWithTheFundingSetItsSetupShowed`;
- Android `aPlanIsSavedWithTheFundingSetItsSetupShowed`, through `BudgetRepository.command`.

## 3. Contracts published

- **Reads** (`loan_views::METHODS`, reachable through `commands::read`, mobile `query_budget` and Tauri `loan_read`): `loanSchedule`, `loanPlanSetup`, `loanCompare`, `loanUncharged`, `loanReshapeSetup` and `loanStatementSetup`.
- **`loanStatementSetup`**:
  - Takes `{loanAccountId, transactionId, asOfDate, dueDate?, interest?, fees?, escrow?, unclassified?, replaces?}`.
  - Returns `{transactionId, loanAccountId, date, amount, dueDates[], dueDate, estimates[], preview?}`.
  - `dueDates` lists the plan's installments within 62 days, nearest first. A given `dueDate` must be on the plan calendar.
  - The preview appears only when the parts are nonnegative and add up to the charge. It is the `loanRepairCharge` `useStatement` result with owed before and after and 01's review section.
- **The desktop bridge's typed quote** (`loanQuote.ts`, `bridge.ts`) mirrors 05's `LoanRead`. Two other clients consume this shape: iOS `LoanQuote` and Android `LoanQuote`.

## 4. Shared-file edits

- **Rust**
  - `commands.rs`: the read arm lists 06's reads, and the method-list test chains `loan_views::METHODS`.
  - `lib.rs`: `mod loan_views`.
  - 03a's `split_identity.rs` and `subcategories/tests.rs`: one refusal message pointing to "Review payment lines".
- **Desktop**
  - `App.tsx`: the dialogs `loanPlan`, `loanCompare`, `loanReshape` and `loanStatement`, the loan actions, and the open-occurrence skip.
  - `Register.tsx`: one menu item.
  - `bridge.ts`: `loanRead` and `loanChange`.
  - `src-tauri/src/lib.rs`: the `loan_read` allow list.
  - `TargetEditor.tsx`: one line; "Edit plan" opens the plan form (07's editor).
  - `reports/Forecast.tsx`: "Open plan" on a planned loan payment (07's row).
  - `loans.css`: a few rules.
  - `App.test.tsx`: a `loanRead` mock.
- **iOS**
  - `CategorySheet.swift` `loanSection`: about 15 lines. The plan's monthly is the payment; "Edit plan" and "Set up payoff plan" go through `LoanEditor.planOf`; "use as target" shows only without a plan.
  - `TransactionsList.swift`: the loan card on the quote and "Review payment lines…".
  - `ReportBodies.swift`: `ReportLoanAwareRow` for the Balance sheet.
  - `PlanningTests.swift`: the removed client math's tests now go through the engine.
  - `PageLoadingGuardTests.swift`: five allowed typing settles, each with why.
  - `project.yml` and `project.pbxproj`: `LoanPayoffViews.swift`, `LoanPayoffTests.swift` and the fixture.
- **Android**
  - `BudgetViewModel.kt`: `recordLoanPayment`.
  - `ui/App.kt`: the editors and `LoanActions`.
  - `ui/TransactionsScreen.kt`: one bulk-dialog row.
  - `ReportMath.kt`: `BalanceSheetView.loans`.
  - `ui/ReportViews.kt` and `ui/ReportsScreen.kt`: the loan row's actions.
  - `PlanningMathTest.kt`: the projections test is removed with the math.
  - `PageLoadingGuardTest.kt`: 06's typing settles are listed, and two exceptions only the old projection used are dropped.
  - `res/values/strings.xml`: one Brief 06 block.
- **Fixture**: `shared/fixtures/loan-payoff.json`.

No test was weakened. The guard-test edits add named exceptions, and drop entries for code that no longer exists.

## 5. Checks

Everything here is from automated tests. Walking through the screens (light/dark, narrow/wide, large text, RTL, small screens), restarts and sync across devices are the lead's, and are **unexecuted** by me.

| Check | Status | Evidence |
| --- | --- | --- |
| L01 · One answer | Client parts passed in tests; the cross-device walkthrough is unexecuted | Every entry point opens one plan form on the same quote. The Rust fixture's minimum and missed-period cases pass, as do iOS `testTheScreensWordTheQuoteAndNeverGuessAPayoff`, Android `theWordsComeFromTheQuote`, and desktop LoanHeader tests (late installment, funded, still needed). |
| L12 · Multiple loans | Client parts passed in tests; detach/undo and source close/reopen on screens unexecuted | Shared-funding fixture cases name every member. The comparison tests cover order, tie breaks, a single debt, dated rates, fees and "short". The saved plan is redirected only through the plan form's review. |
| L02 (client parts) | Passed in tests | The smaller final payment (`lastAmount`), missed months (`overdue`), and statement before payment (missingCharge / unknownCharge with their fixes). |
| L03 (client parts) | Passed in tests | Keep for next installment / Count as extra principal (`loanRematch`, desktop test). A payment dated ahead goes to the next installment on all three. |
| L04 (client parts) | Passed in tests | Payment lines: Rust `the_reshape_sheet_asks_for_the_costs…`, desktop `LoanPlan.test`, iOS and Android payment tests. A lender's statement split: Rust `a_lenders_row_becomes_one_installments_statement…`, iOS `testALendersChargeBecomesOneInstallmentsStatement`, desktop LoanHeader test. |
| L07 (client parts) | Partly | Review payment lines from the register on all three. 03a's split editors refuse a loan payment and point to it. Convert and unsplit on screens are unexecuted. |
| L10 (client parts) | Partly | Damaged, newer and repair-needed terms are worded from the quote. Pause, resume, remove plan and confirm payoff are wired. Waivers have no UI (section 8). |
| X13 (client parts) | Passed in tests | The open-occurrence answers: enter the residual (`loanPostResidual`) or skip. Late scheduled extras are worded as a review. |
| X21 (client parts) | Passed in tests | Add or remove estimates; a statement replaces its estimates. |
| X22 (client parts) | Passed in tests | The next-installment question and the dated-ahead rule. |
| Coordinator: funding parts | Passed in tests | `funded`/`remaining` and `fundingReservations` (desktop `LoanPlan.test`, iOS and Android `aLoanShowsOnlyItsOwnReservations`). Edit plan from 07's editors, and Forecast "Open plan" (desktop only). |
| Coordinator: imports' questions | Passed in tests (desktop, iOS, Rust); Android compiled and suite run, no UI test for its statement sheet | Next installment, unknown charge, and open occurrence on all three clients. |

## 6. Tests run (final, after the `051f3a42` merge)

| Suite | Result | Base |
| --- | --- | --- |
| Rust `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,363 passed, 1 failed (the expected `i18n::tests::every_message_in_the_code_is_translated…`) | 1,259 |
| Tauri `cargo check --locked` | OK (one dead-code warning in `updates.rs`, not 06's) | |
| Desktop `npx tsc --noEmit` | Clean | |
| Desktop `npx vitest run` | 1,363 passed, 13 failed (the expected `catalog.test.ts`, 13 languages) | 1,314 |
| Android `:app:testDebugUnitTest` | 704 run, 1 failed (the expected `StringResourcesTest`). `LoanPayoffTest` 5/5, `PlanningMathTest` 4/4, `PageLoadingGuardTest` passed | 674 |
| iOS `UrBudgetTests` (UrBudget-06 simulator) | 508 passed, 0 failed, including `LoanPayoffTests` 6 and `LoanStatementTests` 1 | 476 |

Keys added to the expected translation failures:
- **Rust**: one message ("This entry records a loan payment, so its lines can't be split or combined here. Use Review payment lines on the payment in the loan's register."). `loan_views.rs` also reuses 05's untranslated "Invalid loan payoff details."
- **Desktop**: 146 keys.
- **Android**: 149 `payoff_*` keys.
- **iPhone**: 77 Swift source strings; no catalogs committed.

All of them are listed in `inventory/06.md`.

## 7. UI references per surface

- **Row 17 (loan planner, header, details, payment).**
  - Desktop: `LoanHeader`, `LoanPlanner`, `LoanPayment` and the new dialogs reuse `Modal`, `loans.css` and `PrivateAmountInput`.
  - iPhone and iPad: `LoanPlannerView`, `LoanEditor`, `LoanPaymentSheet`, `RegisterLoanCard` and `CategorySheet.loanSection` use `CompactForm`, `Figure`, `AmountText` and `money()`.
  - Android: `LoanHeader`, `LoanPlannerSheet`, `LoanPaymentSheet` and the category loan use `FormDialog`, `ListCard`, `Notice`, `Figure` and `money()`.
- **Row 14 (Balance sheet).** Desktop already had "Open in register" (`Wealth.tsx`). iPhone and iPad `ReportBodies.swift` and Android `ReportViews.kt` now match it on loan rows.
- **Not checked visually.** Light/dark, narrow/wide, large text, RTL and small screens were considered in code: no fixed widths; amounts go through the privacy helpers; Android `ltr` amount fields; SwiftUI `Section` and `LabeledContent` rows. They are not checked on screen. Captures are the lead's.

## 8. Outstanding work and dependencies

- **Waivers.** `loanWaive` and `loanRestoreWaiver` have no UI on any client, and neither does `loanAllocate` (explicit allocation).
- **Repairs without a fix.** `chargeOverlap` and `competingCoverage` are worded, but have no one-tap fix. Neither does the `lateScheduledExtra` review.
- **Mobile Forecast.** Forecast's planned loan row opens the plan on desktop only.
- **Interrupted edits.**
  - What works: writes are idempotent on retry (05's IDs), and 01's review catches stale revisions. Desktop's "retries only saving after a loan payment is already applied" is tested.
  - Missing: an open plan form's typed values aren't kept across an app restart.
- **Android's statement sheet** has no unit test of its own. Its read and write are covered by the Rust, iOS and desktop tests.
- **For the lead:**
  - visual checks of every surface above, and the screenshots;
  - L01's cross-device walkthrough (restart, sync, widgets);
  - L12's detach and undo on screens.
- **Translation** of the keys in section 6 (Gemini).

## 9. Defects found

- **05 · a paid-off planned loan's quote still carries `suggestedPayment` and `firstOpen`.** Clients therefore check `unavailable == "paidOff"` before showing an installment or payment.
- **05 · a missed period's estimate projects from the past due date**, not from today. Clients show the late installment separately from the estimate.
- **05 · the engine refuses a matched or itemized payment dated after `asOfDate`** ("Invalid payment date"). This is by design. The clients were not prepared for it: they sent match and costs for future-dated payments, and the iOS test caught it. All three clients now leave a payment dated ahead to the next installment.
- **Integration base (fixed by `051f3a42`).** `13468853` left `subcategory_none` defined twice in Android `strings.xml`, which broke the Android compile. The integration branch's fix (`76ed94db`) arrived with the merge.
