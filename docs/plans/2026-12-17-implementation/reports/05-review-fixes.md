# 05 · Review 3 fixes (A3-3, A3-4) · report

## 1. Branch and commits

Branch `worktree-agent-a954098f089977edb`, worktree `.claude/worktrees/agent-a954098f089977edb`.
- Based on `1253d9bc` (fast-forward), then merged the review commit `0732fa92` (merge `106ad785`). That merge brought in `loan_writes/tests/review_area3.rs` and `reviews/area3-loans.md`.
- Nothing was pushed or merged elsewhere.

| Commit | Summary |
| --- | --- |
| `dd2ee5ce` | L11 benchmark: a 100-row bank import is timed as well. Test-only; it supplies the before/after numbers in section 6. |
| `2570f6fc` | A3-4: a duplicate keeps no loan match, charge or occurrence. |
| `3b33a5b0` | A3-3: every write checks loan records against the saved cents. Includes the new tests and the inventory row. |
| (this commit) | This report. |

## 2. A3-3 (critical): an edit could change a matched payment's cents

**Cause.**
- `loan_records::validate_write` ran only in the twelve typed loan writes (`loan_writes::finish`) and in category replacement. A sync merge runs its own `validate_merge`.
- Everything else saved loan evidence unchecked:
  - a transaction save (`workflows::upsert_transaction_through`);
  - every other engine method and patch step;
  - the store's edits and checked saves;
  - the desktop draft;
  - a YNAB refresh.
- `split_identity::check_loan_lines` only stops reshaping, and lets amount edits through by design.
- So the editors, which keep `extra`, saved a 450.00 match on a 300.00 transfer. `inspect` then reported `AllocationSum`, and January read Covered.

The doc at the top of `loan_records.rs` said brief 01 called the check "at the command, patch, import, restore and merge boundaries". Apart from merge, none of those calls existed.

**Decision: refuse.**
- `loan-records.md` "Ownership" says to reject "any disagreement with the saved cents", and to do it in the shared Rust writer.
- Plan 9.5 "Evidence and edits" says: when an exception would change meaning, "Require an explicit reassignment or removal, or cancel without changes."
- No client offers a reassignment on an amount edit yet, so the engine cancels with a message of its own (new English, inventory `05.md`): "This loan payment is matched to its loan's plan, so its amount can't change on its own. Keep its amount, or delete it and record the payment again."
- Only `AllocationSum` on a transaction gets this message. Other transaction issues keep the existing "The transaction on {date} has invalid loan payment details."

**Fix.**
- **`loan_records.rs`:**
  - `Baseline::of(&before)` and `.check(&after)` are `validate_write`'s check for a writer that changes its budget in place, so no budget is cloned. `validate_write` now uses it, with the same results.
  - The new message.
  - The module doc lists every writer.
- **The engine:**
  - `workflows::upsert_transaction_through` takes a baseline first and checks at the end. That covers `saveTransaction`, the desktop register's `upsert_transaction`, and anything else that saves through it.
  - `commands::apply` checks every changing method except `saveTransaction` (already checked in the upsert) and `loan_writes::METHODS` (each ends in `finish`, which runs `validate_write`). That includes `applyPatch`, `bankApply`, `smsBatchApply`, `workflow`, `reimburse`, `applySchedules` and the account methods.
  - `commands::apply_steps` checks each patch step against the budget before that step.
- **The store** (one line each):
  - `change_draft`: every desktop engine command, refused before the draft takes it.
  - `commit_inner` for the window's draft: an edit made in the window alone, refused at commit.
  - `commit_edit`: `edit`, `edit_steps`, `edit_whole`, `edit_patch`. These are the phones' edits, saves of whole budgets (SimpleFIN, the assistant, IBKR), and Undo and Redo as patches.
  - `save_reviewed_inner`: `save_checked`, `save_reviewed`.
  - The status fast path is left out. It changes only `status` on a row that isn't a transfer, and no loan rule reads `status`. That keeps the status tap at about 0.5 ms.
