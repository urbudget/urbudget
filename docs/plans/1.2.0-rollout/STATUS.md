# 1.2.0 release handoff

**HOLD · Local candidate frozen · No production access authorized**

Last verified 2026-12-28 UTC by Codex. Local safeguards, Admin monitoring and retirement of the protocol 1 HTTP endpoints are complete. No operator is active. No external actions authorized. No live observation window is running. A separately authorized aggregate production read is recorded below. No push, release tag, store action, production write or deployment occurred. Current production settings and store status remain **unknown**. A target of 0% is a plan, never an observation.

**Next work when requested** — rehearse the guarded Worker and a retention-aware recovery build on disposable infrastructure with continuous mixed-version writes, migration interruptions, rollback and a verified encrypted object restore. Use the last known synthetic baseline until a starting revision and schema can be verified under separate authorization. Keep every new enrollment, automatic conversion and public review override closed. No remote environment or live inventory is authorized.

[Rollout sequence, percentages and decisions](README.md) · [Migration and recovery instructions](operations.md) · [General release procedure](../../../RELEASING.md)

## Resume safely

1. Read this file, the latest decision entry and the [operator plan](README.md). Inspect local Git status and verify the full candidate hash. The local tag may be absent in another checkout. Obtain the verified object before building. Never infer the candidate from the latest main commit.
2. Confirm one operator owns the next change. Record the operator, environment, proposed action and authorization scope here **before** acting. A recorded plan or earlier approval for a different release grants no access. If another operator is active, coordinate the handoff first.
3. If interrupted, treat an in-progress action as **unknown**. Under the applicable authorization, check the migration ledger, deployed revision and effective settings, build IDs, store state or pending receipts before retrying. If verification is unavailable, hold. Never assume a failed response means a failed action.
4. After each change, observation or pause, update the tables, append a decision entry and commit the handoff locally. Record the next action, earliest review time and owner. Keep private evidence in restricted storage. Use aggregate summaries and non-sensitive references in this repository. A local commit is available only in checkouts that have received it.

## Revision and evidence

| Item | Verified state |
|---|---|
| Client and original Worker | Local tag `qualification/1.2.0-rc.1` at `d361dd79b6aec6aca2a2e23d2bb6efb50d260c2a` |
| Frozen source tree | `c649caadf9047283576ed4d29cbbdcf875c93ae5` · 15 changed files matched qualification |
| Upgrade references | 1.1.2 at `93c08dd8`, earlier snapshot baseline at `6353eee2` |
| Guarded Worker and Admin | Local commit `e7a1238382fa517d70d5f693e392bc041de9272f` through [0039](../../../web/migrations/0039_sync_rollout.sql). Use this revision for the server. Keep the separate client tag. |
| Recovery build | Unselected. Pin and rehearse a retention-aware version that honors the required closures before staging. Do not assume the original Worker is a safe fallback. |
| Client qualification | Mac, Android emulator and iPhone simulator. 108 local sync scenarios. Physical phone and Windows and Linux package verification remain separate. |
| Server qualification | 624 web tests in 24 files, TypeScript and Admin syntax checks passed. Tested the real Admin panel code in a local DOM with synthetic records, disabled monitoring, pending age, safe text rendering, policy changes and unavailable metrics. |
| Integration before protocol 1 retirement | 99 passing scenarios on Mac against isolated Workers. 10 mixed and upgrade cases, 8 first-use cases each with 1.1.1 and 1.1.2, 39 sharing cases with live delivery and 34 HTTP-only. These runs use service binaries, including older snapshot and pre-reservation fixtures. |
| Retirement verification | 9 mixed and upgrade cases on the release server, 8 first-use cases, a mixed import, two historical client cases and a separate real Worker cutover with a restart. The bundle excludes the historical writer. |
| Synthetic SQLite | 0021 through 0039 with 18 reopen checks. Active and trashed references, stable identities, old-style writes, receipts and a cleanup hold survived. Interrupted 0039 before commit, reopened 0038 and retried without losing staging, approval or receipt. Hosted D1, continuous writes and full encrypted object restoration remain open for this revision. |
| Tracking tool | Five [local checks](snapshot.test.mjs) passed with synthetic data, covering dormant registrations, offline copy integrity, complete Store weeks, missing data, reservations and staging. No customer measurements were collected. |

