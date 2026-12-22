# UI references for the December 2026 release

For each planned surface, this page names the closest screen each client already has, where its
code lives, what a new surface should reuse, and a baseline capture of how it looks today.
Every capture was taken at commit 6d88dc5d, whose application code matches the integration
branch. All data is synthetic (see "Reproducing the captures").

**Where captures are.** Captures live in the main checkout under
`reports/release-2026-12/reference/<platform>/`, which is git-ignored (`/reports/`). The tables
below give paths relative to that folder, e.g. `desktop/budget-page.png`. The platform folders
are `desktop`, `ios` (iPhone 17 simulator, iOS 27), `ipad` (iPad Pro 13-inch simulator, iOS 27) and
`android` (`urbudget_phone` emulator). Captures are light, English and left-to-right unless the
name ends `-dark` or `-ar` (Arabic, right-to-left).

**Line numbers** are at 6d88dc5d and will drift. The component name is the stable part.

## Global style tokens and building blocks

| Platform | Tokens | Shared building blocks |
|---|---|---|
| Desktop | `desktop/src/styles.css` `:root`: `--bg`, `--surface`, `--accent` (#0068da light / #5b93ff dark), `--positive`, `--negative`, `--warning`, `--radius` 6px, `--radius-lg` 10px, `--radius-xl` 12px, `--row` 34px, `--gutter` 24px, `--sidebar-width` 248px, `--header` 48px. Dark mode comes from `[data-theme]` on `<html>` or `prefers-color-scheme` (styles.css:97). RTL comes from `document.documentElement.dir` (`i18n/index.ts:89`). Per-area CSS: `shell.css`, `budget.css`, `register.css`, `reports.css`, `settings.css`, `loans.css`, `pages.css`, `import.css`, `cloud.css`, `ui/ui.css`. | `forms.tsx:Modal` (86); `ui/Menu.tsx:Menu` (16) and `useContextMenu` (81); `ui/Popover.tsx:Popover` (24) with RTL-aware `startEdge`; `ui/Tabs.tsx:Tabs` (8); `ui/Combobox.tsx:Combobox` (37); `ui/Pickers.tsx:CategoryPicker` (13); `ui/DatePickers.tsx`; `ui/Reveal.tsx`; `ui/Toast.tsx:ToastProvider` (72); the `App.tsx` `confirm(title, text, label, action)` helper (472). |
| iOS / iPadOS | `UI/Theme.swift`: `urAccent`, `urPositive`, `urNegative`, `urWarning`, `urAttention`, `urHairline` (light/dark pairs, lines 10–23) and `StatusColors` (43). `UI/Platform.swift`: `groupedBackground` (22), `cardBackground` (31), `pageGround`. `UI/WideLayout.swift:WideLayout`: `split` 720, `page` 1100, `readable` 680, `topTabs` 54. Money: `Money.format` (`Core/Money.swift:69`). RTL-safe numbers: `AppLanguage.leftToRight` (`Core/AppLanguage.swift:56`). | `UI/Components.swift`: `AppList`, `AvailablePill`, `ClearedMark`, `FlagDot`, `Figure`, `Notice`, `EmptyState`, `Hairline`, `ListDetail`, `CompactForm`, `AmountField`, `MonthPickerSheet`. `UI/Pickers.swift`: `CategoryPicker`, `PayeePicker`, `AccountPicker`. `UI/Keypad.swift:AmountKeypad`; `UI/Toasts.swift`; `UI/Fold.swift` (Duo hinge). Confirmations use `.confirmationDialog`. |
| Android | `ui/Theme.kt`: `UrColors` (27) as `LightUr`/`DarkUr` (bg, border, text, accent, positive, negative, warning, attention, zeroSoft, scrim, flags); `Tabular` (tnum, 81); `UrType`/`UrTypeRtl` (99/118); `headerTracking` (127); `UrShapes` 8/10/12/18/28dp (129). `ui/Design.kt:Gutter` 16dp (56). `ui/Adaptive.kt`: `MediumWidth` 600dp, `ReadableWidth` 680dp, `RailWidth` 76dp. | `ui/Design.kt`: `UrSheet` (112), `SidePanel`, `SheetHeader`, `TitleWithHelp`, `PrimaryButton`/`SecondaryButton`, `PhoneTopBar`, `AvailablePill`, `TargetBar`, `ListCard`, `ListRow`, `SwitchRow`, `CheckRow`, `UrMenu`/`UrMenuItem`, `Segmented`, `TagChip`, `FilterPill`, `ClearedMark`, `SearchField`, `Figure`, `Notice`, `FullScreenDialog`, `FormPane`. `ui/ListParts.kt`: `FoldingHeader` (70), `CountBadge`, `AttentionDot`, `ChoiceMark`. Confirmations use M3 `AlertDialog`. |

## Surfaces

### 1. Account list / sidebar sections and section headers

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Sidebar: Budget / Tracking / Closed sections with totals, plus a per-account actions menu | `Sidebar.tsx:Sidebar` (212), section header `.account-section-title` (457) | `--sidebar-width`, `--row`, `shell.css`; `ui/Menu.tsx` `useContextMenu` for the actions menu | `desktop/budget-page.png` (all three sections open, Closed holds "Old Checking"), `desktop/sidebar-account-menu.png`; dark and RTL sidebar in `desktop/category-inspector-dark.png`, `desktop/category-inspector-ar.png` |
| iPhone | Accounts tab with folding sections (budget, tracking, closed at `AccountsView.swift:49`) | `Screens/Accounts/AccountsView.swift:AccountsView` (105), `sectionHeader` (237) | `AppList`, `AccountIcon`, `Money.format` | `ios/accounts-list.png`, `ios/accounts-list-dark.png`, `ios/accounts-list-ar.png` |
| iPad | Same view in the wide split | same | `WideLayout.split` | `ipad/accounts-list.png` |
| Android | Accounts tab | `ui/AccountsReports.kt:AccountsScreen` (117); header `ui/ListParts.kt:FoldingHeader` (70) | `FoldingHeader`, `ListRow`, `CountBadge`, `PhoneTopBar`, `UrMenu`, `Tabular` | `android/accounts-list.png`, `android/accounts-list-dark.png`, `android/accounts-list-ar.png` |

### 2. Account creation and setup opening balance

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | "New account" modal (name, type, opening balance, notes); first-run setup rows | `forms.tsx:AccountForm` (181); `SetupWalkthrough.tsx:AccountRows` (219) | `forms.tsx:Modal`, `setup.css` | `desktop/account-create.png`. Setup walkthrough not captured: it shows only while a new budget is created, and the scratch library holds only the seeded budget. |
| iPhone | Add account sheet | `Screens/Accounts/AccountsView.swift:AccountForm` (334); types in `Core/AccountTypes.swift` | `CompactForm`, `AmountField`/`AmountKeypad` | `ios/account-create.png` |
| iPad | Same sheet | same | | `ipad/account-create.png` |
| Android | Account dialog | `ui/AccountsReports.kt:AccountDialog` (257) | `Notice`, `SwitchRow`, `PrimaryButton`/`SecondaryButton` | `android/account-create.png` |

### 3. Card payment sheet

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Card register → "Make payment" ("Pay Rewards Card": what's set aside / whole balance / another amount) | `CardPayment.tsx:CardPaymentForm` (18) | `Modal`, radio-card choices, `register.css` header figures | `desktop/register-card.png`, `desktop/card-payment.png` |
| iPhone | Card register → Pay | `Screens/Planning/CardPaymentSheet.swift:CardPaymentSheet` (8) | `CompactForm`, `Figure` | `ios/card-register.png`, `ios/card-payment.png` |
| iPad | Same sheet | same | | `ipad/card-payment.png` |
| Android | Card register → Pay | `ui/CardPayment.kt:CardPaymentSheet` (34) | `UrSheet`, `SheetHeader`, `ListRow`, `PrimaryButton` | `android/card-register.png`, `android/card-payment.png` |

### 4. Transaction editor (full form, desktop inline row, category picker, split lines)

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Inline register row editor; "More options" opens the full form; the category combobox; split lines inline and in the form | Inline: `TransactionRow.tsx:TransactionEditor` (145). Full: `forms.tsx:TransactionForm` (569), split section `.split-section` (899). Picker: `ui/Pickers.tsx:CategoryPicker` (13) on `ui/Combobox.tsx:Combobox` (37) | `--row`, `register.css`, `Modal`; row menu via `ui/Menu.tsx` | `desktop/transaction-inline-editor.png`, `desktop/category-picker.png`, `desktop/transaction-inline-split.png`, `desktop/transaction-full-form.png`, `desktop/transaction-full-form-split.png`, `desktop/register-row-context-menu.png`; `desktop/transaction-inline-editor-dark.png`, `desktop/transaction-inline-editor-ar.png` |
| iPhone | Transaction editor sheet with keypad, category picker, split section | `Screens/Transactions/TransactionEditor.swift:TransactionEditor` (30), `splitSection` (665); `UI/Pickers.swift:CategoryPicker` (14) | `AmountKeypad`, `PayeePicker`, `AccountPicker` | `ios/transaction-editor.png`, `ios/transaction-editor-existing.png`, `ios/category-picker.png`, `ios/transaction-split-lines.png`, `ios/transaction-editor-dark.png`, `ios/transaction-editor-ar.png` |
| iPad | Same editor in a sheet | same | | `ipad/transaction-editor.png` |
| Android | Transaction dialog, split card, category picker sheet | `ui/TransactionsScreen.kt:TransactionDialog` (990), `SplitCard` (1408); `ui/BudgetSheets.kt:CategoryPickerSheet` (757) | `FullScreenDialog`, `Segmented`, `ListRow` | `android/transaction-editor.png`, `android/transaction-editor-existing.png`, `android/category-picker.png`, `android/transaction-split-lines.png`, `android/transaction-editor-dark.png`, `android/transaction-editor-ar.png` |

### 5. Schedule editor

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Register toolbar "Scheduled" → schedules modal → "New scheduled transaction" | `forms.tsx:ScheduleDialog` (1158); `SchedulesModal.tsx:SchedulesModal` (16) | the `TransactionForm` layout, `Modal` | `desktop/schedules-modal.png`, `desktop/schedule-editor.png` |
| iPhone | More → Scheduled; schedule editor | `Screens/Planning/ScheduleEditor.swift:ScheduleEditor` (75); `Screens/Planning/SchedulesView.swift:SchedulesView` (78) | `DayPicker`/`DayField`, `CompactForm` | `ios/schedules-list.png`, `ios/schedule-editor.png` |
| iPad | Schedules list | same | | `ipad/schedules-list.png` (the editor is the same sheet as on iPhone) |
| Android | Scheduled page; schedule dialog | `ui/MoreScreen.kt:ScheduleDialog` (360) | `SwitchRow` | `android/schedules-list.png`, `android/schedule-editor.png` |

### 6. Category settings and sheet: target editor rows, management lists, archive disclosure

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Budget page with the category inspector; "Edit target" panel; category context menu; "Hidden categories" group (archive disclosure, collapsed at the bottom of the budget) | `BudgetInspector.tsx:BudgetInspector` (168); `TargetEditor.tsx:TargetEditor` (22) + `TargetFields.tsx:TargetFields` (38); `forms.tsx:CategoryForm` (424); `CategoryRow.tsx:GroupRow` (599) with `HIDDEN_GROUP` (694); loan categories `LoanHeader.tsx:CategoryLoans` (199); `ActivityPopover.tsx:ActivityPopover` (47) | `budget.css`, status pills, target progress bars | `desktop/budget-page.png`, `desktop/category-inspector.png`, `desktop/category-target-editor.png`, `desktop/category-context-menu.png`, `desktop/budget-underfunded-tab.png`, `desktop/activity-popover.png`; `desktop/category-inspector-dark.png`, `desktop/category-inspector-ar.png` |
| iPhone | Category sheet (needs, loan section, target editor, details), category menu, Arrange categories, Move money. Hidden group in `BudgetView.swift` (collapsed by default, line 107) | `Screens/Budget/CategorySheet.swift:CategorySheet` (51), `loanSection` (187), `TargetEditor` (618), `CategoryDetailsEditor` (869); `Screens/Budget/ArrangeCategories.swift:ArrangeCategoriesView` (94) | `StatusColors`, `CategoryPicker` | `ios/budget-page.png`, `ios/category-sheet-needs.png`, `ios/category-sheet-loan.png`, `ios/category-sheet-loan-section.png`, `ios/category-target-editor.png`, `ios/category-details.png`, `ios/category-menu.png`, `ios/category-arrange.png`, `ios/category-assign.png`; `ios/category-sheet-needs-dark.png`, `ios/category-sheet-needs-ar.png` |
| iPad | Category sheet beside the budget | same | `WideLayout.readable` | `ipad/budget-page.png`, `ipad/category-sheet-loan.png`, `ipad/category-target-editor.png` |
| Android | Category sheet, its menu and editor sections (details, target, delete), Move money, budget views and overflow menus. Hidden group title at `BudgetScreen.kt:groupTitle` (96) | `ui/BudgetSheets.kt:CategorySheet` (112), `CategoryMenu` (329), `CategoryEditor` (371), `TargetEditor` (476), `MoveMoneySheet` (643) | `UrSheet`, `TargetBar`, `AvailablePill`, `UrMenu` | `android/budget-page.png`, `android/budget-views-menu.png`, `android/budget-overflow-menu.png`, `android/category-sheet-needs.png`, `android/category-sheet-loan.png`, `android/category-target-editor.png`, `android/category-details.png`, `android/category-menu.png`, `android/category-assign.png`; `android/category-sheet-needs-dark.png`, `android/category-sheet-needs-ar.png` |

### 7. Category deletion / replacement dialog

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | "Delete Coffee & Cafés?" with a "move its money to" picker | `BudgetPage.tsx:DeleteCategory` (1101), `DeleteGroup` (1156) | `Modal`, `CategoryPicker`, destructive button style | `desktop/category-delete.png` |
| iPhone | Delete category view in the category sheet | `Screens/Budget/CategorySheet.swift:DeleteCategoryView` (930) | `CategoryPicker` | `ios/category-delete.png` |
| iPad | Same | same | | Not captured: it is the same sheet as on iPhone. |
| Android | Category editor's "delete" section; groups use `DeleteGroupDialog` | `ui/BudgetSheets.kt:CategoryEditor` (371, section "delete"), `DeleteGroupDialog` (1109) | the category sheet's own sections | `android/category-delete.png` |

### 8. Payee settings and the rule editor with preview counts

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Payees & rules page: Payees tab (list and detail), Import rules tab, inline rule editor; the "would change N" banner is `.rule-apply` | `PayeesPage.tsx:Payees` (70), `PayeeManager` (93), `RuleEditor` (497), `RuleList` (573), `.rule-apply` (592) | `ui/Tabs.tsx`, `pages.css` | `desktop/payees-page.png`, `desktop/payees-rules.png`, `desktop/payee-rule-editor.png`. The preview banner is absent because the seeded rules would change nothing. |
| iPhone | More → Payees & rules; payee editor; rule editor | `Screens/Planning/PayeesView.swift:PayeesView` (60), `PayeeEditor` (239), `PayeeRuleEditor` (597) | `AppList`, `CategoryPicker` | `ios/payees.png`, `ios/payees-rules.png`, `ios/payee-rule-editor.png` |
| iPad | Payees list | same | | `ipad/payees.png` |
| Android | Payees & rules page; payee dialog; rule dialog with the `rule_would_change` count | `ui/PayeeScreen.kt:PayeesPage` (65), `PayeeDialog` (157), `RuleDialog` (210), count at 244 | `ListRow`, `SearchField`, `Notice` | `android/payees.png`, `android/payee-editor.png`, `android/payees-rules-section.png`, `android/payee-rule-editor.png`. No count is shown because nothing would change. |

### 9. Reimbursement sheet

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Right-click an expense → "Reimburse…" | `Reimburse.tsx:ReimburseForm` (19) | `Modal`, radio-card choices (as in card payment) | `desktop/register-row-context-menu.png`, `desktop/reimburse-dialog.png` |
| iPhone | Reimburse sheet | `Screens/Transactions/ReimburseSheet.swift:ReimburseSheet` (10); `-open reimbursePartial` / `reimburseExisting` | `CompactForm`, `AmountKeypad`/`PadAmount` | `ios/reimburse-sheet.png` |
| iPad | Same | same | | `ipad/reimburse-sheet.png` |
| Android | Reimburse sheet | `ui/Reimburse.kt:ReimburseSheet` (85) | `UrSheet`, `SheetHeader`, `Segmented`, `TagChip`, `Notice` | `android/reimburse-sheet.png` |

### 10. Bank import review

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Register "Import" → file → review table ("What to do" per row) | `BankImport.tsx:ImportReview` (158) | `import.css`, the register table styles | `desktop/bank-import-page.png`, `desktop/bank-import-review.png` (synthetic 6-row CSV) |
| iPhone | Shared/opened file → BankReview | `Screens/Imports/BankReview.swift:BankReviewItem` (303), `BankReviewRow` (12), `BankReviewSummary` (47) | — | `ios/bank-import-review.png` (`-openFile statement.csv`) |
| iPad | Same | same | | `ipad/bank-import-review.png` |
| Android | Bank file import dialog; review rows | `ui/BankImportDialog.kt:BankImportDialog` (150); `ui/BankReview.kt:BankReviewItem` (91) | `ListRow`, `Notice` | Not captured: the file import starts from the system document picker, which this headless run did not drive. The same `BankReviewItem` row appears in `android/sms-review-rows.png`. |

### 11. Android SMS analysis review row and its editor (Android only)

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Android | More → Bank messages → Review: grouped rows with category chips; tapping a row opens "Check transaction" | `ui/SmsAnalysisReview.kt:SmsReview` (57), `SmsTransactionRow` (686), `SmsDecision` (785), `SmsDecisionSheet` (819), `SmsSplitChips` (761); editor = `TransactionDialog` via `smsEditable` (361) | `TagChip`, `CheckRow`, `TransactionDialog` | `android/sms-review.png`, `android/sms-review-rows.png`, `android/sms-review-editor.png` (synthetic "CITYBANK" messages) |

### 12. Register filters and toolbar

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Register toolbar (Add, Scheduled, Search, date range, Filters); bulk bar when rows are selected | `RegisterToolbar.tsx:RegisterToolbar` (78), `BulkBar` (328); `SearchBox.tsx:SearchBox` (15); `ui/DatePickers.tsx:DateRangePicker` (161) | `ui/Popover.tsx`, `register.css` | `desktop/register-card.png`, `desktop/register-filters.png`, `desktop/register-date-presets.png`; the bulk bar shows in `desktop/register-row-context-menu.png` |
| iPhone | Register toolbar and filters sheet | `Screens/Transactions/TransactionsList.swift` `toolbar` (952), `RegisterFiltersSheet` (1659); `-open filters` | `MenuSearch`, `CompactForm` | `ios/register-toolbar.png`, `ios/register-filters.png` |
| iPad | Same | same | | `ipad/register-toolbar.png`, `ipad/register-filters.png` |
| Android | Transactions top bar, search pills, filters and dates sheets | `ui/TransactionsScreen.kt:FiltersSheet` (911), `DatesSheet` (937) | `FilterPill`, `SearchField`, `UrSheet` | `android/register-toolbar.png`, `android/register-search-pills.png`, `android/register-filters.png`, `android/register-dates.png` |

### 13. Spending report category drill and the transaction lines dialog

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Reports → Spending (donut + bars) → group → category → transactions dialog | `reports/Spending.tsx:ByCategory` (101); `reports/TransactionsDialog.tsx:TransactionsDialog` (107); `TransactionLines.tsx:TransactionLines` (21) | `reports.css`, `Modal` | `desktop/reports-overview.png`, `desktop/report-spending.png`, `desktop/report-spending-group.png`, `desktop/report-transactions-dialog.png`; `desktop/report-spending-dark.png`, `desktop/report-spending-ar.png` |
| iPhone | Spending report and drill | `Screens/Reports/ReportBodies.swift:ReportCategoryBody` (222); `Screens/Reports/ReportsView.swift:ReportDrillView` (2163); `-open report:<id>` | Swift Charts (use Int positions for category axes) | `ios/report-spending.png`, `ios/report-spending-group.png`, `ios/report-spending-drill.png`; `ios/report-spending-dark.png`, `ios/report-spending-ar.png` |
| iPad | Spending report | same | | `ipad/report-spending.png` |
| Android | Reports index, Spending, drill sheet | `ui/ReportsScreen.kt:DrillSheet` (1138) | `UrSheet`, `ListRow` | `android/reports-index.png`, `android/report-spending.png`, `android/report-spending-group-selected.png`, `android/report-spending-drill.png`; `android/report-spending-dark.png`, `android/report-spending-ar.png` |

### 14. Balance Sheet

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Reports → Balance sheet | `reports/Wealth.tsx:BalanceSheet` (310) | `reports.css` statement table | `desktop/report-balance-sheet.png`, `desktop/report-balance-sheet-dark.png` |
| iPhone | Balance sheet report | `Screens/Reports/ReportBodies.swift:ReportBalanceSheetBody` (1050) | | `ios/report-balance-sheet.png`, `ios/report-balance-sheet-dark.png`, `ios/report-balance-sheet-ar.png` |
| iPad | Same | same | | `ipad/report-balance-sheet.png` |
| Android | Balance sheet report | `ui/ReportViews.kt:balanceSheetBody` (934) | `Folds`, `ChartPick` | `android/report-balance-sheet.png` |

### 15. Forecast

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Reports → Forecast (Balances view; a Cash age view also exists) | `reports/Forecast.tsx:Forecast` (217) | `reports.css` | `desktop/report-forecast.png` |
| iPhone | Forecast report | `Screens/Reports/ReportBodies.swift:ReportForecastBody` (1497) | | `ios/report-forecast.png` |
| iPad | Same | same | | `ipad/report-forecast.png` |
| Android | Forecast report | `ui/ReportViews.kt:forecastBody` (1187) | | `android/report-forecast.png` |

### 16. Quick assign / Underfunded

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Inspector "Quick assign" list → "Quick assign: Underfunded" dialog with an example and a change table; the budget's Underfunded tab | `QuickAssign.tsx:QuickAssign` (76), `QuickAssignDialog` (229) | `Modal`, `budget.css` | `desktop/budget-page.png` (inspector list), `desktop/quick-assign-dialog.png`, `desktop/budget-underfunded-tab.png` |
| iPhone | Unassigned sheet, modes, preview | `Screens/Budget/UnassignedSheet.swift:UnassignedSheet` (49), `QuickAssignPreview` (337); `-open unassigned` | `Figure`, `Notice` | `ios/quick-assign-unassigned.png`, `ios/quick-assign-modes.png`, `ios/quick-assign-preview.png` |
| iPad | Unassigned sheet | same | | `ipad/quick-assign-unassigned.png` |
| Android | Unassigned sheet; quick assign dialog; Underfunded view | `ui/BudgetSheets.kt:UnassignedSheet` (859), `QuickAssignDialog` (961) | `UrSheet`, `SheetHeader`, `Figure`, `Notice`, `ListRow` | `android/quick-assign-unassigned.png`, `android/quick-assign-modes.png`, `android/quick-assign-preview.png`, `android/budget-underfunded.png` |

### 17. Loan planner, loan header and details, loan payment sheet

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Loan register header (owed, rate, payment, payoff, interest to pay); "Payoff planner"; "Edit loan details" (inside Edit account); "Record payment" | `LoanHeader.tsx:LoanHeader` (28); `LoanPlanner.tsx:LoanPlanner` (123); `LoanDetails.tsx:LoanDetailsFields` (136); `LoanPayment.tsx:LoanPaymentForm` (17) | `loans.css`, `Modal`, `AccountForm` | `desktop/loan-register-header.png`, `desktop/loan-planner.png`, `desktop/loan-details.png`, `desktop/loan-payment.png` |
| iPhone | Loan register card, planner, loan editor, payment sheet; loan section in the category sheet | `Screens/Transactions/TransactionsList.swift:RegisterLoanCard` (1533); `Screens/Planning/LoanPlannerView.swift:LoanPlannerView` (43), `LoanEditor` (248), `LoanPaymentSheet` (902); `CategorySheet.swift:loanSection` (187); math in `PlanningMath.swift` | `Figure`, Swift Charts | `ios/loan-register-header.png`, `ios/loan-planner.png`, `ios/loan-details.png`, `ios/loan-payment.png`, `ios/category-sheet-loan-section.png` |
| iPad | Planner and register card | same | | `ipad/loan-planner.png`, `ipad/loan-register-header.png` |
| Android | Loan header, planner sheet, details fields, payment sheet | `ui/LoanHeader.kt:LoanHeader` (123), `LoanPaymentSheet` (254); `ui/LoanPlanner.kt:LoanPlannerSheet` (109); `ui/LoanDetails.kt:LoanDetailsFields` (73) | `UrSheet`, `Figure`, `ListCard`, `Notice` | `android/loan-register-header.png`, `android/loan-planner.png`, `android/loan-details.png` (rate field focused, keyboard up), `android/loan-payment.png`, `android/category-sheet-loan.png` |

### 18. Settings rows (Privacy & data, reminders, widget settings)

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Settings & data: General (Privacy & data first), Budget & transactions toggles, Backup & export. No reminders and no widgets on desktop. | `SettingsPage.tsx:Toggle` (33), `Choice` (47), `SettingsPage` (300); `PrivacySettings.tsx:PrivacySettings` (7) | `settings.css`, `ui/Tabs.tsx` | `desktop/settings-general-privacy.png`, `desktop/settings-budget-transactions.png`, `desktop/settings-backup.png` |
| iPhone | Settings (privacy section); Learn → check-in reminder; Widgets settings | `Screens/Library/SettingsView.swift:SettingsView` (6), `privacySection` (318); `Screens/Budget/GuideLearn.swift` `checkinSection` (117); `Screens/Budget/GuideJourney.swift:GuideCheckinSheet` (121); `Widgets/WidgetSettingsView.swift:WidgetSettingsView` (6) | SwiftUI `Section` rows | `ios/settings.png`, `ios/learn-reminder.png`, `ios/widget-settings.png`. The check-in sheet was not captured: it is opened by hand and has no launch route. |
| iPad | Settings | same | | `ipad/settings.png` |
| Android | More → Settings & data (privacy card); Learn page reminder; widget settings | `ui/MoreScreen.kt:SettingsPage` (202), `PrivacyCard` (346); `ui/LearnViews.kt:LearnPage` (217); `ui/WidgetSettings.kt:WidgetSettingsScreen` (31) | `SwitchRow`, `ListCard` | `android/settings.png`, `android/learn-reminder.png`, `android/widget-settings.png` |

### 19. Sync conflict viewer

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Settings → Account & sync; conflict list | `SyncConflicts.tsx:SyncConflicts` (189); `CloudSettings.tsx:SyncSettings` (627), `Confirm` (22) | `cloud.css`, `Modal` | `desktop/settings-account-sync.png` (signed out). Conflict viewer not captured: it needs a real two-device sync conflict, and the scratch app's sync server was pointed at an unreachable address. |
| iPhone | Account & sync; conflict sheet | `Screens/Sync/AccountSyncView.swift:AccountSyncView` (7), `SyncConflictSheet` (840) | SwiftUI `Section` rows | `ios/sync.png`. Conflict sheet not captured, for the same reason. |
| iPad | Same | same | | Not captured, for the same reason. |
| Android | Account & sync; conflict dialog | `ui/CloudScreen.kt:SyncConflictDialog` (550) | `AlertDialog`, `ListCard`, `ListRow` | `android/sync.png`. Conflict dialog not captured, for the same reason. |

### 20. Confirmation and impact dialogs

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| Desktop | Generic confirm (`App.tsx` `confirm`, 472; used at 502, 608, 829); `CloudSettings.tsx:Confirm` (22); Reconcile; the category delete dialog; impact preview in Quick assign. Deleting a transaction has no dialog: it deletes and shows an Undo toast. | `App.tsx` `confirm`; `forms.tsx:Modal` (86), `ReconcileForm` (1227); `ui/Toast.tsx:ToastProvider` (72) | `Modal`, destructive button style | `desktop/reconcile.png`, `desktop/category-delete.png`, `desktop/quick-assign-dialog.png`, `desktop/undo-toast.png` |
| iPhone | `.confirmationDialog`, e.g. "Delete transaction?" (`TransactionEditor.swift:400`); reconcile; quick assign preview | as listed | `.confirmationDialog`, `UI/Toasts.swift` | `ios/confirm-delete-transaction.png`, `ios/reconcile.png`, `ios/quick-assign-preview.png` |
| iPad | Same patterns | same | | Not captured separately; same as iPhone. |
| Android | `AlertDialog` for delete (`TransactionsScreen.kt:1339`; bulk delete at 685); reconcile; quick assign preview | as listed | M3 `AlertDialog` | `android/confirm-delete-transaction.png`, `android/reconcile.png`, `android/quick-assign-preview.png` |

### 21. iOS and Android widgets (bills, coming up)

| Platform | Closest screen | File:component | Reuse | Capture |
|---|---|---|---|---|
| iOS | Coming up, Next bill, Bill calendar widgets | `Widgets/WidgetViews.swift:ComingUpView` (736); `Widgets/WidgetMore.swift:NextBillView` (522), `BillCalendarWidgetView` (1300); data from `Widgets/WidgetSync.swift` | — | Rendered by `WidgetRenderTests` (`ios/UrBudgetTests/WidgetTests.swift:555`): `ios/widgets-light-large.png` (Coming up), `ios/widgets-light-more-large.png` (Next bill, Bill calendar), `ios/widgets-light-small-medium.png`, `ios/widgets-light-more.png`, `ios/widgets-dark-large.png`, `ios/widgets-dark-more-large.png`, `ios/widgets-arabic-large.png`, `ios/widgets-arabic-more-large.png`, `ios/widgets-no-amounts-large.png`, `ios/widgets-no-amounts-more-large.png` |
| Android | Coming up, Next bill, Bill calendar Glance widgets | `widgets/Widgets.kt:ComingUpWidget` (417); `widgets/MoreWidgets.kt:NextBillWidget` (301), `BillCalendarWidget` (901); `widgets/WidgetUi.kt` | `GlanceTheme` / `ColorProvider` setup in `WidgetUi.kt` | Not captured: Glance widgets render only in a launcher host. The headless emulator has no visible launcher, and real devices were off limits. Widget settings are in `android/widget-settings.png`. |

## Reproducing the captures

All data is synthetic. It starts from the showcase seed (`scripts/screenshots/showcase-data.mjs`,
"Family Budget"). The seed is extended with:

- a "Car Payment" category with a $320 target, linked to the "Auto Loan" account's loan terms
  (5.49%, $320 a month), with July–November payments;
- a hidden "Gym Membership" category;
- a closed "Old Checking" account;
- a $2,000 "Year-end Bonus" on 1 Dec, so Unassigned is +$1,530.

- **iPhone / iPad:**
  1. Run `node scripts/screenshots/seed-ios.mjs --langs en,ar --out <dir>` and apply the
     additions.
  2. Copy the JSON into the app's Documents.
  3. Launch the Debug build with `-seed <file>.json -theme light|dark -guide.tips off
     -usageCounts NO`, plus `-tab <tab>` and `-open <route>`.
     - `LaunchRoute` is at `Screens/More/MoreView.swift:301`.
     - Routes include `unassigned`, `category`, `needs`, `target`, `categoryDetails`, `move`,
       `arrange`, `edit`, `categoryPicker`, `register`, `loanRegister`, `cardRegister`,
       `addAccount`, `reconcile`, `pay`, `loanDetails`, `filters`, `reimbursePartial`,
       `report:<id>`, `schedules`, `loans`, `payees`, `settings`, `sync`, `learn` and
       `widgets`.
     - Arabic: add `-AppleLanguages "(ar)" -AppleLocale ar_SA`.
     - Bank import: `-openFile statement.csv`.
  4. Capture with `xcrun simctl io <udid> screenshot`.
- **Android:**
  1. Build a separate test copy with `./gradlew :app:assembleDebug -PandroidAbis=arm64-v8a
     -PdebugSuffix=.uirefs` and install it as `app.urbudget.uirefs` on the headless
     `urbudget_phone` emulator.
  2. Seed it with a copy of `scripts/screenshots/seed-android.mjs` pointed at that package. Set
     the library entry to `lifecycle='active'`, or the app opens on Welcome.
  3. Navigate:
     - with `adb shell am start -a android.intent.action.VIEW -d 'urbudget://open/<route>'`
       (routes in `widgets/WidgetLinks.kt:83`);
     - or with `--es app.urbudget.page '<Payees & rules|Settings & data|Learn|Account & sync|Scheduled|Bank messages>'`.
  4. Dark mode: `cmd uimode night yes`. Arabic: the per-app locale.
- **Desktop:**
  1. Run Vite on 127.0.0.1:1420, and run the debug Tauri binary with
     `LOCAL_BUDGET_DATA_DIR=<scratch dir>` and `URBUDGET_API=http://127.0.0.1:9`, so nothing syncs.
  2. Import the seed JSON as a new budget.
  3. Set the theme with `localStorage["lb:theme"]` (`light` or `dark`) and reload. Set the
     language with `setPref("language", "ar")` from `src/prefs.ts`.
  4. Capture the window with `screencapture -l <window id>`. The window is 1360×900 logical,
     so captures are 2720×1800.