- **YNAB refresh (`ynab_capture.rs`):** `validate_write(local, merged)` runs after the merge, before the save, and after a conflict review.
  - This matters because `import_sync::merge_review` takes YNAB's new cents and keeps the match added here.
  - The new YNAB test shows that combination: `AllocationSum`.

**Paths left as they were, and why:**
- `Store::save` / `save_at` stay trusted, as before. Their callers are:
  - a new budget, Fresh Start and a recovered copy, which are whole new budgets;
  - `restore_backup`;
  - sync's `save_synced`, whose merge runs `validate_merge`.
- Refusing a restore would leave someone unable to get their backup back. Repair of restored damage belongs in the 9.6 repair review (section 7).

**What each client does with the refusal.** The edit is never lost:
- **Desktop:**
  - The register's row editor (`TransactionRow.tsx`) and the transaction dialog (`forms.tsx`) save through `Register.saveTransaction` → `api.upsertTransaction` → Tauri `upsert_transaction` → `Store::change_draft`. That call now fails.
  - Both editors catch it and show `errorText(e)` inline. They stay open with the person's entries.
  - An edit made in the window's own draft (immer `edit`) is refused at commit. `useBudget.flush` shows the message as the save error and keeps the draft, so the person can correct it or press Undo.
- **iOS:**
  - `TransactionEditor` saves through `BudgetStore.saveTransaction` → `committing("saveTransaction")` → the runtime's `edit_budget`, which now fails.
  - `attempt($error, saving:)` keeps the sheet open with `BudgetStore.readable(error)`.
- **Android:**
  - The editor in `ui/TransactionsScreen.kt` calls `vm.saveTransaction(record, guard, saved)`.
  - `saved`, which closes the editor, runs only on success.
  - The failure sets `state.error` (the banner, through `EngineCodes::readable`) and counts as an operation failure, so the editor keeps its draft. Retry is offered, because the message has no engine code.
- Neither phone writes a transaction record itself: their `upsert` calls are only for accounts, categories and schedules. Both go through `saveTransaction`.
- None of the three offers the reassignment yet (section 7).

**Tests.**
- `review_area3::a3_3_editing_a_matched_payments_amount_keeps_its_allocation_equal_to_the_cash` passes. The save is refused, which the test accepts.
- New in `crates/urbudget-core/tests/loan_write_paths.rs`:
  - `every_engine_path_refuses_new_cents_on_a_matched_payment` covers `saveTransaction`, `workflows::upsert_transaction`, `applyPatch`, a patch step, and a patch step after a memo step. It also checks that a memo-only save still works.
  - `every_store_save_refuses_it_and_keeps_what_was_saved` covers `edit_steps`, `edit_whole`, `edit_patch`, `save_checked` and `change_draft`, plus `replace_draft` followed by `commit`. After each, the token and the saved amount are unchanged. A refused commit keeps the window's draft.
  - `a_sync_merge_cannot_combine_one_sides_cents_with_the_others_match`: one side changes the payment to 300.00 with its match, the other rematches the 450.00 as principal-only. The merge asks one question, `transaction/jan/amount`, and either answer gives a budget that `inspect` accepts.
  - `a_ynab_refresh_cannot_change_the_cents_of_a_payment_matched_here`: `merge_review` alone produces `AllocationSum`, and the check the refresh now runs refuses it with the new message.
- New in `crates/urbudget-services/tests/loan_write_paths.rs`:
  - `the_phones_saves_refuse_new_cents_on_a_matched_payment` covers `edit_budget` with `saveTransaction`, an `edit_budget` patch step, `save_budget` and `native_apply_patch`. Nothing is saved, and Undo still takes back the last real change (the payment).
- Changed: `subcategories::tests::an_editor_cant_reshape_a_loan_payments_lines_and_other_edits_still_save`.
  - Its payment was allocated to an account with no loan terms, which is itself invalid evidence (`AllocationLoan`).
  - That damage was already there, and the tolerance key is the whole transaction, so the memo edit the test expects to save was refused.
  - The fixture now gives the account loan terms. The assertions are unchanged.

