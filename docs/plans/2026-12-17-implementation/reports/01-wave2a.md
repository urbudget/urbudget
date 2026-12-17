# Brief 01 · wave 2a report: sync, merge, imports and recovery

Requests 35, 36 and 50. All data in tests and fixtures is synthetic.

## 1. Branch and commits

Branch `worktree-agent-a06aa986049e78fee`, worktree `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a06aa986049e78fee`, on integration commit `1f7d5128` (fast-forwarded before starting).

| Commit | What |
| --- | --- |
| `25267e25` | Merge subcategories, payee pairs and loan records safely in sync (`sync_merge.rs` and its `labels`, `funding` and `feature_tests` submodules; `loan_records::validate_merge`) |
| `c7909a7e` | Verified recovery copy on protocols 1 and 2, the protocol-2 recheck after **Move to the new sync**, YNAB refresh (labels, F05, schema floor), Fresh Start preservation test |
| `daa0921b` | Conflict viewers on desktop, iPhone and Android; evidence tests for the case table |
| `49d0cb2f` | A review answered for this device keeps the cloud's version (X19), with an engine test |
| (this report) | Report and inventory |

## 2. Delivered

**Engine (`crates/urbudget-core/src/sync_merge.rs`, `sync_merge/labels.rs`, `sync_merge/funding.rs`)**

- **Subcategory definitions** merge as one keyed kind (`subcategory`, archived ones included, list order kept). A definition keeps the category it was made in: a version that moved it (an older or damaged writer) gets the base's parent back, with a note. Competing renames keep this device's name without a question.
- **Transaction money** (amount, lines, transfer, status) and **schedule templates** are compared without the line's `subcategoryId`. Labels then go back on corresponding lines: by `legId` when it is unique, otherwise by a proven unchanged structure (identical lines, or distinct category/transfer keys in the same order), otherwise one line each without leg IDs. A line whose parent changed never inherits the old parent's label. When a label change can't be placed on a line with the same parent (a move against a relabel, or ambiguous identity), the unit falls back to the existing money review.
- **Automatic label tie-break**: both devices set different labels on the same line (or the same payee or rule with the same parent): this device's label wins. An absent label is not a clear; an explicit clear is a change. Each replaced value is listed in the new typed `Merged::recovery` (`LabelLoss`), never inferred from notes, and cleared with the notes when the combination is discarded for a whole-version choice.
- **Payee and rule defaults** are one `categoryId`+`subcategoryId` group (`PAYEE`, `PAYEE_RULE`): different parents are one review per record showing each side's complete pair (“Dining” against “Food › Bakery”), so “Dining › Bakery” can't be saved. A same-name payee pair added on both sides stays one intact default (existing dedupe, now checked with a child).
- **Conflict paths**: line categories and payee/rule pairs read “Food › Coffee” per side; archived children “Coffee (archived)”; unknown ones “Food › Subcategory unavailable”; duplicate names get an ordinal.
- **Loans** (`loan-records.md#merge`): a transaction with loan evidence merges money, date, accounts, status, `loanAllocations`, `loanCharge`, `loanInterest`, `scheduleId`/`scheduledDate` as one unit (`LOAN_TRANSACTION`), showing date and what it pays. A loan with a payoff plan merges `payoffPlan`, `categoryId`, rate, payment, fees and rate history as one agreement (`PLANNED_LOAN`); legacy loans without a plan keep the field merge (X10).
- **Funding membership (X19)**: before any record merges, categories, their `LOAN` goal and target, and every loan funded from them on any side form connected decisions. When both sides changed one differently it is one `loan`/`funding` review. The answer puts the other side's link fields back to the base (a loan new there keeps its terms with funding off), so the merge takes the chosen side's exact set, never a union. Z already funded stays.
- **Coverage**: entries new on opposite sides that claim one scheduled occurrence (an automatic entry against a bank match, or two whole payments, or partials over the template amount) are one `loan`/`coverage` review; only the losing side's new entries are discarded. Partials that fit stay without a question.
- **Accepted graph validation**: after `domain::validate`, `loan_records::validate_merge([local, remote], merged)` refuses any loan-record issue neither version had (Unsupported always refused, Repair tolerated); a refusal becomes the existing whole-version review.
- **Restored definitions**: a subcategory one side deleted while the merged lines, templates, payees or rules still use it comes back at its place with its parent kept, with a note.
- **Schema floor**: the merged budget's schema is `format::floor(max(local, remote), merged, required(merged))`, also on the one-sided shortcut. Distinct features on two plain devices meet at schema 3; F11 alone stays at 2.
- F05 (`confirmReconciledChanges`) and F11 (`forecastTreatment`, `forecast_treatment::after_merge`) merge beside labels and loans unchanged.

