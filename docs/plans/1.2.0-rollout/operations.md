# Server controls, staging and recovery

[Current authority and checkpoint](STATUS.md) · [Progression and measurement](README.md)

This runbook describes the 1.2.0 candidate. Execute only the approved step in the approved environment. Record any difference from expected behavior in the handoff. The deployment boundary is **0038**, even where earlier notes mention 0036. Both app modes now start ordinary budgets at schema 2.

## What users should experience

| Devices using the same account | Intended behavior for a private budget | Sharing |
|---|---|---|
| 1.2.0 plus a snapshot-only v2 app, including a PC waiting for the Store | Both keep normal sync. A first goal, CD or other unsupported change waits before it alters the budget. The next purchase syncs. | Wait for the participating devices to update. |
| 1.2.0 plus 1.1.1 or 1.1.2 that has reported reader support | Once admitted, 1.2.0 can add goals and on/off-budget CDs. The compatibility app can read the newer private data and sync ordinary edits. It has fewer editing controls. | Wait. Compatibility builds lack the complete sharing flow. |
| All registered installations confirmed on a qualified sharing build | Private upgrades may start within the approved group. Compatible budgets can stay in their original format. | Owner may share a converted budget. Require eligible participants, owner consent and existing plan and key checks. |
| A previously unknown old installation returns after a conversion | It needs an in-place update for that budget. Preserve its journal and local copy. Other compatible budgets keep syncing. | Check the particular account and role before granting access. |
| A protocol 1-only installation | Separate account migration decision. Moving the account to protocol 2 makes protocol 1 requests return HTTP 426. | Hold until migration and device update are resolved. |

**Limit of the promise.** No server switch can make an old executable understand a format it never implemented. An unregistered, restored or downgraded device could appear after approval. For a strict guarantee covering even these devices, keep the original budget unconverted. Never maintain two writable copies of the same ledger. Never auto-retire an offline device, force everyone to sign in again, reset keys or clear pending changes to improve adoption statistics.

The desktop redesign, navigation and compatible edits can ship independently of the server's format rollout. New private budgets start at schema 2. Content may raise the schema up to 5. The encrypted sync stream uses format 10 after conversion. Local storage has its own journal requirements. Treat import, copy, backup restore and connecting a device-only budget with newer content as first-class test cases. Do not strip content to get a file onto the server.

## Why the existing switches need a guard

| Current policy | Observed or implemented behavior | Decision |
|---|---|---|
| `SYNC_EFFECTS_ENABLED=0` | Ordinary snapshot sync continues. Existing streams and scoped approvals can finish. | Baseline for new enrollment. |
| `updated` | Every active registration still allowed access must report `X-Sync-Resources: 1`. A capable feature writer can then convert on an ordinary save. Automatic legacy conversion is also advertised. | Safest existing device check. Too broad by itself for a limited pilot. |
| `budget` | Only a save needing the newer format starts a stream. Even with an old PC, the user can approve the change. Compatible saves stay in the old format. | Use the on-demand behavior only behind the proposed stricter eligibility check. |
| `1` | Ignores older installations for eligibility. | Synthetic tests only. |
| `SYNC_SHARING_PERCENT` | Selects sponsoring owners. It does not limit private conversion, guarantee sharing-capable peers or close pending invitations. | Separate from format eligibility and admissions. |

Five local probes against the frozen Worker establish the boundaries. An old PC blocked a reservation under `updated` and the same request succeeded under `budget`. The grant survived withdrawal. Zero sponsorship still allowed private and legacy conversion. A budget already in the new format could complete its first switch to shared with another registration either unconfirmed or reporting 1.1.2. A plain snapshot could not start sharing even with full sponsorship. These are observations of current behavior. Convert these into regression tests for both blocked and allowed households.

## Required server work

These changes are planned. The frozen Worker has no public cohort control for private conversion. Only the special paired reviewer path currently scopes both switches together.

