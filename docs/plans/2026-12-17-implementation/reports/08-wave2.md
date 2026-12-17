# Brief 08, wave 2: subcategory breakdowns, report navigation, exports and scoped assistant reads

## 1. Branch and commits

Branch `worktree-agent-a69a7e9fb4500ce0f`, worktree `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a69a7e9fb4500ce0f`, based on `1f7d5128`.

| Commit | What |
| --- | --- |
| `81dc13e7` | Break a category's spending down by subcategory, with a selector and CSV (Request 35) |
| `08313c54` | Remove the frozen pre-visitor report code now that equality is proved (Request 35) |
| `976467d8` | Accept the short subcategory form on report reads (Request 35) |
| `a09d1f08` | Give the assistant and MCP scoped subcategory reads; route project_loan through the loan reads (Requests 35, 36) |
| `03a867fe` | Desktop: a category's spending by subcategory in its report dialog, child chips and saved view selectors (Requests 35, 51) |
| `341dc85a` | Test the Balance Sheet loan row's register link (Request 36) |
| `d1c70191` | Android: a category's spending by subcategory in its report sheet, kept through edits and the register (Requests 35, 51) |
| `7ff4096c` | iPhone and iPad: a category's spending by subcategory in its report drill, child register filters and saved view selectors (Requests 35, 51); also the A4 scoped CSV assertion in Rust |
| last commit on the branch | Brief 08 wave 2 report and string inventory (docs only) |

## 2. Delivered

### Rust reads (Request 35)

- `crates/urbudget-core/src/spending/breakdown.rs` (new): `spending::breakdown` and `spending::csv` for one parent category, from one `spending::visit` pass, so rows, lines, totals and the CSV come from the same lines that `reportDetails` and `reports::calculate` count. Rows sort by amount, with No subcategory last. They carry `subcategoryId` (explicit `null` for plain), `name`, `archived` (only when true), `ordinal` (only when two children share a name), `amount`, `transactionCount` and `lineCount`. Lines carry `transactionId`, `lineKey`, `date`, `accountId`, `categoryId`, `subcategoryId` (explicit `null`), `payee`, `memo` and `amount` (spending positive, refunds negative). Zero-amount lines are left out, but a net-zero row stays visible. If the parent is excluded by a non-empty `categoryIds` filter, the answer is empty. It never widens to unrelated spending.
- Selector. Two forms are accepted:
  - Brief form: `{categoryId, detail: all|plain|child, subcategoryId?}`, sent as `selector`.
  - Plan section 4 short form: `{"mode":"none"}` or `{"mode":"id","id":…}`, sent as `subcategory` and applied to the request's own category.
  Sending both, `null`, unknown keys, a child with all/plain, or a blank, unknown, ambiguous or other-parent child is refused with "Choose one of this category's subcategories.", which never names the child. An archived child is accepted. With a selector, the lines narrow, a `selected` subtotal is added, and the rows and total stay whole.
- `reportDetails` takes the same selector for `dimension: "category"` (`reports::details_of`). A payee or day detail with a selector is refused. Contributions on all three dimensions carry `lineKey` and the resolved `subcategoryId` (from wave 1). Contributions now use the resolved child, so a stale or other-parent reference counts as plain.
- `subcategoryCsv` writes `Month,CategoryId,Category,SubcategoryId,Subcategory,Amount`: one row per month and bucket with contributing lines, archived and net-zero rows included, buckets in definition order with plain last, invariant two-decimal amounts (`-50.00`), and a `'` prefix on text that starts with `= + - @`, tab, CR or LF.
- `commands::read` routes `subcategoryBreakdown` and `subcategoryCsv`, and `reportDetails` reads the selector.
- Default exports are byte-identical. `reportCsv` and the 11-column YNAB register stay unchanged (test `labels_never_change_the_default_report_csv_or_the_ynab_register`).
- The equality proof against the frozen pre-visitor oracle ran in `81dc13e7` on every shared fixture and on seeded generated budgets before the oracle was deleted in `08313c54`. The generated-budget test now checks visitor, details, breakdown and CSV self-consistency, including the plain/child partition.

### Assistant and MCP (Requests 35, 36)

