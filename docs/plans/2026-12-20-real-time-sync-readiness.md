# Real-time sync production review

20 December 2026 · [Original findings](2026-12-20-sync-review.md) · [Release targets](2026-12-20-real-time-sync.md) · [Implementation record](2026-12-20-real-time-sync-results.md)

**Hold production rollout.** Keep both [production flags](../../web/wrangler.jsonc#L55) off. The new clients also need fixes before release. The flags control socket delivery and fast saves. They do not disable financial merge decisions, conflict resolution, or urgent requests generated when an editor closes.

I reviewed the working tree based on `fd2641fd`, including uncommitted work, on macOS. Other development continued in the checkout. I used isolated local accounts and stores. No production data, service configuration or application code was changed by this review. This is a review of the implementation before activation. No production latency or incident rate can be inferred from these tests.

## Follow-up

The findings below describe the pre-fix build. The [updated implementation record](2026-12-20-real-time-sync-results.md#what-changed) documents the automatic policy chosen after this review, including retention of confirmed postings and the removal of manual sync decisions. Production activation remains separate.

## Blockers

### 1. A real purchase and a stale reconciliation adjustment can still both count silently

**Confirmed in both publishing orders through the native service.** Start with 1,000. One device reconciles to 900 using a generated −100 adjustment, then enters a cleared +20 refund dated before the statement cutoff. The other records the missing cleared −100 purchase, also before the cutoff. Their separate balances are 920 and 900. All three devices converged to **820 with zero questions or notes**. Without the refund, the same purchase and adjustment produced the expected question and choosing to remove the adjustment preserved the purchase.

[Adjustment review](../../crates/urbudget-core/src/sync_merge/financial_review.rs#L93) skips a changed combined balance when the originating device's *current* total has already moved away from the recorded balance. A later backdated entry invalidates that equality without resolving the original intent. Matching the purchase to the adjustment is ambiguous. Automatically deleting either would also be unsafe.

**Fix and gate.** Compare the statement evidence to the contributing changes since that confirmation. If an intact generated adjustment and a newly combined posting can affect the same statement, require an explicit decision even when the originating device also changed. Display the two possible totals. Exercise both orders, later statements, a cutoff-boundary transfer and an identical genuine purchase. Verify the saved and reopened result with a third client. The `late` and `lateReverse` probes cover the case above.

### 2. A second conflict can be impossible to reach

**Confirmed through `sync_resolve`.** Add a concurrent October allocation change to the purchase and adjustment case. The first question asks which allocation to keep. Submitting the displayed answer three times returned only `assignments/2026-10` every time. The adjustment question never reached the app. The standalone adjustment control completed successfully.

The [core merge](../../crates/urbudget-core/src/sync_merge.rs#L1907) runs financial review after simpler conflicts clear and [includes earlier questions](../../crates/urbudget-core/src/sync_merge.rs#L1943) for replay. [The service stores those questions](../../crates/urbudget-services/src/cloud/v2.rs#L2589), then [immediately runs another pass without the answers](../../crates/urbudget-services/src/cloud/v2.rs#L3438). That pass replaces the expanded review and only restores a previous outcome if the new entry is synced. A periodic pass can cause the same reset. This affects all three native hosts.

**Fix and gate.** Retain the expanded question set and validated answers for the exact local token, remote version and identity. Return the unresolved review directly and protect it from ordinary refresh until inputs change. Retain the stale-answer checks. Test two-step resolution, a repair check and restart between steps, and a genuine remote change that must invalidate the answer. See `cascade` and `balance`.

### 3. Transfer choices can be indistinguishable

**Confirmed with the statement importer.** Import two debits with different memos on the same date and for the same amount, plus one matching credit on the other device. The merger returned two different fingerprints but identical labels and identical displayed values on both sides. The earlier test uses different dates, which makes its two choices distinguishable.

[The candidate builder](../../crates/urbudget-core/src/sync_merge/financial_review.rs#L206) supplies account, date, amount and status. The [desktop](../../desktop/src/SyncConflicts.tsx#L321), [iOS](../../ios/UrBudget/Screens/Sync/AccountSyncView.swift#L879) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/CloudScreen.kt#L570) screens cannot recover the missing distinction from this data. An answer can attach the bank reference to the wrong payment. Separately, 33 debits and 32 credits of the same amount and date exceeded [the 1,024-pair limit](../../crates/urbudget-core/src/sync_merge/financial_review.rs#L183), which produced a [whole-budget choice](../../crates/urbudget-core/src/sync_merge.rs#L1910). This fallback requires a decision and keeps a backup. Its scope is excessive for a transfer ambiguity.

**Fix and gate.** Present mutually exclusive matches per entry. Include a useful payee, memo or masked bank reference and an explicit leave-separate option. Preserve amount privacy. Handle large groups through bounded review without making the user choose an entire budget. Test same-day candidates in both orders, verify which bank row was linked, and reopen the saved result. See `corelog`.

## Additional rollout risks

### 4. A third device can miss the shortfall warning

**Confirmed with three independent service processes.** With 1,000 available, approve 700 for January on one device and 700 for February on another. The merging device and first writer both got a persistent warning. A third linked device that skipped the intermediate revisions downloaded 1,400 assigned and reported synced twice with no warning token. The underlying shortage remains in the budget. The missing piece is the sync warning.

[The receiving check](../../crates/urbudget-core/src/financial.rs#L139) requires a limited approval already in the prior plan. [Notices are local](../../crates/urbudget-core/src/sync_storage.rs#L803). A clean client with neither earlier approval cannot inherit the merger's notice. Reconstruct the issue from the combination of confirmed operations and resulting cash position, or carry the review fact in versioned encrypted content. Keep acknowledgements scoped and suppress repeat alerts for unchanged facts. Test a fresh download, skipped intermediate versions, restart, correction, and stale dismissal. See `cash`.

### 5. Closing forms bypasses the sender timing controls

**Confirmed with both flags off.** One ordinary save took 2,046 ms from local return to the proxy seeing the commit response. The equivalent save followed by clearing its editor checkpoint took **37 ms**. With live mode on, 12 saves followed by editor release at 260 ms spacing produced 12 preparations and 140 HTTP requests across the devices. Closing three additional checkpoints without saving produced six more sender requests.

[Every successful checkpoint removal](../../crates/urbudget-core/src/sync_storage.rs#L1122) requests immediate work. [The scheduler](../../crates/urbudget-services/src/cloud/live.rs#L38) then runs the full pass ahead of any save deadline, even when no download was deferred. This path is used by [desktop](../../desktop/src/editorCheckpoint.ts#L48), [iOS](../../ios/UrBudget/Screens/Budget/BudgetForms.swift#L313) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/EditorCheckpoint.kt#L44).

An isolated live save also produced an extra sender bootstrap and changes read after commit. The [broadcast](../../web/src/sync-v2/live.ts#L120) includes the sender and a hint can arrive before the [observed cursor](../../crates/urbudget-services/src/cloud/v2.rs#L1583) covers it. A separate 25-save burst produced 13 preparations and 26 sender bootstraps. Three simultaneous writers committing 42 independent purchases produced 298 requests, including 42 prepare attempts. All purchases converged. These are measured costs on synthetic workloads. They did not exhaust the [1,200 preparations per account per hour](../../web/src/sync-v2/index.ts#L288).

**Fix and gate.** Track which budget actually deferred incoming work. Urgently retry that work when its final blocker clears. Leave unrelated publication deadlines intact. Coalesce redundant self-notifications only when the accepted receipt and journal position prove nothing else is missing. Require zero checks for unchanged form closure, bounded publication under sustained saves, continued unrelated reads under a 429 and exactly-once receipt recovery. See `normalTiming`, `churn`, `switch`, `limits` and `concurrent`.

### 6. A slow pass can keep forcing fresh connections

**Confirmed on loopback with deliberate delay.** Start three listeners, deliberately reconnect one, then delay its next two bootstrap replies by 26 seconds each. With no edits it opened four sockets in total and ran four passes. Two connections were expected, the original and the requested reconnect. A healthy peer remained on one. The extra cycle ended when response times recovered.

[The listener lease lasts 25 seconds](../../crates/urbudget-services/src/cloud/live.rs#L17). It is [renewed when entering the wait](../../crates/urbudget-services/src/cloud/live.rs#L251), while each host awaits reconciliation before entering the next wait. A slow pass outlives its lease. The next wait replaces the socket and [ready immediately requests another pass](../../crates/urbudget-services/src/cloud/live.rs#L115). The [HTTP timeout is 120 seconds](../../crates/urbudget-services/src/cloud/mod.rs#L155).

**Fix and gate.** Keep the foreground subscription alive independently of HTTP progress. Explicit background, lock and account changes must still cancel it. Test long requests, a real disconnect during an upload, network timeouts and silence after recovery. See `limits`.

### 7. A mobile session can retain the five-minute repair delay

**Code finding. No physical-device reproduction.** [iOS and iPadOS](../../ios/UrBudget/Core/SyncCoordinator.swift#L160) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt#L126) select the delay once after an attempt. Starting signed out or on v1 can begin a 300-second sleep. Becoming eligible for v2 in the same foreground session does not reschedule that timer. If the socket is unavailable or silent, a subsequent remote edit can miss the 35-second recovery target. A separate foreground, network, background or user wake can mask this. [Desktop](../../desktop/src/cloud.ts#L233) rebinds the interval when cadence changes.

**Fix and gate.** Derive the repair deadline from current protocol, eligibility and the last completed authoritative check. Use a controllable host clock. Switch to v2 during the long delay without leaving the app, refuse the upgrade, edit on a peer, and require the next HTTP check to start within 35 seconds. Repeat after toggling automatic sync, reconnecting, and unlocking. The local fallback harness issues the 30-second repair itself. Passing that test cannot establish the mobile timer behavior.

## What held up

- The existing live suite passed all eight scenarios. It covered ready catch-up, edits during upload, release at the same cursor, reconnect, lost responses and settling after receipt.
- The additional `switch` probe paused a download while another update committed. The obsolete fetch returned 409, the retry returned 200 and the later edit reached the peer. In `lock` the device stayed locked and disconnected after an in-flight upload and did not apply a subsequent purchase.
- All three concurrent writers reached 42 distinct purchases each, no duplicates, identical budgets and no pending upload. The financial control with one purchase and one adjustment preserved the purchase. Independent equal purchases, the post-cutoff control, both original transfer options and the two original approval participants passed their regression tests.
- The Worker tests passed, including authenticated subscription, isolation, expiry and failed delivery. The normal HTTP journal and receipt path continued to work with active hints, shadow hints and live delivery disabled. No account sharing or production service was exercised.

## Verification scope

| Executed during this review | Result |
| --- | --- |
| Rust native QA build, locked and offline | Passed |
| Rust financial regression suite, cloud unit tests, core sync tests | 6, 79 and 82 passed |
| Worker TypeScript and tests | 466 passed |
| Selected desktop renderer tests on macOS | 96 passed in five files |
| iPhone simulator sync suites | 22 passed |
| Android debug ARM64 and x86-64 native builds and sync unit tests | Builds succeeded and 30 tests passed |
| Local workerd protocol, approval, active, shadow and disabled suites | Protocol passed, 10 approval, 8 active, 2 shadow and 2 disabled cases passed |

The app-named devices in the additional integration probes are three Rust service processes with separate vaults and SQLite stores. They use the shared service contract. They do not render the actual native UIs. The additional probes record outcomes, including the failures above, separately from the existing passing tests. Counts exclude previous review runs.

## Release decision

1. Fix and retest the accounting, review, notice and scheduling paths before shipping the changed clients. Run the new probes against the same code revision as the release candidate. Promote the failure cases to assertions in CI.
2. Exercise actual send and receive paths on Windows, macOS, Linux, iPhone, iPad and Android. Cover screen changes, app suspension, lock, active forms and editor adoption, sign-in and the mobile fallback transition. Only the local macOS host, simulator and Android unit and build paths were available here.
3. Stage the Worker migration with both switches off. Test real WSS, hibernation, credential expiry, refused upgrades, slow networks, rollback and sustained mixed writers. Measure visible-update latency, bandwidth, throttling, memory and battery against control. The earlier local p95 measured peer stores. A rendered-device p95 is still outstanding.
4. Start with observation mode, then a small live cohort using normal sender timing. Verify the [rollout and rollback controls](../../web/SYNC_V2.md#enablement-and-rollback) before testing faster saves independently. Keep multi-user access separate until there is an authorized per-recipient feed, per-budget key handling and revocation tests.
