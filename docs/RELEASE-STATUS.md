# Release status

For 1.2.0, start with the **[operator handoff and decision log](plans/1.2.0-rollout/STATUS.md)**.
It records the frozen revision, next action, release holds and verification gaps.
Use the [rollout plan](plans/1.2.0-rollout/README.md) for measurements and decisions.
The older platform observations below describe their dated checks. Verify current store and
server state under the appropriate authorization before relying on them.

Reviewed 12 December 2026. Update this page after a release or a verified account milestone:
replace the platform's cell, don't add to it. Earlier entries are in this page's Git history
(`git log -p docs/RELEASE-STATUS.md`), and each desktop release's runs are linked from its
[GitHub release](https://github.com/urbudget/urbudget/releases); how to release is in
[RELEASING.md](../RELEASING.md).

| Platform | Status |
| --- | --- |
| Desktop | Published [desktop-v1.0.20](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.20) on 11 December 2026 from `6353eee` (#105): fourteen languages (chosen in Settings › General › Language), a due day for monthly targets (Request 3), a Forecast that starts from the budget's plan (Request 4), and Spending over time's Lowest month counting only finished months. App validation, Native Android, Native iOS and Sync protocol validation passed on `6353eee`. The [release run](https://github.com/urbudget/urbudget/actions/runs/48878969563) passed in full: the Windows, universal macOS and Linux builds and the installed-Windows smoke check. [Publication](https://github.com/urbudget/urbudget/actions/runs/48881165917) passed. |
| Website | The [desktop 1.0.20 publication](https://github.com/urbudget/urbudget/actions/runs/48881165917) updated the downloads and signed update feeds on 11 December 2026. The site has run this repository's `web/` since 22 October 2026: the apps are free, and Sync is the only paid part, at $3 a month. Sync v2 has been on since 22 November 2026, and sync without a passphrase (migrations 0017 to 0019) since 25 November; [SYNC_V2.md](../web/SYNC_V2.md) has its switches. |
| Microsoft Store | Desktop **1.0.20 is published**: the [submission run](https://github.com/urbudget/urbudget/actions/runs/48881165857) created submission `1152921505702682688` on 11 December 2026, and at 22:33 UTC the same day a [Microsoft Store status](https://github.com/urbudget/urbudget/actions/runs/48890103575) run found it Published, the last published submission, fully rolled out and available, with package `1.0.20.0`, no pending submission and no errors. Until a submission is published the [Microsoft Store](https://apps.microsoft.com/detail/9PMQMBZJG06R) has the previous version. |
| Android | **Production: 1.0.11 sent for review.** Version **1.0.11** (version code 1000011), from the [Android release run](https://github.com/urbudget/urbudget/actions/runs/48881883471) for `android-v1.0.11` at `6353eee`, was uploaded through Play Console on 12 December 2026 (SHA-256 `05a28f6004e34325844fce5113356ae757be861f624e440d806862d7ebc4cb2f`) and sent to Google's review for Production as a full rollout in all targeted countries, with release notes in 17 languages. Native Android passed on `6353eee`. It brings the app's fourteen languages (#105). The same submission carries 19 store listing changes: the English name "UrBudget: Envelope Budget" with new short and full descriptions, and 16 added listing languages. 1.0.10 has been public in Production since 10 December 2026. Managed publishing is off, so a version goes public as soon as Google approves it. See [the Play listing notes](play-listing/README.md). |
| iOS | Version **`1.0.10`** (build 18, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/48878969200) for `ios-v1.0.10` at `6353eee`) was submitted to App Review on 12 December 2026 and is set to **release manually** once approved. It brings the app's fourteen languages (#105). The App Store page now has 16 localizations (English (U.S.), Arabic, Spanish (Mexico), Spanish (Spain), German, French, French (Canada), Portuguese (Brazil), Japanese, Korean, Italian, Turkish, Polish, Russian, and Traditional and Simplified Chinese), the English name "UrBudget: Envelope Budget" with the subtitle "Zero-Based Expense & Money App", the privacy policy link in every language, and each language's own screenshots from `scripts/screenshots`. Every localization's description needs the links to Apple's standard EULA and the app privacy policy that auto-renewable subscriptions require. The public App Store lookup gave 1.0.9, released 7 December 2026. It's not on the Mac App Store, by choice: Mac users get the desktop app. |

## Open from earlier releases

- Sync v2 went on without a staging rehearsal of restore and rollback, production monitoring, or
  the physical-device checks (process termination, protected data, changing connectivity,
  background expiry, the largest budgets) from
  [the blocker review](reviews/2026-10-29-sync-v2-release-blockers.md#remaining-work-and-release-gates).
- When Linux shipped (desktop 1.0.13, 17 November 2026) it had been run only in containers, never
  on a real Linux desktop: the keyring's unlock prompt, KWallet and KeePassXC, the `.deb` update's
  password prompt and a real graphics driver were untried. There is no arm64 Linux build.

## Notes

The owner's private Play checklist covers the remaining account, product, review-access and real-purchase testing steps. The [mobile guide](MOBILE.md) covers the build procedure and platform limits.

These are separate actions:
- publishing a desktop release,
- uploading a mobile bundle,
- deploying the website,
- pushing source to `main`.

A source push alone doesn't update installed desktop apps.
