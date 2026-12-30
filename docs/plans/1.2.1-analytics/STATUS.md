# UrBudget 1.2.1 local handoff

**30 December 2026 · Release and source push held until analytics is ready · Local work only**

The owner superseded the earlier automatic-release instruction and explicitly held both distribution and the main push. Do not push, tag, upload, submit, deploy, enable reporting or publish from this checkpoint. Reconfirm the next external step with the owner. Never resume a release from a previous draft setting or the end of a timer.

Local commits `10884a03` and `c998514a` include the five additional Opus changes and 1.2.1. Automatic approval review blocked the push before execution. The Apple version draft was prepared before the hold, with 16 localized notes and automatic release selected. The open page showed **Prepare for Submission** on final inspection. No 1.2.1 build was uploaded, submitted or published. No signing tags were created. Recheck the build number and release setting when authorized.

The new reports worked with synthetic local data. The release defaults hide the controls and bypass the service. The existing daily count is unchanged. Before the app builds, qualify ingestion, deletion after restore and pauses in isolation, verify the consent flow and disclosures, and address the separate service bindings and release setting listed below. Do not use the existing sync database for reports. Verify that the resulting signed clients actually expose the opt-in controls and remain usable with them off. An already packaged client with reporting excluded cannot gain that capability by changing a server flag.

Based on local main at `8369743d`. The working tree includes desktop, Android and iOS version 1.2.1. Android uses 1002001. Assign a fresh iOS build number at packaging. The starting revision already includes the Opus interface work and whole-unit currency entry changes. The local qualification below preceded store preparation. The existing monitor has its own handoff.

## What users get

- **Privacy & data** offers independent feature and diagnostic switches. Both begin off. The existing daily usage count stays separate. Turning everything off also disables that count. A prior opt-out suppresses the welcome invitation. New users can skip the inline choice. Existing users find the choices in Settings, with no interrupting prompt during recovery.
- People can inspect queued counts, decline, withdraw either permission, reset the reporting ID or delete reporting history. Reset keeps the current permissions. Deletion turns both new permissions off. Pending requests can be retried after reconnecting. The preview omits IDs and deletion credentials.
- **How Unassigned adds up** explains a credit returned to its category or a positive card balance when the selected month supports that explanation. The evidence is computed locally and skipped by serialization. There is no change to the accounting calculation, no automatic adjustment and no conclusion about the reviewer’s actual budget.
- **Sync** keeps the 1.2.0 file, journal and API formats. The local server accepts exactly 1.2.0 and 1.2.1 as candidates for sharing, subject to all existing eligibility checks. Private format readiness remains separate. No setting for sharing, conversion, live delivery or faster saves was changed.

## Upgrade, recovery and review findings

1. A single version equality check would exclude the patch from sharing. The local API and Admin now use the same explicit list. A missing, future or prerelease version fails eligibility. Proof stays specific to the actual version, platform, key generation and catalog epoch. A changed profile needs a new successful sync, including a change back to the previous version.
2. A released 1.2.0 client omits its profile on bootstrap. Clearing that existing profile broke mixed households in the first rehearsal. The server now preserves it when both headers are absent, still checking capability. 1.2.1 supplies the profile immediately. A 1.2.0 downgrade with the same capability becomes observable at the next profile-bearing request. A fresh confirmation can replace missing proof in the same timestamp interval.
3. Preloaded reports and planner calculations would inflate usage. Count screen activity from the clients and measure read latency separately. The shared service checks the durable result and ignores replayed, unchanged and review-only saves. Optional metrics can be lost on abrupt termination or saturation. They never gate the save or trigger its replay.
4. The independent SQLite document uses a transaction and schema version. An interrupted write rolls back. Unknown versions and broken reporting storage leave financial saves and reopens usable. A consent generation fences delayed local work. A per-process distribution check prevents a restored database alone from authorizing reporting. A new delivery request during an existing request schedules one follow-up pass.
5. Only closed UTC days upload. A missing reply retains the same bytes and batch ID. The server inserts once. A deletion creates a withdrawal record and erases the rows in the same database batch. A late retry cannot reinsert them during the withdrawal window. An in-flight request may finish after withdrawal. Reopening online is necessary for a queued deletion. Uninstalling before acknowledgment may lose the local credential.
6. Reporting depends on a collection lease of at most 24 hours and independent server intake controls. The first foreground visit after expiration is counted on renewal. Product IDs rotate after 90 days or withdrawal. Diagnostics use a different random identifier per daily report. Old credentials remain locally for deletion through retention, with outstanding requests kept until acknowledged.

