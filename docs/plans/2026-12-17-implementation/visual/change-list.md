# UI change list: December 2026 release

Every new or changed screen, component, sheet, dialog and widget between the reference state
(`a58384ea`, captured as `6d88dc5d`'s references) and the integration commit `92ea8336`. Each row
gives:

- the brief and report that own it;
- the code at HEAD;
- the closest reference capture (in `reports/release-2026-12/reference/<platform>/`);
- how to reach it;
- its state.

The sources are the reports in `../reports/` and the diff `a58384ea..92ea8336`. Every UI file the
diff touches is accounted for, either in a row below or in "Checked against the diff". The capture
results are in `captures.md`.

**State:**
- **stable**: captured in every condition.
- **changing**: other work is still changing it. It was captured as it is now and is marked
  "re-capture after <owner>":
  - loan payoff surfaces: **06 wave 2** (waivers, allocation, repair actions, the phones' Forecast
    link);
  - edit review, storage adoption, Later prompts and sync conflict views: **storage and sync
    integration**;
  - Learn and the guide pages: **the help agent**.

**Platforms:** D desktop, i iPhone, iP iPad (iP shares iPhone's SwiftUI code), A Android phone, AW Android wide (the
expanded layout at ≥ 840 dp). **Paths:** `d/` = `desktop/src/`, `i/` = `ios/UrBudget/`,
`A/` = `android/app/src/main/java/app/urbudget/nativeapp/`.

**Routes and seeds.**
- The release added no iOS launch routes (`i/Screens/More/MoreView.swift` `LaunchRoute` is
  unchanged) and no Android deep links (`A/widgets/WidgetLinks.kt` is unchanged).
- Every route below already existed. The capture seeds come from
  `scripts/screenshots/release-seed.mjs`: `reference` is the reference budget, and `release`
  adds a record for every new surface.

## 1. Edit review, accounts and the library (briefs 01, 02)

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach | State |
|---|---|---|---|---|---|---|
| Upgrade review: reasons, "older apps" notice, **Upgrade this budget** / **Later** (`edit-review-upgrade`) | D i iP A | 01 · 01-wave2b; also triggered by the first subcategory (03 · 03-wave3 §6a) and the first payoff plan (06) | D `EditReview.tsx:EditReviewDialog` (from `useBudget.ts commitReviewed`); i `Core/EditReview.swift:EditReviewSheet` (page sheet on iPad, no swipe-down); A `ui/EditReviewDialog.kt` (from `ui/App.kt` `vm.review`) | `*/reconcile.png`, `*/quick-assign-preview.png` (sheet pattern only) | On a schema-2 budget (the reference seed), Edit account → tick "Ask before reconciled entries change" → Save. i: `-tab accounts -open editAccount`. One-shot per budget: use a copy | changing (storage and sync integration) |
| Old-sync variant "Move to the new sync first" (`edit-review-move-sync`) | D i A | 01 · 01-wave2b | same components; detection D `App.tsx oldSync`, i/A `EditReview.oldSync` | `desktop/settings-account-sync.png`, `ios/sync.png`, `android/sync.png` | Needs a signed-in protocol-1 sync account (`web/` running). **Not reachable offline** | changing (storage and sync integration) |
| Reconciled-entry review: Before/After per entry, Balance and Cleared balance (`edit-review-reconciled`) | D i iP A | 01 · 01-wave2b | D `EditReview.tsx`; i `reconciledSections`; A `ReconciledChanges` | `*/reconcile.png` | With protection on (release seed: Everyday Checking), change or delete an older reconciled entry | changing (storage and sync integration) |
| Guarded Undo/Redo shows the same review (`guarded-undo-review`) | D i A | 01 · 01-wave2b | D `useBudget.ts guardedTravel`; i `BudgetStore.undo/redo`; A `vm.undo/redo` | `desktop/undo-toast.png`, `android/budget-overflow-menu.png` | After an approved reconciled change, Undo | changing (storage and sync integration) |
| After **Later**/**Cancel**: "Not saved." (D), "Not saved. Your change is still here to try again." (i), editor closes with the draft kept (A) (`review-declined-state`) | D i A | 01 · 01-wave2b | D `forms.tsx setError`, `declineDraft`; i CompactForm error; A editor | `*/account-create.png` | Decline any review | changing (storage and sync integration) |
| "Ask before reconciled entries change" switch with help and upgrade sentence (`account-f05-switch`) | D i iP A | 01 · 01-wave2b | D `forms.tsx:AccountForm`; i `Screens/Accounts/AccountsView.swift:AccountForm`; A `ui/AccountsReports.kt:AccountDialog` (edit mode only) | `desktop/loan-details.png`, `*/account-create.png` | Edit account. i: `-tab accounts -open editAccount` | stable |
| Close / reopen / change-type impact question (`account-impact-confirm`) | D i iP A | 01 · 01-wave2b (+02) | D `App.tsx impactQuestion` (Close account / Reopen account / Change type); i `AccountsView` `.confirmationDialog` and `AccountForm` impact (button **Save**); A `AccountsScreen` `closing`, `AccountDialog` `impact` (**Save**) | `desktop/sidebar-account-menu.png`, `*/confirm-delete-transaction.png` | Close an account that schedules or a loan use (Everyday Checking) | stable |
| Library row for a budget saved by a newer app, no Open (`library-update-required`) | D i A | 01 · 01-wave2b | D `BudgetDialogs.tsx:ManageBudgetsDialog`; i `Screens/Library/LibraryView.swift`; A `ui/LibraryScreen.kt` | none (D), `*/settings.png` nearest | A second budget whose file has `user_version` ≥ 5 or `budget_schema` ≥ 4, edited with the app closed | changing (storage and sync integration) |
| Sync conflict viewer: Subcategory kind, loan funding, coverage, payoff plan, forecast treatment and protection fields, "Food › Coffee" paths, hidden-amounts row with an eye (`sync-conflict-viewer`, `sync-conflict-paths`) | D i A | 01 · 01-wave2a; 03 · 03-wave3 §5; 10 | D `SyncConflicts.tsx`; i `Screens/Sync/AccountSyncView.swift:SyncConflictSheet`; A `ui/CloudScreen.kt:SyncConflictDialog` | `desktop/settings-account-sync.png`, `ios/sync.png`, `android/sync.png` (the viewer itself never captured) | Needs a real two-device conflict. **Not reachable offline** | changing (storage and sync integration) |
| YNAB refresh choice "Reconciled transaction …", field "reconciled entry, protected", split-line paths (`ynab-reconciled-choice`) | D i A | 01 · 01-wave2a; commit `0d9571c6` | D `YnabImport.tsx`; i `Screens/Imports/YnabImportView.swift`; A `ui/YnabImportDialog.kt` | none | Needs the YNAB API and a token. **Not local** | changing (storage and sync integration) |
| Assistant Apply/Undo needing approval shows the review (`assistant-proposal-review`) | D i A | 01 · 01-wave2b | D `App.tsx`, `assistant/ProposalCard.tsx`; i `AssistantController.reviewedCall`, `AssistantProposalCard.swift`; A `AssistantController.reviewer`, `ui/AssistantScreen.kt` | none | Needs a signed-in assistant. **Not local** | changing (storage and sync integration) |
| Review on bank-connection and brokerage imports (`import-service-review`) | i A | not in 01's reports (commits `914b1ca8`, `25bcb479`); 04 · 04-wave3 §5 | i `BudgetStore.importService`; A `EditReview.reviewedImports` | none | Needs SimpleFIN or IBKR. **Not local** | changing (storage and sync integration) |
| Card payment revision check: stale-refusal text only (`card-payment-revision`) | D i A | 01/02 | D `CardPayment.tsx`; i `Screens/Planning/CardPaymentSheet.swift`; A `ui/CardPayment.kt` | `*/card-payment.png` | Needs a concurrent change (second window or sync) | stable (nothing new visible without one) |
| Sidebar sections Cash / Credit / Tracking / Closed, moves stay in their section, fold key `lb:sidebar:sections:v2` (`sidebar-account-sections`) | D | 02 · 02-wave1 | `Sidebar.tsx` | `desktop/budget-page.png`, `sidebar-account-menu.png` | Shown at launch | stable |
| Phone account lists: move order, **Make a payment** only for eligible cards, loan entry only for loan-capable accounts (`accounts-list-rules`, `loan-eligibility`) | i iP A (D loan entry) | 02 · 02-wave1 | i `AccountsView.swift` menu, `TransactionsList.swift RegisterLoanCard`; A `AccountsReports.kt:AccountsScreen/AccountRow`; D `Planning.tsx hasLoan` | `*/accounts-list.png`, `desktop/sidebar-account-menu.png` | Accounts → long-press an account | stable |
| Money owed / Positive balance control, "Starts at {amount}" (`account-balance-mode`) | D i iP A | 02 · 02-wave1 | D `forms.tsx:AccountForm .balance-mode`; i `AccountForm` `Picker("Balance")`; A `AccountDialog` `Segmented` | `*/account-create.png` | Add account → a card or loan type. i: `-tab accounts -open addAccount` | stable |
| Setup walkthrough per-card balance mode; positive cards left out of the card step; removal through the engine (`setup-card-balance-mode`, `setup-leave-out`) | D | 02 · 02-wave1; 03b · 03b-wave2 | `SetupWalkthrough.tsx` | none | First-run welcome on an empty data folder → set up | stable |
| Card payment: eligible sources only, "Add a cash account…" empty state with **Add account** (`card-payment-sources`) | D i iP A | 02 · 02-wave1 | D `CardPayment.tsx:CardPaymentForm`; i `CardPaymentSheet.swift` Notice; A `CardPayment.kt` Notice (attention tone; iOS uses info) | `*/card-payment.png` | Card register → Make payment. Empty state: no open on-budget cash account | stable |
| Make-a-payment hidden for closed, off-budget or category-less cards (`make-payment-gating`) | D i A | 02 · 02-wave1 | D `Register.tsx`, `BudgetInspector.tsx`; i `AccountsView`, `TransactionsList.swift`, `CategorySheet.swift`; A `TransactionsScreen.kt`, `ui/BudgetSheets.kt` | `*/card-register.png`, `desktop/category-inspector.png` | Such a card's register | stable |
| Renaming a card renames its payment category (now also on phones) (`account-rename-payment-category`) | i A (D already) | 02 · 02-wave1 | engine `accountUpdate` via i `store.committing`, A `vm.saveAccountChange` | `*/budget-page.png` | Edit the card → rename → Budget | stable |
| Reports account filter grouped by budget membership; Overview "spendable" (`report-account-groups`) | D | 02 · 02-wave1 | `Reports.tsx accountGroupsOf`, `reports/Overview.tsx` | `desktop/reports-overview.png` | Reports → account filter | stable |
| Default purchase account; "Choose an account." when none qualifies (`purchase-account-default`) | D i A | 02 · 02-wave1 | D `forms.tsx`, `TransactionRow.tsx`; i `TransactionEditor.swift`; A `TransactionsScreen.kt` | `*/transaction-editor.png`, `desktop/transaction-full-form.png` | New transaction | stable |

## 2. Privacy: hidden amounts (brief 10)

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach | State |
|---|---|---|---|---|---|---|
| "Hide amounts in the app" setting (`hide-amounts-setting`) | D i iP A | 10 · 10-wave1 | D `PrivacySettings.tsx`; i `Screens/Library/SettingsView.swift`; A `ui/MoreScreen.kt:PrivacyCard` | `desktop/settings-general-privacy.png`, `*/settings.png` | D Settings & data → General; i `-open settings`; A page "Settings & data" | stable |
| Quick toggle: header eye (D), ⋯ menu "Hide amounts" (i, A) (`hide-amounts-quick-toggle`) | D i A | 10 · 10-wave1 | D `ui/privacy.tsx:HideAmountsButton`; i `App/UrBudgetApp.swift:BudgetActionsMenu`; A `ui/App.kt:OverflowMenu` | `desktop/budget-page.png`, `android/budget-overflow-menu.png` | Header / ⋯ menu | stable |
| Masked figures, "Chart hidden while amounts are hidden", masked amount fields that reveal on tap (`amounts-masked`) | D i iP A | 10 · 10-wave1 | D `ui/privacy.tsx` (`PrivateAmountInput`, `ConcealedChart`), `charts/Charts.tsx`, `import/LineTable.tsx`, `MovesPopover.tsx`, `Investments.tsx`; i `UI/AmountPrivacyViews.swift`, `UI/Keypad.swift`, `ReportCharts.swift`, `Holdings*.swift`; A `ui/AmountPrivacyViews.kt`, `ui/Charts.kt`, `ui/Keypad.kt`, `HoldingsScreen.kt` | every budget, report, loan and form capture | Turn hiding on (the `-hidden` condition) | stable |
| Inline reveal eye and withheld blocks (`reveal-eye`) | D i A | 10 · 10-wave1 | D `RevealButton`/`MaskedBlock` in `SyncConflicts`, `YnabImport`, assistant; i `AmountRevealButton`; A in `CloudScreen`, `YnabImportDialog`, `AssistantScreen` | none | Every eye is on a network-dependent screen. **Not local**; only the eyeless masked text shows | stable |
| "Copy / Share / Export real amounts?" prompt (`real-amounts-prompt`) | D i A | 10 · 10-wave1 | D `PrivacyPrompt.tsx` via `privacy.ts confirmRealValues` (7 bridge exports, including 08's subcategory CSV); i `.realValuesConfirmation`; A `rememberRealValues()` | `desktop/category-delete.png`, `*/confirm-delete-transaction.png` | Hiding on → any export | stable |
| Privacy cover over app-switcher snapshots (`privacy-cover`) | i iP A | 10 · 10-wave1 | i `AmountPrivacyCover`; A `AmountPrivacyCover`, `setRecentsScreenshotEnabled` | none | App switcher. **Not visible in an in-app screenshot** | stable |
| Learn examples keep real figures while hidden (`learn-exact-examples`) | D A | 10 · 10-wave1 | D `Guide.tsx`, `GuideHabit.tsx`; A `ui/LearnViews.kt`, `ui/GuideViews.kt` | `android/learn-reminder.png` | Learn with hiding on | changing (help agent) |

## 3. Subcategories, payees, rules and reimbursements (briefs 03a, 03a part 2, 03b, 03)

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach | State |
|---|---|---|---|---|---|---|
| Subcategory manager: add, rename, archive, "N archived" disclosure (`subcategory-manager`) | D i iP A AW | 03a · 03a-wave2 | D `SubcategoryManager.tsx` in `BudgetInspector.tsx`; i `Screens/Budget/SubcategoriesView.swift`; A `ui/SubcategoryViews.kt:SubcategoriesEditor` | `desktop/category-inspector.png`, `*/category-sheet-needs.png` | D Budget → select Groceries; i Groceries sheet → Subcategories; A `urbudget://open/category?id=cat-groceries` → Subcategories | stable |
| Category picker with children: chevron "Show subcategories of …", child search, "Available in {category}" (`category-picker-children`) | D i iP A | 03a · 03a-wave2 | D `ui/Pickers.tsx:CategoryPicker`, `ui/Combobox.tsx`; i `UI/Pickers.swift`; A `ui/BudgetSheets.kt:CategoryPickerSheet` → `SubcategoryViews.kt:CategoryAndChildrenSheet` | `*/category-picker.png` | i `-open categoryPicker`; A `urbudget://open/new` → Category | stable |
| Editors write a child; "Subcategory unavailable" with Clear; split lines with children (`editor-child`) | D i iP A | 03a · 03a-wave2 | D `TransactionRow.tsx`, `forms.tsx`; i `TransactionEditor.swift`; A `TransactionsScreen.kt:TransactionDialog`, `SplitCard` | `*/transaction-editor-existing.png`, `*/transaction-split-lines.png`, `desktop/transaction-inline-*.png` | Open a labeled entry (release seed: Morning Roasters, the potluck receipt) | stable |
| Schedule editor with a child; schedule rows show paths (A only) (`schedule-editor-child`) | D i A | 03a · 03a-wave2 | D `forms.tsx:ScheduleDialog`; i `Screens/Planning/ScheduleEditor.swift`; A `ui/MoreScreen.kt:ScheduleDialog` | `*/schedule-editor.png`, `*/schedules-list.png` | Scheduled → a schedule | stable |
| Register rows, split chips and upcoming rows show "Category › Subcategory" (`register-paths`) | D i iP A AW | 03a · 03a-wave2 (`e9e91233`) | D `Register.tsx`; i `TransactionsList.swift`; A `TransactionsScreen.kt` | `desktop/register-card.png`, `*/register-toolbar.png` | Any register | stable |
| Bulk categorize offers children (`bulk-categorize-children`) | D i A | 03a · 03a-wave2 | D `RegisterToolbar.tsx:BulkBar`; i `TransactionsList.swift` bulk bar; A `TransactionsScreen.kt bulkCategory` | `desktop/register-row-context-menu.png`, `*/register-toolbar.png` | Select single-line entries → Category. i `-tab transactions -open select` | stable |
| Payee choice: the suggestion follows the payee; a saved default gives the pair, history the parent; a cleared category stays empty (`payee-choice`, `keepCategory`) | D i A | 03a part 2 · 03a2-wave1; 03 · 03-wave3 §1 | D `payeeChoice.ts`, `usePayeeChoices.ts`; i/A `PayeeIndex` `PayeeChoices` | `*/transaction-editor.png` | New transaction → pick a payee (behaviour; the screen looks the same) | stable |
| Payee default pair, "Default subcategory", "Needs updating: …" (`payee-default-pair`) | D i iP A | 03b · 03b-wave2 | D `PayeesPage.tsx:PayeeManager` + `ChildSelect.tsx`; i `PayeesView.swift:PayeeEditor`; A `ui/PayeeScreen.kt:PayeeDialog` | `desktop/payees-page.png`, `*/payees.png`, `android/payee-editor.png` | Payees & rules → Neighborhood Market (pair), Warehouse Club (archived child) | stable |
| Rule subcategory; engine preview count "Apply to N transactions" (`payee-rule-child-and-count`) | D i A | 03b · 03b-wave2 (+03-wave3) | D `PayeesPage.tsx:RuleEditor`, `RuleList` `.rule-apply`, `bankNames.ts`, `useLearnPayee.ts`; i `PayeesView.swift:PayeeRuleEditor`; A `ui/PayeeScreen.kt:RuleDialog` | `*/payee-rule-editor.png`, `*/payees-rules*.png` | Payees & rules → Import rules (release seed: two imported rows a rule would change) | stable |
| Reimbursement split by child, "Less detail", "Confirm and record" (`reimburse-by-child`) | D i iP A | 03b · 03b-wave2 | D `Reimburse.tsx`; i `Screens/Transactions/ReimburseSheet.swift`; A `ui/Reimburse.kt` | `desktop/reimburse-dialog.png`, `*/reimburse-sheet.png` | Reimburse the potluck receipt. "Less detail" needs a ~97-line deposit (not seeded) | stable |
| Category delete with replacement: usage, destination, keep as subcategory (create/reuse/restore), loan section, before/after (`category-delete-replacement`) | D i A | 03b · 03b-wave2 | D `CategoryReplacement.tsx`; i `CategorySheet.swift:DeleteCategoryView`; A `ui/CategoryReplacement.kt` | `*/category-delete.png` | Delete Snacks (release seed) | stable |
| Activity by child: Spending row, a row per child, investments note, View in register (`activity-by-child`) | D i iP A | 03 · 03-wave3 | D `ActivityPopover.tsx`; i `CategorySheet.swift:ActivitySpendingSection`; A `ui/BudgetSheets.kt:ActivityByChild` | `desktop/activity-popover.png`, `*/category-sheet-needs.png` | Groceries activity / sheet | stable |
| Register child filter: chip "Category: … › …", title shows the path (`register-child-filter`) | D i A | 03 · 03-wave3; 08 · 08-wave2 | D `Register.tsx`, `search.ts`; i `TransactionsList.swift`; A `ui/App.kt:openRegister` | `desktop/register-filters.png`, `*/register-toolbar.png` | From a child row → View in register | stable |

## 4. Imports and bank texts (brief 04)

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach | State |
|---|---|---|---|---|---|---|
| Waiting reasons ("Same amount, another payee — choose"); suggested match first with "Suggested: …" (`bank-review-suggestion`) | D i iP A | 04 · 04-wave2 | D `BankImport.tsx:ImportReview`; i `Screens/Imports/BankReview.swift`; A `ui/BankReview.kt` | `*/bank-import-review.png` | Import the release seed's checking statement. i `-openFile statement-release-en.csv`; A needs the system document picker | stable |
| Refund note with the child path (`bank-review-refund-child`) | D i A | 04 · 04-wave2 | D `BankImport.tsx:refundText` (joins " › " by hand); i `BankStatementText.refund`; A `BankStatementView.kt:refundText` (by hand) | as above | A positive row from a payee whose purchases share one child (not in the release statement) | stable |
| Statement note "The lender's charge for the installment due …" (`bank-review-statement-note`) | D i A | 04 · 04-wave3 | D `statementChargeText`; i `BankStatementText.statementCharge`; A `statementChargeText` | as above | Import the loan statement into the planned Auto Loan | changing (06 wave 2) |
| Schedule option "Add as the scheduled {payee} due {date}" (`bank-review-schedule-option`) | D i A | 04 · 04-wave3 | D `scheduleLinkLabel`; i `BankStatementText.scheduleLink`; A `scheduleLinkLabel` | as above | The phone bill row in the release statement (a schedule due yesterday) | stable |
| Bank texts: "Parent › Child" chip, "From rule", "No subcategory", "Change" (`sms-row-subcategory-chips`) | A | 04 · 04-wave2, 04-wave3 | `ui/SmsAnalysisReview.kt:SmsTransactionRow` | `android/sms-review-rows.png` | `urbudget://open/banktexts` → Review | stable |
| Bank text editor's subcategory picker (`sms-editor-subcategory-picker`) | A | 03a + 04 · 04-wave3 | `ui/SubcategoryViews.kt:SubcategoryReviewPicker` | `android/sms-review-editor.png` | Tap a review row | stable |

## 5. Reports and saved views (briefs 03, 08)

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach | State |
|---|---|---|---|---|---|---|
| Category drill: All transactions / each child / No subcategory; Export CSV (`report-subcategory-rows`, `report-lines-paths`) | D i iP A AW | 08 · 08-wave2 | D `reports/TransactionsDialog.tsx`, `reports/subcategoryBreakdown.tsx`; i `ReportsView.swift:ReportDrillView`, `ReportModels.swift`; A `ui/ReportsScreen.kt:DrillSheet`, `ReportMath.kt` | `desktop/report-transactions-dialog.png`, `*/report-spending-drill.png` | Spending → Groceries | stable |
| Pinned Over-time month drives "Spending by category" (`pinned-month-categories`) | i A | 03 · 03-wave3 §4 | i `ReportBodies.swift:ReportOverTimeBody`; A `ui/ReportViews.kt:overTimeBody` | `*/report-spending.png` | Spending → Over time → tap a month | stable |
| Saved views: Views button/menu/sheet, Save/Update/Rename/Delete, repair prompt (`saved-views`) | D i iP A | 08 · 08-wave1, 08-wave2 | D `SavedViewsButton.tsx`, `savedViews.ts`; i `SavedViewsMenu.swift`, `Core/SavedViews.swift`; A `ui/SavedViewsSheet.kt`, `SavedViews.kt` | `*/register-filters.png`, `android/register-search-pills.png` | Register → Views | stable |
| Dates sheet keeps the chosen preset (`date-preset-kept`) | i A | 08 · 08-wave1 | A `TransactionsScreen.kt:DatesSheet`; i `filterMenu` | `android/register-dates.png`, `ios/register-filters.png` | Dates pill / submenu | stable |
| Balance Sheet loan row: D "Open in register" link (08); i context menu "Loan details & payoff" / "Record payment"; A Open register / Loan details & payoff / Record payment (06) (`balance-sheet-loan-row`) | D i iP A | 08 · 08-wave2 (D); 06 · 06-wave3 (i, A) | D `reports/Wealth.tsx`; i `ReportBodies.swift:ReportLoanAwareRow`; A `ui/ReportViews.kt:LoanRowActions` | `*/report-balance-sheet*.png` | Reports → Balance sheet → the loan row | changing (06 wave 2) |

## 6. Loans and funding (briefs 05, 06, 07)

All of these are **changing (06 wave 2)**, except the forecast treatment and the Quick assign limit.

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach |
|---|---|---|---|---|---|
| Loan header with plan status, Record payment / Payoff planner / Confirm paid off / Edit loan details; iOS card "Needs a look: open Loan details & payoff." (`loan-header`) | D i iP A | 06 · 06-wave3; 07-wave2 | D `LoanHeader.tsx:LoanHeader`; i `TransactionsList.swift:RegisterLoanCard`; A `ui/LoanHeader.kt` | `*/loan-register-header.png` | Auto Loan register. i `-open loanRegister`; A `urbudget://open/account?id=acc-loan` |
| Needs a look: Add estimate, Remove estimate, Keep for next installment, Count as extra principal, Split into a statement…, Enter the transfer, Skip it (`loan-issues`) | D i A | 06 · 06-wave3 | D `LoanHeader.tsx:LoanIssues`; i `LoanPayoffViews.swift:LoanIssuesSection`; A `LoanPayoff.kt:LoanIssues` | `*/loan-register-header.png`, `ios/loan-details.png` | Auto Loan (release seed: missing October charge, open transfer) |
| Payoff planner / loan details: "Your plan", reservations, What if, Use as my plan, Compare debts, Confirm paid off, "Paid off —" without a plan (`loan-planner`) | D i iP A | 06 · 06-wave3; 07-wave2 | D `LoanPlanner.tsx`; i `LoanPlannerView.swift:LoanEditor`; A `ui/LoanPlanner.kt` | `*/loan-planner.png`, `*/loan-details.png` | Payoff planner. i `-open loanDetails`, `-open loans` |
| Plan form: Set up / Edit plan, First due date, Pay from, Monthly transfer, Pause/Resume, shared funding (`loan-plan-form`) | D i A | 06 · 06-wave3 | D `LoanPlanForm.tsx`; i `LoanPayoffViews.swift:LoanPlanForm`; A `LoanPayoff.kt:LoanPlanSheet` | none (nearest `*/loan-planner.png`) | Planner → Edit plan |
| Compare debts (`loan-compare`) | D i iP A | 06 · 06-wave3 | D `LoanCompare.tsx`; i `LoanCompareView`; A `LoanCompareSheet` | none | Planner / loan list → Compare debts (release seed has three loans) |
| Planned payment: Counts toward, next installment, extra principal, Owed after (`loan-payment`) | D i A | 06 · 06-wave3 | D `LoanPayment.tsx`; i `LoanPlannerView.swift plannedSection`; A `LoanPlanner.kt` | `*/loan-payment.png` | Record payment on a planned loan |
| Review payment lines (`loan-reshape`) | D i A | 06 · 06-wave3 | D `LoanReshape.tsx:LoanReshape`; i `LoanReshapeSheet`; A `LoanReshapeSheet` | none | Context menu on a payment transfer → Review payment lines… |
| Split the lender's charge (`loan-statement`) | D i A | 06 · 06-wave3 | D `LoanReshape.tsx:LoanStatement`; i `LoanStatementSheet`; A `LoanStatementSheet` | none | Needs-a-look fix "Split into a statement…" (needs an unclassified lender row: not in the release seed, whose lender row is already a statement; the `statement` seed adds one, used by Android's scene) |
| Loan category section and linked target: Open planner, Edit plan, Use this payment as target, linked rows (`loan-category-section`, `linked-target`) | D i iP A | 06 / 07 · 07-wave2 | D `LoanHeader.tsx:CategoryLoan`, `BudgetInspector.tsx:LinkedFunding`, `effectiveTarget.ts`; i `CategorySheet.swift loanSection`, `LinkedTargetRows`; A `BudgetSheets.kt:LinkedTargetRows` | `*/category-sheet-loan*.png`, `desktop/category-inspector.png` | Car Payment; Student & Personal Loans (shared) |
| Forecast: planned loan rows, Open plan (D), **Due now** panel (`forecast-planned-loan-row`, `forecast-due-now`) | D i iP A | 06 / 07 · 07-wave2 | D `reports/Forecast.tsx`; i `ReportBodies.swift`; A `ReportViews.kt:DueNowRowView` | `*/report-forecast.png` | Reports → Forecast. Due now needs a due, unentered schedule: the release seed turns off automatic entry on phones; desktop always enters due schedules on opening |
| Forecast treatment select and Reset to Automatic (`target-forecast-treatment`) — **stable** | D i iP A | 07 · 07-wave1 | D `TargetEditor.tsx`, `forms.tsx:CategoryForm`; i `CategorySheet.swift` target editor; A `BudgetSheets.kt:ForecastTreatmentField` | `*/category-target-editor.png` | Edit target on Guilt-Free Fun (release seed: everyday) |
| Quick assign limit: "Only use available money", Remember, Reset, Still needed; keypad chip (`quick-assign-limit`) — **stable** | D i iP A | 07 · 07-wave1 | D `QuickAssign.tsx`, `quickAssignLimit.ts`; i `UnassignedSheet.swift`, `CategorySheet.swift` chip; A assign keypad `FilterPill` | `desktop/quick-assign-dialog.png`, `*/quick-assign-*.png` | D Quick assign Underfunded; i `-open unassigned`, `-open assign`; A `urbudget://open/assign?id=cat-coffee&amount=4500` |

