# Real-time sync implementation and verification

20 December 2026 · [Review](2026-12-20-sync-review.md) · [Implementation plan](2026-12-20-real-time-sync.md) · [Protocol, rollout and rollback](../../web/SYNC_V2.md#enablement-and-rollback)

**The foreground implementation is available for staging.** Production live delivery and faster saves are both disabled. The local Worker enables both. There was no deployment or change to an existing account. All integration runs used synthetic budgets and isolated local storage.

## What changed

| Problem from the review | Behavior now | Evidence |
| --- | --- | --- |
| An open peer could wait nearly a polling interval | A committed journal event wakes the authenticated recipient's eligible installations. Each rechecks the existing HTTP feed. Connections also request catch-up on ready. | [Worker delivery](../../web/src/sync-v2/live.ts), [native listener](../../crates/urbudget-services/src/cloud/live.rs) and [three-client tests](../../web/scripts/sync-v2-instances.mjs) |
| An edit arrived during an upload | A local commit schedules work in the shared service. Starting a pass consumes only the work already signaled. Later saves trigger another pass. Pending writes and receipts survive process loss. | Held commit, dropped response, independent edits and restart tests |
| The cursor advanced while a form blocked the download | The last editor closing wakes the service only if that budget has incoming work waiting. Desktop also retries when an uncheckpointed form becomes safe. A cursor alone cannot certify that a budget was applied. | Same-cursor integration test and [desktop renderer tests](../../desktop/src/cloudLive.test.tsx) |
| Two devices changed the same value | The last accepted publication wins that value. Keep a verified backup of the superseded version. Combine unrelated edits and keep multi-category moves intact. A rejected concurrent publication queues another pass. | [Merge](../../crates/urbudget-core/src/sync_merge.rs) and [publication race](../../web/scripts/sync-v2-instances.mjs) |
| A statement adjustment and a real purchase both counted | Keep both postings, including backdated entries. Users reconcile their ledger through normal transactions. | [Regression tests](../../crates/urbudget-core/tests/historical_live_sync_merge.rs) |
| An import had multiple possible transfer matches | Keep uncertain transfers separate. Use record identities and exact bank claims for duplicate detection. Sync does not enumerate speculative pairs or open a review. | [Both orders with 33 debits and 32 credits](../../crates/urbudget-core/tests/historical_live_sync_merge.rs) |
| Two limited approvals jointly exceeded available cash | Keep both approvals. Each recipient derives a passive shortfall note from the current plan. It clears automatically once funded. | [Financial checks](../../crates/urbudget-core/src/financial.rs) and [fresh download, restart and correction](../../web/scripts/sync-v2-instances.mjs) |
| Faster saves could increase pressure on the service | Ordinary saves can use 450 ms quiet time with a four-second batch deadline. Sustained writes slow down. HTTP bootstrap exposes a blocked prepare window so reads can continue. Avoid redundant status writes and save triggers from applying remote data. | Burst deadline, prepare limit and idle stability tests |

**Automatic sync policy.** The [current rules](../../web/SYNC_V2.md#automatic-merge-policy) supersede the earlier review proposals. A stale whole-budget deletion is cancelled if another device published first. A shortfall is informative, with no acknowledgement or spending cap across devices.

In the local follow-up, twelve rapid form saves produced one publication, three discards produced no requests, and closing a form with fast saves disabled preserved the two-second delay. Two 26-second HTTP delays caused no extra socket reconnects. Three service processes each ended with all 42 distinct purchases in the concurrent writer probe. These were local service tests. They do not establish physical-device or production latency.

The [desktop](../../desktop/src/cloud.ts), [iOS and iPadOS](../../ios/UrBudget/Core/SyncCoordinator.swift) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt) adapters retain foreground and periodic recovery and the existing platform background opportunities. The native dispatcher now also exposes the missing request and wait commands for device approval.

## Initial delivery measurement

One local workerd instance, D1 and R2, three independent Rust processes, one small budget. Each of 20 saves was separated from the preceding sample by at least 4.1 seconds. The controller used a single monotonic clock and checked both peer stores about every 40 ms. No helper reconciliation ran during sampling.

| Interval to the later of the two observations | Median | p95 | Maximum |
| --- | ---: | ---: | ---: |
| Sender's local save returned | 547 ms | 552 ms | 597 ms |
| Sender's proxy received the successful commit response | 56 ms | 63 ms | 64 ms |

The second interval starts after database commit. These results exclude UI rendering, mobile radios and WAN delay. They do not establish the release target for time to a visible update. The 50,000-transaction run checks convergence only. Edits still transfer encrypted snapshots.

## Verification after the automatic sync changes

| Suite | Passed | Skipped or ignored |
| --- | ---: | ---: |
| Rust workspace, locked and offline | 1,929 | 5 |
| Tauri library on macOS | 5 | 0 |
| Desktop UI | 1,849 | 1 |
| Worker | 466 | 0 |
| iOS simulator | 723 | 3 |
| Android debug unit tests | 925 | 1 |

Desktop and Worker TypeScript checks and Android debug builds for ARM64 and x86-64 passed. The Rust suite used an isolated target directory. These are separate runs in a working tree with other development in progress. The stress run preceded the final change to classify a rejected concurrent update as queued. The Rust workspace, desktop host, unfiltered mobile suites and live three-process tests ran with the final retry code. The mobile builds also included a distinct name for the iOS report cache, a balanced reimbursement test deposit and Android fixtures populated with the engine’s report figures. All original assertions in those fixtures were retained. Physical phones and production traffic were outside these runs.

The additional integration suites exercised eleven live-suite scenarios including setup, simultaneous publication and first download, 35 stress and recovery scenarios including 900 independent edits, two legacy scenarios, ten device approval and recovery scenarios, six additional financial sync checks and the Worker protocol suite. The optional comparison with a separately supplied released binary was not run. Disabled and observation-only modes each waited for the harness to issue the 30-second HTTP repair and verified equality on both receivers. The desktop suite tests the actual repair timer independently.

Run the following from `web/` with dependencies installed. Each command uses a disposable local Worker.

```sh
cargo build --locked --manifest-path ../crates/Cargo.toml -p urbudget-services --example sync_qa
npm run check
node scripts/sync-v2-instances.mjs --live --latency-samples 20
node scripts/sync-v2-instances.mjs --shadow
node scripts/sync-v2-instances.mjs --live-off
node scripts/sync-v2-instances.mjs --rounds 300 --large-transactions 50000
node scripts/sync-v2-instances.mjs --legacy
node scripts/sync-v2-protocol.mjs
node scripts/sync-v2-approval.mjs
node scripts/sync-v2-checks.mjs --only A11,A35,A29,X03,X13,X19
```

## Release boundaries

1. Run the [desktop OS matrix](../../.github/workflows/sync-v2.yml) and real app-to-app tests on Windows, Linux, macOS, Android, iPhone and iPad. Local tests covered macOS, the iPhone simulator, Android unit tests and native builds. Verify focus, unsaved forms, account switching, lock, accessibility and refresh on physical devices.
2. Stage the Durable Object migration with both flags off. Verify deployment, hibernation, lease renewal, repeated network transitions, denied upgrades and rollback. Start with observation-only delivery, then active wakes, then faster saves in small recipient cohorts. Keep the 30-second repair interval. Measure visible latency, reconnects, throttles, full snapshot costs, power and memory before expanding. The local timings do not add production tracking.
3. Keep sharing a separate protocol release. The server selects each recipient from authentication. Hints contain no budget identifier or financial data. Current feeds still represent one account. Before invitations, implement authorized per-budget membership, independent recipient feeds and cursors, per-budget keys, revocation during in-flight work and old-client write fences. Never give another login the owner's full catalog or key.
