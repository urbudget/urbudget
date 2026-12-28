# UrBudget 1.2.0 rollout

**[Open the handoff before doing any work](STATUS.md)** · [Server changes and recovery](operations.md) · [Read-only counts](readiness.sql)

Keep ordinary sync working while users update at different times. Distribute compatible apps separately from granting permission to change a budget's format. A household with an older PC can keep entering purchases while a fully updated household starts using new features. An unknown device that returns after conversion may still need an in-place update. No flag can make it read the new format.

## What “progressive” means

Choose a stable group of accounts for **one feature at a time**. Start with synthetic accounts, then a small consenting pilot. Proposed public steps are **1% → 5% → 25% → 100% of eligible accounts**. Each step needs a decision. Time alone never advances it.

With 200 eligible owners, expect roughly 2, 10, 50 and 200 owners in total. The 5% group includes the first 1%. The server assigns a stable bucket by authenticated account, so devices and retries stay together. Bucket sizes vary. Use the measured count. With very few accounts, use a capped, named pilot in restricted configuration. If a bucket is empty, record no exposure and review the sample before continuing.

| Roll out separately, in order | Unit and prerequisite | How to tell it worked |
|---|---|---|
| Live updates | Recipient account with compatible delivery. Start in shadow mode. | Another device displays exactly one edit. Sleep, reconnect and blocked live delivery still converge over HTTP. |
| Faster saves | Recipient accounts already proven on live. | Time to the other device improves without more retries, contention or duplicate edits. |
| Private features | Account with every active, non-cut-off installation confirmed as a newer private reader, including dormant devices. | 1.2.0 adds a goal or CD. A 1.1.2 peer reads it and sends an ordinary edit back. An older PC blocks conversion while a purchase still syncs. |
| Sharing | Sponsoring owner account. Independently validate the owner and joining account's installations at each admission step. Guests can be outside the sponsor percentage. | Owner invites, editor writes, viewer cannot write, removal preserves unsent work, and each personal budget still syncs. |

