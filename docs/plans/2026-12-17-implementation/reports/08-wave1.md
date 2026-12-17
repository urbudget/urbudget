# Brief 08, wave 1: the spending visitor and saved transaction views

## 1. Branch and commits

Branch `worktree-agent-aa7ae33e1ceae5fef`, worktree `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-aa7ae33e1ceae5fef`, based on `claude/release-2026-12-integration` at `c133b5f9`.

| Commit | What |
| --- | --- |
| `14f8fd8b` | Share one spending visitor between the report and its details (Request 35) |
| `ea3fb4d9` | Save transaction views on the desktop register (Request 51) |
| `98371278` | Save transaction views on Android (Request 51) |
| `eb554c8c` | Save transaction views on iPhone and iPad (Request 51) |
| last commit on the branch | Brief 08 wave 1 report and string inventory (docs only) |

## 2. Delivered

### Rust: one spending visitor (Request 35 groundwork)

- `crates/urbudget-core/src/spending.rs` holds the only implementation of what counts as budget spending: ledger expansion, budget-side direction, the filter's range, account and category inclusion, investment and card-payment exclusions, refund signs, starting balances and Uncategorized. `reports::calculate` uses it in its single ledger pass (balances, margin, cash age and Forecast untouched); `reports::details` uses `spending::visit`, which walks only the filter's months. The old `calculate_with` and `counts_under` are gone from `reports.rs`.
- `ledger::entries` carries each split's position in the saved record beside the expanded transaction (`Entry::ordinal`), without writing anything into the records, so the `ledger` command's output is unchanged.
- `reports::Contribution` (the rows of `reportDetails` for category, payee and day) now carries `lineKey` (`"<saved transaction id>:<split ordinal>"`, the ordinal of the split in the saved record, scoped to that revision) and `subcategoryId` (read raw from the split's `extra`, omitted when absent). `reports::Report` is unchanged.
- Equality: a frozen copy of the pre-visitor code (`reports/visitor_oracle.rs`, test-only) is compared with the new code on every shared report fixture, the sample budget and ten seeded generated budgets (300 transactions each: splits with transfer legs, subcategories, zero lines, refunds, income, Uncategorized, unassigned, card payments, off-budget and internal transfers, starting balances, closed, hidden, investment, property and tracking accounts) under 13 filters, including invalid ones. Whole report JSON, every visited line and every details list (sampled keys per dimension) match. The Tauri performance hashes for `reports` and `filtered-reports` are unchanged.

### F07 saved transaction views (Request 51), all three clients

Common behavior, the same on every platform:

- **Where**: each client's own device preferences (desktop `localStorage`, Android `SharedPreferences` file `saved-views`, iOS `UserDefaults.standard`), one list per budget per profile. The budget is the stable local budget ID (desktop save token's budget part; phones the budget folder name, as `budgetKey` already uses). The profile is `p` + FNV-1a 64 of the trimmed, lowercased email when signed in, `local` when signed out, and unknown (views hidden) while the sign-in status hasn't loaded. The email never appears in the key.
- **What**: a versioned list (`version: 1`) of views: stable ID, name, `schema: 1`, budget key, account scope (`""` = all accounts), dates, predicates, order. Dates store the desktop preset keys (`thisMonth`, `lastMonth`, `last3`, `last6`, `last12`, `ytd`, `lastYear`, `all`) or `custom` with inclusive ISO `from`/`to`, either optional. Never stored: selected transaction IDs, pagination, editor state, return routes, the concrete dates of a preset.
- **Dates**: rolling presets include the current month, `ytd` runs from 1 January to the end of this month like the desktop's `rangeFor`, and a view's preset is recomputed when it opens, when the app comes back, and when the day turns while the register is open (desktop: a minute check plus focus and visibility; Android: a minute flow while resumed; iOS: scene becoming active and `NSCalendarDayChanged`). The date menus and sheets on the phones now keep the chosen rule (`datePreset` state) and mark the preset by rule, never by matching dates; a custom range set in the sheet becomes `custom`, while reopening the sheet without changing the days keeps the preset.
- **Predicates**: desktop keeps its chip expressions as typed terms (`{text, terms}` with each term's field, operator and values; category terms carry an optional `subcategory` selector) and its sort column and direction; the phones keep search, status, flag, category, minimum and maximum (minor units) and the order key. The category keeps the real category ID (or the register's `__none` / `__rta` keys) with a reserved `subcategory` slot: absent = all, `{mode: "none"}` = plain, `{mode: "id", id}` = one child.
- **Actions**: Save view, open a view, Update the open view, Rename, Delete (desktop: Undo in a toast; phones: a confirmation). A view saved for another account opens that account's register on it. Opening or changing views writes only device preferences: no budget edit, no upload.
- **Repair**: before a view opens, any missing account, missing category, missing child, unreadable predicate, unknown date rule, unknown order or newer schema is listed in a repair prompt with Cancel, Delete view and “Remove them and open” (which removes just those parts from the stored view and opens it; not offered for a newer schema). Hidden categories, archived children (as IDs) and closed accounts with history stay valid. Until 03a's register applies a child selector, any view carrying a `subcategory` selector is reported as unreadable rather than opened wider.
- **Lifetimes**: moving a budget to Trash keeps its views; permanent removal (purge, Empty Trash, the guide's practice budget replacement) forgets that budget's views for every profile; Fresh Start, a copy and another profile start with none because their budget ID or profile differs. A list written by a newer app version (`version` > 1) is shown as empty and never overwritten; an undecodable view inside a current list is listed for repair and written back exactly as found.

Per platform:

- **Desktop**: a secondary “Views” toolbar button after Filters in `RegisterToolbar` (shows the open view's name, with “ ·” when the filters have changed since), opening a menu of views (check on the open one) and Save view…, Update, Rename…, Delete. Naming uses the toolbar's value popover; repair uses the app's modal. App-level purge sweep forgets views of budgets the library lists as purged or no longer lists (keeping the open budget and Trash).
- **Android**: a “Views” pill after Dates in the register's filter row (shows the open view's name), opening a sheet built like the Dates sheet (`UrSheet`, `SheetHeader`, `ListCard`/`ListRow`), with the name form in a `FormDialog` and delete and repair in `AlertDialog`s. Library purge and Empty Trash forget views; a library refresh forgets views of entries marked purged.
- **iOS**: a “Views” submenu in the register's filter menu, beside Dates (bookmark symbol; shows the open view's name), with name, delete and repair alerts. `RegisterTarget` gained an optional `view` so another account's register opens on it. Library purge, Empty Trash, the guide's practice replacement and a library read that lists purged entries forget views.

