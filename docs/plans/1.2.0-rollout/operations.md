# Server controls, staging and recovery

[Current authority and checkpoint](STATUS.md) · [Progression and measurement](README.md)

This runbook describes the 1.2.0 candidate. Execute only the approved step in the approved environment. Record any difference from expected behavior in the handoff. The replacement Worker requires **0039**. The original tag ends at 0038. Both app modes now start ordinary budgets at schema 2.

## What users should experience

| Devices using the same account | Intended behavior for a private budget | Sharing |
|---|---|---|
| 1.2.0 plus a snapshot-only v2 app, including a PC waiting for the Store | Both keep normal sync. A first goal, CD or other unsupported change waits before it alters the budget. The next purchase syncs. | Wait for the participating devices to update. |
| 1.2.0 plus 1.1.1 or 1.1.2 that has reported reader support | Once admitted, 1.2.0 can add goals and on/off-budget CDs. The compatibility app can read the newer private data and sync ordinary edits. It has fewer editing controls. | Wait. Compatibility builds lack the complete sharing flow. |
| All registered installations confirmed on a qualified sharing build | Private upgrades may start within the approved group. Compatible budgets can stay in their original format. | Owner may share a converted budget. Require eligible participants, owner consent and existing plan and key checks. |
| A previously unknown old installation returns after a conversion | It needs an in-place update for that budget. Preserve its journal and local copy. Other compatible budgets keep syncing. | Check the particular account and role before granting access. |
| A protocol 1-only installation | The retired endpoint returns HTTP 426. Update in place and keep pending changes. Check for legacy data before rollout. | Hold until migration and device update are resolved. |

**Limit of the promise.** No server switch can make an old executable understand a format it never implemented. An unregistered, restored or downgraded device could appear after approval. For a strict guarantee covering even these devices, keep the original budget unconverted. Never maintain two writable copies of the same ledger. Never auto-retire an offline device, force everyone to sign in again, reset keys or clear pending changes to improve adoption statistics.

The desktop redesign, navigation and compatible edits can ship independently of the server's format rollout. New private budgets start at schema 2. Content may raise the schema up to 5. The encrypted sync stream uses format 10 after conversion. Local storage has its own journal requirements. Treat import, copy, backup restore and connecting a device-only budget with newer content as first-class test cases. Do not strip content to get a file onto the server.

## Required server work

The local Worker implements these controls. The original Worker at the client tag lacks them. Deploying that tag as the server would undo the protections. See the [handoff](STATUS.md) for the two revisions.

| Control | Effect on new enrollment | What survives withdrawal |
|---|---|---|
| `SYNC_EFFECTS_ENABLED=0` or no eligible private cohort | No first checkpoint or new reservation | Ordinary snapshots, existing streams and previously approved saves within their exact scope |
| `budget` with `SYNC_EFFECTS_PERCENT` | A capable registered writer and **every** active registration with access must support private checkpoints. Advertises on-demand first use. | Unchanged budgets can stay compatible. A late older device may need to update for an already approved budget. |
| `updated` with `SYNC_EFFECTS_PERCENT` | Same reader check, but a normal save can convert **any** budget in that account. | Conversion is one way. Use only for explicitly consenting households after a separate decision. |
| `SYNC_LEGACY_CONVERSION_ENABLED=1` | Also allows background `convertLegacy` under `updated`. Check again at prepare and commit. | Already converted data and recovery holds remain. Keep this switch off. |
| `SYNC_V2_ENABLED=1` and `SYNC_IMPORT_PERCENT` | The global flag allows fresh key setup. Migration or reset of an existing protocol 1 key also requires account selection. | Existing protocol 2 continues. A migrated account cannot serve protocol 1 again. |
| `SYNC_SHARING_ENABLED=1` and `SYNC_SHARING_PERCENT` | Select sponsoring owners for first sharing and new invitations. Require open admissions and confirmed devices. | Existing grants remain. Issued invitations still need admissions and readiness. |
| `SYNC_ADMISSIONS_ENABLED=0` | Stops initial promotion, invitations, claims, acceptance and first key delivery. | Existing access, revocation and later key maintenance stay available. Check shared-write and publication pauses separately. |

