# Review 2 fixes: storage and sync (A2-F1, A2-F2, A2-F4)

Requests 35 and 36. Fixes for findings A2-F1, A2-F2 and A2-F4 of
[reviews/area2-storage-sync.md](../../../plans/2026-12-17-implementation/reviews/area2-storage-sync.md). A2-F3 (a restore that raises the format without
asking) waits on the owner's decision and is not touched: restore behaves as before.

## Branch and commits

- Branch `worktree-agent-a1dc61c7563d42e63`, fast-forwarded to `lead/merge` `c39b1b44` before any change.
- Commits, in order:
  - `114fc900` A2-F2: keep the newer format when a sync review keeps one whole version.
  - `870765c4` A2-F1: keep a stale copy unwritable while a newer app's cloud copy needs the update.
  - `2a959e6d` A2-F4: the sync harness says NOT RUN for checks it never ran.
  - This report, in the commit after them.
- Nothing pushed, merged, deployed or run against production. All data synthetic; the harness used the local Worker
  on 127.0.0.1 only.
- No client code changed (desktop, iOS, Android). One new Rust message: see
  [inventory/review2-fixes.md](../inventory/review2-fixes.md).

## A2-F1 · A stale local copy became writable (major; plan 5.4, L08)

**Cause.** `cloud/v2.rs` marked a budget in the library when the cloud copy needed a newer UrBudget, but
`library_api::open_store` cleared that mark on every successful open of the local file. The mark was designed for a
newer *file*, which says so itself; a newer *cloud* copy doesn't show in the file. After a restart `open_current`
opened the stale copy for writing, its row stopped saying it needed the update, and no write path read the mark.

**Fix.** The library now keeps the two marks apart.

| Mark | Set by | Cleared by | Effect |
| --- | --- | --- | --- |
| `update_required` (file) | `open_store` when `Store::open_budget` refuses a newer file | `open_store` once this build opens the file (as before) | Listing says it; the file itself refuses writers. |
| `cloud_update_required` (`Budgets::set_update_required`) | `cloud::v2::decrypt_entry` when `decrypt` refuses the cloud copy with `UPDATE_REQUIRED` | Sync only: `decrypt_entry` when this build decrypts the cloud's copy, or `process_budget` when the cloud head is the version this device already holds | Listing says it; the budget can't be opened for editing and no store of it writes. |

While the cloud mark stands:

- **Launch.** `open_current` leaves the budget closed and clears the selection, as for a newer file. The app starts.
- **Open.** `open_local` (every client's `library_open` / `open_budget`) refuses with
  `UPDATE_REQUIRED: A newer UrBudget changed this budget on another device. Update UrBudget on this device to edit it.`
- **Every save path.** Each store opened through `open_store` carries the library's hold (`Budgets::update_hold` →
  `Store::with_update_hold`, one shared `Arc<AtomicBool>` per budget). `check_sync_writable`, which every write path
  already calls first, refuses while it is set; each write transaction (`commit_inner`, `save_at`, `save_synced`,
  `save_sync_v2_inner`) checks it again under its lock. That covers saves, edits, Undo and Redo, imports, assistant
  commits, restores, widget adds and draft changes (`apply_patch`, `replace_draft`), on desktop's Tauri commands and
  the phones' runtime alike. The budget open in this session stops writing the moment the pass marks it.
- **Schedules.** `Store::run_schedules` posts nothing and reports no error (plan 5.4: schedule processing disabled),
  so desktop's polling and the phones' `apply_due_schedules` stay quiet.
- **Sync.** `with_store` still opens the copy to read its binding, so the next pass can find the cloud readable and
  clear the mark. After an account key reset, `reenroll_after_reset` keeps a held budget instead of publishing the
  stale copy as the budget (it would otherwise fail every pass on the hold).
- The `run_inner` handler no longer marks every `UPDATE_REQUIRED` error: that would have tied a newer *file* to the
  cloud mark, which a later pass might never clear.

**Choices for the owner.**

- In-session, the open budget stays open, read-only in effect: reads work, every write is refused with the message
  above. After a restart it is closed, as a newer file is. Closing it in-session (as `close_removed` does for a
  trashed budget) would change three clients' navigation mid-session; the plan allows "refusing writes", so I left it.