## 7. Learn, reminders and widgets (brief 09)

| Surface (id) | Plat | Brief · report | Code at HEAD | Closest reference | How to reach | State |
|---|---|---|---|---|---|---|
| Weekly check-in reminder: day and time, "Weekly on {day} at {time}", Next reminder (`learn-checkin-reminder`) | i iP A | 09 · 09-wave1 | i `GuideLearn.swift checkinSection`, `GuideJourney.swift`; A `ui/LearnViews.kt:ReminderRows`, `Components.kt:TimePickerSheet`, `WeeklyReminder.kt` | `*/learn-reminder.png` | i `-open learn`; A page "Learn" | changing (help agent) |
| Widget settings "Due within" 3/7/14 (`widget-settings-due-within`) | i A | 09 · 09-wave1 | i `Widgets/WidgetSettingsView.swift`; A `ui/WidgetSettings.kt:BillWindowRow` | `*/widget-settings.png` | i `-open widgets`; A `urbudget://open/widgets` | stable |
| Widgets: overdue bill, "· N more", all-clear window, usual and recent paths, loan bill (`widget-bill-overdue`, `widget-more-bills`, `widget-all-clear-window`, `widget-usual-path`, `widget-recent-path`, `widget-loan-bill`) | iW AW | 09 · 09-wave1, 09-wave2 | i `Widgets/WidgetViews.swift`, `WidgetMore.swift`, `WidgetModel.swift`; A `widgets/Widgets.kt`, `MoreWidgets.kt`, `WidgetUi.kt`, `WidgetData.kt` | `ios/widgets-*.png` | iOS: `WidgetRenderTests.testRenderEveryWidget` renders `WidgetSample.file()`, which has none of the new fields. Android: a launcher host | stable |

