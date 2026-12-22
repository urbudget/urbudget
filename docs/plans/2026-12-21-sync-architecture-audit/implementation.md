# Atomic sync implementation and verification

21 December 2026 · [Follow-up on operation boundaries and ownership](operations.md) · [Original audit](README.md) · [Protocol](../../../web/SYNC_V2.md) · [Regression cases](../../../web/scripts/sync-v2-atomic.mjs)

**All six reported failures passed their local regression checks.** The production configuration was left alone. This report covers a working tree with other ongoing changes. It does not certify a release binary or a deployed environment.

## What happens to a save

1. The shared engine resolves a save against the local revision. The [writer](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs) records one ID, the affected fields, structural dependencies and any ordered funding commands. SQLite commits the budget, journal entry and inverse together. An unsaved draft remains outside this journal.
2. The [native service](../../../crates/urbudget-services/src/cloud/v2.rs) freezes up to 512 complete edits in their original order. A retry after an unknown result resolves the frozen attempt first. Repackaging preserves each action ID and proof.
3. The [Worker](../../../web/src/sync-v2/repository.ts) checks the current parent at prepare and commit. The database stores the ordered receipt with the head change. A stale sender catches up and retries the remaining edits automatically. WebSockets, reconnects and periodic repair all wake the same HTTP reader.
4. The [engine](../../../crates/urbudget-core/src/ordered_edits/actions.rs) runs one action at a time. The last accepted ordinary set wins on that field. Two separate purchases remain separate. A later reconciliation blocks an incompatible Undo. The server sees opaque IDs, proofs and encrypted content.
5. The [store](../../../crates/urbudget-core/src/ordered_edits.rs) advances the verified prefix and retires exactly the edits it can account for. The visible budget consists of that prefix plus each remaining pending edit once. A superseded edit can be explained from the local receipt. There is no sync review workflow.

## Changes by phase

| Phase | Change | How it was checked |
| --- | --- | --- |
| 1. Contain stale publication | Every delta and checkpoint requires its exact parent. The client authenticates format 8 ancestry. The old gap reader remains for outstanding older deliveries. SQLite writer capability 9 protects upgraded files. | Prepare on B, commit A first, release B. Verify automatic retry, an unrelated following purchase, equal budgets, clean queues and a readable third client. |
| 2. Record the operation | [Funding commands](../../../crates/urbudget-core/src/workflows.rs) emit explicit sets or one relative movement at execution. Quick Assign records its confirmed amounts. Other writers use the same field writer over prepared database rows and their before-images. | Two different moves and two identical moves retain both legs and history. A mixed batch preserves set, move, set order. Six save, import and restore entry points emit the same fields. An accepted assistant move replays over another device’s intervening assignment without replacing it. |
| 3. Apply one action | Structural dependencies use final membership. A save that would remove the last split or fund a retired target is superseded as a unit. An independent purchase retains its required definitions. Displaced bank evidence survives a checkpoint and can become active again. | Structural races, opposite orders for an empty account removal and a purchase, both bank batching patterns and a [serialized checkpoint replay](replay.rs). |
| 4. Recover and undo | ID and content proof identify a delivered edit across attempts. A restored queue is filtered against the verified prefix before replay. Unsent Undo withdraws the exact tail under the write lock. Published Undo checks writer IDs and dependent evidence. | Restored an earlier device image, added a new offline purchase and kept the later remote memo. Tested missing, swapped and invalid receipts, draft survival, restart, same-value edits and a later reconciliation. |
| 5. Diagnose and prevent recurrence | The local receipt records version, ordinal, revision, outcome, paths and observed writer changes. Skipped actions retain their input. The [read-only tool](../../../web/scripts/sync-v2-state.mjs) shows counts, reasons and blocking writer IDs without printing financial data. The [CI workflow](../../../.github/workflows/sync-v2.yml) runs the regressions. | Assert the specific blocking writer and recoverable skip reason. Replay 513 saves in groups of 1, 31, 32, 33, 511, 512 and 513 across serialized checkpoints. Compare final budget, writers and the unchanged outbox. |

## Local verification

