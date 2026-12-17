# Brief 03, wave 3: subcategories, editors and reports, integration pass (Requests 35 and 51)

## 1. Branch and commits

Branch `worktree-agent-ab194909913c4a930`, worktree `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-ab194909913c4a930`, based on `bad50ec6`. Not pushed. No other branch was merged.

| Commit | What |
| --- | --- |
| `6711c72b` | Sync conflict paths go through each client's isolating path helper (Requests 35 and 51). Engine, desktop, Android and iPhone. |
| `86a180cc` | Phones: a sheet's stale preview is the sheet's to answer, never an edit review (Request 35). One hunk each in brief 01's `BudgetRepository.kt`, `EditReview.swift` and `BudgetStore.swift`. |
| `c1725292` | Desktop: Spending by subcategory in Activity, `keepCategory`, one `SubcategorySelector`, stale rule counts, and the `bankNames.ts` cleanup (Requests 35 and 51). |
| `756e5d2d` | Android: Spending by subcategory in a category's sheet, `keepCategory`, and Over time's pinned month (Requests 35 and 51). |
| `32796c09` | iPhone: the same three, with `SubcategoryJoinTests` (Requests 35 and 51). |
| last commit on the branch | This report and the string inventory (docs only). |

## 2. Delivered

### 1. `keepCategory: true` (03b contract)

Each editor sends the hint on a **new**, single-line, non-transfer entry whose category was cleared by hand. In code terms, provenance is `"manual"` and the category is empty. The engine reads the hint once in `payee_rules::apply_new` and never stores it, so a rule can still rename the payee but no longer fills the category.

**Never sent on:**
- an edit of a saved transaction;
- a category that was never chosen (provenance `none`);
- a suggestion;
- Unassigned;
- a split.

**Desktop:**
- `payeeChoice.ts` has `keepingCleared(t, choice, isNew)` and `withoutHint(t)`.
- The inline row (`TransactionRow.tsx`) and the full form (`forms.tsx`) use `keepingCleared`. The form uses `isNew`, so a draft carried from the inline row counts as new.
- A repeating entry's schedule template is saved with `withoutHint` (`Register.tsx`), so the hint never becomes a stored field of the schedule.

**Android:**
- `PayeeChoices.clearedOnPurpose(choice, isNew)` and `KEEP_CATEGORY` are in `PayeeIndex.kt`.
- Two lines in `TransactionDialog`'s `save`, in the plain `saveTransaction` branch only (see section 4).

**iPhone:**
- `PayeeChoices.clearedOnPurpose(_:isNew:)` and `keepCategory` are in `PayeeIndex.swift`.
- Two lines in `TransactionEditor.swift`'s save, in the plain `saveTransaction` branch only.

### 2. One desktop `SubcategorySelector`

There is one type now, in `categories.ts`: `{mode: "none"} | {mode: "id", id}`. It comes with `selectorHolds`, `lineChild` and `subcategoryMatches`.

- `search.ts` re-exports the type, and its own definition is gone.
- `reports/TransactionsDialog.tsx`, `reports/shared.tsx`, `reports/subcategoryBreakdown.tsx` and `Register.tsx` import it from `categories.ts`.
- The A4 cases in `subcategoryEditors.test.tsx` still pass. They convert the fixture's brief form (`detail: plain|child|all`) to the short form.

### 3. Activity by child on the Budget page (all three clients)

The read is 08's `subcategoryBreakdown` for the **budget month**, every eligible account (`accountIds: []`), every category (`categoryIds: []`), with `parentCategoryId` set to the category. No report exclusions apply.

It is shown for an ordinary category with subcategories (`SubcategoryChoice.has`, desktop `hasDetail`). It is never shown for a credit card payment category, a category that can't have children, or a category with none.

**What stays the same:**
- The original Activity total and its lines (desktop popover) or row (phones).

**What is new:**
- A **Spending** row with the breakdown's total, then a row per child (archived ones marked) and No subcategory. The amounts use each client's privacy helper (`money()` / `Money.format`).
- No available, assigned or progress figure per child.

**Excluded movement:**
- `excluded = Activity + Spending`. Activity is negative for spending; Spending is positive.
- When this is non-zero and the read is current, a note says "Activity also counts {amount} moved to or from investments, which Spending leaves out."
- The engine's Spending visitor differs from the budget's Activity only by `Part::Invested` (investment transfers) and opening-balance lines. A categorized opening line is not a case the budget produces, so the note names investments.

