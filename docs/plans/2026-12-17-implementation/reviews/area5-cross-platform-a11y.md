# Review area 5 · Cross-platform behaviour, navigation and accessibility

Independent review of the December 2026 release, baseline `a58384ea` to integration commit `801a57e9`
(202 commits, 488 files). Reviewer did not write this code. No product code was changed; the one
added test demonstrates finding A5-04.

## Scope and method

**Read first:** `agent-rules.md`, the master plan (sections 1, 6, 8.3–8.8, 9.5, 9.9, 10 and 11),
`ui-references.md` (surfaces 1–13), `loan-records.md`, `review-decisions.md`, `tracker.md` (every
row and lead decision), `reports/06-wave3.md` and the Boundaries sections of briefs 01–10.

**Checks in scope:** A15, A19, A21, A30, A33, A34, A35, L01, L11, X09–X12, X15, X19, F07, F16, F18.
The tracker's known open items were left out, as were the gaps already assigned elsewhere: 06
wave 2, storage and sync integration (X13, store, review dialogs) and Help.

**Method:** for each feature, the three clients were read side by side against the engine's
answer (`crates/urbudget-core`): which engine fields each client shows, how it gets there and
back, what a screen reader is given, and what hides while amounts are hidden. Files read in
full or in the parts that matter, by feature:

| Feature | Desktop | iOS | Android | Engine |
| --- | --- | --- | --- | --- |
| F07 saved views | `savedViews.ts`, `ui/DatePickers.tsx` (`rangeFor`), `SavedViewsButton.tsx` | `Core/SavedViews.swift`, `TransactionsList.swift` (diff) | `SavedViews.kt`, `TransactionsScreen.kt` 380–396 | — |
| F18 weekly check-in | — | `GuideJourney.swift` (diff) | `WeeklyReminder.kt`, `Guide.kt`, `ui/LearnViews.kt`, `AndroidManifest.xml` (diffs) | `guide/journey.rs` |
| Widgets (X09 due labels) | — | `WidgetModel.swift`, `WidgetViews.swift`, `WidgetMore.swift` | `WidgetData.kt`, `Widgets.kt`, `MoreWidgets.kt`, `WidgetUi.kt` | `widgets.rs` |
| F16 hide amounts | `ui/privacy.tsx`, `bridge.ts` (`asked`), `budgetEdits.ts` | `AmountPrivacy.swift`, `Money.swift`, `AccountSyncView.swift` 880–1000 | `Money.kt`, `ui/App.kt` (diff) | — |
| Report drill, Back, export (X07, X11, A21) | `App.tsx` (diff, `planningEditor`, `openFromReport`/`backToReport`), `bridge.ts` 444 | `ReportsView.swift` (`ReportDrillView` 2183–2335, report CSV 1366–1377), `ReportBodies.swift` | `ReportsScreen.kt` (`DrillSheet` 1230–1320, report CSV 942), `ui/App.kt` (`reportsReturns`, `subcategoryFor`) | `commands.rs` (`subcategoryCsv`) |
| Subcategory pickers (section 10 accessibility) | `ui/Pickers.tsx` 100–200, `ui/Combobox.tsx`, `categories.ts` (`subcategoryPath`) | `UI/Pickers.swift`, `Core/SubcategoryPath.swift` | `ui/SubcategoryViews.kt`, `Subcategories.kt` | — |
| Reimbursement (A30) | `Reimburse.tsx` | `ReimburseSheet.swift` | `ui/Reimburse.kt` | `reimburse.rs` |
| Category replacement | `CategoryReplacement.tsx` | `CategorySheet.swift` 1110–1300 | `ui/CategoryReplacement.kt` | — |
| Loans (L01, L11) | `LoanPlanForm.tsx`, `LoanReshape.tsx`, `LoanPayment.tsx`, `LoanHeader.tsx`, `LoanCompare.tsx`, `loanQuote.ts`, `EditReview.tsx` | `LoanPayoffViews.swift`, `LoanPlannerView.swift`, `CategorySheet.swift` 189–235 | `ui/LoanPayoff.kt`, `ui/LoanPlanner.kt`, `ui/LoanHeader.kt`, `ui/BudgetSheets.kt` 1262–1278 | `loan_reads.rs`, `loan_timeline.rs` |
| Strings (L11 plurals, RTL) | `i18n/index.ts` (`tn`) | `Localizable.xcstrings`, `Core/AppLanguage.swift` | `values/strings.xml`, `values-ar/strings.xml` | — |

