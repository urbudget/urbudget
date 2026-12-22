# Review 5 fixes: privacy, accessibility, RTL and declined-change messages

Requests 35 and 51. Fixes for findings A5-01, A5-02, A5-03 and A5-09 of
[reviews/area5-cross-platform-a11y.md](../../../plans/2026-12-17-implementation/reviews/area5-cross-platform-a11y.md), and the declined-edit message gap that
brief 01's storage pass left on the desktop and the iPhone ([01-wave3.md](01-wave3.md), section 5).

## Branch and commits

- Branch `worktree-agent-a06004dec55bcc6d6`, worktree `.claude/worktrees/agent-a06004dec55bcc6d6`.
- Base: `1253d9bc`, then the reviewer's `4eba61a7`, then brief 01 wave 3's tip `3df0533c` (it carries Android's
  `9061601c`). That merge had one conflict, a doc comment in `ios/UrBudget/Core/BudgetStore.swift` (`Held`); both
  sides' sentences were kept.
- Commits, in order:
  - `9e29c537` A5-01: drill CSV asks first while amounts are hidden (iPhone, Android).
  - `81ed6991` A5-02: searched subcategory row's spoken text and selection (iPhone, Android).
  - `1922658f` A5-03, A5-09: Android's money-back limit and delete figures.
  - `61b51890` Brief 01: declined change message with Try again (desktop, iPhone).
  - This report, in the commit after them.

Nothing was pushed or merged elsewhere. No Rust was touched. No Swift file was added, so `xcodegen` wasn't needed.

## A5-01 · Drill CSV export skipped the real-values warning (major; plan 8.7, X07)

Platforms: iPhone and Android.

**Cause.** With amounts hidden, the report's own CSV asks first ("Export real amounts?"). The subcategory CSV
inside a category's drill didn't ask:
- iPhone: `ReportDrillView.export` set `exporting = true` straight after the engine's `subcategoryCsv`.
- Android: `DrillSheet.exportRows` called `exporter.launch(...)` the same way.

Both came in with brief 08 wave 2 (`7ff4096c`, `d1c70191`).

**Fix.** Each drill now uses the confirmation its phone already uses for exports:
- iPhone (`Screens/Reports/ReportsView.swift`): `RealValuesRequest.ask(.export, into: $realValues) { exporting = true }`, with
  `.realValuesConfirmation($realValues)` hosted on the drill.
- Android (`ui/ReportsScreen.kt`): `rememberRealValues()` and `Host()` in `DrillSheet`, then
  `realValues.ask(RealValues.Export) { exporter.launch(...) }`.

The file's contents are unchanged: exact figures.

**Tests.**
- iPhone, `AmountPrivacyTests`:
  - `testEveryFileExportAsksFirstWhileAmountsAreHidden` scans the app's sources. Every `.fileExporter` binding may be
    set to `true` only inside `RealValuesRequest.ask(.export…)`, and each file hosts as many `.realValuesConfirmation`
    as it has file exporters. There are 6 exporters. Replayed by script against the pre-fix `ReportsView.swift`, it
    fails on both checks: one confirmation for two exporters, and an unasked `exporting = true`.
  - `testAnExportWaitsForItsQuestionWhileAmountsAreHidden` checks the behaviour: with amounts hidden, the export waits
    for the answer; with them shown, it runs at once.
- Android, `AmountPrivacyTest.everyFileSavedFromTheAppAsksFirstWhileAmountsAreHidden` scans the app's sources. Every
  `CreateDocument` launcher may be launched only after `realValues.ask(RealValues.Export)` on the same line. There
  are 6 launches. Replayed by script against the pre-fix `ReportsScreen.kt`, it names the drill's launch.

## A5-02 · A searched subcategory row was read without its figure, owner or selection (section 10)

Platforms: iPhone and Android.

**Cause.** Searching a picker lists a child with its category's Available pill. Each phone lost part of what
the row should say:
- iPhone (`UI/Pickers.swift`):
  - The `Button`'s `.accessibilityLabel(child.path)` replaced everything inside it, so VoiceOver heard the path alone.
  - The checkmark gave no `.isSelected` trait.
- Android (`ui/SubcategoryViews.kt`):
  - The pill's description "Available in {category}" stood in for its figure.
  - The check icon had no description, and the row set no `selected` semantics.

The desktop option reads "{path} [Archived] Available in {category} {amount}" with `aria-selected`.

**Fix.** Each phone builds the row's whole spoken text in one helper:
- path;
- Archived, if it is;
- while a search shows the figure: "Available in {category}", then the amount, or "Amount hidden" while amounts are hidden.

