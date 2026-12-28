# 1.2.0 release handoff

**HOLD · Read-only preflight passed for the compatible server · No deployment or public release authorized**

Last verified 2026-12-28 UTC by Codex. The isolated rehearsal passed. The owner explicitly approved publishing the qualified client commit to GitHub main and creating Android and desktop build tags. Only the frozen client revision was pushed. All later Worker and rollout commits remain local. The server rollout, production monitoring and any change to live eligibility, review fixtures or public availability require separate authorization. There is no live observation window. The owner authorized the production read-only preflight recorded below. No authority for production changes is implied.

**Next handoff** — The 28 December read-only preflight found no blocker to scheduling the compatible server update with enrollment closed. The next decision is separate authorization for migrations and server deployment, including the proposed closure of the reviewer-only override. Preserve review sign-in secrets and existing compatible data. Repeat preflight immediately before the change. Never deploy the Worker from the client tag. Keep the mobile holds and desktop draft in place.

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
| Recovery build | Rehearsed locally on 93c08dd8 plus a closure patch, limited to rollback before one-way writes. Pin a deployable build against the verified baseline before any live change. Do not assume the original Worker is a safe fallback. |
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
| Isolated rehearsal | Passed locally | Synthetic 0036 → 0039, separate 0021 bridge checks, interrupted DDL, continuous writes and encrypted restore. Live schema and provider behavior unverified. |
| Production inventory and protection | Preflight passed, cutover pending | 0036 confirmed. Retention active. Revalidate and record a fresh protected bookmark at cutover. |
| Compatible deployment | On hold | Applied migrations, effective settings, mixed-version result and completed daily cleanup cycle |
| Store review and distribution | Mobile submitted, desktop draft | No publication approved. Keep both holds and verify each store independently. |
| Adoption and feature rollout | On hold | Baseline counts, pilot evidence and a separate decision for each expansion |

| Distribution channel | Artifact and version | Submitted or draft | Hold and approval | Public version and tested upgrade |
|---|---|---|---|---|
| App Store | 1.2.0 (24) | Waiting for Review | Manual release verified | 1.1.2 ready for distribution |
| Google Play | 1.2.0 (1002000) | Changes in review | Managed publishing on after reload | 1.1.2 (1001002) prior production release |
| Microsoft Store | 1.2.0.0 x64 MSIX | Packaged only | No Partner Center submission | Verify Store delivery before advertising |
| Desktop direct, macOS / Windows / Linux | desktop-v1.2.0 | [Unpublished draft](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.2.0) | Hold until separate decision | Signatures and installed Windows checks passed |

| Feature | Last verified live setting | Eligible / selected / offered / used | Next step |
|---|---|---|---|
| Live hints | Off | Unmeasured | Rehearse shadow and HTTP fallback |
| Faster saves | Off | Unmeasured | Verify pacing inside live group |
| Private format upgrades | Public off, reviewer override on | Unmeasured | Rehearse guarded on-demand enrollment and a late older reader |
| Shared budgets | Public off, reviewer override on | Unmeasured | Rehearse both sides of admission, especially downgrade and first key delivery |
| Protocol 1 HTTP retirement | Pending rollout | Zero legacy accounts at the last check | Repeat before and after the switch. Keep v2 recovery import closed. |
| Background conversion | No public admission, keep explicitly off on replacement | Unmeasured | Keep closed pending separate decision |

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

### 2026-12-28 · Local rollout rehearsal and packaging

Codex verified the guarded Worker with 624 tests, five monitoring tests and 102 integration scenarios. The snapshot client, 1.1.2 and 1.2.0 each committed ten edits in every one of eleven phases. Each of 0037–0039 failed transactionally, retried once and skipped an already applied retry. Switched to the guarded Worker, enabled monitoring only, switched to a retention-aware recovery build and returned. All 330 publications succeeded. An interrupted staged upload and a lost response after acceptance both recovered once after restarting the writer. All 12 additional edits from three clients to one budget converged. No staging rows or unexpected errors remained.

Verified all 354 encrypted objects including 350 recovery holds across cleanup and a separate local database restore. Fresh and returning clients checked all four budgets, balances and import history. We replayed the 12 known post-bookmark edits from a synthetic fixture on the restored copy only. This does not establish automatic recovery of later writes or production restore readiness. Separate SQLite child processes terminated abruptly at all 15 statement, ledger and commit boundaries in 0037–0039. Reopening and retrying matched an uninterrupted migration, including integrity and foreign key checks. The earlier synthetic 0021–0039 migration test reopened storage at all 18 boundaries.

Ignored evidence lives in `reports/isolated-rollout-120/` under `drill5`, `drill6`, `crash.log`, `long-reopen.log` and the scenario logs. The local recovery Worker used 93c08dd8 with `fallback.diff` (SHA-256 `811b2a42618eefab5654c34b37c2e0f71a24f0322ceabe28758fad93695004f1`), retiring v1 HTTP and denying legacy transitions. It is a test fixture. Verify the live baseline, closures and retention separately before any live operation. No hosted D1, R2 or customer service was contacted.

The approved GitHub fast-forward ended at d361dd79. Tags android-v1.2.0 and desktop-v1.2.0 point there. App Store Connect accepted local build 24 for processing. Managed publishing was switched on for UrBudget in Play Console and persisted after refresh. Apple manual release was selected and saved. No live review overrides were used.

### 2026-12-28 19:56 UTC · Apple submission

