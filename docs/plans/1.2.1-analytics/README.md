# UrBudget 1.2.1 — Product analytics and diagnostics

**Proposed on 28 December 2026 · Deferred · No implementation started**

The goal is to learn where people get stuck, which features they return to and whether an update makes the app easier to use. Keep budgets private and fully usable offline. The [measurement guide](measurements.md) defines the questions, denominators and evidence for each decision.

## When to start

Read the [1.2.0 handoff](../1.2.0-rollout/STATUS.md) and [rollout plan](../1.2.0-rollout/README.md) first. Leave the observation process, feature settings, app releases and production services alone. This document authorizes no implementation or deployment.

Start only after the owner confirms 1.2.0 has been successfully managed and asks to proceed. Record the following evidence at that point.

- The full production observation window has been reviewed, including missing samples, scheduled cleanup, encrypted file checks, mixed-version sync and any incidents.
- The operator has recorded the actual release and upgrade outcome for each channel, including Microsoft Store delivery. Any remaining holds are intentional and documented. A stability or data-loss issue takes priority over analytics.
- The owner has reviewed the first questions to answer against actual 1.2.0 feedback. A deliberately disabled feature can stay disabled. An elapsed timer alone never starts 1.2.1.

Freeze a fresh baseline from the verified release and server revisions when work begins. Record client tags, server revision, effective policy, active distributions, affected users' reports in aggregate, and open issues. Keep the frozen 1.2.0 builds reproducible.

## What already exists

| Existing system | What it can establish | Boundary to preserve |
| --- | --- | --- |
| [Rust usage counts](../../../crates/urbudget-services/src/usage.rs) and [usage endpoint](../../../web/src/usage.ts) | First opens, daily, weekly and monthly active copies, platform, version, channel and first-open week | Existing reports have no installation ID. Maintain their payload and older-client support. Never join these counts to individual histories. |
| [Admin](../../../web/public/admin/admin.js) and [distribution reports](../../../web/src/channels.ts) | Store totals, installs, broad retention and subscription activity | Different populations. A download, an installation and a paying account are different units. |
| [Sync readiness](../../../web/src/sync-v2/dashboard.ts) and [optional rollout observations](../../../web/src/sync-v2/monitor.ts) | Device compatibility, eligibility and delivery of a rollout | Preserve the existing short retention and access controls. Do not use account or sync installation IDs for product analytics. |
| [App privacy notice](../../../web/public/privacy/app/index.html) and [existing follow-ups](../../FOLLOW-UPS.md) | Current commitments and known counting limitations | Review defaults, duplicate starts, offline cohorts, abuse controls and provider permissions before expanding collection. |

When implementation starts, trace the current boundaries in the [desktop reporting hook](../../../desktop/src/usage.ts), [Android usage adapter](../../../android/app/src/main/java/app/urbudget/nativeapp/UsageCounts.kt), [iOS app lifecycle](../../../ios/UrBudget/App/UrBudgetApp.swift) and [shared service runtime](../../../crates/urbudget-services/src/runtime.rs). Keep the legacy reporting calls compatible. Give new metrics a separate, versioned contract so an upgrade or downgrade cannot silently change the meaning of an existing choice.

## Proposed experience

Keep **Count this copy as in use** as a separate, narrowly described control. Audit its existing default and disclosures before shipping. Prior participation never grants either new permission.

Offer two independent, optional choices, initially off. Use one short, localized screen with a visible **No thanks** action. For new installations, place it after the welcome screen and before the first measured step. For upgrades, show it once at a natural pause, after any pending recovery. Never interrupt a transaction, unlock, sync repair, import, or rating request.

| Choice | Suggested explanation |
| --- | --- |
| **Share feature usage** | Help us see which features people use and where setup gets difficult. A random ID lets us count repeat use on this installation. |
| **Share technical diagnostics** | Help us spot slow screens, failed saves and sync problems. Send performance ranges and error codes. |

Show a sample report and explain retention. Make skipping, declining and changing either setting equally easy. Preserve prior opt-outs and avoid repeatedly asking. A person who previously opted out of counting can discover the new options in Settings without an unsolicited prompt. Include **Turn off all optional reporting**, **View queued reports**, **Reset analytics identity** and **Delete analytics history** in Privacy & data. Explain what has been aggregated and what can still be deleted. The app, support, paid features and sync work with every optional choice off.