The chosen row is selected:
- iPhone: `CategoryPicker.childSpeech` gives label, value and selection. The row sets `.accessibilityLabel` /
  `.accessibilityValue` from it, plus `.accessibilityAddTraits(.isSelected)` when chosen. The chosen category row
  gets the same trait, and its checkmark is hidden from VoiceOver.
- Android: `childSpoken` gives the row's `contentDescription`. The row sets `selected = true` when chosen. On a
  subcategory row the pill's own semantics are cleared, so nothing is said twice. Category rows also say
  "selected" when chosen.

No new text: the helpers reuse "Available in %@" / `subcategory_available_in`, "Archived" / `subcategory_archived`
and "Amount hidden" / `privacy_amount_hidden`.

**Tests.**
- iPhone: `SubcategoryEditingTests.testASearchedChildIsReadWithItsCategorysAvailableAndWhetherItsChosen`.
- Android: `SubcategoryEditingTest.aSearchedChildIsReadWithItsCategorysAvailable`.

Both check the full spoken text with the figure, the archived row under its category (no figure), and the masked
form with no digits. The iPhone test also checks the selected flag. On Android, `selected` is set in the row's
semantics, which a JVM test can't read; that part is checked in code only.

## A5-03 · Android's reduced-detail notice gave the deposit's line count (A30)

Platform: Android.

**Cause.** `ui/Reimburse.kt` filled `reimburse_reduced_detail` ("This deposit can only take %1$s lines…") with the
preview's `lineCount`, which is the lines the deposit has after this (`reimburse.rs:343`). iPhone and the desktop say
100 (`reimburse::MAX_LINES`).

**Fix.**
- `Reimbursements.MAX_LINES = 100` mirrors the engine's constant.
- `reducedDetailNotice()` fills the string with it, grouped as before.
- The engine's preview doesn't carry the limit. iPhone and the desktop write 100 too. If the limit should come from
  the engine, `reimbursementPreview` would need a field (`reimburse.rs`), not done here.

**Test.** Android, `ReimbursementsTest.theReducedDetailNoticeNamesTheLineLimit`.

## A5-09 · Android's before-and-after figures wrote → in code (RTL)

Platform: Android.

**Cause.** `ui/CategoryReplacement.kt` `Figures` built `"${money(before)} → ${money(after)}"`. In Arabic the
isolated amounts run right to left, so the old figure sits on the right and the literal → points back at it.
Translators couldn't change it.

**Fix.** The rows go through the catalog's existing `change_from_to` (`beforeAndAfter`), as the other
before-and-after lines on Android do (reports, the budget sheet, assistant cards). Arabic's translation
`⁨%1$s⁩ ← ⁨%2$s⁩` now applies. The rows need no new string.

**Test.** Android, `CategoryReplacementTest.beforeAndAfterAreTheLanguagesOwnSoArabicPointsFromTheOldFigure`:
- English reads "{before} → {after}";
- with `values-ar` loaded, it reads `⁨{before}⁩ ← ⁨{after}⁩`;
- no line of code in `CategoryReplacement.kt` holds a →.

## Declined edit message on the desktop and the iPhone (brief 01, storage pass)

Platforms: desktop and iPhone. Android is unchanged (`9061601c`).

**Cause.** Android, since `9061601c`, shows "Not saved. Your change is still here to try again." with **Try again**
when a change is declined at its review: Later, Cancel or the move to the new sync. That covers an edit, an Undo
and a Redo. The other clients stayed silent:
- the desktop kept a declined edit in Redo, and left a declined Undo or Redo where it was;
- iPhone's `BudgetStore.enqueue` dropped a declined Undo, Redo or other queued change.

**Fix, desktop.**
- `useBudget.ts` keeps the declined change, the same way for an edit and for an Undo or Redo:
  - which step makes it again (Redo for an edit, else the Undo or Redo itself);
  - the budget it was declined on;
  - a new number, exposed as `notSaved`.
- `tryAgain(number)` makes the newest one again, once. It runs the existing Redo/Undo path, so the change is reviewed
  again. It does nothing for an older message, or once the history has moved since: a new edit, another step or
  another budget. A plain Undo made later would take back the wrong change.
- `EditReview.tsx` `useNotSavedMessage` shows the toast with **Try again**. `App.tsx` calls it with one line.
- A step started through `travelNow` gets no message. Its caller, the assistant card's Undo, already keeps the
  card as it was, with its own Undo. Its Try again wouldn't mark the card undone.

**Fix, iPhone.**
- `EditReview.swift` adds `DeclinedChanges<Change>`, the counterpart of Android's `DeclinedChanges`.
- `BudgetStore.enqueue` used to drop a declined Undo, Redo or other queued change silently. It now keeps it
  (operation and `then`) and shows the toast with **Try again**.
