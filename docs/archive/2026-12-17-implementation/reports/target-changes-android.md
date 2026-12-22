# Report · Target changes from a later month, Android (Request 59)

The Android column of [target-changes.md](../../../plans/2026-12-17-implementation/target-changes.md) ("Apps"): the target editor on phones, tablets and folds, and every place the app shows a category's target for a month. Built on the engine's `targetChanges`, `CategorySummary.targetChange` and the `setTargetChange` / `removeTargetChange` actions from `lead/merge` at `684b3c3a`, and checked against `shared/fixtures/target-changes.json`.

## 1. Branch and commits

`worktree-agent-ae31e7bc15a330713`. The worktree started on `origin/main` at `2ea04aad`, which `lead/merge` doesn't contain, so `git merge --ff-only lead/merge` refused; the branch had no work of its own and was reset to `lead/merge` at `ad247dbb`. `lead/merge` at `684b3c3a` (the engine) was merged in later.

- `b1453501` Android: target changes from a later month in the target editor (Request 59)
- `b09bdb3d` Android target changes: a fresh target drops an old one's leftovers; the form tour stops at the changes (Request 59)
- `ea14a7e4` Android target changes: the engine test, and the base's snooze written as before (Request 59)
- `970ec1e3` Merge branch 'lead/merge' (the engine, `684b3c3a`)
- `028354bb` Android target changes on the engine: its reading rules, its tour stop and its refusals; the shared fixture (Request 59)
- `c1b0182e` Android target changes: the engine test's budget has its lists (Request 59)
- this report's commit, with `ui/TargetChangesAppUiTest.kt` (the real app, English and Arabic)

## 2. Delivered (Android)