## Architecture and data boundaries

Use the shared Rust services layer for validation, consent enforcement and local delivery. Native screens supply visibility and interaction signals. The engine supplies successful operations after durable saves. Use one source for each outcome to avoid counting the same action from both layers.

1. **Collect only defined signals.** Approve each metric's purpose, owner, allowed values, unit, retention and test before adding it. Use a versioned, closed catalogue with typed enums, capped counters and duration ranges. Reject unknown fields, unrestricted strings, invalid combinations and excessive payloads on both ends. Keep analytics out of accounting rules and the sync journal.
2. **Summarize locally.** Derive daily feature use, ordered milestones and duration buckets on the device. Send the minimum summary needed for a decision. Keep precise event order and timing local. Never capture every tap, replay sessions or expose an individual activity timeline in Admin.
3. **Separate identities.** Generate a random product analytics ID only after opt-in. Scope it to that installation and permission period. Label linked data pseudonymous. Keep diagnostics independent, with short-lived delivery IDs and no product ID. Use a separate deletion credential for each stream. Exclude identity, queue and credentials from budget exports, sync, device transfers and backups where supported. Test cloned installations and shared devices. Do not claim to count unique people.
4. **Bound delivery.** Use a separate local queue with proposed limits of seven days and 256 KiB per stream. Drop samples under pressure and expire the oldest first. Never wait for network or analytics storage in a save, startup or render path. Flush in batches on ordinary foreground opportunities with bounded retries. Keep the original UTC observation day across offline delivery. Freeze each batch before sending and reuse its opaque ID until acknowledged. Deduplicate atomically with ingestion. A crash may lose a metric. Retrying that metric must never replay or undo a budget edit.
5. **Isolate ingestion.** Use a first-party endpoint, separate database, restricted credentials and independent quotas. Send no account cookies, authorization headers from sync, or store purchase tokens. Keep request bodies, identifiers and sensitive headers out of logs. Review infrastructure metadata and rate limiting. Aggregate daily for Admin under separate read permissions. Analytics must never grant access, determine eligibility, trigger billing or block publication.
6. **Honor withdrawal immediately.** Stop collection, invalidate the consent generation, cancel active uploads where possible and purge unsent data. Persist a minimal deletion request offline if the user asks to delete or reset. An old retry must not recreate deleted records. Confirm deletion before reporting success. Verify pending deletions, restored backups and expiry even when new intake is disabled. Explain the limits of deletion after uninstall or credential loss.

**Proposed retention.** Keep linked product summaries up to 90 days from observation, diagnostic summaries up to 30 days and deduplication receipts only through the retry window plus a safety margin. Retain broad, non-identifying trend totals for up to 12 months. Apply expiry to backups and restored copies. Document the recovery window and deletion behavior before collecting anything. Suppress small groups and prevent filters or exports from reconstructing them. Begin with a proposed minimum of ten distinct consenting installations for segmented product results. Where diagnostics cannot establish distinct installations, use a separate disclosure review and broad totals only.

**Never collect** balances, amounts, transaction details, category or payee names, budget or account identifiers, contact information, bank names or credentials, card details, SMS contents or senders, assistant prompts or replies, files, screenshots, clipboard data, raw logs, unfiltered exception text, precise locations, advertising IDs or device fingerprints. Treat even a feature name as potentially revealing. Review signals involving banking, debt, sharing and AI individually.

## Implementation sequence

Each stage ends with evidence recorded in the handoff. The first working example should follow one transaction from a successful local save through a synthetic report to an aggregate in Admin.