- `crates/urbudget-services/src/assistant/tools/labels.rs` (new) holds the four approved scoped reads, using the same query, IDs and consent boundaries as the scoped CSV:
  - `get_setup` with `parentCategoryId` returns one category's children: `id`, `name`, `archived?`, `ordinal?`. The step line is "Looked at the subcategories of {category}".
  - `get_report` with `parentCategoryId` and an optional `subcategory` selector requires `from` and `to`, and calls `spending::breakdown` before any truncation. It returns `spent` per child as decimal strings plus a `selected` subtotal. A child ID in `categoryIds` is refused.
  - `find_transactions` with `includeSubcategories` or `subcategory` returns per-line `lines [{lineKey, subcategoryId, subcategory, amount}]`, `lineCount` and `lineTotal`. It also adds `offset` paging.
  - `payee_history` with `parentCategoryId` counts eligible lines by child under that parent, and returns the default and rule pairs only when they are under the same parent.
- No broad label dump and no new tools. Proposal inputs stay parent-only: a child ID passed to `propose_budget_moves` or `propose_transaction_edits` is refused without naming it. Memos, bank texts, selected transactions and old conversations stay parent-only (test `a34_memos_…`). The SMS assistant gets a `payee_history` spec with `payees` only (`sms_payee_history_spec`/`sms_payee_history`), so no child reaches the strict SMS JSON.
- MCP: `mcp.rs` gains `answer()`. The tool list equals `READ_ONLY`, every schema has `additionalProperties: false`, and errors name no label (test `a33_…_over_json_rpc`).
- `project_loan` reads through `loan_reads::summary`, once as-is and once with the scenario:
  - The scenario is `acceptedMonthly = regular + extra`, plus `lump`, `payoffBy` and `firstDueDate`.
  - Output fields: `basis`, `balance`, `monthlyPayment`, `annualRatePercent`, `asIs`, `withExtra` (or `unavailable`), `interestSaved` and `nextDue`.
  - A loan without the 05 record falls back to the imported terms, with `basis: "imported terms"`.
  - Negative amounts are refused, and so is a `payoffBy` that is not after today.
- `workbook.rs` local transaction sheets add **Subcategory** after Cleared when definitions or child references exist. Amount stays at G and the child goes at I, empty for reverse legs and plain lines. Text filters match child names.
- `prompt.rs` adds one Budget habits bullet that points at `get_setup` and `parentCategoryId`.

### Spending UI: breakdown, child selection, register pairs, saved views (Requests 35, 51)

**Desktop**

Files: `Reports.tsx`, `reports/TransactionsDialog.tsx`, `reports/subcategoryBreakdown.tsx` (new), `reports.css`, `search.ts`, `savedViews.ts`, `Register.tsx`, `bridge.ts` and the Tauri `lib.rs`.

- The category dialog lists the rows above the lines when the parent has subcategories:
  - Row order: All transactions, then each child (marked Archived where it is), then No subcategory.
  - Rows are `aria-pressed` buttons. They are disabled while a refresh is held, and show an error with Try again.
  - One `subcategory_breakdown` read is made per scope (months, accounts, categories, parent). It is made only when the parent has detail and the filters choose something.
- The rows cover grouped and flat Spending and pinned months, because every `Figure` with a `categoryId` opens the same dialog and a pin sets `from`/`to`. Choosing a row narrows the lines, the tiles, Open in register (`reportQuery.subcategory`) and Export CSV (`export_subcategories`, native save dialog).
- Lines on every dimension show "Category › Child".
- X11 Back: the dialog's selection is keyed by budget ID, not by the Budget object. A child chosen before the register stays chosen after an edit, with fresh figures. A child that is deleted or moved falls back to the whole category.
- Register:
  - Each indexed line carries exact `(categoryId, childId)` pairs. A category chip with a child matches only a line with both, so it never widens.
  - Search offers children by name or path ("Category: Food & Drinks › Coffee").
  - Child names are searchable on posted and upcoming lines.
- Saved views apply `{mode:none}` and `{mode:id}` selectors instead of asking for repair. Unreadable selectors still ask. A child that is gone or now under another parent asks for repair, and Remove drops the whole chip so the view never widens.

**Android**

Files: `ReportMath.kt`, `ui/ReportsScreen.kt`, `RegisterIndex.kt`, `SavedViews.kt`, `ui/TransactionsScreen.kt`, `ui/App.kt`, `ui/BudgetScreen.kt` and `strings.xml`.

