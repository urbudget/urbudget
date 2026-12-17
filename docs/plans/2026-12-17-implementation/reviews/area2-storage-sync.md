# Review area 2: storage, migrations, sync, recovery and backward compatibility

This is an independent review of the release work from baseline `a58384ea` to integration commit
`204314a9`, checked against the approved plan (`2026-12-17-urbudget-implementation-plan.md`). The
reviewer did not write this code.

Each finding names the plan rule it breaks. Where possible it is proved by a failing test
committed beside this file. All data is synthetic.

A3-3 (`validate_write` on every write path) and A3-4 (Duplicate keeps loan match metadata) are
being fixed elsewhere and are not repeated here.

## Scope covered

**Plan and records read:**

- `agent-rules.md`.
- Plan sections 3.1, 3.2, 3.5, 5.1–5.5, 8.2, 9.4 and 10.
- Section 11 checks A11, A15, A19, A27, A28, A29, A35, X01, X02, X03, X13, X18, X19, X21, X23, L08
  and L09.
- `01-storage-sync-and-protection.md`, the "Atomic merge" part of `loan-records.md`,
  `review-decisions.md` and `tracker.md`.
- Reports `01-wave1`, `01-wave2a`, `01-wave2b` and `01-wave3`; `qa-tooling.md` §2–§5; and the
  storage and sync parts of `07-review-fixes.md`.
- The `03b-wave2` and `06-wave2` reports only for the pair contract and for waivers and repair
  writes that sync. I checked those through the code, not the report text.

**Core, read in full or as the whole function:**

- `format.rs` (1–330).
- `edit_review.rs`: `check`, `enforce`, `sections`, `preview` and `key`.
- `reconciled.rs` (impact).
- In `store.rs`:
  - `versions`, `check_versions`, `adopt` and `read_rows`;
  - `open_budget`, `read_only`, `read` and `remember`;
  - the commit paths `commit_inner`, `commit_edit`, `edit_steps_on` / `edit_steps_reviewed` /
    `status_change_on`, `finish_edit`, `save`, `save_reviewed`, `save_checked`, `save_at` and
    `floor_for`;
  - `backup_before_adopting` and `adoption_backup`;
  - the sync saves `save_synced` and `save_sync_v2_inner`;
  - backups and recovery: `backup`, `backup_sync_version`, `sync_recovery_copy`,
    `restore_backup`, `prune_backups` / `retain_backups`, `save_recovery`, `read_recovery` and
    `discard_recovery`.
- In `sync_merge.rs` and its parts: `merge_inner` (1708–1880), `three`, `fields`, `conflict`,
  `dedupe_payees`, `keep_owners`, `restore`, `restore_definitions`, `labels.rs`, `periods.rs` and
  `funding.rs` (membership, coverage and charges).
- In `fresh_start.rs`, the diff.
- In `import_sync.rs`, the diff: `Labels::take` / `reattach`, `protect_reconciled`,
  `orphaned_subcategories` and the floor.
- In `ynab_capture.rs`, lines 330–440.
- In `sync_storage.rs` and `budgets.rs`, the diff: `install_v4`, `register_writer` and the
  `update_required` table and listing.
- In `loan_writes.rs`: `allocate`, `rematch` and `payment_transaction`.
- In `loan_views.rs`: the `CompetingCoverage` and late-extra writes.

**Services:**

- `library_api.rs`: `open_store`, `open_current`, `with_store` and `open_local`.
- In `runtime.rs`:
  - `new`, `save_approved`, `save_reviewed` and `needs_review`;
  - `undo_redo` and `undo_redo_patch`;
  - `history_peek`, `edit_preview` and `edit_budget`;
  - `restore_backup_file` and `restore_budget`.
- `cloud/v2.rs`: `decrypt`, `process_budget`, `run_inner`'s per-budget loop and `resolve`.
- `cloud/sync.rs` (protocol 1): `open_budget`, `bring_in`, `absorb` and `seal_budget`.
- The released build `6353eee2`: `cloud/v2.rs::decrypt` and `store::open_budget`.

