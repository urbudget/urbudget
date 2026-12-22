# Brief 01 · wave 2b report: protection and upgrade screens on every client

Agent: implementation agent for brief 01, wave 2b (Requests 35, 36 and 50; 38 and 39 for the account dialogs). Base: integration commit `df2768c4`. Brief `01-storage-sync-and-protection.md` steps 3 and 4; plan sections 5 and 8.2.

## 1. Branch and commits

- Branch `worktree-agent-ad3eb7c8a6aa780c3`, worktree `.claude/worktrees/agent-ad3eb7c8a6aa780c3`.
- Commits, oldest first:
  - `c8169c7a` Engine and Tauri: reviewable assistant changes, history commits and checked phone saves.
  - `9ad92bc9` Desktop: edit review, guarded Undo and Redo, F05 setting, lifecycle preview, card payment revision, update-required rows.
  - `f57441f3` iOS (iPhone and iPad): the same.
  - `b6a6594d` Android: the same.
  - `aec83db7` Desktop and `1d5a7a7f` iOS: the F05 help says older apps don't ask first (plan 8.2). Android has it in `b6a6594d`.
  - `1b66c891` Desktop: the old-sync review names “Account & sync”, as the Settings tab does (it said “Sync settings”).
  - The commit that adds this report and the `inventory/01.md` rows follows these.

## 2. Delivered

**The review** (`CONFIRM_UPGRADE:`, `CONFIRM_RECONCILED:`, `STALE_PREVIEW:`). One component per client renders the wave-1 `Review` envelope:
- desktop `EditReview.tsx` (`EditReviewDialog`, a `Modal`);
- iOS `Core/EditReview.swift` (`EditReviewSheet`, shown over the topmost controller by `EditReviewPresenter`);
- Android `EditReview.kt` and `ui/EditReviewDialog.kt` (a `UrSheet`).

What each review shows:
- **First adoption.** Which budget changes, the reasons (`upgrade.reasons`), which releases can edit it afterwards, the mandated sentence in a notice, and **Upgrade this budget** / **Later**.
  - Later saves nothing and leaves the budget at schema 2.
  - The pending change stays: on desktop the draft is kept, on iOS the sheet stays open with it, and on Android the editor draft is retained for recovery.
- **Protocol-1 sync.** When the person is signed in, the protocol isn't 2, and the last sync report lists this budget as syncing, the review explains the account-wide move instead.
  - Its button is **Move to the new sync…**, which opens Account & sync, where the existing move asks for its own consent.
  - Later keeps the budget editable in its old format, and the text says how to finish the move.
- **F05.** The changed entries, each with:
  - payee, and account with its side (outgoing or incoming) for transfers;
  - before and after (date, amount, status), with “Deleted” or “None” where a side is missing.
  - Then each affected account's balance and cleared balance before and after.
  - Buttons: **Save the change** / **Cancel**.
- Unknown `sections` are shown as plain lines.

**Approval loop.** On approval the change is made again with `{previewKey}`. `STALE_PREVIEW:` reviews again and asks again. `CONFLICT:` reloads as any edit does.
- **Desktop** (`useBudget.ts`):
  - `commitReviewed` previews the draft with `edit_preview` and retries with the key.
  - A decline reverts the draft to what's saved, keeps it in the redo stack, and shows no error.
- **iOS** (`BudgetStore.swift`):
  - `BudgetRepository` holds the refused steps (or the Undo/Redo method) with the review from `edit_preview` or `history_peek` on the same revision. `approve(key)` and `release()` then finish or drop them.
  - `BudgetStore.perform` asks for every queued or awaited change.
- **Android:** the same through `BudgetRepository.ReviewNeeded/approve/release`, with `BudgetStorage` gaining approval-aware `edit`/`historyEdit`, `reviewEdit` and `reviewHistory`. `BudgetViewModel.change` asks, and a decline is not an error.

**Guarded Undo/Redo.**
- **Desktop:** `travel` stays immediate unless the before or after budget protects reconciled entries. In that case `guardedTravel`:
  1. peeks with `edit_preview` of the diff;
  2. asks;
  3. moves the stacks only after the commit succeeds (with `history: true`).
  - A refusal or failure moves neither stack. This replaces the pop-before-change path for protected changes.
  - `commit_budget` takes `history`, so a replayed draft skips the subcategory draft check. This is 03a's note: Undo of a line deletion carrying an unknown or crossed child.
- **iOS:** the toast, shake (undo manager), Edit menu, Settings and assistant views' Undo all go through `store.undo()/redo()`, and so through the review. So does the Usuals widget's Undo (`removing`).
- **Android:** the toast, menu and keyboard Undo go through `vm.undo()/redo()`.
- **Assistant:** `assistant_apply_commit` now returns `{review, patch: null, proposal}` instead of a refusal, and `assistant_undo_commit` returns `{review}`. Desktop, iOS and Android show it and call again with `approval`. Declined, the card stays as it was.