### Stable groups and pilots

Use explicit whole percentages from `0` through `100` with no padding. Missing or invalid settings select nobody. The [selector](../../../web/src/sync-v2/rollout.ts) keeps the existing live and sponsorship assignments stable. Private and import have their own buckets. Fast saves use the live bucket and also require actual live delivery outside shadow mode. A percentage is a target across accounts. It never proves compatibility.

For a named pilot, use the protected `SYNC_ROLLOUT_PILOTS` secret with a JSON object of feature keys and account ID arrays. The secret restricts each percentage by intersection. A private-only synthetic example is `{"private":["synthetic-owner"]}` with `SYNC_EFFECTS_ENABLED=budget` and `SYNC_EFFECTS_PERCENT=100`. All other features in this example have no selected accounts. Available keys are `private`, `sharing`, `import`, `live` and `fast`. Preserve any existing selected groups deliberately. Unknown, absent or malformed lists in a present restriction close that feature. Never commit real IDs.

**Removing a pilot restriction while a percentage is 100 exposes the entire eligible group.** First set the affected percentages to zero, verify the effective settings, then remove the restriction and verify again before opening the approved fraction. Removing this secret affects all five groups. Use a new non-sensitive `SYNC_ROLLOUT_REVISION` label at each change, including reversals. Check policy and effective settings in Admin. Paired reviewer overrides are separate. The historical forced mode `SYNC_EFFECTS_ENABLED=1` is restricted to synthetic loopback development with login codes.

### Decisions under retries and device changes

- **Private** — Recheck at bootstrap, reservation and publication, including prepare and commit of a new checkpoint. An active, non-cut-off registration without `X-Sync-Resources: 1` blocks both modes, regardless of age. A bootstrap that identifies the installation and drops the capability clears its previous support. An empty list never qualifies. A current approval survives a lost response, removal from the group or an older device returning. It belongs only to the owner, budget, key generation, catalog epoch and incarnation. Never clear that approval to stop a rollout. A new incarnation cannot reuse it. Resolve a lost commit by its existing receipt and verify the pending edit once.
- **First sharing** — No registration inherits proof from its old sync timestamp. Every participating installation needs private support, a valid platform, the exact tested build (currently `1.2.0`) and a matching sync completion for its current generation and catalog epoch. A profile, capability, access or key change invalidates the evidence. A device that reports only 1.1.2 cannot authorize first sharing. Requalify and update the version rule before a later release. A report is compatibility evidence, never authentication. Unknown or unobserved devices cannot be ruled out.
- **Membership** — Check the owner at promotion, initial checkpoint and invitation. Invitations confer no access and reveal no recipient device status. Check both accounts at acceptance and again before the first key is committed. A newly incompatible guest waits. Recheck after updating and completing sync. An unpaid guest with no active budget or membership can instead confirm the same scope via an unlocked empty catalog or initial sharing key setup without a staged upload on that installation. This exception cannot sponsor. Do not block removal or rotation for existing members.
- **First share of an ordinary snapshot** — The frozen app needs a private checkpoint before sharing. A selected `budget` pilot can share an already converted budget. If the pilot needs an ordinary budget, separately approve `updated` only for a consenting household, explain its account-wide effect on future saves and verify the first checkpoint before sharing. A direct conversion of just the budget chosen in Share still requires a client change. Never ask users to create a dummy deposit.
The original probes at the frozen tag allowed approval with an old PC in `budget` mode and first sharing with unconfirmed or 1.1.2 secondary devices. The new regression tests require refusal in each case. Repeat the tests after changes to any of the three decisions, including a downgrade between preparation and publication.

