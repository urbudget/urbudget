# UrBudget release scope

26 December 2026 · Desktop, Android and iOS · Local review

**1.1.1 is the compatibility release.** Withdraw the held 1.1.0 submissions. The approved release plan calls for automatic publication of 1.1.1 after review on iOS and Android. Prepare 1.2.0 separately and hold it for manual release.

This plan sets the product scope. [Releasing](../../RELEASING.md#compatibility-release-111) covers deployment and the [qualification record](../reviews/2026-12-26-compatibility-release.md) distinguishes what has been tested from what is still outstanding. No release, server deployment or feature activation follows automatically from these checks.

## What a user gets

The baseline is desktop 1.0.20, Android 1.0.11 and iOS 1.0.10 at `6353eee2`. The table describes ordinary personal budgets. Previews and restored newer files are covered below.

| Area | 1.1.1 compatibility patch | Following feature release |
| --- | --- | --- |
| Private sync | Ordinary purchases, edits, clearing, bank matching and reconciliation can move between the previous and updated apps. A durable queue protects offline saves and retries. Devices can update one at a time. | Continue compatible saves until the person chooses a feature that needs more. Upgrade just the affected budget, with an explanation and confirmation. |
| Setup and everyday use | Guided first budget, calendar and Plan Ahead, improved search and saved views, smoother month changes and navigation, large register and report improvements, and localization fixes. Mobile apps request a native review after the first qualifying manual transaction. The store controls whether it appears. | Keep those improvements. No second setup or bulk conversion. |
| Savings | Existing savings accounts, transactions and transfers still work. Opus’s report adds balances, monthly movement, account and date filters and CSV export. The assistant can report balances and changes. Interest and yield are unknown on these budgets. | Enable the redesigned account cards and pages, rates, accrual estimates, linked goals, recording or matching interest, earnings and yield. |
| Certificates and liquidity | No new term deposit or CD accounts, locked-cash actions or savings-plan edits on an ordinary budget. Existing cash savings do not become certificates. | On- or off-budget CDs, renewal, maturity, payouts, category links, accessible cash and liquidity warnings. Use the same reporting interface. |
| Budgeting | Existing categories, targets, ordinary account and loan details and compatible forecasts. Plan Ahead works independently of the new loan features. | Subcategories, saved payoff plans, allocated loan payments and history, reconciled-entry protection and richer clearing records. |
| Sharing | Private budgets only for new use. No new shared budgets, invitations or joins, even if the server later allows them. | Include the owner, editor and viewer experience in review. Enable invitations and new households separately after testing permissions, revocation, personal-library access and recovery. |
| Devices and updates | List and remove obsolete sync installations. Microsoft Store builds can show a verified newer-version notice and a direct Store link. Windows still controls installation. Older installed versions cannot show the new notice before their first update. | Keep device management and explain which devices need an update for the specific budget. |
| Live notifications | Ordinary automatic uploads and periodic foreground downloads. Desktop checks about every 30 seconds and on eligible focus changes. Live notifications and faster upload timing start off. | No dependency on either capability. Optional foreground notifications can be rolled out independently to compatible apps. |

The Microsoft Store notice requires confirmation that the package is actually available. Removing a device registration neither signs it out nor erases it. Do not suggest removing a real offline device to force an upgrade.

## Release order and acceptance

1. **Prepare the server separately.** Check the deployed revision and migration ledger before acting. If needed, install the encrypted-file retention bridge, drain earlier cleanup tasks, verify the recovery window and rehearse migrations through 0036 with continuous writes. Confirm old clients can still write, then verify the compatible Worker records an individual receipt for each new client save. The previous API can return successful reads while leaving uploads queued. Applying SQL alone does not change that.
2. **Freeze and qualify 1.1.1.** Use the compatibility build on every platform. Keep initial sync format enrollment, sharing, invitations, live notifications and faster save timing off. Keep file conversion disabled. Verify the release packages on an existing private budget and a new one. Test old to new and new to old, offline save, process death, loss of an accepted response, restart, then one more ordinary purchase. Check totals, IDs, order, pending work and import history. Exercise the new Savings report with a populated and an empty filter. Test a Microsoft Store update from an earlier package on Windows. A simulated Store response cannot prove installation.
3. **Distribute 1.1.1 after approval.** Publish only after compatible server checks and final package tests pass. Verify the new Windows listing before advertising the update. Keep unrelated server switches off. Monitor pending saves, retry age, crashes, recovery and old-client activity separately by platform.
4. **Review adoption before 1.2.0.** Suggested checkpoints are 95% of reported Windows Store installations, 95% of active sync installations, 90% of multi-device accounts with capable readers and 14 stable days with no unresolved data loss. These are review prompts. They cannot account for every offline device and never authorize a rollout.
5. **Qualify 1.2.0 against the compatibility promise below.** Test a first feature edit, cancel, retry, stale confirmation, recovery from backup and the return of an older device with an offline purchase. For sharing, test both sides of an invitation, wrong recipient, decline, expiry, cancel, viewer edit attempts, role changes during editing, removal while locked, recovery as a private copy, and personal budget creation. Require a working review path before store submission. Enable new households gradually with a separate decision.

## Before enabling new features

**An ordinary action must never strand the next purchase.** This is an acceptance condition for the next release. The separate 1.2.0 branch now has the following safeguards and open checks.

- [New budgets](../../crates/urbudget-core/src/format.rs) now start at schema 2 in both build modes. Copies and material that genuinely need a newer format retain their floor. Check first upload from setup, imports and fresh starts to a released peer on every platform.
- [Posting evidence](../../crates/urbudget-core/src/posting_facts.rs) now requires an existing schema of at least 4. Test ordinary clearing, scheduled entries, bank matching and reconciliation against the oldest supported app.
- [The library](../../crates/urbudget-core/src/budgets.rs) checks the last advertised policy at preview and commit. Per-budget mode requires confirmation even when all known devices are current. A missing, closed or paused policy blocks the first incompatible change to a synced private budget. Verify policy freshness before exposing this action offline. A cached approval cannot ensure the next upload will succeed.
- The present app menus use the **current** schema to decide which editors can open. Turning off the Rust compatibility feature alone would still hide first use on older files. Give all three apps and the assistant the same per-budget decision for whether an action is available now, needs confirmation, or is unavailable. Recheck the policy when saving. A refused action must leave the file and upload queue unchanged.

The intended server mode for private feature use is `budget`. Do not convert all budgets after an account reaches an adoption threshold. A first incompatible save requires a verified backup, a clear explanation of affected readers and a current server policy. If the policy is unavailable, defer the feature before committing a format change. Compatible private edits must remain usable. After a successful upgrade, an older app needs an update to use that budget. Other budgets continue to sync. Undo cannot downgrade a converted budget.

### Exceptions and recovery

- An app already holding unsent savings or CD changes from a preview is a separate case. Preserve that installation, backup and pending journal. 1.1.1 can read newer data, but a closed server policy cannot accept those richer changes. A previously queued edit can still hold later purchases behind it. Verify recovery through an authorized compatible path before treating this case as resolved.
- A newer backup restored as a separate local copy retains its format. A budget already at schema 5 can use the full redesigned UI. Never silently replace an older synced budget with it.
- Cross-device compatibility does not imply safe in-place downgrade. A previous executable can refuse an updated local journal even when the budget is schema 2. Keep a compatible writer and ship a corrective build. Never reset the queue to clear a warning.

## Independent live notification rollout

The socket tells a foreground device to check for changes. It carries no budget details. Normal authenticated sync still performs the download and checks receipts. Notifications cannot unblock an incompatible upload. No new app submission is planned solely for this switch on a capable build.

After the compatible Worker is stable, test the separate server binding, reconnects, phone suspension, battery and cost. First observe notifications without changing client scheduling, then compare a small active group with ordinary polling. Expand from 1% through 5%, 25% and 100% only on satisfactory results. Disable delivery if needed and retain the server registration. Faster save batching is a different experiment. See [enablement and rollback](../../web/SYNC_V2.md#enablement-and-rollback).

Activity history, changes since last visit, selective notifications, member spending reports and account-level permissions are outside these two releases.

## Store sequencing for 1.2.0

Keep the app builds in compatibility mode until the first-use controls and upgrade tests above pass. The feature test client uses separate build settings. Do not tag a compatibility binary as the feature release.

- On iOS, wait until [1.1.1 is Ready for Distribution](https://developer.apple.com/help/app-store-connect/update-your-app/create-a-new-version). Select manual release on the new version and verify it before submission.
- On Android, [complete the 1.1.1 production rollout](https://support.google.com/googleplay/android-developer/answer/9859348?hl=en). Check for unrelated changes and [enable managed publishing](https://support.google.com/googleplay/android-developer/answer/9859654?hl=en) before sending 1.2.0 for review.
- Verify actual reviewer access to the approved feature scope. Keep server rollout, first invitations, file conversion and publication under separate decisions.
