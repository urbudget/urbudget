# Brief 01 · wave 1 report: storage, sync and reconciled-entry protection

Agent: implementation agent for brief 01. Base: `claude/release-2026-12-integration` at c133b5f9.

## 1. Branch and commits

- Branch `worktree-agent-ac7369a4ed1784b52`, worktree `.claude/worktrees/agent-ac7369a4ed1784b52`.
- Commits, oldest first:
  - `617be219` Add the budget format floor, storage protocol 4 and reviewed edits (Requests 35, 36 and 50): engine, services, Tauri.
  - `5e68d7d2` Keep the budget schema floor in every client's patches (Requests 35 and 36): desktop, iOS and Android patch readers, shared fixtures.
  - The commit that adds this report and `inventory/01.md` follows these two.

## 2. Delivered

Everything below is in the shared Rust engine and services, so desktop (Tauri), iPhone and Android all get it through their existing bridges. Wave 1 adds no screens. Clients see the new error codes and can call the new commands, but showing the upgrade review and the F05 review is wave 2.

**Format floor** (`crates/urbudget-core/src/format.rs`, Requests 35 and 36)
- Two separate versions:
  - the budget schema: 2 by default, 3 at most;
  - the SQLite storage protocol (`user_version`): 3 by default, 4 at most.
- Both are independent of cloud sync protocols 1 and 2.
- `format::required` is the one function that decides what content needs schema 3. Each brief-listed key counts, and so does each place it can appear:
  - a nonempty `subcategories` (archived entries count);
  - a nonempty `subcategoryId` on a split, a schedule's template split, a payee or a payee rule;
  - any `loans[].payoffPlan`;
  - a category goal with `goal_type: "LOAN"`;
  - `loanAllocations` or `loanCharge` on a transaction, a split or a schedule template;
  - nonempty `loans[].periodAdjustments`;
  - nonempty `freshStartHistory.loanPeriods`;
  - `Schedule.extra.loanPauseReason`;
  - an account with `confirmReconciledChanges: true`.
- `null`, `[]` and `""` count as absent. `forecastTreatment` (F11) never raises the schema.
- The schema saved is `format::floor(current, incoming, required)`, the largest of the three. It never goes down: not through a patch, merge, backup, undo, or removal of the last feature record.
- The store caches the requirement for the revision and extends it with each commit's patch. Only whole-budget saves read the whole budget again.
- Both `SCHEMA_VERSION` and `sync_storage::STORAGE_SCHEMA_VERSION` are removed; their dual use is replaced by the four constants.
- `domain::validate` rejects a schema newer than 3 with `UPDATE_REQUIRED:`. Store reads check the file's versions before rows are read or normalized.
- New budgets get schema 2 / protocol 3. That covers setup (`Budget::default`), the desktop's `newBudget.ts`, `Welcome.tsx` and `demo.ts` (already 2) and standalone YNAB imports (`ynab.rs`, `ynab_files.rs`).
- Copies, restores and synced copies keep the source's floor. So does Fresh Start: `fresh_start::prepare` keeps `max(next, source)`.

**SQLite protocol 4** (`store.rs`, `sync_storage.rs`)
- A `metadata.budget_schema` column; a file without it is at schema 2.
- `has_column` checks for the column before it is selected.
- The metadata insert names its columns.
- `open_budget` decides access first, before it registers a writer or sets pragmas, and again under the write lock. It never raises `user_version` above 3 and never adds the column or triggers.
- `storage_v4_*` triggers (12 tables × insert/update/delete) are installed only by `adopt`, inside the edit's own write transaction. Existing `storage_v3_*` triggers stay.
- `register_writer` now reports 4. Released apps report 3, so once a file is adopted the v4 triggers refuse their writes, even on connections that were already open.

**Adoption**
- Commit paths: `commit`, `edit_steps` (including the one-row status fast path), `edit_whole`, `edit_patch`, `save_reviewed`, `save` and `restore_backup`, plus the two sync saves.
- Before a write that adopts schema 3, the store:
  1. makes a backup;
  2. opens it, checks it with `quick_check` and reads its metadata;
  3. moves the schema, `user_version = 4`, the triggers and the edit in one transaction.
