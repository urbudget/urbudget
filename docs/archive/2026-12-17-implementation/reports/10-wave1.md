# 10 · Amount privacy and accessible reveal: wave 1 report

F16 (Request 54): Hide amounts in the app. Brief: [10-privacy.md](../10-privacy.md). Text for Gemini: [inventory/10.md](../inventory/10.md).

## 1. Branch and commits

- **Branch:** `worktree-agent-ae91deb0e846cbb68`. It starts at c133b5f9 (`claude/release-2026-12-integration`).
- **Worktree:** `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-ae91deb0e846cbb68`

| Commit | What |
| --- | --- |
| 316f5f06 | Hide amounts in the desktop app: policy, reveal and sweep (Request 54) |
| 3c29ed34 | Show Learn's made-up example figures while amounts are hidden (Request 54) |
| 5601d8c9 | Hide amounts in the iPhone app: policy, reveal, cover and sweep (Request 54) |
| 9f180db5 | Hide amounts in the Android app: policy, reveal, cover and sweep (Request 54) |
| (this report) | Brief 10 inventory and wave 1 report (Request 54) |

Nothing was pushed or merged.

## 2. Delivered by platform

### The same on all three clients

**The setting.** "Hide amounts in the app" is a device-local setting.
- It is off by default and read before the first financial paint.
- Each client keeps it in its existing preference store: desktop `lb:prefs`, iOS `UserDefaults` key `hideAmounts`, Android `NativePreferences` key `hideAmounts`.
- It never goes into the budget, a backup, sync or what the assistant is sent.
- Toggling it changes nothing in the budget and queues nothing. A test on each client proves this.
- The iOS and Android widget settings, and widget formatting, are untouched.

**One mask.** The policy lives inside the shared formatters.
- While amounts are hidden, every figure, its sign and its size become the same `•••`.
  - Desktop: `money`, `compactMoney`, `compactMoneyBy`, `plusMoney`.
  - iOS: `Money.format`, `Money.plain`, `Money.plus`, `money()`, `compactMoney`.
  - Android: `Money.format`, `Money.signed`, `compactMoney`.
- Explicit exact forms keep these exact:
  - what's stored, searched, sent to the engine, exported or typed
  - axis units, currency checks, lesson and format examples (synthetic figures)
  - conversation export, sync-conflict text built for a review, and the iOS Live Activity

  The exact forms are desktop `exactMoney` / `money(…, { exact: true })`, iOS `Money.exact` / `Money.plainExact` / `exactMoney`, and Android `Money.exact` / `Money.exactSigned`.

**What stays visible.** Status colours, icons, ratios and percentages remain. This covers the Balance Sheet debt ratio "{share} of assets", cash coverage "covers N months", percent changes and returns. They show state or proportion, not figures.

**Screen readers.** They hear "Amount hidden" instead of the mask (desktop `Amount`/`MaskText`, iOS `AmountText`, Android `MaskedAmount`).

**Charts.** Any chart whose axis is written in masks is replaced by a concealed placeholder ("Chart hidden while amounts are hidden"). That placeholder is an image with that accessible name and no shape, tooltip, hover or readout.
- Charts of amounts: concealed. This covers report column and line charts, net worth and cash-flow cards, Holdings value, gain and month charts, and the loan payoff chart.
- Charts of rates, days or shares: kept, with their amount labels masked. This covers donut, treemap and bar lists.

**Engine and assistant prose.** It is never filtered with a digit expression. The whole block is withheld behind its own eye. This covers:
- assistant replies, saved and streaming (the desktop stream is blocked before first render)
- steps, thinking lines, proposal cards (title included) and the desktop card live-region announcement
- YNAB failure text, bank-line reasons, and money-move descriptions (named by kind instead)

