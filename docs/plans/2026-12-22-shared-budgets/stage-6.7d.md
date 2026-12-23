# Stage 6.7D · Incremental upload delivery and recovery

23 December 2026 · [Plan](stage-6.7.md) · [Verified history](stage-6.7c.md) · Local baseline `cdcbb156`

**File conversion remains disabled.** The normal apps, services, QA app and maintenance tool cannot opt files into storage 6. They continue to write through storage 5 with writer 14. The shared core can inspect the proposed records. Only the core unit-test binary contains the writer, conversion and rollback paths. No production account, server or data file participated.

## What a memo costs

A single memo on an existing private transaction can reuse the verified open register and its ownership index. A same-value save still transfers ownership. The verifier compares the projections after applying each representation, so an omitted redundant upsert remains distinguishable from a lost write. The fast path accepts one current-format edit with one ordinary split and no other effects, outstanding work, drafts, personal data record or sharing state.

| Transactions | Save bytes | Delivery bytes | Mean local cycle |
| ---: | ---: | ---: | ---: |
| 500 | 40,363 | 230,125 | 3.38 ms |
| 5,000 | 40,363 | 230,126 | 3.98 ms |
| 50,000 | 40,363 | 230,129 | 4.31 ms |

These are cumulative Rust allocation counts, averaged over eight deliveries per size after one priming edit. The benchmark changes one fixed row with fixed reference data. It includes the actual SQLite budget and library transactions, a separate read-only reservation connection, a synthetic sealed request and receipt, and cleanup. The service's cryptography, network, UI, SQLite's own allocator and peak resident memory are outside these counts. Each size cloned eight individual transaction rows for replay and recorded zero cold history loads in the measured window. The test checks the 64 KiB growth limit independently for save and delivery.

**Remaining full reads.** The first eligible edit builds the index, ownership and usage totals. Opening again or losing proof requires verification. A clean, standalone status probe verifies the binding. A prepared operation read without a witness checks the entire parent. Independent inspection and recovery intentionally pay that cost. A gap, a checkpoint, a long queue, an unsupported command or a full history can still require complete execution. The trial switches to checkpoint replacement at the existing limit of 31 steps, 31 represented pages or 8 MiB of step data. On platforms without the Unix file identity check, reservation falls back to full verification. Shared editing and service-side selection of the wire encoding still use the existing publisher.

## How delivery works

1. The [memo window](../../../crates/urbudget-core/src/store/memo.rs) keeps an index into the open register, a verified writer map, usage totals and the original touched row. The next local edit checks the connection proof inside the financial transaction. It can bind lifetimes without rereading the ledger. A later edit while delivery is outstanding takes the existing full path.
2. The [second journal](../../../crates/urbudget-core/src/sync_storage/journal/history.rs) shares the existing prepared slot and execution table. A write lock protects the final identity, access, schema, revision, ordered prefix and gap checks. The marker binds the original request to the execution bytes, including the exact parent generation and tip, queue digest, local patch or checkpoint, writer changes, decisions and reversal evidence. A retry must match both halves. The consistency check is local. The service retains responsibility for authenticating the remote reply.
3. The [library](../../../crates/urbudget-core/src/budgets.rs) still assigns one installation sequence at a time. An idle read-only connection can be handed off after checking the committing store's proof on both sides of opening that connection. Each connection compares its own SQLite change counters. The library rechecks the file identity, head, operation, digest and both journal halves in one snapshot. A write followed by its inverse invalidates the proof. A restart discards it. There is no pending budget write transaction during reservation or delivery.
4. The [receipt transaction](../../../crates/urbudget-core/src/sync_storage/journal/history/delivery.rs) checks the saved library outcome and original request, version, proof order, IDs and ordinals. It records the original outcomes and any pending Undo evidence, retires only the covered prefix and advances the confirmed tip. The execution is removed and the terminal receipt retained in the same transaction. Cache changes follow commit. Library completion precedes terminal cleanup. Installation replacement retains the existing deterministic cancellation and requires the new installation before cleanup.

| Outcome | Verified result |
| --- | --- |
| Adjacent acceptance | Append the frozen result. Preserve a later edit, a later draft and the current saved revision. |
| Missing versions | Keep the original confirmed base and provisional ownership separately. Require catch-up through the actual target. Reject a lower version and prevent publication until reconciliation. |
| Rejection or cancellation | Preserve the original authored IDs and confirmed state. A later attempt can publish those edits under a new operation after completion. |
| Duplicate or conflicting reply | An identical terminal result is idempotent. A different result, wrong identity, bad ordering or missing proof cannot retire the queue. |
| Damaged or unsupported journal | Reject reservation and recovery on a missing half, unknown marker, changed prefix, malformed body or missing parent. Never synthesize a replacement request. |

Review found that the empty-queue writer lookup on a converted file could return ownership from before a gap. It now uses the provisional writers until the verified catch-up arrives, matching the existing behavior for a queued edit. Tests also cover withdrawal before sealing, Undo after sealing, a second edit of the same row, a busy write lock, disk exhaustion, changed evidence, and the 0, 1, 511, 512 and 513 edit boundaries.

## Recovery and compatibility

