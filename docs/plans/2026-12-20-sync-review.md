# How UrBudget sync works today

20 December 2026 · [Implementation plan and release criteria](2026-12-20-real-time-sync.md)

**Recommendation** — Keep the encrypted, offline-capable Sync v2 protocol. Give connected devices a way to learn that a commit happened, and give every app the same rules for acting on that information. Fix the financial cases below before enabling faster automatic merges widely. Sharing needs its own permission and key model.

For a person entering a purchase on their phone while the laptop is open, the largest avoidable wait is usually the laptop's next check. Under a perfectly regular 30-second poll with uniformly timed arrivals, that wait alone averages 15 seconds and approaches 30 seconds in the worst part of the cycle. The phone also waits about two seconds after saving. This is an illustration of the timers. Network time, work already running, failures, edit protection and OS suspension can all extend it.

For two people editing at the same instant, either can save against the same old version. A faster connection reduces how often that happens. The merge rules still decide whether the combined result is correct. **Two real purchases should both survive**, even if their amounts and dates match. A balancing adjustment made before a missing purchase arrived needs special care because the adjustment may already account for that purchase.

## Scope and confidence

Reviewed the local working tree on `claude/release-2026-12-integration` based on `fd2641fd`, including uncommitted changes. Files were changing during review. The examples below identify the tested behavior. This is a local assessment of the [three native app stacks and Worker](../../README.md#L112). Desktop covers Windows, macOS and Linux. Mobile covers iPhone, iPad and Android. The website supplies account and API functionality. I found no separate browser budget editor.

I traced the code, ran focused existing suites, instrumented the local Worker and Rust process harness, and reran five independent financial probes against a fresh core build. I used synthetic accounts and budgets. No real account, production infrastructure, mobile hardware or real-time socket was involved. Existing tests that invoke `sync_now` directly demonstrate convergence **when called**. They cannot establish that a missing foreground wake will occur, that the renderer refreshed, or that a suspended phone will run.

## Findings in priority order

| Priority | Finding and evidence | Consequence | Required response |
| --- | --- | --- | --- |
| High | A reconciliation adjustment and a missing cleared purchase through the statement date can both survive. Two adjustments for the same statement can survive too. Reproduced through both merge paths and SQLite reopen. | A combined balance of $800 can replace two views that each show $900. | Recalculate against the statement cutoff. Preserve the original facts and ask a specific question if they cannot be reconciled. |
| High | A transfer import with more than one plausible counterpart offered one candidate in both merge orders. Reproduced. | A person can confirm the wrong pairing without seeing the alternative. | Present all viable candidates or leave them separate and flag the ambiguity. |
| High for sharing | Two approvals explicitly limited to available money can jointly exceed it. The engine returned a note. Success rows are filtered by the mobile summaries and subsequent passes may no longer carry the note. | A user can miss the shortfall, especially with faster refreshes. | Persist actionable warnings, recheck balance-dependent previews and decide the policy for concurrent approvals. |
| High for latency | All three foreground clients rely on timers. The server records changes without a live delivery channel. | An online peer can remain stale for most of a polling interval. | Notify connected devices after a committed change and retain automatic catch-up. |
| High for latency | A second edit during commit stayed pending. Trigger handling while busy differs across hosts. | A successful first upload can leave more work for a later wake. No lost saved edit was observed. | Track new work during every pass and schedule its successor automatically. |
| High for correctness of a new listener | The client can persist a catalog cursor before applying content. A draft blocked download even though the cursor had advanced. | Ignoring an unchanged cursor on editor close can leave an old screen indefinitely. | Track local application separately, recheck on release and keep the revision guard. |
| Medium | Every small edit can transfer the full encrypted snapshot. Even a no-change pass can advance a library version. | Faster timers increase bandwidth, local work, server load and potential wake loops. | Coalesce actual saves, measure each stage and exclude library bookkeeping from triggers. |
| Architectural constraint | Account ownership, journal, credentials and encryption scope are coupled. | Adding a second login to the same subscription channel would neither authorize the budget nor isolate private budgets. | Keep the channel recipient-specific. Introduce explicit membership and budget keys before sharing. |

## One edit from save to screen

1. **Save locally.** The app writes through the [core store](../../crates/urbudget-core/src/store.rs#L1899). A saved revision, a remote identity, an acknowledged local revision and a base for merging have separate meanings in [sync storage](../../crates/urbudget-core/src/sync_storage.rs#L529). The [library](../../crates/urbudget-core/src/budgets.rs#L1783) also holds installation state, outstanding delivery and lifecycle jobs. Editors can have protected, unsaved fields.
2. **Decide when to reconcile.** Native hosts initiate account sync. [Rust sync](../../crates/urbudget-services/src/cloud/sync.rs#L392) serializes work with process and file locking. [Local notifications](../../crates/urbudget-services/src/cloud/notifications.rs) compare local state before and after a pass to identify affected budgets, including partial changes. They do not listen to the server.
3. **Recover first.** [The v2 runner](../../crates/urbudget-services/src/cloud/v2.rs#L2922) loads bootstrap state, checks scope and repairs outstanding work. The server tracks an installation sequence and returns a receipt for an immutable operation. A missing response can mean that the operation already committed. Preserve the original operation and look up its result before issuing another one.
4. **Learn what changed.** [Bootstrap](../../web/src/sync-v2/index.ts#L52) reports protocol, key generation, catalog epoch, high-water mark, retention boundary and subscription state. [Catalog reads](../../web/src/sync-v2/index.ts#L202) return an ordered account journal with a fixed upper bound while paging, up to 100 events per page. [Rust reconciliation](../../crates/urbudget-services/src/cloud/v2.rs#L1418) caches heads and a cursor. Expired history needs a snapshot, explicit status checks for known IDs that are absent, and trash handling. Absence alone is unsafe evidence for deletion.
5. **Process budgets.** [The per-budget path](../../crates/urbudget-services/src/cloud/v2.rs#L2289) considers linked state, local edits, live drafts, conflicts and remote versions. It downloads the requested version when safe, checks again after network I/O and applies or merges using the common base. Locked clients can still make some progress on metadata and receipts. One account pass can visit multiple budgets in sequence.
6. **Publish.** [Sealing](../../crates/urbudget-services/src/cloud/v2.rs#L522) removes designated heavy extras and serializes, compresses and encrypts the remaining budget. The upload limit is 50 MiB. The [send path](../../crates/urbudget-services/src/cloud/v2.rs#L2170) and [mutation routes](../../web/src/sync-v2/index.ts#L267) prepare a manifest, store a blob in R2 when required, and commit under expected version and identity checks. The [repository](../../web/src/sync-v2/repository.ts#L181) updates D1 heads, sequence, journal and receipt under guarded writes. An uploaded blob alone does not establish a committed change.
7. **Reach another screen.** The receiving app has to start its own pass. Its UI then checks the active budget, revision and edit state before reloading. A successful HTTP response, observing a new head, committing to local storage and displaying it are four different milestones.

### Where the waits come from

| Host | Ordinary v2 behavior | What happens if already busy |
| --- | --- | --- |
| [Desktop](../../desktop/src/cloud.ts#L146) | Startup and 30 s polling, focus or online after a 5 s threshold, 2 s quiet after token changes with a 15 s cap. [Local save and reload](../../desktop/src/useBudget.ts#L297) add their own timing. The local database check does not fetch from the cloud. | Returns the running promise. There is no unconditional trailing run for an intervening trigger in that function. |
| [iOS and iPadOS](../../ios/UrBudget/Core/SyncCoordinator.swift#L123) | Starts a pass, then sleeps 30 s after completion. Connectivity changes also wake it. Saves use 2 s quiet and a 15 s cap. Leaving the app requests limited time to finish and schedules refresh. | The busy guard returns the last report or an empty result. A pending display flag alone does not guarantee a second pass. |
| [Android](../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt#L132) | While started, sync then wait 30 s. A separate save flow debounces 2 s without the same foreground cap. [WorkManager](../../android/app/src/main/java/app/urbudget/nativeapp/SyncWorker.kt) has one-time network work with a generation check and 15-minute periodic work. | [Automatic calls](../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L121) can return null while busy. The worker can retry. Save signals also depend on a list of method names. |

The v1 paths generally use 8 s after save and 300 s periodic checks. The [original v2 design](2026-10-28-sync-v2-design.md) and [current protocol](../../web/SYNC_V2.md) provide the compatibility baseline. Keep v1 recovery and migration intact.

## What the local runs demonstrated

### Timing and cost

Using the [multi-process harness](../../web/scripts/sync-v2-instances.mjs) and [local Worker](../../web/scripts/sync-v2-local.mjs), I counted HTTP requests and body bytes at a loopback proxy. Three Rust service processes had independent SQLite stores. After setup and convergence I timed three warm calls per case, verifying the received field each time. The optimized development build used optimization level 3, debug assertions enabled for isolated QA, and no debug symbols. Values are medians in milliseconds, with the minimum and maximum in parentheses.

| One budget | No new local edit | Sender upload | Receiver apply | Median encrypted body each way |
| --- | ---: | ---: | ---: | ---: |
| Empty, rename | 11 (11–11) | 31 (30–33) | 15 (14–16) | 402 B |
| 1,000 transactions, edit one memo | 11 (10–12) | 43 (41–43) | 41 (36–42) | 7,998 B |
| 50,000 transactions, edit one memo | 36 (36–39) | 584 (574–682) | 1,616 (1,205–1,719) | 366,030 B |

These are service calls on a development machine with local workerd, D1 and R2 emulation, concurrent test activity and highly repetitive records that compress well. Some idle passes also observed the sender's previous event. The timings exclude debounce, remote notification, real network delay and UI rendering. Three samples cannot estimate a production percentile. The sum of the two larger medians already exceeds two seconds on loopback. More representative, less compressible fixtures and actual mobile devices are required.

| Operation after setup | Observed HTTP calls | Paths relative to `/api/v2/sync` |
| --- | ---: | --- |
| Check | 2 | `bootstrap` and `catalog/changes` |
| Publish one saved content edit | 5 | Both above, then `mutations/{sequence}/prepare`, `blob` and `commit` |
| Receive that edit | 3 | Both checks, then `budgets/{id}/content` with incarnation and version |

- Eight sequential requests across the two devices would add roughly 640 ms at a hypothetical 80 ms round trip each, before transfer time. The 366 KB blob alone takes about 1.46 s one way at 2 Mbit/s. Both examples use hypothetical network conditions.
- With no other work, two requests per check at 30 s is roughly 240 requests per active device-hour. At one second it is 7,200. Bootstrap also checks eligibility, and [catalog reads can update installation status](../../web/src/sync-v2/index.ts#L195). Short polling multiplies both network and local work.
- [Prepare](../../web/src/sync-v2/index.ts#L267) has an account-wide [fixed-window limit](../../web/src/util.ts#L87) of 1,200 per hour, shared across devices and budgets. It counts applicable prepare attempts, including some retries. A terminal receipt can return earlier. One prepare every three seconds continuously consumes the entire allowance. A smaller debounce needs burst control and server-directed backoff.

### Three transport and scheduling probes

1. **Save during an active commit.** I paused the sender's first commit at the proxy, saved a second transaction and released the first request. The sender reported `uploaded` with `pending=true`. A peer saw only the first transaction. The next sender pass used a new sequence and the peer then saw both. This is evidence that the immutable operation survived correctly. The native scheduling gap is inferred from the busy branches above. The experiment supplied the next call itself.
2. **Draft while a remote change arrives.** With a live transaction checkpoint, the receiver returned `waiting` on `after=2` and again on `after=3`. After discarding the checkpoint, a pass at the same `after=3` downloaded version 2. The catalog position is a record of observed changes. Comparing the cached head with the applied binding is still necessary, even with an empty page.
3. **No content changes.** Two consecutive checks at `after=2` each reported zero changed budgets and no pending edit. `libraryVersion` moved from 36 to 41. [Status writes can bump the version](../../crates/urbudget-core/src/budgets.rs#L2063). A rule that starts a network pass on every library version change can feed itself.

### Financial safety probes

I reran the five supplemental tests using the current Rust core. Four failed their proposed safety expectations. These tests are separate from the passing project suites. The engine currently [intentionally permits some results with a note](../../crates/urbudget-core/src/sync_merge/financial_review.rs#L21). A failed policy assertion alone does not establish a defect.

| Synthetic case | Observed outcome | Recommended behavior |
| --- | --- | --- |
| $1,000 opening balance. Device A adjusts to $900 for Jan 12. B records a missing $100 cleared Jan 10 purchase. | Both inputs show $900. The merge saved $800 and gave no question or note. | Recalculate cleared activity through Jan 12. If the purchase explains the difference, show the revised adjustment for confirmation and keep the purchase. |
| Both reconcile that same $1,000 to $900 on Jan 12 with different generated adjustment IDs. | $800 persisted with a note. The next merge produced no note. | Recognize equivalent reconciliation intent using the account, statement date, prior and confirmed balances and contributions. If uncertain, review the adjustments. |
| Control with a genuine purchase dated Jan 13 after that cutoff. | Correctly retained both rows and $800. | Preserve this result, plus two independent equal purchases. Never deduplicate by amount and date alone. |
| Two $100 checking debits on Jan 10 and 11, one imported savings credit on Jan 11. | Both orders offered the Jan 10 pairing or separate transfers. The other candidate was absent. | Let the person select either eligible entry or keep them separate. Revalidate the selected records when saving. |
| Two $700 allocations in different months, each limited to $1,000 available. | $1,400 assigned with a $400 shortage and note. Sequential approvals stop at $1,000. | Keep independent transactions. Surface a persistent shortfall with a review action. Decide separately whether “limited to available” requires a new approval after competing edits. |

The first two cases exercised both merge entry points in both orders and reopened saved results. The ambiguity concerns a **derived adjustment**. Matching amounts alone cannot establish duplicate purchases. The transfer test observed the specific choice offered and exercised both answers. The approval test used the limited preview and compared sequential execution.

[Desktop settings](../../desktop/src/CloudSettings.tsx#L777) can display notes from the current report. [iOS](../../ios/UrBudget/Screens/Sync/SyncKey.swift#L211) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/SyncApproval.kt#L338) group successful states out of their attention lists. A note in one device's transient merge result is a weak way to communicate a financial change to everyone affected. Test visibility after the next automatic pass, restart and another device's download.

## Verification record

| Executed locally | Result | Coverage boundary |
| --- | --- | --- |
| Worker `sync-v2`, `lifecycle` and `lifecycle-migration` suites | 88 passed | Worker and lifecycle behavior |
| Nine targeted desktop UI suites | 121 passed | Invalidation, transport, badges, conflicts, devices, recovery, move, pairing and budget state |
| [Worker protocol script](../../web/scripts/sync-v2-protocol.mjs) | Passed | Legacy migration, immutable replay, SQL fences, restore, interrupted object upload and key reset |
| [Three-instance script](../../web/scripts/sync-v2-instances.mjs) with `--rounds 300 --large-transactions 50000` | 35 scenarios passed | Includes 900 independent edits, 50,000 transactions, drafts, receipt replay, restarts, account switching, subscription limits, trash, restore and reset |
| Instrumented local harness | Completed all timing samples and race checks | Explicit scheduler wakes, one linked test budget |
| Supplemental financial probes | One control passed, four assertions failed | Reproductions and proposed policy expectations above |

No production SLO, battery estimate or cross-platform live delivery is established by these runs. The [plan](2026-12-20-real-time-sync.md) specifies the missing tests and deployment gates.