**Services (`crates/urbudget-services/src/cloud/`)**

- **Recovery copy**: on protocol 1 (`sync.rs` `absorb`) and protocol 2 (`v2.rs` `process_budget`), when a merge settled labels or names for this device, or a review was answered with this device's side, the cloud's version is saved with `Store::sync_recovery_copy` after any pre-change local backup and before the merge is saved or uploaded. It reuses an identical verified copy already in Backups (a retry writes none), otherwise writes one with `backup_sync_version` (verified against retention). If it fails, nothing is saved and the cloud version stays pending. A note with the count and the Backups hint follows a successful merge. The whole-version path is unchanged.
- **Move to the new sync**: `sync_upgrade` now rechecks that the account is on protocol 2 when the move returns; otherwise it says the move didn't finish. Protocol 1 still refuses schema 3 at `seal_budget` (wave 1) and protocol 2 still raises the floor before sealing; envelopes and protocols are unchanged.
- A rejected or stale review still never advances the binding: the v2 path returns before saving or binding when conflicts remain (unchanged), and stale fingerprints re-ask (tests in core).

**Imports (`crates/urbudget-core/src/import_sync.rs`)**

- YNAB refresh strips this budget's labels from transaction lines and schedule templates before merging, then puts them back by YNAB's split ID (`extra.id`) or `legId`, or, without one, by position when the lines' parents are unchanged, and only on a line with the same parent. A YNAB update beside a label is no longer a conflict; genuine competing money edits are still reviewed, and the review shows this budget's side with its paths.
- **F05 on import matches**: YNAB's change to a reconciled posting in a protected account becomes one choice, `Reconciled transaction <id>` (keep this budget's record or take YNAB's), computed with `reconciled::impact`. Memo-only changes and unprotected accounts don't ask.
- The refresh keeps the file's schema floor (it started from YNAB's schema-2 clone before).

**Fresh Start**: the hooks from 03a (subcategories) and 05 (`loanPeriods`, unknown history keys) were already installed; a new test checks them together with F05, F11, a funded goal, a kept line's label and the floor across two Fresh Starts.

**Conflict viewers** (desktop `SyncConflicts.tsx`, iPhone `SyncConflictSheet`, Android `SyncConflictDialog`): the new kind and fields are named; `loanFunding`, `loanCoverage` and `loanPlan` values and a loan payment's date and due dates are read as words; paths need no client change.

## 3. Contracts published

- `urbudget_core::sync_merge::Merged { budget, conflicts, notes, recovery: Vec<LabelLoss> }`; `LabelLoss { kind: "transaction"|"schedule"|"payee"|"payeeRule"|"subcategory", id, field: "subcategoryId"|"name", local, remote }`; `Merged::needs_recovery_copy()`, `Merged::recovery_note()`. Any caller that saves a merge must keep the remote version first when `needs_recovery_copy()` (both cloud paths do).
- `urbudget_core::store::Store::sync_recovery_copy(&Budget) -> Result<String>` (reuse or write a verified portable copy; returns its path).
- `urbudget_core::loan_records::validate_merge(sides: [&Budget; 2], after: &Budget) -> Result<(), String>`.
- Sync conflict wire values (kinds `subcategory` and `loan`):
  - `funding/<category ids joined by +>`, field `funding`, values `{type:"loanFunding", categories:[{name, loans:[names]}]}`, about `{categories:[names]}`.
  - `coverage/<scheduleId>/<date>`, field `coverage`, values `{type:"loanCoverage", date, entries:[{payee, date, account, amount}]}`.
  - `loan/<accountId>/payoffPlan`, values `{type:"loanPlan", category, monthlyPayment, acceptedMonthly, mode, fundFromCategory, hasPlan}`.
  - `transaction/<id>/amount` money values may carry `date` and `loans:[{loan, dueDate, amount, charge}]`.
  - Line `category` values and payee/rule `categoryId` values are display paths.