## 3. Contracts published

Rust (`crates/urbudget-core`):

- `ledger::Entry<'a> { transaction: Cow<'a, Transaction>, first_split: usize }`, `Entry::ordinal(index) -> usize`, `ledger::entries(b) -> Vec<Entry>`; `ledger::transactions` is unchanged in output.
- `spending::Scope::new(b, f) -> Result<Scope, String>` (same validation and refusals as `reports::calculate`), `Scope::{includes, side, cash_flow, part}`, `spending::Part::{Skipped, Income(i64), Invested(i64), Spending { category, amount }}`.
- `spending::visit(b, f, |line: &Line| ...) -> Result<(), String>`: every budget-spending line in the filter's months, sorted by date then ID, zero amounts included. `Line { entry, saved_id, ordinal, account_id, split, category_id, amount }`, `Line::line_key()`, `Line::subcategory_id()`, `Line::payee()`, `Line::memo()`.
- `reports::Contribution` gains `lineKey: String` and optional `subcategoryId: String` on the wire (`reportDetails` for `category`, `payee`, `day`), and `Contribution::of(&Line)`. `reports::span` is `pub(crate)`.
- Test-only: `reports::visitor_oracle::{calculate, calculate_with, details}` (the pre-visitor code), kept so wave 2's breakdown and CSV can prove equality too; delete it once those land.

Saved views (shared shape; desktop in TypeScript, phones in Kotlin and Swift):

