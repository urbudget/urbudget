# UrBudget 1.2.1 — Measurement guide

**Proposal only.** Use with the [deferred implementation plan](README.md). The questions below define what would be useful to learn. No new collection is active under this plan.

## First decisions to support

1. Where do new installations stop before the first successful transaction or import?
2. Does an upgrade leave ordinary editing and sync healthy, especially on Windows PCs waiting for a Store update?
3. Which features have a discovery problem, which fail during use, and which earn repeat use?

For the first review, produce one activation funnel, one release comparison and one feature report from invented data. Have someone reproduce the numbers by hand before building more charts.

## Reading the numbers

- **Counting unit.** Product analytics counts participating installations. An installation can be shared, and a person can have several. Reinstalling or resetting an identity can start a new observation period. Technical diagnostics count operations or sessions. Use existing billing reports for paid accounts.
- **Population.** Show platform, channel, version, reporting window and denominator on every card. Separate new installations, upgrades, restores and unknown histories. Flag partial windows and late delivery. Keep QA, preview and reviewer fixtures out of public totals without sending an account ID.
- **Coverage.** Show reporting volume and compare broad trends with existing usage counts where the populations overlap. An exact consent rate is unknown when declines are never reported. Do not send a refusal event, divide unlike populations, or extrapolate to the whole user base.
- **Eligibility.** Count discovery only when a feature is available on that platform and the entry point was actually visible. Record a separately approved coarse reason for an unavailable action. A disabled feature has no adoption denominator. Show **Unavailable**, **Insufficient data**, **Still collecting** and a measured zero distinctly.
- **Observation.** Start the clock at the first eligible, consented observation. Do not reconstruct events from existing budgets or backfill earlier activity. Use UTC days, a documented first-open cohort and a seven-day delivery allowance. Distinguish a missing completion from a known cancellation or failure.

## Admin views and definitions

| View | Measure | Decision or limitation |
| --- | --- | --- |
| Overview and acquisition | Existing first opens, daily and weekly active copies, downloads and channel trends. Show the last successful refresh for each source. | Compare distribution health. A delayed store report should never appear as a drop to zero. |
| Activation | Among fresh installations observed before setup, report setup started, first budget created, first durable manual save or committed import, and a return on another day. Measure first success within seven days. Split manual entry and import paths. | Locate the largest drop. Separate demo data, incoming sync and restored budgets. Timing starts at the first observed step. |
| Retention | For each eligible first-use cohort, divide installations active on UTC day 1, 7, 14, 30 or 90 by observed starters whose return window and delivery allowance have elapsed. | Store coarse cohort totals early and derive return milestones locally so day 90 does not require older linked history. Label the result observed retention. |
| Engagement | Of the distinct installations shown a feature that week, how many used it successfully at least once? Of those, how many used it on two or more days? Include Plan Ahead, Tap to Assign, Reports, savings goals and term deposits where available. | Low discovery suggests placement work. High starts with low completion suggests workflow friction. Compare repeat use over an appropriate period for monthly tasks. |
| Imports | For SimpleFIN, measure setup started, connected, first successful fetch, review and committed import. For file imports and SMS, start at the appropriate entry step. Show empty results, duplicate skips and failures separately. | A successful fetch with no new transactions is a valid result. Never send a bank, sender, merchant or category. |
| Categorization and assistant | Measure suggestions shown, explicitly accepted, changed before save, rejected or left unresolved. Split eligible SMS observations by local and assisted mode. For assistant proposals, distinguish display, approval and successful application. | A correction rate needs a reviewed denominator. Unchanged suggestions and unattended imports cannot establish accuracy. Keep accuracy testing separate. |
| Reliability and performance | Show cold launches, time to a usable screen, navigation and scrolling stalls, save latency and standardized failure counts per attempted operation. Derive approximate percentiles from merged duration histograms. | Compare matching platforms, channels and workloads. Display the count behind each percentile. Use store crash reports independently. |
| Updates and sync | On supported channels measure update offered, download started, ready, restart on target version and first successful sync. Measure pending age in ranges and outcomes of retry or recovery. | Separate downloading from waiting for restart. A durable local save and a confirmed sync are separate outcomes. Never infer failure from a closed app alone. |
| Sharing | Owner invitation attempts and successful creation, recipient open and acceptance, first usable shared budget, and first successful editor change. Measure role-specific permission failures and recovery-copy outcomes. | Keep the two sides as separate funnels. Do not correlate people via invitations, households or budgets. Viewers have no expected edit. |
| Revenue | Participating installations that open a checkout divided by those shown an eligible offer. Place verified purchases, renewals and cancellations from existing subscription reports alongside this. | Avoid attributing an individual subscription to a feature. Keep revenue totals independent of optional analytics. |
| Releases | Compare complete equivalent windows by platform, distribution channel, version and fresh versus upgraded installation. Include counts, lag, missing data and changes in eligibility or sampling. | Build the first product baseline in 1.2.1. Compare to 1.2.0 only where equivalent measurements already exist. Correlation alone cannot prove a redesign caused a change. |

## Worked acceptance cases

All quantities here are synthetic.

| Scenario | Expected result |
| --- | --- |
| 100 mature, consenting new installations start setup. 80 create a budget. 50 save manually and 20 import. Ten do both. | 60 distinct activations, 60% of starters and 75% of budget creators. Count the first success once. |
| 50 installations are old enough for the day-seven check. Another 30 are still waiting. Twelve of the 50 return on day seven. | Observed day-seven retention is 24%. Show the 30 immature observations separately. |
| 100 suggestions are shown. 60 are explicitly accepted, 15 changed and 25 left unresolved. | The reviewed correction rate is 15 of 75, or 20%. Show the unresolved count and avoid claiming 80% accuracy. |
| A Fold changes displays twice while the same screen remains open. A purchase is saved offline, retried twice and acknowledged once. | One exposure and one durable save. Count retries and final confirmation separately. Replaying the report adds no second save. |
| The Microsoft Store finishes downloading, the user closes the computer and reopens the updated app the next day. | Show ready until the target version launches. Credit the upgrade then. Confirm sync separately if enabled. |
| A viewer opens a shared budget. Sharing is disabled for another installation. A third declines analytics. | No missing viewer edit, no failed invitation attributed to the disabled installation and no new analytics report from the declining installation. |
| A user withdraws permission offline while a batch awaits acknowledgement. A delayed acknowledgement arrives after restart. | No re-enqueue, resurrection of deleted history or change to financial data. The other permission remains independent. |

## Stage 1 sign-off

For each proposed signal, record the decision it supports, its owner, collection permission, supported platforms, trigger, unit, deduplication rule, retention, exclusions, payload example and rejected examples. Drop any signal without a decision. Keep experiments, automatic targeting and individual activity browsing outside the initial release.