Two read-only Explore agents swept the loan screens and the subcategory, replacement, review and
reimbursement screens for differences between the clients. Every finding below was checked again
in the source by the reviewer; the Explore leads that couldn't be confirmed were dropped.

## Findings

| ID | Severity | Area | File:line | Scenario | Rule | Evidence | Suggested owner |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A5-01 | major | F16 / X07, divergence | `ios/UrBudget/Screens/Reports/ReportsView.swift:2321-2333`; `android/app/src/main/java/app/urbudget/nativeapp/ui/ReportsScreen.kt:1251-1258` | Amounts hidden → Reports → a category's figure → its drill → **Export CSV**. On iPhone and Android the save dialog opens straight away; no real-values warning is shown. | 8.7: "Warn before copying or exporting real values." X07: "Exports warn and retain exact figures." | Code path below; desktop asks (`desktop/src/bridge.ts:444` goes through `asked()`); each phone's own report CSV asks (`ReportsView.swift:1377`, `ReportsScreen.kt:942`). | 08, with 10 |
| A5-02 | minor | Accessibility, divergence | `ios/UrBudget/UI/Pickers.swift:219-229`; `android/app/src/main/java/app/urbudget/nativeapp/ui/SubcategoryViews.kt:136-149` | Search a picker for "Coffee" with VoiceOver or TalkBack on. The child row reads its path but never the Available figure or whose balance it is, and the row that's chosen isn't announced as selected. | Section 10: "Announce the complete path, selected and archived state, and the owner of any balance." | Code path below; desktop announces "Available in {category}" with the amount and sets `aria-selected` (`desktop/src/ui/Combobox.tsx:339`, `ui/Pickers.tsx`). | 03a |
| A5-03 | minor | A30, divergence | `android/app/src/main/java/app/urbudget/nativeapp/ui/Reimburse.kt:341` | Money back into a deposit that already has 60 lines, for an expense split over 5 categories with subcategories: the detail is reduced to fit. Android says "This deposit can only take **65** lines…"; the limit is 100. | A30's reduced-detail notice; one answer on every client (section 9.9 "Integration across clients") | `preview.lineCount` is "Lines the deposit has after this" (`crates/urbudget-core/src/reimburse.rs:343-344`), not `MAX_LINES` (`reimburse.rs:203`). iOS (`ReimburseSheet.swift:489`) and desktop (`Reimburse.tsx:423-424`) say 100. | 03b |
| A5-04 | minor | L11 plurals | `desktop/src/LoanPlanForm.tsx:289-291`, `desktop/src/LoanReshape.tsx:163-164, 172`; `android/.../res/values/strings.xml:4045, 4109, 4112` (used at `ui/LoanPayoff.kt:480, 640, 646`); `ios/UrBudget/Screens/Planning/LoanPayoffViews.swift:494, 841, 849` | A loan with one payment left reads "Paid off January 2027: **1 payments**…". Combining a split payment with its one interest line reads "Its **1 cost lines**…". Replacing one estimate reads "**1 estimated charges are removed.**" | L11: "Check … plural forms." Section 10 localization rules. | **Failing test** `desktop/src/LoanPlurals.review.test.tsx` (3 of 3 fail, output below). Desktop uses `t()`, not `tn()`. Android uses `<string>`, not `<plurals>`. The iOS catalog has no entry for any of the three keys. The existing `LoanPlan.test.tsx:123` asserts the wrong text "1 estimated charges are removed." | 06 (Gemini for the forms) |
| A5-05 | minor | Divergence (lender's charge split) | `android/app/src/main/java/app/urbudget/nativeapp/ui/LoanPayoff.kt:577-590, 618-624` | A statement shows 60.00 interest and 5.00 fees on one planned payment. On desktop or iPhone, **Review payment lines** takes two lines. Android takes one charge type and one amount, with no **Add a line**. The person must either mislabel 65.00 as one type or leave 5.00 on principal. Once split, the payment's shape is "collapse", so a second line can't be added later. | 9.9: "Show principal reduction, interest, fees and escrow using linked charges or sibling splits." The sheet's own KDoc: "its interest and fees as their own lines, each with its charge type". | Desktop `LoanReshape.tsx:43, 136` and iOS `LoanPayoffViews.swift:760-768, 815` keep a list of lines. Android sends `costs` with exactly one element (`LoanPayoff.kt:590`); the engine accepts several. | 06 |
| A5-06 | minor | Divergence (payment preview) | `ios/UrBudget/Screens/Planning/LoanPlannerView.swift:1209-1220` | Record a payment on iPhone dated 3 days before the next due date, with no installment chosen. Desktop and Android warn under "Where this payment goes" that it needs a review (`nextInstallment`). iPhone shows nothing, so the person saves without knowing it will need a review. | Section 9.9 one answer; L01 "plan, register… agree" | The engine returns `payment.reviews` (`crates/urbudget-core/src/loan_reads.rs:453-457`). Desktop renders them (`LoanPayment.tsx:238`), as does Android (`ui/LoanHeader.kt:360`). iOS reads only `installments`, `principal` and `owed`. | 06 |
| A5-07 | minor | Navigation, divergence | `ios/UrBudget/Screens/Budget/CategorySheet.swift:209-214` | A plan saved with **Fund from this category** off leaves the category's goal unlinked. On the iPhone category sheet, the loan card offers neither **Edit plan** (only shown for a `LOAN` goal) nor **Set up payoff plan** (only shown when there's no plan). Desktop and Android show **Edit plan**. | 9.9 "Budget screens": edit the plan from the category; same route on every client | Desktop `LoanHeader.tsx:327` (`linkedGoal \|\| plan`); Android `ui/LoanHeader.kt:197` (`goal_type == "LOAN" \|\| plan != null`). On iOS the plan is only reachable through **Loan details & payoff**. | 06 |
| A5-08 | minor | Day boundary (X09), divergence | `android/app/src/main/java/app/urbudget/nativeapp/ui/LoanPayoff.kt:192` (`rememberLoanQuote`), also `LoanPayoff.kt:268, 348, 506, 572`, `ui/LoanPlanner.kt:113`, `ui/LoanHeader.kt:83` | Open a loan's register on Android on the 19th, leave the app in the background overnight and come back on the 20th, the due date. The header, payment preview and **Confirm paid off** still use the 19th. The installment isn't shown as due today, and `loanConfirmPayoff` sends `asOfDate` 19th. | 9.5 calendar contract: "Include the day in cache and consent keys. Require a refresh across local midnight." | `remember { LocalDate.now() }` is fixed for the composable's life. `MainActivity` handles rotation, folding and locale itself, so that life spans days. iOS re-keys on the day (`DayVersion`, `LoanPlannerView.swift:98, 390, 1229`). Desktop reads `today()` on each render and keys on it (`loanQuote.ts:151-171`). Android's own register already follows the day (`SavedViews.days()`, `TransactionsScreen.kt:391`). | 06 |
| A5-09 | minor | RTL, divergence | `android/app/src/main/java/app/urbudget/nativeapp/ui/CategoryReplacement.kt:192` | In Arabic, delete a category with a replacement and look at the before-and-after rows. Android writes `"${money(before)} → ${money(after)}"` in code. Each amount is an LRI…PDI isolate (`Money.ltr`, `Money.kt:59, 121`), which counts as neutral, so the row runs right to left. The old figure shows on the right, the new one on the left, and the literal → points back at the old figure. Translators can't fix it because the arrow isn't in the catalog. | Section 10: "no literal right arrow in Arabic copy"; "In Arabic mirror navigation, isolate each path component, and retain the established number … direction." | The established pattern is the catalog string `change_from_to` (`values/strings.xml:805`), translated as `\u2068%1$s\u2069 ← \u2068%2$s\u2069` in `values-ar/strings.xml:828`. iOS draws `arrow.forward`, which mirrors right to left and is hidden from VoiceOver (`CategorySheet.swift:1292-1301`). Desktop uses a Before/After table (`CategoryReplacement.tsx:212-227`). New in `f2d22ef5`. | 03a |