- Storage keys: desktop `localStorage["lb:views:<profile>:<budget>"]`; Android `SharedPreferences("saved-views")["<profile>:<budget>"]`; iOS `UserDefaults.standard["savedViews:<profile>:<budget>"]` (JSON data).
- List: `{"version":1,"views":[View]}`. View: `{id, name, schema:1, budget, account, dates:{preset} | {preset:"custom", from?, to?}, predicates, order}`; desktop `predicates: {text, terms}`, `order: {key, desc}`; phones `predicates: {search, status, flag, minimum?, maximum?}`, `category?: {id, subcategory?}`, `order: "newest"|"oldest"|"amount"|"payee"`. Subcategory selector: omitted = all, `{mode:"none"}`, `{mode:"id", id}`.
- Profile key: `profileKey(email)` = `"p" + fnv1a64(trim(lowercase(email)))` or `"local"`; vectors `fnv1a64("") = cbf29ce484222325`, `fnv1a64("a") = af63dc4c8601ec8c`.
- Functions for other briefs: desktop `desktop/src/savedViews.ts` (`forgetViews(budget)`, `forgetRemovedBudgets(library)`, `problemsOf`, `stateOf`, `rangeOf`); Android `SavedViews.forget(budget)`, `SavedViews.forgetPurged(entries)`, `SavedViews.keyOf(entry)`, `SavedViews.range(preset, today)`, `SavedViews.days()`; iOS `SavedViews.forget(_:budget:)`, `SavedViews.forgetPurged(_:entries:)`, `SavedViews.key(of:)`, `SavedViews.range(_:today:)`. 01 (storage, trash and purge) should call the forget function wherever it adds another permanent-removal path; 03a should replace the “unreadable” answer for a `subcategory` selector with applying it.

## 4. Shared-file edits

| File | Owner | Hunks |
| --- | --- | --- |
| `crates/urbudget-core/src/ledger.rs` | 05 | `Entry`, `entries`, private generic `expand` (new code after `transactions`); `transactions` now calls `expand`; one test added at the end of its tests. Output of `transactions` unchanged. |
| `crates/urbudget-core/src/lib.rs` | lead | one line `pub mod spending;` |
| `crates/urbudget-core/src/reports.rs` | 08 (07 owns Forecast) | `Contribution` fields and `Contribution::of`; `calculate` loop uses `spending::Scope`; `details` uses `spending::visit`; `calculate_with`/`counts_under` removed; `span` made `pub(crate)`; test-only `mod visitor_oracle`. Forecast code untouched. |
| `desktop/src/Register.tsx` | 03a | imports; `RegisterFilter.view`; `fromInitial` reads a view; `views`/`onOpenView` props on `Register` and `TransactionsPage`; sort initialised from a view; a date-rollover effect; `<SavedViewsButton>` passed to the toolbar. |
| `desktop/src/RegisterToolbar.tsx` | 03a | `views?: ReactNode` prop rendered after Filters. |
| `desktop/src/App.tsx` | lead | imports; `viewsProfile`; effect calling `forgetRemovedBudgets`; `views` and `onOpenView` props on `TransactionsPage`. |
| `desktop/src/GuideHabit.tsx` | 06 or lead | import and `forgetViews(old)` after the practice budget is purged. |
| `desktop/src/register.css` | 03a | `.views-button` joins the narrow-toolbar container query; label ellipsis rule. |
| `android/.../ui/TransactionsScreen.kt` | 03a | imports; `datePreset()` delegates to `SavedViews.range`; saved-views state; `datePreset` rule state; rollover effect; `viewState`/`applyView`; clears reset the rule; Views pill after Dates; `SavedViewsSheet`; `DatesSheet` marks by rule; unused `YearMonth` import removed. |
| `android/.../ui/LibraryScreen.kt` | 01 | purge/Empty Trash forget views; `LaunchedEffect(entries)` forgets purged entries' views. |
| `android/app/src/main/res/values/strings.xml` | lead | `<!-- Brief 08 -->` block of 21 keys near the end. |
| `ios/UrBudget/Screens/Transactions/TransactionsList.swift` | 03a | `datePreset` and `savedViews` state, `scenePhase`; init reads `target.view`; `viewScope`, `viewState`, `applyView`, `rollDates`; three modifiers after `.onChange(of: filter)`; `RegisterFiltersSheet` gets `preset`; `.savedViewsAlerts`; clear resets the rule; Dates menu marks by rule and the Views submenu follows it; `checked` helper; the private `datePreset(_:)` function replaced by `SavedViews.range`. |
| `ios/UrBudget/Screens/Budget/BudgetView.swift` | 03a | `RegisterTarget.view: SavedViews.Opening?` |
| `ios/UrBudget/Screens/Library/LibraryView.swift` | 01 | purge forgets views; `read()` forgets purged entries' views; Empty Trash forgets the removed budgets' views. |
| `ios/UrBudget/Screens/Budget/GuidePractice.swift` | 06 or lead | `SavedViews.forget` after the practice budget is purged. |
| `ios/UrBudget.xcodeproj/project.pbxproj` | lead | four entries each for `SavedViews.swift` (beside `RegisterIndex.swift`), `SavedViewsMenu.swift` (beside `TransactionsList.swift`) and `SavedViewsTests.swift` (beside `LibraryTests.swift`). `ios/project.yml` needs no change (folder sources). |