- The hold is in-process (one library per process; widgets run in the app's process on both phones). A second process
  learns of the mark when it opens the budget, from `library.sqlite3`. Desktop's MCP server only reads.

**Client surfaces that show "needs the update".** All three read `updateRequired` from the shared listing, which now
includes the cloud mark across restarts and opens. No client change was needed:

- Desktop `BudgetDialogs.tsx`: "Needs a newer UrBudget" and the explanation line; Open hidden. Sync row:
  `CloudSettings.tsx` "Needs a newer UrBudget"; `CloudBadges.tsx` "Sync needs you".
- iOS `LibraryView.swift`: explanation text, Open hidden, tap ignored. Sync: `AccountSyncView.swift` "Update the
  app"; `SyncCoordinator.swift` counts it as needing attention.
- Android `LibraryScreen.kt`: `library_update_required` subtitle, Open disabled. Sync: `SyncApproval.kt`
  `SyncLine.Update`.

These surfaces already showed a newer file; they now also stay on for a newer cloud copy after a restart. A draft
recovered from the desktop's "Recover unfinished edits" is refused by the store like any other write.

**Proof.**

- Reviewer's tests, `crates/urbudget-services/tests/review_area2.rs`: both pass, unchanged.
  - `a2_f1_a_newer_cloud_copy_mark_survives_a_restart`
  - `a2_f1_a_budget_marked_as_needing_the_update_refuses_writes`
- New tests:
  - `format::storage::a_budget_held_for_a_newer_cloud_copy_is_read_but_never_written` (core): eleven write paths
    each refused with the message, file and token unchanged, scheduled posting posts nothing; the hold lifted, the
    same store writes.
  - `library_api::…::a_budget_whose_cloud_copy_is_newer_stays_unwritable_until_sync_reads_it` (services): in-session
    `save_budget` and `edit_budget` refused, upkeep quiet; after restart nothing open, selection cleared, row still
    marked, `library_open` refused, sync's `with_store` reads but can't save, revision unchanged; cleared, it opens
    and saves.
  - `cloud::v2::newer_cloud_copy_tests::a_cloud_copy_from_a_newer_app_holds_the_budget_until_this_build_reads_one`:
    a sealed schema-4 copy through `decrypt_entry` marks the budget and the open budget's save is refused; a damaged
    download leaves the mark; a schema-2 copy clears it and the save goes through.
  - `cloud::v2::reenroll_tests::an_unresolved_budget_is_left_to_be_kept_as_a_copy` now includes a held budget.
- The existing file-mark test `a_budget_from_a_newer_app_is_remembered_and_never_opened_for_writing` still passes.

## A2-F2 · A whole version kept after review went back to schema 2 (minor; plan 5.2, 5.3)

**Cause.** `sync_merge::merge_inner` set the floor, `max(local, remote)` and what the content needs, before
validation. The whole-version fallback then replaced the budget with `local.clone()` or `remote.clone()`, so keeping
this device's plain copy over a schema-3 cloud copy gave schema 2. `process_budget` raised it only to this file's
floor (2) and uploaded it.

**Fix.**

- `merge_inner`: the floor is one closure, applied to the combined result and again to the whole version kept.
- `process_budget`: the merged result is raised to `max(file, cloud copy)`, not only the file's floor, before it is
  sealed, frozen in the upload intent, saved and compared. This holds whatever a later merge path does.

The kept version's content is unchanged; only its `schemaVersion` says the floor. Saving it adopts schema 3 on this
device through `save_sync_v2`'s existing verified-backup path (an incoming supported upgrade).

**Proof.**

- Reviewer's test `crates/urbudget-core/tests/review_area2.rs`
  `a2_f2_keeping_this_devices_whole_version_keeps_the_clouds_newer_schema`: passes, unchanged.
- New `sync_merge::tests::a_whole_version_kept_after_review_keeps_the_newer_schema`: either side upgraded, either
  side kept, and unanswered: always schema 3, content exactly the kept side's.
- The existing `valid_versions_with_incompatible_card_links_require_review_of_a_whole_version` still passes.

## A2-F4 · The harness printed PASS for checks it never ran (minor; QA tooling)

**Fix** (`web/scripts/sync-v2-checks.mjs`).

- X23, A19 and A15, whose whole scenario needs an older build, call `requireOld`. Without `--old` they print
  `NOT RUN <id> (needs --old)` and their result is `"not run"`, never `"passed"`.
- X02, which runs its protocol-1 half without `--old`, keeps its `not run:` note under PASS, as before.
- A name in `--only` that no check has prints `NOT RUN <id> (no such check)`.
- The last line sums up: `SUMMARY n passed, n failed, n not run: …`.
- No check that runs was changed.

**Exit status, as chosen.** 1 when a check failed. Else 2 when a check named in `--only` didn't run: the caller asked
for it and didn't get it. Else 0, so a full run without `--old` still exits 0 while its summary names the checks it
left out. The header comment says so.

## Test runs

All on this branch at `2a959e6d`, with `CARGO_INCREMENTAL=0`. The Rust code hasn't changed since `870765c4`. Rust,
Tauri, Android and the harness ran before the restart. Their counts below were copied from their output at the time.

**Rust** (`cd crates && cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services`):

- Total: 1,431 passed, 1 failed, 3 ignored.
- Core lib: 1,005 passed, 1 failed, 2 ignored. The failure is the expected
  `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`; its list now also
  holds this change's one new message.
- Core integration: 68 passed, 1 ignored (`review_area2`: 1 passed).
- Services lib: 339 passed. Services integration: 19 passed (`review_area2`: 2 passed).

**Tauri** (`cargo check --locked --tests --manifest-path desktop/src-tauri/Cargo.toml`): passes. One warning, already
there: `StoreInstallStatus` is never constructed (`updates.rs`).

**Desktop** (`tsc`, `vitest`): not run. No desktop file changed.

**Android** (`gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a`): 726 tests, 1 failed, the expected
`StringResourcesTest.everyStringIsTranslated`.

**iOS** (`xcodebuild … test` on my own iPhone 17 Pro simulator, iOS 27.0, created for this run and then deleted):
525 tests, 525 passed, 0 failed, 0 skipped (result bundle summary), `** TEST SUCCEEDED **`. The run finished just before
the Mac restarted at about 19:58, and the restart cleared its log, so I ran it again after the restart for the exact
count. Both runs exited 0.

**Sync harness** (`node scripts/sync-v2-checks.mjs --only X13,X03,X21,X18,A11,A27,X23,A19,A15`, local Worker on
127.0.0.1:8941, `sync_qa` built from this branch, no `--old`):

```
PASS A27 (2.9s) ordinary replacement of funded Coffee by Food & Drinks …
NOT RUN X23 (needs --old)
PASS A11 (3.5s) independent additions, a relabel plus a bank clearing …
PASS X03 (3s) a loan plan with a payment and its charge on one device …
PASS X13 (4.1s) a 150 part payment retried once is one payment …
PASS X21 (2s) a waiver on a planned loan survives a retry and sync once …
PASS X18 (1.7s) a protected delete and its Undo and Redo each need their own approval …
NOT RUN A19 (needs --old)
NOT RUN A15 (needs --old)
SUMMARY 6 passed, 0 failed, 3 not run: X23 (needs --old), A19 (needs --old), A15 (needs --old)
```

Exit 2, as chosen above. The JSON summary records the three as `"result": "not run"`, `"reason": "needs --old"`.
`--only Z99` printed `NOT RUN Z99 (no such check)` and exited 2. The harness has no L08 check.

## Left, and for other owners

- **A2-F3** (restore raising the format without asking): untouched, waiting on the owner's decision.
- **Not run here:** the `--old` checks X23, A19, A15 and X02's older half. No older build was built for this pass; the
  reviewer ran them against `6353eee2` before these changes. My changes don't touch older builds' behaviour, but the
  current build's side of A15 and X02 (the updated device merging an older device's queued work) wasn't re-run.
- **L08 on devices:** cold start, resume, timer, background sync, widget add and undo, and a queued iOS transaction
  save with a newer cloud copy need a cloud copy from a newer build, which doesn't exist yet. Covered here by the
  service and store tests above, not on a device or in the harness.
- **Protocol 1** still doesn't record a newer cloud copy in the library (the review's "noted, not filed"); its
  `update_app` shows only in the report.
- **Android message text:** `EngineCodes.readable` strips only the STALE and REDUCED codes, so a refused edit there may
  show the `UPDATE_REQUIRED: ` prefix before the new message. The desktop (`format.ts`) and iOS (`BudgetStore.swift`)
  strip it. Android's library row and sync line are unaffected. I left it to the Android owner, since nothing lets
  the person edit.
- **Owner's call:** close the open budget in-session when a pass marks it, instead of refusing its writes (see the
  choices under A2-F1).

## Clean-up

- Deleted my simulator (`review2-fixes-a1dc`), its derived data and result bundle, and every build output in the
  worktree: `crates/target`, the Android build and Gradle folders, `desktop/src-tauri/target`, and `web/node_modules`.
- Deleted the local Worker's state: `web/.wrangler` and `crates/target/sync-v2-checks`.