- Any failure leaves the old file exactly as it was. A failed or missing backup gives a translated error.
- A user's own edit can't adopt without approval: without it the write fails with `CONFIRM_UPGRADE:` and changes nothing.
- Trusted writes adopt with the same verified backup and need no approval: restores, copies, new budgets and received sync copies.
- `run_schedules` and other background commits never adopt; they get `CONFIRM_UPGRADE:` instead.
- Undo restores the content and keeps schema 3 / protocol 4.

**Update-required access**
- `Store::read_only(path, id, with_budget)` reads a newer file without changing it. One read-only transaction returns `Access {storage, schema, updateRequired, token, revision, savedAt, budget?}` with no writer registered.
- `library_api::open_store` / `open_current` and `Budgets::{update_required, set_update_required}` remember, per budget in the library, that a newer UrBudget saved it. The mark clears once this build can open the budget again.
- `Listing.updateRequired` combines that mark with live detection.
- The runtime and the desktop start with such a budget closed instead of failing (`Runtime::new`, Tauri setup).
- Every write rechecks the versions inside its transaction, including schedules, sync saves and restores.
- Protocol-2 sync reports such a budget as `update_app` and remembers it.

**Cloud**
- `cloud/v2.rs`:
  - `send_saved` puts the floor on the budget before it is sealed and frozen in the upload intent. `prepare_upload` puts the same floor on its comparison copy.
  - The merge path puts the floor on `merged.budget` before the intent, the save and the binding.
  - Unsupported downloads keep `UPDATE_REQUIRED`.
- `cloud/sync.rs` (protocol 1): `Engine::seal_budget`, which every protocol-1 upload goes through, refuses a budget at or requiring schema 3. Its message points to moving to the new sync. Ordinary protocol-1 sync is unchanged.

**Patches** (Rust `patch.rs`, `desktop/src/patch.ts`, `ios/UrBudget/Core/BudgetPatch.swift`, Android `BudgetPatch.kt`)
- `diff` emits `schemaVersion` only when it rises.
- `apply` keeps the larger value.
- `shared/fixtures/patch-cases.json` gains four cases:
  - a list-only extras change;
  - an explicit clear to `[]`;
  - the inverse of the extras case;
  - a schema floor (`schemaVersion: 2` applied to schema 3 stays 3).

**Edit review** (`edit_review.rs`)
- A typed envelope, `Review`. Each apply path takes an optional `approval: {previewKey}`.
- `previewKey` is the SHA-256 of canonical JSON with sorted keys. It covers:
  - the revision;
  - the normalized patch, with `schemaVersion` dropped and every `createdAt`/`at` removed;
  - the upgrade;
  - the F05 impact;
  - any sections;
  - the ISO as-of day, when the edit has one.
- The key never contains a timestamp. Previews and commits compute it over the same diff of the saved budget, so a key binds exactly one draft and diff.
- Refusals carry fixed prefixes: `CONFIRM_UPGRADE:`, `CONFIRM_RECONCILED:`, `STALE_PREVIEW:`, `CONFLICT:` and `UPDATE_REQUIRED:`.
- Preview entry points:
  - `editPreview` in `commands.rs` is the stateless engine read;
  - the runtime's `edit_preview` and the store's `preview_steps` / `preview_patch` / `preview_budget` also know the stored hidden fields, so they are the authoritative ones;
  - Tauri `edit_preview`.

**F05** (`reconciled.rs`, Request 50)
- `Account.extra.confirmReconciledChanges` is set by the workflow action `{"type":"setReconciledProtection","accountId","enabled"}`.
  - `enabled: false` is the explicit reset; it removes the key.
  - Turning protection on requires adoption.
- `reconciled::impact` compares effective postings by saved transaction, leg (`legId`, else `#index`) and side, including incoming transfer sides and split-transfer legs. It matches `ledger::transactions`.
- A change needs approval when it changes the amount, date, account, direction, status or existence of a posting that is reconciled before or after, in an account protected before or after.
- Payee, memo, flag, category or subcategory changes alone never ask.
- Reconciling itself is exempt: promoting cleared to reconciled with the same values, and `domain::reconcile`'s adjustment transaction.
- The impact returns:
  - the original and proposed postings;
  - counts;
  - each protected account's balance and cleared balance before and after.
- Enforcement is at the store's final commit boundary, on every path that commits a user edit, the status fast path included.
- **Guarded history** (runtime, full and patch replay):
  - `history_peek {redo, expectedToken}` returns the head's review without moving anything. It returns `CONFLICT:` at a stale token and `null` when the stack is empty.
  - `undo_budget` / `redo_budget` / `assistant_undo_commit` accept the approval.
  - A refused, stale or failed Undo/Redo leaves both stacks, the revision and the budget as they were.
  - Ordinary Undo needs no approval and stays immediate.