### Retire protocol 1 with the compatible server

The release Worker answers every method on `/api/v1/sync` and its descendants with HTTP 426 `sync_upgrade_required`. This includes setup and reset on an account that has never synced. Leave the rest of `/api/v1` in service. Older snapshot clients already using `/api/v2/sync` continue to work. Their inability to read a newer budget format is a separate issue. A protocol 1-only installation must update in place. Preserve its local store, pending edits and credentials.

1. **Before the authorized switch**, repeat the aggregate check below on the database that will serve the rollout. It works before the device reporting migration. The December 28 read-only observation found zero unmigrated keys or budgets. A fresh account can still start on the old Worker until it drains. If either count is nonzero, hold the switch and qualify migration for those accounts before continuing. Never count an empty pre-setup record as an active protocol 1 user.
2. **Deploy the pinned release entry point** `web/src/index.ts` as part of the compatible server step, after the migration and recovery checks. Keep `SYNC_IMPORT_PERCENT=0`. Nothing in this change drops tables or rewrites encrypted files. Retain the old storage references, import fences and cleanup jobs. Never deploy `web/test/legacy-worker.ts`.
3. **After draining prior requests**, repeat the check to catch an old setup or upload that completed during the switch. Verify a synthetic GET on `/api/v1/sync/key` gives 426, account access still works and a v2 purchase syncs in both directions. Check reset and delete denials only on isolated fixtures. If late data appears, pause expansion, preserve its objects and investigate a scoped v2 recovery import. Never reopen the old writer to repair a budget.
4. **Rollback** must preserve the 426 response. Both the original client tag and the previous guarded Worker still serve protocol 1. Rehearse a fallback with the retirement included before switching. No rollout flag reactivates these endpoints.

```sql
SELECT
  (SELECT count(*) FROM sync_keys k WHERE NOT EXISTS
    (SELECT 1 FROM sync_accounts_v2 a WHERE a.user_id=k.user_id AND a.protocol=2)) AS unmigrated_keys,
  (SELECT count(DISTINCT b.user_id) FROM sync_budgets b WHERE NOT EXISTS
    (SELECT 1 FROM sync_accounts_v2 a WHERE a.user_id=b.user_id AND a.protocol=2)) AS unmigrated_accounts_with_budgets
```

Recovery import is a v2 operation. A new v2 installation can still report `protocol=1` before its first key setup. A previously imported budget can still have a `legacy-v1` payload. Neither condition means the old network API is active. Keep automatic file conversion off.

## Rehearsal and authorized execution

### 1. Rehearse in isolation

Use disposable D1 and R2 resources and synthetic identities, no production routes, billing, banking, push or email. Start from the exact deployed revision and schema once those are known. The previous continuous-write rehearsal ends at 0036. Repeat through **0039** with the proposed Worker, the pinned rollback Worker and the actual release packages. Drive continuous edits from both generations before, during and after each transition. Compare committed edit IDs and normalized balances from independent clients. Inject a crash before commit, immediately after commit and before receipt acknowledgement. Interrupt migration between files and resume using the migration ledger. Test a protected restore in a separate namespace including encrypted objects.

| Drill | Required evidence |
|---|---|
| Current service, compatibility Worker with enrollment closed and proposed pilot | Old to new and new to old, first setup and second budget, save and restore, import, reconciliation, bank matching, ordinary transaction after refused goal or CD. No silent queue. |
| Missed Windows Store update | An ancient registered PC blocks first conversion. Confirm in-place Store update keeps the same registration and pending purchase, syncs once and then becomes eligible. Repeat with absent version, retirement and a genuinely new installation. |
| Format upgrade and withdrawal | Cancel and retry first goal and both types of CD. Kill after backup, grant, local save, upload and server commit. Race a second writer, withdrawal and a returning older registration. Verify durable approval scope, no double posting and unaffected sibling budgets. |
| Sharing | Owner, editor and viewer on separate accounts. Test ineligible secondary devices on both sides. Wrong recipient, decline, expiry, pause, acceptance, role change mid-edit, revocation while locked, personal library and recovery copy. Closed admissions must stop new grants. |
| Recovery and transport | Verify object hashes across replacement, garbage collection, trash, key reset, required erasure, restore and restart. Interrupt live hints and rely on HTTP. Check both fast and ordinary pacing. |
| Platforms | Use packaged macOS, Windows Store, Windows direct, Linux, Android and iOS where supported. Include offline launch and return, crash recovery and in-place upgrade from 1.1.2. Keep simulator results separate from physical and Store testing. |