## Checked against the diff

Every UI file the diff touches (`git diff --stat a58384ea..92ea8336 -- desktop/src ios/UrBudget android/app/src/main/java`)
is in a row above, or is one of these:

- **Loading and error states for the new sections.** i `UI/PageLoading.swift`; A `ui/PageLoading.kt`. Shown by `-slowPages` / `--el slowPages`.
- **Assistant screens.** D `assistant/Assistant.tsx`, `Report.tsx`; i `AssistantView.swift`, `AssistantReport.swift`, `AssistantPresentation.swift`; A `AssistantScreen.kt`. They gained the review hook and hidden-amount masking (rows `assistant-proposal-review`, `reveal-eye`) and need a signed-in assistant.
- **Investments and holdings: masking only.** D `Investments.tsx`; i `Holdings.swift`, `HoldingsPage.swift`, `InvestmentsView.swift`; A `HoldingsScreen.kt`, `InvestmentsScreen.kt`.
- **Import screens: the review hook.** i `BankConnectionsView.swift`, `BankFileImportView.swift`, `ImportsSupport.swift`; A `BankImportDialog.kt`.
- **No visible change.** D `BudgetFormatFields.tsx` (3 lines), `MoneyPopovers.tsx`, `useCalculationMonth.ts`, `prefs.ts` (the `hideAmounts` key), `styles.css`/`ui.css` tokens for the new components.