1. **One decision per authenticated account, with separate answers for private conversion and sharing.** Default to closed for new enrollments. Select a stable allowlist or deterministic percentage by account. Enforce the same decision across requests, instances and retries. Use every active, non-cut-off installation, even one absent for years. Missing private capability blocks conversion. Empty registration sets must never count as verified. Include the current writer. Keep entitlement, receipts, permission and key checks independent.
2. **Private first use.** For selected, fully compatible accounts, advertise the existing on-demand `budgetUpgrades` behavior while leaving ordinary writes and background legacy conversion alone. This requires adding the all-installation check to today's `budget` paths. Recheck at bootstrap, reservation, create, upload preparation and commit, including background conversion. Reject an unsupported first change before local mutation. Re-check new registration, offline return, stale policy and concurrent grant withdrawal. Preserve any existing durable grant for the exact owner, budget, generation, catalog epoch and incarnation, even across a lost reply. Trash, restore and reset invalidate its scope. Preserve existing stream traffic outside the cohort.
3. **Sharing readiness.** Require positive evidence on every relevant installation of the owner and joining account, including for a budget already converted privately. The private reader bit is insufficient. Start with explicitly verified pilot accounts. For expansion, use the tested feature-build list and a fresh successful registration/sync bound to that build, installation and generation. Missing reports hold enrollment. A stored version and an old sync timestamp can be unrelated. Treat these signals only as compatibility information. If the frozen clients cannot provide reliable evidence, keep broad sharing closed and qualify a dedicated client capability in a new candidate. Recheck at promotion and its commit, invitation, acceptance and first key delivery. Preserve existing access, revocation, recovery and key maintenance. Avoid disclosing invitees' device details to owners.
4. **First share of an ordinary budget.** The frozen app asks the owner to update, save a change and sync before sharing. One option for a small, fully verified pilot is to scope `updated` to a consenting household so its next save can produce the required private checkpoint. This requires a separate decision about automatic conversion. Explain that other saved budgets and eligible legacy files in that account may also convert. Confirm the checkpoint before offering Share. Keep this path separate from general private enrollment. If the requirement is conversion of only the chosen budget directly from Share, the frozen app needs a new explicit action. Keep that case closed until qualified. Never ask users to create a dummy deposit.
5. **Protocol 1 exception.** Count remaining legacy keys as well as snapshots. Preserve the current activation policy until its consequences are known. If legacy users remain, separately gate import of those accounts and test the old and new clients before distribution. The current app can migrate during sync. The unmodified global `SYNC_V2_ENABLED=0` also stops new account setup. A per-budget check cannot protect a protocol 1-only installation after account migration.
6. **Measurement.** Count actual decisions and outcomes as specified in the [measurement plan](README.md#measurement-and-decision-rules). Verify stable inclusion on repeated calls, across devices and Workers, deterministic growth at each step, no admission on missing or invalid settings, and harmless withdrawal. Test a new blocker appearing between preparation and commit. Count existing users separately from first admissions.

## Rehearsal and authorized execution

### 1. Rehearse in isolation

Use disposable D1 and R2 resources and synthetic identities, no production routes, billing, banking, push or email. Start from the exact deployed revision and schema once those are known. The previous continuous-write rehearsal ends at 0036. Repeat through **0038** with the proposed Worker, the pinned rollback Worker and the actual release packages. Drive continuous edits from both generations before, during and after each transition. Compare committed edit IDs and normalized balances from independent clients. Inject a crash before commit, immediately after commit and before receipt acknowledgement. Interrupt migration between files and resume using the migration ledger. Test a protected restore in a separate namespace including encrypted objects.

| Drill | Required evidence |
|---|---|
| Current service, compatibility Worker with enrollment closed and proposed pilot | Old to new and new to old, first setup and second budget, save and restore, import, reconciliation, bank matching, ordinary transaction after refused goal or CD. No silent queue. |
| Missed Windows Store update | An ancient registered PC blocks first conversion. Confirm in-place Store update keeps the same registration and pending purchase, syncs once and then becomes eligible. Repeat with absent version, retirement and a genuinely new installation. |
| Format upgrade and withdrawal | Cancel and retry first goal and both types of CD. Kill after backup, grant, local save, upload and server commit. Race a second writer, withdrawal and a returning older registration. Verify durable approval scope, no double posting and unaffected sibling budgets. |
| Sharing | Owner, editor and viewer on separate accounts. Test ineligible secondary devices on both sides. Wrong recipient, decline, expiry, pause, acceptance, role change mid-edit, revocation while locked, personal library and recovery copy. Closed admissions must stop new grants. |
| Recovery and transport | Verify object hashes across replacement, garbage collection, trash, key reset, required erasure, restore and restart. Interrupt live hints and rely on HTTP. Check both fast and ordinary pacing. |
| Platforms | Use packaged macOS, Windows Store, Windows direct, Linux, Android and iOS where supported. Include offline launch and return, crash recovery and in-place upgrade from 1.1.2. Keep simulator results separate from physical and Store testing. |

Pass only with every acknowledged edit present exactly once, every unsent edit safely retained or recovered, no unauthorized access, correct balances and no disruption of compatible sibling budgets. Turn the five cases above into positive and negative assertions against the proposed guard. In particular, the same secondary-device cases that currently allow first sharing must be refused.

### 2. Inspect and protect the live service, once approved

1. Read the deployed Worker and maintenance revisions, actual settings and bindings, D1 migration ledger and schema, R2 rules and deletion jobs. Confirm available D1 capacity, recovery window and estimated R2 headroom from 31 days of replacement bytes. Inventory existing v1 users, adopted formats, pending uploads, shared writers, grants, failures and latency. Use schema-appropriate queries. The [aggregate query](readiness.sql) requires the snapshot UTC time and 0038 and can scan whole tables. Test its cost on a protected copy first. No production values are inferred here.
2. Compare migration hashes against the frozen Git tree and the approved Worker revision. Stop for missing history, conflicting definitions or experimental 0027. Rehearse any difference before continuing. The combined site deployment workflow also runs migrations. Keep these operations separate so the checks between them can actually run.
3. If deletion is unprotected before 0035, first put the [retention bridge](../../../web/scripts/sync-retention-bridge.ts) on the pinned released Worker for fetch and scheduled handlers. Drain old handlers. Confirm a replaced object survives deletion attempts, the retry queue remains intact and its bytes match. Then record the first protected database bookmark. If holds are already active, verify coverage and keep the retention-aware Worker. A bookmark cannot recover an object already deleted.
4. Apply only outstanding migrations, in order, through **0038**. There are 17 only if the starting point is 0021. Check one stable identity per head including trash after 0026 and 0027 and preserve receipt positions. 0028 invalidates unaddressed preview invitations. Check active grants, cleanup and shared checkpoint references through 0034. Verify every deferred key at 0035 and the bounded snapshot read index at 0036. Confirm 0037 grants and 0038 reporting columns before switching code. Leave nullable fields unknown for older apps. Verify both old-client reads and fresh writes after each boundary.
5. Verify no missing identity, object or reference, no unexplained receipt changes, valid foreign keys, and protected replacement files under both scheduled and request cleanup. Verify R2 bytes directly using an isolated restore. SQL references alone cannot prove file availability.

### 3. Deploy compatible endpoints with new enrollment closed

Switch all request and maintenance paths to the validated Worker. Preserve working bindings, secrets and existing permissions. The following is the initial policy for a service with no existing shared writers. If live state differs, stop and reconcile it first.

| Setting | Baseline |
|---|---|
| `SYNC_V2_ENABLED` | Preserve existing activation policy, subject to the protocol 1 decision above. The checked-in value is 1. |
| `SYNC_V2_PUBLICATION_PAUSED` | Off. Keep ordinary uploads available. |
| `SYNC_EFFECTS_ENABLED` | `0` |
| `SYNC_SHARING_ENABLED`, `SYNC_SHARING_PERCENT`, `SYNC_ADMISSIONS_ENABLED`, `SYNC_REVIEW_ENABLED` | All `0` |
| `SYNC_SHARED_WRITES_PAUSED` | `1` only if there are no existing shared writers needing service. |
| `SYNC_LIVE_ENABLED`, `SYNC_FAST_SAVES` | Both `0` for a new rollout. |

Test both generations against synthetic accounts. Check a denied feature followed by an ordinary purchase on a different installation. Check backups, reads, receipts and subscription refresh. Hold this independent change for at least one complete daily usage and cleanup cycle before enabling another. This is a proposed observation period.

### 4. Review and distribute the clients

After separate approval for review access, use distinct reciprocal synthetic pairs for each store under `SYNC_REVIEW_FIXTURES` and `SYNC_REVIEW_ENABLED=1`. Verify valid entitlements, pair-only invitations, owner and guest access, and simultaneous unrelated users with public flags still closed. The reviewer override opens private conversion under `updated` and enables sharing for paired fixtures. Include the real steps and staged availability in review notes. Close the override and retire the fixture access when finished.

Hold store publication until compatible downloads are available for every supported channel. Verify the public Microsoft Store package is actually offered before advertising `MICROSOFT_STORE_VERSION`. Test Windows update, relaunch and completed sync. Offer manual Store update instructions for stuck users. Keep old installations signed in. Retire only devices the user identifies as unused after protecting offline work.

Before releasing a desktop draft, check the [download workflow](../../../.github/workflows/publish.yml) and [Microsoft Store workflow](../../../.github/workflows/store.yml). A published release can trigger both. Reconcile any manual submission first. Confirm the exact build is in review in each console. A successful upload or a version page alone proves neither submission nor publication.

### 5. Activate each feature

Follow the [group sizes, checks and stop rules](README.md) and record each observed step. These are intended settings for the qualified Worker. Confirm effective values after each change.

| Stage | Change | Before widening |
|---|---|---|
| Live hints | Independently deploy the `SYNC_LIVE` binding, `SyncLive` class and `sync-live-v1` migration if absent. Keep the binding after that deployment. Set an explicit `SYNC_LIVE_PERCENT` with `SYNC_LIVE_ENABLED=1`, `SYNC_LIVE_SHADOW=1`. Then exercise active delivery with shadow off. | Shadow send counts cannot prove delivery. Confirm edits arrive once on peers, reconnect after sleep and catch up over HTTP when hints are lost. |
| Faster saves | Set `SYNC_FAST_SAVES=1` with an explicit `SYNC_FAST_SAVES_PERCENT` inside the proven live cohort. Both live and fast percentages default to everyone when omitted. | Confirm no contention, growing queue, throttling or cost regression. Keep private format settings unchanged. |
| New private features | Use the proposed strict on-demand policy. Enroll only accounts with compatible readers. Require a current reservation and backup at first incompatible edit of an existing synced budget. | Complete a real goal, each CD type and an ordinary edit with a 1.1.2 peer. Repeat a denial on an old PC and prove the next purchase reaches it. |
| Sharing | After the extra sharing check passes, qualify the first private checkpoint. Open `SYNC_SHARED_WRITES_PAUSED=0`, `SYNC_SHARING_ENABLED=1`, an explicit `SYNC_SHARING_PERCENT` and `SYNC_ADMISSIONS_ENABLED=1` only with the pilot restrictions in force. | Verify actual member sync, roles, removals, recovery and private budget creation. Verify ineligible owners and guests stay protected, including after a device change. |
| Background conversion | Leave broad `convertLegacy` disabled unless specifically approved and rehearsed for active and trashed files. | It is unnecessary for ordinary private sync. Review its extra write volume, recovery headroom and irreversibility independently. |

## Incident response

| Incident | First response |
|---|---|
| Live or write pressure | Disable fast saves, then live delivery if needed. Preserve HTTP sync and the Durable Object registration. |
| Unexpected conversions | Close pilot access and set `SYNC_EFFECTS_ENABLED=0`. Also disable review overrides during investigation. Keep supporting prior grants and converted streams. |
| Sharing | Set admissions, sponsorship percentage and new sharing to zero. A smaller owner cohort alone leaves prior invitations usable. If needed, pause ordinary shared writes while keeping authorized reads, withdrawal, receipts and rotation available. |
| Publication integrity | Reserve `SYNC_V2_PUBLICATION_PAUSED=1` for an incident requiring broad containment. Resolve each outstanding receipt before retrying. Use a compatible corrective Worker. |
| Disaster recovery | Freeze writes and deletion, drain jobs, capture the latest bookmark and preserve R2. Restore to an isolated target first. Reconcile later commits, receipts, erasures, revocations and key state. Verify all live, trash, history and staged references and hashes. Test mixed-version reads and writes before reopening service, then resume cleanup last. |

Never drop the migrated tables during rollback. Avoid deploying any build that ignores 31-day recovery holds. Before new writes, only a proven compatible and retention-aware fallback is acceptable. After one-way writes, fix forward. The short private snapshot read window of eight versions for up to 120 seconds is separate from file recovery. Preserve local writers, keys, backups and journals. Existing preview files with incompatible changes already queued require individual recovery. A closed policy cannot remove those earlier edits.

## Implementation references

- [Deployment and mixed versions](../../../web/SYNC_V2.md#deployment-boundary), [migration workflow](../../../.github/workflows/deploy.yml) and [checked-in defaults](../../../web/wrangler.jsonc)
- [Eligibility at publication](../../../web/src/sync-v2/repository.ts), [device reporting](../../../web/src/sync-v2/index.ts), [live groups](../../../web/src/sync-v2/live.ts), [membership](../../../web/src/sync-v2/resources.ts) and [review overrides](../../../web/src/auth.ts)
- [Schema defaults](../../../crates/urbudget-core/src/format.rs), [first use](../../../crates/urbudget-core/src/budgets.rs), [upload selection](../../../crates/urbudget-services/src/cloud/v2/publish.rs) and [sharing controls](../../../crates/urbudget-services/src/cloud/v2/sharing/panel.rs)