- YNAB review path `Reconciled transaction <id>` with choices `local` / `remote`, field “reconciled entry, protected”.
- No new error prefixes; `CONFIRM_UPGRADE:`, `CONFIRM_RECONCILED:`, `STALE_PREVIEW:`, `CONFLICT:`, `UPDATE_REQUIRED:` untouched.

## 4. Shared-file edits outside my ownership

- `crates/urbudget-core/src/loan_records.rs` (05): added `validate_merge` only; no loan rule re-implemented.
- `crates/urbudget-services/src/runtime.rs`: one test only.
- `desktop/src/cloud.ts`: `SyncConflict.kind` gains `"subcategory"`.
- `android/app/src/main/res/values/strings.xml`: new `<!-- Brief 01 -->` block at the end.
- `web/`: no change.

## 5. Checks

| Check | Status | Evidence |
| --- | --- | --- |
| A11 | passed (engine and protocol 1) | `sync_merge::feature_tests::a11_additions_disjoint_edits_competing_labels_clears_and_renames_settle_without_asking` (additions in order; status clearing beside relabel in both directions; competing labels both orders keep this device's with one `LabelLoss`; explicit clear alone and against a relabel; two renames plus an archive; a genuine money conflict shows “Food › Coffee” and “Food › Tea”), `a11_two_devices_converge_after_two_further_syncs`, `labels_reattach_by_line_identity_and_never_by_position_alone`, `schedule_templates_settle_labels_beside_amount_edits`. Engine: `cloud::sync::tests::a_settled_label_keeps_the_cloud_version_in_backups_once` (other copy has the other label; both devices converge; next syncs upload nothing). Simultaneous repayments: existing `review_repayments` tests pass; not combined with labels. Protocol 2 service path: unexecuted (no in-process v2 transport). |
| A12 | passed in part | Imported match: `import_sync::tests::a_refresh_keeps_local_labels_on_the_same_lines_without_a_conflict` (labels kept by YNAB split ID and position, moved parent drops the label, definitions kept, floor kept), `a_competing_amount_is_reviewed_with_the_local_path`. Fresh Start: `fresh_start::tests::two_fresh_starts_keep_every_new_feature_and_unknown_history_together`. Backup/reopen, stale-revision edit and rollback to a compatible reader: wave 1 tests (re-run, pass); not re-tested with labels. |
| A15 | blocked | Needs the published older clients (desktop 1.0.20, iOS 1.0.10, Android 1.0.11) and phone editors. Merge half: `a_definition_keeps_its_parent_against_a_damaged_writer`; refusal half: wave 1 L08/X02 tests. |
| A19 | passed in part (merge) | Pair review and clears: `a29_payee_and_rule_pairs_are_reviewed_as_complete_pairs`; unknown fields kept (`a29_same_name_payee_additions_keep_one_intact_default` keeps `futureKey`). Old desktop and phone rule edits: blocked on older builds and 03a's editors. |
| A29 | passed (engine) | `a29_payee_and_rule_pairs_are_reviewed_as_complete_pairs` (both starts, both directions, each answer: never Dining › Bakery), same-parent labels settle, rename beside new child merges, `a29_same_name_payee_additions_keep_one_intact_default`. |
| A35 | passed in part | `a_settled_label_keeps_the_cloud_version_in_backups_once`: local unchanged; unwritable Backups: absorb fails, revision and sync base unchanged; retry: one copy equal to the cloud version with the other label, one note; repeated copy request reuses it; next syncs: no copy, no upload. Whole-version fallback: `a_discarded_combination_keeps_neither_its_notes_nor_its_recovery_list`. Not done: an isolated restore of the copy (its content is compared instead); the protocol-2 path. |
| X03 | passed in part | `x03_two_devices_adopt_a_loan_plan_and_subcategories_and_both_survive` (schema 3, both features, no recovery, clean, converges); `x03_two_claims_on_one_occurrence_are_reviewed_and_fitting_partials_stay`; `loan_payments_merge_money_date_and_allocation_as_one_unit`. Third device clearing while a bank import matches (bank ID, no duplicate charge): unexecuted. |
| X19 | passed (engine and protocol 1) | `x19_two_offline_links_to_one_category_are_one_choice_with_exact_outcomes` (with and without Z; both orders; `local` keeps X and restores Y to its base category with funding off; `cloud` the reverse; Z kept; unrelated edits merge; `inspect` clean; second merge clean; stale answer re-asks; unanswered stays pending; wildcard). Engine: `two_offline_loan_links_are_one_choice_and_keep_the_other_version` (nothing saved before the answer; exact membership; one copy of the cloud version; next syncs clean). Protocol 2: unexecuted. A later combined plan's own confirmation is 05/06's editor. |
| X01 (sync) | passed in part | `x01_distinct_features_on_two_plain_devices_converge_at_schema_3_and_f11_alone_stays_2`; `f05_and_f11_and_labels_survive_a_combined_merge`; `runtime::tests::a_sync_save_clears_history_and_an_unchanged_sync_keeps_it` (sync save 3 / — → 4 / 3). |
| X02 (sync) | passed in part | Protocol 1 refusal re-run (`protocol_1_case_table_file_versions_and_cloud_head`). The recheck after the move (`sync_upgrade`) is code only: it needs the server; unexecuted. Stale conflict screen, declined move, pending receipt: unexecuted. |
| X10 | passed | Full suites pass unchanged; legacy loans merge by field (`a_planned_loan_merges_as_one_agreement_and_a_legacy_loan_by_field`); a plain YNAB refresh stays at schema 2; ordinary protocol-1 sync in the case table. |
| L08 (sync) | passed in part | Wave 1 tests re-run and pass. Nothing new in this wave. |
| L09 (sync) | passed in part | Refusal over protocol 1; YNAB refresh keeps the upgraded format (`a_refresh_keeps_local_labels...` asserts schema 3); conflicting offline plans (X19). Second-device protocol-2 download and an explicit account upgrade: unexecuted. |
| X23 (sync) | passed in part | F11 alone stays at schema 2 through merge (X01 test). The adoption prompt is 01 wave 2b. |

**Case table.** File versions are `user_version` / `metadata.budget_schema` (“—” = no column). History depth is the runtime's (Undo, Redo).

| Case | Test | File before → after | Cloud head | Backups / recovery copies | History depth |
| --- | --- | --- | --- | --- | --- |
| Ordinary (protocol 1) | `protocol_1_case_table_file_versions_and_cloud_head` | 3 / — → 3 / — on both devices | 1 → 2 (one upload, one download) | not counted | not in harness |
| Unchanged-budget sync | same (writes nothing: revision unchanged); history from `a_sync_save_clears_history_and_an_unchanged_sync_keeps_it`, where the no-op is modeled as no write | 3 / — → 3 / —, revision unchanged | 2 → 2, nothing sent | none | (2, 0) → (2, 0) |
| First adoption by a sync save | `a_sync_save_clears_history...` | 3 / — → 4 / 3 | — | not counted | (2, 0) → (0, 0) |
| New-format refusal (protocol 1) | `protocol_1_case_table...` | 4 / 3 after local adoption; unchanged by the refusal | 2 → 2, `seal_budget` refused (“Move to the new sync…”) | — | — |
| Cancel (review unanswered) | `two_offline_loan_links...`, core X19 | revision unchanged (nothing saved) | unchanged | 0 | — |
| Undo / redo | wave 1 `undo_and_redo_of_a_protected_reconciled_change_are_reviewed_first` (passes); sync save clears both stacks | — | — | — | (0, 0) after a sync save |
| Restore | wave 1 `format::storage` restore test (passes) | 3 / — → 4 / 3 | — | 1 pre-restore | — |
| Old open connection | wave 1 test (passes) | writes refused by `storage_v4_*` triggers | — | — | — |
| Old remote writer | `a_definition_keeps_its_parent_against_a_damaged_writer`, A29 | merge only | — | — | — |
| Unexpected version | wave 1 `a_file_from_a_newer_app_is_only_read`, `UPDATE_REQUIRED` tests (pass) | 5 / — and 4 / 4 unchanged | — | 0 | — |
| Recovery-copy failure | `a_settled_label_keeps_the_cloud_version_in_backups_once` | revision unchanged, sync base stays 1 | unchanged until retry | 0 → retry 1 → re-request 1 | — |
| Two offline loan links | core X19; `two_offline_loan_links...` | file unchanged until answered | one upload after the answer, then unchanged | 1 (cloud version) | — |

## 6. Tests run

All on the final code unless noted.

| Suite | Command | Result |
| --- | --- | --- |
| Rust core + services | `cd crates && CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | Core lib 826 passed, 1 failed (expected), 2 ignored; core integration 52 passed; services lib 321 passed; services integration 14 passed. |
| Expected Rust failure | `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used` | Also lists my seven keys (inventory/01.md wave 2a). |
| New Rust tests | as above | 24: `sync_merge::feature_tests` 16, `import_sync` 3, `fresh_start` 1, `cloud::sync` 3, `runtime` 1. |
| Desktop | `cd desktop && npx tsc --noEmit -p . && npx vitest run` | tsc clean; 1,235 passed, 13 failed: `src/i18n/catalog.test.ts` in 13 languages (expected; includes my eight keys). New: one test in `SyncConflicts.test.tsx`. Desktop code unchanged since. |
| Android JVM | `cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=~/Library/Android/sdk NDK_HOME=~/Library/Android/sdk/ndk/30.0.16248370 bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 651 run, 1 failed: `StringResourcesTest.everyStringIsTranslated` (expected; includes my nine keys). `SyncConflictSummaryTest` 4/4 including the new one. Run at `daa0921b`'s Android code. |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination 'generic/platform=iOS Simulator' -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- build` | BUILD SUCCEEDED (compile only). No iOS test was run: `SyncConflictSheet` is private and has no test; I didn't boot a simulator. |
| Tauri | — | Not touched; not run. |

## 7. UI references

From `ui-references.md` row 19 “Sync conflict viewer” (not captured: no real conflict was available, so the existing code was reused directly).

| Platform | Reference | Reused | New |
| --- | --- | --- | --- |
| Desktop | `SyncConflicts.tsx:SyncConflicts`, `cloud.css` `.sync-conflict-*`, `Modal` | The same rows, radio options and value text; `pre-line` value text carries the multi-line loan values; `money`, `formatDate`, `list` formatters | No component; `loanValue` formatter and field labels |
| iPhone | `AccountSyncView.swift:SyncConflictSheet` (`Section` rows, `LabeledContent`, segmented `Picker`) | Same sections and pickers; `Money.format`, `Dates.shortDay` | `fieldName`, `describeLoan` helpers |
| Android | `ui/CloudScreen.kt:SyncConflictDialog` (`FormDialog`, `Choice`) | Same dialog rows and choice; `Money.format`, `Money.date` | `syncConflictField`, `describeLoanConflict` helpers |

Light/dark, large text and RTL follow the existing components (no new styling). Not visually checked (the lead runs visual checks).

## 8. Outstanding work and dependencies

- **Protocol 2 end to end**: the v2 recovery copy, kept-local copy and the `sync_upgrade` recheck are code-reviewed and mirror the tested protocol-1 path, but there is no in-process v2 transport; they need the lead's two-device run against a local web worker.
- **Older-client checks** (A15, A19, X02 old paths, L09 second device): need the published older builds; not run.
- **Isolated restore of a recovery copy** (A35): content is compared; restoring it through Backups is not exercised.
- **X03 third device** clearing a purchase while a bank import matches it: unexecuted.
- **Coverage review limits**: waiver-against-payment and two schedules for one due period are not detected as coverage conflicts; they still merge as records and `validate_merge` refuses new loan-record issues.
- **YNAB refresh**: definitions whose parent YNAB deleted are kept (their labels read as unavailable); no repair prompt. “Replace from YNAB” wording about lost local detail is unchanged (03a/04's surface).
- **Viewer wording for F05**: “Ask before reconciled entries change” should be aligned with the F05 switch label when 01 wave 2b adds it.
- **Translations**: the keys in `inventory/01.md` (wave 2a section).
- **Not mine, as briefed**: adoption and update-required UI, F05 dialogs, guarded Undo UI (01 wave 2b); loan writes and the combined-plan confirmation (05/06); Forecast (07).

## 9. Defects found elsewhere

- None blocking. Note for 03a: `subcategories::validate_lists` doesn't check that a definition's parent exists, so a definition left by a deleted parent (YNAB refresh, or an old writer) is stored as is; it reads as unavailable.
