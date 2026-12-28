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

The frozen server has percentage controls for live updates, save pacing and sponsoring owners. **Private conversion has no equivalent percentage control. Sharing lacks the second device check.** Both need the [server changes](operations.md#required-server-work). A percentage never overrides compatibility, permissions or consent. Keep background conversion separate and closed.

## Order of work

1. Reproduce the two gaps. Implement the eligibility rules, exposure counters and rollback controls in a separately identified Worker revision. Retain the frozen client tag.
2. Rehearse with disposable data and continuous writes through migration 0038. Verify migration interruption, lost receipts, an offline PC, denied changes, restoration and rollback. Rehearse again if the authorized live inventory reveals a different starting point.
3. After approval, inspect the service, protect encrypted files and deploy the compatible server with new enrollments closed. Observe a full usage and cleanup cycle. Keep normal sync running.
4. Qualify the signed packages. Give reviewers isolated pairs. Hold store publication manually until all supported channels can update. Record submission, approval and actual availability separately. Verify the Microsoft Store offers the package before advertising it.
5. Review adoption and stability. Run each feature's pilot and percentage steps independently. Leave a feature open to existing users when safely possible even if new enrollment closes. Finish only after a final observation window and a recorded decision for every feature.

## Measurement and decision rules

**Adoption.** The candidate's [Admin → Usage → Sync compatibility](../../../web/public/admin/admin.js#L1617) shows three signals. Check the deployed revision before assuming the panel exists. Suggested planning checkpoints from [Releasing](../../../RELEASING.md) are 95% capable sync devices in 30 days, 90% of recent multi-device accounts with all recent devices capable, 95% of voluntary Windows Store reports at 1.1.1 or later in the last complete Monday–Sunday UTC week, and 14 stable days without unresolved loss before broad conversion. Windows reports the first version opened each week and can lag. No population percentage authorizes any one account.

**Coverage.** Use the [snapshot tool](snapshot.mjs) with Node 24. The synthetic example needs only this checkout. For an authorized, protected, consistent SQLite copy through schema 0038, pass its actual capture time. The time anchors the windows. It cannot reconstruct a past state. Keep the database and raw output outside Git. No remote access is built in.

```sh
node --test docs/plans/1.2.0-rollout/snapshot.test.mjs
node docs/plans/1.2.0-rollout/snapshot.mjs --demo
node docs/plans/1.2.0-rollout/snapshot.mjs --snapshot /path/to/offline-copy.sqlite 2026-12-28T12:00:00.000Z
```

Compare recent and all-registration counts. In the demo, 4/4 recent devices are capable but only 1/2 multi-device accounts is fully capable. The other has an offline PC. Unknown versions, stale timestamps and zero active registrations cannot prove sharing readiness. Count protocol 1 separately. A missing database reference warrants investigation. The database alone cannot verify the encrypted objects.

**Exposure and outcomes.** The current Admin panel and snapshot cannot tell us which accounts were offered a feature or whether a peer received an edit. Before a public pilot, add the following aggregate counts per feature, policy revision and UTC window. Keep account-level deduplication inside the protected service. Do not export IDs, customer details or budget contents. Separate synthetic traffic and user reports.

| Record in the [decision log](STATUS.md#decision-record) | Source and denominator |
|---|---|
| Considered, eligible, held by reason | Distinct accounts evaluated by the server in the window. Count each once at its last evaluation. Record unknown and dormant blockers. |
| Selected and offered | Selected out of eligible at the same evaluation. Also count distinct accounts actually offered the feature at least once. Selection can change as devices update. |
| Used and completed | Distinct first attempts and successful outcomes for those accounts. Track accepted checkpoints, first member key delivery and actual live connections separately. Do not infer daily conversions from a difference between two inventory counts. |
| Health | Failed sync requests / attempts, unexpected upgrade refusals, unresolved receipts, expired uploads, oldest pending age, storage errors and support reports of stuck edits. Compare with a matching baseline and eligible accounts still outside the group. |
| Delivery | Timed synthetic round trips per platform and version pair. Record successes / attempts, duplicates, balances and p95 time to display. A server receipt or shadow notification alone cannot confirm delivery. |

**Proposed operating cadence.** Record the before state, immediately verify the change, check at 15 minutes, one hour and after at least 24 hours including a cleanup cycle. Repeat daily while held. Include the observation window and sample sizes. Run the feature's success and denial cases, plus ordinary mixed-version sync and recovery. Allow longer for an offline return. Before 100%, keep a baseline from the last smaller group.

- **Advance** only after successful real use in the new group, all required synthetic checks passing, no safety incidents, no unexplained regression and explicit authorization for that step.
- **Hold** for missing measurements, zero use, an unrepresentative sample, increasing backlog, or worse failure rates or latency against baseline. Record what evidence is missing and when to reassess. A small pilot may need a longer window.
- **Stop expansion immediately** for lost, duplicated or unauthorized edits, a missing recoverable file, unexpected conversion, blocked ordinary purchase or failed restore. Use the [incident procedure](operations.md#incident-response), then verify recovery and record a new decision before resuming.