**Clients, where a path is client-side:**

- Desktop: `useBudget.ts` (`commitReviewed`, `declineDraft`, `flush`, `guardedTravel`, `travel`)
  and `bridge.ts` (the push and the patch fallback).
- iOS: `BudgetStore.swift` (diff: `ReviewNeeded`, `Held`, `hold`, `approve`, `release`,
  `reviewing`, `Declined` / `tryAgain`).
- Android: `BudgetRepository.kt` (diff: `needsReview`, `Held`, `hold`, `approve`, `release`) and
  `SqliteBudgetStorage.kt` (the review calls).
- The widget's usual-purchase save on both phones (`UsualPurchases`).
- Library rows that need an update: desktop `BudgetDialogs.tsx`, iOS `LibraryView.swift` and
  Android `LibraryScreen.kt`.

## Method

1. Listed every path that can make a budget durable and traced each to its version check. For
   each I asked three questions:
   - Does it decide access before any write?
   - Does it recheck under the write transaction?
   - Does it adopt only after approval (reviewed paths) or after a verified backup (trusted paths)?
2. Traced each sync merge path end to end:
   - field merge;
   - label `lines` / `label` / `pair`;
   - funding membership;
   - occurrence and due-period coverage;
   - `restore` / `restore_definitions`;
   - the floor;
   - validation and the whole-version fallback;
   - then `process_budget` (recovery copy, backup, intent, `save_sync_v2`, upload);
   - for protocol 1, `bring_in` / `absorb`.

   For each, I checked whether a real payment, waiver or label can leave without a review or a
   kept copy, and whether the floor survives.
3. Wrote probes for suspected defects and turned each confirmed one into a test asserting the
   plan's rule. One probe passed: a refused `CONFIRM_UPGRADE` edit and its preview leave every
   file in the budget folder byte-identical, including the database, its WAL and its SHM file. I
   deleted that probe and did not commit it.
4. Rebuilt `sync_qa` at the release tag `6353eee2`. I used a detached worktree with its own
   `CARGO_TARGET_DIR`, seeded by an APFS clone, and deleted both afterwards. I then ran the sync
   harness with and without the older build, against the local Worker on 127.0.0.1 only.

**Test runs (on `204314a9`):**

- **Full Rust suites.** Command:
  `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` (with
  `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=4`).
  - Totals: 1,416 passed, 3 failed, 3 ignored.
  - Core lib: 1001 passed, 3 failed, 2 ignored. The 3 failures are the expected translation test
    and the known A3-3 and A3-4 tests.
  - Core integration: 62 passed, 1 ignored.
  - Services lib: 337 passed. Services integration: 16 passed.
- **This review's tests:**
  - `cargo test -p urbudget-services --test review_area2`: 2 run, 2 failed, as intended.
  - `cargo test -p urbudget-core --test review_area2`: 1 run, 1 failed, as intended.
- **`node scripts/sync-v2-checks.mjs` (port 8937), current build only.** 14 checks reported PASS.
  But A15, A19 and X23 ran nothing (0 s) and still printed PASS: see A2-F4.
- **`node scripts/sync-v2-checks.mjs --only A15,A19,X02,X23 --old …`.** The older build is
  `6353eee2`, cloned to the three platform names. All four checks passed:
  - A15: 4.8 s.
  - A19: 4.7 s.
  - X02: 5.1 s.
  - X23: 4.4 s.

## Findings