## What Admin can measure

See the [allowed fields](../../../web/reporting/catalog.json), [service](../../../crates/urbudget-services/src/reporting/mod.rs), [classifier](../../../crates/urbudget-services/src/reporting/signals.rs), [delivery](../../../crates/urbudget-services/src/reporting/delivery.rs) and [queries](../../../web/src/reporting.ts). The reporting API is under `/api/v1/reports/v1`. A summary carries a stream, day, platform, distribution channel, version, random batch ID, reporting ID and positive integer counters capped at 255. No account, sync installation, financial fields or free text belong in the report. A feature name can still reveal which financial tools someone uses.

| Question | Current evidence | Limits |
| --- | --- | --- |
| Do new copies reach a first budget? | First observed setup, creation, manual save or import within seven days, exact day-seven return | Daily observations lose ordering within a day. Activity before opt-in or while collection is paused is unavailable. |
| What do people use again? | Weekly reporting IDs and use on two or more distinct days by platform, channel and version | One person may have several copies. A reset or rotation can split one copy. |
| What happens during imports? | Committed SMS, file, investment and SimpleFIN operations, bank connection, fetch and review, and explicit filing decisions | Automatic acceptance cannot establish accuracy. No SMS mode breakdown or unresolved denominator yet. |
| How does checkout perform? | Copies seeing an offer and starting checkout in the same week on or after that day | Purchases and renewals remain separate. |
| Are saves, sync and updates healthy? | Coarse save and query times, selected sync states, sharing and recovery failures, launch to foreground callback and desktop update stages | Startup measures a service callback. It cannot measure frame stalls or crashes. Version transitions require a previous reporting profile. 1.2.0 supplies no retrospective baseline. |

Results cover two complete UTC weeks with seven days for late arrivals. Activation cohorts receive another week to mature. Product groups require ten reporting IDs. Technical counts combine platforms and require ten reports, which can include multiple days from one device. A missing value may be suppressed or unobserved. Admin has no individual view. The additional reporting permission is required even for an existing administrator.

## Local evidence

Synthetic budgets and local databases only. Archive checksums were verified before the mixed runs. The three sync runs below use distinct local service processes and loopback Workers. Some scenarios overlap. They are separate exercises of the two directions and transport modes.

| Check | Outcome |
| --- | --- |
| Upgrade and mixed-version matrix | 10 passed, including 1.1.2, 1.2.1 and older fixtures, a killed import writer, pending savings, offline edits, device upgrades, and lost acknowledgments |
| 1.2.1 lead and 1.2.0 peer, live enabled locally | 41 passed, including shared household, member recovery, lost receipt, revocation, access changes and reconnects |
| 1.2.0 lead and 1.2.1 peer, HTTP only | 36 passed, including a prepared journal reopened by the other client and a later edit committed once |
| Rust library suites with feature writers | 1,971 passed across core, services, transport and both mobile adapters. Six opt-in tests omitted from the default invocation. Two reporting tests were separately run below. |
| Desktop | Production frontend build passed. 1,991 UI tests passed after the last Opus changes, one skipped. A subsequent focused run passed 41 checks including unprovisioned controls. Eight native Mac tests passed, including Store progress calculations. |
| Android | 1,044 debug JVM tests passed after the final changes. The JNI adapter and Rust engine passed an ARM64 Android target check with the NDK. The JVM run skipped native packaging. |
| Apple | Swift debug and release paths passed type checking against the simulator SDK, with existing warnings. The Rust adapter and engine passed the ARM64 iOS simulator target check. |
| Web and reporting | TypeScript and Admin syntax checks passed. 641 tests passed including a real Rust save through HTTP into the Worker with in-memory D1, followed by deletion of both reports. The synthetic memo was absent from the requests. |
| Version, localization and offline snapshot scripts | 18 passed. The three app versions agree. |

The activation fixture has 100 starts, 80 creations, 50 manual saves and 20 imports with 10 overlapping. Admin shows 60 activated copies and 12 day-seven returns. The separate checkout fixture has 30 participating copies, 20 offers and 12 checkout starts after an offer. A small group of nine is withheld.

### Edit timings

