# 10 · Amount privacy: the Android sweep of December's surfaces

Brief 10, tracker checks X07 and F16 (Requests 35, 36). Wave 1 published the contracts. This sweep puts every
Android surface that is new or changed in December onto them, so that with Hide amounts on no figure shows and a
screen reader hears "Amount hidden" instead of bullets. All data used is synthetic.

## 1. Branch and commits

Branch `worktree-agent-a5cf29cfb74f8b5a6`, from `lead/merge` at `853438bb`. Nothing has been pushed.

| Commit | Area |
|---|---|
| `a1f1049c` | Shared rows read masks as "Amount hidden"; the masked amount field (`PrivateAmountField`) |
| `6cc5e03d` | Compile fix for the shared modifier; a sheet's confirm button reads "Amount hidden" |
| `1e464101` | Budget page and its sheets |
| `86646cf1` | Loans, card payment, accounts and reimbursement |
| `0b388dd4` | Reports, forecast, charts and holdings (with the page-loading guard's allowlist) |
| `68000b56` | Imports, bank texts, payees, edit review, sync and YNAB conflicts |
| `7166b6f0` | Register, guide and assistant |
| `53a5f5be` | Tests with hiding on (`PrivacySweepTest`) |
| this report | |

No strings were added, so `inventory/privacy-sweep-android.md` is not needed.

## 2. What the sweep added to the contracts

All of these are in `ui/AmountPrivacyViews.kt`.

- **`spokenAmounts(text)`** replaces each mask with the words "Amount hidden".
- **`Modifier.spokenAmounts(text)`**
  - While amounts are hidden and the text holds a mask, it replaces the node's semantics with that spoken form. Otherwise it changes nothing.
  - It goes last in a Text's modifier chain, so a clickable, test tag or tour target placed before it keeps working.
  - Text that is already written with `money()` or `Money.format` gets it. No call site needs the amount in cents.
- **`PrivateAmountField(value, onChange, label, modifier, ltr)`** is for an amount field that opens holding a figure of the budget's.
  - While hidden it shows the mask with an eye. TalkBack reads "label, Amount hidden".
  - A tap, or TalkBack's action, shows the figure and focuses the field.
  - Once something has been typed it stays visible. An empty or zero field is a plain `Field`.
- **The shared blocks speak their masks:**
  - In `Design.kt`: `SheetHeader` title and confirm, `PrimaryButton`, `SecondaryButton`, `PhoneTopBar` subtitle, `AvailablePill`, `ListRow`, `CheckRow`, `TagChip`, `SmallAction`, `FilterPill`, `Figure`, `Notice`.
  - `FoldingHeader`.
  - In `Components.kt`: `FormError`, `Choice` and its options, `EmptyState` and `QuietPrompt`.
  - Toasts.
  - Most December surfaces render through these, so the shared fix covers them.

## 3. Inventory

Statuses:

- **leak-fixed:** a figure was visible, or reachable, while hidden.
- **leak-fixed (TalkBack):** what showed was masked, but a screen reader got the bullets, or a figure, instead of "Amount hidden".
- **already-correct:** no change was needed.
- **intentionally visible:** shown on purpose, with the reason.

### 3.1 Shared rows and fields

| Surface | Where | Status | Notes |
|---|---|---|---|
| Sheet titles and confirm buttons ("Pay •••") | `Design.kt:SheetHeader` | leak-fixed (TalkBack) | |
| Primary and secondary buttons | `Design.kt` | leak-fixed (TalkBack) | |
| Top bar subtitle | `Design.kt:PhoneTopBar` | leak-fixed (TalkBack) | |
| Available pill | `Design.kt:AvailablePill` | leak-fixed (TalkBack) | |
| List rows: title, subtitle, value | `Design.kt:ListRow` | leak-fixed (TalkBack) | The busiest shared row. |
| Check rows, chips, small actions, filter pills | `Design.kt` | leak-fixed (TalkBack) | |
| Figures and notices | `Design.kt:Figure`, `Notice` | leak-fixed (TalkBack) | |
| Folding section totals | `ListParts.kt:FoldingHeader` | leak-fixed (TalkBack) | |
| Form errors, choice values and options, empty states | `Components.kt` | leak-fixed (TalkBack) | |
| Toasts (polite live region) | `Toasts.kt` | leak-fixed (TalkBack) | A toast that names an amount announces "Amount hidden". |
| Amount fields seeded from the budget | `AmountPrivacyViews.kt:PrivateAmountField` | leak-fixed | Adopted at the 13 sites listed below. |

### 3.2 Budget page and sheets

| Surface | Where | Status | Notes |
|---|---|---|---|
| Category row Assigned and its detail ("••• more needed") | `BudgetScreen:CategoryLine` | leak-fixed (TalkBack) | |
| Available pill and its state description | `BudgetScreen:PillText` | leak-fixed (TalkBack) | |
| Group band totals | `BudgetScreen:GroupBand` | leak-fixed (TalkBack) | |
| Unassigned banner | `BudgetScreen:UnassignedBanner` | leak-fixed | It speaks "Amount hidden". While hidden the figure no longer rolls up or down on an edit, since the direction showed the change. |
| Uncategorized row | `BudgetScreen:UncategorizedLine` | leak-fixed (TalkBack) | |
| Future-assigned, shortfall and needs-category notices | `BudgetScreen` | already-correct | The shared `Notice`. |
| Month note | `BudgetScreen` | intentionally visible | The person's own text. |
| Budget model and page caches | `BudgetModel`, `PageLoading` | already-correct | The page scope carries the setting (wave 1). |
| Category sheet: Available, target words, "funded of total" | `BudgetSheets:CategorySheet` | leak-fixed (TalkBack) | |
| Assigned row while editing on the keypad | `BudgetSheets:CategorySheet` | leak-fixed | The stored figure stays masked until typed over. What is typed now shows; before, it was masked too. |
| Category money moves, sheet and history | `BudgetSheets:categoryMoves` | leak-fixed | An engine description with figures in it is named "Change hidden while amounts are hidden". Both caches are keyed on the setting. |
| Carried, Activity, Upcoming, Target and linked-loan rows (reservations, held for earlier) | `BudgetSheets:CategorySheet`, `LinkedTargetRows` | already-correct | Shared `ListRow`. |
| Keypad suggestion pills | `BudgetSheets` | already-correct | Shared `FilterPill`. Picking one masks again. |
| Spending by subcategory, and its "excluded" line | `BudgetSheets:ActivityByChild` | leak-fixed (TalkBack) | |
| Forecast treatment help | `BudgetSheets:ForecastTreatmentField` | leak-fixed (TalkBack) | The builder already masked (`money()`). |
| Target editor amount | `BudgetSheets:TargetEditor` | already-correct | `PadAmount`. |
| Move money and Cover: both ends, picker | `BudgetSheets:MoveMoneySheet` | already-correct | `PadAmount` and `AvailablePill`. |
| Unassigned sheet figure | `BudgetSheets:UnassignedSheet` | leak-fixed (TalkBack) | |
| Unassigned sheet rows, Quick assign preview and outcomes, recent changes | `BudgetSheets` | already-correct | Shared blocks. Wave 1 names changes generically. |
| Expected income in budget planning | `BudgetSheets:BudgetPlanningDialog` | leak-fixed | Now a `PrivateAmountField`. It opened showing the saved figure. |
| Delete group, arrange categories | `BudgetSheets`, `ArrangeCategories` | already-correct | Counts and names only. |
| Number-format examples | `BudgetSettings:numberExample` | intentionally visible | A made-up sample, not a budget figure (wave 1's exact-example rule). |
| Underfunded view; wide, tablet and fold docked layouts | `BudgetScreen` | already-correct | Built from the same `CategoryLine` and `CategorySheet`. Not checked on a device: see section 6. |

### 3.3 Loans, card payment, accounts, reimbursement

| Surface | Where | Status | Notes |
|---|---|---|---|
| Loan header facts (owed, payment, payoff date, interest) | `LoanHeader:LoanFacts` | already-correct | Shared `Figure`. The rate stays visible: it is not an amount. |
| Loan header installment, funding, credit and problem lines | `LoanHeader:LoanHeader` | leak-fixed (TalkBack) | |
| Loans in a payment category's sheet | `LoanHeader:CategoryLoan` | leak-fixed (TalkBack) | |
| Record payment: installment, applied, principal, owed after, costs | `LoanHeader:LoanPaymentSheet` | leak-fixed (TalkBack) | The keypad already masks its starting figure. "Pay •••" is spoken through `SheetHeader`. |
| Loan issues: waivers, repairs, coverage, late extras, action labels | `LoanPayoff:LoanIssues` | leak-fixed (TalkBack) | Review sentences hold only dates. |
| Remove estimate | `LoanPayoff:LoanEstimateSheet` | leak-fixed (TalkBack) | |
| Statement split | `LoanPayoff:LoanStatementSheet` | leak-fixed (TalkBack) | The part fields open blank. |
| Payoff plan: monthly amount field | `LoanPayoff:LoanPlanSheet` | leak-fixed | Now a `PrivateAmountField`. It opened with the saved plan's payment, or the loan's. |
| Payoff plan: funding and preview sentences | `LoanPayoff:LoanPlanSheet` | leak-fixed (TalkBack) | |
| Compare debts | `LoanPayoff:LoanCompareSheet` | leak-fixed (TalkBack) | The limit field opens blank. |
| Reshape payment lines | `LoanPayoff:LoanReshapeSheet` | leak-fixed (TalkBack) | New cost lines open blank. |
| Payoff planner: its cached view | `LoanPlanner:LoanPlannerSheet` | leak-fixed | It was cached without the setting, so turning hiding on left real figures and an unconcealed chart up. The setting is now a key, and a view built under the other setting is never shown. |
| Payoff planner: plan, reservations, compare cells, schedule | `LoanPlanner` | leak-fixed (TalkBack) | |
| Payoff planner chart | `LoanPlanner:payoffChart` | already-correct | Concealed when its axis is masked (wave 1). |
| Loan details: payment and fees fields | `LoanDetails` | leak-fixed | Now `PrivateAmountField`. |
| Loan details: rate and rate changes | `LoanDetails` | intentionally visible | Rates are not amounts. |
| Card payment options and sources | `CardPayment:CardPaymentSheet` | leak-fixed (TalkBack) | The keypad opens empty. |
| Accounts tab: net worth and account rows | `AccountsReports:AccountsScreen`, `AccountRow` | leak-fixed (TalkBack) | One of the busiest rows. The page cache follows the setting. |
| Accounts tab: section totals | `AccountsReports` | already-correct | `FoldingHeader`. |
| Close or reopen an account | `AccountsReports` | already-correct | The impact lines hold no amounts. The toast speaks. |
| Account dialog: opening balance, credit limit | `AccountsReports:AccountDialog` | leak-fixed | Now `PrivateAmountField`. A new account's balance still opens empty. |
| Account dialog: "balance starts at" preview | `AccountsReports:AccountDialog` | leak-fixed (TalkBack) | |
| Reconcile: bank balance field | `AccountsReports:ReconcileDialog` | leak-fixed | Now `PrivateAmountField`. It opened at the cleared balance. |
| Reconcile: cleared figure | `AccountsReports:ReconcileDialog` | leak-fixed (TalkBack) | |
| Reimburse: progress, full amount, too-much and left-after lines; delete-deposit dialog | `Reimburse:ReimburseSheet` | leak-fixed (TalkBack) | The partial keypad opens empty. |
| Reimburse: expense card, matching deposits | `Reimburse:ExpenseCard`, `CandidateRow` | leak-fixed (TalkBack) | |
| Reimburse: reduced-detail list, earlier reimbursements | `Reimburse` | already-correct | `ListRow` and `SmallAction`. |
| Reimbursement rows in the transaction editor | `TransactionsScreen:ReimburseRow` | leak-fixed (TalkBack) | |

### 3.4 Reports, forecast, charts, holdings

| Surface | Where | Status | Notes |
|---|---|---|---|
| Report caches: view, forecast view, uncategorized notice, invested note, month strip | `ReportsScreen` | leak-fixed | Their language key is now `AmountPrivacy.scope(languageKey())` and the strip's key includes the setting. Turning hiding on with a report open kept the real figures. |
| A view or forecast built under the other setting, for the frame its next one takes | `ReportsScreen` | leak-fixed | While hidden, one built while amounts showed is never drawn. |
| Net worth statement | `ReportsScreen` (statement) | leak-fixed | Read again when the setting changes. |
| Drill sheet: income model and narrowed lines | `ReportsScreen:DrillSheet` | leak-fixed | Keyed on the setting. |
| Forecast: everyday spending and income fields | `ReportsScreen:EverydaySheet`, `IncomeSheet` | leak-fixed | Now `PrivateAmountField`. |
| Overview cards, big figure, picked month, subcategory lines | `ReportsScreen` | leak-fixed (TalkBack) | |
| Report CSV and subcategory CSV | `ReportsScreen` | already-correct | Ask first (wave 1, review 5). |
| Disclosures, asides, help, figure rows, payee rows, heat panel, notes, forecast rows, due now, assumed amount, drill lines, suggestion | `ReportViews` | leak-fixed (TalkBack) | About 21 sites. |
| Chart readout, bubble, labels, donut middle, bar rows, month strip, diverging rows, treemap, mini bars, tiles, legend | `Charts` | leak-fixed (TalkBack) | 18 sites. Charts of amounts were already concealed (wave 1). |
| Donut and bar lists (shares) | `Charts` | intentionally visible | Wave 1's rule: shapes of shares stay; their amount labels are masked. |
| Saved views | `SavedViewsSheet` | already-correct | Names and messages only. |
| Holdings: days, income, metric and stat values and notes, kind, rows, value and gain | `HoldingsScreen` | leak-fixed (TalkBack) | 11 sites. |
| Holding detail figure and note | `HoldingDetails:HoldingSummary` | leak-fixed (TalkBack) | |
| Holdings file preview "quantity × price" | `HoldingsSetup` | leak-fixed | It showed the holding's worth. It is now masked, as `HoldingsPage.line` is. |
| Holdings "last value" line | `HoldingsSetup:TypedValueSheet` | leak-fixed (TalkBack) | The typed value field opens empty. |
| Broker value, investment figures | `InvestmentsScreen` | already-correct | Already masks; the shared blocks speak. |
| Exchange rates, the Flex Query text | `InvestmentsScreen`, `HoldingsSetup` | intentionally visible | Not amounts. |

### 3.5 Imports, bank texts, payees, rules, subcategories, edit review, conflicts

| Surface | Where | Status | Notes |
|---|---|---|---|
| SMS review row amount before a budget amount exists | `SmsAnalysisReview:SmsTransactionRow` | leak-fixed | The text's raw written amount is masked. |
| SMS "needs amount" field label | `SmsAnalysisReview` | leak-fixed | The figure in the label is masked. It is still read as bullets: see section 5. |
| Bank texts: Show message, unclear and skipped rows, sources under the editor | `SmsAnalysisReview` (`SmsBodies`) | leak-fixed | Behind their own eye (`MaskedBlock`). Sender and date stay. |
| Bank messages inbox | `SmsImportScreen:SmsMessageRow` | leak-fixed | Each body is behind its own eye. |
| SMS balances, bank check, transfer choices, decision bar and sheet | `SmsAnalysisReview` | leak-fixed (TalkBack) | |
| SMS split chips | `SmsAnalysisReview` | already-correct | `TagChip`. |
| SMS analyzer notes | `SmsAnalysisReview` | intentionally visible | The rows' titles. The analyzer is told not to repeat the amount. |
| SMS setup: opening lines | `SmsSetupSection:SmsSetupRow` | leak-fixed (TalkBack) | |
| SMS setup: balance and limit fields | `SmsSetupSection:SmsSetupDialog` | leak-fixed | Now `PrivateAmountField`. |
| SMS new-account balance | `SmsAnalysisReview:SmsNewAccountDialog` | already-correct | Opens at zero. |
| Bank file statement lines | `BankImportDialog:StatementLineItem` | already-correct | Masked (wave 1). `ListRow` now speaks. |
| Bank line editor | `BankImportDialog:LineFixSheet` | intentionally visible | It edits the file's own cells (wave 1's known limitation). |
| Bank review rows: amount, refund, lender's statement | `BankReview:BankReviewItem` | leak-fixed (TalkBack) | Their text was already masked. |
| Match options, import evidence | `EditorPreparation`, `BankTextsAssistant` | already-correct | Dates, payees and memos only; evidence is never displayed. |
| SimpleFIN balances and status | `BankConnectionsScreen` | already-correct | Figures through `money()` in shared blocks; the status sentences hold none. |
| Payee sheet count and total | `PayeeScreen:PayeeDialog` | leak-fixed (TalkBack) | The prepared sheet is keyed on the setting. |
| Payee recent lines | `PayeeScreen` | already-correct | `ListRow`. |
| Rule previews, payee default category and subcategory | `PayeeScreen:RuleDialog`, `ChildChoice` | already-correct | Counts and names. |
| Subcategory pickers: pills, searched rows | `SubcategoryViews` | already-correct | `AvailablePill`. The spoken row says "Amount hidden" (A5-02). |
| Subcategory management | `SubcategoryViews:SubcategoriesEditor` | already-correct | No amounts. |
| Category delete preview: this month's figures | `CategoryReplacement` | already-correct | `ListRow`. |
| Category delete: usage, choices, keep as subcategory | `CategoryReplacement` | already-correct | Counts and names. |
| Edit review: reconciled entries and balances | `EditReviewDialog:ReconciledChanges` | leak-fixed | Masked, with a scoped reveal to compare. Under the reveal the figures are exact. |
| Edit review: upgrade reasons, generic sections | `EditReviewDialog` | already-correct | Words and counts. See section 5. |
| Sync conflict values, every kind (December's subcategory, payee pair, loan, F05) | `CloudScreen:SyncConflictDialog` | leak-fixed (TalkBack) | Visually already behind the scoped reveal. The labels are names only. |
| Sync approval sentences | `SyncApproval` | intentionally visible | Sync status, no figures. |
| YNAB conflict and difference values | `YnabImportDialog` | leak-fixed (TalkBack) | |
| YNAB raw difference fallback | `YnabImportDialog:DifferenceRow` | leak-fixed | Raw JSON, possibly in cents, is behind its own eye. |

### 3.6 Register, guide, assistant

| Surface | Where | Status | Notes |
|---|---|---|---|
| Register row amount | `TransactionsScreen:TransactionLine` | leak-fixed (TalkBack) | The busiest row. Its text was already masked. |
| Scheduled row amount | `TransactionsScreen:ScheduleLine` | leak-fixed (TalkBack) | |
| Selection total | `TransactionsScreen` | leak-fixed (TalkBack) | |
| Day and scheduled bands' totals | `TransactionsScreen:Band` | leak-fixed (TalkBack) | |
| Account card's working balance | `TransactionsScreen:AccountSummaryCard` | leak-fixed (TalkBack) | Its cleared and uncleared figures are shared `Figure`s. |
| Register chips (reimbursement, loan) | `TransactionsScreen:TxChip` | already-correct | `TagChip`. |
| Register lines cache | `TransactionsScreen` | already-correct | The page scope carries the setting. |
| Split editor line amounts | `TransactionsScreen` (split card) | leak-fixed | Lines seeded from saved splits, or worked out from the total, showed their figures. They are now `PrivateAmountField`. |
| Split card's "use what's left" | `TransactionsScreen` | already-correct | `SmallAction`. |
| Register filter minimum and maximum | `TransactionsScreen` | intentionally visible | Thresholds the person typed into the filter. |
| Register CSV | `TransactionsScreen` | already-correct | Asks first (wave 1). |
| "How it adds up" (Explain this number): lines, total, what it says | `LearnViews:AddsUpCard` | leak-fixed (TalkBack) | Built with `money()`, so visually already masked. |
| Guide tip | `GuideViews:TipCard` | leak-fixed (TalkBack) | |
| First month's journey summary | `LearnViews:JourneyCard` | leak-fixed (TalkBack) | |
| Check-in steps and closing | `LearnViews` | leak-fixed (TalkBack) | |
| Learn's lesson player | `LearnViews:LearnScreen` | intentionally visible | Made-up lesson figures are now written exactly, as the first screen's `LessonScreen` already did (wave 1's rule). They had been masked. |
| Assistant card: Print | `AssistantScreen` | leak-fixed | Now asks first while hidden. The report sheet's own Print already did. |
| Assistant card: Open (the spreadsheet in another app) | `AssistantScreen` | leak-fixed | Now asks first while hidden. |
| Assistant card row editor: the engine's words and the amount | `AssistantScreen:ProposalRowEditor` | leak-fixed | The words are behind their own eye. The amount is a `PrivateAmountField`. Both outlived the card's reveal before. |
| Assistant replies, steps, cards, copy, share, save, export | `AssistantScreen` | already-correct | Wave 1. |

### 3.7 Widgets, notifications, settings

| Surface | Where | Status | Notes |
|---|---|---|---|
| Home-screen widgets, December's included | `widgets/` | intentionally visible | Wave 1's rule: they follow their own "no amounts" setting, and every figure goes through `WidgetScope.money` or a `hide` check. |
| Shopping run notification (left, total, status-bar chip on Android 16) | `widgets/WidgetWork.kt:ShoppingRun` | intentionally visible, flagged | Started from a category's sheet. It shows amounts under neither setting, as the iPhone's Live Activity does (`exactMoney`, wave 1). Wave 1's "no notification carries amounts" missed it. See section 5. |
| Weekly check-in reminder | `WeeklyReminder` | already-correct | No amounts. |
| SMS found, reading service, sign-in notifications | `SmsWorker`, `SmsReadingService`, `SignInService` | already-correct | No amounts. |
| Quick add tile | `widgets/WidgetWork.kt` | already-correct | Opens the editor; no text. |
| Hide amounts setting's own description | `MoreScreen` (`SwitchRow`) | intentionally visible | "Shows ••• in place of amounts" is now read as "Shows Amount hidden in place of amounts", which is accurate. |

**Counts.** 133 surfaces checked (a row may group a few sites of one surface). 83 were fixed: 27 visible leaks and 56 that only a screen reader reached. 37 were already correct. 13 are intentionally visible, one of them flagged for the audit.

## 4. Tests

The tests were run with:

`JAVA_HOME=/opt/homebrew/opt/openjdk@21 … bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a`

Counts come from `android/app/build/test-results/testDebugUnitTest/*.xml` (75 files).

| Run | Tests | Passed | Failed | Skipped |
|---|---|---|---|---|
| Final | 745 | 744 | 1 | 0 |

- **The one failure:** `StringResourcesTest.everyStringIsTranslated`. It was expected: December's untranslated keys are waiting for Gemini. This sweep added no strings.
- **An earlier run** also failed `PageLoadingGuardTest.pagesUseTheSharedLoadingPieces`. Two report loaders had gained the setting as a key, and the guard's allowlist named their old keys. The allowlist now names the new keys, in commit `0b388dd4`.
- **`PrivacySweepTest`:** 11 tests, all passing. The synthetic figures are 7,341.29 and 86.17.
  - **The builders:** loan installment, funding, reservation and repair; a category's moves; forecast help; statement charge and refund; the category report's rows, ring and tiles.
    - While hidden, each carries neither figure and has a mask in their place.
    - While shown, each carries both figures, so the check can tell the difference.
  - **What a screen reader hears:** "Amount hidden", never the bullets. Text with no mask is left alone.
  - **When a field is masked:** only when it holds a figure. Empty and zero fields stay plain.
  - **Reveal:** shows one surface exactly, and ends at the next remask.
  - **Source checks** (Compose cannot be drawn on the JVM here):
    - The 11 seeded amount fields are `PrivateAmountField`.
    - Every bank text in the review and the inbox is behind an eye.
    - Every assistant print, open and share asks first.
- **Compose UI tests:** none written. The JVM test classpath has no Robolectric or Compose test runtime.
- **Instrumented tests (`androidTest`):** not run, because the rules keep emulators and the Fold off-limits.

## 5. Decided against, and known limits

- **Shopping run notification: no change.**
  - It sits outside the app, like the widgets and the iPhone's Live Activity. Both platforms show it exactly today.
  - Hiding it needs new wording, either under Hide amounts or under the widgets' "no amounts" setting.
  - The final audit should decide which setting governs it, on both platforms.
- **Bank texts: no new string.** They reuse "Amount hidden" / "Show amounts" for their eye. The desktop says "Message hidden while amounts are hidden"; Gemini may want a phone key to match.
- **Two taps for a bank text while hidden.** "Show message" opens the row, then the text has its own eye. Keeping them separate means the reveal ends at remask.
- **The SMS amount field's label** is masked, but TalkBack still reads its mask as bullets, because a `Field` label can't carry separate speech.
- **Card payment's "Another amount"** masks an amount the person has just typed. That hides more than needed, so it is not a leak; left as is.
- **No tap-to-reveal on the Assigned row's keypad figure.** `PadAmount`'s type is too large for the row. Typing replaces the figure.
- **Split lines are masked even when worked out from a total the person just typed.** One tap shows them. Telling typed totals from stored ones would mean tracking where each total came from, which is more than this needs.
- **`EditReview.genericLine`** prints numbers through `Money.count`. A future section holding amounts would leak; today's sections hold only counts and words.
- **Bank review rows** are prepared once per review. The setting can't be changed while that modal is open.
- **Kept from wave 1:**
  - Search matches digits.
  - `LineFixSheet` shows the file's cells.
  - Shapes of shares (donut, bar lists) stay.
  - The person's own text (memos, names, notes, assistant messages) stays visible.

## 6. Left for the final audit (after translation)

1. **A real TalkBack pass.**
   - This sweep assumes TalkBack reads the `contentDescription` set by `clearAndSetSemantics` in place of the text, including inside merged rows (a `ListRow` with its value, the register row).
   - Listen to the register, budget and account rows, a sheet's "Pay •••", toasts, a `PrivateAmountField` (label, "Amount hidden", then the show action), and the bank-text eyes.
   - Repeat in Arabic. The mask is replaced with the translated "Amount hidden" inside a right-to-left sentence.
2. **Recents and the app switcher** on API 33 and later (`setRecentsScreenshotEnabled`) and earlier (the pause cover).
   - Include a sheet left open on a loan, the split editor and a `PrivateAmountField` that has been revealed: the reveal must end at remask.
3. **Folds and tablets:**
   - The Duo/Fold inner and outer screens.
   - Docked sheets beside the budget and register.
   - Rotation with a revealed field: a reveal is held in `remember`, so a configuration change should mask again.
4. **The shopping run's setting** (section 5), on both platforms.
5. **Gemini:**
   - The English for the bank-text eye (section 5).
   - The settings description now spoken with "Amount hidden".
6. **Widgets on a device** with the widgets' "no amounts" setting, for December's 14 widgets.
7. **`androidTest` UI tests**, once a device or emulator can be used.