| Stage | Work | Evidence required to close |
| --- | --- | --- |
| 1. Measurement and privacy review | Confirm the [metric definitions](measurements.md), supported surfaces, first-party design, retention, threat model and disclosure changes. Document the specific reason for any persistent identifier. | Reviewed data inventory, sample payloads and rejection cases. Resolve whether local cohort calculations suffice for each metric. Identify the 1.2.0 baseline that actually exists. |
| 2. Shared collection and controls | Implement the typed Rust service, local consent state, bounded queues, deletion credentials and independent product and diagnostic settings across platforms. | Offline, upgrade, downgrade, consent matrix, interruption and duplicate-process tests pass. No report before permission. |
| 3. Isolated ingestion | Build the new endpoint, migrations, deduplication, deletion, expiry, usage limits, aggregate queries and independent emergency switches. | A synthetic replay, interrupted migration, restore, stale client, overload and endpoint outage leave existing usage counts and sync intact. Verify projected write cost. |
| 4. Product measurements | Wire setup, meaningful saves, feature discovery and repeat use, subscription steps, imports, assistant outcomes and sharing on supported clients. | Each scenario matches expected totals across platforms. Locked features, unsupported devices, automated imports and test traffic are explicitly distinguished. |
| 5. Diagnostics | Add responsiveness, startup, saves, update stages, sync delay, recovery and coarse failure reasons. Use available platform crash and hang reports separately. | Before-and-after performance evidence on reference workloads. Network capture confirms no raw payloads. Distinguish app termination from a confirmed crash. |
| 6. Admin | Extend the existing dashboard with the views in the measurement guide, data freshness, population labels, suppression and comparisons across versions. | Hand-counted synthetic fixtures reproduce every chart, including missing reports, partial weeks, outages and small groups. No per-installation drill-down. |
| 7. Qualification and release review | Localize consent and controls, review notices and store declarations, run the matrix below, rehearse disabling intake and verify deletion. | Written go/no-go decision with unresolved gaps, cost, release scope and owner approval. Separate approval for production changes. |

## Qualification and release

| Area | Required checks |
| --- | --- |
| Upgrades and compatibility | Fresh install, 1.2.0 upgrade with each existing preference, an older supported upgrade, reinstall, restore and downgrade. Mix client versions on the same sync account. Keep the budget schema, files and sync protocol unchanged. |
| Desktop | macOS, Windows direct, Microsoft Store and Linux. Check multiple windows, simultaneous processes, offline relaunch, update download, restart and first sync on the new version. |
| Mobile | Android, both Fold displays, iPhone and simulators. Check rotation, background suspension, process death, widget and shortcut saves, accessibility and right-to-left layouts. Verify supported distribution channels and exclude QA traffic from production. |
| Reliability | Interrupt before enqueue, after persistence, after server commit before acknowledgement and during withdrawal. Include full disk, locked storage, time changes, malformed reports, long offline periods and retry storms. Verify balances, edit IDs and receipts independently. |
| Privacy | Exercise all combinations of the three controls. Seed unique synthetic financial strings and inspect queues, requests, logs, dashboards, exports, deletion and restored backups. Fail on a leaked value, an unapproved field or a new report without permission. |
| Performance | Compare disabled and enabled clients with the same release build settings, small and 50,000-transaction budgets, slow storage and unavailable ingestion. Record repeated p50 and p95 results, peak memory, disk and network usage. Set tolerances from baseline before testing. No analytics network wait on a user action. |

Review [Apple's privacy guidance](https://developer.apple.com/app-store/app-privacy-details/), [App Review guidelines](https://developer.apple.com/app-store/review/guidelines/), [Google Play Data safety](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en), Microsoft Store disclosures and the website notices against actual captured traffic. Recheck the applicable rules when work resumes. Include a plain-language release note and a working support and deletion path.

Start with local synthetic traffic, then an isolated test service and consenting testers. Review data quality and overhead before any wider distribution. Keep independent controls for new collection and upload, with bounded expiry of cached enablement. Preserve deletion and expiry jobs during a pause. Stop expansion for any privacy violation, unexpected linkage, material app slowdown, sync regression or unreliable totals. Fix forward or disable analytics independently. Never roll back budget data to repair metrics.

## Handoff for the next operator

All seven stages are pending. When authorized to begin, add a dated decision log here with the 1.2.0 outcome, scope, owner, revisions, decisions on consent and identifiers, thresholds, completed stages, tests, unresolved risks and next action. Keep real reports and credentials outside Git. The first deliverable is a reviewed measurement catalogue and sample reports using invented data.