Local Mac debug test profile with optimized dependencies. The test alternates blocks with reporting off, on, on and off, excluding one warm-up from each. Each cell uses 24 measured saves. These runs include local counting, without network uploads. Other local builds were running. Treat variation as noise.

| Synthetic transactions | Off median / p95 | On median / p95 |
| --- | --- | --- |
| 2,000 | 66.5 / 90.7 ms | 64.6 / 85.3 ms |
| 50,000 | 910.5 / 995.8 ms | 871.8 / 957.6 ms |

No additional delay was evident in this sample. A release-mode device comparison, peak memory, stalled storage, network volume and frame timing remain open. The large debug workload takes close to a second per full edit and deserves a release-mode check before drawing conclusions.

### Reproduction

From the repository root with dependencies cached, these commands use only synthetic data. Loopback access is required for the network tests. The web integration test runs Cargo from the local workspace.

```sh
cargo test --manifest-path crates/Cargo.toml --offline --locked --workspace --features feature-release --lib
cargo test --manifest-path crates/Cargo.toml --offline --locked -p urbudget-services --features feature-release --lib measure_reporting_overhead -- --ignored --nocapture
(cd web && CARGO_NET_OFFLINE=true npm_config_offline=true REPORT_LOOPBACK=1 npm run check)
(cd desktop && npm run build && npm run test:ui -- --maxWorkers=3)
cargo test --manifest-path desktop/src-tauri/Cargo.toml --offline --locked --features feature-release --lib
node --test scripts/versions.test.mjs scripts/strings.test.mjs docs/plans/1.2.0-rollout/snapshot.test.mjs
```

For the mixed runs, use the isolated local harness in [sync-v2-checks](../../../web/scripts/sync-v2-checks.mjs) and [sync-v2-instances](../../../web/scripts/sync-v2-instances.mjs). Set `SYNC_QA_JOURNAL_PEER` to the other qualified reader. Reserve `SYNC_QA_PREVIOUS` for the older fixture that lacks the upload journal. Logs and invocation details are under the local ignored directory `reports/qa-121`.

## Release decision and remaining work

**Keep all work local until separately authorized.** The preceding seven design stages remain a roadmap. The first implementation covers the core pipeline and the measurements above. No public reporting endpoint, reporting database or approved store disclosure is assumed.

1. Review the separate 1.2.0 observation, release holds and live service outcome before any rollout decision. Verify server eligibility support before a public patch starts reporting 1.2.1. The proof safeguards remain independent of analytics.
2. Exercise signed upgrades and downgrades on actual Mac, Windows direct and Store, Linux, iPhone and both Fold screens. Verify permission wording, screen readers, RTL, restored copies, widgets, process death, low disk and background transitions. No native Windows or Linux execution or physical phone walkthrough was done in this pass.
3. Review the local [privacy notice](../../../web/public/privacy/index.html) and its generated app copy, store disclosures, backup exclusions and the sensitive feature list. Confirm no identifiers appear in hosted logs. Test a database restore followed by withdrawal replay before opening collection. Remove any signals that lack an approved purpose.
4. If authorized later, use a **separate** D1 database for [the schema](../../../web/reporting/schema.sql), with its own binding `REPORT_DB`, rate limiter `REPORT_LIMIT` and least-privilege email list `REPORT_ADMINS`. Confirm the physical database differs from the sync database. Verify cost and cleanup on an isolated service. At one new summary per stream per day, 1,000 copies using both daily would produce up to 2,000 new summaries per day in steady use, roughly 120,000 retained rows before indexes, retries, resets and withdrawal records. This is a sizing estimate.
5. Packaging requires explicit `URBUDGET_REPORTS=1`. The separate server switches are `REPORT_COLLECT` and `REPORT_UPLOAD`. No enablement was performed. Keeping upload off rejects new summaries. Turning collection off also stops the next lease renewal and clears unsent counts when the client receives that policy. Keep deletion, limits and expiry available throughout any pause. The local queue drops days older than seven on access and limits the stored document to 256 KiB. Server cleanup removes product data at 90 days and diagnostics at 30. Withdrawal references expire after roughly 100 days.
6. Follow-up measurements include time pending sync, frame stalls, platform crash dashboards, detailed SMS and assistant choices, role-specific funnels and longer retention cohorts. A future reader requires explicit version review on both the sync and reporting paths.