- `DrillSheet` shows the rows (`rememberPage`, held while refreshing, Try again) above the lines when the category has subcategories. Tapping a row (`Role.Tab`, 48 dp) narrows the lines and figures (`rememberPrepared`). Export CSV writes `subcategoryCsv` through the system document picker.
- Lines on every dimension show "Category › Child" (`reports_subcategory_path`).
- The drill is kept as a saveable `DrillScope` (target, months, accounts, categories, choice) instead of being keyed by the budget snapshot:
  - An edit refreshes it in place.
  - The editor hides it while open and brings it back afterwards.
  - Back from the register it opened restores it with its choice. App counts returns from the register (`reportsReturns`).
  - Direct navigation to Reports drops it.
- `RegisterTarget.subcategory` carries the choice. The register shows "Food & Drinks › Coffee" as its title, matches `RegisterIndex.Entry.pairs` exactly and searches child names. Saved views read, write and apply the selector, and repair as on desktop.

**iPhone and iPad**

Files: `ReportModels.swift`, `ReportsView.swift`, `Core/RegisterIndex.swift`, `Core/SavedViews.swift`, `Screens/Budget/BudgetView.swift` and `TransactionsList.swift`.

- `ReportDrillView` gets a Subcategories section (`loadPage`, held, Try again): All transactions, each child and No subcategory, with checkmarks and the `.isSelected` trait.
  - Choosing a row narrows the lines and figures (`ReportMath.narrowed`) and Open in register.
  - Export CSV goes through `.fileExporter`.
- Lines on every dimension show the path. The choice is the drill page's own state, so Back from the pushed register or the editor's cover finds it again, worked out afresh from the current version. A child that is gone falls back to the whole category.
- The register, saved views and `RegisterTarget.subcategory` behave as on Android.

### Balance Sheet loan rows (Request 36)

- Desktop `reports/Wealth.tsx:BalanceStatement`: a liability's own row (`part === "whole"`, loan type) is a link titled "Open in register" that calls `scope.onOpenAccount`. Group headings, totals, margin, parts of an account, cards and other debts are unchanged. The Balance Sheet cards and the Holdings layout are untouched.

## 3. Contracts published

- `subcategoryBreakdown` (read): `{from, to, accountIds, categoryIds, parentCategoryId, selector? | subcategory?}`, months as `YYYY-MM`. It returns `{parentCategoryId, from, to, total, transactionCount, lineCount, rows, lines, selected?}`, with spending positive and refunds negative. Unknown keys are refused.
- `subcategoryCsv` (read): the same request, returning the CSV text.
- `reportDetails` (read): adds an optional `selector` or `subcategory` for `dimension: "category"`. Contributions carry `lineKey` and `subcategoryId` (wave 1).
- Desktop Tauri: `subcategory_breakdown(request)` and `export_subcategories(request)` (dated `Subcategories-*.csv` save dialog). `bridge.ts` exposes `api.exportSubcategories`.
- Register filters:
  - Desktop: `Term` category gains `subcategory` and `detail`.
  - Android: `RegisterIndex.Filter.subcategory` and `SubcategoryChoice`.
  - iOS: `RegisterIndex.Filter.subcategory`, `SubcategoryChoice` and `RegisterTarget.subcategory`.
  - Android `RegisterTarget.subcategory`.
  - In all of these, `""` means all, `"__plain"` means No subcategory, and anything else is a child ID.
- Saved views (all clients): `category.subcategory` is `{mode:"none"}` or `{mode:"id", id}`, as in wave 1. It is now applied instead of being treated as unreadable.
- Assistant tool arguments (model-facing): `get_setup.parentCategoryId`; `get_report.parentCategoryId` and `subcategory`; `find_transactions.includeSubcategories`, `subcategory` and `offset`; `payee_history.parentCategoryId`; `project_loan.lump` and `payoffBy`. `subcategory` is `{"mode":"none"}` or `{"mode":"id","id":"…"}`.

## 4. Shared-file edits