## 3. A3-4 (major): a duplicate kept the match

**Cause.**
- Bulk `duplicate` (`workflows.rs`) took the line links off a copy (`split_identity::forget`) and the header's `scheduleId`.
- It kept the header's `loanAllocations`, `loanCharge`, `loanInterest` and `scheduledDate`.
- So a copied January payment still paid January, and a copied generated charge kept its `generated` charge under a `copy-` ID.

**Fix.**
- Plan 9.6 says: "Strip match and occurrence metadata from duplicates."
- `split_identity::MATCH_LINKS` names those five header keys, and `forget_match` takes them off. `duplicate` uses it in place of the single `scheduleId` removal.

**Clients.** All three duplicate through this engine action, so no client change is needed:
- desktop `Register.tsx` `run("duplicate")` → `api.action({type: "bulk", operation: "duplicate"})`;
- iOS `TransactionsList.swift` `bulk(…, "duplicate")` and the selection menu → `store.workflow`;
- Android `TransactionsScreen.kt` bulk action `"duplicate"` → the engine workflow.

None copies the JSON itself.

**Tests.**
- `review_area3::a3_4_a_duplicated_loan_payment_keeps_no_match` passes. The copy, moved to February, saves as an ordinary transfer.
- New: `a_copy_of_a_loan_charge_or_a_scheduled_entry_keeps_no_match` duplicates a generated interest charge, a scheduled occurrence and the matched payment together. None of the five keys is copied, and `inspect` accepts the result.

## 4. Shared-file edits

- **`commands.rs` (01):**
  - a baseline in `apply` (skipped for `saveTransaction` and `loan_writes::METHODS`), checked after `domain::validate`;
  - a baseline in each `apply_steps` patch step.
- **`store.rs` (01):** four one-line calls:
  - `change_draft` (`Baseline` around the engine function);
  - `commit_inner`'s draft branch;
  - `commit_edit`;
  - `save_reviewed_inner`.

  No sync path is touched.
- **`workflows.rs` (03a):**
  - two lines in `upsert_transaction_through`;
  - `duplicate` calls `forget_match`.
- **`split_identity.rs` (03a):** `MATCH_LINKS` and `forget_match`.
- **`ynab_capture.rs` (01/04):** two `validate_write` calls.
- **`subcategories/tests.rs` (03a):** the fixture's loan terms (section 2).
- **`desktop/src-tauri/tests/performance.rs` (QA tooling):** the import timing in L11.
- **Not touched:** `loan_writes.rs` and anything in `sync_merge/`.

## 5. Tests run

All Rust runs used `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`.