Pass only with every acknowledged edit present exactly once, every unsent edit safely retained or recovered, no unauthorized access, correct balances and no disruption of compatible sibling budgets. Repeat the automated regression cases on the release packages. A pre-existing timestamp, a missing version or a 1.1.2 secondary installation must each hold first sharing.

### 2. Inspect and protect the live service, once approved

1. Read the deployed Worker and maintenance revisions, actual settings and bindings, D1 migration ledger and schema, R2 rules and deletion jobs. Confirm available D1 capacity, recovery window and estimated R2 headroom from 31 days of replacement bytes. Inventory existing v1 users, adopted formats, pending uploads, shared writers, grants, failures and latency. Use schema-appropriate queries. The [aggregate query](readiness.sql) requires the snapshot UTC time and at least schema 0038 and can scan whole tables. Test its cost on a protected copy first. No production values are inferred here.
2. Compare migration hashes against the frozen Git tree and the approved Worker revision. Stop for missing history, conflicting definitions or experimental 0027. Rehearse any difference before continuing. The combined site deployment workflow also runs migrations. Keep these operations separate so the checks between them can actually run.
3. If deletion is unprotected before 0035, first put the [retention bridge](../../../web/scripts/sync-retention-bridge.ts) on the pinned released Worker for fetch and scheduled handlers. Drain old handlers. Confirm a replaced object survives deletion attempts, the retry queue remains intact and its bytes match. Then record the first protected database bookmark. If holds are already active, verify coverage and keep the retention-aware Worker. A bookmark cannot recover an object already deleted.
4. Apply only outstanding migrations, in order, through **0039**. There are 18 only if the starting point is 0021. Check one stable identity per head including trash after 0026 and 0027 and preserve receipt positions. 0028 invalidates unaddressed preview invitations. Check active grants, cleanup and shared checkpoint references through 0034. Verify every deferred key at 0035 and the bounded snapshot read index at 0036. Confirm 0037 grants and 0038 reporting columns. At 0039 verify the new nullable `confirmed_scope`, invalidation triggers `sync_rollout_device` and `sync_rollout_scope`, and the empty `sync_rollout_daily` table. Verify old rows remain unconfirmed and receipts, open slots and grants are unchanged. If interrupted, compare the migration ledger and actual schema before resuming. Never blindly replay the added column or backfill confirmations from timestamps. Leave nullable fields unknown for older apps. Verify both old-client reads and fresh writes after each boundary.
5. Verify no missing identity, object or reference, no unexplained receipt changes, valid foreign keys, and protected replacement files under both scheduled and request cleanup. Verify R2 bytes directly using an isolated restore. SQL references alone cannot prove file availability.

### 3. Deploy compatible endpoints with new enrollment closed

