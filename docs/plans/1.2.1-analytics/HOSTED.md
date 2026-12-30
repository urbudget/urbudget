# Optional reporting service

**30 December 2026 · Opt-in reporting enabled for 1.2.1**

Both choices start off. The owner authorized activation after the checks below. The [public policy](https://urbudget.app/api/v1/reports/v1/policy) returned `collect: true` and `upload: true` on reporting Worker `9825adaa-c357-4a54-8909-ccf802cb8ec6`. A synthetic diagnostic was retried, deleted and retried again. No test report remained. The erasure log and applied checkpoint both reached 3.

The [notice](https://urbudget.app/privacy/) and [app notice](https://urbudget.app/privacy/app/#optional-reports) matched the checked-in pages. A separate static Worker, `urbudget-privacy` version `b40aeb5b-494b-4fe1-a2d9-1e1bf329a219`, serves `/privacy` and `/privacy/*`. Update that Worker for future edits until both routes return to the site. Verify both URLs before retiring it. The sync Worker and its monitoring were unchanged.

The Android and desktop builds used `REPORTING_RELEASE=1.2.1` and the local iOS archive used `URBUDGET_REPORTS=1`. See the [submission record](STATUS.md) before retrying any store work. The initial checks below describe the earlier paused configuration.

## Initial hosted checks

| Item | Verified state |
| --- | --- |
| Worker | `urbudget-reports` revision `adf7e556-1e7b-40ea-a198-b1fc4b8d87d6` |
| Code | [Separate entry point](../../../web/src/reporting-worker.ts) with no billing, budget, Sync, file or asset bindings. Bundled module SHA-256 `129fcdf209525acf66f2c85c21dbeb40dc9e3b948b0e3202e687422c79c5e5c0`. Worker observability, preview URLs and workers.dev disabled in the deployed configuration. |
| Public policy | [Check policy](https://urbudget.app/api/v1/reports/v1/policy) returned HTTP 200, no-store, both flags false. A valid synthetic daily submission returned 503 and its erasure returned 204. |
| Admin | [Optional reports](https://urbudget.app/api/v1/admin/insights) uses the existing Cloudflare Access application. This Worker's two secret lists both contain only the authorized email. Both anonymous HTML and JSON requests redirected to Access. Signed-in browser confirmation is pending. |
| Storage | `REPORT_DB` points to `urbudget-reports` and `REPORT_ERASURES` to `urbudget-report-erasures`. Their IDs were checked against the site and against each other. Zero summaries and two synthetic withdrawal records remained. The two deletion checkpoints both read 2. |
| Limits | Independent per-address allowances per minute for uploads (120), deletion (120) and policy (240). These limit bursts. Account quotas and cost still need monitoring. |
| Maintenance | Scheduled hourly at minute 37 UTC. The temporary test invoked cleanup directly. The schedule was registered. No timed production cleanup run was needed to execute the synthetic test. |

A one-time test handler ran on the new Worker before the site routes were attached. It accepted only a short-lived, authenticated trigger and generated its own synthetic data. It verified the paused policy, denial of anonymous access, invalid field rejection, upload pause, idempotent delivery, erasure, stale retry protection, consistent erasure checkpoints and cleanup. The deployed entry point contains no test handler. The temporary endpoint returned 404 afterward. The local trigger key was removed. Subsequent tests must use a separate disposable service so live deletion requests remain available.

The native loopback test used the real Rust service with a synthetic budget, local Worker runtime and two D1 stores. It exercised permission changes, durable save, replay, restart, upload and deletion. It also tested six platform and distribution combinations. Local tests exercised simulated restore, a failed write between deletion phases, a large backlog, a rolled-back ledger, signed admin tokens and small-group suppression. The live database was never rolled back. The final web run passed 648 tests. Optimized Rust checks with reporting enabled passed on the Mac and for ARM64 iOS and Android targets. These are compile checks. Signed app qualification is still separate.

## Operation and recovery

- Use the [reporting packager](../../../web/scripts/reporting-package.mjs) from an isolated private directory. Supply `reports-ids.json` with keys `summaries` and `erasures` obtained from the named D1 databases above. Verify both names and IDs before a deployment. The packager checks a dependency allowlist and writes `reports.json` and `reports.mjs`. Use the reporting config explicitly. Running the website deploy command targets a different service.
- The default package mode is `closed`. The `collect` mode allows opted-in local counting and pauses uploads. The `open` mode also permits uploads. Only change modes on explicit authorization. Recheck the returned policy and authenticated Admin view after any change. A client may keep a local collection lease for up to 24 hours. A closed policy clears unsent counts on receipt. Upload refusal takes effect at the server.
- During an incident, keep the forget route, deletion limiter, both stores and expiry available. Pause ingestion first. Keep the independent erasure log authoritative through a summary restore. Never restore the two stores together. If the log's integrity is in doubt, withhold dashboard access and intake until it can be verified. Never reset a cursor to make a discrepancy disappear.
- A withdrawal commits its reference to the independent log before the summary transaction removes matching rows, writes a retry fence and advances the cursor. Recovery replays up to 32 records per pass. Intake and aggregate queries wait on a backlog or a cursor ahead of the log. Check the summary cursor against the log head, verify cleanup and confirm a deleted synthetic record stays absent after redelivery before reopening. Retention is 90 days for usage and 30 days for diagnostics. Withdrawal references remain for about 100 days. Avoid restoring stale snapshots beyond this window.
- Avoid raw report exports or request-body logs. Inspect counts, response statuses and checkpoint totals. The dashboard intentionally lags real time and suppresses small groups. Use synthetic tests and policy for immediate readiness checks.

## Original checklist before activation

1. Review the [notice](../../../web/public/privacy/index.html) and [app copy](../../../web/public/privacy/app/index.html). Both remain local. Before enabling data collection, publish the approved notice, verify that opt-in is off by default on clean and upgraded installs, and review store declarations for the actual signed build. No store declarations changed during provisioning.
2. Review the new fields against [Apple App Privacy](https://developer.apple.com/app-store/app-privacy-details/), including Product Interaction, Performance Data and Other Diagnostic Data for analytics. Assess the rotating installation ID and linkage separately. For [Google Play Data safety](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en), check optional app interactions, diagnostics and app-level identifiers for analytics. For [Microsoft Store properties](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/enter-app-properties), recheck information collection and the public privacy URL. These are review notes for this change. Review the complete app when filing.
3. After authorization, the release workflows require the repository variable `REPORTING_RELEASE=1.2.1` and the matching `desktop-v1.2.1`, `android-v1.2.1` or `ios-v1.2.1` tag to include the capability. No variable or tag was set. For local signing pass `URBUDGET_REPORTS=1` explicitly to the release build, including the Xcode archive build setting. Verify the built controls before submitting. This setting never grants consent.
4. Review the [other release checks](STATUS.md) independently. Public activation is a separate decision from building an app with controls. The existing daily count and the live sync service are unchanged.