No critical findings.

### A5-01 · Drill export skips the warning (code paths)

iOS, `ReportDrillView`:

```swift
Button { export(chosen) } label: { Label("Export CSV", systemImage: "square.and.arrow.up") }   // 2279
...
let json = try await store.query("subcategoryCsv", ...)
exportFile = TextFile(data: Data(json.string.utf8))
exporting = true                                                                                // 2329, no RealValuesRequest
```

Android, `DrillSheet`:

```kotlin
{ json -> csv = json.text("items"); exporter.launch("urbudget-subcategories-${key.from}-${key.to}.csv") }   // 1255, no realValues.ask
```

The button is shown whenever the breakdown has rows (`ReportsScreen.kt:1311`, `ReportsView.swift:2278`),
whether or not amounts are hidden. The report CSV beside it does it right:
`RealValuesRequest.ask(.export, into: $realValues) { exporting = true }` (`ReportsView.swift:1377`) and
`realValues.ask(RealValues.Export) { exporter.launch(...) }` (`ReportsScreen.kt:942`). Introduced in `7ff4096c` (iPhone)
and `d1c70191` (Android). The file's contents are correct (exact figures); only the warning is missing.

### A5-02 · Searched child rows (code paths)

iOS: the pill's `.accessibilityLabel(Text("Available in \(entry.name)"))` (222) sits inside a `Button` whose own
`.accessibilityLabel(Text(child.path))` (228) replaces the label of everything in it. VoiceOver says "Food & Drinks ›
Coffee, Button": no amount, no owner. The checkmark (219) adds no `.isSelected` trait.