## UI changes the reports don't mention

1. **No reveal on the reconciled-entry review.** While amounts are hidden, its Before/After and balance figures are masked with no reveal (D `EditReview.tsx money`, i `Core/EditReview.swift`, A `ui/EditReviewDialog.kt`).
2. **Desktop budget switcher.** It still lists a budget saved by a newer app as selectable, and choosing it ends in an error toast.
3. **Bank-connection and IBKR imports** show the reconciled-entry review on iPhone and Android.
4. **Impact question labels.** The phones' forms say **Save** where desktop says Close account / Reopen account / Change type.
5. **Card renames on phones** rename the payment category.
6. **Desktop setup walkthrough.** Positive-balance cards are left out of the card step, and leaving out a category goes through the engine (busy state, engine errors).
7. **Export prompt.** It guards 7 desktop exports, not 6.
8. **Card-payment empty state tone.** Android uses the attention tone; iOS uses info.
9. **Loan writes' review lines are generic** ("Loans: 1").
10. **iOS `LoanEditor`.**
    - "Paid off" shows "—" without a plan.
    - New confirm and toast text for "Confirm paid off".
    - The credit line "… more was paid than owed".
11. **iOS widget sample.**
    - `WidgetSample.file()` was not updated, so the render test can't show any brief 09 state.
    - `WidgetMore.swift` was missing from the widget extension in `project.yml` (fixed at merge, `20b58fc9`).
12. **Schedule lists show the parent only** on iOS and desktop; only Android shows paths.
13. **Refund notes build " › " by hand** on desktop and Android: right-to-left order is not isolated.
14. **YNAB refresh conflict text shows split-line paths** (`0d9571c6`).
15. **Phones' Balance Sheet loan rows** came from 06, not 08.
16. **Desktop Balance Sheet "Open in register"** came from 08, not "already had" as 06-wave3 says.
17. **Not in any report: waivers and `loanAllocate`.** They have no UI; a waiver shows only as "The installment due {date} is waived."