| File (owner) | Hunk |
| --- | --- |
| `crates/urbudget-core/src/commands.rs` (01) | `reportDetails` reads the selector through `details_of`; adds the `subcategoryBreakdown` and `subcategoryCsv` arms; adds three read methods to the method-list test. |
| `crates/urbudget-services/src/assistant/sms.rs` (04) | The SMS assistant's `payee_history` spec and dispatch go through `tools::sms_payee_history_spec`/`sms_payee_history` (payees only). The fake-model test asserts the parameter keys are `["payees"]`. |
| `desktop/src-tauri/src/lib.rs` (01, registration) | `subcategory_breakdown` and `export_subcategories` commands, registered after `export_reports`. |
| `desktop/src/Register.tsx` (03a) | Indexes `pairs` and child names for posted and upcoming lines; imports `linePair` and `subcategoryIndex`. |
| `android/.../ui/TransactionsScreen.kt` (03a) | `subcategoryFilter` parameter; a `subcategoryFor` state paired with the category; passes `Filter.subcategory`; the saved view state carries the choice; title shows the path. |
| `android/.../ui/App.kt` (lead, shell) | `subcategoryFor`/`subcategoryFilter` state set by `openRegister` and cleared by `closeRegister`; `reportsReturns` counter; passes `subcategoryFilter` to the register (and its saveable key), and `editing`/`returned` to Reports. |
| `android/.../ui/BudgetScreen.kt` (shell) | `RegisterTarget.subcategory`. |
| `android/.../RegisterIndex.kt` (03a) | `Entry.pairs`, `Filter.subcategory`, pair matching and child names in search. |
| `ios/UrBudget/Screens/Transactions/TransactionsList.swift` (03a/06) | `subcategoryFor` state, filter, saved view state, `applyView` and title. |
| `ios/UrBudget/Core/RegisterIndex.swift` (03a) | `Entry.pairs`, `Filter.subcategory`, `pair` and child names in search. |
| `ios/UrBudget/Screens/Budget/BudgetView.swift` (shell) | `RegisterTarget.subcategory`. |

