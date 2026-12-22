# Simple sync implementation and verification

> Historical results. The [follow-up implementation](2026-12-21-sync-architecture-audit/implementation.md) changes the append rule, receipt verification, funding operations, claim replay and Undo diagnostics.

21 December 2026 · [Design](2026-12-21-simple-sync.md) · [Original review](2026-12-21-ordered-edits-review/README.md) · [Protocol](../../web/SYNC_V2.md#what-each-encrypted-update-contains)

**The encrypted action stream is enabled only on the local test Worker.** No production deployment, database migration or feature switch was performed. A production build of the native service excludes the historical merger. The historical comparison code remains in the repository as test fixtures.

## Atomic writes, receipts and Undo

- **One explicit edit per save.** The [native writer](../../crates/urbudget-core/src/ordered_edits/actions/writer.rs) records the affected records, field assignments, removals, entries and ordering instructions. A workflow can still calculate a complete candidate. The [local write check](../../crates/urbudget-core/src/ordered_edits.rs#L360) applies the recorded action before committing. A disagreement aborts the save. The inverse is local history. A full replacement and a scheduled save go through the same check. The status shortcut verifies the single changed row.
- **One durable receipt per edit.** [Migration 0023](../../web/migrations/0023_sync_edit_receipts.sql) stores the ID, budget version and ordinal inside the budget incarnation. The server rejects a repeated edit ID in a new operation. Replaying the original request returns its receipts. A page contains at most 512 whole saves. The client checks every ID and ordinal before retiring the matching journal prefix.
- **Undo protects later edits.** [History](../../crates/urbudget-services/src/edit_history.rs) remembers the revision that created each action. Only Undo can withdraw that exact unpublished row. An ordinary reversal and Redo each get a new ID. After handoff the inverse carries the last writers it observed. The [engine](../../crates/urbudget-core/src/ordered_edits/actions/owners.rs) skips the whole inverse when any protected field has a newer writer. The encrypted checkpoint retains those IDs through compaction. A receipt beyond a gap preserves a separate optimistic view until the missing pages arrive.

## How to explain a result

A user clears transaction T on a phone while a computer changes T’s memo. The phone records a write to the status of the current account leg. The computer records a write to the memo. The database determines which encrypted request commits first. Applying both writes keeps both changes. If the devices both edit the memo, the later accepted write wins. A stale memo edit cannot restore a deleted purchase.

For a specific budget, start with the last applied version, then inspect the unacknowledged request and remaining queue. The [read-only diagnostic command](../../web/scripts/sync-v2-state.mjs) reads a consistent SQLite snapshot. It projects counters and delivery state without printing the budget or draft contents.

```sh
node web/scripts/sync-v2-state.mjs /path/to/budget.sqlite3
```

For a queued edit, `editId` identifies the action and `conditional` marks an inverse or Redo. A developer can look up a delivered edit with the scoped [receipt route](../../web/SYNC_V2.md#what-each-encrypted-update-contains). A receipt proves the edit reached the stream. An inverse can subsequently have no effect when its expected writer no longer matches.

If the server accepted version 12 while a device had version 10, the receipt retires the delivered prefix. Its applied version remains 10. The device fetches 11 and 12, applies its pending work once, and saves the result and cursor in the same transaction. The test for this case closes the file after the receipt, reopens it, rejects a download through 11 and saves another edit before accepting 12.

## What changed in each phase

| Phase | Implementation and evidence |
| --- | --- |
| 1. One real edit | [Transaction command](../../crates/urbudget-core/src/commands.rs#L126) expands only supplied properties and explicit removals against the persisted record. [Storage tests](../../crates/urbudget-core/tests/ordered_storage.rs) inspect the clear payload, cover six orders and split the same actions across different pages. |
| 2. All writers | [SQLite write boundary](../../crates/urbudget-core/src/store.rs#L737) records one action and local inverse in the same transaction as the saved change for an enrolled file. [Engine application](../../crates/urbudget-core/src/ordered_edits/actions.rs#L567) handles keyed lines, field removals and linked records. [Publication check](../../crates/urbudget-core/src/ordered_edits.rs#L610) refuses to transmit a page that does not reproduce its saved revision. |
| 3. Delivery | [Native transport](../../crates/urbudget-services/src/cloud/v2.rs#L226) reads the missing pages. [Worker publication](../../web/src/sync-v2/repository.ts) serializes appends in D1. [Receipt handling](../../crates/urbudget-core/src/sync_storage.rs#L1081) keeps a gap distinct from an applied cursor. The same delivery loop serves desktop, iOS, iPadOS and Android. |
| 4. Conversion | [Migration 0022](../../web/migrations/0022_sync_actions.sql) keeps the parent object reachable and persists receipts through checkpoint rotation. The first conversion and every replacement checkpoint require an exact parent. The local writer fence is installed on first journal append or first receipt of an action stream. |
| 5. Removal and testing | The application no longer calls the three-budget reducer. Historical manual resolution fixtures are gated by test configuration in [sync_merge.rs](../../crates/urbudget-core/src/sync_merge.rs). The [regressions](../../web/scripts/sync-v2-actions.mjs) run in [CI](../../.github/workflows/sync-v2.yml) in three delivery modes. |

### Which code owns a write

| Source | Atomic unit | Test coverage |
| --- | --- | --- |
| [Desktop](../../desktop/src/steps.ts), [iOS and iPad](../../ios/UrBudget/Core/BudgetStore.swift), [Android](../../android/app/src/main/java/app/urbudget/nativeapp/BudgetEditGuard.kt) | One editor save. A clear includes the leg and generation. Changing a memo leaves other fields alone. | Native editor suites, sparse command tests, FIELD-MERGE |
| [Commands](../../crates/urbudget-core/src/commands.rs) and [workflows](../../crates/urbudget-core/src/workflows.rs) | The resolved changes from one command sequence, including targets, assignments, transfers, repayments, classification and bulk actions | Core workflow suites, ordered storage and actual three-client tests |
| [Imports](../../crates/urbudget-core/src/bank_import.rs), [SMS](../../crates/urbudget-core/src/sms_import.rs) and scheduled work | Selected records and associated evidence or import IDs commit together | FACTS, MATCH, REIMPORT, Android lifecycle instrumentation, schedule tests |
| History, direct saves and recovery | One explicit action for the saved revision, with ownership checks for Undo and Redo. Restricted local checks remain active during Undo. | UNDO1, UNDO2, rejection, restart, and rollback tests |
| Initialization, restore and migration | Exact checkpoint and incarnation. Receiving a page cannot enqueue a duplicate action. | Real Worker protocol and mixed-version tests |

## Six reported failures

Each case ran on a local Worker with three native client processes, a restart and final convergence checks. The checks reject outstanding work, review requests and unexpected sync errors.

| Failure | What the regression requires |
| --- | --- |
| Split endpoints collide | ENDA, ENDB and REPAIR retain a valid route. A correction and the next purchase reach the observer. |
| One line becomes a split or legacy twins diverge | SINGLE, TWINS and FRESH retain the edited category and independently added line. FRESH verifies the original ID survives. |
| A line correction races another insertion | ADD and INSERT preserve independent line amounts and all inserted IDs. The total follows the surviving lines. |
| Withdrawn bank claim evicts a valid one | MATCH, REIMPORT and GROUPED preserve the eligible owner, its inferred status and duplicate detection. |
| Repeated move clears a decision | SAME preserves a clear on an identical destination. AWAY prevents a stale clear following a move away and back. |
| Two offline Undos erase a remote memo | UNDO1 and UNDO2 assert the unsent queue is empty before the next save and the remote memo survives. DELIVERED covers newer, independent and changed-back fields. SAME-VALUE confirms the open app receives the revised token and loses stale Undo even when the displayed memo stays the same. REDO checks fresh identities. CHECKPOINT-UNDO exercises a conditional inverse after 34 unrelated edits. |

RETENTION also takes a follower offline across checkpoint rotation and checks that exactly one readable pre-upgrade backup remains after 36 updates.

## Verification on this Mac

| Suite | Result |
| --- | --- |
| Rust workspace | 2,103 passed, four timing tests ignored. The services library also passed a production dependency check without test support. |
| Web type check and Worker | 468 passed. The real local Worker also passed migration, key reset, immutable retry, restore and fencing. |
| Regression matrix | 29 cases with live notifications, 29 with live off and 25 using protocol 1. Earlier ordered suite passed 14, 14 and 13 cases respectively. |
| Native delivery | 10 preflight, 20 mixed-version and broader application scenarios, and 19 live, batching and HTTP repair scenarios passed. The racing append test waits for each device to see both writes, including the publisher. |
| Desktop on macOS | TypeScript build, 1,790 UI tests and 13 Tauri tests passed. One UI test and three Tauri benchmarks skipped. |
| iPhone and iPad simulators | 706 tests per simulator, including two skipped performance checks each. Zero failures. |
| Android | 880 unit tests passed. API 37 emulator exercised locked edits, SMS import, background work, queue drain, deletion and restoration. |

One unrelated sign-in callback test timed out during two parallel workspace runs. It passed 12 isolated runs and both serial workspace runs. The desktop documentation check passed on rebuild after a missing local Rust artifact. The final same-value refresh adjustment was tested through the shared service, three-client tests and rebuilt native clients.

The [release workload](2026-12-21-ordered-edits-review/replay.rs) used the actual SQLite store and a remote rename. One memo edit was 169 bytes of action JSON at both 1,000 and 10,000 transactions. On 10,000 transactions the median time for local replay was 5.98 ms for one edit, 5.83 ms for ten and 8.15 ms for fifty. These measurements exclude encryption, HTTP and rendering.

## Release limits

- The initial upload of a local budget is a checkpoint. Individual receipts cover updates to enrolled budgets on a Worker advertising edit receipt support. Workers require migrations 0022 and 0023. One encrypted request still carries multiple edits. The server sees opaque edit IDs and positions.
- Legacy protocol 1 uses snapshot receipts. A snapshot can reveal differing values but cannot prove that a value changed away and back between reads. This guarantee starts with the action stream. Transactions keep their existing line IDs, with deterministic IDs assigned to legacy lines on first edit.
- Clients retain the current writer for each property, including removed properties. The metadata grows with the number of distinct paths. The replay workload measures pending actions and excludes large long-lived ownership maps.
- An older executable can refuse to start on an already converted local file. Keep compatible builds available. Turning off new conversions leaves existing streams writable. A binary downgrade cannot undo the conversion.
- Testing used synthetic accounts, local Workers, macOS, Apple simulators and an Android emulator. Windows, Linux, physical devices, hosted staging and production were not exercised. No multi-user permissions were enabled.

Production conversion remains off. Validate the hosted migration and the remaining device and OS matrix before rollout.
