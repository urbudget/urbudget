# 1.2.0 release handoff

**PRODUCTION · Live sync and faster saves at 100% · Under observation through December 30 · Sharing and format upgrades held**

Production is on Worker `85917927`, revision `live-fast-120`, D1 schema **0039**. The owner ended the original observation early on December 29. The new window runs from **2026-12-29 13:43:36 UTC through 2026-12-30 13:43:36 UTC**. Verify final readbacks after **13:46:36 UTC** on December 30. Retain ordinary HTTP sync and all encrypted file holds. Sharing, private format upgrades, file conversion, recovery import, rollout telemetry and reviewer-only access remain closed.

**Deployment warning** — The client tags at `d361dd79` still contain a protocol 1 writer. Older server revisions also lack the production `SyncLive` binding and `sync-live-v1` registration. Keep both entries in all deployments. The new configuration and handoff are local. Check the deployment source against the verified [configuration](../../../web/wrangler.jsonc) before any future deployment. Leave Deploy site idle. Never replay the migrations or synthetic purchases on resume.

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
| Guarded Worker and Admin | The module matches the guarded server from `e7a12383` byte for byte. The December 29 rollout used the same module, the registered live class, revision `live-fast-120`, schema [0039](../../../web/migrations/0039_sync_rollout.sql) and unchanged static assets. |
| Recovery build | Use the [verified rollback configurations](operations.md#prepare-the-live-service-in-isolation) with the same module and binding. First restore normal save timing. For a delivery incident also close live access. The older `93c08dd8` rehearsal predates the class registration and cannot be deployed as it stands. Never reverse schema changes or restore over newer writes. |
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
| Server safeguards and counters | Safeguards live, feature telemetry off | Scoped synchronization reports verified for both upgraded test profiles. |
| Protocol 1 shutdown | Live | HTTP 426 verified. Zero unmigrated keys and budgets before and after the switch. [Recovery instructions](operations.md#retire-protocol-1-with-the-compatible-server) |
| Isolated rehearsal | Passed locally | Synthetic 0036 → 0039, separate 0021 bridge checks, interrupted DDL, continuous writes and encrypted restore. |
| Production inventory and protection | Verified at cutover | Protected recovery bookmarks and file inventory held locally. Never restore a bookmark over live writes during diagnosis. |
| Compatible deployment | Superseded after a partial window | The current live deployment has its own full-day observation, cleanup checks and final integrity readback. |
| Store review and distribution | Direct desktop and both mobile apps released | Microsoft accepted the submission. Confirm certification and availability separately. |
| Adoption and feature rollout | Live sync and faster saves enabled | Other server features require separate decisions. Client adoption remains unmeasured. |

| Distribution channel | Artifact and version | Submitted or draft | Hold and approval | Public version and tested upgrade |
|---|---|---|---|---|
| App Store | 1.2.0 (24) | Ready for Distribution | Manually released | App Store Connect confirmed the version and build. Allow for storefront propagation. |
| Google Play | 1.2.0 (1002000) | Published | Managed publishing remains on | Latest production release at 100% in Play Console |
| Microsoft Store | 1.2.0.0 x64 MSIX | [Submission committed](https://github.com/urbudget/urbudget/actions/runs/52489184493) | [PreProcessing](https://github.com/urbudget/urbudget/actions/runs/52490126142) | 1.1.2 was last published. Verify Store delivery before advertising 1.2.0. |
| Desktop direct, macOS / Windows / Linux | desktop-v1.2.0 | [Published](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.2.0) | 2026-12-29 09:15 UTC | All four public installer hashes and five updater paths verified for 1.1.2 and 1.2.0 |

| Feature | Last verified live setting | Eligible / selected / offered / used | Next step |
|---|---|---|---|
| Live hints | Enabled at 100%, shadow off, pilot restriction removed | Two synthetic builds verified. Real client coverage unknown. | Observe connection failures, fallback, cleanup and resource use. |
| Faster saves | Enabled at 100% within live | Synthetic timing verified. Real client coverage unknown. | Observe commits, throttling, receipt errors and outstanding work. |
| Private format upgrades | Off including reviewer override | No new grants at cutover | Keep closed pending separate decision |
| Shared budgets | Off including reviewer override, admissions closed, shared writes paused | No active memberships at cutover | Preserve reviewer sign-in and existing private data. Reassess review access separately. |
| Protocol 1 HTTP retirement | Live | Zero unmigrated keys and budgets after drain | Preserve 426 on every deployment and keep recovery import closed. |
| Background conversion | Off | Unmeasured | Keep closed pending separate decision |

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

### 2026-12-28 21:45–21:58 UTC · Production server rollout · OBSERVE

Codex applied the owner-authorized compatibility change. The local production evidence directory is restricted and excluded from Git. Keep credentials, file keys, recovery points and customer counts there.

- Captured a protected recovery point on 0036. At 21:48–21:49 UTC applied 0037, 0038 and 0039 individually from the pinned source. Rechecked the full ledger and schema, identity and file references, receipt state, foreign keys, pending work, policy and a mixed-version edit after each migration. Existing registrations started without inferred confirmations.
- Before and after the switch no legacy account needed migration. Retained imported ciphertext and old key references. The deployed module matched the rehearsed bundle byte for byte. Checked active traffic, policy, binding names, storage destinations, recovery lifecycle and scheduled handler. The old sync root, key, budgets and reset paths returned 426. The other v1 account API and ordinary v2 sync remained available.
- Closed new format enrollment, conversion, imports, sharing, sponsorship, admissions, review overrides, live delivery, faster saves and feature telemetry. Preserved v2 setup, ordinary writes and sign-in. The reviewer override is now **off**. Store reviewers cannot exercise invitation or conversion through that override. Existing private reviewer files remain in place. No store or publication actions taken.
- The dedicated synthetic account used two isolated Rust clients on macOS. An older snapshot client and 1.2.0 exchanged edits before and after the switch. The older profile upgraded in place to 1.1.2 and exchanged edits both ways with 1.2.0. Both reported a completed sync for their exact build. Fresh sign-in and entitlement checks passed. Lost an accepted response on purpose, restarted and confirmed exactly one copy. An authenticated live request was denied, followed by a successful ordinary purchase on the other installation. Both profiles agreed on 30 exact transaction IDs, balance and imported-message history with no pending edits or format change.
- Six post-switch synthetic transfers. Five normal save-through-peer-verification timings were 3.24–3.59 seconds including test overhead. Interrupted recovery took 5.27 seconds. The sample is too small for a population p95. Initial traffic had no server errors. A signed-out bootstrap 401 and a disabled live GET 404 were deliberate probes. Storage metadata reconciled across live, trash and retained files. Independently checked byte lengths and SHA-256 of the current synthetic ciphertext and its eleven retained predecessors. No customer file contents fetched. Disaster restore and fallback were exercised in isolation only.
- **Next owner** — Codex on this Mac. Inspect `node reports/isolated-rollout-120/production/watch/follow.mjs status` from the repository root. Check at +15 minutes and +1 hour and review the full 24 hours, maintenance and final inventory after 2026-12-29 21:53:40 UTC. The local watch depends on connectivity and the Mac being awake. Record gaps explicitly. No automatic rollout, fallback, publication or change in permissions at the end of the watch.

### 2026-12-28 22:05 UTC · Production +15 minutes · HOLD

The first scheduled sample verified the same pinned deployment and closed controls, HTTP 426, intact references and receipts, and no staged or overdue work. The encrypted inventory had no missing files, size mismatches, unknown objects or conflicting deletions. Analytics through 22:04:12 UTC showed no 5xx responses or Worker errors. All six post-switch synthetic commits had HTTP 200 responses. The only v2 errors were the two deliberate probes above. No customer delivery rate can be inferred from those synthetic commits.

Codex is monitoring locally every 15 minutes with hourly follow-up. The first hourly maintenance signal after cutover and the rest of the observation window remain outstanding. Next scheduled review at 22:55 UTC includes the 22:50:40 checkpoint. The release and feature holds remain in effect.

### 2026-12-28 22:22 UTC · GitHub source reconciliation · HOLD

The owner authorized Codex to bring GitHub main forward from the client checkpoint to the deployed server source. This change preserves the Worker, Admin assets, migrations, and release tags. The policy label supplied at cutover is now explicit in the checked-in configuration. Keep every new feature and all releases held. The original observation window and the next scheduled review remain unchanged.

### 2026-12-29 09:13 UTC · Client distribution authorized

The owner directed Codex to rerun tests, build and submit desktop, then publish Android and iOS. This supersedes the client holds during observation. Verify draft 501403197 at the frozen revision, publish the desktop installers and confirm Microsoft submission before the two mobile actions. No Worker changes, additional feature access, new builds for mobile or further rollout steps are authorized. The 09:05 UTC sample showed all gates closed and no alerts. Complete observation on the original schedule and distinguish traffic before and after distribution.

### 2026-12-29 09:15–09:17 UTC · Desktop published

The local rerun passed 624 server tests, five snapshot tests, three additional migration interruption runs, 133 sync scenarios and ten mixed-version cases. Two test changes exercise registration before private-format eligibility and commit the pre-migration fixture in one transaction. The migration still simulates interruption and reopening. These corrections are local. The earlier Windows and Linux CI jobs have not been rerun.

The desktop frontend rebuilt from `d361dd79`. In the complete source tree 1,937 desktop tests passed, with the opt-in typing benchmark skipped. The initial incomplete test archive lacked the Rust workspace and mobile translation catalogs. No client source changed. Verified the existing signed build's ten file digests, four updater signatures, notarization, both Mac architectures, MSIX version and five Windows installation checks. Windows results came from the signed build's smoke artifact.

Codex published release 501403197 at 09:15:29 UTC. The [download publication](https://github.com/urbudget/urbudget/actions/runs/52489184587) succeeded. Windows, Mac, AppImage and Debian downloads matched the verified installer sizes and hashes in the public manifest. HEAD requests returned 200 for 1.1.2 and 204 for 1.2.0 for all five update paths including both Mac architectures. The Microsoft Store job started automatically. Check the existing submission before any retry. Do not announce Microsoft Store availability or update the advertised version until delivery is verified.

### 2026-12-29 09:19–09:22 UTC · Microsoft submitted, mobile released

Microsoft committed submission `1152921505702876508` at 09:19 UTC. The [read-only status check](https://github.com/urbudget/urbudget/actions/runs/52490126142) confirmed 1.2.0.0 uploaded and in PreProcessing, with no errors. The submission log contains the same `runFullTrust` approval warning as the published 1.1.2 package and a notice about the discontinued sales resource. Do not resubmit. The next Store check uses this exact ID and version. Wait for Published, latest submission and full availability before changing the advertised Store version. That change needs separate authorization.

At about 09:20 UTC Codex published the single approved full rollout in Google Play. The queue cleared and the latest production release was 1002000 (1.2.0) at 100%. Managed publishing remains enabled. Codex then released iOS 1.2.0 (24) in its 174 configured regions. App Store Connect reported Ready for Distribution. Console statuses do not prove availability on every device.

Eleven additional sync checks passed including interrupted encrypted conversion with retained trash and upgrades from the older snapshot client. The local rerun totaled 154 sync case executions, including repeat cases across different clients, and two diagnostic checks. Test corrections are recorded locally in `0dbe0d4c`. Restricted evidence is in `reports/ship-120/`.

The 09:20 UTC server sample showed no alerts and all server gates closed. It predates broad mobile uptake. Codex continues read-only observation through **2026-12-29 21:50:40 UTC** with the final readback after 21:53:40 UTC. Preserve the earlier sampling gaps in the final assessment. No further release, server deployment, access change or feature expansion is authorized.

### 2026-12-29 09:36–09:48 UTC · Live sync prepared locally

No production changes. The ordinary deployment configuration remains unchanged. The local infrastructure candidate registers `SyncLive` with tag `sync-live-v1`, sets policy label `live-infra-120` and keeps delivery, monitoring, fast saves, format upgrades and sharing closed. Its dry-run JavaScript matched the archived production bundle byte for byte using the same dependency layout. Compare the current deployment again before acting. See the [reproduction and rollback notes](operations.md#prepare-the-live-service-in-isolation).

The server type check, 624 server tests and three configuration checks passed. Local Rust processes with distinct SQLite stores tested one synthetic account against workerd. The 1.2.0 and 1.1.2 run passed 18 active, four shadow and four disabled checks. The 1.1.1 peer run passed 17 active checks. An offline edit survived withdrawing the pilot and restarting both client and Worker. A snapshot-only client passed two additional mixed-version cases. An initial test expected an upgraded budget while conversion was closed. The pilot now verifies that this budget stays local and another budget's purchase still arrives once. All 15 original live checks passed separately under the full-feature test policy.

With normal save timing, 12 isolated edits reached both peers in 2,139 ms median and 2,154 ms p95. Measured from the commit response, median was 85 ms and p95 was 96 ms. These are loopback engine measurements. The shadow and disabled trials simulated the host's 30-second HTTP timer. Real mobile suspension, network timing, lease renewal and hosted hibernation still need verification. No customer data was used for these trials. Local evidence is under `reports/live-prep-120/` including `verified/checksums.txt`, `final-*.log` and `early-live.log`.

Next owner decision follows the original observation deadline and final readback. Consider only the infrastructure registration with zero exposure first. A pilot, telemetry and active delivery each require a later decision.

### 2026-12-29 13:13 UTC · Production · Live sync rollout authorized

The owner instructed Codex to begin now, start a fresh observation window and extend live sync and faster saves to all users after production test accounts pass. Start with the infrastructure alone. Check the restricted synthetic account before opening delivery and verify delivery before opening faster saves. Keep HTTP fallback, schema, storage and unrelated policy unchanged. Stop expansion if any gate fails. After registration every recovery configuration must retain the live binding and class migration. A new 24-hour observation starts at the last policy change.

The previous observation is partial. Through 13:04 UTC it recorded 137 successful HTTP commits including the initial tests, no observed 5xx or Worker errors and four client disconnects on sync paths. The one-hour sample was late. Gaps between samples were 22:35–22:58 UTC on December 28, 08:06–09:00 UTC and 10:06–10:52 UTC on December 29. Later traffic summaries cannot reconstruct point-in-time database state. The hourly cleanup counters continued even when external reporting was rate limited. Restricted baseline evidence remains in `reports/isolated-rollout-120/production/watch/`.

Before the change Codex matched the live module and the pinned assets, checked the 0039 ledger, receipts, storage inventory and recovery bookmark and verified both isolated 1.1.2 and 1.2.0 profiles against the same synthetic budget. The new evidence directory is `reports/live-rollout-120/`. Do not repeat synthetic edits on resume.

### 2026-12-29 13:13–13:46 UTC · Production · Live delivery and faster saves enabled

Codex registered `SyncLive` on `61ef46b4` with zero exposure at 13:13 UTC. No D1 changes or static asset changes. The two test profiles exchanged ordinary HTTP edits in both directions. Restricted shadow `3449a387` delivered a signal without applying the edit until HTTP repair. Active pilot `1348d521` delivered in both directions, recovered a missed change over HTTP and delivered again after reconnect. The fast-save pilot on `6ce1b2db` passed. Codex restored ordinary save timing under the restriction on `cbba38f6`. Both clients renewed their 15-minute leases after idle and received the next edit once.

Under the owner's instruction to reach all users, Codex removed the temporary restriction at 13:39:18 UTC on `d3e96561` with live delivery at 100% and fast saves off. The first management read timed out. Two independent readbacks confirmed the actual policy before proceeding. At 13:43:35 UTC `85917927` opened faster saves at 100%. Both controls are offered to all compatible sync clients on their next settings refresh. There is no remaining pilot list. No automatic budget conversion or change to the writer was needed. The owner selected full exposure after synthetic checks instead of percentage cohorts.

Both public steps passed on a dedicated synthetic account with production HTTP and live connections relayed to two local Rust services running the qualified 1.1.2 and 1.2.0 engines. The verified edit set grew from 30 to 46 across all stages. Both profiles agreed on all IDs, balances, import markers and zero pending edits. The two public live-only transfers reached the peer in 5.80 and 5.82 seconds. With faster saves three transfers took 4.30–4.90 seconds with a median of 4.41 seconds. These measure service visibility on one connection. They cannot establish population latency, device uptake or battery impact. Physical mobile suspension and operating system background behavior were not measured in this deployment. During restricted changes two early flag checks disagreed while versions propagated and two connection attempts failed before edits. Fresh reads confirmed the expected settings before testing continued.

Verified the cloud configuration, module, policy, database ledger, recovery point, receipt and reference checks. The encrypted inventory reconciled again after the final transfers. The first new observation returned HTTP 426 for retired sync, no open stages and no integrity alerts. Locally, 624 Worker tests, type checking and four configuration tests passed. Two isolated 19-case checks with 1.1.1 and 1.1.2 peers passed, including pending edits during withdrawal of faster saves and then live delivery. The normal-save and fully disabled recovery configurations match the exercised deployments.

**Next operator** — Codex monitors read-only on this Mac. Run `node reports/live-rollout-120/watch/follow.mjs status`. Use `check` for a stale or incomplete observation and `follow` only if that observer stopped before its deadline. See the restricted `reports/live-rollout-120/README.md` for evidence and final readback instructions. The previous observer has stopped. Do not restart it. The owner must authorize any further rollout, deployment, publication or recovery action.

### Entry template

- UTC start, operator, environment, action, authorization reference and scope
- Client revisions, Worker before and after, migration range, recovery build and private evidence reference
- Feature, effective settings before, intended change and verified settings after
- UTC observation interval and comparison group, adoption counts including dormant and legacy readers
- Evaluated, eligible, selected, offered, attempted and completed counts, holds by reason
- Failure and retry rates, backlog and oldest age, receipt anomalies, p95 peer delivery, affected platforms and sample sizes
- Success, denial, crash recovery and rollback results, unresolved incidents or missing evidence
- Decision to hold, advance, contain or complete, reason, next owner, exact next action and earliest UTC review