Android: the row merges its children and sets `contentDescription` to the path (`spoken`, 137). The pill's own
description is `subcategory_available_in` = "Available in %1$s" (strings.xml:3904), which has no amount and stands in
for the pill's text. The check icon's description is `null` (145), and no `selected` semantics are set, so TalkBack says
the path and "Available in Food & Drinks" but no figure and no selection. Introduced in `c64c0b6e` (iOS) and `d839f181` (Android).

Showing the pill only while searching is by design; only what's announced is in question. Device runs with a screen reader are still pending (L11, F16 in the tracker). This finding comes from the code, not from a run.

### A5-04 · Demonstrating test output

`desktop/src/LoanPlurals.review.test.tsx`, run with `npx vitest run src/LoanPlurals.review.test.tsx`:

```
× a plan with one payment left says '1 payment', not '1 payments'
  Received: "Paid off January 2027: 1 payments, the last 301.50 SAR, with 1.50 SAR of interest."
× combining a payment with one cost line says 'Its 1 cost line', not 'Its 1 cost lines'
  Received: "...Its 1 cost lines (1.50 SAR) become one charge on the loan..."
× replacing one estimate says '1 estimated charge is removed.'
  Received: "...1 estimated charges are removed."
Tests  3 failed (3)
```

The test fails by design until the three sentences use `tn()`. When fixing, also change
`LoanPlan.test.tsx:123`, which asserts the wrong text. On iOS the fix is a plural variation for each key in the
catalog. `LoanPayoffViews.swift:494` should also pass `locale: .app`, as the app's other count sentences do
(`Core/AppLanguage.swift:68-71`, Western digits for counts), or an Arabic device shows the count in different digits from the money beside it.
Android needs `<plurals>` and `Words.count(...)`.

## Checked and found correct