The [local replacement Worker](operations.md#required-server-work) enforces distinct groups for all four features. The compatible server [retires the protocol 1 API](operations.md#retire-protocol-1-with-the-compatible-server) for everyone. The separately gated v2 recovery import stays closed. The original Worker at the client tag is unsuitable for these pilots. A percentage never overrides compatibility, permissions or consent. Keep background conversion closed.

## Order of work

1. Use the separate Worker revision recorded in the handoff. The eligibility regressions and Admin reporting checks passed locally. Retain the frozen client tag.
2. Rehearse with disposable data and continuous writes through migration 0039. Verify migration interruption, lost receipts, an offline PC, denied changes, restoration and rollback. Rehearse again if the authorized live inventory reveals a different starting point.
3. After approval, inspect the service, protect encrypted files, verify the legacy account count and deploy the compatible server with new enrollments closed. Repeat that count after previous requests drain. Observe a full usage and cleanup cycle. Keep normal sync running.
4. Qualify the signed packages. Give reviewers isolated pairs. Hold store publication manually until all supported channels can update. Record submission, approval and actual availability separately. Verify the Microsoft Store offers the package before advertising it.
5. Review adoption and stability. Run each feature's pilot and percentage steps independently. Leave a feature open to existing users when safely possible even if new enrollment closes. Finish only after a final observation window and a recorded decision for every feature.

## Measurement and decision rules

**Adoption.** The candidate's [Admin → Usage → Sync compatibility](../../../web/public/admin/admin.js) shows three signals. Check the deployed revision before assuming the panel exists. Suggested planning checkpoints from [Releasing](../../../RELEASING.md) are 95% capable sync devices in 30 days, 90% of recent multi-device accounts with all recent devices capable, 95% of voluntary Windows Store reports at 1.1.1 or later in the last complete Monday–Sunday UTC week, and 14 stable days without unresolved loss before broad conversion. Windows reports the first version opened each week and can lag. No population percentage authorizes any one account.

**Coverage.** Use the [snapshot tool](snapshot.mjs) with Node 24. The synthetic example needs only this checkout. For an authorized, protected, consistent SQLite copy at schema 0038 or 0039, pass its actual capture time. The time anchors the windows. It cannot reconstruct a past state. Keep the database and raw output outside Git. No remote access is built in.

```sh
node --test docs/plans/1.2.0-rollout/snapshot.test.mjs
node docs/plans/1.2.0-rollout/snapshot.mjs --demo
node docs/plans/1.2.0-rollout/snapshot.mjs --snapshot /path/to/offline-copy.sqlite 2026-12-28T12:00:00.000Z
```

Compare recent and all-registration counts. In the demo, 4/4 recent devices are capable but only 1/2 multi-device accounts is fully capable. The other has an offline PC. Unknown versions, stale timestamps and zero active registrations cannot prove sharing readiness. Count protocol 1 separately. A missing database reference warrants investigation. The database alone cannot verify the encrypted objects.

### Read the rollout in Admin

On the new Worker open **Admin → Usage → Sync rollout**. This is a read-only view. The [report](../../../web/src/sync-v2/dashboard.ts) requires Admin access and sends aggregate counts only. Refresh before each decision. If the report is unavailable, hold. The snapshot tool remains useful against older schemas and cannot provide the scoped confirmations or daily decisions.

1. **Check the current settings** against the planned revision and restrictions. The panel always shows the current inventory and switch settings. The selector changes only the activity table. An older policy ID identifies a distinct configuration, including pilot restrictions. Record the effective settings for each ID in the [decision log](STATUS.md#decision-record). The UI never shows account IDs or pilot contents.
2. **Read the inventory** even with monitoring off. Compare all active readers and confirmed owner builds against protocol 2 accounts before subscription checks. Check unknown versions, no active registration, dormant blockers missed by the 30-day sample, protocol 1 accounts, unconsumed approvals, shared budgets, members waiting for keys, recovery holds and staging age. A pending slot expires after one hour. Inspect expired slots and verify cleanup before expanding. Inventory includes test accounts if present.
3. **Review monitoring cost and privacy before enabling.** With `SYNC_ROLLOUT_MONITOR=1`, the service records a short-lived row per account, UTC day, policy and feature for deduplication. The protected table includes an internal user ID and activity flags. No messages, budget names, amounts or transaction contents are collected. Account deletion cascades. The scheduled job removes days older than today and the previous 13 UTC days even with monitoring disabled. Verify the job runs. Recognized review accounts are excluded from their own activity reports. Keep synthetic tests isolated.
4. **Choose a UTC day and policy.** Compare equivalent windows and record sample sizes. Use a separate revision label when changing settings. No observations, monitoring off or missing data are reasons to withhold judgment. Counters are best effort. A crash after commit can miss a sample. The server never consults telemetry to authorize writes. Watch for `sync_rollout_observation_failed` and `sync_rollout_cleanup_failed`, and compare usage and D1 load with the uninstrumented baseline.

| Signal | How to interpret it |
|---|---|
| Evaluated, eligible, selected | Distinct accounts by latest recorded bootstrap decision for each feature and policy. Holds include an older reader, missing confirmation, plan or closed policy. Selected is the eligible subset inside the group. Other gates, including the ability to show a UI, still apply. |
| Offered | Accounts offered that server capability at least once during the day. Includes earlier offers even if readiness changed. This cannot confirm that a person saw or accepted a prompt. |
| Tried, completed, refused | Distinct accounts with at least one corresponding event. A retry can succeed after a refusal. Do not add these counts together or infer a request failure rate from them. A grant made earlier may complete under a new policy on a later day. |
| First use | Private checkpoint, first shared checkpoint, protocol import or opened live connection. Guest attempts are acceptance decisions and completion means the first member key was made available. Faster saves have offer data only. Dashes mean unavailable. |
| Sync publications | Accounts with terminal server receipts. Network failures before publication, local queues and unresolved client receipts need separate checks. Expected conflicts can count as refusals. Inspect the cause before acting. |
| Independent health and delivery checks | Measure request failures and retries per attempt, unresolved receipts, storage errors and stuck-edit reports against a matching baseline. Time synthetic round trips per platform pair, verify exact edit IDs and balances and record p95 display latency. Neither server acceptance nor a shadow connection confirms delivery. |

**Proposed operating cadence.** Record the before state, immediately verify the change, check at 15 minutes, one hour and after at least 24 hours including a cleanup cycle. Repeat daily while held. Include the observation window and sample sizes. Run the feature's success and denial cases, plus ordinary mixed-version sync and recovery. Allow longer for an offline return. Before 100%, keep a baseline from the last smaller group.

- **Advance** only after successful real use in the new group, all required synthetic checks passing, no safety incidents, no unexplained regression and explicit authorization for that step.
- **Hold** for missing measurements, zero use, an unrepresentative sample, increasing backlog, or worse failure rates or latency against baseline. Record what evidence is missing and when to reassess. A small pilot may need a longer window.
- **Stop expansion immediately** for lost, duplicated or unauthorized edits, a missing recoverable file, unexpected conversion, blocked ordinary purchase or failed restore. Use the [incident procedure](operations.md#incident-response), then verify recovery and record a new decision before resuming.