For this Worker see [local reproduction](operations.md#reproduce-the-local-guard-checks) and the ignored `reports/rollout-guards-120/` directory. It contains `tests.log`, `upgrade.log`, `ui.cjs`, `checksums.txt` and `qa.log` under `verifiedMixed`, `verifiedFirst`, `verified111`, `verifiedLive` and `verifiedHTTP`. Local SHA-256 prefixes for feature, 1.1.2, snapshot, 1.1.1 and pre-reservation binaries respectively are `bffbef3df0af0971`, `ebef2b72a060d258`, `bdf5d131d503732c`, `766f4e3ebf93f81b` and `a513c08ecb28eb48`. A rebuild can differ. Verify its source and configuration.

Earlier local supporting evidence, if retained, is in `reports/qualify-120-android/qualification.md` and `reports/rollout-120-d361dd79/` under `combined.log`, `web/test/rollout-probes.test.ts`, `rehearsal.log` and `migrations.sha256`. These paths are ignored by Git. The [required cases](operations.md) describe what to reproduce if those files are missing. Never commit the reports directory.

## Milestones

| Step | State | Evidence needed to close |
|---|---|---|
| Freeze clients | Done locally | Record above. Any client change requires a new candidate and qualification. |
| Server safeguards and counters | Done locally | Guarded Worker pinned above. Verify actual D1 cost, scoped reports and end-to-end delivery during rehearsal. |
| Protocol 1 shutdown | Done locally, pending planned server rollout | [Preflight, drain, post-checks and fallback](operations.md#retire-protocol-1-with-the-compatible-server) |
| Isolated rehearsal | Open | Exact starting schema, continuous writes, interruption, rollback and verified object restore |
| Production inventory and protection | No authorization | Timestamped live state, protected recovery point, capacity and verified bridge or retention coverage |
| Compatible deployment | On hold | Applied migrations, effective settings, mixed-version result and completed daily cleanup cycle |
| Store review and distribution | On hold | Record each channel below with verified manual holds before publication |
| Adoption and feature rollout | On hold | Baseline counts, pilot evidence and a separate decision for each expansion |

| Distribution channel | Artifact and version | Submitted or draft | Hold and approval | Public version and tested upgrade |
|---|---|---|---|---|
| App Store | Unknown | Unknown | Unknown | Unknown |
| Google Play | Unknown | Unknown | Unknown | Unknown |
| Microsoft Store | Unknown | Unknown | Unknown | Unknown |
| Desktop direct, macOS / Windows / Linux | Unknown | Unknown | Unknown | Unknown |

| Feature | Last verified live setting | Eligible / selected / offered / used | Next step |
|---|---|---|---|
| Live hints | Unknown | Unmeasured | Rehearse shadow and HTTP fallback |
| Faster saves | Unknown | Unmeasured | Verify pacing inside live group |
| Private format upgrades | Unknown | Unmeasured | Rehearse guarded on-demand enrollment and a late older reader |
| Shared budgets | Unknown | Unmeasured | Rehearse both sides of admission, especially downgrade and first key delivery |
| Protocol 1 HTTP retirement | Pending rollout | Zero legacy accounts at the last check | Repeat before and after the switch. Keep v2 recovery import closed. |
| Background conversion | Unknown | Unmeasured | Keep closed pending separate decision |

## Decision record

Append a dated entry for each environment and feature. Leave missing data as **unknown**. Keep earlier decisions intact. Store sensitive operational records and small customer counts in restricted evidence. Reference them without publishing identities or secrets.

### 2026-12-28 · Local · HOLD

Codex verified the frozen client revision, migration exercise and mixed-version evidence. The existing server allows private conversion independently of the owner sharing percentage. First sharing succeeded with a secondary device lacking feature support. No live change was attempted. The next review is after local guard tests. No production action is scheduled.

### 2026-12-28 · Local safeguards and monitoring · HOLD

Codex implemented and tested the guarded Worker at `ede2a8f8` with synthetic accounts only. The two unsafe enrollment paths found in the previous probes are now denied. An old registered PC blocks a new reservation. An unsupported, missing or unconfirmed secondary device blocks new sharing. Already approved saves and existing access survive withdrawal. Tests covered device changes during upload and key delivery, process interruption, lost replies, role changes, recovery, mixed readers and monitoring failure. See exact counts and limits above.

The checked-in configuration leaves new conversion, import, sharing, live delivery, accelerated saves and activity recording off. Fresh key setup remains enabled. [Admin → Usage → Sync rollout](README.md#read-the-rollout-in-admin) shows the current inventory and up to 14 UTC days of recorded observations once enabled. Reports are best effort and cannot confirm peer display. There are no live measurements or current store checks. The next operator should start with the isolated rehearsal after authorization. No review time or automatic expansion is scheduled.

### 2026-12-28 · Protocol 1 retirement · HOLD for planned rollout

A separately authorized read-only inventory at 19:19 UTC found zero protocol 1 accounts with a key or budget and zero empty protocol 1 records. No production records changed. The live registration table did not include exact app versions. A missing reader capability cannot identify a protocol 1 user. This observation does not authorize further access.

The owner selected local retirement for the planned server rollout. The new release Worker at `e7a12383` returns HTTP 426 for the old sync API. The earlier `ede2a8f8` still serves it and is unsuitable as a rollback target. Clients stay frozen. No schema or storage change is required for this retirement. The separate rollout safeguards still require 0039.

The local cutover preserved the synthetic encrypted files through a closed import, restart and authorized v2 recovery. V1 requests stayed blocked, including key reset and deletion. Existing uploads and receipt retries on v2 passed. Local logs in `reports/rollout-guards-120/` include `retired-final.log` and `qa.log` under `retiredRestart`, `retiredMixed`, `retiredFirst`, `retiredImport` and `retiredHistorical`. Next review follows the separately requested isolated rehearsal. No one is operating on production.

### Entry template

- UTC start, operator, environment, action, authorization reference and scope
- Client revisions, Worker before and after, migration range, recovery build and private evidence reference
- Feature, effective settings before, intended change and verified settings after
- UTC observation interval and comparison group, adoption counts including dormant and legacy readers
- Evaluated, eligible, selected, offered, attempted and completed counts, holds by reason
- Failure and retry rates, backlog and oldest age, receipt anomalies, p95 peer delivery, affected platforms and sample sizes
- Success, denial, crash recovery and rollback results, unresolved incidents or missing evidence
- Decision to hold, advance, contain or complete, reason, next owner, exact next action and earliest UTC review
