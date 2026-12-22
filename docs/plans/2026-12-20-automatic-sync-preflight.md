# Automatic sync production review

20 December 2026 · [Rollout plan](2026-12-20-real-time-sync.md) · [Previous implementation results](2026-12-20-real-time-sync-results.md)

**Follow-up** · All four findings now have fixes and permanent regression tests. See [verification after the fixes](#verification-after-the-fixes) for results and remaining release checks. The original review below describes the build before those changes.

## Original assessment

**Hold the client release and leave both live flags off.** A valid edit on one device can remove unrelated transactions already accepted from a second device. The three clients then agree and report success. I reproduced this and the unlock problem below with both flags off. The [repository configuration](../../web/wrangler.jsonc#L55) leaves the two switches off and protocol 2 enabled. I did not query or change the deployed configuration.

The review used the working tree based on `fd2641fd`, including uncommitted changes. The account, files and transactions came from disposable local fixtures. The tests below used the actual shared Rust services, separate SQLite stores, and a local Worker with D1 and R2. Device names in those tests identify service processes. Platform test coverage is listed separately.

## 1. Critical · An invalid combination drops unrelated postings

Start from a shared purchase named Dinner for 100 minor units. Use the regular `edit_budget` commands on each client. A records a reimbursement of 50 against Dinner and a separate purchase A. B deletes Dinner and adds a separate purchase B. Pause the first client's commit until both devices have saved, then let the live listeners run without manual sync. Repeat with the other device first.

| Accepted order | Active ledger on all three devices | Missing independent purchase |
| --- | --- | --- |
| A then B | Purchase B only | A |
| B then A | Dinner, reimbursement, purchase A | B |

Every live pass returned `ok`. The second publisher reported `merged`. Repeating the scenario with explicit sync passes and with both flags disabled gave the same results. The merging device's readable backup contained the missing entries. Restoring that entire backup would also undo the other device's work.

**Cause.** The [financial check](../../crates/urbudget-core/src/financial.rs#L46) correctly prevents a new reimbursement from turning into unlinked income. On failure the [fallback](../../crates/urbudget-core/src/sync_merge.rs#L1972) clears the merge results, then [automatic selection](../../crates/urbudget-core/src/sync_merge.rs#L416) chooses the entire pending budget. The [service](../../crates/urbudget-services/src/cloud/v2.rs#L2573) retains a backup and republishes the replacement. [Protocol 1](../../crates/urbudget-services/src/cloud/sync.rs#L330) also calls that merger. The [policy](../../web/SYNC_V2.md#automatic-merge-policy) explicitly permits this fallback, but it conflicts with the requirement to count independent confirmed postings. The last accepted edit should decide only the actual collision and any inseparable related records.

**Second reproduction.** Extend the [competing card links test](../../web/scripts/sync-v2-instances.mjs#L596) with a separate purchase on each side and a 500-unit assignment referencing A's replacement payment category. Publish A first. When A's category is funded, the [category repair](../../crates/urbudget-core/src/sync_merge.rs#L1674) cannot drop it. The fallback loses A's purchase and funding. Both purchases survived when A's category was unused, including when only B's category was funded.

**Release test.** Resolve the linked records as a group and preserve independent entries from both sides. Protect the reimbursement's actual cash flow and prevent an invalid link. If a safe combined snapshot cannot be constructed, retain both histories and prevent destructive publication. Keep this automatic. Assert each independent transaction ID, amount, category, linked posting and resulting balance against the original edits in both orders, after restart and on a fresh download. Checking that the devices agree will miss this failure.

## 2. High · Unlock can leave an open budget unable to receive changes

1. A saves a purchase. Deliver the commit to the server and drop only its successful response.
2. B downloads that purchase and publishes a new purchase of its own.
3. On A, lock sync, load the existing local budget, then call `sync_unlock`. The same failure occurred after restarting A and loading the budget before unlocking.
4. Call `sync_now` six times without reloading the budget between passes. All six returned a database conflict, with an empty `changedBudgets` list. A still lacked B's purchase. A single `load_budget` followed by a sync immediately recovered it. Unlocking before the initial load also worked.

**Cause.** [Unlock](../../crates/urbudget-services/src/cloud/v2.rs#L1176) settles the outstanding receipt without the open database handle. [Delivery](../../crates/urbudget-services/src/cloud/v2.rs#L875) opens a second connection to acknowledge it. SQLite changed the live connection's data version from 2 to 3 while the financial revision stayed at 2. [Reading the saved version](../../crates/urbudget-core/src/store.rs#L1115) leaves the draft cache untouched. [Saving the incoming version](../../crates/urbudget-core/src/store.rs#L2054) reuses the cached token, which [correctly fails the write guard](../../crates/urbudget-core/src/store.rs#L745) on every retry. No new change appears in the [per-pass notification comparison](../../crates/urbudget-services/src/cloud/notifications.rs#L52).

[iOS and iPadOS](../../ios/UrBudget/Screens/Sync/AccountSyncView.swift#L727) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/CloudScreen.kt#L211) immediately sync after unlock. Their [Swift](../../ios/UrBudget/Core/SyncCoordinator.swift#L255) and [Kotlin](../../android/app/src/main/java/app/urbudget/nativeapp/BudgetViewModel.kt#L402) refresh decisions rely on invalidations. [Desktop](../../desktop/src/useBudget.ts#L605) has an extra three-second status check that can repair a clean open view. The duration of the failure in each UI still needs device testing.

**Release test.** Acknowledge open budgets on their live store. If another connection is necessary, refresh a demonstrably clean cache under the store lock and preserve drafts and revision checks. Run the sequence above without intervening reads. Require B's purchase to appear on the first eligible retry, A's purchase to appear once, and a real unsaved draft to remain protected.

## 3. High · Incoming notifications bypass upload batching

With a shared account, open different budgets on A and B. After all sockets are ready, save once on A. Pause its commit, save on B, wait 125 ms, and release A. Alternate this ordering for 18 saves. A third client just listens. No manual sync runs during measurement.

| Live delivery | Fast saves | First and last prepare responses | Prepare calls | HTTP requests across all clients |
| --- | --- | --- | ---: | ---: |
| On | On | 532–5,898 ms | 18 | 164 |
| On | Off in bootstrap | 2,034–5,059 ms | 18 | 164 |

The figures come from separate controlled runs. Even after the fifth publication, each writer repeatedly published less than a second apart. The initial two-second delay returned when fast saves were disabled. Subsequent peer events bypassed that delay. A single writer's twelve rapid form saves still batched into one upload. These synthetic timings demonstrate the bypass and do not predict normal account traffic.

**Cause.** An incoming hint makes the [scheduler](../../crates/urbudget-services/src/cloud/live.rs#L70) immediately due. Starting any pass consumes its queued save, even before the save deadline. The [account pass](../../crates/urbudget-services/src/cloud/v2.rs#L3110) visits every tracked budget and [publishes dirty ones](../../crates/urbudget-services/src/cloud/v2.rs#L2494). Other budgets' events therefore defeat the four-second sustained-write delay. This matters for the [1,200 prepare attempts per account per hour](../../web/src/sync-v2/index.ts#L288) and the fast-save rollback procedure.

**Release test.** Let incoming reads run immediately. Preserve the publication deadline for each budget across unrelated reads, reconnects and background wakes. Keep explicit flushes and safe same-budget merges working. Test with both fast-save settings, record prepare counts and intervals per writer, and verify all 18 postings after the timers settle.

## 4. Medium · An upload limit also blocks confirmation of a completed write

Drop A's successful commit response and let B receive it and add a new purchase. Simulate a previously crossed hourly limit in disposable D1 by setting the current account's prepare counter to 1,201. Two A passes advanced or checked the feed but never retrieved the existing receipt. A could not apply B's newer purchase. A setup attempt after restart returned `rate_limited`. Without a restart, advancing the window restored convergence. The control at exactly 1,200 retrieved the accepted receipt immediately.

**Cause.** The [bootstrap limit](../../web/src/sync-v2/repository.ts#L33) activates after the first excess attempt. The [client](../../crates/urbudget-services/src/cloud/v2.rs#L795) suppresses the retry before checking the accepted result. An [unresolved delivery](../../crates/urbudget-services/src/cloud/v2.rs#L2331) blocks that same budget. The server already exposes an [installation receipt endpoint](../../web/src/sync-v2/index.ts#L194) and [returns a terminal replay before charging prepare quota](../../web/src/sync-v2/index.ts#L281). Other budgets can still receive data while unlocked.

**Release test.** During backoff, query the outstanding receipt with bounded retries and validate installation, sequence, operation and digest before acknowledging it. Keep genuinely new uploads throttled. Require the newer download to apply within the blocked window with zero fresh prepares, both before and after restart.

## What held up

- **Automatic resolution.** In the covered races the later accepted write won the contested value. Independent edits combined, movement legs stayed together, and competing values had a readable backup. An unwritable backup directory prevented publication. Independent reconciliation adjustments and purchases remained in the ledger. Ambiguous same-amount transfers stayed separate. These follow the requested policy of no manual sync decisions.
- **Cash warnings.** The third device saw the passive shortfall on fresh download, after restart and until correction. This is an informational warning. It does not impose a spending cap across devices.
- **Delivery and recovery.** Saves during upload, duplicate retry after a lost reply, editor release at an unchanged cursor, reconnect, stale deletion, restore, key reset, account switching and ordinary limit recovery passed their existing tests. Three unchanged editor closes produced no requests. In an additional run, two 26-second bootstrap delays caused no extra reconnects beyond the deliberate disconnect. The client received the next purchase.
- **Speed.** Across 20 isolated small saves, median time from save return to both peer stores was 551 ms, p95 597 ms and maximum 600 ms. From observed commit response to both stores, p95 was 72 ms. These are loopback service timings. The [visible peer latency target](2026-12-20-real-time-sync.md#acceptance-targets) remains unverified.

## Verification record

| Coverage | Result |
| --- | --- |
| Rust workspace | 1,934 passed, five timing tests ignored |
| Worker type-check and tests | Passed, 466 tests |
| Desktop TypeScript, selected Cloud and Sync UI tests, macOS Tauri tests | Passed, 95 UI tests and six native tests |
| Android debug build with arm64 and x86-64 Rust libraries, JVM suite | 918 passed, one skipped |
| iPhone simulator | All sync suites passed. Full run had 728 tests, three skipped and one failure |
| Local service, protocol, approval, legacy, live, shadow and disabled modes | 64 passed across seven runs, including repeated setup checks. Stress included 900 independent edits and a 50,000-transaction snapshot |
| Cross-version suite | 14 top-level checks passed with a QA binary built locally from `desktop-v1.0.20` at `6353eee2`. The suite lists additional untested subcases, including older builds holding an open SQLite connection |

The remaining iOS failure was [an overspending label assertion](../../ios/UrBudgetTests/WideLayoutTests.swift#L238). Its synthetic row omits the engine status that [defaults to zero](../../ios/UrBudget/Core/CategoryStatus.swift#L37), while the [model](../../ios/UrBudget/Core/BudgetModel.swift#L204) uses a negative or credit status for the label. It does not exercise sync. Funding and report tests changed concurrently during the review. The table reflects the last full run.

The standard suites can be rerun with the [implementation record's commands](2026-12-20-real-time-sync-results.md#verification-after-the-automatic-sync-changes) and `node scripts/sync-v2-checks.mjs --old /path/to/tagged/sync_qa` from `web/`. The four findings required additional controlled scenarios using the [three-client harness](../../web/scripts/sync-v2-instances.mjs#L205). They are outside the passing standard suite.

## Before enabling production

1. Fix the whole-budget fallback and receipt handling in the shared clients. Add permanent regression tests for both orders, every independent posting and a loaded budget at unlock. Recheck with both flags disabled.
2. Separate publication timing from incoming reads. Repeat the alternating-writer and throttle cases with controlled response loss, real editor checkpoints, and mobile background wakes.
3. Run [Windows, Linux and macOS CI](../../.github/workflows/sync-v2.yml) and app-to-app tests across desktop, Android, iPhone and iPad. Verify visible balances after unlock, background and network transitions, unfinished forms and device rotation. This review did not run Windows, Linux, physical devices or the production service.
4. Validate the deployed Worker and Durable Object lifecycle in staging, including hibernation, lease renewal, access removal and rollback. Measure visible latency, request volume, power and memory with realistic large budgets. Start with observation-only notifications and keep the 30-second repair interval. Expand to active delivery and then fast saves only after the correctness gates pass.

## Verification after the fixes

The [automatic merge policy](../../web/SYNC_V2.md#automatic-merge-policy) still gives the last accepted publication the contested value, with a verified backup where it supersedes a competing edit. No sync decision is required from the user.

| Finding | Change and regression evidence |
| --- | --- |
| Unrelated postings disappeared | The [merger](../../crates/urbudget-core/src/sync_merge/dependencies.rs) preserves the original expense for a new linked repayment and aligns competing payment categories before combining funding and history. Both live publication orders retained Dinner, its reimbursement and both other purchases. The disabled-channel tests also checked restart. The funded card regression retained the assignment of 500 and both purchases. An unrecognized invalid combination leaves each durable version intact and blocks publication until a valid merge succeeds. |
| Unlock left the active budget stale | Receipt writes use the open database handle. A lost reply followed by a peer purchase now applies on the first eligible pass, including after process restart. An unfinished amount and memo survived unlock and the incoming change applied after the editor closed. |
| Peer events bypassed batching | Each budget has its own save deadline. The automatic host path checks that deadline before preparing or merging a dirty revision. All 18 alternating saves reached three stores at each speed. The first prepare started at 473 ms with fast saves and 2,025 ms with normal saves in the recorded local runs. The test deliberately waits for each previous commit to start, so it checks spacing. A separate test checks twelve quick saves produce one publication. |
| A throttle blocked accepted receipts | During the blocked window the client read the installation receipt once, sent zero new prepares and received the other device's change, including after restart. A genuinely unaccepted change stayed queued, with bounded receipt probes across restarts, and uploaded once in the next window. |

The [three-client harness](../../web/scripts/sync-v2-instances.mjs) runs against isolated SQLite stores and a disposable local Worker with D1 and R2. Build the native client from the repository root with `cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa`. From `web/`, run the following checks independently.

```sh
node scripts/sync-v2-instances.mjs --preflight --live-off
node scripts/sync-v2-instances.mjs --preflight
node scripts/sync-v2-instances.mjs --live
node scripts/sync-v2-instances.mjs --batch
node scripts/sync-v2-instances.mjs --batch --slow-saves
node scripts/sync-v2-instances.mjs --rounds 300 --large-transactions 50000
```

Both preflight runs passed eight checks each. The live suite passed 13 checks and both pacing runs passed. The 35-case stress suite passed with 900 independent edits and a 50,000-transaction snapshot. One repeat timed out at the restored-folder case under concurrent build load. A full rerun passed with the original timeout. The stronger funded-card assertion also passed in a subsequent 35-case run with a smaller workload. All 14 top-level compatibility checks passed using the older client built from `desktop-v1.0.20`. The compatibility harness lists exclusions within those checks.

| Local verification | Result |
| --- | --- |
| Rust workspace | 1,939 passed. Five optional timing benchmarks were ignored. |
| Worker | Type-check and 466 tests passed. Protocol, approval, legacy, shadow and live-off service checks also passed. |
| macOS desktop | Type-check, 168 selected UI tests and six Tauri library tests passed. |
| Android | 918 JVM tests passed and one was skipped. Both arm64 and x86-64 debug builds passed. The emulator passed the foreground, locked and background worker test. |
| iPhone and iPad simulators | Each ran 729 tests with three skipped and zero failures, including the coordinator's automatic dispatch and queued status. The coordinator test uses a simulated engine response. |
| Windows and Linux | Cargo checked the shared core, services, tests and native QA client for both x86-64 targets on macOS. This covers Rust compilation only. |

The [CI workflow](../../.github/workflows/sync-v2.yml) includes both preflight modes and both pacing modes on macOS, Windows and Linux. Native Windows and Linux runs, physical-device interaction and the staging checks in steps 3 and 4 above remain release gates. No production setting changed.