No edits to the Forecast section of `reports.rs` and its views, loan writes, `sync_merge.rs`, cloud, `assistant/proposals.rs`, transaction editors or `payee_choice.rs`.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| A4 | passed | Rust `a4_rows_lines_and_selectors_match_the_shared_expected_figures`, checked against `subcategories-expected.json`.<br>Rows: Groceries 4000/2 tx/2 lines, Coffee 500/1/1, plain 1000/1/1; total 5500, 3 transactions, 4 lines.<br>Lines: `a4-receipt:0` Groceries 4500, `a4-receipt:1` Coffee 500, `a4-cash:0` plain 1000, `a4-refund:0` Groceries −500.<br>Each brief selector matches the expected subtotal and line keys through both `breakdown` and `reportDetails`.<br>By account: card 4500, cash 1000.<br>Engine: Food activity −5500, available 44500; card payment available 4500.<br>Scoped CSV (all): `2026-10,food,Food & Drinks,sc-groceries,Groceries,40.00` / `…,sc-coffee,Coffee,5.00` / `2026-10,food,Food & Drinks,,,10.00`. Coffee-scoped CSV: the Coffee row alone.<br>Clients: desktop `Subcategories.test.tsx` A4/X11, Android `ReportMathTest.a4…`, iOS `SubcategoriesTests.testA4…` (see section 6). |
| A7 | passed (code level) | Desktop `A7` test: two equal lines under two parents; each pair selects only its own line, and another parent's child, a child-only chip and a selector with no single category find nothing. Search offers both Coffees with their parents. Android `RegisterIndexTest.a7…` and iOS `SavedViewsTests.testACategoryAndItsChildMatchOnOneLineOnly` check the same with a transfer leg and a stale other-parent reference counted as plain. Rust wave 1 `a7_split_lines_…` still passes. |
| A9 | passed | Rust `a9_…`: a refund-only month is −2000 and the CSV writes `-20.00`. Combined months keep a net-zero row. An excluded parent gives no rows and only a CSV header. |
| A21 | partly passed | Desktop: report → register → edit → Back keeps the child and the scope with fresh figures (`Subcategories.test.tsx`), and the existing `ReportScope`/Navigation tests pass. Inline, full and setup edits with a pushed draft and a reopened file, plus "Save or cancel before Back" on a real window, need the lead's visual pass. |
| A24 | passed | Rust `a24_…` (zero split, equal purchase and refund, excluded accounts and parent). Desktop A24 test: no rows or read for a category without subcategories. The UI never sends an empty account or category choice as a wildcard (desktop `none` guard; Android and iOS use the report's own lists). |
| A25 | passed | Rust `a25_…`: JPY, formula-like names protected, duplicate names numbered 1/2, distinct line keys, `-50.00`. |
| A32 | passed (code level) | Rust `a32_…` (category, payee and calendar details for A4 plus Dining's own Coffee). The clients show the path on all three dimensions (desktop `reportEntries`, Android/iOS `drillFromDetails`). |
| A33 | passed | Services `a33_setup_report_search_and_payee_history_give_the_a4_figures` (the same A4 figures as decimal strings) and MCP `a33_…_over_json_rpc`. |
| A34 | passed | Services `a34_scopes_that_dont_fit_are_refused_without_naming_a_label` (malformed and denied inputs: unknown keys, a child as a parent, other-parent children, child IDs in `categoryIds`, child IDs passed to both proposal tools) and `a34_memos_…_stay_parent_only`. |
| X11 | partly passed | Desktop: select Coffee, Open in register, edit away, Back. Coffee is still selected, the figures are fresh ($7) and nothing flashes stale. A deleted Coffee falls back to the whole category (test). Android: the drill survives edits, the editor and the register round trip by design (`DrillScope`, `reportsReturns`), compiled and JVM-tested in the model layer only. iOS: the choice is page state under the pushed register. Header/Alt+Left/⌘[/mouse Back with an open draft, folds/scroll/focus, iPad panes and Android process-death restoration were not driven (visual checks are the lead's). |
| X12 | partly passed | Desktop: a loan's own Balance Sheet row opens its register; the card, margin and total rows don't (`Wealth.test.tsx` X12); the cards and Holdings layout are unchanged (existing Wealth tests pass). Android and iPhone Balance Sheet loan rows are not done (section 8). Narrow widths, RTL, large text, F16 and iOS coverage plurals were not driven. |
| F07 | passed (wave 2 part) | Child selectors now open as saved on all three clients; unreadable selectors still ask; a moved or deleted child asks, and Remove drops the category with it (desktop `Subcategories.test.tsx` F07, `savedViews.test.tsx`, Android `SavedViewsTest`, iOS `SavedViewsTests`). |

## 6. Tests run

Every run is on this branch, on this Mac, with synthetic data.

| Suite | Command | Result |
| --- | --- | --- |
| Rust core | `cargo test --locked -p urbudget-core -p urbudget-services` (from `crates/`, `CARGO_INCREMENTAL=0`) | Core: 813 passed, 1 failed, 2 ignored. The failure is the expected `i18n::tests::every_message_in_the_code_is_translated…`; its list includes this wave's 4 Rust keys. Cargo stopped at that failure, so the services suite was run again on its own. |
| Rust core, after the A4 CSV assertion | `cargo test --locked -p urbudget-core --lib spending::` | 13 passed (all `spending::` and `spending::breakdown::` tests, A4/A9/A24/A25/A32, routing and malformed requests, default exports byte-identical, visited lines, details and breakdowns agree on shared fixtures and seeded generated budgets). |
| Rust services | `cargo test --locked -p urbudget-services --no-fail-fast` | 323 + 4 + 3 + 7 passed, 0 failed (A33, A34, MCP, `project_loan`, workbook, SMS tool spec). |
| Desktop Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | Builds. One warning that was already there (`StoreInstallStatus` never constructed, `updates.rs`). |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | Clean. |
| Desktop tests | `npx vitest run` | 1239 passed, 13 failed: the expected `src/i18n/catalog.test.ts` × 13 languages, whose lists include this wave's 4 desktop keys. New: `reports/Subcategories.test.tsx` (A4/X11, A24, A7, F07) and `Wealth.test.tsx` X12. Updated: `savedViews.test.tsx`. |
| Android JVM | `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (JDK 21) | 653 tests, 1 failed: the expected `StringResourcesTest.everyStringIsTranslated`, whose list includes this wave's 6 keys. `PageLoadingGuardTest` passes: the drill's rows load through `rememberPage` and `rememberPrepared`, and no new allowlist entry was added. New: `ReportMathTest.a4…`, `RegisterIndexTest.a7…`, `SavedViewsTest.aChildSelector…`. Updated: the selector expectations in `SavedViewsTest`. |
| iOS | `xcodebuild … -destination 'platform=iOS Simulator,id=<UrBudget-08b>' -derivedDataPath build/dd test` | **TEST SUCCEEDED**: 456 tests, 0 failures, on my own simulator `UrBudget-08b` (iPhone 17, iOS 27.0; deleted afterwards). New: `SubcategoriesTests.testA4FoodsDrillShowsPathsAndARowNarrowsIt`, `SavedViewsTests.testAChildSelectorOpensAsSaved…` and `testACategoryAndItsChildMatchOnOneLineOnly`. Updated: the selector expectations in `SavedViewsTests`. `PageLoadingGuardTests` passes: the rows' wait uses `ProgressRow` once slow. The `*.xcstrings` changes the build made were discarded, not committed. |

Not run: Android instrumented UI tests, iPad-specific runs, and desktop or phone visual checks (the lead's). Each check above that needs one says so.

## 7. UI references

Used rows from `docs/plans/2026-12-17-implementation/ui-references.md`:

- **Row 13** (Spending category drill and transaction lines dialog): desktop `TransactionsDialog` figures tiles and `activity-list` (the rows reuse the dialog's border, radius and `--surface-2` selection, with `--accent` inset as in the other selectable lists); iPhone `ReportDrillView` sections (a section above the lines, `FormErrorView` and Try again as the page already does); Android `DrillSheet` (`UrSheet`, `SecondaryButton`, `Hairline`, `Figure`, `DelayedSpinner`), with captures `android/report-spending*.png` and `ipad/report-spending.png` as the baseline layout.
- **Row 12** (register filters and toolbar): the child chip uses the existing "Category: …" chip; the phone registers show the path in the existing title (`android/register-filters.png`, `register-search-pills.png`).
- **Row 14** (Balance Sheet): desktop `BalanceStatement` rows keep the `link-button cell-link` style used for holdings; `android/report-balance-sheet.png` unchanged.
- **Row 17** (loan register): the loan row opens the existing account register (`loan-register-header.png`).

## 8. Outstanding work and dependencies

- **Activity by child** (the Budget page's category Activity with "Spending" by subcategory, on all three clients) is not done. It needs `subcategoryBreakdown` for the budget month with all eligible accounts plus 03a's category sheet (`ActivityPopover.tsx`, `BudgetSheets.kt`, the iOS category sheet).
- **Mobile Balance Sheet loan rows** ("Open register" on Android `balanceSheetBody` and iPhone `ReportBalanceSheetBody`) and **real loan row actions** wait on 05's loan writes and 06's iOS loan actions in `TransactionsList.swift`. Desktop has the register link.
- **Over time pinned-month category rows on the phones** open the drill only from Category views today. Desktop covers pinned months.
- **Visual checks** for the lead: X11 (desktop Back paths with an open draft, iPad panes, Android state restoration after process death), X12 (narrow widths, RTL, large text, F16, iOS coverage plurals), A21 on a real window.
- **Translations.** The keys in `inventory/08.md` (wave 2) are needed:
  - Rust: 4.
  - Desktop: 4 ("No subcategory", "Subcategories", "Archived", "Couldn't work out the subcategories.").
  - Android: 6 (`reports_subcategories`, `reports_subcategory_all`, `reports_no_subcategory`, `reports_subcategory_archived`, `reports_subcategories_failed`, `reports_subcategory_path`).
  - iOS: 4 ("Subcategories", "No subcategory", "Archived", "%@ › %@").
  The desktop register chip and dialog path join with a literal "›" in code (`search.ts`, `TransactionsDialog.tsx`); 10's display policy may want a localizable separator like the phones' path string.
- **App guide** (`guide.rs`) and user-facing assistant disclosures for the new scoped reads aren't 08's files. They are listed for their owners.
- **03a integration**: the register hunks in `Register.tsx`, `RegisterIndex.kt`/`.swift`, `TransactionsScreen.kt` and `TransactionsList.swift` should be merged with 03a's picker and register work.

## 9. Defects found

- Android: the report drill closed on every budget edit (it was keyed by the snapshot), so an edit made from the drill lost it. It is now kept by logical scope (section 2).
- Desktop: the Reports selection was keyed by the Budget object, so any edit dropped the open dialog's state on return. It is now keyed by budget ID.
- Before this wave, the Rust `Contribution` used the raw split `subcategoryId`, so a stale or other-parent reference showed as a child in details. It now uses the resolved child, as the engine's breakdown does.
- No other defects found in code I touched.