| Command | Result |
| --- | --- |
| `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` (from `crates/`) | Core lib: 958 passed, 9 failed, 2 ignored. Core integration: 67 passed, 1 ignored (62 + 5 new in `loan_write_paths`). Services lib: 333 passed. Services integration: 17 passed (16 + 1 new). |
| QA invariant harness: `test_support::invariant` in the core lib run | 6 passed. |
| `npx tsc --noEmit -p tsconfig.json` (from `desktop/`) | Clean. |
| `npx vitest run` (from `desktop/`) | 1373 passed, 13 failed (expected; see below). |
| `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --test performance -- --ignored --test-threads=1 --nocapture l11` | Passed, once before and twice after the fix (section 6). Those builds compiled the Tauri library with the change. |
| Android `:app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (from `android/`; the build ran `buildRustEngine` with the change) | 713 tests, 712 passed, 1 failed (expected). |
| iOS `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget … test` on a simulator I created (`UrBudget-review3-fixes`, iPhone 17, iOS 27.0) and then deleted; the build compiled the Rust engine with the change | 519 tests, 0 failures, `TEST SUCCEEDED`. |

**Expected failures:**
- Core lib, 9 in all:
  - the eight other review-3 tests, which other briefs fix: `a3_1`, `a3_1b`, `a3_2`, `a3_5`, `a3_6`, `a3_7`, `a3_8`, `a3_9`;
  - `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`, which now also lists the new message.
- Desktop: `catalog.test.ts` × 13.
- Android: `StringResourcesTest > everyStringIsTranslated`.

**Before the fix:**
- All ten review-3 tests failed.
- No test that passed before fails now. The one test that broke during the work was the subcategory fixture, fixed as described in section 2.

**Not run:**
- `cargo check` on the Tauri crate, and the Tauri `performance` tests that run by default (`generated_budgets_keep_the_accounting_invariant` and the two fixture tests). The coordinator asked for the 10 GB Tauri target to be deleted for disk space after the L11 runs, and the lead runs the desktop suites at integration.
- No file under `desktop/src-tauri/src` changed.

## 6. Performance (L11: 50,611 transactions, 5 loans, debug build)

| Run | Load average | Month navigation (worst median) | Register edit (median) | 100-row bank import (median) |
| --- | --- | --- | --- | --- |
| Before the fix | quiet (fixture built in 22 s) | 70.9 ms | 179.5 ms | 270.3 ms |
| After, run 1 | heavy, other agents building | 174.5 ms | 1240.5 ms | 773.1 ms |
| After, run 2 | 115–160 | 79.7 ms | 677.8 ms | 1442.3 ms |

The edit and import timings write to SQLite. Under this machine's load they varied by up to 2× between two identical runs, so the after numbers mostly measure the disk contention.

**The work the fix adds,** measured directly on the same L11 budget:
- `loan_records::inspect` takes 7.3 ms (median of 5). Only 55 of the 50,611 transactions carry loan evidence; the rest return at the first key lookup.
- A register edit runs it four times: before and after in the upsert, and before and after in `commit_edit`. A `bankApply` import also runs it four times: in `commands::apply` and in `commit_edit`.
- So the check costs about 30 ms of CPU per edit or import, against 180 ms and 270 ms on a quiet machine.
- Every run stayed well within L11's bounds: 5,000 ms for a register edit, 10,000 ms for an import.
- The status tap, which skips the check, stayed at 0.45–0.71 ms.

The lead may want to rerun L11 on a quiet machine at integration, for a clean after number.

## 7. Outstanding work and dependencies

- **06, client screens:**
  - Plan 9.5 asks for a preview with an explicit reassignment or removal when an edit changes a matched payment's amount, date or account.
  - Today every client shows the refusal and keeps the edit. The way forward is "Delete it and record the payment again".
  - The editors could also say up front that a matched payment's amount is tied to its match.
- **01, storage and sync:**
  - `validate_merge` tolerates an issue that either side already had, so damage that arrives inside the cloud version is accepted. Examples: a device that saved it before this fix, or a restored backup.
  - Only a combination the merge itself makes is refused (my sync test).
  - Consider tolerating only issues in the base or the local version, or sending incoming damage to the 9.6 repair review.
- **01/04, YNAB refresh:**
  - `import_sync::merge_review` doesn't treat a loan payment's cents and its match as one unit, as `sync_merge`'s `LOAN_TRANSACTION` group does.
  - A YNAB change to the amount of a payment matched here is now refused as a whole refresh, with the new message. A conflict choice would be kinder.
- **Restore, new budget, Fresh Start:**
  - These still save without the loan check: a refused restore would strand the person.
  - The 9.6 repair review should show damaged records after a restore. A restore could at least refuse `UnsupportedVersion`, records from a newer app.
- **Damage that was already there:**
  - The tolerance key is the whole transaction JSON, so any edit to a transaction whose loan evidence is already invalid (even its memo or status) is refused with the generic message, until it's repaired or deleted.
  - This follows `validate_write`'s design ("tolerates damage that … wasn't touched") and is rare: no released app writes loan evidence, and every writer is now checked.
  - The status fast path still works on such a row, unless it's a transfer.
