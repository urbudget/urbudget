# Sync compatibility and the next engine changes

21 December 2026 · [Subsequent implementation and release checks](implementation.md) · [Current regression evidence](post-review/remediation.md) · [Protocol guide](../../../web/SYNC_V2.md)

**Decision. Keep the ordered delivery design. Simplify the software that authors edits, selects a format and prepares an upload.** The most valuable performance work starts at the local save. A wider financial cache should wait until a calculation cannot mix revisions.

This review used the working tree based on `fd2641fd7ecf`. The tree contains uncommitted changes. I inspected the code, checked normal build dependencies, ran isolated local clients and exercised the optimized Rust library. No deployed configuration, production account counts or signed binaries were inspected.

## 1. What actually runs

| Layer | Evidence | Implication |
| --- | --- | --- |
| Account API | The [Worker](../../../web/src/index.ts#L125) mounts both v1 and v2. [V1 middleware](../../../web/src/sync.ts#L97) rejects accounts already on v2. The [current client](../../../crates/urbudget-services/src/cloud/sync.rs#L326) sends budget sync through v2 and retains upgrade handling for v1. | Old clients can still write v1 data for unmigrated accounts. Deleting v1 routes requires a migration decision. |
| Retired merger | The 7,036 lines in `urbudget-core/src/sync_merge/*.rs` include the old implementation and its tests. [The module gate](../../../crates/urbudget-core/src/sync_merge.rs#L108) and [the legacy test writer](../../../crates/urbudget-services/src/cloud/mod.rs#L6) require tests or `test-support`. The normal desktop, iOS and Android dependency graphs did not enable that feature. | This adds maintenance and review cost. The file count does not describe shipping binary size. Current code still uses the outer result, backup and reporting helpers. |
| V2 publication | [Sender](../../../crates/urbudget-services/src/cloud/v2.rs#L2196) and [codec](../../../crates/urbudget-services/src/cloud/sync.rs#L151) can produce plain checkpoints, ordered checkpoints, action checkpoints, and format 10 checkpoints or deltas. The [reader](../../../crates/urbudget-services/src/cloud/v2/read.rs#L20) also executes older action deltas. | These paths affect running code. Current clients normally publish a checkpoint in the intermediate actions mode. Support for reading old action deltas does not imply the current sender generates new ones. |
| Private replay | [Journal version 6](../../../crates/urbudget-core/src/ordered_edits/actions.rs#L948) coexists with older save semantics. [Writer capability 14](../../../crates/urbudget-core/src/format.rs#L39) fences local database writes. | Neither counter is an additional network protocol. Queued edits, frozen attempts and old files can outlive a server deployment. |
| Notifications | [Bootstrap](../../../web/src/sync-v2/index.ts#L72) advertises live notifications independently of the encrypted writer. Effects currently require both action and effects switches. | Turning on WebSockets alone can still leave every update carrying a full budget. |

The [checked-in deployment defaults](../../../web/wrangler.jsonc#L55) enable v2, disable live and fast saves, and omit the action and effects switches. The [local defaults](../../../web/wrangler.sync-v2-local.jsonc#L12) enable all of them. An already promoted stream retains its format. Confirm the actual bootstrap response and distribution of budget formats before estimating how many people use any path.

### Local writer experiment

I copied the QA launcher into a temporary directory, enabled the intermediate configuration explicitly and observed only writer tags and declared encrypted payload lengths on successful prepare requests. The Worker and client code were unchanged. Three native service processes had separate SQLite files. The same three scenarios were `bank-moved`, `route-false` and `replay-newer`.

| Worker settings | Results | Nine update preparations in those three cases | Sum of declared payload bytes |
| --- | --- | --- | ---: |
| Actions off, effects off, live off | 3/3 | 9 ordered checkpoints | 6,971 |
| Actions on, effects off, live on | 27/27 in the full decision suite | 9 action checkpoints | 5,379 |
| Actions on, effects on, live on | 3/3 | 3 effects checkpoints, 6 effects deltas | 3,322 |

Every sampled creation used a plain checkpoint. All 101 update preparations across the 27 intermediate-mode cases used `actions-base-1`. Counts refer to accepted preparations, not unique committed user edits. The byte totals exclude creation, headers and other traffic. These small synthetic budgets establish path selection, not expected production savings.

The [standard launcher](../../../web/scripts/sync-v2-local.mjs#L52) toggles actions to get compatibility mode. Its [mode assertion](../../../web/scripts/sync-v2-checks.mjs#L1080) checks actions and live, omitting effects. Add assertions for actual writer tags, including creation, promotion, rotation, restore and a pause after promotion. Keep a dedicated intermediate-mode case until that writer is retired.

## 2. The highest-value performance finding

I adapted the [atomic-operation fixture](../../../crates/urbudget-core/tests/atomic_operations.rs) outside the repository. For each size I created a fresh file with two-split postings, changed only the memo on one transaction using `saveTransaction`, and checked the resulting row. The linked run also resolved and verified its effects page. The measurement used the optimized Apple Silicon core library. Values are medians of three samples per size after one warm-up round.

| Postings | Local save without a cloud binding | Local save with a binding | Resolve and verify separately | Raw effects JSON |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 3.4 ms | 5.7 ms | 1.1 ms | 201 bytes |
| 10,000 | 31.7 ms | 42.6 ms | 11.1 ms | 201 bytes |
| 50,000 | 163.7 ms | 213.2 ms | 58.6 ms | 201 bytes |

The page held one operation group throughout. File setup, payload sealing, network, UI and device scheduling are excluded. A separate full summary at 50,000 rows took about 23 ms. These measurements do not isolate the cost of each internal step. They do show why optimizing financial calculations alone would leave much of the cost.

The [command path](../../../crates/urbudget-core/src/commands.rs#L1061) clones the budget and captures a patch and inverse. The [commit path](../../../crates/urbudget-core/src/store.rs#L1552) can verify an authored edit even without a binding. [Entry resolution](../../../crates/urbudget-core/src/ordered_edits.rs#L663) replays the action, compares the whole result and captures another patch. [Publication](../../../crates/urbudget-core/src/ordered_edits/effects.rs#L275) independently verifies installation. The [sender](../../../crates/urbudget-services/src/cloud/v2.rs#L2280) can then prepare a full encrypted checkpoint just to compare its size with a delta. Even the [delta encoder](../../../crates/urbudget-services/src/cloud/v2.rs#L400) starts by cloning the budget.

Preserve the independent verification while changing the representation. Measure allocations, rows visited, SQLite time, calculation time, encoding time, peak memory and actual bytes independently. Include one edit, a mixed bulk selection, a large import, a category replacement and a cold device catching up.


## 3. Review of the six proposals

### Explicit operations — keep and narrow

The [command writer](../../../crates/urbudget-core/src/ordered_edits/actions/writer.rs#L221) still funnels planning, categories, payees, schedules, account changes, loans and reconciliation through a common patch adapter. A patch can reconstruct changed values. It cannot distinguish omission from an explicit equal write. A local replay comparison cannot discover that omission either, because both produce the same visible budget.

Start with a sparse scalar edit, a bank relationship and a funding move. Decode each command once into explicit targets, values, guards and independent groups. Use one typed executor to produce accepted writes, prior values, dependencies and a reason for skipped groups. Derive SQLite updates, UI patches, private Undo and public effects from that execution. Preserve separate decisions when a single UI save changes several independent fields. Re-execute pending work only when its accepted parent requires it. A recipient installs the accepted result.

Keep the current validation alongside each migrated writer until differential tests establish equivalence. Then remove the corresponding adapter. Keep import, backup and historical conversion as named boundaries. Do not make a new network operation type for every button.

### Shared calculations — keep a small, revision-bound scope

I passed an old [funding history](../../../crates/urbudget-core/src/funding.rs#L807) into `reserve_with` at the same date and horizon after reducing a category's assignment from $100 to $20. For a $100 scheduled bill, the reused history reserved $100. A fresh read reserved $20. The guard checks the calculation context and final month, so the older history passed. This was direct API misuse in a controlled test. I found no current screen that mixes those revisions.

Own history and occurrences inside an immutable read session tied to one budget identity, revision, draft and explicit date context. A consumer should not be able to pair arbitrary history with a different budget. Start with one read request and share its indexes lazily. Avoid a process-wide cache.

A second experiment compared a cleared purchase dated December 22 with the same month-only context in UTC and Pacific/Kiritimati. The local calendar days were December 21 and 22. The [engine](../../../crates/urbudget-core/src/engine.rs#L166) returned different cleared-through-today totals. Overall cleared and working balances agreed. Supplying the same explicit day made the results agree. Local-day differences are legitimate for a “today” display. Resolve that date once at the boundary, include it in any cache key and refresh at rollover. Month-only arithmetic should not silently acquire a time dependency.

### Incremental calculations — defer the general system

My earlier dependency table was too broad. A memo can affect search and matching, a payee can affect reporting, and a backdated amount can affect later carryovers, credit reserves and funding. Even a clear has constraints around future dates and statement balances. The [existing shortcut](../../../crates/urbudget-core/src/store.rs#L1760) illustrates the required boundaries.

Start by reusing a financial summary only for proven display-only changes with an identical context. Invalidate search and other affected views separately. Fall back to full calculation for unknown effects. Add month-level reuse only after profiling. Compare every field of the optimized result to a fresh calculation over generated histories with backdated edits, future assignments, transfers, refunds, loans and month boundaries.

### Proportional sync cost — keep, with a recovery constraint

Choose the writer once from the accepted head, server capabilities, operation kind and queue version. Model a current update as one format with two representations, a delta or a checkpoint. Calculate whether rotation is mandatory before encoding. Skip budget cloning on the delta-only path. Prepare a full checkpoint on conversion, scheduled rotation, restore, or when the delta may exceed limits or be more expensive.

Do not remove the full-size check without an alternative. The existing sender also demonstrates that the state can fit in a recovery checkpoint. A series of small deltas must never create an unrecoverable budget. Require a conservative, tested bound or retain full encoding where size is uncertain. Bound cold-start work by bytes as well as page count. Test oversized edits and recovery on a fresh device. Keep exact-parent checks, immutable retries and the individual edit receipts.

### Enforced contracts — combine with explicit operations

Use exhaustive Rust cases and typed targets. Keep ownership paths in one codec. The current [coverage check](../../../crates/urbudget-core/src/ordered_edits/effects.rs#L123) can supply missing physical owners after execution, but cannot infer a missing equal decision. Require tests for declared targets, actual changes and equal decisions separately. Record secondary effects at their point of mutation.

Use a small versioned host reply contract for a patch against a known revision, a replacement snapshot, or an unchanged acknowledgement. Check identical fixtures against [desktop](../../../desktop/src/bridge.ts#L152), [Apple](../../../ios/UrBudget/Core/BudgetStore.swift#L318) and [Android](../../../android/app/src/main/java/app/urbudget/nativeapp/BudgetRepository.kt#L381). Pilot generated bindings on that boundary before committing to a generator for every platform and API.

### Verification — make it a condition of every migration

[Some tests named live sync](../../../crates/urbudget-core/tests/historical_live_sync_merge.rs#L6) still call the retired merger. Keep the scenarios that assert useful outcomes and run them through real saves, upload, install and restart. Report historical compatibility tests separately. Current [two-writer tests](../../../crates/urbudget-core/tests/atomic_operations.rs#L303) and the [three-client suite](../../../web/scripts/sync-v2-decisions.mjs) provide a foundation.

For each operation compare a small independent expected ledger, the local result, a fresh receiver, a restarted receiver, and the visible state after Undo and Redo. Assert owners, receipts, queues and amounts. Vary arrival order, same-value edits, deleted and recreated IDs, page cuts, lost replies and interruption at durable boundaries. Save the seed and minimize failures. Test long reversal chains beyond the [100-entry lineage window](../../../crates/urbudget-core/src/ordered_edits.rs#L1043) and delayed retries beyond the [64-entry local receipt window](../../../crates/urbudget-core/src/store.rs#L815). These are boundary tests to add, not reproduced failures.

## 4. Implementation order and deletion criteria

1. **Separate evidence and freeze current behavior.** Label historical tests, port their valuable scenarios, add actual writer assertions and record performance budgets. Count deployed formats, old-client usage, pending uploads and recoverable backups without collecting financial values.
2. **Consolidate compatibility decisions.** Use one Rust publication policy for create, update, restore, trash and purge, with a matching fixture table for the Worker. Keep the [transactional server fence](../../../web/src/sync-v2/repository.ts#L139). Move old codecs out of ordinary authoring. Preserve exact historical replay and original bytes for uncertain uploads.
3. **Prove a smaller local path.** Take the memo edit through command, SQLite, UI, sync and Undo. Require one group, correct equal-write ownership, no unrelated row changes, exact receiver replay and measured reductions in rows copied. Then migrate a relationship and an indivisible movement. Delete each superseded path after its tests pass.
4. **Reduce publication cost.** Implement lazy checkpoint selection with size and recovery proof. Rehearse a clean join, interrupted migration, old prepared upload, restore and rollback on staging. Turning off notifications must never change a promoted budget's format.
5. **Extend the calculation session only where measured.** Bind all derived reads to the same revision and day, then add narrow reuse with full-result comparisons. Keep broad incremental accounting and full binding generation optional.

**Retirement policy.** Move historical test helpers into a clearly marked test-only area once coverage is mapped. Keep recovery behavior in the runtime. Stop creating older representations for eligible budgets only after compatible readers and server gates are deployed. Retire v1 writes separately from v1 import. Retire older readers only after retained heads, backups, old drafts, offline queues and in-flight requests have a tested upgrade path. A quiet period alone cannot establish that an offline device has no pending work.

No production activation is implied by these results. The previous [release limits](post-review/remediation.md#reproduction-and-release-limits) still apply.