## 3. Contracts published

Rust (`crates/urbudget-core/src`, all re-exported from `urbudget_services`):

- `format.rs`:
  - constants `DEFAULT_BUDGET_SCHEMA` (2), `MAX_BUDGET_SCHEMA` (3), `DEFAULT_STORAGE_PROTOCOL` (3), `MAX_STORAGE_PROTOCOL` (4) and `UPDATE_REQUIRED` (`"UPDATE_REQUIRED:"`);
  - `storage_protocol_for(schema)`;
  - `enum Reason {subcategories, loanPlans, loanPayments, loanHistory, loanPauses, reconciledProtection}` (camelCase);
  - `struct Requirement {schema, reasons}` with `union`;
  - `required(&Budget)` and `required_by_patch(&Patch)`;
  - `floor(current, incoming, required)`, `raise_to_floor(&mut Budget, current)` and `needs_newer_schema(&Budget)`;
  - `check_schema`, `check_storage`, `update_required()` and `is_update_required(&str)`.
  - **Other owners:** a new schema-3 key is added in `format::extras_in` / `transaction` / `split` / `account` / `category` only, with a test. No other brief should create a version check.
- `edit_review.rs`:
  - constants `CONFIRM_UPGRADE`, `CONFIRM_RECONCILED`, `STALE_PREVIEW`, `CONFLICT` and `UPDATE_REQUIRED`;
  - `Review {revision, summary, upgrade?, reconciled?, sections?, approvals: ["upgrade"|"reconciled"], asOf?, previewKey}` (camelCase JSON);
  - `Upgrade {from, to, storageFrom, storageTo, reasons}`;
  - `Summary {accounts, categories, transactions: {added, changed, deleted}, assignments, extras, renamed}`;
  - `Approval {previewKey}`, `Needs`, `Basis` and `Checked`;
  - `check`, `review`, `enforce`, `preview(budget, params)`, `key`, `canonical` and `summarize`.
  - `sections` is the slot for other owners' review parts; each is part of the key. Its plumbing into the store previews is listed under section 8.
- `reconciled.rs`:
  - `SETTING`, `protected(&Account)`, `set(&mut Account, bool)` and `apply_action`;
  - `impact(&Budget, &Patch) -> Option<Impact>`;
  - `Impact {transactions, changes, accounts}`;
  - `Change {transactionId, leg?, side: "source"|"destination", payee, before?, after?}`;
  - `Posting {accountId, amount, date, status}`;
  - `AccountImpact {accountId, name, changes, balanceBefore/After, clearedBefore/After}`.
- `store.rs`:
  - `Store::read_only(path, id, with_budget) -> Access`;
  - `Store::approved(Option<Approval>, |store| …)`, which scopes an approval over any commit path;
  - `preview_steps(token, steps, as_of)`, `preview_patch(token, patch, draft)` and `preview_budget(token, budget)`;
  - `save_reviewed(budget, token)`, the user-edit whole save. `save` stays the trusted import/restore/copy save.
- `budgets.rs`: `Listing.update_required` (`updateRequired`), `Budgets::update_required(id)` and `set_update_required(id, bool)`.
- `sync_storage.rs`: `install_v4` (crate-private) and the `GUARDED` table list.
- Commands:
  - workflow action `setReconciledProtection`;
  - read command `editPreview` (params `revision`, `steps` | `patch`, `asOfMonth`).

Services (`crates/urbudget-services`):

- Runtime methods:
  - `edit_preview {expectedToken, steps|patch(+draft)|budget, asOfMonth}` → `Review`;
  - `history_peek {redo, expectedToken}` → `Review | null`.
- Optional `approval: {previewKey}` on `edit_budget`, `save_budget`, `native_apply_patch`, `commit_budget`, `undo_budget`, `redo_budget` (both forms) and `assistant_undo_commit`.
- `library_api::open_store` / `open_current`.
- The sync report state `update_app` is now also used for protocol-2 budgets whose file or cloud copy needs an update.

Tauri (`desktop/src-tauri/src/lib.rs`):

- `commit_budget(expectedToken, approval?)`;
- new `edit_preview(expectedToken, patch?)` → `Review`;
- startup through `library_api::open_current`.

