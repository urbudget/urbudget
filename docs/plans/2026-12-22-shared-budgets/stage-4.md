# Stage 4 · Automatic real-time delivery for shared budgets

[Shared-budget architecture and build order](README.md) · [Executable delivery examples](delivery.test.mjs) · 22 December 2026

**Goal.** If Bea clears a transaction on Android, Alex sees it on desktop and Casey sees it on iPad. If Alex edits the amount at the same time, both changes survive. If a socket fails, all three still catch up. Nobody presses Sync, chooses a version, approves a merge or re-enters a key during ordinary use.

**Design.** One budget has one ordered history. Each participating account has its own catalog of changes. Each active client listens to its own account. A WebSocket message means “check your catalog.” Rust already knows how to do that.

## 1. What each stage owns

| Stage | Deliver once | Required proof |
| --- | --- | --- |
| [2 · Ownership and access](README.md#3-authorization-and-the-commit-boundary) | Independent budget UID, grants, permissions, actor-specific receipts, durable per-recipient events, current authorized descriptors, removal and snapshot repair. Return all committed recipient positions from the transaction. | Two people and a viewer converge using only HTTP. No one learns about someone else's private budget. |
| [3 · Keys and recovery](README.md#4-key-distribution-and-access-changes) | Per-budget keys, authenticated envelopes, automatic rotation and recovery, access revisions, local protection, safe retry and a signal for permission changes even when financial data is identical. | Admission works only with complete keys. Removal blocks server access immediately. Rejoin, key rotation and a lost acknowledgment cannot duplicate a change. |
| **4 · Automatic delivery** | Connect those committed positions to existing recipient sockets, keep catch-up reliable under interruptions, coordinate host refresh and measure end-to-end behavior. | Repeat the same traces with notifications enabled, disabled, ignored, delayed, duplicated and lost. Authorized financial and access outcomes agree. Only timing differs. |
| 5 and 6 | Expose invitation and household controls, then launch in measured cohorts. | Independent readiness decisions. Completing Stage 4 does not enable production sharing. |

Build the HTTP contract during Stages 2 and 3, including its tests. Stage 4 consumes it. Keep the current effects writer, engine rules, installation delivery slot, key lifecycle, catalog and live frame version. No socket writes of financial data, extra broker, budget-specific rooms, permanent mobile service or conflict review.

**Compatibility.** Use the [capability gate from the migration plan](README.md#6-migration-and-compatibility). When an account first adopts the new catalog format, bootstrap from an authorized snapshot once and keep its high-water mark. Do not replay older embedded heads through the new grant rules. Preserve pending edits and resolve outstanding deliveries separately. Unpromoted personal accounts keep their existing response format. Toggling live delivery alone never migrates a budget, resets a cursor or rotates a key.

## 2. How the current code changes

| Existing behavior | Stage 4 change |
| --- | --- |
| [Worker dispatch](../../../web/src/sync-v2/live.ts#L43) returns the first matching row. [Commit](../../../web/src/sync-v2/repository.ts#L384) notifies the authenticated user. [Scheduled purge](../../../web/src/sync-v2/objects.ts#L63) has a separate call site. | Use one helper for all successful feed inserts. Read every returned row and address the recipient recorded by the transaction. Reuse it for maintenance and membership changes. |
| [The current head](../../../web/src/sync-v2/repository.ts#L22) contains one `updatedSequence`. [Rust](../../../crates/urbudget-services/src/cloud/v2.rs#L2331) uses it to suppress a sender's echo. | Keep a shared head version independent of recipient positions. Use only the actor's own validated position for this optimization. A member must never receive the owner's private catalog counter. |
| [Changes](../../../web/src/sync-v2/index.ts#L227) carry stored event JSON. [Rust](../../../crates/urbudget-services/src/cloud/v2.rs#L1415) expects a full budget head. Missing active entries get a [status lookup](../../../crates/urbudget-services/src/cloud/v2.rs#L1471). | Consume the Stage 2 minimal events and current descriptors. Handle removal explicitly, including after cursor expiry. A missing head or failed page cannot revoke access by itself. |
| [Rust's coordinator](../../../crates/urbudget-services/src/cloud/live.rs#L149) coalesces wakes. [The pass](../../../crates/urbudget-services/src/cloud/sync.rs#L341) serializes reconciliation and captures before/after state. [The budget loop](../../../crates/urbudget-services/src/cloud/v2.rs#L3209) currently considers all entries. | Retain that one coordinator and pass. Keep access checks and pending receipts ahead of uploads. Measure full-library work before optimizing it. |
| [Connection eligibility](../../../crates/urbudget-services/src/cloud/live.rs#L321) currently needs enabled sync and a readable account key. [UI notifications](../../../crates/urbudget-services/src/cloud/notifications.rs#L35) track financial revision, identity and lifecycle. | Keep socket eligibility independent of the guest's personal subscription. Use authenticated, metadata-only HTTP checks for locked or paused content. Process Stage 3 access invalidations even when the open budget's revision is unchanged. |

These are extensions required by sharing. Current personal accounts still have a single recipient. Apply the same delivery logic to a household of one.

### Example with independent positions

Bea's edit advances the shared budget from version 41 to 42. The database records the edit once. Each account also has private activity.

| Account | Prior catalog cursor | New catalog position | Result |
| --- | --- | --- | --- |
| Alex, owner | 801 | 802 | All of Alex's eligible devices get a hint through 802. |
| Bea, editor | 8 | 10 | Event 9 already exists for Bea. The new event is 10. Her sending phone must still read 9. |
| Casey, viewer | 52 | 53 | Casey receives 53 and can read version 42. |
| Drew, outsider | 19 | Unchanged | No event, socket hint, budget ID or activity count. |

If Bea's reply disappears, her own delivery receipt proves the edit was accepted. It cannot prove she consumed event 9. Each of Bea's devices maintains its own durable cursor. One device catching up cannot silence the others.

## 3. Worker implementation

### Commit once and notify after success

1. In the [existing conditional write](../../../web/src/sync-v2/repository.ts#L285), use Stage 2's authoritative recipient set. Allocate positions and insert the feed rows in the same transaction as the head, edits and access changes. A missing required row aborts the transaction. Never reconstruct recipients using a later roster query.
2. Add `live_recipient` to `live_epoch` and `live_sequence` in the feed insert's returned columns. Consume these rows internally. For each recipient and catalog epoch retain the maximum sequence within that committed batch. Treat counters as decimal strings with integer comparisons. Keep separate epochs independent. Ignore unrelated statement results.
3. Replace the single-result helper with one bounded dispatch over those positions, using [the existing recipient room](../../../web/src/sync-v2/live.ts#L28) and execution context. An empty insert, failed claim, rejected edit or replay produces no new edit hint. A failed room cannot stop another delivery or alter a successful HTTP response. The journal already repairs missed hints.
4. Preserve the existing WebSocket upgrade, lease checks, hibernation, heartbeat, limits and server-selected recipient. A `changed` frame carries only `v`, `type`, `epoch` and `through`. No UID, installation, author, key epoch, grant, role, ciphertext or business data. Session logout, device retirement, reset and account deletion still trigger lease revalidation. Removing access to one budget leaves the person's other subscriptions functioning.
5. Keep [subscription and cohort flags](../../../web/src/sync-v2/live.ts#L15) out of recipient selection. Even a recipient excluded from live delivery gets the durable change. The initiating device cannot decide who is notified.

| Cause | Durable audience and automatic consequence |
| --- | --- |
| Ordinary edit, owner checkpoint or rotation | Current readers, including the actor's account. Each fetches its own authorized descriptor. The actor's other devices also need the hint. |
| Pending invitation or transfer | Only participants entitled to that administrative state. No budget content or key until Stage 3 activation. An accepted invitation must wake the owner so activation does not wait for another financial edit. |
| Admission or ownership transfer | New readers receive current access and the new checkpoint together. Removed grants receive only their own removal. Notify continuing readers of the current version and access state. |
| Demotion, promotion or sponsorship change | Notify each account whose capabilities changed, even if the financial head did not move. Recompute permissions before sending queued work. |
| Revocation, leave or member reset | Record a final removal for the old grant, notify the owner of required rotation and tell affected remaining readers about the hold. No future budget events for the former grant. Account deletion uses the account shutdown path for the deleted recipient. |
| Trash, Restore and purge | On Trash, hide content for members and retain the owner's recovery path. On Restore, send a new incarnation only to surviving readers. Purge removes any remaining eligible catalog entries. Emit no later detail to someone already excluded. |

A delayed hint from an earlier authorized commit can still arrive. The hint has no content. Every read resolves the **current** grant. A former member cannot replay old catalog pages, error responses or receipt metadata to recover a descriptor.

## 4. One Rust catch-up path

### Wake and settle

Keep [`sync_wait`](../../../crates/urbudget-services/src/cloud/live.rs#L302), `sync_now(automatic=true)` and `sync_stop_wait`. A save, valid new hint, ready frame, connectivity recovery, foreground transition or periodic timer requests the same serialized pass. Coalesce redundant signals. If a newer hint arrives during a pass, compare it with the **durably observed** cursor at completion and request one follow-up when needed. A failed pass keeps the previous durable state and follows backoff. Receiving no new socket frames must never strand a pending retry.

Retain [the current per-file batching](../../../crates/urbudget-services/src/cloud/live.rs#L47). A peer hint can start an immediate read without forcing a pending local upload before its deadline. A local save during that read still schedules its own pass. Preserve the existing editor-release wake even at the same catalog position. A long pass must retain its foreground listener lease. Reject frames from a prior account, socket generation or catalog scope.

At the start of [`run_inner`](../../../crates/urbudget-services/src/cloud/v2.rs#L3065), split settlement of a previous immutable delivery from permission to transmit it again. Obtain terminal proof first. Refresh access before retrying content. The commit transaction remains authoritative during a race. When an old authorization is rejected, consume its terminal sequence and clear the slot. Preserve eligible unacknowledged edits with their original identities. An unresolved sequence blocks later writes on that installation while reads and access invalidation continue.

Keep [echo suppression](../../../crates/urbudget-services/src/cloud/live.rs#L277) only when a validated receipt identifies the exact next event in the sender's own scope, the local result is installed, and the event covers only that content publication. Supply an optional actor position in the Stage 2 receipt. For absent, ambiguous, out-of-order, multi-effect or access-changing results, run ordinary catch-up. Never infer an actor position from a shared head, grant, key epoch or another recipient. Neither hint nor receipt advances the stored cursor.

### Consume the feed safely

1. Read the last committed cursor for the active account and catalog epoch. Ask the existing changes endpoint for the next page. Pin the first HTTP `through` for subsequent pages. Validate scope, ordering, progress and range. A hint is a wake-up only.
2. Resolve the distinct affected UIDs and grants using the Stage 2 batched descriptor lookup. Avoid a request per edit or budget. Replies may contain a newer current head than the page originally referenced. Apply only monotonic access and content observations. Do not skip the intervening feed positions. Redact superseded entries while retaining their sequence coverage. A genuine gap requests snapshot recovery.
3. Persist each validated page's access decisions, latest required content versions and next cursor together in the library database. Reuse the catalog's desired head and the store's applied version to identify outstanding work. Never add a second delivery queue. If the app exits after the page commits and before downloading, the next pass still sees the unapplied head. If the page fails, retain the prior cursor.
4. Apply access loss ahead of ordinary content. Persist the grant-specific denial and last known access revision even after removing the local listing. Reject pending callbacks for the old grant. A delayed removal cannot hide a rejoined budget. A stale descriptor cannot restore the removed grant. Use the roster revision for membership changes and the Stage 3 write permission revision for pending edits. Keep local notification revisions separate from financial revisions.
5. On expired cursor or changed scope, discard the old page window and perform an authorized snapshot plus known-ID status reconciliation, including owner Trash. A scoped status query for a previously known `(uid, grant)` must explicitly answer current, hidden or no longer accessible. A generic denial reveals no current owner or new grant. Treat a failed or incomplete request as unknown. Use the snapshot's own high-water mark and catch up again for later changes. Support removal recovery even after its event was compacted.
6. For each eligible local budget, use [the existing verified read](../../../crates/urbudget-services/src/cloud/v2/read.rs#L8) and ordered effects. Apply the correct Stage 3 epoch and validate the current binding again before installation. Preserve drafts and existing download preferences. Cloud-only and evicted entries receive metadata without forcing content downloads. A locked budget, missing envelope or live editor cannot prevent another budget from progressing.
7. Publish due work through the existing sender. On a stale parent or rotated key, verify receipts, apply accepted effects and retry only remaining authorized edits. Emit one scoped report including access changes even after a partial failure. No socket event can create a transaction, certify a delivery or trigger a financial decision.

### Interrupted access and automatic recovery

* **Owner offline during removal.** The server immediately blocks the removed account. Remaining users can read the last authorized state and retain eligible pending work. The next unlocked owner device sees rotation pending, installs one checkpoint and wakes remaining recipients. No key exchange or owner prompt in the sync UI. If no owner device is available, publication on that budget waits as specified in [Stage 3](README.md#membership-and-key-transitions).
* **Lock or pause.** No new content transfer or key disclosure. Where the signed-in host permits a check, reconcile minimal access metadata and delivery receipts. Purge denied cached access without waiting for a key. If the user disabled automatic networking entirely, respect that choice. Revalidate on the next authorized contact before resuming. An offline device cannot learn of removal immediately.
* **Late event or interrupted edit.** An editor can defer incoming content while a form is open. Access loss takes priority over the form. Block further writes, clear unauthorized views and isolate unsent work under the existing recovery policy. A later promotion or new grant cannot automatically publish old disallowed edits.
* **Scope replacement.** On logout, account switch, reset or retirement, stop the listener and discard scheduled callbacks for the old scope. Separate account credential changes from a budget key rotation. Reconnecting a socket or changing the active budget must not manufacture a reset.

## 5. Platform implementation and tests

The hosts drive lifecycle and rendering. The Rust service owns ordering, authorization decisions for local operations, network scheduling and retry. The Worker remains responsible for server authorization. Give every host the same typed report with local identity, access revision, resulting capabilities and existing content revision. Reject stale results after a switch. On app restart read the persisted access state even when no new report arrives.

| Surface | Change and required test |
| --- | --- |
| **Worker, D1, R2 and Durable Objects** | Exercise commit, maintenance, scheduled purge, account controls and lease expiry through the same recipient dispatcher. Test an eight-account household, several devices per account, different live cohorts, one failing room and disabled delivery. Confirm that private edits never wake unrelated accounts. |
| **Rust services and transport** | Update [transport head and receipt decoding](../../../crates/urbudget-sync-transport/src/lib.rs#L47), [catalog storage](../../../crates/urbudget-core/src/budgets.rs#L2765), coordinator and [notification capture](../../../crates/urbudget-services/src/cloud/notifications.rs#L47). Test restarts after each durable boundary, counters above JavaScript's exact integer range, simultaneous writers, deferred downloads, receipt gaps, rotation, changed permissions at the same financial version and a viewer receiving without a writable store. |
| **macOS, Windows and Linux** | Update [React's automatic pass and invalidation](../../../desktop/src/cloud.ts#L168) and [Tauri](../../../desktop/src-tauri/src/lib.rs). Keep one listener per shared Rust runtime. Coalesce focus and online wakes with the periodic timer. Invalidate every window on access loss, including unsaved forms, before considering deferred financial refresh. Test two windows, multiple processes, sleep, network switch, exit during upload, restart and Linux without a keyring. |
| **iPhone and iPad** | Reuse [SyncCoordinator](../../../ios/UrBudget/Core/SyncCoordinator.swift#L132), [background refresh](../../../ios/UrBudget/Core/SyncCoordinator.swift#L258), [store](../../../ios/UrBudget/Core/BudgetStore.swift) and [widget refresh](../../../ios/UrBudget/Widgets/WidgetSync.swift). Share listener ownership across active scenes. On last background transition stop the listener and preserve pending work. Revalidate before writing widget data or executing intents. Test two scenes, protected data unavailable, expired background time, wake after removal and device unlock. |
| **Android phones and tablets** | Keep [Activity lifecycle](../../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt#L115), [NativeServices](../../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt#L226) and [WorkManager](../../../android/app/src/main/java/app/urbudget/nativeapp/SyncWorker.kt#L11) on the same automatic pass. Do not lose an offered wake when another pass is running. Check the current account and grant before background imports, SMS posting, shortcuts and [widget refresh](../../../android/app/src/main/java/app/urbudget/nativeapp/widgets/WidgetRefresher.kt). Test activity recreation, process death, split screen, logout and background completion racing foreground refresh. |
| **Web account management** | Any access or subscription mutation from the website must use the same Worker transaction. Keep budget plaintext and keys in the native apps. Test a sponsor lapse and an account deletion initiated outside the app while all devices are open. |

**Timing expectations.** Foreground clients aim for real-time updates. Preserve the existing 30-second automatic repair check. Keep that deadline independent of socket traffic and unrelated save activity. A completed catalog check can satisfy it. A slow request or overlapping host callback must not silently add another full interval. Request catch-up immediately on foreground, network recovery or unlock. Background mobile work is opportunistic. The existing iOS and Android jobs can make progress while allowed. The next foreground pass repairs anything missed. No continuously open background socket or push infrastructure is needed.

## 6. Build order and release gates

| Order | Deliverable | Exit check |
| --- | --- | --- |
| 1 | Agree on the Stage 2 return columns, authenticated recipient status response, optional actor position and Stage 3 access report. Extend the current [independent-client harness](../../../web/scripts/sync-v2-instances.mjs#L414) to use different synthetic accounts, installations and recipient counters. | The entire household scenario below passes with sockets disabled. Setup can use internal commands. Ordinary changes use normal application edits and automatic scheduling. |
| 2 | Implement the Worker dispatcher and test [live recipient feeds](../../../web/test/sync-v2.test.ts#L1142), maintenance, credential replacement and failed broadcasts. | The dispatcher groups each committed batch into at most one send per recipient and epoch. Failed or duplicate deliveries leave database outcomes identical. |
| 3 | Qualify Rust pagination, receipt handling, retries, wake coalescing and durable access changes against real D1 and R2 in local testing. | Kill the process after every durable step. Restart always reaches the same authorized state. No manual repair, echo loop or blocking of unrelated downloads. |
| 4 | Wire the shared report into every host and all background entry points. Extend [desktop clock tests](../../../desktop/src/cloudLive.test.tsx#L71), [Android CI](../../../.github/workflows/android-native.yml), [iOS CI](../../../.github/workflows/ios-native.yml) and the [three desktop runners](../../../.github/workflows/sync-v2.yml). | Run UI tests on macOS, Windows, Linux, iPhone, iPad, Android phone and tablet. Include physical mobile devices, release builds and a guest with no personal subscription. |
| 5 | Rehearse isolated hosted staging with live off, then shadow, then active with normal saves, then faster saves. Exercise real reconnects, lease renewal, network changes, slow storage, crowded households and rollback. | Demonstrate correctness in every mode and meet the applicable latency and cost gates. Publish evidence by platform before moving to invitation UX. |

### One household scenario across all modes

Use Alex on two devices, Bea on two, Casey as viewer and Drew as outsider. Each account has private data. Reuse identical legacy budget and installation IDs across accounts. Give every account a different catalog position. Rotate each supported host through sender, receiver and viewer roles.

1. Clear a transaction and independently change its amount. Then perform conflicting same-field edits, Undo, scheduled entries and private writes. Compare financial state, ordered receipts and field writers. Verify the viewer only receives. No private event reaches another account.
2. Delay an HTTP page, insert more than 100 events, duplicate and reorder hints, drop an acknowledgment, restart one client and expire another cursor. Verify the sender never skips a peer event. A failed download must resume even when the cursor has already caught up.
3. Revoke Bea during upload, during download, offline and while a form is open. Test both possible commit orders. Disconnect the owner before rotation, then unlock another owner device. Verify the access hold, automatic resumption, unrelated private sync, removal cleanup and no post-removal data disclosure. Reinvite Bea and deliver an old removal late.
4. Demote an editor without changing financial data. Exercise shortcuts, widgets, an SMS or bank import, another window and a stale background callback. Promote again. Only newly authorized work can publish.
5. Restore from Trash, transfer the budget, reset a member account, change sponsorship, retire an installation, reject an old client, interrupt a key change and replay prior responses. Compare final state with the HTTP-only result for the **same server acceptance order**. Independent runs can legitimately accept concurrent edits in a different order.

The test driver can interrupt the network and inspect local state. It must never rescue a timed case with manual `sync_now`, a polling helper that performs sync, a forced reload or a second edit. Use the real host timers or their controlled test clocks.

### Performance and operations

Retain the [existing timing targets and measurement conditions](../2026-12-20-real-time-sync.md#L26). These targets still need measurement on release builds.

| Measure | Gate |
| --- | --- |
| Foreground, connected, unlocked, already downloaded, no blocked editor or backlog, payload at most 100 KiB, RTT at most 80 ms per device and at least 10 Mbit/s both ways | p95 commit to **rendered** peer change ≤1 second with active live delivery. Separately target p95 local save to rendered peer change ≤2 seconds with faster saves enabled. The default two-second sender delay alone consumes the second target. |
| All live hints silently lost | Start an authoritative HTTP repair within 35 seconds on an eligible, idle, online foreground device. Record time to apply separately. Test delayed and rejected requests as separate backoff cases. |
| Large and busy households | Compare 1, 2 and 8 accounts with 1k, 10k and 50k transactions. Measure time to apply, p95 wake bursts, foreground stalls, battery, memory, database writes, lease checks, object reads and bytes per edit. No repeated full-budget download per hint, idle loop or regression in personal save behavior. |
| Permission change | Reject unauthorized reads and writes at the server as soon as removal commits. Measure time to local enforcement separately for active, disconnected and suspended devices. No UI write after a denial is installed locally. |

Instrument saved, committed, hint received, HTTP checked, locally applied and rendered as distinct steps in synthetic traces. Use a common test clock or account for host clock uncertainty. Production diagnostics should contain aggregate timings, counts and reason codes only. Avoid budget IDs, membership graphs, names, amounts, keys or tokens. Compare active to HTTP-only results by host, account size and delivery mode. If scanning all budgets dominates, narrow processing to affected and already pending entries only after tests prove equivalence for recovery and lifecycle jobs.

Use [existing rollout controls](../../../web/SYNC_V2.md#enablement-and-rollback). Never couple sharing entitlement to live eligibility. Test a household with only some members selected for live delivery. Disable `SYNC_FAST_SAVES` for publication pressure, then disable `SYNC_LIVE_ENABLED` for listener problems and prove HTTP recovery. A confidentiality, authorization or integrity failure requires freezing the affected sharing operation under [the earlier rollback policy](README.md#6-migration-and-compatibility). Turning off hints alone cannot fix a permission error. Retain revocation and recovery. Production remains a separate release decision.

## 7. Evidence from this planning round

| Locally exercised | Result and limitation |
| --- | --- |
| Current Rust coordinator, Worker recipient feed and desktop UI | 7 Rust, 4 Worker and 8 desktop tests passed. These are focused tests of current behavior. |
| Current local Worker, D1, R2 and three independent Rust processes | 15 live cases passed. The disabled and shadow runs each passed setup and the 30-second HTTP repair case. These represent devices of one synthetic account. Native device tests remain outstanding. |
| [Stage 4 reference examples](delivery.test.mjs) | Eight passing design checks cover per-recipient aggregation, integer precision, duplicate or stale hints, pagination, rollback, access loss, rejoin and an actor receipt gap. This small model exercises proposed rules in memory. The real multi-account suite remains a release gate. |

Repeat the focused checks from the repository root. The final three commands need loopback access and the local Worker dependencies.

```sh
node --test docs/plans/2026-12-22-shared-budgets/delivery.test.mjs
cargo test --locked --manifest-path crates/Cargo.toml -p urbudget-services --lib cloud::live::
npm --prefix web test -- test/sync-v2.test.ts -t "live recipient feeds"
npm --prefix desktop run test:ui -- src/cloudLive.test.tsx src/cloudInvalidation.test.ts
cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa --features keyring
node web/scripts/sync-v2-instances.mjs --live
node web/scripts/sync-v2-instances.mjs --live-off
node web/scripts/sync-v2-instances.mjs --shadow
```

No product or production changes were made. Real cross-account integration, signed native runs, hosted staging, rendered latency, security and cost qualification remain implementation gates.