- `tryAgain(number)` sends it again once, to be reviewed again. Nothing happens if a change has been saved since
  (the store's `edits` count), or on another budget or a replaced one.
- A sheet that saves through `perform` still says the sentence itself, as before. Both strings were already in the
  app.

**Tests.**
- Desktop, `useBudget.test.tsx`:
  - "Later's message offers Try again, which reviews the kept edit again and saves it once approved". Try again is
    reviewed again, saves with the key, and works once.
  - "Try again does nothing once the history has moved since the change was declined".
  - "a declined protected Undo offers Try again, which asks again and moves once approved". It also checks that a
    `travelNow` decline gives no message.
- Desktop, `EditReview.test.tsx`: "says a declined change wasn't saved and offers Try again for that change". It
  renders the toast and clicks Try again with the right number.
- iPhone, `EditReviewStoreTests.testProtectedChangesAreReviewedFirstAndDeclinedOnesSaveNothing`, updated:
  - a declined Undo, and a declined Redo, each show the message with Try again;
  - the Undo's Try again is reviewed again and moves once approved, and a second tap does nothing;
  - a Try again left over from before an ordinary change does nothing.

## Text

- New English: one desktop key, "Not saved. Your change is still here to try again." Its English was already on iOS
  and Android. The row is in [inventory/01.md](../inventory/01.md) (Review 5 fixes).
- Re-used keys with a new or corrected use are in [inventory/03b.md](../inventory/03b.md) (Review 5 fixes):
  `change_from_to` and `reimburse_reduced_detail`.
- A5-02 adds no text.

## Shared-file edits

All are small. Owners, by the board:
- **01:** `desktop/src/useBudget.ts`, `desktop/src/EditReview.tsx`, `ios/UrBudget/Core/BudgetStore.swift`,
  `ios/UrBudget/Core/EditReview.swift`, plus the review tests in `useBudget.test.tsx`, `EditReview.test.tsx` and
  `EngineEditTests.swift` (`EditReviewStoreTests`).
- **Lead (shell):** `desktop/src/App.tsx`, one call.
- **08:** `ReportsView.swift` and `ReportsScreen.kt`, the drill export only.
- **03a:** `UI/Pickers.swift` and `ui/SubcategoryViews.kt`.
- **03b:** `ui/Reimburse.kt`, `Reimbursements.kt` and `ui/CategoryReplacement.kt`.
- **10:** `AmountPrivacyTest.kt` and `AmountPrivacyTests.swift`, new tests only.

None of the files that 06 wave 2, the funding, loan write-boundary, help or capture agents are editing was touched.

## Tests run

| Suite | Command | Result |
| --- | --- | --- |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | Clean. |
| Desktop | `npx vitest run --testTimeout=60000` | 1393 tests: 1377 passed, 16 failed, all expected: `i18n/catalog.test.ts` × 13 (they now also list the one new key) and `LoanPlurals.review.test.tsx` × 3. |
| Android | `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (JDK 21) | 718 tests: 717 passed, 1 failed, expected: `StringResourcesTest.everyStringIsTranslated` (no new Android string from this work). The four new tests passed. |
| iOS | `xcodebuild … test` on my own simulator `UrBudget-review5` (iPhone 17, iOS 27.0; deleted afterwards) | 522 tests, 0 failures. Includes the three new tests and the updated `EditReviewStoreTests`. |
| Rust | Not run: no Rust change. | — |

The machine's load average was about 500 (other sessions' builds). With vitest's default 5 s timeout, four or more
`App.test.tsx` and `BudgetPage.test.tsx` tests timed out, a different set on each run. Run alone with a 60 s
timeout, those two files pass 47 of 47; the full run above used the same timeout.

## Not done, and for others

- **Device and screen-reader runs.** VoiceOver and TalkBack on a real picker search, the Arabic delete sheet, and the
  drill's question with amounts hidden weren't run. Driving devices wasn't part of this task. The checks are unit
  tests and source scans.
- **Android `selected` semantics** (A5-02) is code-level only; there's no Compose UI test harness in the JVM tests.
- **Android's Try again after another change** (not changed here; brief 01's code). Android's `DeclinedChanges` sends
  the declined operation again even when other changes were saved since. After a declined Undo, a later edit, then
  Try again, the Undo would take back the later edit. The desktop and iPhone refuse that case. Android could hold to
  the same mark (`BudgetViewModel.tryAgain`, a revision or change count), for brief 01.
- **The engine's line limit** (A5-03) is mirrored as a constant on Android, as on iPhone and the desktop.
  `reimbursementPreview` could carry it (`reimburse.rs`) if the limit should ever change in one place.
- **Expected failures that aren't mine:** `desktop/src/LoanPlurals.review.test.tsx` (3 tests) fails by design until
  06 fixes A5-04.
