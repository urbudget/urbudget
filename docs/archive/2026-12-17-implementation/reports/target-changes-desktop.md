# Report · Target changes from a later month, desktop (Request 59)

The desktop column of [target-changes.md](../../../plans/2026-12-17-implementation/target-changes.md) ("Apps"): the target editor, the rows and the inspector. Built first against the contract's shapes with the engine mocked, then aligned with the engine as it landed in `lead/merge` at `684b3c3a` (`crates/urbudget-core/src/target_changes.rs`) and checked against `shared/fixtures/target-changes.json`.

## 1. Branch and commits

`worktree-agent-a89999a11b2573cb3`, from `lead/merge` at `ad247dbb` (the worktree started on `origin/main` at `2ea04aad`, which `lead/merge` doesn't contain, so `--ff-only` refused; the branch had no work of its own and was reset to `ad247dbb`).

- `02c90928` Desktop: target changes from a later month in the target editor (Request 59)
- `ce07fe38` Report: target changes from a later month on the desktop (Request 59)
- `46af377d` Merge of `lead/merge` at `684b3c3a` (the engine's target changes, milestone 1)
- the alignment commit with this report's update: the engine's reading, its refusals, its tour stop, and the fixture tests

## 2. Delivered (desktop)

- **The editor edits the version in effect in the month shown.** Opened on January 2027 with a change from January, the inspector's editor shows "From January 2027" above the amount, its fields are the change's (no Start month: a change starts in its month), and its red action is **Remove this change** (the base and other changes stay). Opened on December, it edits the category's own target as before (Forecast treatment included). Switching the budget's month while it's open fills it again with that month's version.
- **Changes ahead.** Under the fields, each change after the month shown is one line, "From February 2027: 1,650.00 SAR each month" (amount and how often, see `targetSummary`). The line opens that change in the editor (Cancel goes back to the month's target); its × removes it, with Undo, and the editor stays open.
- **Change from a later month…** under the fields of an ordinary target the category has (not a linked loan goal, not a card payment category's target, not before there's a target). It opens the same fields prefilled with the month's version (without that month's snooze) and a **From** month (`MonthInput`, Request 58). The default is the month after the later of the month shown, the current month and the target's start, skipping months that already have a change. A month the engine refuses (not after the current month, or not after the target's start) is refused by the engine as the change is saved, and the editor shows its words: "A change can only start after this month.", "A change can only start after the month its target starts." The editor refuses only what the engine doesn't: a month not after the month shown when that's later than the current month ("Choose a month after March 2027.", as soon as it's typed or picked, and again on Save), and a month that already has a change, which `setTargetChange` would silently replace ("There's already a change from February 2027."). Without an engine round trip (`transform`), the editor refuses the engine's months too, with its own message.
- **Saving** a change calls `api.action(budget, { type: "setTargetChange", categoryId, from, target, goal })` inside `transform` (the `setForecastTreatment` path), so one step and one Undo; removing calls `{ type: "removeTargetChange", categoryId, from }`. The goal sent has `goal_creation_month: "{from}-01"` and `goal_target` as the base's saves do. The toasts are the inspector's `undoToast`, with Undo. Without `transform` (no caller does this today) the same changes are made in the budget directly (`putChange`, `dropChange`).
- **Remove target** (the whole target) sets `target` 0, `goal` null and deletes `targetChanges`. With changes ahead it first asks, in a dialog: "Remove the target for Rent?" / "Its 2 changes ahead are removed too." With none it removes at once, as before.
- **The month's target everywhere the desktop shows one.** `effectiveTarget.ts` has `forMonth(category, row)`: the category with `target` and `goal` from the row's `targetChange` when present. `hasTarget`, `targetAmount`, `snoozedIn` and `overfunded` use it, and so do `categoryState` and `progressLabel` (budget rows, the Underfunded/Overfunded/Snoozed views' counts, the inspector's status sentence) and the inspector's target figure ("Set aside 1,650.00"). Reduce Overfunding's and Quick Assign's amounts already come from the engine.
- **The category dialog** ("Name, group and visibility…") also edits the month's version: with a change in effect it shows "From January 2027", saves the name, group, notes and visibility with the change's new amount through `setTargetChange` in one `transform`, and leaves the base alone; an unchanged amount sends no action. A target set to 0 there deletes `targetChanges` too.
- **Help.** The target form's ? tour shows the engine's "changes" stop (its text, translated by the engine) over the Changes ahead section and its button, or over a new change's From month: `FORM_FIELDS.target` gains "changes", and those two places carry `data-form-stop="changes"`. Desktop has no text of its own for it (the earlier fallback and the help line under the From field are gone).
- **The reading agrees with the engine's** (`target_changes::changes`, `parse`, `checked_goal`, `ordinary`): malformed entries are dropped one by one first (a bad month, an amount that isn't a whole number from 0 to the engine's maximum, a goal that isn't an object or null, a kind other than NEED/MF/TB/TBD/DEBT, so LOAN too, or a goal `targets::validate_goal` refuses: bad dates, cadence over 14, frequency over 100, day over 31, a non-boolean whole-amount flag, a bad snooze), then the first valid entry for a month wins; no `goal_type` reads as MF; a missing or null `goal` is a plain amount; each change's goal counts from `{from}-01`; and the whole list is ignored without an ordinary target (no amount and no goal, a LOAN goal, or any card payment category).

## 3. Contracts published

- `desktop/src/types.ts`: `TargetChange = { from: string; target: number; goal?: Record<string, unknown> | null }` (no goal: a plain amount, as the engine's row omits it); `Category.targetChanges?: TargetChange[]`; `Summary.categories[].targetChange?: TargetChange` (present only when a change is in effect).
- `desktop/src/targetChanges.ts`: `ordinaryTarget`, `targetChanges` (as the engine reads them, sorted), `versionIn(c, month)`, `changesAfter`, `changeFloor`, `firstFreeMonth`, `fromProblem(c, from, after?)`, `targetSummary(target, goal?)`, the action builders `setTargetChange(categoryId, change)` and `removeTargetChange(categoryId, from)` (the engine's names and fields), and `withChange`/`putChange`/`dropChange` (what the actions do, for the no-engine path; replacing keeps fields this version doesn't know, as `set` does).
- `desktop/src/effectiveTarget.ts`: `forMonth(category, row)`.
- `TargetFields` takes `startMonth={false}` to leave out its Start month.

## 4. Shared-file edits

`desktop/src/types.ts` (two optional fields), `desktop/src/forms.tsx` (CategoryForm only), `desktop/src/guideState.ts` (`FORM_FIELDS.target` gains "changes"; `formStops` is unchanged), `desktop/src/budget.css` (the editor's new rules, after `.target-actions`), `desktop/src/CategoryRow.tsx` and `desktop/src/BudgetInspector.tsx` (`forMonth` at the top of `categoryState`/`progressLabel`, and the inspector's figure). No Search file was touched.

## 5. Checks

| Check | State | Evidence |
| --- | --- | --- |
| The fixture on the desktop (9 cases, 47 case-months) | passed | `targetChanges.test.tsx` "the shared fixture…": per case and month, `versionIn` gives the fixture's `target` and `from`, a row built as the engine's (with `targetChange` only when `from` is set) reads the same through `forMonth`; every case with a January change keeps December's base (7 cases); `malformed` (January 320.00, February 340.00 after the negative entry), `untypedGoal` (MF, "250.00 each month"), `loanGoalChange` (January keeps the base, February applies) and `removedBase` (nothing applies) checked by name; and the inspector's figure, the editor's amount and its "From …" line for December and January of every case. |
| Add a change from January: December unchanged, January changed | passed (mocked engine) | `targetChanges.test.tsx` "adds a change from January…": the inspector's figure and amount in December stay 1,500.00 with the change listed ahead; January's are 1,650.00 with "From January 2027" and Remove this change. "shows the month's target on its budget row": December's row "Funded", January's "150.00 SAR more needed this month". |
| Edit the change in January | passed (mocked engine) | "edits the change in effect in January…" (`setTargetChange` from 2027-01, base and July kept); "opens a change ahead from the list…". |
| Remove a change | passed (mocked engine) | "removes a change ahead from the list, and the change in effect with Remove this change" (the last one deletes the key). |
| Remove the whole target with changes ahead | passed | "removes the whole target and its changes, saying first how many go with it" (2, then 1 with Cancel, then none: no dialog). |
| A linked loan has no button | passed | "offers no change from a later month on a linked loan goal or a card's debt target, nor before there's a target". |
| From validation | passed (mocked engine with `target_changes::set`'s refusals and words) | "refuses a From month that isn't later, in the engine's words…" (November: the engine's "A change can only start after this month."; February, which has a change: the editor's message and no action), "says the engine's refusal of a month before the target starts", "from a later month shown, counts from that month" (the editor's own "Choose a month after March 2027."), "works without an engine round trip too, refusing an earlier month itself", and the `fromProblem`/`firstFreeMonth` unit tests. |
| Arabic right-to-left rendering of the list | passed (jsdom) | "lists the changes right to left in Arabic…": `dir=rtl`, Arabic month names isolated, amounts isolated left to right, the × after the line (its inline end, the left in Arabic). Layout uses logical properties (`text-align: start`, `padding-block`); not seen on screen (no GUI per the rules). |
| Undo | passed (mocked engine) | "on the budget page … adds a change with an Undo": one `transform`, the toast's Undo restores the budget without `targetChanges`. |
| An older app's round trip (base edited, changes kept; a gone target's changes not revived) | passed | "keeps the changes when the base is edited, and drops those of a target removed on an older app when a new one is set". |
| The target tour's "changes" stop | passed | "points the target tour's changes stop, the engine's, at the changes ahead and at a new change's From month". |
| The real engine's actions and rows through the Tauri bridge | unexecuted | The desktop's tests mock the bridge as the other desktop tests do; the engine's own tests replay the fixture through `setTargetChange`/`removeTargetChange` and the rows. No GUI run in this brief. |
| Captures of the editor with changes ahead; large text | unexecuted | No GUI driving in this brief. |

## 6. Tests run

After the alignment (merged `lead/merge` at `684b3c3a`), from `desktop/`, with `--testTimeout=60000`, under a load average of 100–240:

- `npx tsc --noEmit -p tsconfig.json`: clean.
- `npx vitest run src/targetChanges.test.tsx`: 31 passed.
- Targeted set (`src/BudgetFutureFunding src/BudgetPage src/CurrencyDisplay src/Guide src/HumanAmounts src/QuickAssign src/TargetDeadlines src/TargetStatus src/effectiveTarget src/forecastTreatment src/i18n/language src/privacySweep.budget src/review_area7 src/subcategoryEditors src/targetChanges src/targets src/ui/MonthInput`, plus `src/TargetEditor src/forms`, which match no other file): 19 files, 274 passed, 4 failed: three `GuideTour` transaction-form tours (the tour's dialog not found within `findBy`'s second) and `forecastTreatment` "offers the choice…", the load-related failures seen before. Run alone right after, at a load of 238, `src/GuideTour src/forecastTreatment`: 21 of 21 passed.
- `npx vitest run src/i18n/catalog`: 26 failed, as on the base (13 languages × "translates every string" and "has plural forms"); all 26 of this branch's keys are among the missing ones, and the dropped help text no longer is.

Before the alignment (on `ad247dbb`), under a load average of 250–400:

- `npx tsc --noEmit -p tsconfig.json`: clean.
- `npx vitest run src/targetChanges.test.tsx`: 23 passed.
- Targeted set (`src/BudgetFutureFunding src/BudgetPage src/CurrencyDisplay src/Guide src/HumanAmounts src/QuickAssign src/TargetDeadlines src/TargetStatus src/effectiveTarget src/forecastTreatment src/i18n/language src/privacySweep.budget src/review_area7 src/subcategoryEditors src/targetChanges src/targets src/ui/MonthInput`): 19 files, 262 passed, 8 failed. All eight are a first render missing `findBy`'s one second under load, and change from run to run: `review_area7` A7-F2 (Record payment, Compare debts, payoff plan, target editor), `GuideTour` (two form tours), `BudgetPage` (guide card), `forecastTreatment` "offers the choice…". Run again as the load fell, `review_area7` 4/4 and `GuideTour` all passed. `forecastTreatment` "offers the choice…" alone passed 2 of 3 runs here and 1 of 2 on `ad247dbb`'s code; `review_area7` "the target editor…" alone failed the same way on `ad247dbb`'s code.
- `npx vitest run src/i18n/catalog`: 26 failed, as on `ad247dbb`; the branch then added 27 keys to the missing ones.

## 7. UI references

- Target editor: `TargetEditor.tsx` itself (form, `target-editor-head`, `target-actions`, link-style danger action), `TargetFields.tsx`, `ui/MonthInput.tsx` (Request 58).
- Changes ahead list: the inspector's Subcategories section (`SubcategoryManager.tsx`, `subcategories.css`): one line per item with a bottom border, 12.5px text, an `icon-button` at its end with the item named in its accessible name and "Remove" as its tooltip; the heading is the inspector's small uppercase heading.
- Remove target's confirmation: `Modal` from `forms.tsx` as `BudgetPage`'s Delete group (Cancel, then the danger action), portalled to the body so it isn't inside the inspector's form.
- No new component styles beyond `.target-from` and `.target-changes`; colours are the theme's variables (light and dark), the line wraps in a narrow inspector.

## 8. Outstanding work and dependencies

- **Localization:** the 26 keys in `inventory/target-changes-desktop.md`. The engine's refusals and its tour stop are the engine's inventory.
- **On screen:** captures of the editor with changes ahead, Arabic and large text, on the real app (not run: no GUI in this brief).

### Interpretations of the contract

- "Earlier months are refused": a new change must start after the month shown, the current month and the target's start month. The engine refuses the last two in its own words, shown as they come; the editor refuses only the month shown (when it's after the current month) and a month that already has a change (the engine would replace it without a word). The default From also skips months that already have a change, and is after the target's start (the contract's default could otherwise be refused at once). A malformed entry at a month doesn't count as a change there: the engine's `set` treats it as the entry to replace.
- The Forecast treatment (F11) is offered only while the category's own target is edited; a change's save sends no `setForecastTreatment`.
- Remove target with changes ahead asks first; without, it stays the immediate removal with Undo it was. In a month whose target is a change, the only remove action is Remove this change, as the contract says; the whole target is removed from a month on the base.
- Saving a new target on a category whose old target was removed elsewhere (no ordinary target, so its leftover `targetChanges` were ignored) deletes those leftovers, so they don't come back with it.
- The category dialog edits the month's version too; a change's amount can't be emptied there ("Enter a target amount, or remove this change."), removal is the editor's.
- The changes ahead line's "usual summary" is new on desktop (it had none): amount and how often, with "Refill up to …" for a refill and "A balance of …" for balance targets.

## 9. Defects found elsewhere

None.