- **The editor edits the version in effect in the month shown.** The category sheet's target page (`TargetEditor` in `ui/BudgetSheets.kt`) reads the month row's `targetChange`; when the month's target is a change, a "From January 2027" line with a calendar icon sits over the fields, the fields are the change's (no Starts month: a change starts in its month), and the red action is **Remove this change** (the base and the other changes stay; Undo). On a month with the base it edits the category's own target as before, with Starts, the Forecast treatment (F11) and snooze. Opened beside the budget on a tablet or unfolded fold, switching the month fills it again with that month's version.
- **Changes ahead.** Under the fields of the month's own version, a card lists each change after the month shown: "From February 2027", the target's usual summary under it ("Set aside each month", "Refill up to every 2 weeks"), the amount at the end, and a bin button (TalkBack: "Remove the change from February 2027"). A line opens that change's form (Back returns to the month's version). The bin removes it at once with an Undo toast, and the editor stays open on the new budget.
- **Change from a later month…** is the card's last row (accent colour, calendar icon), only for an ordinary target the category has: not a linked loan goal, not a card payment category's target, not before a target is saved. It opens the same fields, prefilled with the month's version (less that month's snooze), titled "Change from a later month", with a **From** month on the app's month field (`MonthField` and its month sheet, Request 58). From defaults to the month after the latest of the month shown, this month and the target's start, skipping months that already have a change. A month not after the one shown says "Choose a month after December 2026." under the field; a month that has a change says "There's already a change from January 2027."; a month the engine refuses (this month or earlier, the target's start or earlier) is sent and refused in the engine's words ("A change can only start after this month."). Saving sends `setTargetChange` through `vm.runCommand("workflow", …)` (the `setForecastTreatment` path), one step and one Undo, with a toast: "The Rent target changes to $1,650.00 from January 2027."
- **Remove target** (the whole target) sets `target` 0, removes `goal` and deletes `targetChanges` (`TargetChanges.withoutTarget`). With changes ahead it first asks: "Remove the target for Rent?" / "Its 2 changes ahead are removed too.", Cancel or Remove target. With none it removes at once, as before.
- **A fresh target on a removed one** (an older app removed it and left the list behind, so it was ignored) replaces the record whole without `targetChanges` (`vm.replaceCategory`), as the fixture's `removedBase` case says, so the leftovers don't come back with it.
- **The month's target everywhere Android shows one.** `TargetChanges.inMonth(category, row)` is the category with the row's `targetChange` target and goal. `CategoryStatuses.of` (budget rows' words, progress, Snoozed and views), `EffectiveTargets.has/amount/snoozed/overfunded` (Reduce Overfunding, the Overfunded view), the category sheet's Target row and its Edit/Create target button, and the tablet's docked category sheet all read it.
- **Help.** The engine's target-form tour has a `changes` stop; the Changes ahead card and a new change's From field carry its anchor (`target:changes`), so the ? tour ends there in the app's language. The same words are the muted help line on a new change's form (read from the engine's tour, no Android string).

## 3. Contracts published

- `TargetChanges.kt`: `TargetChange(from, target, goal)`, and `TargetChanges.ordinary`, `of` (the engine's reading: malformed entries dropped one by one, the first valid entry of a month kept, no goal a plain amount, no `goal_type` read as MF, `LOAN` dropped, none at all without an ordinary target), `inRow`, `inEffect`, `after`, `applied`, `inMonth`, `baseStart`, `floor`, `firstFree`, `refusal`, `setAction`, `removeAction`, `withoutTarget`.
- `BudgetViewModel`: `saveTargetChange(category, from, target, goal)`, `removeTargetChange(category, from)`, `replaceCategory(record)`; `saveTargetWithTreatment(…, whole)`; `saveTarget(category, null)` deletes `targetChanges`.
- `BudgetEditGuard`: `setTargetChange` and `removeTargetChange` are guarded by their category alone.
- `ui/TargetChangeViews.kt`: `TARGET_CHANGES_STOP`, `rememberTargetChangesHelp`, `targetChangeSummary`, `TargetChangeFrom`, `TargetChangeMonth`, `TargetChangesAhead`, `TargetChangesHelp`, `RemoveTargetDialog`.

## 4. Shared-file edits

`BudgetEditGuard.kt` (one case), `BudgetViewModel.kt` (the target section), `CategoryStatus.kt` (`CategoryStatuses.of` and `EffectiveTargets` read the month's version), `ui/BudgetSheets.kt` (the category sheet's Target row, `TargetEditor`/`TargetForm`; `targetLabel` and `cadenceLabel` made `internal`). `ui/GuideViews.kt` was edited for a local tour stop and put back once the engine's arrived. No Search, saved-view or `RegisterIndex.kt` file was touched.

## 5. Checks

| Check | State | Evidence |
| --- | --- | --- |
| The fixture on Android (9 cases, month by month) | passed | JVM `TargetChangesTest.theSharedFixtureReadsMonthByMonthAsTheEngineHasIt`: the stored list read by the app names the engine's change for every month (malformed, untyped, loan and removed-base cases included), and a row as the engine sends it gives the expected target, amount, needed and snooze. Instrumented `TargetChangesEngineTest.theSharedFixturesRowsAreTheEnginesAndTheAppReadsThem`: each case calculated on the engine through JNI as of 18 December 2026, its row's `targetChange`, `needed`, `targetFundingFunded` and `availableIndicator` as expected, and the app's status from that row. |
| Add a change; this month unchanged, its month changed | passed (engine) | `aChangeIsAddedReadOnItsMonthsRowEditedRemovedAndUndone`: `setTargetChange` from next month; this month's row has no change and $1,500.00; next month's row names it, and the app's amount and needed read $1,650.00; the engine set `goal_creation_month`. |
| Edit a change (replace at its month) | passed (engine) | Same test: a second change, then the first set again at its month: replaced, the other kept, rows follow. |
| Remove a change; Undo | passed (engine) | Same test: `removeTargetChange` takes one, Undo brings it back; removing the last deletes the key. |
| Remove the whole target with its changes; Undo | passed (engine) | `removingTheWholeTargetRemovesItsChangesAndUndoBringsThemBack`. Dialog wording: `TargetChangesUiTest.removingTheWholeTargetSaysHowManyChangesGoWithIt`. |
| A new change from this month refused by the engine | passed (engine) | `aNewChangeFromThisMonthIsRefusedAndNothingChanges`: the engine's error, nothing saved. |
| From validation in the editor | passed | `TargetChangesTest.aNewChangesMonthIsAfterTheMonthShownThisMonthAndTheBasesStart` (default month, refusal text), `TargetChangesUiTest.anEarlyFromMonthSaysWhyUnderTheField`. |
| An older app's round trip | passed (engine) | `anOlderAppsRoundTripKeepsTheChanges`: the base edited as a record keeps the changes; the target removed as a record leaves them ignored (no row names them). |
| A fresh target on a removed one drops the leftovers; Undo | passed (engine) | `aFreshTargetOnARemovedOneDropsItsLeftoverChanges` (the fixture's `removedBase` budget). |
| The guard covers the category alone | passed | `TargetChangesTest.aTargetChangeIsGuardedByItsCategoryAlone`. |
| The engine's tour stop at the changes | passed | `TargetChangesTest.theTargetFormsTourStopsAtItsChangesWhenTheyreOnTheForm` (stop order, left out when not drawn). |
| The real app: editor on this month lists its changes ahead, a change opens with From and Remove this change, a new change's form | passed | `ui/TargetChangesAppUiTest`, English. |
| The same in Arabic, right to left | passed | `ui/TargetChangesAppUiTest`, Arabic (the app's language set from the host), layout direction checked. |
| Changes ahead at font scale 2.0, right to left | passed | `TargetChangesUiTest.changesAheadWorkAtTheLargestFontRightToLeft` (open, remove and add each reachable). Not captured on the whole editor: the device's font scale is shared with other sessions. |
| Tablet or unfolded fold | not run | The emulator is a phone and its size is shared; the editor is the same composable in the docked sheet. |
| Sync of two devices | not run here | The key is a category extra; sync merges it as the others (engine). |

## 6. Tests run

From `android/`, with the cache flags in the brief:

- `:app:testDebugUnitTest --tests '*TargetChangesTest' --tests '*CategoryStatusTest' --tests '*GuideTest' --tests '*ForecastTreatmentTest'`: 14, 8, 41 and 3 passed.
- `:app:testDebugUnitTest` (the whole JVM suite): 863 tests, 861 passed, 1 skipped, 1 failed: `StringResourcesTest.everyStringIsTranslated`, which already failed on `lead/merge` for other features' keys (589 missing in `values-ar`); this branch's 14 keys are among them: `target_change_from`, `target_change_from_label`, `target_changes_ahead`, `target_change_later`, `target_change_later_title`, `target_change_remove`, `target_change_remove_named`, `target_change_set_toast`, `target_change_removed_toast`, `target_change_from_after`, `target_change_from_taken`, `target_change_amount_required`, `target_remove_title`, `target_remove_changes`.
- On `emulator-5556`, as `app.urbudget.targetchanges` (`-PdebugSuffix=.targetchanges`), with `adb shell am instrument`: `TargetChangesEngineTest` 6/6 passed; `ui.TargetChangesUiTest` 4/4 passed (a first run failed all but one with "No compose hierarchies found" while the process was still starting under load; the rerun passed); `ui.TargetChangesAppUiTest` 1/1 in English and 1/1 in Arabic (run one at a time; the Arabic one with `adb shell cmd locale set-app-locales app.urbudget.targetchanges --locales ar`, reset to `[]` after; each skips itself in the other language).
- Not this branch's: `ui.PrivacySettingsUiTest`, run once as a control while the UI tests' first failures were looked into, failed on finding two switches where it expects one.
- The emulator is shared with another session that ran its own UI tests in between, and the Mac's load average was 60–170 for much of the time: several runs of the app-level walk died with "failed to complete startup" or a background ANR; it was run when the emulator sat idle on the launcher and the load had fallen.

## 7. UI references

- The editor's parts are the category sheet's: `ListCard`/`ListRow` as its Target row (title, subtitle, value, stacking at large text), the accent add row of Arrange categories and the Budget library (`icon`, `titleColor = ur.accent`, no chevron), the red text button of Remove target, `FormError`, the muted help style of the other target lines.
- From: `MonthField` and `MonthPickerSheet` (Request 58), as the target's Starts field.
- Remove target's confirmation: Material `AlertDialog` as the Transactions page's delete confirmation (Cancel, then the action in the negative colour).

## 8. Interpretations of the contract

- "Earlier months are refused": the editor refuses a month not after the one shown, and a month that already has a change (the engine would replace it, which on the new-change form would overwrite a change silently; it's edited from its own line). This month or earlier and the target's start or earlier are left to the engine, whose words show. The default From skips months that have a change.
- The Forecast treatment is offered only on the category's own target; a change's save sends no `setForecastTreatment`.
- Snooze is for the version in effect this month: on a change in effect this month it's written on the change's goal (the engine reads it there, as the fixture's `snoozedChange`).
- In a month whose target is a change, the only remove action is Remove this change; the whole target is removed from a month on the base. Remove target asks first only when there are changes ahead.
- A change removed from the Changes ahead list keeps the editor open (Undo in the toast); one removed from its own form closes it.
- A goal without `goal_type` opens as a monthly savings builder, as the engine reads it, so saving it again sends a kind the engine accepts.
- A refused action's message is the engine's, shown as the app shows any refused edit (the error banner over the sheet), not under the field.

## 9. Captures

Taken by `ui/TargetChangesAppUiTest` with `-e captures true` (the test holds each screen and logs `ready <name>` under the tag `TargetChangesCapture`; the host's `adb exec-out screencap` takes it), on `emulator-5556` (`urbudget_phone`, 1080×2424, 420 dpi, font scale 1.0, light), 18 December 2026, synthetic budget: Rent $1,500.00 a month, changes from January 2027 ($1,650.00) and June 2027 ($1,700.00), Internet and Groceries beside it. In the worktree, under the git-ignored `reports/` as `ui-references.md` keeps them, so they aren't in any commit:

`/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-ae31e7bc15a330713/reports/release-2026-12/reference/android/`

| File | What it shows |
| --- | --- |
| `target-changes-ahead.png` | Rent's editor opened on December 2026 (the base), scrolled to its end: Forecast treatment, then **Changes ahead** with "From January 2027 / Set aside each month / $1,650.00" and "From June 2027 … $1,700.00", each with its bin and chevron, and **Change from a later month…** |
| `target-changes-ahead-ar.png` | The same in Arabic, right to left: the card mirrored (amount and bin at the left, chevron pointing left), Arabic month names and summaries. |
| `target-change.png` | The January change opened from the list: "From January 2027" with its calendar icon over the fields, $1,650.00, no Starts or snooze, **Remove this change** at the end. |
| `target-change-ar.png` | The same in Arabic. |
| `target-change-new.png` | **Change from a later month**: From February 2027 (January has a change, so the first free month), the fields prefilled with December's $1,500.00, and the engine's help line under them. |
| `target-change-new-ar.png` | The same in Arabic. |

What the Arabic captures show while the strings are English only: the 14 new keys read in English; "From %1$s" with an Arabic month reads out of order ("From 2027 يناير") until the key is translated with the month inside an Arabic sentence; the engine's new help line and the Forecast treatment's words (F11, not this branch's) are English too.