App Store Connect reported **Waiting for Review** for iOS 1.2.0 (24) after a single-item submission with manual release. The prior build was 1.1.2 (23). Verified the app and widget signatures, 16 localized notes, preserved sign-in details and the manual release selection. Review notes disclose that shared invitations remain unavailable and synced savings features depend on server and device readiness. Apple review of this submission alone cannot verify server functionality that reviewers could not exercise.

### 2026-12-28 20:14 UTC · Desktop draft

[Release build 52371722511](https://github.com/urbudget/urbudget/actions/runs/52371722511) passed. Draft 501403197 has the tag desktop-v1.2.0 at d361dd79, release notes and ten files. Verified all ten SHA-256 digests and four updater signatures. The universal app contains arm64 and x86_64. The DMG checksum passed. The enclosed app carries the notarization ticket, and Gatekeeper accepted it. Windows verified the matching installer digest, first-run layout, empty library, local edit and restart. Checked MSIX version and archive integrity, Debian metadata and Linux AppImage architecture. No distribution workflow or Partner Center submission was started.

The separate macOS sync and iOS simulator jobs were cancelled before either got a GitHub runner. GitHub reported capacity constraints for both. Keep that gap distinct from the signed builds, the existing local Mac and iOS qualification, and the local mixed-version runs. No additional remote test workflows were requested.

### 2026-12-28 20:23 UTC · Google review and final mobile readback

[Android release 52371722187](https://github.com/urbudget/urbudget/actions/runs/52371722187) passed. The bundle’s upload certificate matched 1.1.2. Verified the signed bundle, mapping file, native libraries, all 17 release note languages and review instructions. Play reported no loss of phone or tablet support. Saved guidance on private sync and gated features without changing the review account credentials. There were no unrelated pending changes.

After refresh, Google Play showed **Managed publishing on** and **Changes in review** for 1002000 (1.2.0), with automated checks running. The requested change is a full rollout on the existing track when manually published. Apple still showed **Waiting for Review** for 1.2.0 (24). Neither approval nor publication was observed. Leave both releases held. Keep the Microsoft package in the desktop draft. The separate [app](https://github.com/urbudget/urbudget/actions/runs/52371722415) and [sync](https://github.com/urbudget/urbudget/actions/runs/52371722357) checks were still running at this observation. Check them and the two unallocated Mac jobs at the next decision. The local operator did not access production or change any live sync flags, data, reviewer access or deployment.

### 2026-12-28 21:18–21:29 UTC · Read-only production preflight

Codex checked the production metadata, aggregate database state, file inventory and recent analytics under the owner's read-only authorization. No production data, deployment, settings, sign-ins or store state were changed. Restricted local evidence is in `reports/isolated-rollout-120/preflight/README.md`. Keep all detailed counts local.

- Worker `1fccdf1b` matched source `4ea0af8b` after accounting for dependency path comments. Routing, storage bindings and hourly schedule match. All 36 applied migration names and application schema definitions agree with baseline. The offline schema clone upgraded cleanly through 0039. Target the guarded revision `e7a12383` and apply only outstanding migrations, individually. The existing site workflow couples migrations and deployment.
- No unmigrated protocol 1 keys or budgets, active sharing, unresolved stages, referential integrity failures or required files missing at observation. Preserve the v2 accounts referencing imported legacy ciphertext. No server errors in the sampled day of sync HTTP traffic. Client disconnects occurred, including on a commit. Exact sync-route p95 and account billing details were unavailable. Do not infer end-to-end delivery from HTTP results.
- The current review-only override is **on** while public features are closed. The candidate's default turns it off. Recheck reviewer activity, pending admissions and existing grants before switching. Confirm the intended change and protect review sign-in bindings. Existing private converted heads were confined to known test subscriptions. No broad eligibility for format changes or sharing was established.
- Time Travel point lookups succeeded through 30 days. File retention has existed for a shorter period. Never assume an older bookmark contains recoverable file bytes. No independent completed-file expiration rule was found. Live checks covered metadata and declared lengths, with no downloads of budget contents. Verify protection and record a fresh recovery point immediately before any authorized migration.
- Repeated the full continuous-write rehearsal locally from the matched production source. The separate synthetic reviewer case verified a converted private budget, fresh sign-in after closure, editing and recovery across a rollback. Local candidate and patched fallback dry runs passed. See `preflight/packages/bundles.sha256`. The fallback still lacks optional device confirmations. Verify receipts and refresh confirmations after returning to the candidate.
- The separate GitHub app workflow passed. Windows and Ubuntu sync checks passed. The macOS sync and iOS simulator jobs remained cancelled for lack of a runner. Leave all public changes on hold. After a separately authorized compatible deployment verify a mixed-version transfer and a full daily usage and cleanup cycle before expanding.

### Entry template

- UTC start, operator, environment, action, authorization reference and scope
- Client revisions, Worker before and after, migration range, recovery build and private evidence reference
- Feature, effective settings before, intended change and verified settings after
- UTC observation interval and comparison group, adoption counts including dormant and legacy readers
- Evaluated, eligible, selected, offered, attempted and completed counts, holds by reason
- Failure and retry rates, backlog and oldest age, receipt anomalies, p95 peer delivery, affected platforms and sample sizes
- Success, denial, crash recovery and rollback results, unresolved incidents or missing evidence
- Decision to hold, advance, contain or complete, reason, next owner, exact next action and earliest UTC review