Desktop type: `BudgetListing.updateRequired?`.

Error prefixes clients must keep untranslated: `CONFIRM_UPGRADE:`, `CONFIRM_RECONCILED:`, `STALE_PREVIEW:`, `CONFLICT:` and `UPDATE_REQUIRED:`.

## 4. Shared-file edits

All hunks are small calls into 01's modules:

- `crates/urbudget-core/src/lib.rs`: three `pub mod` lines.
- `crates/urbudget-core/src/workflows.rs`: one arm, `"setReconciledProtection" => crate::reconciled::apply_action(..)`.
- `crates/urbudget-core/src/commands.rs`: one read arm, `"editPreview"`.
- `crates/urbudget-core/src/domain.rs`:
  - `SCHEMA_VERSION` is removed, and `Budget::default` uses `format::DEFAULT_BUDGET_SCHEMA`;
  - `validate` calls `format::check_schema`.
  - **Merge note:** any branch that still names `domain::SCHEMA_VERSION` or `sync_storage::STORAGE_SCHEMA_VERSION` must switch to the `format` constants.
- `crates/urbudget-core/src/ynab.rs`, `ynab_files.rs`: one constant each.
- `crates/urbudget-core/src/fresh_start.rs`: two lines (keep the source's floor).
- `crates/urbudget-core/src/budgets.rs`: the update-required table, methods and listing field.
- `crates/urbudget-services/src/lib.rs`: the re-export list.
- `desktop/src-tauri/src/lib.rs`: the re-export, `commit_budget`, `edit_preview` and startup.
- `desktop/src/bridge.ts`: one optional field.
- `desktop/src/patch.ts`, `ios/UrBudget/Core/BudgetPatch.swift`, `android/.../BudgetPatch.kt`: schema floor only.
- `shared/fixtures/patch-cases.json`: four appended cases.

## 5. Checks

| Check | Status | Evidence |
| --- | --- | --- |
| F05 | passed (engine and services) | `reconciled::tests::*` (10): the 300/90 → 112 example (21000 → 18800; delete → 30000; undo of the delete asks); labels and unprotected accounts don't ask; status changes; reconciliation exempt; protected before or after; workflow action and reset; incoming side only; split-transfer legs by `legId`. `reconciled::saving::*` (3): every store commit path asks and, refused, changes nothing (`edit_steps`, status fast path, `commit` keeps the draft, `edit_whole`, `edit_patch`, delete, undo of delete); stale and wrong-day approvals rejected. The desktop history peek UI is wave 2. |
| X18 | passed (services) | `runtime::tests::undo_and_redo_of_a_protected_reconciled_change_are_reviewed_first`: Undo and Redo refused without approval in both full and patch replay, with stacks (2,0) unchanged; the peek is read-only and gives `CONFLICT:` at a stale token and `null` with nothing to redo; another review's key gives `STALE_PREVIEW:`; approved, each action moves exactly one entry; a memo edit's Undo is immediate. Restoration of a reconciled incoming leg only is covered in `reconciled::tests::a_transfer_asks_for_its_protected_reconciled_incoming_side_only`; at the runtime level it is unexecuted. Desktop history: wave 2. |
| X01 | passed in part | `format::storage::only_the_adopted_budget_of_two_on_a_device_changes` (the other stays 3/2, same layout); `forecast_treatment_alone_keeps_schema_2_and_protocol_3`; `first_adoption_asks_then_commits_with_a_verified_backup` (one backup, 4/3, 36 triggers); `undo_after_adoption_restores_the_content_and_keeps_the_format`; `restores_fresh_starts_and_received_copies_keep_the_floor`; `a_stale_approval_a_failed_write_or_a_missing_backup_leaves_the_old_file` (cancel and disk failure). Adoption through a label or loan plan is unexecuted (waits for 03a/05); here it is reached through F05. |
| X10 | passed in part | The full existing Rust (core/services), desktop, Android and targeted iOS suites pass unchanged. Legacy open changes nothing (`opening_a_legacy_file_changes_nothing`); F11 alone stays 2/3; ordinary protocol-1 sync still works. Old-device and account-presentation checks are unexecuted. |
| L09 | passed in part | Two budgets, adopt one, undo (above); rollback on failed adoption and missing backup; protocol-1 refusal of schema 3 (`cloud::sync::tests::protocol_1_refuses_to_publish_schema_3_but_syncs_the_rest`); restore keeps the floor; an already-open older writer is refused (`an_older_app_holding_the_file_open_is_refused_once_it_is_adopted`). Second-device protocol-2 download, an explicit account upgrade, queued edits, conflicting offline plans and YNAB refresh are unexecuted. |
| L08 | passed in part | `format::storage::a_file_from_a_newer_app_is_only_read` (open refused, file and layout unchanged, `read_only` works for protocol 5 and schema 4, an already-open store refuses at its next read); `library_api::...::a_budget_from_a_newer_app_is_remembered_and_never_opened_for_writing` (cold start succeeds with the budget closed, library mark, `library_open` refused, file unchanged, mark cleared once openable). Resume, timer, widgets, iOS queued save, background sync of the other budget and the update prompt are unexecuted (client work, wave 2). |
| X23 | passed in part | F11 alone needs no migration (above). Choosing **Later** = no approval: `CONFIRM_UPGRADE:` leaves everything unchanged (`first_adoption_asks...`). Confirmed adoption protects the budget and fences older writers. The UI prompt and the store-propagation scenario are unexecuted. |
| X02 | passed in part | An old open SQLite connection is refused after adoption; protocol 1 refuses schema-3 publication; protocol 2 keeps `UPDATE_REQUIRED` for unsupported downloads (existing tests pass). Stale-conflict-screen, declined move, Keep local after migration, joining later and pending receipt are unexecuted. |
| A15 | blocked | Needs subcategory parents (03a) and the `sync_merge.rs` work (01 wave 2). The refusal half (old clients refuse the newer file or payload) is covered by L08/X02 above. |
| A19 | blocked | Needs payee rules with subcategories (03a) and phone UIs. Old-writer refusal is covered above. |
| A11 | unexecuted | `sync_merge.rs` keyed subcategories (wave 2). |
| A12 | unexecuted | Needs subcategory records (03a) and import matching (`import_sync.rs`, wave 2). |
| A29 | unexecuted | Pair groups in `sync_merge.rs` (wave 2). |
| A35 | unexecuted | Automatic resolution with recovery copy (`sync_merge.rs`, wave 2). Note: the verified-backup helper used for adoption (`adoption_backup`) is reusable. |
| X03 | unexecuted | Needs loan (05) and subcategory (03a) merge units (wave 2). |
| X19 | unexecuted | X19 consent and loan link outcomes (`sync_merge.rs`, wave 2). |

**Case table** (from `format::storage` tests; versions as `user_version` / `metadata.budget_schema`, "—" = no column):

| Case | Before | After | Backups | History |
| --- | --- | --- | --- | --- |
| Ordinary legacy open | 3 / — | 3 / —, same token and layout | 0 | — |
| F11 only (`forecastTreatment`) | 3 / — | 3 / —, revision +1 | 0 | — |
| First adoption, no approval | 3 / — | 3 / —, `CONFIRM_UPGRADE:` | 0 | unchanged |
| First adoption, approved | 3 / — | 4 / 3, 36 `storage_v4_*` triggers | 1, opens as 3 / — | +1 |
| Stale approval | 3 / — | unchanged, `STALE_PREVIEW:` | 0 | unchanged |
| Disk failure inside the write | 3 / — | unchanged | (the backup made before) | unchanged |
| Backup can't be made | 3 / — | unchanged, backup error | 0 | unchanged |
| Undo, then Redo after adoption | 4 / 3 | 4 / 3, content restored | 1 | moves one entry each |
| Restore of a schema-3 backup | 3 / — | 4 / 3 | 1 (pre-restore) | — |
| Fresh Start from a schema-3 source | — | 4 / 3 even with nothing that needs it | 0 (new file) | — |
| Synced copy with schema-3 content | 3 / — | 4 / 3, then an older copy keeps 3 | 1 | — |
| Old open connection after adoption | 3 / — | writes refused by triggers | — | — |
| Newer file (protocol 5 or schema 4) | 5 / — or 4 / 4 | unchanged; `read_only` works | 0 | — |
| Protocol-1 upload of schema 3 | — | refused at seal | — | — |
| Two offline loan links | — | unexecuted (X19, wave 2) | — | — |

## 6. Tests run

Run from the worktree, all on the final code:

| Suite | Command | Result |
| --- | --- | --- |
| Rust core + services | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,084 passed, 1 failed, 2 ignored (baseline 1,055 passed). Core lib: 701 passed + 1 failed; core integration: 52 passed; services lib: 317 passed; services integration: 14 passed. |
| Expected failure | `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` | Fails in every language with exactly the five new keys in `inventory/01.md`: the three `edit_review.rs` messages (`CONFIRM_UPGRADE`, `CONFIRM_RECONCILED`, `STALE_PREVIEW` texts), the adoption-backup message in `store.rs` and the protocol-1 message in `cloud/sync.rs`. No catalog was edited. |
| New Rust tests | `cargo test … format:: reconciled:: edit_review:: store:: patch::` and by name | 30 new tests: `format` (4 unit + 9 `format::storage`), `edit_review` (4), `reconciled` (7 + 3 `saving`), runtime guarded history (1), protocol-1 refusal (1), library update-required (1). |
| Tauri adapter | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | Passes; one existing warning in `updates.rs` (`StoreInstallStatus` unused). |
| Desktop types | `cd desktop && npx tsc --noEmit -p tsconfig.json` | Passes. |
| Desktop tests | `cd desktop && npx vitest run` | 1,204 passed in 103 files (baseline 1,203; +1 schema floor). |
| Android JVM | `cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=~/Library/Android/sdk NDK_HOME=~/Library/Android/sdk/ndk/30.0.16248370 bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 616 passed, 0 failed (baseline 615; +1 `theSchemaIsAFloor`), including the shared patch cases. |
| iOS (targeted) | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<UrBudget-01>" -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test -only-testing:UrBudgetTests/BudgetPatchTests -only-testing:UrBudgetTests/EngineEditTests` | 13 passed, 0 failed (`BudgetPatchTests` 5 with the four new shared cases, `EngineEditTests` 8). The full iOS suite was not run. |

A full `urbudget-services` run earlier in the session failed once in `assistant::auth::tests::a_waiting_callback_is_taken_after_the_deadline`. That test passed alone and in the final run (section 9).

## 7. UI references

No interface was built in wave 1. The upgrade review, the F05 review and the update-required state are wave-2 client work (section 8).

## 8. Outstanding work and dependencies

- **`sync_merge.rs`** (01 wave 2): keyed subcategories, pair groups, loan merge units, X19 consent and the recovery copy (A11, A29, A35, X03, X19). Waits for 03a's subcategory and payee-pair contracts and 05's loan record shapes (`loan-records.md`).
- **`import_sync.rs`** (01 wave 2): retained lines and links (A12), and F05 on import matches that change reconciled entries.
- **Conflict viewers** (01 wave 2).
- **Client adoption and F05 screens** (wave 2, every platform):
  - the upgrade review (`Review.upgrade`, reasons, "older apps can't change this budget");
  - the F05 review (`Review.reconciled`);
  - the protection switch per account (`setReconciledProtection`);
  - the desktop history peek before Undo/Redo (Tauri has `edit_preview` for the draft; a desktop `history_peek` equivalent over the window's history is still needed);
  - update-required presentation from `Listing.updateRequired` and `Store::read_only` (L08 prompt).
- **Assistant proposal guards** (wave 2): proposals must run `edit_preview` and carry the approval. Today an assistant commit of a protected change is refused with `CONFIRM_RECONCILED:`, safely.
- **Review sections:** `Review.sections` exists and is in the key, but store previews don't yet take sections from 02–09; wire them when those owners publish their review parts.
- **Untranslated text:** the five new Rust messages in `inventory/01.md` fail `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` until translated (Gemini).
- **iOS:** only the patch and engine edit test classes ran. The full iOS suite is unexecuted in this wave.
- **Not done here:** `runtime.rs` scheduled posting never adopts; a schedule whose content would need schema 3 on a schema-2 file fails with `CONFIRM_UPGRADE:`. Content of that kind can only come from 03a/05 features, which adopt first.

## 9. Defects found

- **Flaky test, unrelated:** `assistant::auth::tests::a_waiting_callback_is_taken_after_the_deadline` failed once in a full `urbudget-services` run and passed alone. It depends on timing (it connects and races a zero deadline).
- **Fixed here (would have been a defect):** an adoption backup verified with a read-only connection left `-wal`/`-shm` files beside it in `backups/`. It now verifies with a connection that cleans up on close.
- None in other briefs' areas.