Complete the [protocol 1 cutover checks](#retire-protocol-1-with-the-compatible-server) around the switch of all request and maintenance paths to the validated Worker. Preserve working bindings, secrets and existing permissions. The following is the initial policy for a service with no existing shared writers. If live state differs, stop and reconcile it first.

| Setting | Baseline |
|---|---|
| `SYNC_V2_ENABLED` | Keep fresh v2 setup enabled. The checked-in value is 1. |
| `SYNC_V2_PUBLICATION_PAUSED` | Off. Keep ordinary uploads available. |
| `SYNC_IMPORT_PERCENT` | `0` for normal operation. Reserve the v2 recovery import for an independently authorized exception. |
| `SYNC_EFFECTS_ENABLED`, `SYNC_EFFECTS_PERCENT`, `SYNC_LEGACY_CONVERSION_ENABLED` | All `0` |
| `SYNC_ROLLOUT_MONITOR`, `SYNC_ROLLOUT_REVISION` | Start at `0` and a unique revision label. Verify Admin inventory, assess privacy and load, then enable observations separately before a pilot. |
| `SYNC_SHARING_ENABLED`, `SYNC_SHARING_PERCENT`, `SYNC_ADMISSIONS_ENABLED`, `SYNC_REVIEW_ENABLED` | All `0` |
| `SYNC_SHARED_WRITES_PAUSED` | `1` only if there are no existing shared writers needing service. |
| `SYNC_LIVE_ENABLED`, `SYNC_FAST_SAVES` | Both `0` for a new rollout. Also set `SYNC_LIVE_PERCENT` and `SYNC_FAST_SAVES_PERCENT` to `0`. |

Test both generations against synthetic accounts. Check a denied feature followed by an ordinary purchase on a different installation. Check backups, reads, receipts and subscription refresh. Hold this independent change for at least one complete daily usage and cleanup cycle before enabling another. This is a proposed observation period.

### 4. Review and distribute the clients

After separate approval for review access, use distinct reciprocal synthetic pairs for each store under `SYNC_REVIEW_FIXTURES` and `SYNC_REVIEW_ENABLED=1`. Verify valid entitlements, pair-only invitations, owner and guest access, and simultaneous unrelated users with public flags still closed. The reviewer override opens private conversion under `updated` and enables sharing for paired fixtures. Include the real steps and staged availability in review notes. Close the override and retire the fixture access when finished.

Hold store publication until compatible downloads are available for every supported channel. Verify the public Microsoft Store package is actually offered before advertising `MICROSOFT_STORE_VERSION`. Test Windows update, relaunch and completed sync. Offer manual Store update instructions for stuck users. Keep old installations signed in. Retire only devices the user identifies as unused after protecting offline work.

Before releasing a desktop draft, check the [download workflow](../../../.github/workflows/publish.yml) and [Microsoft Store workflow](../../../.github/workflows/store.yml). A published release can trigger both. Reconcile any manual submission first. Confirm the exact build is in review in each console. A successful upload or a version page alone proves neither submission nor publication.

### Prepare the live service in isolation

Production registered `SyncLive` with migration tag `sync-live-v1` on December 29. Keep that migration and the binding in every configuration, including when disabling live updates. The [offline generator](../../../web/scripts/sync-v2-live-stage.mjs) verifies both entries and recognizes the infrastructure-only, live-only and fast-save policies for 1.2.0. It rejects a changed policy, including other feature rollouts. It cannot inspect deployed settings or secret pilot lists. Compare the effective policy and verified deployment with the [handoff](STATUS.md) before using any output.

Run these commands inside a disposable copy of `web/` with the locked dependencies installed and no local secrets. Keep generated files out of Git. The relative paths in the generated config require it to sit next to `wrangler.jsonc`.

```sh
node --test scripts/sync-v2-live-stage.test.mjs
node scripts/sync-v2-live-stage.mjs --normal-saves > wrangler.normal.json
node scripts/sync-v2-live-stage.mjs > wrangler.infra.json
node node_modules/wrangler/bin/wrangler.js deploy --dry-run --config wrangler.infra.json --outdir ../infra-bundle
```

Compare the output to the compatible production module. Use the same checkout depth and dependency layout for a byte comparison because bundler comments include relative paths. The normal-saves output withdraws fast saves while preserving the existing live setting. The infrastructure-only output also disables live delivery. These files are for verification and recovery under separate approval. Keep D1 at 0039. Do not deploy a local test configuration.

For a local rehearsal set `SYNC_QA_LOCAL_BINARY` to the absolute path of the verified 1.2.0 Rust service fixture and `SYNC_QA_COMPAT_BINARY` to the verified 1.1.2 executable. Repeat active delivery with the 1.1.1 executable. Without the compatibility override the third peer uses the current build.

```sh
unset URBUDGET_QA_URL SYNC_QA_PROMOTED
node scripts/sync-v2-instances.mjs --live-rollout --shadow --discard-fixture
node scripts/sync-v2-instances.mjs --live-rollout --live --latency-samples 12 --discard-fixture
node scripts/sync-v2-instances.mjs --live-rollout --live --fast-saves --latency-samples 12 --discard-fixture
node scripts/sync-v2-instances.mjs --live-rollout --live-off --discard-fixture
```

The local pilot exercises one synthetic account. With `--fast-saves` it also restarts the Worker and offline client with an edit pending, restores ordinary save timing, and checks that the edit appears once and live access continues. Check the bootstrap flags, socket reconnect, lost receipt, offline client restart, withdrawal from the selected group, HTTP-only repair and the next ordinary purchase after a newer local budget is held. The standard `--live` suite also exercises upgraded budgets and runs separately.

**Production decisions remain separate.** Use the latest authorized observation window in the handoff. Reconcile the exact source, current bindings, settings, recovery evidence and operator authorization. After an approved infrastructure deployment, retain the binding and migration in the canonical configuration and all fallback builds. The old pre-binding configuration is unsuitable for rollback. Recheck that a signed-in client receives `live=false`, the live endpoint remains closed and a mixed-version purchase still syncs. Review monitoring separately before observing a restricted pilot. Keep live selection at zero until the protected pilot list is verified. Test a nonmember as well as a selected account. Qualify actual hibernation, lease renewal and sleep/resume on the deployed infrastructure before widening.

### 5. Activate each feature

Follow the [group sizes, checks and stop rules](README.md) and record each observed step. These are intended settings for the qualified Worker. Confirm effective values after each change.

| Stage | Change | Before widening |
|---|---|---|
| Live hints | Verify the registered `SYNC_LIVE` binding and `sync-live-v1` migration. Keep the binding after that deployment. Set an explicit `SYNC_LIVE_PERCENT` with `SYNC_LIVE_ENABLED=1`, `SYNC_LIVE_SHADOW=1`. Then exercise active delivery with shadow off. | Shadow send counts cannot prove delivery. Confirm edits arrive once on peers, reconnect after sleep and catch up over HTTP when hints are lost. |
| Faster saves | Set `SYNC_FAST_SAVES=1` with an explicit `SYNC_FAST_SAVES_PERCENT` inside the proven live cohort. An omitted percentage excludes everyone. Shadow mode suppresses faster saves. | Confirm no contention, growing queue, throttling or cost regression. Keep private format settings unchanged. |
| New private features | Set `SYNC_EFFECTS_ENABLED=budget` and an explicit `SYNC_EFFECTS_PERCENT`. Enroll only accounts with compatible readers. Require a current reservation and backup at first incompatible edit of an existing synced budget. | Complete a real goal, each CD type and an ordinary edit with a 1.1.2 peer. Repeat a denial on an old PC and prove the next purchase reaches it. |
| Sharing | After the extra sharing check passes, qualify the first private checkpoint. Open `SYNC_SHARED_WRITES_PAUSED=0`, `SYNC_SHARING_ENABLED=1`, an explicit `SYNC_SHARING_PERCENT` and `SYNC_ADMISSIONS_ENABLED=1` only with the pilot restrictions in force. | Verify actual member sync, roles, removals, recovery and private budget creation. Verify ineligible owners and guests stay protected, including after a device change. |
| Background conversion | Leave `SYNC_LEGACY_CONVERSION_ENABLED=0` unless specifically approved and rehearsed for active and trashed files. | It is unnecessary for ordinary private sync. Review its extra write volume, recovery headroom and irreversibility independently. |

## Incident response

| Incident | First response |
|---|---|
| Live or write pressure | Disable fast saves, then live delivery if needed. Preserve HTTP sync and the Durable Object registration. |
| Unexpected conversions | Close pilot access and set `SYNC_EFFECTS_ENABLED=0`. Also disable review overrides during investigation. Keep supporting prior grants and converted streams. |
| Sharing | Set admissions, sponsorship percentage and new sharing to zero. A smaller owner cohort alone leaves prior invitations usable. If needed, pause ordinary shared writes while keeping authorized reads, withdrawal, receipts and rotation available. |
| Publication integrity | Reserve `SYNC_V2_PUBLICATION_PAUSED=1` for an incident requiring broad containment. Resolve each outstanding receipt before retrying. Use a compatible corrective Worker. |
| Disaster recovery | Freeze writes and deletion, drain jobs, capture the latest bookmark and preserve R2. Restore to an isolated target first. Reconcile later commits, receipts, erasures, revocations and key state. Verify all live, trash, history and staged references and hashes. Test mixed-version reads and writes before reopening service, then resume cleanup last. |

Closing new enrollment preserves existing approvals, readers and cleanup. If an older Worker is under consideration, verify it cannot offer unguarded enrollment or trigger automatic import. The original tag ignores the new percentages, pilot lists and legacy switch. Disable enrollment, admissions and review overrides explicitly and verify actual behavior on disposable data. If the fallback cannot preserve the current service, stay on the guarded build and fix forward. A previous Worker may stop collecting observations. Verify the cleanup window and require fresh confirmations after profile changes on return.

Never drop the migrated tables during rollback. Avoid deploying any build that ignores 31-day recovery holds. Before new writes, only a proven compatible and retention-aware fallback is acceptable. After one-way writes, fix forward. The short private snapshot read window of eight versions for up to 120 seconds is separate from file recovery. Preserve local writers, keys, backups and journals. Existing preview files with incompatible changes already queued require individual recovery. A closed policy cannot remove those earlier edits.

### Recovery checks from the isolated rehearsal

1. Choose a protected bookmark. Keep its recovery copy separate from the latest database, object inventory and unsent device journals. A rollback of Worker code should leave the database and stored files intact.
2. On local SQLite fixtures use the backup API and verify the ledger, integrity and foreign keys after opening the new destination. Copying only the main database file over an initialized destination can leave a stale write-ahead log. Use the provider’s supported restore mechanism for hosted D1.
3. Verify ciphertext length and hash against each referenced payload and retained inventory after cleanup. Read all budgets on a returning older client and a fresh client with the correct key. Compare transaction identities, balances and import deduplication records.
4. A bookmark excludes later accepted writes. In the drill, 12 later edits were independently known and replayed on the isolated copy. In a live incident preserve later receipts, key changes, erasures and revocations, reconcile each entry once, and stop if any gap is unexplained. Never infer missing contents from object counts.
5. An in-flight installation confirmation may receive 404 from the pre-monitoring fallback. This was seen in an early local switch. Verify sync receipts separately, require fresh confirmations before expanding access and investigate any failed publication. Only use the tested class of fallback before irreversible format changes.

### Reproduce the local guard checks

Use a clean copy of the pinned Worker with local dependencies, Node 24 and synthetic data only. Keep secrets and local override files out of the copy. Run from `web/`. In the commands below, supply absolute paths to the Mac `sync_qa` executables via the indicated variables. `FEATURE` is the frozen 1.2.0 writer, `COMPAT` is the 1.1.2 compatibility build, `EARLY` is the original 1.1.1 compatibility fixture, `SNAPSHOT` is the older reader and `PRE_RESERVATION` is the preview writer with queued savings changes. Do not substitute identical builds. Verify all fixture hashes before running.

```sh
unset URBUDGET_SITE URBUDGET_QA_URL URBUDGET_SYNC_QA_OLD SYNC_QA_ONLY SYNC_QA_PROMOTED
./node_modules/.bin/tsc --noEmit
./node_modules/.bin/vitest run --maxWorkers=3
node --test ../docs/plans/1.2.0-rollout/snapshot.test.mjs
node scripts/sync-v2-protocol.mjs

export SYNC_QA_LOCAL_BINARY="$COMPAT" SYNC_QA_FROM_VERSION=1.1.2
node scripts/sync-v2-checks.mjs --feature-client "$FEATURE" --old "$SNAPSHOT" \
  --pre-reservation-client "$PRE_RESERVATION" \
  --only FILING-UPGRADE,DEVICE-REFRESH,DEVICE-REPORT,BRIDGE,BRIDGE-UPGRADE,MIXED,MIXED-LIFECYCLE,MIXED-IMPORT,BUDGET-UPGRADE,MIXED-SAVINGS
node scripts/sync-v2-checks.mjs --feature-client "$FEATURE" --old "$SNAPSHOT" --first-use
SYNC_QA_LOCAL_BINARY="$EARLY" SYNC_QA_FROM_VERSION=1.1.1 \
  node scripts/sync-v2-checks.mjs --feature-client "$FEATURE" --old "$SNAPSHOT" --first-use

export SYNC_QA_LOCAL_BINARY="$FEATURE" SYNC_QA_COMPAT_BINARY="$COMPAT" SYNC_QA_TAGGED="$SNAPSHOT"
export SYNC_QA_RECOVERY=1 SYNC_QA_CONTINUITY=1 SYNC_QA_PARALLEL=2 SYNC_QA_TIMEOUT=100000
node scripts/sync-v2-instances.mjs --sharing --discard-fixture --live
node scripts/sync-v2-instances.mjs --sharing --discard-fixture --live-off
```

The protocol script creates three encrypted historical fixtures, replaces the test writer with the release Worker and restarts it with an authorized import. Verify the original endpoints stay closed throughout recovery. For a mixed-version run entirely on the release entry point, remove `MIXED-IMPORT` from the list and run it separately. The import fixture needs the historical writer to create its initial data.

Inspect case names, fixture versions, failures and skipped cases. The first-use description has a historical 1.1.1 label even when the compatibility executable is 1.1.2. The sharing downgrade tests simulate earlier successful device confirmation in the isolated database before bringing the older binary back. These cover journal preservation and later recovery. They do not substitute for installing signed packages. Test the Admin page with empty, incomplete and populated data, then switch the UTC day and policy and check the labels, holds and missing values.

## Implementation references

- [Migration 0039](../../../web/migrations/0039_sync_rollout.sql), [interrupted upgrade test](../../../web/test/rollout-migration.test.ts), [observations](../../../web/src/sync-v2/monitor.ts) and [Admin aggregation](../../../web/src/sync-v2/dashboard.ts)
- [Deployment and mixed versions](../../../web/SYNC_V2.md#deployment-boundary), [migration workflow](../../../.github/workflows/deploy.yml) and [checked-in defaults](../../../web/wrangler.jsonc)
- [Eligibility at publication](../../../web/src/sync-v2/repository.ts), [device reporting](../../../web/src/sync-v2/index.ts), [live groups](../../../web/src/sync-v2/live.ts), [membership](../../../web/src/sync-v2/resources.ts) and [review overrides](../../../web/src/auth.ts)
- [Schema defaults](../../../crates/urbudget-core/src/format.rs), [first use](../../../crates/urbudget-core/src/budgets.rs), [upload selection](../../../crates/urbudget-services/src/cloud/v2/publish.rs) and [sharing controls](../../../crates/urbudget-services/src/cloud/v2/sharing/panel.rs)
