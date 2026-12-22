# Real-time sync for UrBudget

20 December 2026 · Proposed implementation · [Current system, measurements and reproduced cases](2026-12-20-sync-review.md)

[Delivery order](#delivery-order) · [Verification and rollout](#verification-and-rollout) · [Product decisions](#decisions-to-record-before-release)

## Decision

**Keep one way to transfer budget data. Add one way to tell an open app that something changed.** Continue saving locally and running Sync v2 over authenticated HTTP. After a commit, send a small notification over a foreground WebSocket. Each device then asks the existing service for changes since its own saved position. The proposed goal is for a typical small edit to appear on another open device within two seconds in at least 95% of eligible cases. Use a shared Rust coordinator to decide when a pass is needed across all clients.

The new channel carries no transactions or budget identifiers. Its timing can still reveal activity, so it needs the same account isolation as the catalog. A lost notification can cost time. It must never cost a saved edit, bypass authorization or determine a balance. The same HTTP reconciliation path must work with the channel disabled throughout an outage.

| User situation | Behavior to deliver |
| --- | --- |
| Phone saves a purchase while desktop is open | Save locally without waiting for the network. Send soon after the save. The desktop fetches the committed version, updates balances and preserves selection. |
| Both devices enter different purchases | Preserve both once, even with identical dates and amounts. Recalculate from the combined ledger. |
| Both change the same fact | Keep the local work and show a focused review if the common-base merge cannot resolve it. Reject an answer if the facts changed while the review was open. |
| The receiving device has an unfinished form | Show “Changes available” where useful. Preserve the draft, then automatically reconcile as soon as it is safe. |
| Offline, suspended or locked | Keep durable work, use allowed background opportunities and catch up on reconnect, unlock or foreground. Show pending work truthfully. |
| Two different people eventually share one budget | Each signs in separately, receives only authorized changes and retains private budgets. Membership is a later, versioned feature. |

### Acceptance targets

These are **proposed release gates**, to validate against the baseline. Times start at durable local save, so also measure user action to save separately. Use a single test controller clock or instrumented clock alignment for cross-device timing.

- **Interactive case** — target p95 ≤2 s from save to visible peer revision, including sender delay. Also target p95 ≤1 s from server commit to visible peer revision. Start with both apps foreground, connected and unlocked, one already linked active budget, encrypted body ≤100 KiB, round trip ≤80 ms per client, ≥10 Mbit/s each way, no conflicts, no live form and no backlog. Record the share of real sessions outside this cohort. A tiny fast cohort is insufficient evidence.
- **Large case** — separately time real-shaped 1k, 10k and 50k transaction budgets, less compressible content, many budgets and slow mobile connections. Require no regression against the same builds with live sync off in processing latency, memory and UI responsiveness. Set a separate large-budget target after measurement. Do not promise two seconds for every snapshot.
- **Recovery** — even if a notification is deliberately lost, start a repair check within 35 s while foreground, eligible, idle and online at launch settings. After reconnect, foreground, unlock or final editor release, request a pass immediately. During backoff, honor the next permitted time. Test latency to updated content separately.
- **Correctness** — zero lost or duplicate accepted operations, stale overwrites, leaked account events or abandoned form fields. Every deferred edit has a durable record or remains protected by its editor. Every unblocked client converges after the network recovers and writes stop. Blocked cases expose the precise action needed.

## Design and scope

```text
Writer UI → local SQLite save → shared scheduling decision → existing v2 HTTP upload
                                                            ↓
                                 R2 object + guarded D1 commit and event
                                                            ↓ best effort
                                     recipient's Durable Object → foreground sockets
                                                                            ↓
Reader UI ← safe reload ← local apply or merge ← existing v2 HTTP catch-up ← same scheduler
                                                         ↑
                            also runs after reconnect, resume, manual sync and repair timer
```

Use one Cloudflare Durable Object per **recipient account**, selected inside the Worker. This fits the existing per-account journal and lets a single connection cover every budget a person can see. No always-running process is needed on the phone in the background. The object manages connections only. D1 remains authoritative for versions, permissions, event order and receipts. R2 holds encrypted objects. Client SQLite remains authoritative for unsent local work.

| Alternative | Consequence | Decision |
| --- | --- | --- |
| Poll every second | About 7,200 idle requests per active device-hour in the measured two-call path, with repeated local checks. | Retain polling for repair. |
| Conditional HTTP or long polling | A useful fallback if upgrades are unavailable. Holding requests across Workers still needs a way to signal a newly committed event. | Use the existing bounded poll first. Assess a cheap conditional check if idle work dominates. |
| Send full budgets or edit commands over sockets | Creates a second path for retry, authorization, ordering, encryption, migration and recovery. | Keep payloads on v2 HTTP. |
| Replace snapshots with a transaction log or CRDT | A separate storage and accounting migration. It would still need rules for reconciliation, permissions and dependent approvals. | Profile first. Revisit only if full snapshot cost blocks an agreed target. |

### Four rules that make this safe

1. **The notification is advisory.** Only validated HTTP responses advance catalog state. Only the existing durable apply or receipt path advances a binding or acknowledges local revisions. The socket never marks a budget synced.
2. **Separate positions.** Track catalog observation by account and epoch, downloaded/applied version by full remote identity, the rendered revision by local budget and the acknowledged local revision separately. Keep the existing [binding](../../crates/urbudget-core/src/sync_storage.rs#L12) and [journal](../../web/migrations/0012_sync_v2.sql#L76). Reconstruct unfinished work from persisted heads, bindings, intents, jobs and reviews at startup.
3. **One execution path per installation.** Automatic, manual, background and review work use the existing sync locks and receipt sequence. A new wake arriving during a pass has a guaranteed follow-up. No notification handler mutates a budget directly.
4. **Permission is checked at use.** Only the authenticated recipient can subscribe. A connected socket grants no budget access. Recheck read and mutation rights including commit, key generation, incarnation, lifecycle and expected remote version. Preserve read and recovery paths allowed by existing subscription policy.

## Delivery order

| Step | Work package | Dependency | Exit condition |
| --- | --- | --- | --- |
| 0 | Characterize automatic delivery and financial safety | Current checkout | Repeatable baseline and regression fixtures |
| 1A | Resolve ambiguous accounting and preserve actionable notices | 0 | Financial gates pass or an explicit product rule is tested |
| 1B | One scheduling policy and reliable follow-up | 0 | All hosts pass the same traces without sockets |
| 2 | Worker notification channel behind a disabled flag | 0, can proceed alongside 1 | Local Worker and staging isolation and failure tests pass |
| 3 | Shared listener and native lifecycle integration | 1B and 2 | Desktop, iOS and Android pass automatic end-to-end tests |
| 4 | Shorten delays selectively, measure and roll out | 1A and 3 | Latency, safety, cost, power and rollback gates pass |
| 5 | Separate shared-budget protocol | Design seams in 1–3, implement after 4 | Multi-account authorization, encryption and revocation gates pass before invitations open |

Steps 0–4 deliver same-person real-time sync. Step 5 is deliberately a separate release. Preserve private v2 budgets, v1 migration and old clients throughout. The next engineering change should be the automatic two-client test in step 0.

### Step 0 · Establish the baseline

- Extend [the three-process harness](../../web/scripts/sync-v2-instances.mjs) and [QA service](../../crates/urbudget-services/examples/sync_qa.rs) with an automatic mode. After initial enrollment, disable helper calls to `settle` and manual `sync_now` for the measured interval. Connect two actual host schedulers or the shared scheduler with host adapters. Until the shared coordinator exists, use the current hosts as the control. Save on A, then observe B's database revision and rendered state independently with a timeout. A read-only observation must not wake sync. Run the same scenario with sockets off and on.
- Record monotonically timed stages for local commit, scheduled start, bootstrap, changes, prepare, upload, commit, notification sent and received, content fetch, apply and visible UI. Count wake reasons, bytes, budgets visited, pending age, receipts recovered, retries, rate limits, reconnects, fallback recoveries, edit blocks and battery impact. Use synthetic identifiers in test traces. In production collect only aggregate bucketed measurements under the app's privacy settings. Exclude names, account and installation IDs, budget IDs, credentials, payloads, amounts and raw errors.
- Turn the [three scheduling probes and five financial cases](2026-12-20-sync-review.md) into permanent Rust and host regression tests. Add a same-amount, same-date independent purchase control, crash after committed receipt, paused download with an edit in flight and a third client offline across a reset. Document expected results before changing timing.

### Step 1A · Protect the meaning of a merge

- In [financial review](../../crates/urbudget-core/src/sync_merge/financial_review.rs) and related reconciliation code, use recorded statement evidence to identify generated adjustments. Recompute through the statement date with the merged postings. Preserve both historical inputs and the person's actual purchases. Resolve provably equivalent intent once. Ask which adjustment remains valid when evidence is incomplete or competing. Never silently delete an ambiguous row.
- For imported transfers with multiple candidate counterparts, retain every viable mapping. Offer the specific options and “keep separate”, with existing choice fingerprints and [stale-answer validation](../../crates/urbudget-services/src/cloud/review.rs). Test both orders and another remote edit while review is open.
- Treat unchanged user-entered transactions differently from derived decisions such as “assign up to available” or a statement adjustment. Before confirming a balance-dependent action, compare the preview's local revision and relevant inputs with the latest safely applied state. If a newer head is known, keep the form, refresh and reprice when safe. Allow offline work with a clear pending state. A preflight read cannot serialize two simultaneous saves. Continue checking on commit and merge.
- Proposed default for an already merged over-allocation is to preserve both approvals, surface the shortage and offer a correction. If the product promises a strict combined cap, require reapproval for the affected proposed allocation. Never silently scale an approved amount. Keep the independent-purchase control under either rule.
- Store structured actionable notices with the successful local apply, scoped by identity, version and reason, with deduplication, dismissal and recovery after restart. A following clean pass must not erase them. Recompute observable warnings on receivers where possible. For facts only the merging client knows, specify compatible encrypted metadata before promising all participants will see them. Do not put financial details in socket frames. Test desktop, VoiceOver, TalkBack and localized text.

### Step 1B · Make scheduling reliable before making it faster

Add `cloud/coordinator.rs` to [urbudget-services](../../crates/urbudget-services/src/cloud/). Implement a deterministic state machine with an injectable monotonic clock. Keep [the existing sync entry point and locks](../../crates/urbudget-services/src/cloud/sync.rs#L805). Initially match today's timing. Route every automatic source through one policy instead of running independent platform timers indefinitely.

| Signal | Coordinator action |
| --- | --- |
| Durable local user change, import, undo, schedule, restore, widget or lifecycle job | Record a new work generation after the successful write. Start or extend a bounded save batch. Include edits to non-active budgets. Do not trigger on renderer loads, receipt bookkeeping or a library counter alone. |
| Foreground, connectivity restored, socket ready, session replaced, user request | Request a reconciliation now, coalescing equivalent triggers. Retain a manual result tied to the requested generation. |
| Remote change | Accumulate the highest hinted sequence for the current epoch. Briefly coalesce bursts. A different epoch requests authoritative bootstrap. |
| Editor saved or discarded, review resolved, key unlocked, account becomes eligible | Retry deferred work even without a new event. Re-read state after the transition. |
| Another wake while syncing | Increment the requested generation under the same lock that marks the pass running. Preserve the new reason and any deadline. |
| Failure, offline, rate limit or genuine conflict | Keep pending durability. Retry only after appropriate backoff, connectivity, eligibility or explicit user action. Continue other eligible downloads where safe. |

**Execution algorithm**

1. On wake, validate a session generation bound to the current signed-in account, installation and data directory. Under a short coordinator mutex, merge reasons, deadlines and the new generation. Arrange one timer or one running pass. Drop the mutex before I/O.
2. At start, snapshot the requested generation, reasons and target. Get fresh host readiness for the current open budget. Run the existing serialized reconciliation. Let existing receipt recovery, catalog reads, lifecycle work, review and compare-and-swap guards own all state transitions.
3. On completion, under the same mutex, mark **only** the starting generation serviced and clear running. Recheck newer generations, the persisted observed position, any newer local revision than the acknowledged revision, pending intents and eligible deferred heads. If new work is due, schedule one trailing pass immediately or at its save deadline. An arrival racing with completion always sees either a running task or the cleared slot.
4. Keep blocked work distinct from runnable work. An unchanged waiting draft, unresolved conflict, disabled publication, missing key, stale socket hint or unchanged failed receipt must not create a tight loop. Use bounded retries with jitter and retry dates. When the blocker is removed, wake even if catalog and local edit generations are unchanged. After a crash reconstruct work from SQLite and reconcile on launch.
5. Return actual completion reports to each host, including local changes that committed before a later failure. Apply [existing invalidation checks](../../desktop/src/cloud.ts#L139) against the **current** budget, draft, operation and revision both before and after an asynchronous reload. Refresh library lists, status and widgets independently from replacing a visible form.

Drive the save signal from durable service outcomes. Audit the existing Android method list, desktop token effect and iOS save notifications against every writer, including native background work and secondary processes. Keep explicit OS work scheduling for writes outside the active process. A memory-only signal cannot replace a cross-process check.

**Exit tests** — fake clock and barrier tests at start, mid-upload, mid-download and the final idle transition. Delay a commit, save twice, and require both rows to arrive with no test-forced wake. Release an editor at an unchanged cursor and require exactly one safe apply. Run a no-change sender echo, idle library-version bumps, continuous saves, failed network, two processes and repeated foreground events. Verify bounded calls, no busy spin and durable restart.

### Step 2 · Add a small authenticated Worker channel

**2.1 · Connection**

- Add `GET /api/v2/sync/live`, an optional capability in [bootstrap](../../web/src/sync-v2/index.ts#L52), a `SyncLive` Durable Object and a separate disabled-by-default live flag. Update [Worker bindings](../../web/src/env.ts), [entry point](../../web/src/index.ts), [production config](../../web/wrangler.jsonc) and [local config](../../web/wrangler.sync-v2-local.jsonc). Verify class registration with the pinned Wrangler dry run and a staging upgrade using [Cloudflare's migration procedure](https://developers.cloudflare.com/durable-objects/reference/durable-objects-migrations/). Keep D1 sync data independent of the object.
- Use WSS in production. Accept native bearer authentication and the existing `X-Sync-Installation`, `X-Sync-Generation` and `X-Sync-Epoch` headers. Require v2 and an active installation belonging to this authenticated principal, with valid session and scope. Bootstrap and register over existing HTTP first. Explicitly reject cookie-only requests and disallowed browser origins. [Shared HTTP authentication](../../web/src/auth.ts#L123) also accepts cookies. Do not place credentials in URLs, WebView scripts, debug logs or attachment metadata. Verify that global middleware preserves the 101 upgrade.
- Resolve the object internally from the authenticated recipient. Strip any caller-supplied routing metadata. Expose no public publish method or user-selected subscription. Store only minimal trusted connection metadata, such as opaque session handle, installation and expiry. Use [hibernating WebSockets](https://developers.cloudflare.com/durable-objects/best-practices/websockets/) with `acceptWebSocket`, serialized attachments and `getWebSockets` after wake. Losing the in-memory object must never lose durable work.
- Bound sockets per account and installation, handshake rate, frame size and heartbeat rate. Server accepts only the defined control frames. Reject unknown client messages. Revalidate session and installation on delivery and at a bounded lease renewal, close immediately on known sign-out, account deletion, retirement or reset, and fail closed on validation failure. Measure the cost of batched checks. Follow [OWASP WebSocket guidance](https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html) and test revocation during hibernation. A heartbeat cannot renew authorization.

**2.2 · Event contract**

```jsonl
{"v":1,"type":"ready"}
{"v":1,"type":"changed","epoch":"opaque-catalog-epoch","through":"1842"}
```

These are separate example frames. Register the socket before sending `ready`. On every ready, the client requests an unconditional HTTP catch-up. Buffer further hints while that call runs. A commit just before registration is covered by catch-up. A commit during catch-up requests a trailing pass if needed. Continue HTTP work while the connection is opening or broken.

Compare decimal sequence strings numerically with validated bounds, using the same rules as the existing [changes endpoint](../../web/src/sync-v2/index.ts#L213). Never compare a sequence across epochs. A mismatched epoch forces bootstrap without adopting scope from the socket. Coalesce duplicates and reordered frames, including echoes of a writer's own commit. Do not blindly suppress an installation's events, since another window or a lost response may need them. A target already observed can suppress a redundant **hint** only. It cannot suppress independent local or deferred work. If a hinted position remains ahead of HTTP results, retry with bounded backoff then fall back to ordinary repair.

**2.3 · Publish only committed events**

| Authoritative write site | Trigger |
| --- | --- |
| [Budget writes](../../web/src/sync-v2/repository.ts#L181) | Newly committed journal entry for create, update, trash, restore or other budget lifecycle change |
| [Control writes](../../web/src/sync-v2/repository.ts#L203) | Migration or reset creates an epoch and bootstrap event. Invalidate old subscriptions and re-bootstrap eligible clients. |
| [Scheduled trash expiry](../../web/src/sync-v2/objects.ts#L42) | Newly committed purge event, including when no editor is online |
| Session or installation changes | Close affected connections separately. No synthetic financial event. |

Capture a new event's epoch and sequence from the actual conditional event insert in the [D1 batch](https://developers.cloudflare.com/d1/worker-api/d1-database/). Test `INSERT ... RETURNING` against local and staged D1, or inspect that statement's affected rows and read a current scoped high-water mark after success. Identify the statement explicitly. An HTTP 200, a staged upload or an old accepted receipt is insufficient. Publish for the batch that actually appended the event, including commits from an older v2 sender. Cancelled, expired, rejected or replayed operations must not generate a fresh change.

After batch success, schedule delivery independently of the mutation response. A failed broadcast can be counted and dropped. Never change a successful receipt, retry a purchase or roll back an object because publishing failed. [Worker `waitUntil` has bounded execution time](https://developers.cloudflare.com/workers/runtime-apis/context/). The existing durable journal plus the reconnect and repair reads close this gap. Avoid a second durable queue for these hints. Future permission fan-out has stronger requirements in step 5.

**Exit tests** — use local workerd plus staging hibernation and deploy tests. Exercise two users, several installations and one disconnected reader. Reject invalid scope, revoked sessions, cookie-only requests and publish attempts. Verify every row above, reset sequence restarting at one, no notification before commit, failure immediately after commit, lost response replay, duplicate delivery, failed fan-out, a receiver connecting during commit and an old v2 writer. The normal HTTP suites must pass with the entire channel unavailable.

### Step 3 · One listener and thin platform adapters

Add `cloud/live.rs` on the existing [Rust executor](../../crates/urbudget-services/src/lib.rs#L66). Prefer a single maintained WebSocket client with TLS and platform trust compatible with the current HTTP client. First run a connection spike on all five operating systems, including a proxy that refuses upgrades, certificate validation, IPv6 and sleep. If a platform requires native sockets, keep only byte transport native and reuse the coordinator and protocol tests.

- Own one cancellable listener per active signed-in installation and session, shared across windows or scenes. Start only with live capability, automatic sync allowed, an eligible v2 installation, connectivity and an active app. A locked client keeps existing permitted metadata and receipt checks. The initial socket policy may disconnect while locked and always catch up on unlock. Never use a socket to unlock or publish.
- Bind all callbacks to a session generation. On account switch, sign-out, retirement, reset, disable or last foreground host leaving, cancel the listener, clear buffered hints for that identity, and ignore stale callbacks and timers. Preserve persisted account-specific unsent work. On resume, schedule HTTP immediately even if a socket handshake hangs.
- Detect silent disconnects with an activity timeout and a bounded ping/pong while foreground. Trial a 45 s idle ping and 15 s response timeout, then profile power and network behavior. [Durable Object auto-response](https://developers.cloudflare.com/durable-objects/api/state/) can handle a fixed heartbeat through hibernation. It proves connectivity only. Reconnect with full jitter and an exponential ceiling, initially 1–60 s, reset after sustained health. Back off unsupported endpoints for the session, re-bootstrap changed scope, and stop retrying invalid credentials until refreshed.
- Provide internal operations for host lifecycle, editor readiness, scheduling and report observation. Pass a coalesced wake token to the active host to supply fresh edit safety for a run. If a background host executes, use the existing conservative readiness and checkpoint protections. Prefer cancellation-safe callbacks or a dedicated bounded wait off the UI thread. Never hold a sync lock, SQLite transaction or serialized command dispatcher for the lifetime of a socket. Preserve manual sync, explicit conflict resolution and current error handling.

| Host integration | Changes and tests |
| --- | --- |
| **Tauri on Windows, macOS and Linux** — [native cloud bridge](../../desktop/src-tauri/src/cloud/sync.rs), [React coordinator](../../desktop/src/cloud.ts), [budget state](../../desktop/src/useBudget.ts) | Emit a non-sensitive scheduling event from Rust and return the existing report. Supply fresh `canAdoptIncoming`. Avoid triggering uploads on a reload token. Test two windows, minimize, focus, standby, token change mid-download, switching active budget, exit flush and WebSocket blocked by a proxy. Keep the local database watcher for external writes. |
| **iPhone and iPad** — [Rust bridge](../../crates/urbudget-ios/src/lib.rs#L114), [store](../../ios/UrBudget/Core/BudgetStore.swift), [coordinator](../../ios/UrBudget/Core/SyncCoordinator.swift) | Keep one subscription across active scenes. Do not keep a synchronous FFI stack waiting indefinitely. Deliver events off the main actor, apply view changes on the main actor. End the listener on suspension, preserve bounded finish and scheduled background work. Test cancellation, reconnect, two scenes, kill after save, draft restore and unlock. |
| **Android** — [JNI](../../crates/urbudget-android/src/lib.rs), [native services](../../android/app/src/main/java/app/urbudget/nativeapp/NativeServices.kt), [activity](../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt), [worker](../../android/app/src/main/java/app/urbudget/nativeapp/SyncWorker.kt) | Keep ownership process-wide while visible, bridge into a lifecycle-aware Kotlin flow, reuse exact reports and [refresh gates](../../android/app/src/main/java/app/urbudget/nativeapp/BudgetViewModel.kt). Preserve unique WorkManager jobs and generation checks. Test rotation, multi-window, background worker overlap, widgets, Doze, process death, sign-out and disabled automatic sync. |
| **Website and API** | Ship the Worker and compatibility tests. No browser editor is required today. A future browser editor needs its own short-lived authorized upgrade flow, origin policy and tab coordination. |

**Background promise** — foreground updates should feel immediate. Suspended devices catch up when allowed, and always on return. [Apple documents throttling and best-effort background notifications](https://developer.apple.com/documentation/usernotifications/pushing-background-updates-to-your-app). [Android periodic work has a 15-minute minimum interval](https://developer.android.com/develop/background-work/background-tasks/persistent/getting-started/define-work). If measured background delay matters, evaluate opt-in APNs and FCM wake hints separately, with per-installation token rotation and deletion, no budget metadata, collapse and rate limits. They feed the same reconciliation path. Keep foreground operation independent of push registration or Google services.

### Step 4 · Improve latency without increasing failure rates

1. **Turn on remote wakes first.** Keep today's 2 s sender delay and roughly 30 s repair checks with bounded jitter. Compare time from commit to visible update. Schedule repair from a completed authoritative check, never from a heartbeat or a hint. A busy timer records work for the next pass.
2. **Reduce delay for ordinary saves.** Trial 400–500 ms after a durable save on a healthy connection. Use a bounded trailing batch for sustained edits, for example an initial 4 s ceiling subject to backpressure. Separate single edits from a bulk import. The UI write remains immediate. Do not replace an already prepared immutable payload. A newer revision gets a new operation after the receipt is known.
3. **Apply backpressure.** Reserve capacity for other installations and budgets, pace continuous writes by recent prepares, bytes and upload time, and increase batching under load. Expose an accurate retry time on [rate-limit responses](../../web/src/util.ts#L87), persist it for that account and operation class, add jitter and keep permitted reads running. When no time is supplied, use bounded exponential backoff. Measure 429s with two and three active writers before changing the server limit.
4. **Profile the full pass.** Time [local invalidation capture](../../crates/urbudget-services/src/cloud/notifications.rs), bootstrap, account-wide scans, serialization, compression, upload, decrypt, apply, recalculation and rendering. Prioritize the visible eligible budget after required receipt and lifecycle work. Preserve fairness for other budgets. First optimize repeated no-op status writes and unnecessary host refreshes. Do not bypass pending delivery, jobs, missing-head checks, expired cursors, unresolved scopes or deferred downloads because a sequence matches.
5. **Revisit cost only with data.** Keep the 30 s repair interval until recovery tests and production measurements justify changing the 35 s fallback target. If snapshots dominate at scale, prototype a separately versioned encrypted delta with a verified base, bounded replay and a full snapshot fallback. Require real CPU, bandwidth and crash-recovery gains before adoption. Keep that experiment out of the initial rollout.

### Step 5 · Prepare now for independent people sharing one budget

**Seams to introduce now** — define typed recipient, installation, catalog position and scoped budget identity. Keep the recipient feed separate from the identifier used to fetch a budget. Existing v2 maps an owned budget to `(accountId, keyGeneration, catalogEpoch, budgetId, incarnation)` with a separate remote version. Retain this mapping for personal budgets. Do not put owner assumptions, role checks or content keys in the listener. Keep notification routing behind a function accepting authorized recipients.

**Work that must precede sharing**

1. **Model ownership independently.** Introduce a stable resource ID, owner, membership records with explicit owner/editor/viewer roles, membership version and status, per-budget content-key generation, incarnation and head version. Keep a person's login, their installations, their personal feed epoch and the shared resource's lifetime independent. [Today's server tables](../../web/migrations/0012_sync_v2.sql) and [local account/remote mapping](../../crates/urbudget-core/src/budgets.rs#L1783) assume account ownership. Migrate via an explicit versioned binding and retain a one-to-one mapping for old personal budgets.
2. **Enforce access on the server.** Use expiring, single-use invitations, explicit acceptance and withdrawal. Validate membership on list, status, history, content, prepare, blob access, commit, restore, trash and key access. Recheck current role and membership version in the authoritative commit transaction. A prepared upload after revocation must fail. Define who pays, can permanently delete, invite, transfer ownership or restore. A member leaving removes access to their copy on the service. It must not delete the owner's budget.
3. **Protect independent keys.** Give each shared budget a distinct content key with reviewed per-member key distribution and a versioned authenticated context. Never share an account passphrase, recovery secret or account-wide master key. Separate bank credentials, personal import state, private attachments and device-only settings from shareable content. Define recovery, adding a new device, owner key reset and loss of the last owner before launch. Require a dedicated security review of this feature.
4. **Deliver a durable feed per recipient.** For a small bounded household, prefer writing each authorized recipient's feed entry in the same database transaction as the head update. If this cannot be atomic at the chosen scale, persist a durable fan-out job in that transaction, process it idempotently and repair omissions. Only notify after that recipient can fetch the change. Each recipient has an independent cursor. Recheck access when serving older pages and snapshots. Never send the owner's whole catalog or sequence to a member. Preserve a removal event that can be read after membership ends.
5. **Revoke safely.** Fence new reads and writes at revocation, invalidate leases, remove future access, rotate the content key for future versions and distribute it only to remaining members. On next contact clear unauthorized cached access under the agreed local retention policy, quarantine unsent edits and prevent automatic republishing. Explain that copies already downloaded or exported cannot be remotely recalled. A member's account reset must not reset the household.
6. **Retain intent and attribution.** Distinguish an operation ID, acting principal and installation. Preserve a minimal authorized audit history and explain whose edit a question concerns. Test simultaneous approvals, two imports, automated schedules and reconciliation against the same statement. Do not grant authority based on a self-reported device name. If a future business rule requires a strict global limit, design explicit online coordination for that action and explain its offline behavior.
7. **Fence old clients.** Negotiate sharing capability before exposing a shared binding. Exclude shared resources from legacy v2 listings. When converting a personal budget, explicitly stop legacy writes to the old identity, preserve recoverable local work and test downgrade, unshare and restore. Avoid two independently writable versions of the same budget.

**Sharing gate** — two accounts each have a private budget and share exactly one. Add a viewer, then remove an editor mid-upload, offline and during pagination. Verify isolation in notifications, journals, snapshots, content, key envelopes, errors and recovery. Test duplicate invitations, owner deletion, subscription expiry, key rotation, reset, revoked offline edits, rejoin and old-client replay. No invitations until these tests pass.

## Verification and rollout

Extend [the existing protocol workflow](../../.github/workflows/sync-v2.yml) to include native scheduler and bridge paths. Keep fast deterministic tests on each change. Add nightly real workerd and native host tests, then physical-device staging before broad enablement. Use isolated synthetic accounts, never personal budgets.

| Test layer | Cases | Required result |
| --- | --- | --- |
| Rust state machine | Randomized signal order, duplicate and old epoch, events during every await, lost response, process death, continuous save and 429 | No busy loop or skipped obligation. At most one active reconciliation per installation. Exact immutable replay. |
| Worker and protocol | Publish sites, failed batch, dropped hint, hibernation, sign-out, slow client, account switch, upgrade disabled, reset and compaction during paging | No cross-account frames or premature publish. Repeat bootstrap or full recovery after scope or history changes, including later-page expiry. |
| Three-process automatic delivery | A saves while B edits and C is offline. Drop, reorder and duplicate hints. Terminate at each delivery boundary. Include old and new clients. | Convergence, protected drafts and actionable conflict state without manual helper calls. Compare revision, balances, transaction identities and pending queues after restart. |
| Native UI | Windows, macOS, Linux, iPhone, iPad and Android as both sender and receiver. Include phone-to-phone and desktop-to-desktop. | Newly rendered values, no focus jump, no overwritten draft, correct active budget after switching, no stale notification after logout. |
| Network and load | Background to foreground, Wi-Fi to cellular, captive portal, refused upgrades, dropped heartbeats, reconnect storm, large and mixed budgets, rapid imports | Fallback within gate, no reconnect storm, no starvation or excess prepare attempts. Record p50, p95, p99, data, CPU, peak memory and battery against control. |
| Operations | Disable live service during upload and after commit. Roll back each client independently. Simulate outage and recovery. | Existing HTTP behavior resumes safely with no data migration, forced reset or lost pending work. |

1. Ship metrics, scheduler fixes and financial regressions first. Keep independent controls for backend live capability, client listener, faster sender timing and repair interval. Verify older clients can ignore capability fields.
2. In staging, receive hints without using them to schedule work. Compare would-be wakes to committed journal entries and ordinary catch-up. Exercise hibernation, deployment and session expiry. Then enable active wakes at the current send cadence for internal devices on every OS.
3. Ramp by recipient account so all of one person's eligible devices participate. Suggested cohorts are 1%, 5%, 25% and full rollout. Review at least one daily cycle and sufficient samples per OS before advancing. Enable the shorter sender delay as a separate experiment. Compare against a control for request volume, D1 reads and writes, R2 bytes, object activity, connection churn, retries, latency, pending age, battery, crashes and conflict rates.
4. Stop immediately for any access leak, duplicate accepted edit, unexplained balance change, silent overwrite or unrecoverable pending state. Hold expansion for missed latency or fallback gates, sustained increases in 429s or regressions outside agreed resource budgets. Review cost and power thresholds against the step 0 baseline before external rollout.
5. **Rollback** — revert the sender cadence first for upload pressure. For channel failures disable new upgrades and publishing, close or expire active leases and restore the existing polling policy. Force a normal HTTP catch-up when eligible. Keep the v2 journal, bindings, receipts and deployment registration intact. Leave clients able to retry persisted operations.

## Decisions to record before release

| Decision | Proposed default | When it matters |
| --- | --- | --- |
| Overlapping “up to available” approvals | Keep confirmed work with a persistent actionable shortfall. Require review if the feature promises a hard cap. | Before step 1A closes |
| Foreground speed and resource budgets | Adopt the small-budget and recovery gates above, measure large budgets and decide tolerable cost and power changes against control. | Before step 4 rollout |
| Background push | Defer until measured user impact justifies separate push infrastructure. Always reconcile on return. | After foreground rollout |
| Shared ownership, billing and recovery | One owner, explicit editors and viewers, independent identity and per-budget keys. Require separate approval of the recovery and retention rules. | Before step 5 ships |

**First deliverable** — a reproducible automatic-delivery test showing how long an open peer stays stale today, a regression test for an edit arriving during a running pass, and a test for an editor released after the catalog cursor advances. These tests establish whether the next change actually improves the user's experience.