No catalog was edited; `ios/UrBudget/*.xcstrings` were restored before committing.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| F07 | passed (desktop, Android JVM, iOS XCTest); device runs unexecuted | Desktop `npx vitest run src/savedViews.test.tsx` 12/12; Android `gradlew :app:testDebugUnitTest --tests '*SavedViewsTest'` 13/13; iOS `-only-testing:UrBudgetTests/SavedViewsTests` 13/13. Cases on each platform: “Unreconciled on my card this month” saved in December opens on January's dates after a restart, showing the card's side of a payment transfer (inflow); a fixed December range stays fixed and no preset is guessed from dates; preset ranges; sort and amounts kept; rename follows IDs (budget names change, no repair); Update keeps name; repair prompt for a removed account (and the repaired view opens on all accounts) while closed accounts and hidden categories stay valid; missing category, missing or unsupported child, unknown status/order and newer schema prompt repair; delete removes just that view (desktop Undo restores it); switching budgets, signing in and a copy each see no views; permanent removal forgets every profile's views while Trash keeps them; a newer list is never overwritten. Desktop also: rollover on focus, opening another account's view, no budget API call from any of it. No GUI run was made (not allowed by the rules); screens were not captured. |
| X09 (local part) | passed for the saved-view part | Same tests: relative views advance after restart and month change, fixed ones stay, no leak across budgets or profiles, no budget write. Travel, check-in and widget parts belong to 09. |
| A4 | blocked (groundwork passed) | Rust `spending::tests::a4_every_dimension_exposes_line_keys_and_subcategories`: category, payee and day details all give `sale:0` Groceries child 4500, `sale:1` Coffee child 500, `plain:0` with no child 1000, `refund:0` −500; total 5500; card-only 4500, cash-only 1000. Available, card reserve and the child breakdown wait for 03a's subcategories and wave 2's breakdown. |
| A7 | blocked (groundwork passed) | Rust `a7_split_lines_keep_their_saved_ordinals_and_skip_transfer_legs`: same-amount lines `receipt:1`, `receipt:2`, `receipt:3`, transfer leg contributes nothing, all point at the saved record. The child-only search and detail selection wait for 03a and wave 2. |
| A9 | unexecuted | Needs the wave 2 breakdown and CSV (and 03a's parent exclusion). The visitor already emits refund-only and zero-net lines. |
| A21 | unexecuted | Desktop edit → register → Back with views waits for wave 2 report-origin work and 03a; PR #112/#113 behavior untouched by this wave (their tests pass). |
| A24 | unexecuted | Needs wave 2 breakdown and CSV. |
| A25 | unexecuted | Needs wave 2 CSV and localized screens. |
| A32 | blocked (groundwork passed) | Line keys and child IDs on all three dimensions are in place and tested (A4 test); archived/plain rows and invalid multi-parent selectors need 03a. |
| A33 | unexecuted | Assistant and MCP reads are wave 2. |
| A34 | unexecuted | Assistant and MCP scope handling is wave 2. |
| X11 | unexecuted | Report navigation and draft protection with subcategories is wave 2 (and 03a). |
| X12 | unexecuted | Balance Sheet, Holdings and loan registers with filters across widths are wave 2 (with 02 and 07). |

## 6. Tests run

| Area | Command | Result |
| --- | --- | --- |
| Rust | `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core -p urbudget-services` (in `crates/`) | 1,062 passed, 0 failed, 2 ignored (baseline 1,055 + 7 new) |
| Rust phones | `cargo test --locked -p urbudget-android`, `-p urbudget-ios` | passed |
| Tauri | `cargo test --locked --test performance -- --ignored --nocapture` (in `desktop/src-tauri`) | passed; all 12 hashes equal the expected table |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | clean |
| Desktop | `npx vitest run` | 1,215 tests: 1,202 passed, 13 failed, all 13 being `src/i18n/catalog.test.ts` “translates every string the code uses and has nothing unused” (one per locale), the expected missing translations listed below |
| Android | `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a --continue` | 628 tests: 627 passed, 1 failed: `StringResourcesTest.everyStringIsTranslated`, the expected missing translations of the 21 `views_*` keys |
| iOS | `xcodebuild … -derivedDataPath build/dd … test` on simulator `UrBudget-08` (iPhone 17, iOS 27.0) | 428 tests, 428 passed, 0 failed (baseline 415 + 13 new); `Localizable.xcstrings` untouched |

Expected missing-translation failures, by key:

- Desktop (18 English keys): “Views”, “Saved views”, “Saved views: filters kept on this computer”, “Save view…”, “Update “{name}””, “Rename “{name}”…”, “Delete “{name}””, “Deleted the view “{name}”.”, “View name”, “Repair “{name}””, “This view can't open as it was saved:”, “An account it uses was deleted or merged.”, “A category it uses was deleted or merged.”, “A subcategory it uses is gone.”, “It has a filter this version of UrBudget can't use.”, “Opening it without them would list more transactions than the view did.”, “Delete view”, “Remove them and open”.
- Android (21 keys): `views_title`, `views_saved`, `views_none`, `views_save`, `views_save_title`, `views_name`, `views_update`, `views_rename`, `views_rename_title`, `views_rename_confirm`, `views_delete`, `views_delete_title`, `views_delete_message`, `views_repair_title`, `views_repair_message`, `views_problem_account`, `views_problem_category`, `views_problem_subcategory`, `views_problem_unreadable`, `views_repair_open`, `views_repair_delete`.
- iOS: none fail (the iOS suite has no source-to-catalog completeness test); the new English source strings are in the inventory.

The string inventory is `docs/plans/2026-12-17-implementation/inventory/08.md`.

## 7. UI references

No screens were driven or captured in this wave (the rules forbid GUI driving without an instruction). The controls reuse each platform's existing filter controls:

- Desktop: the register toolbar's Filters button (`RegisterToolbar.tsx`, secondary button with icon and `toolbar-label`, hidden label under 780 px) for the Views button; the toolbar's `Menu` component for the list; the value popover used by the toolbar's amount and date fields for naming; the app `Modal` for repair; the existing toast with Undo for delete.
- Android: `FilterPill` in the register filter row (`TransactionsScreen.kt`) for the Views pill; `DatesSheet` (`UrSheet`, `SheetHeader`, `ListCard`, `ListRow`) for the views sheet; `FormDialog` for naming; `AlertDialog` as the register's other confirmations for delete and repair.
- iOS: the register's filter menu (`TransactionsList.filterMenu`) and its Dates submenu for the Views submenu; system alerts and a confirmation dialog, as the register's other prompts.

## 8. Outstanding work and dependencies

- **03a (subcategories)**: apply the stored `subcategory` selector in each register (all / plain / one child) and replace the “unreadable” repair answer for views carrying one; give phones a way to save a child selector. Until then a selector never opens wider, it asks for repair. Archived children are treated as present.
- **01 (storage, trash and purge)**: call the forget functions (section 3) from any new permanent-removal path, including removal that arrives through sync on another device. Android sweeps only entries the library marks `purged` (not absent ones) because legacy budget paths may not map to library IDs; desktop sweeps purged and absent ones; iOS sweeps purged ones and forgets on purge and Empty Trash.
- **Wave 2 (this brief)**: category breakdown with children, scoped CSV, assistant and MCP reads, report-origin extensions; checks A4, A7, A9, A21, A24, A25, A32, A33, A34, X11, X12. They should use `spending::visit` and prove equality with `reports::visitor_oracle` before it is deleted.
- **Translation**: the strings in the inventory (lead, then Gemini).
- **Device checks**: F07 on a real or simulated device (opening, rolling over at midnight, repair prompt) was not run.

## 9. Defects found

- None found outside this brief. For 03a's awareness: each phone register's private date-preset helper now delegates to `SavedViews.range`, so the register and saved views agree on what a preset covers.
