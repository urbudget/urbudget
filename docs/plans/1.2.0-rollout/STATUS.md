# 1.2.0 release handoff

**HOLD · Local candidate frozen · No production access authorized**

Last verified 2026-12-28 UTC by Codex. No active operator. No live observation window is running. No push, release tag, store action, remote inventory or deployment was performed in this work. Production settings, adoption and store status are **unknown**. A target of 0% is a plan, never an observation.

**Next work when requested** — implement and test the [server eligibility checks and measurements](operations.md#required-server-work) locally. The first two regression cases are an older PC requesting a private upgrade and a 1.1.2 secondary installation present during first sharing. Keep the 1.2.0 client candidate fixed. Rehearse the new Worker before requesting a live inventory.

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
| Replacement Worker and recovery build | Pending. Record both immutable revisions and the supported schema before staging. |
| Client qualification | Mac, Android emulator and iPhone simulator. 108 local sync scenarios. Physical phone and Windows and Linux package verification remain separate. |
| Server qualification | 186 focused tests and five local behavior probes passed. The probes reproduced unsafe eligibility decisions. The proposed protections have not been tested. |
| Synthetic SQLite | 0021 through 0038 with 17 reopen checks. Active and trashed references, stable identities, old-style writes, receipts and a cleanup hold survived. Hosted D1, concurrent writes and R2 restoration remain open for this revision. |
| Tracking tool | Five [local checks](snapshot.test.mjs) passed with synthetic data, covering dormant registrations, offline copy integrity, complete Store weeks, missing data, reservations and staging. No customer measurements were collected. |

Local supporting evidence, if retained, is in `reports/qualify-120-android/qualification.md` and `reports/rollout-120-d361dd79/` under `combined.log`, `web/test/rollout-probes.test.ts`, `rehearsal.log` and `migrations.sha256`. These paths are ignored by Git. The [required cases](operations.md) describe what to reproduce if those files are missing. Never commit the reports directory.

## Milestones

| Step | State | Evidence needed to close |
|---|---|---|
| Freeze clients | Done locally | Record above. Any client change requires a new candidate and qualification. |
| Server safeguards and counters | Open | Revision, eligibility tests including races, cohort and delivery measurement checks |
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
| Private format upgrades | Unknown | Unmeasured | Build strict on-demand eligibility |
| Shared budgets | Unknown | Unmeasured | Check every participating installation and first key delivery |
| Background conversion | Unknown | Unmeasured | Keep closed pending separate decision |

## Decision record

Append a dated entry for each environment and feature. Leave missing data as **unknown**. Keep earlier decisions intact. Store sensitive operational records and small customer counts in restricted evidence. Reference them without publishing identities or secrets.

### 2026-12-28 · Local · HOLD

Codex verified the frozen client revision, migration exercise and mixed-version evidence. The existing server allows private conversion independently of the owner sharing percentage. First sharing succeeded with a secondary device lacking feature support. No live change was attempted. The next review is after local guard tests. No production action is scheduled.

### Entry template

- UTC start, operator, environment, action, authorization reference and scope
- Client revisions, Worker before and after, migration range, recovery build and private evidence reference
- Feature, effective settings before, intended change and verified settings after
- UTC observation interval and comparison group, adoption counts including dormant and legacy readers
- Evaluated, eligible, selected, offered, attempted and completed counts, holds by reason
- Failure and retry rates, backlog and oldest age, receipt anomalies, p95 peer delivery, affected platforms and sample sizes
- Success, denial, crash recovery and rollback results, unresolved incidents or missing evidence
- Decision to hold, advance, contain or complete, reason, next owner, exact next action and earliest UTC review
