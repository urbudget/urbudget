# Report · Target changes from a later month, iPhone and iPad (Request 59)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-implementation/captures/target-changes-ios/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

[Contract](../../../plans/2026-12-17-implementation/target-changes.md) · [Inventory](../inventory/target-changes-ios.md)

The "Apps" section of the contract, on iPhone and iPad (SwiftUI, `ios/`), against the engine
merged from `lead/merge` at `684b3c3a`. All data is synthetic. Simulators were my own, an iPhone 17
and an iPad Pro 11-inch (M5), deleted afterwards.

## Branch and commits

**Branch:** `worktree-agent-a28cc4758ba3da6d0`, based on `ad247dbb` (the design). The branch held
only main's `2ea04aad`, which is already on `origin/main`, so `git merge --ff-only lead/merge`
couldn't fast-forward; it was reset to `lead/merge` instead (no work of mine was on it).

| Commit | What |
| --- | --- |
| `c8deed1b` | The target editor, the month's target everywhere, Remove target, strings, tests |
| `99932f73` | The engine's reading rules; the desktop's words; engine-backed tests |
| `2e1cbe16` | Merge of `lead/merge` (`684b3c3a`, the engine) |
| `a3042952` | The engine's tour stop and refusal words; tests against the engine |
| (the commit that adds this file) | This report |

## What changed