- **F07 saved views.** Desktop `rangeFor`, iOS `SavedViews.range` and Android `SavedViews.range` compute identical ranges for every preset: rolling months include the current month, and year to date runs to month end. A preset is kept as its rule, never guessed from dates. All three roll a relative preset on resume and at the day change (iOS `scenePhase` plus `NSCalendarDayChanged`; Android `SavedViews.days()` under `repeatOnLifecycle(RESUMED)`; desktop `useToday`). Views are device-local and per budget key.
- **F18 weekly check-in.** iOS converts ISO weekdays to Apple weekdays both ways (`(iso % 7) + 1`, `((apple + 5) % 7) + 1`), keeps one `UNCalendarNotificationTrigger` under `guide.weeklyCheckin`, and `ensure()` re-registers it. Android keeps one unique `weekly-checkin` work with KEEP/REPLACE. Its `WeeklyReminder.Clock` receiver handles TIME_SET, TIMEZONE_CHANGED and BOOT_COMPLETED, is not exported, and the app declares RECEIVE_BOOT_COMPLETED. Day pickers start on the locale's first weekday.
- **Widgets.** Overdue and due-date logic agrees between `WidgetModel.swift` and `WidgetData.kt`. Bill links carry no budget id, as in the baseline. A scheduled bill opens Scheduled; the occurrence-level link is X06's known open item.
- **Desktop Back (X11, A21).** The `planningEditor` guard disables header Back, keeps consuming the shortcuts while an editor is open (`App.tsx:340, 589, 998`), and restores normal Back after Save or Cancel.
- **Android rotation and folding.** `MainActivity` declares `configChanges` for orientation, screen size, smallest width, layout, uiMode, locale and layout direction, so the plain `remember` state in `ui/App.kt` (open editor, `selected`, `planSeed`, `reshaping`) survives rotation and folding. Process death is the lead's accepted limit. The report drill state uses `rememberSaveable` (`DrillSaver`).
- **RTL paths and arrows.** `subcategoryPath` isolates both names on all three clients (`categories.ts:211`, `SubcategoryPath.swift`, `Subcategories.kt:68-71`), and desktop browsing mirrors ←/→ under `dir=rtl` (`Combobox.tsx`). The new before-and-after lines on iOS (`arrow.forward`, which mirrors) and desktop (a table) are correct in Arabic. Android's isn't (A5-09). The hard-coded arrows in Android's `AssistantScreen.kt` and `CloudScreen.kt` were already there at baseline, and the release only switched them to `Money.exact`, so they aren't reported here.
- **F16 elsewhere.**
  - The iOS conflict values are masked by their caller (`masked ? mask : describe(...)`).
  - The desktop review sections hold no amounts in their loan section.
  - `budgetEdits.ts` stores exact figures in the history descriptions on purpose, and the display masks them.
  - The report CSV on both phones and every desktop export asks first.
- **Desktop accessibility.**
  - Picker child options carry `aria-selected`, an sr-only full path, the owner and the amount, and a subcategory count.
  - The new loan dialogs (`LoanReshape`, `LoanPayment`, `LoanPlanForm`) label every control.
  - The status lines use `role="status"`, and the errors use `role="alert"`.
- **Tap targets.**
  - The iOS show-children toggle is 44 × 44 pt (`Pickers.swift:199`).
  - The Android one is 48 dp (`SubcategoryViews.kt:154`).
  - Android child rows are at least 54 dp tall.
- **Large text.** In the new iOS screens, the only `lineLimit(1)` lines are titles and amounts in Forecast and drill rows. The due-date lines next to them are `lineLimit(1)` too, matching Android's `maxLines = 1`, but the rows combine their children for VoiceOver, so the full text is still announced. A long translated due date being cut off on screen at the largest text size couldn't be ruled out without a device (see below).

## Could not check

- **Screen readers, large text, RTL and tablets on devices.** The rules forbid driving simulators, emulators, the browser pane and the desktop app, so VoiceOver, TalkBack, Dynamic Type, Arabic layout, iPad split and Android multi-window were reviewed from code only. A5-02 and the due-date truncation above need a device run.
- **Phone tests.** No iOS or Android build or test was run (cost and the agent rules); A5-01, A5-02, A5-03 and A5-05–A5-08 are shown by code path, not by a failing phone test. Nothing here claims a phone test passed.
- **A15, A19, A33, A34, A35, X10, X15, X19.** These are engine, sync, assistant and mixed-version checks with no client divergence to compare. They need the harness and mixed builds that storage integration owns. Only their client-side wording and routes were read.
- **Android device Back and state restoration for X11, the X06 occurrence link, and screen-reader runs for F16 and L11.** These are known open items in the tracker; they weren't re-checked or re-reported.