**F05 setting.** “Ask before reconciled entries change” in the account form on all three clients:
- desktop `forms.tsx:AccountForm`, iOS `AccountsView.swift:AccountForm`, Android `AccountsReports.kt:AccountDialog`;
- saved as the `setReconciledProtection` workflow action in the same change as the account's other edits;
- on schema 2 the help says turning it on asks to upgrade, and saving does;
- the help says older apps don't ask first.
- This matches the conflict viewers' wording; see section 9.

**Account lifecycle preview.** Before `accountUpdate` closes, reopens or retypes an account, each client reads `accountUpdatePreview` and asks only when it returns lines.
- Covered entry points:
  - desktop: Sidebar close/reopen and AccountForm;
  - iOS: the account menu and AccountForm;
  - Android: the list's close/reopen and AccountDialog.
- Known fields get sentences. Unknown fields (brief 05's) get a generic “Name in words: count” line.

**Card payment revision.** Each client reads `cardPaymentPreview` for the chosen source and sends `revision` with `cardPayment`:
- desktop `CardPayment.tsx`, through the new Tauri `card_payment_preview`;
- iOS `CardPaymentSheet` via `query`, read again after a refusal;
- Android `CardPayment.kt` via `vm.query`.

**Update required.** A library row whose `updateRequired` is set says “Update UrBudget on this device to open this budget. Your other budgets stay available.” and has no Open action. Other budgets open as usual. Files: desktop `BudgetDialogs.tsx`, iOS `LibraryView.swift`, Android `LibraryScreen.kt`.

**`assistant/proposals.rs`**
- A proposal that needs approval becomes a reviewable proposal (above).
- `part()` for split edits now goes through `split_identity::rebuild`: it matches parts to the original lines by category first and then by position, so line identity is kept.

**03a's notes**
- The desktop Undo history flag (above).
- Heavy saves on the phones (`save_approved` heavy branch) use the new `Store::save_checked`, which checks subcategory pairs against the persisted budget before review.

## 3. Contracts published

- **Tauri**
  - `commit_budget(expectedToken, approval?, history?)`: with `history: true` it calls `Store::commit_history`, which skips the draft subcategory check for a history replay.
  - New `card_payment_preview(patch, cardId, fromId?, month?)`, which returns `accounts::CardPaymentPreview` (with `revision`).
- **Runtime**
  - `assistant_apply_commit {threadId, proposalId, approval?}`: on a review error it returns `{…, review, patch: null}` with nothing saved or marked.
  - `assistant_undo_commit {…, expectedToken, approval?}`: on a review error it returns `{review}`, from `history_peek`.
- **Core:** `Store::save_checked(budget, token)`.
- **Desktop**
  - `bridge.commit(token, approval?, history?)` sends `approval` and `history` only when given.
  - `bridge.editPreview(token, patch?)` and `bridge.cardPaymentPreview(...)`.
  - `useBudget` exposes `travelNow(redo)`, returning `"moved" | "declined" | "busy" | "failed"`, and `reviewing`.
  - `EditReview.tsx` exports `ReviewDeclined`, `needsReview`, `protectsReconciled` and `impactLines`.
- **iOS**
  - `BudgetRepository.ReviewNeeded`, `approve(_:)`, `release()`, `commands(_:original:)`.
  - `BudgetStore.review(_:)`, `answerReview` (test hook), `committing(_ commands: [(String, JSON)])`, `accountImpact(_:)`.
  - `EditReview`, `EditReviewPresenter.syncScreen`, `ReviewDeclined`.
- **Android**
  - `BudgetStorage.edit(steps, month, asOf, approval)`, `historyEdit(redo, month, asOf, approval)`, `reviewEdit`, `reviewHistory`.
  - `BudgetRepository.ReviewNeeded`, `approve`, `release`.
  - `BudgetViewModel.review`, `answerReview`, `askReview` (test hook), `approveReview`, `saveAccountChange(protect = …)`.
  - `AssistantController.reviewer`.

## 4. Shared-file edits

- **Rust:**
  - `crates/urbudget-core/src/store.rs`: `replaying`, `commit_history`, `save_checked`;
  - `crates/urbudget-services/src/runtime.rs`: assistant review replies, `needs_review`, heavy save check;
  - `crates/urbudget-services/src/assistant/proposals.rs`: `reparted`;
  - tests in `assistant/mod.rs` and `subcategories/tests.rs`;
  - `desktop/src-tauri/src/lib.rs`.
- **Desktop:** `App.tsx`, `useBudget.ts`, `bridge.ts`, `forms.tsx`, `Sidebar.tsx` (`onSetArchived` may return `Promise<boolean|void>`), `CardPayment.tsx`, `BudgetDialogs.tsx`, `format.ts` (`errorText` strips the new prefixes), `types.ts`, `cloud.css` (appended `.edit-review*`), and the tests `useBudget.test.tsx`, `bridge.test.ts`, `EditReview.test.tsx`.
- **iOS:** `project.pbxproj` (four lines for `EditReview.swift`), `UrBudgetApp.swift`, `BudgetStore.swift`, `AccountsView.swift`, `CardPaymentSheet.swift`, `LibraryView.swift`, `AssistantController.swift`, `UrBudgetTests/EngineEditTests.swift`. No `.xcstrings`.
- **Android:** `BudgetRepository.kt`, `SqliteBudgetStorage.kt`, `BudgetViewModel.kt`, `AssistantController.kt`, `ui/App.kt`, `ui/AccountsReports.kt`, `ui/CardPayment.kt`, `ui/LibraryScreen.kt`, `res/values/strings.xml` (a `<!-- Brief 01 -->` block at the end).

## 5. Checks

Client parts only. Engine behaviour is wave 1's. Visual checks are the lead's.

| Check | Status | Evidence |
| --- | --- | --- |
| F05 (client) | **Passed**, automated | iOS `EditReviewStoreTests.testProtectedChangesAreReviewedFirstAndDeclinedOnesSaveNothing`: the switch asks to upgrade, Later keeps schema 2, approve sets schema 3 and the flag. A reconciled 90 → 112 is reviewed with balance and cleared balance down 22.00; declined it saves nothing, approved it saves. Also desktop `useBudget.test.tsx` “edits and history that need approval” (7) and Android `EditReviewTest` (3). The F05 switch rendering on screen is **unexecuted** (lead's visual checks). |
| X18 | **Passed** for decline, stale and approve on all clients. Redo after a protected Undo is **not separately exercised** on the phones. | Desktop tests: declined Undo moves neither stack; a STALE review asks again; approval moves one entry. iOS test: declined Undo leaves revision, amount and `undoAvailable`, with no error; approved Undo moves once and sets `redoAvailable`. Android `undoIsReviewedAndLaterKeepsBothStacks`. An ordinary edit stays immediate (iOS test, desktop tests). |
| X23 | **Passed** (Later leaves everything unchanged) | iOS: revision and schema unchanged after Later. Android: `revision` unchanged and nothing sent with a key. Desktop: declined draft reverted, no error. |
| X01 | **Partly passed** | Client part: one upgrade prompt on the first F05 switch, and Later keeps schema 2 (iOS test). The two-budget sequence end to end is **unexecuted** on clients; engine part is wave 1. |
| X02 | **Partly passed** | The old-sync rule is unit-tested on iOS (`testTheOldSyncAndAnAccountChangesImpactReadAsSaid`) and Android (`theOldSyncAndAnAccountChangesImpactReadAsSaid`). On desktop the rule (in `App.tsx`) has no unit test, but `EditReview.test.tsx` checks that the review offers the move instead of the upgrade. An offline old client with a second device is **blocked**: it needs two devices and a sync server. |
| L08 | **Unexecuted** on clients | The library rows hide Open for `updateRequired` (code). No newer-format file was opened on a client. Engine isolation is wave 1's tests. |
| L09 | **Unexecuted** on clients beyond the prompt | Adopt-then-undo, restore and second-device download were not run in a client. |

## 6. Tests run

- **Rust:** `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services`, with `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`.
  - 1,193 passed, 1 failed. The failure is the expected `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`; this wave adds no `t!` messages.
  - New tests, all passing:
    - `splitting_an_existing_transaction_keeps_its_line_identity`
    - `a_proposal_that_needs_approval_comes_back_as_its_review_and_applies_with_its_key`
    - `a_native_save_that_changes_heavy_extras_still_checks_subcategory_choices`
    - `the_desktop_undo_of_a_deleted_line_brings_back_its_unknown_or_crossed_child`
- **Tauri:** `cargo check --locked` in `desktop/src-tauri` passed (one existing dead_code warning).
- **Desktop:**
  - `npx tsc --noEmit -p .` passed.
  - `npx vitest run`: 1,248 passed, 13 failed. All 13 failures are the expected `src/i18n/catalog.test.ts` languages.
  - Rerun after `aec83db7`: tsc, plus `accountRules`/`accounts` (47) and `EditReview` (6), all passed.
- **iOS** (simulator `UrBudget-01b`, iOS 27.0, DerivedData `build/dd`):
  - Full suite at `f57441f3`: 455 tests, 0 failures.
  - After `1d5a7a7f` (help text only): rebuilt and reran `EditReviewStoreTests` (2 passed). The full suite was not rerun after that change.
- **Android:** `:app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a`: 653 tests, 1 failed. The failure is the expected `StringResourcesTest.everyStringIsTranslated`, which lists wave 1's keys plus this wave's `review_*`, `account_*` and `library_update_required`. `EditReviewTest` 3/3 passed.
  - On the first run `PageLoadingGuardTest` also failed. My `CardPayment.kt` read the payment revision into a nullable state in a `LaunchedEffect`.
  - The revision is never shown, so I now keep it as a non-null string that's blank until read, and the guard passes. I did not add a guard exception.
- **English keys added:** listed in `inventory/01.md` under “Brief 01 · wave 2b”, 45 rows.

## 7. UI references

From `ui-references.md`:
- **Global style tokens and building blocks**:
  - desktop `forms.tsx:Modal`, theme variables, logical CSS properties in `cloud.css`;
  - iOS `CompactForm`, `Notice`, `LabeledContent`, `Money.format`, `Dates.dayLabel`;
  - Android `UrSheet`, `SheetHeader`, `PrimaryButton`/`SecondaryButton`, `Notice`, `ListCard`, `SwitchRow`, `Tabular`, `Money.format`.
- **19. Sync conflict viewer** (desktop `SyncConflicts.tsx`, iOS `SyncConflictSheet`, Android `SyncConflictDialog`): the review's layout on each client. Before and after per item, one sheet or modal with its actions, and on Android a `UrSheet` with a header and a scrolling column.
- **20. Confirmation and impact dialogs:**
  - The lifecycle questions: desktop App `confirm`/`Modal`, iOS `.confirmationDialog`, Android M3 `AlertDialog`.
  - The review's Later/Cancel and primary buttons follow the same pairs.
- **2. Account form** (desktop `forms.tsx:AccountForm`, iOS `AccountsView.swift:AccountForm`, Android `AccountsReports.kt:AccountDialog`) and **18. Settings rows**: the F05 switch is a checkbox with help on desktop, a `Toggle` with a footer on iOS, and a `SwitchRow` with a subtitle in a `ListCard` on Android.
- **1. Account list / sidebar**: the close/reopen question from the Sidebar, the iOS account menu and Android `AccountsScreen`.
- **3. Card payment sheet**: the revision only; no visible change.
- The library rows have no row in the map; they reuse each library's existing row and subtitle.

Checks reasoned in code, not looked at:
- **Dark mode:** only theme colours (`ur.*`, `urAccent`, CSS variables).
- **RTL:** amounts go through `Money.format`/`money()`, which isolate them left to right, and desktop CSS uses logical properties.
- **Large text:** iOS rows are `LabeledContent` in a scrolling form. The Android sheet and desktop modal scroll.
- **Narrow and wide:**
  - Android `UrSheet` floats on wide windows;
  - the iOS sheet is a standard page sheet on iPad;
  - the desktop modal uses the existing widths.

Brief 10's privacy masking will apply through these same formatters.

## 8. Outstanding work and dependencies

- **Visual checks** by the lead on all three clients: light/dark, narrow/wide, large text, RTL. The review sheet, the F05 switch, the lifecycle questions and the library row.
- **Decline behaviour differs by platform**, following each one's existing editor pattern:
  - iOS sheets stay open and show “Not saved. Your change is still here to try again.”;
  - Android editors close when they queue a change, so after Later the draft is kept for editor recovery and no error is shown;
  - desktop keeps the draft in Redo.
- **Widgets can't show a review.**
  - iOS and Android widget Undo removes an uncleared purchase it just added, which never needs approval.
  - If one ever did, nothing is saved: iOS declines when no window can present, and Android's `UsualPurchases.undo` returns null.
- **iOS `perform` only holds reviews for operations that return nothing.** One that returns a value releases the hold and rethrows. No current operation with a return value can need a review.
- **Brief 05** adds `accountUpdatePreview` fields. Until clients name them, they show as generic lines.
- **Android, close from the list:** the lifecycle question waits for `accountUpdatePreview`. If that read fails, the account closes as before, without asking.
- **Translations:** every key in the inventory block.

## 9. Defects found

- **Name mismatch in wave 1's inventory.** The constraints for `confirm_reconciled` call the F05 setting “Ask before changing reconciled entries”. The switch on all three clients, and the conflict viewers, use “Ask before reconciled entries change”. The wave-1 note should be aligned.
- **Fixed here:** the desktop old-sync review said “Sync settings”, but the Settings tab is “Account & sync”. Fixed in `1b66c891`.
- **Risk, not seen:** `history_peek` returns null when the stack is empty. If a refusal and an empty peek ever coincided, the phones would show an empty review. It can't happen with one writer.