**View in register** keeps the selection:
- **Desktop** (`ActivityPopover.tsx`, `BudgetPage.tsx`, `budget.css`):
  - The rows are chosen like tabs (`aria-pressed`), and choosing one again goes back to all of them.
  - **View in register** opens the register on the category for the month with that `subcategory` selector (`RegisterFilter.subcategory`, `fromInitial` sets the term's detail).
  - If the chosen row disappears after a refresh, the selection falls back to all.
- **Android** (`BudgetSheets.kt` `ActivityByChild`, model `ReportMath.kt` `ActivitySpending` / `activitySpending` / `activitySpendingRequest`):
  - A card below the sheet's first card, loaded with `rememberPage(vm, "category:spending", …)`.
  - Each row opens the register on `RegisterTarget(category, from, through, subcategory = choice)`. The register's own filter keeps the choice.
  - Spending opens the register with all of the category's lines.
- **iPhone** (`CategorySheet.swift` `ActivitySpendingSection`, model `ReportModels.swift` `ActivitySpending`):
  - A section after the first one, loaded with `.loadPage("category.spending", …)` and `.heldStill`.
  - Rows open `RegisterTarget(category:from:through:subcategory:)` with the choice's key. The note is the section footer.

The phones open the register from the row itself (a tap is the choice). The desktop's popover chooses first and then opens with View in register, because its foot already has that button.

### 4. Phone pinned-month category detail from Over time

This matches desktop `reports/Spending.tsx:OverTime`:
- The pinned month's categories are listed largest first, zero rows left out.
- Each row shows its group, and the month's share unless a refund makes the month signed. A refund row gets the positive tone.
- Each row opens a drill for that category from the first to the last day of the month.

**Android:**
- `overTimeMonthCategories` and `OverTimeView.monthCategories` (`ReportMath.kt`).
- A "Spending by category" card under Over time's month list when a month is pinned (`ReportViews.kt` `overTimeBody`).
- `drillMonths(target)` and `ReportKey.within(target)` (`ReportsScreen.kt`) make the drill read that month alone: its lines, breakdown, export and register range.
- The pinned target's dates already persist in `DrillSaver` (`dayFrom` / `dayTo`).

**iPhone:**
- The same in `ReportModels.swift` (`overTimeMonthCategories`, `drillMonths`) and `ReportBodies.swift` (`ReportOverTimeBody` now takes `actions`).
- `ReportsView.swift` `drillRequest` narrows the months.

### 5. Sync conflict paths

- **Engine:** `sync_merge.rs` `Names::path` now returns the category name alone, or `{"type":"categoryPath","category":…,"subcategory":…}`. The child keeps its "(n)" ordinal and "(archived)" marker, or reads "Subcategory unavailable". Ready to Assign and No category stay plain strings.
- **Desktop** (`SyncConflicts.tsx`): `categoryName(v)` sends a path through `subcategoryPath` for money lines and shown values.
- **Android** (`CloudScreen.kt`): `conflictCategory(value)` does the same for `describeSyncConflict` and money lines.
- **iPhone** (`AccountSyncView.swift`): `conflictCategory(_:)` does the same for `describe` and money lines.
- **Not done:** `import_sync.rs:116` still joins " › " itself. That is an import surface; see section 8.

### 6. Tests that join the pieces

**(a) The first subcategory from a manager reaches 01's upgrade review:**
- **Desktop** (`useBudget.test.tsx`):
  - Later keeps the typed name and saves nothing.
  - Approve commits with the review's key.
- **Android** (`SubcategoryJoinTest`): the manager's `workflow` / `createSubcategory` is refused with `CONFIRM_UPGRADE:`, becomes `ReviewNeeded` and is approved with its key.
- **iPhone** (`SubcategoryJoinTests`, real engine and store):
  - Later saves nothing and keeps the old format.
  - Approve adds the child.

**(b) 03b's actions with a stale preview key: no edit review, each sheet gets its own re-read and message.**

**Fixed:** the phones treated any `STALE_PREVIEW:` as a review. A keyless stale result reached the sheets only after the review machinery had re-run the edit (commit `86a180cc`). Now `STALE_PREVIEW:` asks for a review only when the edit was sent with a review's key.

**Desktop** was already safe, because 03b's actions throw inside `transform`'s work before the commit.
- `useBudget.test.tsx` runs the three stale messages:
  - `transform` rejects with the code;
  - `editPreview` is never called;
  - `reviewing` stays null.

**Re-reads:**
- Money back and category delete already re-read on stale results on every client (03b).
- The rule count did not:
  - Desktop `PayeesPage.tsx` (`useRulePreview` returns a re-read; `useReapply` calls it on `STALE_PREVIEW`).
  - Android `PayeeScreen.kt`: the page's apply calls `page.retry()`. The rule editor's Save & apply now stays open until saved, shows the engine's words and bumps the preview key.
  - iPhone `PayeesView.swift`: the page's apply bumps the `payees.rules` attempt. The rule editor's Save & apply bumps the preview key (`PayeeRuleKey.asked`).

**Tests of the stale paths:**
- **Android:** `SubcategoryJoinTest` refuses all three actions with their real messages. No review is read and the code reaches the sheet. With a review's key, it is a review again.
- **iPhone:** `SubcategoryJoinTests` uses the real engine: reimburse, `deleteCategory` and `savePayeeRule` with `apply`, each with key "old".
  - Each is refused with `STALE_PREVIEW:`.
  - `answerReview` is never called and the revision is unchanged.
  - The readable text has no code.
- **Desktop:** `PayeesPage.test.tsx` checks that a stale count is read again, said in the engine's words, and never reviewed.

### 7. A10 and A14 paths, A2/A3 through the UI models, A21 on the phones

**Desktop** (`subcategoryEditors.test.tsx`, "A10 on the desktop's editors"):
- Clear leaves no child.
- Change parent drops the old child.
- Hiding the parent keeps every line's pair and path, and an edit of a hidden parent's line keeps its child.

**Android** (`SubcategoryJoinTest`):
- **A2 and A3** go through `buildBudgetModel` with the engine's expected figures:
  - Food's available, status (`positive` / `credit`) and indicator, and the card payment's available.
  - No child rows.
  - Only the parent warns.
  - Relabelling the child leaves the row identical.
- **A10:** clear and change parent through `singleLine` and `SubcategoryIndex.childToSave`, with no crossed pair.
- **A14:** hiding keeps transactions, definitions, `lineName` and `childToSave`.
- **A21:**
  - The register filter by child and dates; other dates give a new set.
  - A definition-only rename keeps the choice by id and shows the new name.

**iPhone** (`SubcategoryJoinTests`):
- **A2 and A3** from the real engine's `calculate`: the figures match the shared expected file, and `CategoryStatus` gives the right status and indicator. Relabelling only the child gives an identical Food summary.
- **A10, A14 and A21** are covered as on Android, with `RegisterIndex`, `SubcategoryIndex` and `SubcategoryChoice.current`.

### 8. Cleanup

- `bankNames.ts` no longer has `reapplied` / `ruleChanges` (and the `leftUnassigned` import), or their three mirror tests.
- `PayeesPage.test.tsx` and `useLearnPayee.test.tsx` mocked the engine with them. They now use a test-only stand-in, `payeeRules.fixture.ts`.
- The unused Android string `category_delete_confirm_required` is left as asked.

## 3. Contracts published

- **Sync conflict summary:**
  - The `category` of a money line, and a conflict's plan value, is either a string (category, Ready to Assign, No category) or `{"type":"categoryPath","category":string,"subcategory":string}`.
  - The subcategory string already carries its ordinal and archived marker.
  - Clients must join it with their isolating `subcategoryPath`.
- **`STALE_PREVIEW:`** is an edit review only when the edit carried a review's approval key. Without one it is the sheet's own preview, and the sheet re-reads. This is now true on all three clients.
- **Desktop `SubcategorySelector`** has one shape, from `categories.ts`: `{mode:"none"} | {mode:"id", id}`. Undefined means all.
- **Activity by child read:**
  - `subcategoryBreakdown {from: month, to: month, accountIds: [], categoryIds: [], parentCategoryId}`.
  - `excluded = activity + total`.
  - Android `activitySpending`, iPhone `ReportMath.activitySpending`, desktop `activityRequest`.
- **Pinned-month drill:** a `category` drill target with both `from` and `to` reads the months of those dates (`drillMonths`). Other drills read the report's months.

## 4. Shared-file edits

Small listed hunks outside this brief's own files:

- `crates/urbudget-core/src/sync_merge.rs` (01): `Names::path` returns a `Value`; the money-line literals are wrapped in `json!`.
- `crates/urbudget-core/src/sync_merge/feature_tests.rs` (01): three assertions expect the path object.
- `android/.../BudgetRepository.kt` (01): `needsReview(keySent)`, with `approve` passing `true`.
- `ios/UrBudget/Core/EditReview.swift` (01): `needsReview(_:keySent:)`.
- `ios/UrBudget/Core/BudgetStore.swift` (01): `approve` passes `keySent: true`.
- `android/.../ui/CloudScreen.kt` and `ios/.../Sync/AccountSyncView.swift` (01's conflict viewers): `conflictCategory`.
- `android/.../ui/TransactionsScreen.kt`, **outside `extraFields`**: two lines in `TransactionDialog`'s `save`, in the `else` branch before `vm.saveTransaction`:
  ```kotlin
  // A new entry's category cleared on purpose stays cleared: no payee rule fills it in (brief 03b).
  if (needsCategory && !splitMode && PayeeChoices.clearedOnPurpose(final, fresh)) record.put(PayeeChoices.KEEP_CATEGORY, true)
  ```
- `ios/.../Transactions/TransactionEditor.swift`: the same two lines before `store.saveTransaction`.
- `ios/UrBudget.xcodeproj/project.pbxproj`: four entries for `SubcategoryJoinTests.swift`, beside `SubcategoryEditingTests.swift`.
- `android/app/src/main/res/values/strings.xml`: a `<!-- Brief 03 wave 3 -->` block at the end with two strings.

No import screen, `TransactionDialog.extraFields` or bank-text row was touched. No `*.xcstrings` change is committed.

## 5. Checks

| Check | Status | Evidence |
| --- | --- | --- |
| A2 | Client UI models executed (unit) | **Android:** `SubcategoryJoinTest.a2AndA3ReadOnTheBudgetAsTheParentsFiguresOnly` (`buildBudgetModel` with the expected figures). **iPhone:** `testA2AndA3ReadOnTheBudgetAsTheParentsFiguresOnly` (real `calculate` plus `CategoryStatus`). **Desktop:** brief 03a's existing tests. Visual check: lead. |
| A3 | Client UI models executed (unit) | Same tests: Food −15.00, credit overspending 15.00, card reserve 50.00, only the parent warns. Next month's Unassigned (cash coffee) stays with the engine's test. |
| A10 | Clear, change parent and hide executed on all three clients (unit) | **Desktop:** "A10 on the desktop's editors". **Android:** `a10ClearAndAnotherParentLeaveNoChildBehind`, `a14HidingTheParentKeepsEveryLinesPairAndPath`. **iPhone:** `testA10…`, `testA14…`. Delete with replacement and undo was 03b's (Rust). |
| A14 | Hiding re-tested (unit, all three clients) | As above. The setup and unused-delete parts were 03b's. |
| A21 | Phone parts executed (unit) | Register scope by child and dates, a recomputed filter, and a definition-only rename leaving no stale choice (Android `a21…`, iPhone `testA21…`). Report → register → editor → Back on devices is not executed. |
| X11 (phones) | Partly executed | The pinned month leads to the category drill for that month and to the register with the child (unit: Android `ReportMathTest.aPinnedMonthOnOverTime…`, iPhone `ReportsTests.testAPinnedMonthOnOverTime…`, plus `drillMonths`). Android state restoration keeps the target's dates through `DrillSaver`, but restoration was not run. Device and tablet Back paths are not executed. |
| A5 (client parts) | Stale part executed | A stale money-back confirmation is refused with its code and never reviewed (desktop, Android, iPhone real engine). The sheets' re-read was already in 03b. Legacy Choose, markers, cancel, undo and redo on screens are not executed. |
| A28 (client parts) | Stale part executed | A stale category delete or conversion key is refused without a review on all three clients, and each delete sheet re-reads (03b). Cancel, redo and sync on screens are not executed. |

## 6. Tests run

All runs are from this worktree after the last code change unless noted.

| Suite | Command | Result |
| --- | --- | --- |
| **Rust** | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | **1,325 passed**, 1 failed, 3 ignored. The one failure is the expected `i18n::tests::every_message_in_the_code_is_translated…`. No new Rust message was added. Base: 1,325 passed. Same count, because existing sync tests were updated rather than added. |
| **Rust, focused** | `cargo test -p urbudget-core --lib sync_merge` | 50 passed |
| **Tauri** | `cd desktop/src-tauri && cargo check --locked` | Finished. One existing dead-code warning (`StoreInstallStatus`, `src/updates.rs`), not from this work. |
| **Desktop types** | `npx tsc --noEmit -p tsconfig.json` | Clean |
| **Desktop** | `npx vitest run` | **1,365 passed**, 13 failed (116 files). The 13 are the expected `src/i18n/catalog.test.ts` languages. Base: 1,355 passed. After this run, one class name was dropped from a Spending row (refunds drawn neutral), and `src/BudgetPage.test.tsx` was re-run: 24 passed. |
| **Android** | `JAVA_HOME=/opt/homebrew/opt/openjdk@21 … bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | **701 run**, 1 failed: the expected `StringResourcesTest`, which lists `activity_spending_by_subcategory` and `activity_spending_excluded` among the missing translations. Base: 692 run. New: `SubcategoryJoinTest` (8) and `ReportMathTest.aPinnedMonthOnOverTimeListsItsCategoriesEachOpeningThatMonth` (1). |
| **iPhone** | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<UrBudget-03w3, iPhone 17> -derivedDataPath build/dd … test` | **503 executed, 0 failures.** Base: 492 passed. New: `SubcategoryJoinTests` (10) and `ReportsTests.testAPinnedMonthOnOverTimeListsItsCategoriesEachOpeningThatMonth` (1). |

New string keys, for the expected failures:
- **Desktop:** "Spending by subcategory" and "Activity also counts {amount} moved to or from investments, which Spending leaves out." The catalog test also lists "Couldn't work out the subcategories." and "Archived" at their new `ActivityPopover.tsx` lines. Those are existing 03a/08 keys that are still untranslated.
- **Android:** `activity_spending_by_subcategory` and `activity_spending_excluded`.
- **iPhone (source text):** "Spending by subcategory" and "Activity also counts \(amount) moved to or from investments, which Spending leaves out."
- All are listed in `inventory/03-wave3.md`.

## 7. UI references

Consulted `ui-references.md`:
- **Budget, category inspector and Activity popover** (desktop `ActivityPopover.tsx`, `desktop/activity-popover.png`).
- **The phones' category sheets** (`ios/category-sheet-*.png`, `android/category-sheet-*.png`).
- **Spending report and drill rows** (`ios/report-spending-drill.png`).

Each surface keeps its container and components:
- **Desktop:** the popover's own rows, plus `.activity-spending*` styles in `budget.css` that follow the existing activity rows.
- **iPhone:** a `Section` with header and footer, the same row shape as the report drill's choice rows, `ProgressRow`, `FormErrorView`.
- **Android:** `ListCard` / `ListRow`, `PageError`, `DelayedSpinner`, `heldBack`, and the report's `card` / `FigureRowView` / `PanelTitle` for Over time.

No new component types. No screenshots were taken: no simulator, emulator, browser pane or desktop app was driven.

## 8. Outstanding work and dependencies

**Visual and device checks for the lead:**
- **Activity by child:**
  - Desktop popover: light, dark, Arabic and masked amounts; the selection, then View in register.
  - iPhone and Android category sheets: the Spending section and card, and the investments note on a budget with an investment transfer in a category.
- **Over time's pinned month** on both phones, its drill reading only that month, and Back from the register.
- **The phones' rule editor** after a stale apply: it stays open with the engine's message and a fresh count.
- **The conflict viewer** with right-to-left and mixed subcategory names on all three clients.

**Not executed:**
- X11 and A21 on devices, including Android state restoration of a pinned-month drill.
- A5 legacy Choose, markers, cancel, undo and redo on screens.
- A28 cancel, redo and sync on screens.

**Imports (agent 04):** `crates/urbudget-core/src/import_sync.rs:116` still builds "Category › Child" itself. If that text reaches a screen, it should get the same structured path and client helper.

**Schedules:** `keepCategory` is not kept in a repeating entry's template (desktop `withoutHint`; the phones never put it there). Whether a later occurrence posted from that schedule can be filled by a rule depends on the occurrence path (brief 05). The first entry saved with the form honours the hint.

**Android:** `category_delete_confirm_required` is still unused. It is left as asked; remove it with the Gemini pass.

**Translations:** Gemini needs the new strings in `inventory/03-wave3.md`.

## 9. Defects found

1. **Phones: a 03b stale refusal was treated as an edit review** (Android `Throwable.needsReview`, iPhone `EditReview.needsReview`).
   - A keyless `STALE_PREVIEW:` from money back, a category delete or a rule apply made the repository hold the edit and read a review.
   - The sheet only got the error because `reviewEdit` re-ran the same steps and threw again.
   - **Fixed** in `86a180cc`: only an edit sent with a review's key is reviewed again on `STALE_PREVIEW:`.
2. **The phones' rule editor and the Payees pages had no re-read after a stale apply.** The Android rule editor also closed at once, so a refused Save & apply lost what was typed.
   - **Fixed** in `756e5d2d` (Android) and `32796c09` (iPhone).
   - Desktop `PayeesPage` had the same gap for its count; **fixed** in `c1725292`.
3. **The sync conflict paths were joined in the engine** ("Food › Coffee"), so a right-to-left name could reorder the path on every client.
   - **Fixed** in `6711c72b` with the structured path and each client's isolating helper.