**Reveal.** A reveal is never global.
- A field, reply, card or review holds its own reveal behind an accessible eye (pressed or selected state, a label, and each platform's icon-button pattern).
- Under a review's reveal its figures are exact. Examples: a proposal card's impact rows, or a sync or YNAB conflict's versions.
- Every reveal ends on:
  - the reveal closing
  - the app going to the background (desktop: window blur or hidden)
  - another budget opening
  - the setting changing (desktop also on the `storage` event)

**Editing.**
- An amount field opened with a figure shows the mask until it is deliberately revealed: desktop `PrivateAmountInput`, click or Enter or Space, read-only until then, with the accessible name "{field}, amount hidden"; iOS and Android keypad `PadAmount`, a tap or typing over it.
- What the person types is always visible.
- The desktop fields remask on blur after saving.

**Copies, shares and exports.** While amounts are hidden, each one asks first ("Copy real amounts?", "Share real amounts?" on phones, "Export real amounts?"). Files keep exact figures.
- Desktop: the six bridge exports, printing a report, and copying.
- iOS: reply copy, report share/print/save, backup, CSV and investments exports. Share of a reply is omitted while hidden.
- Android: reply copy, report share/print/save, backup, register CSV and report CSV.

**Free-text warning.** It sits in the setting's help text. The person's own memos, names, messages and thread titles are never masked.

### Desktop

- **Policy:** `src/privacy.ts`.
- **React helpers:** `src/ui/privacy.tsx` and `src/ui/privacy.css`.
- **Export/copy prompt:** `src/PrivacyPrompt.tsx`.
- **Toggles:** a Settings row in `PrivacySettings.tsx`, plus a header eye `HideAmountsButton` beside Undo and Redo.
- **Re-render without remount:** `App` subscribes with `useAmountsHidden()`, so the whole tree re-renders on toggle.
- **Inactive window:** shows only masks, because every reveal ends on blur. Desktop has no OS snapshot to cover.
- **Sweep:**
  - budget rows and inspector, money moves popover, register and transaction rows
  - every amount field in `forms.tsx`, money popovers, loan details, loan payment and planner, card payment, reimburse and target editor
  - charts, forecast, reports shared bits, investments and holdings, pickers
  - bank import line table, YNAB import, sync conflicts
  - assistant replies, steps, cards and live region, report print
  - setup walkthrough sample, budget format sample (exact), and Learn lessons (exact, 3c29ed34)

### iOS

- **Policy:** `Core/AmountPrivacy.swift`. It uses a manual `ObservationRegistrar`, so any body that reads `hidden` follows it.
- **SwiftUI helpers:** `UI/AmountPrivacyViews.swift`.
- **Toggles:** the Settings Privacy row, and "Hide amounts" / "Show amounts" in the More actions menu (`BudgetActionsMenu`).
- **Cached pages follow the setting.**
  - Page caches carry the setting in their scope (`AmountPrivacy.scope`): `PageLoading.live`, `PageWarm`, the reports' keys, forecast and work-ahead, and the register base.
  - So a mounted report, or a page reached by Back, never paints content computed under the other setting.
- **Cover:** a `UIWindow` at `.alert + 1` per scene. It shows on `willDeactivate` and hides on `didActivate`, which covers app-switcher snapshots and iPad windows.
- **Remask:** on any non-active scene phase and on budget identity change.
- **Sweep:** Holdings, reports, the register export, the keypad, sync conflicts, YNAB and bank-file imports, Unassigned moves, assistant replies, steps, cards and reports, library and settings exports, and the loan payoff chart.

### Android

- **Policy:** `AmountPrivacy.kt`. It uses Compose snapshot state, read in `MainActivity.onCreate` before `setContent`.
- **Compose helpers:** `ui/AmountPrivacyViews.kt`.
- **Toggles:** a `SwitchRow` in `PrivacyCard` (More → Privacy & data), and an item in the overflow menu, after Undo and Redo.
- **Page scope:** `BudgetScope` carries the setting. Steps never cross settings, and warm-ahead results computed under the other setting are dropped.
- **Recents and cover:**
  - From API 33, `setRecentsScreenshotEnabled(!hidden)` follows the setting.
  - On every version a neutral cover (`AmountPrivacyCover`) is drawn as the activity pauses while hidden.
  - There is no `FLAG_SECURE`, so screenshots and screen sharing stay the person's choice.
- **Remask:** in `onStop`, and in `BudgetViewModel` when a budget is replaced or opened.
- **Sweep:**
  - Charts: `ColumnChart`, `LinesChart` and `MiniBars` are concealed.
  - Assistant: replies saved and live, steps, thinking, cards, copy, report share and print, and conversation export (exact).
  - Conflicts: sync (`CloudScreen`) and YNAB conflicts get a scoped reveal.
  - Imports: bank-file line amounts and reasons are masked.
  - Moves: Unassigned move descriptions are named generically.
  - Holdings: holding line (quantity × price), detail note, cash line, own-currency amount and broker value are masked.
  - Keypad starting figure, plus remember keys in Learn, the loan header, and the report notice and invested text.
  - Exports: backup, register CSV and report CSV ask first.
- **Notifications:** none of the Android notifications carry amounts (SMS found, check-in reminder, reading service), so nothing changed there.

## 3. Contracts published

Feature owners should call these. Each list gives the masked, revealed and accessible forms. The examples are also in each helper file's header comment.

### Desktop (`desktop/src/privacy.ts`, `desktop/src/ui/privacy.tsx`)

```tsx
money(cents)                        // "•••" while hidden; money(cents, { exact: true }) / exactMoney for files, search, inputs
<Amount value={balance} />          // mask with sr-only "Amount hidden"; title/aria never carry the figure
const reveal = useReveal();         // a scoped reveal; ends on close, blur, budget switch, setting change
<RevealButton revealed={reveal.revealed} onToggle={reveal.toggle} label={t("Show amounts")} />
<RevealScope revealed={reveal.revealed}>{/* rows using const money = useMoney() */}</RevealScope>
<Masked label={t("…hidden while amounts are hidden")}>{engineText}</Masked>   // whole block, never filtered
<MaskedBlock …/>                    // the same with its own eye
<PrivateAmountInput value={text} onChange={…} aria-label={t("Amount")} remaskOnBlur />
if (useMasked()) return <ConcealedChart height={180} />;
if (amountsHidden() && !(await confirmRealValues("export"))) return;   // "copy" | "export"
remaskForBudget(id); remask();      // lifecycle
```

### iOS (`Core/AmountPrivacy.swift`, `UI/AmountPrivacyViews.swift`)

```swift
Text(Money.format(cents, currency))          // "•••" while hidden; Money.exact / exactMoney never mask
AmountText(cents, currency)                  // VoiceOver: "Amount hidden"
@State var reveal = AmountReveal()           // scoped; ends at AmountPrivacy.shared.remask()
AmountRevealButton(reveal: $reveal)          // eye / eye.slash, borderless, .isSelected
MaskedBlock(reveal: $reveal, label: "Card hidden while amounts are hidden", show: "Show card") { card }
ConcealedChart.when(masked, height: 200) { chart }
RealValuesRequest.ask(.export, into: $request) { export() }; view.realValuesConfirmation($request)
AmountPrivacy.scope(pageScope)               // cache keys that must follow the setting
```

### Android (`AmountPrivacy.kt`, `ui/AmountPrivacyViews.kt`)

```kotlin
Text(Money.format(cents, currency))          // "•••" while hidden; Money.exact / exactSigned never mask
MaskedAmount(cents, currency)                // TalkBack: "Amount hidden"
val reveal = rememberAmountReveal()          // scoped; ends at AmountPrivacy.remask()
AmountRevealButton(reveal)                   // IconButton, Visibility / VisibilityOff, muted tint
MaskedBlock(reveal, stringResource(R.string.privacy_card_hidden), stringResource(R.string.privacy_show_card)) { Card() }
revealedMoney(cents, currency)               // exact under a MaskedBlock's reveal (LocalAmountsRevealed)
if (concealChart(model.tickLabels)) ConcealedChart(height) else Chart(model)
val realValues = rememberRealValues(); realValues.ask(RealValues.Export) { launch() }; realValues.Host()
AmountPrivacy.scope(scope)                   // keys that must follow the setting (pageScope does this already)
```

## 4. Shared-file edits

Every hunk is small: a few lines at each site. Only the new files are larger.

- **Desktop, new:** `privacy.ts`, `ui/privacy.tsx`, `ui/privacy.css`, `PrivacyPrompt.tsx`, `privacy.test.tsx`.
- **Desktop, edited (316f5f06, 3c29ed34):**
  - App shell and wiring: `App.tsx` (header eye, prompt host, budget remask), `prefs.ts`, `format.ts`, `bridge.ts` (`asked()` around six exports).
  - Budget and moves: `BudgetPage.tsx`, `BudgetInspector.tsx`, `CategoryRow.tsx`, `MovesPopover.tsx`, `moves.ts`, `budgetEdits.ts`.
  - Register and amount forms: `Register.tsx`, `TransactionRow.tsx`, `forms.tsx`, `MoneyPopovers.tsx`, `LoanDetails.tsx`, `LoanPayment.tsx`, `LoanPlanner.tsx`, `CardPayment.tsx`, `Reimburse.tsx`, `TargetEditor.tsx`.
  - Charts and reports: `charts/Charts.tsx`, `charts/scale.ts`, `reports/Forecast.tsx`, `reports/shared.tsx`, `Investments.tsx`, `holdings.ts`.
  - Imports and sync: `import/LineTable.tsx`, `YnabImport.tsx`, `SyncConflicts.tsx`.
  - Assistant: `assistant/Assistant.tsx`, `assistant/ProposalCard.tsx`, `assistant/Report.tsx`, `assistant/Assistant.test.tsx` (one test appended).
  - Settings, pickers and examples: `PrivacySettings.tsx`, `ui/Pickers.tsx`, `SetupWalkthrough.tsx`, `BudgetFormatFields.tsx`, `Guide.tsx`.
- **iOS, new:** `Core/AmountPrivacy.swift`, `UI/AmountPrivacyViews.swift`, `UrBudgetTests/AmountPrivacyTests.swift`.
- **iOS, edited (5601d8c9):**
  - Project: `project.pbxproj` (four entries per new file, added by hand; no xcodegen).
  - App and core: `UrBudgetApp.swift`, `Money.swift`, `RegisterIndex.swift`, `PageLoading.swift`, `Keypad.swift`, `WidgetSync.swift` (exact Live Activity).
  - Accounts and reports: `Holdings.swift`, `HoldingsPage.swift`, `ReportMath.swift`, `ReportsView.swift`, `ReportBodies.swift`, `ReportCharts.swift`, `LoanPlannerView.swift`.
  - Assistant: `AssistantPresentation.swift`, `AssistantProposalCard.swift`, `AssistantReport.swift`, `AssistantView.swift`.
  - Budget, imports and transactions: `UnassignedSheet.swift`, `BankFileImportView.swift`, `YnabImportView.swift`, `ReimburseSheet.swift`, `TransactionsList.swift`.
  - Library and sync: `LibraryView.swift`, `SettingsView.swift`, `AccountSyncView.swift`.
  - No `.xcstrings` catalog was committed.
- **Android, new:** `AmountPrivacy.kt`, `ui/AmountPrivacyViews.kt`, `test/…/AmountPrivacyTest.kt`.
- **Android, edited (9f180db5):**
  - App, settings and pages: `MainActivity.kt`, `BudgetViewModel.kt` (one remask line), `NativePreferences.kt`, `ui/Preferences.kt`, `ui/MoreScreen.kt`, `ui/App.kt`, `ui/PageLoading.kt`.
  - Formatting and engine text: `Money.kt`, `ReportMath.kt`, `RegisterIndex.kt`, `BankTextsAssistant.kt`, `ui/Keypad.kt`.
  - Holdings and investments: `HoldingsPage.kt`, `ui/HoldingsScreen.kt`, `ui/InvestmentsScreen.kt`.
  - Charts, reports and loans: `ui/Charts.kt`, `ui/ReportsScreen.kt`, `ui/LoanHeader.kt`, `ui/LoanPlanner.kt`.
  - Assistant, imports and sync: `ui/AssistantScreen.kt`, `ui/CloudScreen.kt`, `ui/YnabImportDialog.kt`, `ui/BankImportDialog.kt`, `ui/BudgetSheets.kt`.
  - Library, transactions and lessons: `ui/LibraryScreen.kt`, `ui/TransactionsScreen.kt`, `ui/GuideViews.kt`, `ui/LearnViews.kt`.
  - Strings: `res/values/strings.xml` (24 keys in the `<!-- Brief 10 -->` block at the end).

Rust has no edits. Engine prose is withheld whole on the clients, so no Rust message changed.

## 5. Checks

Driving the GUI was out of bounds under the agent rules. Evidence is therefore unit, component and code inspection. Anything that needs a screen, a screen reader or the OS switcher is marked unexecuted.

### F16: passed at unit and component level; device checks unexecuted

| Part | Desktop | iOS | Android |
| --- | --- | --- | --- |
| Off by default, device-only, persisted | Passed (`privacy.test.tsx` "is off until chosen…") | Passed (`testTheSettingIsThisDevicesAloneAndOffUntilChosen`) | Passed (`offUntilChosenAndSavedOnlyThroughItsOwnStore`) |
| Toggle changes no budget, no upload | Passed (no engine `invoke`, only `lb:prefs` written) | Passed (`testTogglingChangesNothingInTheBudget`: `BudgetStore` version, revision, budget and `onChange` count unchanged) | Passed in part (`togglingChangesNothingInTheBudget`). The setting has no path to the budget, but the test uses `UiPreferences(null)`, not a live view model. |
| One constant mask, exact forms kept | Passed | Passed | Passed |
| Screen-reader name | Passed (`Amount` sr-only text, title and aria) | Passed (`testVoiceOverReadsAmountHiddenAndARevealReadsTheFigure`) | Code only (`MaskedAmount`, keypad `clearAndSetSemantics`). Plain `Text(money())` sites read the bullets. |
| Charts concealed or kept | Passed (Column and Lines concealed with role img; Donut masked; percent Lines kept) | Code only | Passed (`aChartOfAmountsIsConcealedAndOneOfRatesIsNot`) |
| Scoped reveal and remask | Passed (blur, budget switch, setting change; `RevealButton` absent while shown) | Code plus `testAPageNeverShowsWhatWasWorkedOutWithTheOtherSetting` | Passed (`aRevealHoldsUntilTheNextRemask`, `aPageKeptWithTheOtherSettingIsNeverGivenBack`) |
| Assistant withheld (stream and history) | Passed (`Assistant.test.tsx` new test; `ProposalCard` "Show card" then Apply) | Code only | Code only |
| Copy and export warn, files exact | Passed (`confirmRealValues` Cancel/Export; `shownValue` exact) | Passed (`testSearchAndWhatsSentKeepTheFigures`) | Code only |
| Lifecycle cover | Not applicable: no OS snapshot; blur remasks | Unexecuted on device (cover window code) | Unexecuted on device (API 33+ recents flag and pause cover) |
| Toggle while away, before the first frame on Back | Passed (follows the setting live) | Code (scoped caches) | Code (scoped `BudgetScope`) |

### X07: partially verified; the rest blocked

**Verified at unit or code level:**
- **Launch:** the setting is read before the first paint on all three clients.
- **Resume:** reveals end on background or blur.
- **Register drill:** masked through the formatter. The register cache is keyed by the setting on iOS and Android.
- **Sync recovery:** conflicts are masked, with a scoped reveal. The desktop test passed.
- **Exports:** they warn and stay exact. The desktop test passed.
- **Loan preview:** the payoff chart is concealed on all three clients, and desktop loan inputs need a deliberate reveal.
- **Card shortcut:** desktop `CardPayment` uses `PrivateAmountInput`; the phones' keypad masks the starting figure.
- **Accessibility names:** the desktop and iOS tests passed.
- **Widgets:** they follow their own setting. Their formatting (`WidgetFormat` / widget `money`) is untouched, and the iOS Live Activity uses `exactMoney` under the widgets' own setting.

**Blocked:**
- The X07 "replacement dialog", and the new loan and card surfaces from briefs 02, 03 and 06, belong to other owners and haven't landed. They must adopt the contracts above.
- The final privacy audit (brief step 5) runs after integration and the Gemini pass.

**Unexecuted** (needs the GUI, which the agent rules forbid):
- A real VoiceOver or TalkBack pass
- The app-switcher snapshot and recents preview
- Screen sharing and native modals
- Desktop multi-window
- iPad resumption

## 6. Tests run with counts

| Suite | Command | Result | Baseline |
| --- | --- | --- | --- |
| Desktop | `npx tsc --noEmit -p tsconfig.json`; `npx vitest run` | tsc passed. 104 files; 1,218 tests: 1,205 passed and 13 failed. The 13 failures are only the catalog test "translates every string the code uses and has nothing unused", one per language (ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hans, zh-Hant). | 1,203 |
| iOS | `xcodebuild … -derivedDataPath build/dd … test` on simulator UrBudget-10 (C46C7681-1373-4427-B254-AC91C351F3DB, iOS 27.0) | 421 tests, 0 failures, including 6 new in `AmountPrivacyTests` | 415 |
| Android | `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 621 tests: 620 passed and 1 failed. The failure is `StringResourcesTest.everyStringIsTranslated`, which stops at `values-ar`; the same keys are missing in every locale. Six of the tests are new, in `AmountPrivacyTest`. | 615 |
| Rust | Not run: no Rust changes | — | 1,055 |

**Expected missing translations, desktop.** These are the 26 unique English keys:
- Moves: "Moved money", "Merged categories", "Change hidden while amounts are hidden"
- Prompts: "Copy real amounts?", "Export real amounts?", "Amounts are hidden in the app, but what you copy has the real figures.", "Amounts are hidden in the app, but the file you export has the real figures."
- Settings: "Hide amounts in the app", and the help text beginning "Shows ••• in place of amounts on this computer, …"
- Conflicts and imports: "Amounts are hidden. Show them to compare the versions.", "Show amounts", "Message hidden while amounts are hidden"
- Assistant: "Reply hidden while amounts are hidden", "Show reply", "Step hidden while amounts are hidden", "A card is ready to review.", "Card hidden while amounts are hidden", "Show card"
- Import lines: "Reason hidden while amounts are hidden", "Amount hidden"
- Privacy helpers: "Hidden while amounts are hidden", "Chart hidden while amounts are hidden", "{field}, amount hidden", "Click or press Enter to show and edit", "Hide amounts"

**Expected missing translations, Android.** These are the 24 keys:
- Settings: `settings_hide_amounts`, `settings_hide_amounts_detail`
- Labels: `privacy_hide_amounts`, `privacy_show_amounts`, `privacy_amount_hidden`, `privacy_chart_hidden`
- Hidden blocks and their show labels: `privacy_reply_hidden`, `privacy_show_reply`, `privacy_steps_hidden`, `privacy_show_steps`, `privacy_card_hidden`, `privacy_show_card`
- Moves, reasons and conflicts: `privacy_change_hidden`, `privacy_reason_hidden`, `privacy_compare_hidden`
- Copy prompt: `privacy_copy_title`, `privacy_copy_message`, `privacy_copy`
- Share prompt: `privacy_share_title`, `privacy_share_message`, `privacy_share`
- Export prompt: `privacy_export_title`, `privacy_export_message`, `privacy_export`

**iOS.** The catalogs weren't committed, so the new English is extracted at the lead's integration build.

## 7. UI references per surface

| Surface | Desktop | iOS | Android |
| --- | --- | --- | --- |
| Settings row | `.setting-row` toggle like "Count this copy as in use" (`PrivacySettings.tsx:17` beside `:24`) | `Toggle` with a `VStack` footnote like "Count this copy as in use" (`SettingsView.swift:334` beside `:341`) | `SwitchRow(…, subtitle, divider = true, subtitleLines = Int.MAX_VALUE)` like Usage counts (`MoreScreen.kt:349` beside `:352`) |
| Quick toggle | `.icon-button` in the header beside Undo and Redo (`App.tsx:1022`) | Item in `BudgetActionsMenu` (`UrBudgetApp.swift:879`), `eye` / `eye.slash` | `UrMenuItem` in `OverflowMenu` after Undo and Redo (`App.kt`), `Visibility` / `VisibilityOff` |
| Inline eye | `RevealButton`: `.icon-button` with `aria-pressed` | `AmountRevealButton`: the passphrase eye pattern, `.borderless` (`AccountSyncView.swift:547`) | `AmountRevealButton`: the `SecretField` trailing eye, `IconButton` with a muted tint (`CloudScreen.kt:537`). `RoundIconButton` (`Design.kt:389`) is for toolbar circles, not inline. |
| Copy and export prompt | `PrivacyPrompt` modal | `.alert` (`realValuesConfirmation`) | `AlertDialog` like Delete history (`AssistantSettings.kt:118`) |

## 8. Outstanding work and dependencies

1. **Other owners adopt the contracts.** These include the replacement dialog, new loan, card and account screens, rule previews, receipts and the guide explanations from briefs 01–09. Every new amount must go through the formatters. Engine prose must use `Masked`/`MaskedBlock`, and amount inputs must use `PrivateAmountInput` or the masked keypad.
2. **Final privacy audit (brief step 5).** It runs after integration, the widget work (09) and the Gemini English and translation pass. It uses distinctive synthetic amounts across rendered output, accessibility trees, stale callbacks, streaming chunks, hidden reports and loading placeholders, plus a real VoiceOver and TalkBack pass, the app switcher and recents, iPad resumption and desktop multi-window.
3. **Gemini.** Review the English and translate the keys in section 6 and the [inventory](../inventory/10.md). Desktop "Step hidden…" (singular) and phone "Steps hidden…" could be unified.
4. **Known limitations** (decisions, to revisit in the audit):
   - **Screen readers on phones:** plain `Text(money())` sites read "•••" as bullets instead of "Amount hidden". `AmountText` and `MaskedAmount` exist for that, and moving the busiest rows (budget, register, account rows) onto them is a follow-up.
   - **Search:** digits still match while amounts are hidden.
   - **Stale prompts:** a desktop toast built just before the toggle can show its amount for about 5 s, and `TooltipLayer` keeps a shown title until it closes.
   - **Editors stay visible:** the iOS and Android bank line editor (`LineFixSheet`) shows the file's cells.
   - **The person's own text:** memos, names, assistant messages and thread titles are not masked. The free-text warning covers them.
   - **Reveal on finish (iOS):** a live assistant reply's reveal resets when the reply finishes.
   - **Opening a report (phones):** opening an assistant report counts as its reveal, and share, print and save ask first.
   - **Pre-33 Android recents:** older Android versions rely on the pause cover being drawn before the snapshot, which is best effort.

## 9. Defects found

- **Flaky test:** the desktop `ImportPage` test failed once during development and passed on rerun. No change was made. It is worth watching for flakiness.
- **Inherited warning:** Kotlin reports "Condition is always 'true'" at `AssistantScreen.kt` (`change != null` in `ProposalCardBody`). It comes from the original card code, now in the extracted body, and is harmless.
- No defects were found in other owners' code.