- **`ios/UrBudget/Core/TargetChanges.swift`** (new). Reads a category's `targetChanges` as the
  engine does (`target_changes.rs`): ignored whole without an ordinary target (no goal and no
  amount, a `LOAN` goal, a card payment category's); malformed entries (a bad month, an amount
  out of range, a goal of an unknown kind or `LOAN`) dropped one by one, then the first valid
  entry for a month wins; a goal with no kind reads as a monthly savings builder; a change with
  no goal is a plain amount each month. The month's version comes from the month row's
  `targetChange` only (`inEffect`, `forMonth`); the list is read for the editor (Changes ahead,
  a change's page, where a new one can start). `setBase` writes the category's own target: removing
  it deletes `targetChanges`, and a target saved where none was (an older app removed it) drops the
  leftovers (the fixture's `removedBase`). `BudgetStore.saveTargetChange`/`removeTargetChange`
  send `setTargetChange`/`removeTargetChange` as one change each (one Undo).
- **`ios/UrBudget/Core/CategoryStatus.swift`.** `CategoryStatus`, its target words and
  `EffectiveTarget` (has, amount, snoozed, overfunded) read the category through
  `TargetChanges.forMonth`. Every place iPhone and iPad show or work out a month's target goes
  through these: the budget rows, the iPad inspector and the category sheet (the same view), the
  sheet's Target row, Reduce Overfunding and snooze.
- **`ios/UrBudget/Core/BudgetStore.swift`.** `saveTarget` writes through `TargetChanges.setBase`.
- **`ios/UrBudget/Screens/Budget/CategorySheet.swift`.**
  - The Target row opens the version in effect in the month shown. On a change, "From January
    2027" is above the fields, "Starts" and the Forecast's treatment aren't offered (they are the
    category's own), and the red button is "Remove this change" (only that change goes).
  - **Changes ahead**, under the fields: one row per change after the month shown ("From July
    2027", its amount, the target's usual summary), opening its own page; Remove by a swipe or a
    long press. Then **Change from a later month…** (an ordinary target only, so never on a loan's
    payoff plan or a card payment's target): the same fields prefilled with the month's version,
    and a **From** month row (the app's `MonthRow`, the month grid of Request 58's Starts and the
    loan planner's rate changes). The default is the month after the later of the month shown and
    this month (and the target's start), skipping months that have a change. A month that can't
    be used is said in warning colour under the row and refused on Save.
  - **Remove target** asks first when there are changes ahead: "Remove the target for Rent?" /
    "Its 2 changes ahead are removed too. You can undo this." With none, it goes at once with Undo,
    as before.
  - The tour (the "?" button) has the engine's new last stop, `changes`, at Change from a later
    month… (`Guide.targetStops(…, changes:)`). The app has no help line of its own.
  - On iPad, where the sheet is docked beside the budget, the target page opens again when the
    month changes, so it always edits the month shown.
- **`ios/UrBudget/Screens/Budget/Guide.swift`**: `targetStops` takes `changes`.
- **Strings:** 14 new English-only keys in `ios/UrBudget/Localizable.xcstrings`, listed in the
  inventory, edited through the Python JSON round trip.
- **Tests:** `ios/UrBudgetTests/TargetChangesTests.swift` (new, three classes) and
  `ios/UrBudgetTests/GuideTests.swift` (the tour's new stop). Both new files are in
  `project.pbxproj`.

## Tests

On my iPhone 17 simulator (iOS 27.0), `xcodebuild test` with the brief's flags.

Final run, after the merge (54 tests, all passed):

| Class | Tests | Result |
| --- | --- | --- |
| `TargetChangesTests` | 7: the list's order and malformed entries (dropped first, then the month's first valid one; an untyped goal; a plain amount); left out whole without an ordinary target (none, `LOAN`, card payment); the version in each month and the changes ahead; a month row's change through `CategoryStatus` and `EffectiveTarget`; a snoozed change and a balance change; where a new change can start and the From refusals; the two actions | Pass |
| `TargetChangesStoreTests` | 3: editing the target itself keeps its changes; Remove target removes them, and Undo brings them back; a target made again after an older app removed one starts without the leftovers | Pass |
| `TargetChangesEngineTests` | 3, against the engine: `shared/fixtures/target-changes.json` (all 9 cases, every month) through the app's model, comparing the month row's target and `from`, `CategoryStatus.needed` and `.indicator`, the funded amount, and the app's own reading of the list; adding a change, the engine refusing one this month, Undo and Redo, removing the last one; a change whose month has come, edited and snoozed in that month, the month before keeping its target, then removed | Pass |
| `GuideTests` | 32, with the target tour's new `changes` stop matching the engine's | Pass |
| `FundingTests`, `FundingFixtureTests` | 5 and 4: the month's target through the funding reads | Pass |

An earlier run before the merge (`TargetChangesTests`, `TargetChangesStoreTests`, `FundingTests`,
`FundingFixtureTests`: 19 tests) also passed. No warnings in the files I changed.

## Captures

In `../captures/target-changes-ios/` (kept out of Git: `reports/plans-evidence/2026-12-17-implementation/captures/target-changes-ios/`), taken 18 December 2026
on branch `worktree-agent-a882aaf6a1900839a` (after `lead/merge` at `91b9a35b`). The simulators
were my own iPhone 17 and iPad Pro 11-inch (M5) on iOS 27.0. An XCUITest runner drove the app
and the host took each shot with `xcrun simctl io <udid> screenshot`, with no simulator panel.
The files are PNGs at half size (iPhone 603 × 1311, iPad 834 × 1210), 4.3 MB in all.

**Data.** The release seed (`release-seed.mjs json --variant release`, English and Arabic), with
Rent (`cat-rent`, $1,650.00 / 6,187.50 SAR each month) given two changes: from January 2027 at
$1,750.00 / 6,562.50 SAR, and from July 2027 at $1,800.00 / 6,750.00 SAR (`175000`/`180000`,
`656250`/`675000`). The launch was as `visual-ios.mjs` does it (light, `-guide.tips off`), with
`-AppleLanguages (ar) -AppleLocale ar_SA` for Arabic, and
`-UIPreferredContentSizeCategoryName UICTContentSizeCategoryAccessibilityXXXL` for the largest
text.

| File | What it shows |
| --- | --- |
| `iphone-{en,ar}-1-december-changes-ahead` | December's editor: Changes ahead (January, July), Change from a later month…, Remove target |
| `iphone-{en,ar}-2-january-top` | January's editor: "From January 2027" over the amount |
| `iphone-{en,ar}-3-january-remove` | January's editor further down: only July ahead, Remove this change |
| `iphone-{en,ar}-4-new-change` | The Change from a later month… form: From February 2027, the month's amount prefilled |
| `ipad-{en,ar}-1-december-changes-ahead` | The same as iPhone's 1, docked beside the budget |
| `ipad-{en,ar}-2-january` | January's editor; all of it fits, so this covers iPhone's 2 and 3 |
| `ipad-{en,ar}-4-new-change` | The new change's form, with its title on two lines |
| `iphone-en-large-1a-…`, `-1-…`, `-2-…`, `-3-…`, `-4-…` | iPhone English at the largest accessibility size, the same pages |
| `iphone-en-large-1-december-changes-ahead-before-fix` | The change rows before the fix below |

**Looked at, and fixed:**

- **iPad, the new change's title.** "Change from a later month" was cut to "Change from a later
  m…" in the iPad's narrow column, in English and Arabic. It is now a two-line title, as Edit
  Review's is (`f74ac2ac`); the inventory's title row says so.
- **Largest text, the rows under Changes ahead.** The figure kept its full width and the title
  was squeezed to a column broken mid-word ("Fr / o / m / Ju / ly / 20 / 27", "Set / asi / de"):
  see the `before-fix` capture. `ValueRow` (`ios/UrBudget/UI/Components.swift`) now puts the
  figure under the title at accessibility sizes, as the category picker's rows already stack, so
  the title wraps by word. That row is shared: the category sheet's Target, Activity and Upcoming
  rows, the loan payoff and the YNAB import's summaries stack the same way at those sizes, and
  are unchanged below them.

**Looked at, nothing to fix:** Arabic reads right to left throughout: the rows' titles on the
right, amounts and chevrons on the left, and the From row mirrored. Changes ahead, Change from a
later month…, Remove this change and the new change's title are in English on the Arabic screens,
as expected (new keys are English only). "From January 2027" and the month names are Arabic
because they're built from the existing "From %@" key and the system's month names.

**Left as it is:** at the largest size the Due day picker shows "Last d…month". That's the
system's menu picker cutting its value, on a row from an earlier request (Request 3's due day),
and not part of this change.

## What I interpreted

- **From.** A new change must start after the later of the month shown, this month and the
  month the target starts. The engine refuses the last two itself; the app says those in the
  engine's words ("A change can only start after this month.", "A change can only start after the
  month its target starts.") under the From row and on Save, and adds "Choose a month after March
  2027." when the page was opened on a later month. A month that already has a change is refused
  ("The target already changes from July 2027. Open that change under Changes ahead to edit it.")
  rather than replaced, since `setTargetChange` would replace it without a word. Any other refusal
  from the engine (a stale screen) shows the engine's message.
- **A change's page.** Opened from Changes ahead, or when a change is in effect in the month shown.
  The snooze toggle is offered only on the page for the month shown, and only in the current month,
  as before; a snooze on a change is saved on the change's goal. Saving or removing on a change's
  page opened from Changes ahead goes back to the target's page; on the page for the month shown it
  closes the target, as before.
- **The tour.** The engine's tour words are the help; it is shown on the target's own page, where
  the control is. A change's page and the new change's page have the same fields but no "?".
- **Rows under Changes ahead** use the iPhone's Target row layout (title, amount, summary) rather
  than one "From February 2027: $1,650.00 each month" line; the words are the same.
- **What the month shows** is the engine's (`targetChange` on the row); the app never works out a
  month's version from the list for display.