| ID | Severity | Area | File:line | Scenario | Rule broken | Evidence | Suggested owner |
|---|---|---|---|---|---|---|---|
| A2-F1 | major | Update required: library mark and write access (L08) | `crates/urbudget-services/src/library_api.rs:70-76` (`open_store` clears the mark on any successful open); `:89-107` (`open_current` at launch); `:110-127` (`with_store`, used by every sync pass); `crates/urbudget-services/src/cloud/v2.rs:3044-3048` (the only place that sets the mark for a newer **cloud** copy). No write path reads the mark (`runtime.rs` `save_budget` → `save_approved`, `edit_budget`, Undo and imports). | A sync pass finds the cloud copy of the open budget written by a newer UrBudget (`decrypt` → `UPDATE_REQUIRED`). The library records it, and the report says "Needs a newer UrBudget". **(1)** In this session the budget stays open for writing: a save of the stale local copy is accepted. **(2)** After a restart, `open_current` opens the local file, which this build can read. `open_store` then clears the mark, so the stale copy is writable and the library row no longer says it needs the update. For a budget that is not open, each sync pass's `with_store` clears the mark before the download and `decrypt` sets it again. A pass that fails in between (for example the download) leaves the mark cleared, and the row then offers Open. Nothing is lost on the cloud, because every upload is refused at `decrypt`. But edits pile up on a copy the plan says must not be writable. The mark was designed for files ("clears once this build can open the budget again", `01-wave1.md:62`). Clearing it on open is wrong when the cloud copy set it. This is latent until a later release raises the format again, and then it is in builds already shipped. | 5.4 *Synced budget*: "Remember the update requirement per budget in the library across restarts so a stale local copy cannot become writable." 5.4 *All writes*: "Enforce access per budget in the shared service and store before mutation and recheck at commit." L08. | `crates/urbudget-services/tests/review_area2.rs`. `a2_f1_a_newer_cloud_copy_mark_survives_a_restart` fails: "the library forgot the newer cloud copy (remembered: false) and the stale local copy is open for writing (writable: true)". `a2_f1_a_budget_marked_as_needing_the_update_refuses_writes` fails: the save is `Ok(…"name": "Edited on a stale copy"…)`. Both mark the budget exactly as `v2.rs:3046` does. | Brief 01 (storage and sync) |
| A2-F2 | minor | Sync merge: whole-version answer and the format floor | `crates/urbudget-core/src/sync_merge.rs:1829-1834` computes the floor `max(local, remote)` before validation. `:1863-1867` (`budget = … local.clone()`) replaces the merged budget after it, so the floor is lost. `crates/urbudget-services/src/cloud/v2.rs:2494` raises the result only to this **file's** floor, and the merged budget is then sealed and uploaded (`upload = merged.budget != remote`). | This device's file is plain (schema 2). Another device upgraded the cloud copy (schema 3, for example with a subcategory). The two versions cannot be combined, so one whole version is asked for (`budget/validation`), and the person keeps this device's. The result is saved and uploaded at **schema 2** over a schema-3 cloud head. The cloud format goes back down. Older apps (1.0.20, 1.0.10, 1.0.11) can open and write it again until an upgraded device next uploads, and the format flaps between 2 and 3. The losing cloud version is kept in Backups (`backup_sync_version`) as a schema-3 JSON inside a schema-2 budget's folder. Restoring it adopts with no prompt (A2-F3). | 5.2: "the output is the highest of its current durable floor, **incoming supported schema**, and the schema required by the resulting content. No schema-only downgrade through … merge". 5.2: "Upgrading is permanent for that budget." 5.3: "Reject a downgrade … before replacing data or advancing sync history." | `crates/urbudget-core/tests/review_area2.rs` `a2_f2_keeping_this_devices_whole_version_keeps_the_clouds_newer_schema` fails: `left: 2, right: 3`, "the chosen whole version would be saved and uploaded at schema 2 over a schema-3 cloud copy". The setup is the existing card-payment whole-version case (`sync_merge::tests::valid_versions_with_incompatible_card_links_require_review_of_a_whole_version`) plus one subcategory on the cloud side. | Brief 01 (sync merge) |
| A2-F3 | minor (decision needed) | Restore and first adoption | `desktop/src-tauri/src/lib.rs:185-187` (`restore_budget` takes any JSON) → `crates/urbudget-core/src/store.rs:2174-2186` (`restore_backup` → `save_at(…, backed_up = true)`) → `store.rs:1637-1651` (`floor_for`, `adopt`). Phones: `runtime.rs` `restore_backup_file` (the budget's own Backups folder, which can hold a schema-3 cloud copy: see A2-F2). | The person restores a schema-3 JSON backup into a schema-2 budget, for example a synced budget that older devices still use. The budget is upgraded to schema 3 / protocol 4 with a pre-restore backup but no upgrade prompt. If it syncs, older devices lose access to it without the person ever choosing **Upgrade this budget**. Wave 1 made restore a trusted adoption on purpose (`01-wave1.md:56`; `format.rs:589` `restores_fresh_starts_and_received_copies_keep_the_floor` asserts it). This is reported because the plan's first-adoption rules name no exception for restores. | 5.2 *First adoption*: "Show which budget will change … Advise updating other devices before proceeding … After confirmation and backup, commit". 5.2: "Confirm before any first-use write." 5.2 *Distribution*: "accept that temporary per-budget lockout only after the person chooses **Upgrade this budget**." | Code path above. No failing test was written, because the existing test asserts the current behaviour by design. The lead should decide whether a restore that raises the format goes through the upgrade review (for example as `CONFIRM_UPGRADE` on `restore_backup` when `schema > file`). | Lead (decision), then brief 01 |
| A2-F4 | minor | QA tooling: the sync harness reports unrun checks as passed | `web/scripts/sync-v2-checks.mjs:160-168` (`row.result` starts as `"passed"`); `:172` (`needOld` only records "not run"); and the early `return`s at `:259` (X23), `:599` (A19) and `:642` (A15). | Without `--old`, these three checks return before doing anything. They still print `PASS <id> (0s)` with their full "what it proves" text, appear as `"result": "passed"` in the JSON summary, and the run exits 0. A run copied into the tracker reads as three passes that never ran. | agent-rules §Report 5: "Never call an unrun test passed." qa-tooling §3 says each check "prints what it proved". | This review's run without `--old`: `PASS X23 (0s) a budget with F11 alone stays editable by an older build … not run: older build: no --old build given`. The same for `PASS A19 (0s)` and `PASS A15 (0s)`. With `--old`, all three really ran and passed. Suggested result for a check whose whole scenario needs an absent build: `"unexecuted"`. | QA tooling |

## Checked and found correct

**Format versions and adoption (X01, L09):**

- Default and maximum are separate: schema 2 / 3 and storage 3 / 4.
- `check_schema` runs before normalizing, in `validate`, both cloud readers and every store read.
- `floor` never goes down and ignores an incoming schema above the maximum.
- `required` / `required_by_patch` count budget extras only from `patch.extras.set`.
- Opening a legacy file installs nothing and leaves its version and triggers unchanged.
- `open_budget` refuses a newer file before `register_writer` and again under `BEGIN IMMEDIATE`.
- `adopt` sets the metadata column, `user_version = 4` and the 36 `storage_v4_*` triggers in the
  edit's own transaction.

**Who can adopt:**

- Only reviewed paths adopt with approval: `commit_inner` / `commit_edit` / `edit_steps` (including
  the status fast path, which still reviews its one-row patch), `edit_whole`, `edit_patch` and
  `save_reviewed` / `save_checked`.
- Trusted paths adopt only after a verified backup: `save`, `restore_backup`, `save_synced`,
  `save_sync_v2` and `adopt_sync_v2`.
- Trusted paths are used only for new files, restore, received sync and YNAB capture.
- `run_schedules` never adopts.
- A refused upgrade and its preview leave the budget folder byte-identical (probe, step 3 of the
  method).
- A missing or failed backup, a stale key or a cancel leaves 2/3 (existing tests; X01 in the
  harness).

**Older builds (A15, A19, X02, X23):**

- At `6353eee2`, `open_budget` refuses `user_version > 3` before any write.
- At `6353eee2`, protocol-2 `decrypt` refuses `schemaVersion > 2` with `UPDATE_REQUIRED`.
- The four checks passed against that build in the harness, as listed under the test runs.

**Undo and recovery:**

- `Patch::diff` only raises the schema, and `Patch::apply` takes the maximum.
- `key()` excludes `schema_version`.
- An inverse patch never lowers the schema.
- `read_recovery` applies the patch over the persisted budget, so the floor holds.
- On desktop, `declineDraft` pushes the saved budget back, so `recovery.json` goes and both
  stacks stay.
- iOS and Android hold the edit or history step, preview on the same revision (`edit_preview` with
  the as-of month, or `history_peek`) and re-ask on `STALE_PREVIEW:` only when a key was sent.
  `release` saves nothing.
- The review key binds the as-of **month** on both preview and commit, so day-aware totals
  (`asOfDate`) do not make keys disagree.

**F05 (8.2) on every write path:**

- The common `reconciled::impact` is enforced in `edit_review::enforce` for all reviewed paths.
- Bank, SimpleFIN and IBKR imports, the assistant, SMS and the widgets save through reviewed paths.
- Undo and Redo are reviewed in both full and patch replay, and the stack moves only on success.
- YNAB refresh protects reconciled entries per transaction.

**Sync merge (A11, A29, A35, X03, X13, X18, X19, X21):**

- Labels follow the step-4 rule. A relabel against an amount change merges. Reordered lines fall
  back to review, and with no base a change is a conflict.
- A label settled without asking keeps a recovery copy of the cloud version before the save
  (`sync_recovery_copy`, verified and reused if identical).
- Funding membership is one `local` / `cloud` choice per connected component. The losing side's
  links go back to the base, never a union.
- Occurrence coverage asks only when both sides added an entry covering the whole occurrence.
  Partial payments stay.
- Due-period coverage reviews competing claims. The losing side's new payments and waivers leave
  the merged ledger only after an answer. The cloud version is kept in Backups when the answer is
  "local", and the local version through the pre-change backup otherwise.
- The whole-version fallback clears notes and losses.
- A stale review answer is refused: the token, head version and identity are all rechecked in
  `resolve`.
- `process_budget` applies the floor before sealing, the upload intent and `save_sync_v2`, so the
  candidate, the intent and the save agree. (A2-F2 is the one exception found: the whole-version
  path.)

**Protocol 1:**

- `seal_budget` refuses schema 3 with the "Move to the new sync" message.
- `open_budget` treats a newer schema as `update_app`.
- `absorb` keeps the recovery copy.
- `sync_upgrade` rechecks that v2 is active.

**Fresh Start:** keeps the source's floor, subcategories, loan periods and unknown history keys.

**Library and update required:**

- Listings report `updateRequired` from a file check (read-only connection) or the mark.
- All three clients hide Open for such rows.
- `open_current` leaves a newer file closed and the app still starts.
- `Store::read_only` reads with no writer.

## Not checked, or checked only in part

- I drove no client screens, simulators, emulators or the desktop app, as instructed. This covers
  the Later / Try again sheets, the upgrade dialog text, the conflict viewers and the library rows.
  I read them in code only.
- Android `BudgetViewModel` queued saves and `MainActivity` resume work: diff not read in full.
- Desktop `patch.ts`, iOS `BudgetPatch.swift` and Android `BudgetPatch.kt` schema handling: not
  re-read. The harness's X01 covers the Rust side.
- The protocol-1 path does not record `update_required` in the library: a protocol-1 `update_app`
  only shows in the report. This is noted, not filed: it is the shipped path the plan leaves alone.
- In `sync_merge`, an occurrence claimed through an **edited** existing entry (not new on that
  side) against a new posting on the other side does not reach the coverage review
  (`funding.rs::coverage` reads only `cx.added`). No client write attaches a new occurrence to an
  existing entry (`loanRematch` and the late-extra `loanAllocate` keep the one it had), and
  `loan_views` lists competing coverage as a repair. So I did not file it.
- With an older build, the harness does not cover "Keep local" after migration, joining later, an
  old open SQLite connection or a pending upload receipt (as `qa-tooling.md` states).
- Performance of the merge and the store under load was not measured.
