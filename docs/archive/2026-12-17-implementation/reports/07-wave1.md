# 07 · Funding, Quick assign and Forecast: wave 1

Scope: F11 with B06 (how the Forecast counts a target) and F08 (Only use available money for
selected Underfunded), on Rust, desktop, iOS and Android. Requests: F08 = 52, F11 = 53, B06 = 47.

## 1. Branch and commits

- Branch `worktree-agent-a656ad5cc3d474c48`, worktree
  `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a656ad5cc3d474c48`,
  based on `claude/release-2026-12-integration` at `c133b5f9`.
- `8af36324` Let a target choose how the Forecast counts it, and limit selected Underfunded in Rust (Requests 47, 52, 53)
- `0eb92b08` Desktop: Forecast treatment in the target editor, and Only use available money for selected Underfunded (Requests 47, 52, 53)
- `9cb2209d` iOS: Forecast treatment in the target editor, Only use available money for a group's Underfunded (Requests 47, 52, 53)
- `41fd1e4f` Android: Forecast treatment in the target editor, and an Only available money chip (Requests 47, 52, 53)
- The commit adding this report and `inventory/07.md` (the branch tip).

## 2. Delivered by platform

### Rust (`crates/urbudget-core`)

- **`forecast_treatment.rs` (new).** Eligibility exactly as plan 8.6: positive, non-payment
  targets that are plain (no goal), monthly NEED (cadence 1, frequency 1, no `goal_day`) or
  weekly NEED (`target × 52 / 12 / frequency`, checked arithmetic, error "Forecast totals exceed
  the safe numeric range."). Dated, balance (TB/TBD), savings-builder (MF), DEBT, LOAN, yearly,
  every-few-months, day-of-month and unsupported kinds are ineligible. Automatic keeps the
  savings-group heuristic for plain targets and counts NEED as spending. Hidden categories and
  categories with a repeating active schedule are suppressed (the choice is kept, dormant, and
  can only be reset). A one-off schedule's spending in the range is reconciled once: its monthly
  share is subtracted from the target's contribution. Three months of history, or a typed
  `forecastEveryday`, supersede targets without erasing the saved choice.
- **Storage:** optional `Category.extra.forecastTreatment` (`everyday` | `setAside`; absent is
  Automatic) through the workflow action `setForecastTreatment {categoryId, treatment}`.
  Values are validated; `automatic`/null removes the key; other extras are kept; the schema
  version is never raised. A new choice is refused for an ineligible target and for a dormant
  one; re-saving the same value and resetting are always allowed.
- **Read `forecastTreatment {categoryId, today, draft?}`:** eligibility, shape, monthly amount,
  automatic result and reason code (`savingsGroup` | `spendingGroup` | `need`), saved and
  effective treatment, contribution, one-off share, suppression reason (`schedule` | `hidden`),
  `supersededBy` (`typed` | `history`), `stale` (a saved choice the target as drafted can't
  keep), `offer`, and per option the contribution, the suggested everyday amount and its delta,
  for the saved target or a draft (`{target, goal}`) on a scratch copy. All three editors use it.
- **`ahead.rs`:** eligible targets go through `forecast_treatment::contribution`; the bill path
  for everything else is unchanged. New `suggestion()` shares the 0–3 month blend with the read.
- **Merge (`sync_merge.rs` hook into `forecast_treatment::after_merge`):** the field merges on
  its own (independent of name and group), conflicts show Off/Automatic/Everyday spending/Money
  set aside, fingerprints see its presence, and a merged category whose winning target can't
  have the choice loses it with one note. A dormant choice under a new schedule is kept.
- **`quick_assign.rs` (new):** `underfundedPreview {month, categories, limitToAvailable, asOfMonth?}`
  gives month, as-of month, limit, the changes, assigned, need before, remaining need, Unassigned
  before and after, capacity and the protected amount, reusing `workflows::apply` (so
  `underfunded_plan`) and `engine::assignment_capacity`. `check_commit` makes `autoAssign` refuse
  when a selected category is gone (with `expectedAsOfMonth`) or when `expectedChanges` no longer
  matches the plan.

### Desktop

- Target editor (`TargetEditor.tsx`): **Forecast treatment** select (Automatic: …, Everyday
  spending, Money set aside) only when the engine offers it, with Automatic's reason and the
  chosen option's effect; dormant choice shown with **Reset to Automatic**; a choice the new
  target can't keep is said and removed on Save. Target and treatment are saved through
  `transform` as one change (one Undo); without a saved or chosen treatment the save is the old
  plain edit. The read follows the amount and kind being typed; the last read stays on screen
  while the next loads.
- Quick assign (`QuickAssign.tsx`, `quickAssignLimit.ts`): a selection's Underfunded has **Only
  use available money** (default off), **Remember for this budget** (saved on Apply only, per
  budget in this computer's storage) and **Reset**. The option total, preview, result, figures and
  final action all use the one effective limit; the preview and result keys include it. The
  dialog shows **Still needed** (with the need before), Unassigned after with the existing
  negative warning, and a note when later months hold money back. The final action carries
  `limitToAvailable` and the shown `expectedChanges`; whole-budget Quick assign and setup stay
  limited and send no selection choice.
- Sync conflicts label the field; `bridge.ts` gains `underfundedPreview` and
  `forecastTreatment`; Tauri registers `underfunded_preview` and `forecast_treatment`.

### iOS

- Target editor (`CategorySheet.swift`): Forecast section with a Picker, footer reason/effect,
  dormant row with Reset, stale note; save asks the engine about the target as saved and stores
  target and treatment in one change (`BudgetStore.saveTarget(category:goal:amount:treatment:)`,
  built on the existing edit-then-commands path). The read follows the form and the amount once
  the keypad closes (no per-key work).
- Group Quick assign (`UnassignedSheet.swift`): Underfunded preview gets **Only use available
  money** (default on, the capped default iOS groups always had), **Remember for this budget**,
  **Reset**, a Still needed row and the protected note; the group's outcomes, preview scope and
  apply carry the limit, and apply sends `expectedChanges`. Remembered per budget key in this
  device's defaults. The explanation for an unlimited Underfunded no longer says it never assigns
  more than Unassigned. Whole-budget Quick assign is unchanged.
- Category keypad: **Only available money +X** chip beside **Needed** when Unassigned can cover
  only part of the need (the uncapped Needed chip stays the default).
- Sync conflicts label the field.

### Android

- Target editor (`BudgetSheets.kt`, `ForecastTreatment.kt`): Forecast treatment Choice with help
  text, dormant row with Reset, stale note; read through `rememberPage`; save checks the target
  as saved and stores both in one change (`BudgetViewModel.saveTargetWithTreatment`, on
  `editThenCommands`).
- Category keypad: **Only available money** chip beside **Needed**, as iOS. No new group
  workflow (Android has none). Sync conflicts label the field.

## 3. Contracts published

- Workflow action `setForecastTreatment {categoryId, treatment: "automatic"|"everyday"|"setAside"|null}`.
- Read `forecastTreatment {categoryId, today, draft?: {target, goal}}` → `forecast_treatment::Read`
  (camelCase; optional fields omitted when absent): `categoryId, eligible, shape?, monthly,
  automatic?, automaticReason?, saved?, effective?, contribution, oneOff, suppressed?,
  supersededBy?, stale, offer, options[{treatment, contribution, suggested, delta}], suggested,
  everyday, everydayTyped, historyMonths`.
- Read `underfundedPreview {month, categories, limitToAvailable, asOfMonth?}` →
  `quick_assign::UnderfundedPreview {month, asOfMonth, limitToAvailable, changes[{id, before,
  after}], assigned, neededBefore, remainingNeed, unassignedBefore, unassignedAfter, capacity,
  protected}`.
- `autoAssign` accepts optional `expectedChanges [{id, after}]`; with `expectedAsOfMonth` it also
  refuses missing selected categories. Callers without these behave as before.
- Tauri: `underfunded_preview(patch, month, categories, limitToAvailable, asOfMonth?)`,
  `forecast_treatment(patch, categoryId, today, draft?)`.
- Category field `forecastTreatment` (desktop `types.ts`).

## 4. Shared-file edits

| File (owner) | Hunk |
| --- | --- |
| `crates/urbudget-core/src/lib.rs` (lead/01) | `pub mod forecast_treatment;` after `flex`; `pub mod quick_assign;` after `positions_file` |
| `crates/urbudget-core/src/workflows.rs` (03a) | New arm `"setForecastTreatment" => crate::forecast_treatment::set(&mut b, action)?,` before `organizeCategory`; in `autoAssign`, the plan is bound and `crate::quick_assign::check_commit(&b, month, action, &selected, &plan)?` runs before the assign loop |
| `crates/urbudget-core/src/commands.rs` (01) | Read arms `underfundedPreview` and `forecastTreatment` before `schedules` |
| `crates/urbudget-core/src/sync_merge.rs` (01) | `Cx::shown`: category `forecastTreatment` values shown through `forecast_treatment::label`; after `restore(...)` in `merge_inner`: `forecast_treatment::after_merge(...)` |
| `crates/urbudget-core/src/ahead.rs` (07) | Target loop routed through `forecast_treatment`; `suggestion()`; two `#[serde(skip)]` fields |
| `desktop/src-tauri/src/lib.rs` (01) | Two commands before `auto_assign_result`, registered after `preview_auto_assign_result` |
| `desktop/src/bridge.ts` | Two type imports; `underfundedPreview`, `forecastTreatment` reads |
| `desktop/src/types.ts` | `Category.forecastTreatment?` |
| `desktop/src/SyncConflicts.tsx` (01) | FIELDS `forecastTreatment: msg("Forecast treatment")` |
| `desktop/src/BudgetPage.tsx`, `BudgetInspector.tsx` | `budgetId` and `transform` passed down; `onAutoAssign` carries the Underfunded choice; `autoAssignAction` gets an explicit limit and `expectedChanges` |
| `ios/UrBudget/Screens/Sync/AccountSyncView.swift` (01) | Conflict header names `forecastTreatment` |
| `ios/UrBudget.xcodeproj/project.pbxproj` | Four entries for `UrBudgetTests/FundingTests.swift` |
| `android/.../BudgetViewModel.kt` | `saveTargetWithTreatment` before `saveTarget` |
| `android/.../ui/CloudScreen.kt` (01) | Conflict header names `forecastTreatment` |
| `android/app/src/main/res/values/strings.xml` | `<!-- Brief 07 -->` block at the end |

## 5. Checks

| Check | Status | Evidence |
| --- | --- | --- |
| B06 | Passed (Rust); UI covered by unit tests | `forecast_treatment::tests` rename/explicit choices/deltas/reset; Automatic keeps the savings-group heuristic; desktop, iOS and Android logic tests of the reason text |
| F11 | Passed (Rust, desktop, iOS, Android unit/integration) | 11 Rust tests (history 0–3 months incl. the first-day boundary, typed total, schedules repeating/paused/one-off, weekly math, monthly NEED in Savings, ineligible kinds, hidden, drafts, merge both orders, incompatible target both orders); desktop `forecastTreatment.test.tsx` (8); iOS `FundingTests` (target + treatment one Undo through the real engine); Android `ForecastTreatmentTest` (3) |
| F08 | Passed (Rust, desktop, iOS); Android single-category chip unit-tested only | `quick_assign::tests` 300 vs 500 (limited 300 / 200 needed / 0 after; unlimited −200), 250 shown vs 100 safe with 150 protected, payment category, commit rechecks (changed budget, deleted category, legacy caller, calendar month); desktop `QuickAssign.test.tsx` (4 new: limit on/off figures and calls, Remember on/off and Reset, another budget, no choice for whole budget or other options, `expectedChanges`); iOS `FundingTests` (remember per budget, limited vs unlimited through the engine, refused apply) |
| F08 loan repeat | Unexecuted | Needs effective loan targets (wave 2) |
| B02 | Unexecuted | Wave 2: 05's `CalculationContext` and occurrence iterator, Forecast B02 timeline |
| L05, L06, L11 | Unexecuted | Wave 2: effective loan targets and reservations |
| X06, X15 | Unexecuted | Wave 2: depend on the calculation context and reservations |
| GUI on devices | Unexecuted | Not asked to drive simulators, emulator or the desktop app |

## 6. Tests run

| Area | Command | Result |
| --- | --- | --- |
| Rust | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` (from `crates/`) | 1,070 passed, 1 failed, 2 ignored across all binaries (baseline 1,055 passed; 16 tests added). The failure is the i18n completeness test, listing only this brief's nine messages |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | Passed |
| Desktop | `npx vitest run` | 1,202 passed, 13 failed of 1,215 (baseline 1,203 passed). The 13 are `src/i18n/catalog.test.ts` "translates every string the code uses" for each language, listing only this brief's new keys (inventory) |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | Passed |
| Android | `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 617 passed, 1 failed of 618 (baseline 615 passed). The failure is `StringResourcesTest.everyStringIsTranslated` listing the 17 Brief 07 keys |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<UrBudget-07>" -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test` | 420 passed, 0 failed (baseline 415; 5 added in `FundingTests`). No warnings in the changed files |

Expected missing translations, by key:

- Rust (`i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`):
  "Everyday spending", "Money set aside", "Automatic", "Choose Automatic, Everyday spending or
  Money set aside.", "This target can't change how the Forecast counts it.", "The Forecast
  doesn't count this target right now. You can still reset its treatment to Automatic.", "Reset
  how the Forecast counts “{name}” to Automatic: its target changed on another device.", "Some
  selected categories no longer exist. Refresh the Quick assign preview before applying it.",
  "The budget changed. Refresh the Quick assign preview before applying it."
- Desktop: "Only use available money", "Remember for this budget", "Reset", "{protected} of
  Unassigned is held for what later months already have assigned, so {capacity} can be assigned
  safely now.", "Forecast treatment", "Automatic: {choice}", "Everyday spending", "Money set
  aside", "Saving removes the Forecast treatment: the Forecast counts this target on its own
  dates, or not at all.", "Saving resets it to Automatic.", "Reset to Automatic", "Kept as
  {choice}, but not used now: a repeating schedule in this category already counts in the
  Forecast.", "Kept as {choice}, but not used now: the Forecast leaves out hidden categories.",
  "Automatic counts it as money set aside, because its group is named for saving.", "Automatic
  counts it as everyday spending, because its group isn't named for saving.", "Automatic counts
  it as everyday spending.", "Your last three months of spending set the Forecast now, so this
  choice doesn't change it.", "You typed everyday spending of {amount} a month on the Forecast,
  which it uses instead.", "Suggested everyday spending becomes {amount} a month."
- Android: `forecast_treatment`, `forecast_treatment_automatic`, `forecast_treatment_automatic_plain`,
  `forecast_treatment_everyday`, `forecast_treatment_set_aside`, `forecast_treatment_why_savings`,
  `forecast_treatment_why_spending`, `forecast_treatment_why_need`, `forecast_treatment_history`,
  `forecast_treatment_typed`, `forecast_treatment_suggested`, `forecast_treatment_dormant_schedule`,
  `forecast_treatment_dormant_hidden`, `forecast_treatment_reset`, `forecast_treatment_resets`,
  `forecast_treatment_removed`, `assign_only_available`.
- iOS: none reported by the suite; the new English is in Swift source only, and `Localizable.xcstrings` is untouched (inventory lists the keys).

## 7. UI references

| Surface | Reference | Reused | New, and why |
| --- | --- | --- | --- |
| Desktop target editor, Forecast treatment | `TargetFields.tsx` label + select rows ("Repeats"), `.help` lines | `<label>` + `<select>`, `.help`, `.link-button` | `.target-treatment`: a labelled group for a dormant or stale choice, which holds a button (a `<label>` can't). Column flex with theme variables (light/dark), wraps in the narrow inspector, logical properties only (RTL), inherits font size |
| Desktop Quick assign dialog | Same dialog's `.qa-stats`, `.qa-same` note, `.qa-warning`; `checkbox-label` (BudgetDialogs.tsx) | Stat tile for Still needed in the Categories tile's place; `.qa-same` for the protected note; existing negative warning | `.qa-limit`: one wrapping row for the two checkboxes and Reset under the scope line |
| Desktop sync conflicts | FIELDS map | Field label | None |
| iOS target editor | Same editor's "Repeats"/"Due day" Pickers, section footers; `LabeledContent` (AccountSyncView) | Picker, footer text, `LabeledContent`, plain Button | None |
| iOS group Quick assign preview | Target editor's "Snooze this month" Toggle; `ValueRow`; `figuresSection` footer | Toggle rows, ValueRow, footers | None |
| iOS category keypad | Existing `chip(...)` row | Chip | None |
| Android target editor | Same editor's "Repeats" `Choice`, muted `bodySmall` notes, `ListCard`/`ListRow`, "Remove target" `TextButton` | All of these | None |
| Android category keypad | `FilterPill` row | FilterPill | None |
| Android/iOS sync conflicts | Existing header line | Field name | None |

## 8. Outstanding work and dependencies

- Wave 2 (not started, as instructed): 05's `CalculationContext` through `calculate_at`, Quick
  assign and Forecast; one effective target (loans) and its consumers; reservations for 06/09;
  B02 timeline. F08's loan repeat and L05/L06/L11/X06/X15 wait for these.
- `reports.rs` was not touched; the Forecast change is in `ahead.rs` (07). 08 may want to know
  that targets with one-off schedules now subtract the schedule's monthly share (decision below).
- The desktop category dialog (`forms.tsx`) doesn't show the treatment; a choice left stale by
  editing a target there has no effect (the engine ignores it) and the target editor removes it
  on its next save.
- Integration: 01 owns `sync_merge.rs`, `commands.rs`, Tauri `lib.rs`, the conflict views; 03a
  owns `workflows.rs`. Hunks are listed above.
- Localization pass for every key listed in section 6 and the inventory.

Decisions:

- The read uses the Forecast's default three-month range from `today`; drafts run on a scratch
  copy, so the editors can preview without saving.
- One-off schedule reconciliation: the category's one-off scheduled spending in the range, spread
  over its months, is subtracted from the target's contribution (never below zero), so a bill
  entered as a one-off schedule and a target aren't counted twice. No existing test changed.
- Rust returns reason codes; each client writes the sentence.
- Suppression (repeating schedule, hidden) keeps the choice dormant; a structural change of
  target kind makes it stale, and saving removes it. Sync only removes it when the merged target
  is a new, ineligible combination.
- F08 uses a new read instead of changing `autoAssignPreview`'s shape, and the commit check is
  opt-in (`expectedChanges`, and membership only with `expectedAsOfMonth`), so other callers are
  unchanged.
- iOS groups keep their capped default; desktop selections default to uncapped; phones keep the
  uncapped Needed chip and add the capped one beside it rather than a remembered setting
  (Remember applies where a selection path exists: desktop selections and iOS groups).

## 9. Defects found elsewhere

- `SetupWalkthrough.test.tsx` "How will you keep it up to date?" focus assertion failed once when
  run beside other files and passed alone and in the full run; timing-sensitive, unrelated to
  this brief.
