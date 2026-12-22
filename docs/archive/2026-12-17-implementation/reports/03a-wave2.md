# 03a · wave 2 report: subcategories on every screen that edits a line

Request 35, with Requests 42 and 45 for the editors. Brief: `03-transaction-entry.md`. The engine parts passed in
wave 1. This wave adds the client parts: managing children, one picker, editors that write the child, register paths,
loan evidence, and the A20 remainder.

## 1. Branch and commits

- Branch `worktree-agent-a59c92da36484045d`, worktree `.claude/worktrees/agent-a59c92da36484045d`.
- Based on `a34aead3`; merged the integration branch twice, at the coordinator's request.

| Commit | What |
| --- | --- |
| `3344c018` | Rust: shared resolver for payee defaults; proposals keep children safe; editors can't reshape a loan payment's lines |
| `e6c356c2` | Desktop: picker with children, editors, inspector manager, register paths, bulk categorize |
| `d839f181` | Android: picker sheet with children, editors, category sheet manager, register paths, bulk, review picker for 04 |
| `4d839591` | Merge of `b7d12107` (05's remap preview and 01 wave 2a). Conflict: `strings.xml` block order |
| `c64c0b6e` | iOS: picker with children, transaction and schedule editors, category sheet manager |
| `230f5610` | Merge of `1c45906d` (08 wave 2, 01 wave 2b). Conflicts: `Register.tsx` memo dependencies, `strings.xml` |
| `e9e91233` | One path helper on every client (08's literal joins routed through it); iPhone register paths and bulk children |
| last commit on the branch | Report and inventory |

On its own, `230f5610` doesn't compile on Android: `ReportMath.kt` still names `reports_subcategory_path`, which the
same merge resolution removed. The next commit fixes it.

## 2. Delivered

**Manage subcategories** (add, rename, archive, restore; no delete, no reparent). Active children are listed in
creation order, archived ones behind a disclosure. The id of a new one is allocated once per typed name, so a retry
never makes a second one.
- Desktop: `SubcategoryManager.tsx` (+ `subcategories.css`), inserted in `BudgetInspector.tsx`.
- Android: `SubcategoriesEditor` and `SubcategoriesRow` in `ui/SubcategoryViews.kt`, reached from `CategorySheet` and
  dispatched by `CategoryEditor` (section `"subcategories"`).
- iOS: `SubcategoriesView` and `SubcategoriesSection` in `Screens/Budget/SubcategoriesView.swift`, plus
  `CategoryRoute.subcategories`.
- All three go through the engine's `createSubcategory`, `renameSubcategory` and `setSubcategoryArchived` workflow
  actions.

**One picker** with the same rules on every client:
- Desktop: `Combobox`/`CategoryPicker` with `subcategories`.
- Android: `CategoryPickerSheet(children = ChildOffer)`, which delegates to `CategoryAndChildrenSheet`.
- iOS: `CategoryPicker(children: ChildOffer)`.

The rules:
- A category stays a choice of its own. Its children list under it only when its own button opens them: a 48 dp
  button on Android, 44 pt on iOS, arrow keys and a button on desktop.
- Search finds a child by its name or by its whole path. A child found that way shows its category's Available, and
  is announced as the category's.
- A child is announced by its path.
- The line's own archived child shows as chosen and archived. No archived child and no other category's child is ever
  offered for a new pick.
- Where the line can't carry a child (tracking accounts, transfers within one side, investment accounts), no children
  are offered.

Contexts covered:
- Transaction editors, single line and split lines, on all three clients.
- Schedule editors: desktop `ScheduleDialog` (through `TransactionForm`), Android `ScheduleDialog` (through
  `TransactionDialog`), iOS `ScheduleEditor`.
- Bulk categorize on all three. Children are offered only when every chosen entry is unsplit spending from a budget
  account, and the action sends `subcategoryId`.
- Setup and templates: not applicable. No setup or template screen picks a category for a transaction line; the
  desktop's `TemplatePicker` picks category templates.

**Editors write the child.** One rule, `childToSave`, is the same on all three clients:
- A choice that holds is written.
- The saved line's own child stays as it was while its category is unchanged, even archived or stale.
- A payee's suggested child is written only while it's active under that parent.
- Another category clears the child.
- Splitting carries the child to the first line. Collapsing keeps the remaining line's child, and its identity.
- 03a part 2's provenance rules are unchanged: a child chosen by hand survives a payee edit.
- A crossed pair never reaches the engine from these editors. When one does (sync, an old client), the engine refuses
  it with its message.
- A saved child that no longer holds shows "Subcategory unavailable" with Clear.

**Register display.** Rows, split chips, schedule rows (Android), the editors' category field and the register title
show "Category › Subcategory", each name isolated. Desktop: `lineCategoryName`. Android:
`SubcategoryIndex.lineName`. iOS: `SubcategoryIndex.lineName`. After the merge, 08's reports lines, filter chip and
register title use the same helper (section 4).

**Loan evidence.** `check_loan_lines` in the engine refuses splitting a whole loan transfer, or combining a split
payment's cost lines, from the ordinary editors. Every other edit to those transactions still saves. Section 8
explains why the merged `loanReshapePayment` isn't wired into the editors.

**A20 remainder** (Rust): a label-only schedule edit persists after a restart and posts once; proposals keep the
schedule's child safe (`subcategory_proposals.rs`).

## 3. Contracts published

- **Brief 04, Android** (`ui/SubcategoryViews.kt`):
  - `sealed interface ReviewSubcategory { Untouched; ParentOnly; data class Child(id) }`. Untouched lets the proposal's
    own child stand. ParentOnly is an explicit parent-only choice, which suppresses refilling. Child is one active
    child.
  - `@Composable SubcategoryReviewPicker(value, suggested, onChange)`, to put in `TransactionDialog.extraFields`. It reads
    the form's category from `LocalEditorLine` (`EditorLine(budget, categoryId, eligible)`, provided by the dialog
    around `extraFields`). It offers No subcategory plus the category's active children. A `Child` that no longer holds
    shows "Subcategory unavailable".
  - `TransactionDialog(allowSubcategories = false)` keeps the reused form parent-only. A saved line's own child stays
    while its category does.
- **Brief 08:**
  - Desktop `categories.ts`: `subcategoryMatches(b, owner, line, SubcategorySelector)`, `lineCategoryName`,
    `subcategoryPath`, `subcategoryName`, `activeChildren`, `childToSave`, `isolate`.
  - Android `SubcategoryIndex`: `matches(transaction, line, SubcategorySelector)`, `lineName`, `pathText`,
    `displayName`, `activeChildren`, `carries`, `childToSave`, plus top-level `subcategoryPath` and `isolate`.
  - iOS `SubcategoryIndex`: the same names, plus global `subcategoryPath`, `isolate` and `SubcategorySelector`.
  - `BudgetStore.subcategories` caches the index per version.
- **Picker offers:**
  - Desktop `CategoryPicker` prop `subcategories?: {value, eligible, onChange(categoryId, subcategoryId|null)}`.
  - Android `ChildOffer(selected, eligible, pick)`.
  - iOS `ChildOffer(selected:eligible:pick:)`.
- **Desktop `Combobox` options** gain `parent?`, `short?` and `searchDetail?`.
- **Bulk:** `{type:"bulk", operation:"category", value, accountId, subcategoryId?}` (engine unchanged). Android
  `bulkTakesChild(budget, ids)`, iOS `bulkTakesChild(_:_:)`.
- **Engine:** `split_identity::check_loan_lines(before, after)`; `subcategories::restate`, `restate_json`, `strip_json`.

## 4. Shared-file edits

All are small hunks.

- **Rust:**
  - `crates/urbudget-services/src/assistant/proposals.rs` (01's), four hunks:
    - moving to a tracking account clears the child;
    - a category edit restates it;
    - an added schedule strips it;
    - a changed schedule's category restates it.
  - `crates/urbudget-core/src/workflows.rs`: `upsert_transaction_through` calls `check_loan_lines`.
- **Desktop:**
  - `BudgetInspector.tsx` (07's): an import, and one line inserting the manager.
  - `Register.tsx` (shared with 08): the line label callback, `run(..., subcategoryId)`, BulkBar's prop; merge
    resolution of the memo dependencies; a duplicate import removed.
  - `RegisterToolbar.tsx`: BulkBar `subcategories` prop.
  - Shared UI: `ui/Combobox.tsx`, `ui/Pickers.tsx`, `ui/ui.css`.
  - 08's files, for one path helper: `search.ts` (category chip label), `reports/TransactionsDialog.tsx` (lines), and
    `reports/Subcategories.test.tsx` (expects `subcategoryPath(...)`, the same assertions otherwise).
- **Android:**
  - `ui/BudgetSheets.kt` (07's), three hunks:
    - the `children` parameter, delegating in `CategoryPickerSheet`;
    - the `SubcategoriesRow` in `CategorySheet`;
    - the section dispatch in `CategoryEditor`.
  - `res/values/strings.xml`: the `<!-- Brief 03a -->` block at the end. Brief 08's `reports_subcategory_path` was
    removed (English only).
  - `ui/TransactionsScreen.kt` (shared with 08): register chips, `splitName`, `ScheduleLine`, bulk, the dialog. The
    register title's path now goes through `subcategoryPath`.
  - `ReportMath.kt` and `ReportMathTest.kt` (08's): drill lines use `subcategoryPath(category, displayName)`.
  - `PayeeIndex.kt` (03a part 2).
- **iOS:**
  - `Screens/Budget/CategorySheet.swift` (07's), three one-line hunks: the route case, the destination, the section.
  - `Screens/Transactions/TransactionsList.swift` (08's): register chips, bulk child, and the title through
    `subcategoryPath`.
  - `Screens/Reports/ReportModels.swift` and `UrBudgetTests/SubcategoriesTests.swift` (08's): `ReportMath.subcategoryPath`
    removed in favour of the global helper.
  - `Core/BudgetStore.swift`: the cached `subcategories`.
  - `UI/Pickers.swift`.
  - `UrBudget.xcodeproj/project.pbxproj`: four entries each for `SubcategoriesView.swift` and
    `SubcategoryEditingTests.swift`. `project.yml` is unchanged: app and test sources are listed by directory.

## 5. Checks

| Check | Result | Evidence |
| --- | --- | --- |
| A2, A3 balances and reserves | **passed** in the engine; **unexecuted** through client UI models | Rust `a2_a3_a4_match_the_hand_computed_figures` (Food −$15, card reserve $50, the child-only change leaves the figures). Clients show the engine's summary; no client computes these figures, and no screen was driven. |
| A8 rename, archive and restore a child used by a schedule; no new pick of an archived child | **passed** (engine; desktop UI; phones at helper level) | Rust `a8_…`. Desktop: picker test "shows a saved archived child as chosen and archived, never offering it to another line" and manager test "adds … renames, archives and restores". Android `whereAChildCanGoAndWhichAreOffered`, iOS `testWhereAChildCanGoAndWhichAreOffered` (`activeChildren`). Phone managers: **unexecuted** (no GUI). |
| A16 label-only change, split identity after collapse, retry | **passed** on desktop (UI); **passed** at helper level on Android and iOS | Desktop "A16: changing only the child is a change of its own…" and "…a split's remaining line keeps its own on collapse". Android `formsWriteTheChildChosenWithItsCategory` (collapse keeps child and identity). iOS `testLinesCarryTheChildAndAnotherCategoryDropsIt`, `testChoicesCarryTheChild`. |
| A16 resizing | **unexecuted** | The iPhone's `EditorCarry` draft now holds each line's `subcategory` and the choice's `subcategoryId`. Not driven. |
| A20 parent edit of a labeled schedule; label-only edit after restart; proposals | **passed** | Rust `a20_a_label_only_schedule_edit_persists_after_restart_and_posts_once`; `subcategory_proposals.rs` A20. Desktop "A20: a schedule's label-only edit saves the child alone; another category leaves none". |
| Restored iOS schedule draft | **passed** (model) | iOS `testARestoredScheduleDraftKeepsItsChild`: the opening choice, its draft restored, and split lines carry the child. |
| A21 editor side | **partially passed** | Desktop inline and full edits with paths in the register: `subcategoryRegister.test.tsx` and `subcategoryEditors.test.tsx`. Setup edits are not applicable. Report → register → editor → Back is 08's: not run here. No test exercises a definition-only rename while a picker is open (the picker reads the index on every render). |
| A26 client parts: crossed pair refused, stale choice, proposals can't set a label | **passed** | Rust `crossed_and_ineligible_new_pairs_are_refused_everywhere` (engine message), `a26_status_taps_keep_the_fast_path…`, `subcategory_proposals.rs` A26. Client `childToSave` drops crossed pairs on all three (desktop, Android and iOS tests). The stale row with Clear: desktop UI test; **unexecuted** on phones. |
| B04: a manual selection survives a payee edit | **passed** | Desktop "…a child chosen by hand survives a payee edit"; Android `aSavedTransactionOpensWithItsOwnChild`; iOS `testChoicesCarryTheChild`. |
| Bulk categorize with a child | **passed** on desktop (UI); helper level on Android | Desktop "sends the child with its category, only when every entry chosen can take one" and register "bulk categorizing with a child…". Android `bulkOffersChildrenOnlyWhenEveryEntryCanTakeOne`. iOS: compiled, **unexecuted**. |
| L07 in the editors (header allocation → split, split cost → collapse) | **blocked** in the editors (refused) | Rust `reshaping_a_loan_payments_lines_is_refused_until_a_remap_is_reviewed` and `an_editor_cant_reshape_a_loan_payments_lines_and_other_edits_still_save`. See section 8. |
| Phone screens driven through the UI (picker, manager, stale row, bulk) | **unexecuted** | Driving simulators and emulators wasn't allowed. Wiring compiled; the full suites pass. |

## 6. Tests run

| Suite | Command | Result |
| --- | --- | --- |
| Rust, final (after both merges) | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,264 passed, 1 failed: the expected `i18n::tests::every_message_in_the_code_is_translated…` |
| Rust, after the first merge | same | 1,247 passed, the same 1 expected failure |
| Tauri | `CARGO_TARGET_DIR=crates/target cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | passed (one dead-code warning in `updates.rs`, not this brief's) |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | clean |
| Desktop | `npx vitest run` (114 files) | 1,339 passed, 13 failed: the expected `src/i18n/catalog.test.ts` × 13 languages. New: `subcategoryEditors.test.tsx` (23) and `subcategoryRegister.test.tsx` (2) |
| Android | `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 682 run, 681 passed, 1 failed: the expected `StringResourcesTest` (the Android names in the inventory's Wave 2 block, among other briefs' keys). New: `SubcategoryEditingTest` (8) |
| iOS | `xcodebuild … test` on the "UrBudget-03a-w2" iPhone 17 simulator, iOS 27.0 | 484 passed, 0 failed. New: `SubcategoryEditingTests` (8) |

## 7. UI references

None captured: driving the simulators, emulators, browser pane and desktop app was the lead's. What to look at:
- **Pickers:**
  - desktop transaction row and full form: the chevron beside a category, then Arrow Right/Left;
  - Android category sheet: the expand button beside a category;
  - iOS category list: the chevron button.
- **Managers:**
  - desktop budget inspector, "Subcategories" above the notes;
  - Android category sheet, the "Subcategories" row;
  - iOS category sheet, the "Subcategories" section.
- **Paths:** register rows, split chips and the register title; reports' transaction lines (08).

## 8. Outstanding work and dependencies

- **L07 reshape from the editors (05, 06).** `b7d12107` is merged, so `loanReshapePayment`, `editPreview`'s
  `sections.loans` and, since `1c45906d`, 01's review dialogs are on this branch. The editors still refuse, for these
  reasons:
  - The split shape needs a charge component per cost line (interest, fees, escrow, unclassified), plus the generated
    estimates of that period it replaces (`replaces`). The transaction editor doesn't ask for either.
  - Guessing them would double-count an estimated charge, or file interest as unclassified, and change what's owed.
  - The collapse shape is derivable (it needs only a fresh `chargeId`).

  Proposed next step: a loan-payment review sheet (06's loan screens, or a later 03a pass). It would ask for the
  components, call `editPreview` with the `loanReshapePayment` step, show `sections.loans` in 01's review dialog, and
  apply with its `previewKey`. The editors' refusal message would then point there.
- **04:** pass `allowSubcategories = false` to the reused `TransactionDialog` in bank text review, and put
  `SubcategoryReviewPicker` in its `extraFields` (section 3).
- **08:**
  - Desktop has two types named `SubcategorySelector` (`categories.ts`, this brief's; `search.ts`, 08's). The two
    matchers agree on A4, but one should go.
  - 08's `subcategoryBreakdown` rows format a duplicate name as `"{name} ({n})"` in code (desktop
    `reports/subcategoryBreakdown.tsx`, iOS `ReportModels.swift`) rather than through the translatable form. It's a
    name, not a path, and was left alone.
- **01:** the first child adopts schema 3. With 01 wave 2b merged, the upgrade review should appear when a manager
  adds the first child on each client. No test here checks that the manager's create path reaches 01's dialog.
- **Sync conflict texts** ("Food › Coffee") are built by the engine (01's `sync_merge`), not by a client helper, and
  aren't isolated. Left to 01.
- **iOS catalog:** `%lld subcategories` needs plural variations when translated.
- **Phone UI checks** listed in section 5 as unexecuted, for the lead.

## 9. Defects found

- Brief 08's paths were joined with a literal "›" and no isolation on all three clients:
  - desktop `search.ts` chip, `reports/TransactionsDialog.tsx` lines;
  - Android `ReportMath.kt`, register title;
  - iOS `ReportMath.subcategoryPath`, register title.

  Arabic would have run the two names together in the wrong order. Fixed in `e9e91233` by routing them through the
  shared helper, at the coordinator's request.
- iOS: 08's `ReportMath.subcategoryPath` and this brief's `subcategoryPath` produced the same catalog key `%@ › %@` with
  different comments. Resolved by the removal above.
- Merge `1c45906d` left a duplicate `subcategoryIndex` import in desktop `Register.tsx` (TS2300). Fixed in `e9e91233`.