| Surface | Observed result |
| --- | --- |
| Rust core and services | 1,306 core tests passed with two ignored. All 358 service tests, 83 focused sync tests and 74 additional integration tests passed. |
| Web and Worker | TypeScript and 469 tests passed. Local D1 and R2 migration, receipt replay, reset and upload interruption checks passed. |
| Three native processes | 13 audit regressions passed in each of three modes. The existing 29 action cases and 14 ordered cases passed with live enabled and disabled. Four migration and field checks passed on the current build. The optional older executable was unavailable. |
| WebSocket delivery | 15 cases passed twice after one initial seven-second timeout waiting for a racing commit during other builds. No timeout was increased. Ten receipt, draft and register preflight checks passed. With live disabled, periodic HTTP repair delivered a missed change in 31 seconds. |
| Account and budget lifecycle | 35 checks passed, including a 5,000-transaction budget, restoration, key reset, a switch between accounts and concurrent deletions. |
| Desktop | TypeScript, 1,776 UI tests and six Tauri tests passed on macOS. One UI test was skipped. TypeScript and 142 targeted tests passed again after the assistant edit change. |
| iPhone and iPad | On each simulator 703 tests ran, including two skipped, with zero failures. |
| Android | Native debug builds succeeded for both project ABIs. JVM reports cover 874 tests with zero skips or failures. |

The cross-device tests use independent native processes and SQLite files with a local Worker and synthetic accounts. The collision cases force a specific order by triggering sync explicitly. The WebSocket suite separately exercises automatic wakeups. The shared code is tested through native host builds and simulator tests. This does not measure background delivery on physical phones.

The assistant now returns [funding steps](../../../crates/urbudget-services/src/assistant/proposals.rs) with a rechecked proposal. [Desktop](../../../desktop/src/App.tsx) and the [native service](../../../crates/urbudget-services/src/runtime.rs) keep the original movement legs. A preview of 20,000 plus 1,000 represented a relative move. Replaying it after an independent 400 increase gave 21,400. An approved Quick Assign plan still sets the specific amounts shown on its card.

The service test run also uncovered an unrelated stale help label. The desktop reimbursement guide now describes the actual button showing the amount. The existing label assertion remains enabled. A zero-deadline loopback sign-in callback test timed out once during concurrent platform builds and passed in the full serial service run. Its implementation and timing were unchanged.

## Repeating the checks

Run the [regression commands](../../../web/SYNC_V2.md#ordered-edit-regression-tests) with local test dependencies. The [CI workflow](../../../.github/workflows/sync-v2.yml) also runs real Worker fault injection. Run these additional commands from the project root for the other results in this report.

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core -p urbudget-services --features test-support --lib -- --test-threads=1
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-core -p urbudget-services --features test-support --test historical_live_sync_merge --test sync_changes --test bank_edit_atomicity --test bank_transfer_targets --test sync_v2_library --test clearing_consistency --test release_regressions --test faults --test loan_write_paths --test sms_import
node web/scripts/sync-v2-checks.mjs --only X02,FIELD-MERGE,FACTS,FACTS-REBASE --live-off
node web/scripts/sync-v2-instances.mjs --preflight --live-off
node web/scripts/sync-v2-instances.mjs --live-off
node web/scripts/sync-v2-instances.mjs --rounds 35 --large-transactions 5000
```

## Boundaries and release gates

- Database persistence still computes changed rows from resolved command results for general edits and whole-budget imports. The field writer uses those rows and their before-images. Funding has explicit operation semantics. The delivery service never reconstructs a move from balances. Future relative operations should have an explicit command and an independent replay test.
- A dirty pre-journal file can import its saved changes once. A modern file with missing original edits stops with `JOURNAL_MISSING`. A legacy receipt without a matching proof cannot retire an ambiguous restored edit. Keep the original file and verified ancestry intact on integrity errors. No automated repair of a previously corrupted remote stream was attempted.
- The local trace covers this device's acknowledged saves. It is not a complete historical audit log for every device. Older snapshot versions cannot prove a change away and back between observations. Full writer protection starts with the action stream.
- Before conversion, run the CI matrix on Windows and Linux, a real older client upgrade, hosted staging migration, and physical-device suspension and reconnect checks. Measure oldest pending age, blocked cursor duration, retry count and catch-up time under contention. Verify a reversible enrollment stop separately from the notification switch. Existing converted budgets still need compatible readers.
- No production migration, flag change, account operation or sharing rollout was performed. No multi-user access was introduced.