The [disposable tests](../../../crates/urbudget-core/src/store/confirmed_trial/cases/delivery.rs) terminate a child process at 39 points across an append, checkpoint replacement, a gap, rejection and cancellation. These include the interval between the two prepared writes, reservation, a remote commit with no local reply, recording the account outcome, retiring edits, updating the head, completing the sequence and cleanup. Each case reopens twice, checks SQLite integrity, one remote result, one sequence advance and the expected queue, log, saved data and confirmed state. The synthetic remote stores the original request and checks exact retry bytes. Process termination cannot establish power-loss durability.

The [local Worker comparison](../../../web/scripts/sync-v2-qualification.mjs) used actual builds from 6.4, 6.5, 6.6, 6.7A/B and 6.7C. Each held an older connection across a disposable upgrade. The previously compiled checkpoint query failed and the stale app could not commit. A cold open refused the file. Downgrade restored the binding and the previous app synced again. The history-aware 6.7C app reached the writer guard first, so the fixture checks that specific refusal and an unchanged file.

For each build the harness intercepted one successful private memo reply on loopback. Before returning it, a child read the sender's already committed intent through a read-only snapshot. In a separate temporary library it reproduced the parent, ordered action, installation and sequence, compared the proposed effects page to the full publisher, froze the **same sealed request**, reopened both files, applied the actual receipt, compared the confirmed budget and writers, and downgraded. The proxy then dropped the original reply. The ordinary service recovered and a peer saw the memo. There was only one sender. The converted writer never opened the network.

Version 1 retains its marker, parent hashing and offline expansion. Pending delivery, a real gap and other unsafe states block conversion or rollback. Old and converted files cannot exchange prepared records. Recovery must finish against the original format before a deliberate downgrade.

## Local qualification

| Surface | Evidence |
| --- | --- |
| macOS ARM64 | Workspace 2,288 passed and 15 ignored. Tauri 12 passed and three ignored. The build reported an existing unused `StoreInstallStatus` warning. |
| Linux ARM64 | Network-disabled Docker image. Core 1,419 passed, services 389 and transport three. Nine ignored in total. Both macOS and Linux ran the process-exit tests. |
| Windows and Linux x86-64 | Core target checks passed. Windows MSVC was compile-checked only. |
| Desktop and web | Desktop build passed, with 1,824 UI tests passed and one skipped. Web passed 547 tests. Ten delivery and state checks, strings and the local protocol model passed. |
| Android | 915 JVM tests, the ARM64 emulator runtime and household peer exchange passed. The x86-64 Rust adapter compiled. |
| iPhone and iPad | Each simulator ran the suite of 724 tests with three skipped and zero failures. Both local peer exchanges passed. The ARM64 iOS adapter compiled. |
| Local Worker | 89 sharing checks across live-off, shadow, live, slow saves and rollback. 26 legacy, disabled, shadow and preflight checks. 133 structural, action, order, execution, decision and atomic checks plus eight tagged upgrades passed. Uploads of 52,428,799 and 52,428,800 bytes stored and replayed. The protocol migration, rollback and reset fixtures passed. |
| Mixed workload | Alternating owner and editor with private fields, and alternating devices across restarts, both passed with 50,000 transactions. |

The app, rendered and mobile tests exercise the deployable path. The new delivery writer ran only in isolated core tests, including the child of the Worker comparison. The tests used local fixtures and cached tools, with no deployment or remote test service.

The local Chromium checks used 20 samples per scenario with 50,000 transactions and required deltas. All passed the p95 limits of one second from commit and two seconds from the start of save. These are local observations under varying machine load.

| Scenario | Commit to paint p95 | Save to paint p95 |
| --- | ---: | ---: |
| Edit existing transaction, two accounts | 111 ms | 959 ms |
| Insert, two accounts | 156 ms | 974 ms |
| Insert, eight accounts | 302 ms | 1,124 ms |

## Reproduce

From this worktree, run the focused suite and the isolated allocator test. Use a local Cargo cache.

```sh
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --lib store::confirmed_trial
cargo test --locked --offline --manifest-path crates/Cargo.toml -p urbudget-core \
  --features history-allocations --lib \
  --config 'profile.test.package.urbudget-core.opt-level=3' \
  store::confirmed_trial::cases::delivery::warm_upload_cost \
  -- --ignored --exact --nocapture
```

For the compatibility run, use the ordinary test executable printed by the first command. Follow the [Stage C local service recipe](stage-6.7c.md#reproduction) with `SYNC_QA_TRIAL` pointing at that executable, `SYNC_QA_ONLY='confirmed history trial'`, `SYNC_QA_LOCAL_BINARY` set to the new QA app, and `SYNC_QA_PREVIOUS` set to each earlier local QA app. Run `node web/scripts/sync-v2-instances.mjs --sharing --live --discard-fixture`. The harness requires a marked trial budget inside the disposable sender's test folder.

## Decision

Keep conversion disabled. The measured result supports the bounded private memo path. [Stage 6.7E](stage-6.7.md#67e--extend-eligibility-by-operation-and-visibility) can evaluate other operations independently. Before any rollout, integrate planning with the real service's checkpoint and encryption decisions, qualify shared authorization and personal data handling, coordinate conversion with the live library and older sessions, and verify backup restoration. Native Windows locking, physical mobile storage failure, process suspension and power loss remain open.
