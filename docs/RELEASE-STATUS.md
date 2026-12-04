# Release status

Reviewed 1 December 2026 for desktop, the website, the Microsoft Store, Android and iOS; 22 November 2026 for sync v2, apart from the dated note on following a move. Update this page after a release or a verified account milestone.

| Platform | Status |
| --- | --- |
| Desktop | Published [desktop-v1.0.18](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.18) on 1 December 2026 from `fc9f6da`: the smoother pages (#80: one way to load every page, opening on what it last showed and updating in place, steady month steps on Budget and period steps on Reports, fewer things popping in and out). App validation, Native Android, Native iOS and Sync protocol validation passed on `fc9f6da` before it was tagged. The [release run](https://github.com/urbudget/urbudget/actions/runs/46551478084) passed in full: the Windows, universal macOS and Linux builds and the installed-Windows smoke check. Nothing in the updater changed (only the update chip's width while it downloads), so the two-version checks weren't run. [Publication](https://github.com/urbudget/urbudget/actions/runs/46554077255) put the installers on urbudget.app and offers 1.0.18 as an update: the Windows, macOS, AppImage and `.deb` download links lead to the 1.0.18 installers, a 1.0.17 copy on Windows, macOS and either Linux package is offered 1.0.18 with its notes, and a 1.0.18 copy gets HTTP 204. Before that: Published [desktop-v1.0.17](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.17) on 30 November 2026 from `1efe2e2`: the reports redesign (the period on the page, the strip of months, every category on one ring, a single month's average a day) and money borrowed from a broker counted as a debt (#78), and the sync fixes: investment values from both devices, recovery codes kept through a dropped answer, conflicts in the conflicted budget's currency (#79). App validation, Native Android, Native iOS and Sync protocol validation passed on `1efe2e2` before it was tagged. The [release run](https://github.com/urbudget/urbudget/actions/runs/46439088786) passed in full: the Windows, universal macOS and Linux builds and the installed-Windows smoke check. Nothing in the updater changed, so the two-version checks weren't run. [Publication](https://github.com/urbudget/urbudget/actions/runs/46441704224) put the installers on urbudget.app and offers 1.0.17 as an update: the Windows, macOS and Linux download links lead to the 1.0.17 installers, a 1.0.16 copy is offered 1.0.17 with its notes, and a 1.0.17 copy gets HTTP 204. Before that: published [desktop-v1.0.16](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.16) on 26 November 2026 from `381e67b`: a computer that followed its account's move to the new sync, made on another device, turns its sync on instead of showing every budget as "Sync paused" with nothing to resume it (#72). The [release run](https://github.com/urbudget/urbudget/actions/runs/45704488744) passed in full: updater regressions, the Windows, universal macOS and Linux builds and the installed-Windows smoke check. Nothing in the updater changed, so the two-version checks weren't run. [Publication](https://github.com/urbudget/urbudget/actions/runs/45707633890) put the installers on urbudget.app and offers 1.0.16 as an update. Before that: published [desktop-v1.0.15](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.15) on 25 November 2026 from `7caa738`: sync without a passphrase (adding devices by code, a recovery code, the list of devices, a simpler Account & sync, every budget syncing; #61, #62), the setup walkthrough and category templates, the assistant's new abilities (#63) and the Mac title bar. The [release run](https://github.com/urbudget/urbudget/actions/runs/45519913416)'s updater regressions and Windows, universal macOS and Linux builds passed. Its installed-Windows smoke check failed only because it still looked for the old first-run choices; with that fixed (#65), the [smoke re-run](https://github.com/urbudget/urbudget/actions/runs/45525917950) on the same installer (SHA-256 `4168c9af52d3949144a615c5dfb2c059c4ab3ee967e25e3c8a2ea5033b8e99eb`) passed its 5 checks. Nothing in the updater changed, so the two-version checks weren't run. [Publication](https://github.com/urbudget/urbudget/actions/runs/45526078042) put the installers on urbudget.app and offers 1.0.15 as an update. Before that: published [desktop-v1.0.14](https://github.com/urbudget/urbudget/releases/tag/desktop-v1.0.14) on 22 November 2026 from `d1651c8`: the sync v2 fixes (#41, #45, #48), Interactive Brokers holdings with the reworked investment reports, the assistant's sign-in fix and the Linux new-copy count. The [release run](https://github.com/urbudget/urbudget/actions/runs/45049732514)'s updater regressions and the Windows, universal macOS (notarized) and Linux builds passed, and the release PR's checks were green. The two-version updater checks were not run: nothing in the updater changed. Windows, macOS and Linux installers are live on urbudget.app, with signed updates offered to 1.0.13. Sync v2 activation is on since 22 November 2026 ([below](#sync-v2-activation)). |
| Website | [Desktop 1.0.18 publication](https://github.com/urbudget/urbudget/actions/runs/46554077255) updated the downloads and signed update feeds on 1 December 2026. Before that: [Desktop 1.0.17 publication](https://github.com/urbudget/urbudget/actions/runs/46441704224) updated the downloads and signed update feeds on 30 November 2026. Before that: [Desktop 1.0.16 publication](https://github.com/urbudget/urbudget/actions/runs/45707633890) updated the downloads and signed update feeds on 26 November 2026. Before that: [Desktop 1.0.15 publication](https://github.com/urbudget/urbudget/actions/runs/45526078042) updated the downloads and signed update feeds on 25 November 2026. The same day #61 and #62 deployed migrations 0017 to 0019 (pairing, the recovery copy, device names) and the privacy policy, terms and pricing pages that describe sync without a passphrase. Before that: [Desktop 1.0.14 publication](https://github.com/urbudget/urbudget/actions/runs/45052730520) updated the downloads and signed update feeds on 22 November 2026. The same day the home and download pages were redesigned for every platform (#44, #46, #47, #49, #50), and migration 0016 went live with sync v2's B3 fix (#45). The site has run this repository's `web/` since 22 October: the app is free, and Sync is the only paid part at $3 a month. |
| Microsoft Store | Desktop **1.0.18 was submitted** on 1 December 2026: the [submission run](https://github.com/urbudget/urbudget/actions/runs/46554077325) created submission `1152921505702555713`. It is not in the Store until a **Microsoft Store status** run with that ID and `1.0.18.0` finds it Published, last-published and fully rolled out; a [status run](https://github.com/urbudget/urbudget/actions/runs/46607955006) at 08:33 UTC on 1 December found it in Certification with package `1.0.18.0`, no errors, and 1.0.16's submission still the last published. 1.0.17 never reached the Store: its submission was still in certification when the 1.0.18 run deleted it and made this one, as the Store tool does with a pending submission, so Store copies go from 1.0.16 to 1.0.18. Before that: Desktop **1.0.17 was submitted** on 30 November 2026: the [submission run](https://github.com/urbudget/urbudget/actions/runs/46441704198) created submission `1152921505702549667`. It is not in the Store until a **Microsoft Store status** run with that ID and `1.0.17.0` finds it Published, last-published and fully rolled out. Before that: desktop **1.0.16 is published**: the [submission run](https://github.com/urbudget/urbudget/actions/runs/45707633434) committed submission `1152921505702509089` on 26 November 2026, and the same day a [Microsoft Store status](https://github.com/urbudget/urbudget/actions/runs/45830952742) run found it Published, fully rolled out and available, with package `1.0.16.0` and no pending submission. That run's first attempt got an HTTP 500 from the Store API; the re-run worked. Before that, desktop 1.0.15 went in with submission `1152921505702499223` ([run](https://github.com/urbudget/urbudget/actions/runs/45526078096), 25 November 2026) and 1.0.14 with `1152921505702475346` ([run](https://github.com/urbudget/urbudget/actions/runs/45052730515), 22 November 2026). Until a submission is published the [Microsoft Store](https://apps.microsoft.com/detail/9PMQMBZJG06R) has the previous version. |
| Android | **Production.** Google granted production access by 4 December 2026. That day version **1.0.9** (version code 1000009), the closed test's release since 2 December, was added to the Production track from the bundle library and sent to Google's review as a full rollout in the closed test's 178 countries and regions, with launch release notes. Sent with it: Data safety now lists App interactions (the anonymous usage counts: collected, not shared, optional, for Analytics), which every build since 1.0.3 sends. Managed publishing is off, so it goes public as soon as Google approves it; the closed test stays as it is. The website's switch from the test to Google Play waits on that. Before that: Version **1.0.8** (version code 1000008), from the [Android release run](https://github.com/urbudget/urbudget/actions/runs/46551477977) for `android-v1.0.8` at `fc9f6da`, was uploaded through Play Console on 1 December 2026 (SHA-256 `dd4e9a9f601c18f3aea9c439331393909f68170c0a1f940d21e693d6564923cb`, checked in the page before it went to Play) and sent to Google's review for the closed test as a full rollout, in place of 1.0.7; it was still in Play's quick checks, which pass it on to review by themselves, when the Windows PC went offline, so that step wasn't seen to finish. It carries the smoother pages (#80: one way to load every page, opening on what it last showed and updating in place, steady month steps on Budget and period steps on Reports, fewer things popping in and out), glass toasts that stack above the tab bar, one Arrange categories screen, the glass top drawn right from the first frame (#81) and an add button that only the app's own pages fold (#82). Play's preview showed no supported devices lost against 1.0.7 (8,539 phones, 4,856 tablets) and new installs 77.1 KB larger. 1.0.7 had been approved and available to testers since 30 November 2026. Before that: Version **1.0.7** (version code 1000007), from the [Android release run](https://github.com/urbudget/urbudget/actions/runs/46430884576) for `android-v1.0.7` at `1efe2e2`, was uploaded through Play Console on 30 November 2026 (SHA-256 `422e287524fc044a950639ce00897b12e37b839e48ebeea3d6fa9ab31d0d969e`, checked in the page before it went to Play) and sent to Google's review for the closed test as a full rollout, in place of 1.0.6; it passed Play's quick checks and is in review. It carries the reports redesign and margin loans as debt (#78) and the sync fixes (#79). Play's preview showed no supported devices lost against 1.0.6 (8,539 phones, 4,856 tablets) and new installs 42.2 KB larger. Before that: version **1.0.6** (version code 1000006), from the [Android release run](https://github.com/urbudget/urbudget/actions/runs/45704490222) for `android-v1.0.6`, was uploaded through Play Console on 26 November 2026 (SHA-256 `c8a5d2c11c4de6fc0c2e23798bb4e5db691bfdfb9ead401237dc7f91287fa950`) and sent to Google's review for the closed test as a full rollout, in place of 1.0.5. It was approved the same day: since 26 November 2026 at 11:47 it has been the closed test's release ("Available to selected testers"). It is 1.0.5 with the sync fix (#72): a phone that followed its account's move to the new sync, made on another device, turns its sync on instead of showing "Sync paused". Play's preview showed no supported devices lost against 1.0.5. Version **1.0.5** (version code 1000005), from the [Android release run](https://github.com/urbudget/urbudget/actions/runs/45579543487) for `android-v1.0.5`, was uploaded by hand on 25 November 2026 (SHA-256 `0765ecb9d8dc621f28858950ce2858f8dfabf0921f7901e150d6bb5d6b773e45`), sent to Google's review for the closed test as a full rollout, and was the closed test's release by 26 November. It is 1.0.4 with the back camera declared optional (#67): Play counts 13,332 supported devices again, as for 1.0.3, against 1.0.4's 12,958, and a device with only a front camera scans codes with it. Version **1.0.4** (version code 1000004) was built and signed on 25 November 2026 by the [Android release run](https://github.com/urbudget/urbudget/actions/runs/45519913443) for `android-v1.0.4`, with sync without a passphrase, the assistant's new abilities, bank texts in parts and the SMS review that keeps the user's own edits (#57). It was uploaded by hand the same day (SHA-256 `b7111487b1ee8ddabbcbee34216a3b0e302cd897a2e8ab012bb7b5e764b4895b`) and sent to Google's review for the closed test, as a full rollout, and was approved and available to testers the same day: the workflow has no Play service account, and Play Console is signed in only on the owner's Windows PC. It supports 374 fewer devices than 1.0.3 (tablets, Chromebooks and cars without a back camera), because its camera permission made a back camera required; 1.0.5 declares it optional. Its native library doesn't support 16 KB memory pages, as in 1.0.3. Before that: version **1.0.3** (version code 1000003), package `app.urbudget`, sent to Google's review for Play's closed test ("Closed testing - Alpha") on 22 November 2026 as a full rollout, was approved and by 25 November was available to the closed test's testers. Its bundle is from the [Android release run](https://github.com/urbudget/urbudget/actions/runs/45049732964) for `android-v1.0.3`, uploaded by hand because the workflow has no Play service account; its ReTrace mapping and native debug symbols came in the bundle. It carries the sync v2 fixes (#41, #45, #48), splitting a bank text between categories, and the phone usage count with its switch. Managed publishing is off, so it goes to testers as soon as it's approved. 1.0.2 (1000002) has been the closed test's release since 21 November; 1.0.1 since 12 November, from the [signed 1.0.1 bundle](https://github.com/urbudget/urbudget/actions/runs/43288911078), with its SMS and foreground service declarations, review account and capped assistant key. See [the Play listing notes](play-listing/README.md). |
| iOS | Version **`1.0.6`** (build 12, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/46553484246) on `main` at `1535c75`, which is `fc9f6da` with the workflow fix below) was submitted to App Review on 1 December 2026 and is set to release by itself once approved. It carries the smoother pages (#80: one way to load every page, opening on what it last showed and updating in place, steady month steps on Budget and period steps on Reports, fewer things popping in and out), glass toasts that stack above the tab bar and one Arrange categories screen; its What's New is five lines that name no other platform, and its review notes are 1.0.5's. The [run for `ios-v1.0.6`](https://github.com/urbudget/urbudget/actions/runs/46551478037) (build 11) failed at the archive: Xcode made a new Apple Development certificate on every fresh runner, and after ten (all "Created via API", still in the account) Apple refused another. #83 leaves the archive unsigned and lets the export sign it with the team's cloud-managed distribution certificate, as it already did; build 12 was made that way and added no certificate. 1.0.5 had been released by 1 December 2026. Before that: Version **`1.0.5`** (build 10, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/46430884575) for `ios-v1.0.5` at `1efe2e2`) was submitted to App Review on 30 November 2026 and is set to release by itself once approved. It carries the reports redesign and margin loans as debt (#78) and the sync fixes (#79); its What's New is four lines that name no other platform. 1.0.4 had been released on 26 November 2026. Before that: version **`1.0.4`** (build 9, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/45821676617) for `ios-v1.0.4` at `24431de`) was submitted to App Review on 26 November 2026 and is set to release by itself once approved. It is 1.0.3 with the sync fix (#72): an iPhone that followed its account's move to the new sync, made on another device, turns its sync on instead of showing "Sync paused" ([below](#sync-v2-activation)). Its What's New is that one line, by the owner's choice, and its review notes are 1.0.3's. Build 8 (1.0.3 with #72, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/45704838745) at `381e67b`) was uploaded but never submitted: 1.0.3 was approved first, so the fix ships as 1.0.4. Version **`1.0.3`** (build 7, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/45607550207) on `main` at `2be5075`) was resubmitted to App Review on 25 November 2026 in place of 1.0.2, with the Sync subscription and its group, and was approved and released by 26 November 2026. App Review had rejected 1.0.2 (build 5) that day under guideline 2.3.10, because the welcome screen said backups and sync come "from desktop or Android", and under 2.1(b), because the reviewer, on an iPad, couldn't find the subscription: the review notes said More → Account & sync, and there's no More tab before a budget exists. #70 removed every mention of Android from what the iPhone app shows, and the assistant's text it can show there. The same App Store version was renumbered 1.0.3 and given build 7, What's New lost its list of other platforms, the review notes now start from the first screen's Sign in and sync, and the reply to App Review gave the steps to the subscription. The Paid Apps Agreement is active. Build 6 (1.0.3, from `ios-v1.0.3`) went to TestFlight only; build 7 adds #70. It carries sync without a passphrase, the device list, the setup walkthrough and category templates, the assistant's new abilities and the iPhone polish, with the 1.0.2 content below. Version **`1.0.2`** (build 5, from the [iOS release run](https://github.com/urbudget/urbudget/actions/runs/45042092561) for `ios-v1.0.2`) was submitted to App Review on 22 November 2026, together with the Sync subscription (`app.urbudget.sync.monthly`, $3 a month) and its group, UrBudget Sync, which Apple reviews with the version; bundle `app.urbudget`. It replaced the 1.0.1 submission (build 4) the same evening: that submission was cancelled while still waiting for review, and the same App Store version was renumbered 1.0.2 with build 5, so the sync v2 fixes (#41, #45, #48) ship in the first update. What's New gained a line about moving to the new sync. On 24 November 2026 App Review stopped the submission under guideline 3.1.2 (an automated check): the App Store description had no link to the Terms of Use (EULA), which Apple requires for auto-renewable subscriptions. The English (U.S.) description, the only localization, now ends with a "Sync subscription (optional)" paragraph: it renews monthly until cancelled in Apple Account settings, with links to [Apple's standard EULA](https://www.apple.com/legal/internet-services/itunes/dev/stdeula/) and the [app privacy policy](https://urbudget.app/privacy/app/). The same submission (version, subscription and group, build 5 unchanged) was resubmitted that day and is Waiting for Review. Any later localization needs the same links in its description. It brings sync v2, the in-app subscription, the rating prompt, the daily copies-in-use count, the navy dark mode and the iPhone Duo layouts, with new store screenshots. The App Store Connect app record (6825535486) exists, and its listing, price (free), availability, age rating (4+) and privacy answers are filled in. Version 1.0.0 (build 1, from `ios-v1.0.0`) was submitted to App Review on 22 October 2026 as "UrBudget: Envelope Planner" and, by 22 November 2026, approved and on the App Store. Its privacy answers are published, and its screenshots (iPhone and iPad) and review account (`review@urbudget.app`, with complimentary Sync) are set up. 1.0.0 predates sync v2 and the in-app Sync subscription: it syncs on v1 only, so it stops syncing for an account once that account moves to v2 (see [Sync v2 activation](#sync-v2-activation)). 1.0.2 brings both. It's not on the Mac App Store, by choice: Mac users get the desktop app. |

## Sync v2 activation

Switched on 22 November 2026 by setting `SYNC_V2_ENABLED` to `"1"` in `web/wrangler.jsonc`
([PR #39](https://github.com/urbudget/urbudget/pull/39)). The [Deploy site run](https://github.com/urbudget/urbudget/actions/runs/45017310516)
on its merge passed at 11:26 UTC: no migrations were due, and Worker version
`76074f68-6105-4799-b4a7-3f6703883795` went live with the `SYNC_V2_ENABLED ("1")` binding. Signed
out, `/api/v2/sync/bootstrap` answers 401 as it should; no account has been moved to v2 and
watched since. The server has had v2's routes and migration
`0012_sync_v2.sql` since 29 October. What it changes is in [SYNC_V2.md](../web/SYNC_V2.md#deployment-boundary):
a v2 app given the passphrase creates or moves the account to v2, and nothing moves by itself.

Apps that speak v2: desktop 1.0.11 and later, Android 1.0.1 and later (Play's closed test),
iPhone from 1.0.2 (1.0.1 never shipped). Apps that don't: desktop 1.0.10 and earlier (offered an update) and **iPhone
1.0.0, the version on the App Store**. Activating before iPhone 1.0.2 is out was the owner's
decision: an iPhone on 1.0.0 is told "Update UrBudget to continue syncing" once its account is
on v2, and keeps its budgets on the phone.

Moving an account whose devices are already unlocked on v1: until now it moved only when a v2 app
was given the passphrase again, which an unlocked device never asks for. The engine now reports
`upgradeAvailable` and offers "Move to the new sync" in Account & sync on desktop, Android and
iPhone. The dialog warns that devices on older versions stop syncing until they're updated. An
unlocked device moves without the passphrase, and the account's other v2 devices that were
unlocked on v1 keep syncing unlocked
([details](../web/SYNC_V2.md#deployment-boundary)). This isn't in a released app yet: it ships
with the next desktop release, Android 1.0.2 and the first iPhone build made after it merges.
Until then, the old "Automatic budget discovery is not enabled for this account yet" notice is
still shown to v1 accounts, though the server has activation on.

Following a move made elsewhere (26 November 2026): a device unlocked on v1 whose account was moved
to v2 by another device took over the key by itself but never turned its sync on, so every budget
showed "Sync paused" and nothing in the app resumed it. The owner's account was moved this way on
24 November. #72 fixes it in the shared engine: desktop 1.0.16 and Android 1.0.6 carry it, and
iPhone 1.0.4 carries it and is in App Review (above). A device that turned sync off keeps it off.

Not done before switching it on, from [the blocker review](reviews/2026-10-29-sync-v2-release-blockers.md#remaining-work-and-release-gates):
a staging rehearsal of restore and rollback, production monitoring, and the physical-device checks
(process termination, protected data, changing connectivity, background expiry, the largest
budgets). Its presentation follow-ups (recovery shown as raw JSON, among others) are still open.
To stop further moves, set `SYNC_V2_ENABLED` to `"0"` and deploy; to stop uploads during an
incident, add `SYNC_V2_PUBLICATION_PAUSED: "1"`. Accounts already on v2 stay on v2.

## Desktop 1.0.13

Published on 17 November 2026 from `b925c50f55d089eb17e49ad93cab84fc4cb51723`, tagged `desktop-v1.0.13`. [PR #34](https://github.com/urbudget/urbudget/pull/34) added the Linux version: the CI build, the secrets' key in the system keyring, the AppImage and `.deb` packages, their updates and the download page. Nothing else changes on Windows and macOS.

The [release run](https://github.com/urbudget/urbudget/actions/runs/43954547343) passed: updater regressions, the Windows, universal macOS (notarized) and Linux builds, and the installed Windows smoke checks. It was the Linux leg's first run on GitHub. App validation, Native Android, Native iOS and Sync protocol validation passed on the release commit.

Before publishing, from the draft's own files:

- The publish script accepted all four installers: their update signatures verify against the app's public key and name 1.0.13.
- In clean containers with a virtual display, the `.deb` installed with apt and opened on Ubuntu 22.04, Ubuntu 24.04 and Debian 12. The AppImage opened on Ubuntu 24.04, and on Ubuntu 22.04 once `libegl1`, `libgbm1` and `libgles2` were installed: it uses the system's graphics libraries, which a desktop has and a bare container doesn't. The download page's FAQ says what to do if it doesn't open.
- On a build of the branch (not the released files), an unused 1.0.12 AppImage replaced itself with 1.0.13 from a local copy of the site, and a 1.0.12 `.deb` copy downloaded the update and waited for the person.

After the [website publication](https://github.com/urbudget/urbudget/actions/runs/44070622381):

- Windows, macOS and both Linux download links redirect to the 1.0.13 installers. The served Windows installer (8,424,040 bytes), macOS disk image (24,040,124 bytes), AppImage (90,540,536 bytes) and `.deb` (13,230,734 bytes) match GitHub's SHA-256 digests.
- Windows x64 and macOS Apple silicon and Intel clients on 1.0.12 are offered 1.0.13 with the release's own update signatures and notes. A Linux client on an earlier version is offered the package of its own kind (AppImage or `.deb`). 1.0.13 clients receive HTTP 204.
- The download page shows the Linux downloads, their install steps and the Linux answers in its FAQ.

**Known gaps:** the Linux version has never been run on a real Linux desktop, only in containers: the keyring's unlock prompt, KWallet and KeePassXC, the `.deb` update's password prompt, a real graphics driver and Arabic are untried. The [two-version Store flight and standalone upgrade checks](../desktop/README.md#verifying-an-updater-change) were not run, though this release touched the updater's code (a `.deb` copy waits for the person; Windows and macOS take the same path as before); publishing went ahead by the owner's decision. 1.0.12's own Store updater is first exercised by this release: watch for Store copies on 1.0.12 failing to install 1.0.13, whose external recovery is updating through Microsoft Store's Library. There is no arm64 Linux build, and the rest of the site (the home page, titles, comparison pages) still names only Windows and macOS.

The [Microsoft Store submission run](https://github.com/urbudget/urbudget/actions/runs/44070622403) committed submission `1152921505702428155` at 11:08 UTC, which entered certification with no errors. That only means Microsoft accepted it for processing: 1.0.13 is not in the Store until a **Microsoft Store status** run with that submission ID and `1.0.13.0` shows it Published, last-published and fully rolled out. The Store change is the same Windows app as 1.0.12; Linux is not in the Store.

## Desktop 1.0.12

Published on 15 November 2026 from `aa25eb810f7723aeb6c2c6d0821ddf35ec57d2e1`, tagged `desktop-v1.0.12`. [PR #33](https://github.com/urbudget/urbudget/pull/33) added the assistant's local-model service (Ollama, LM Studio and other chat-completions servers); the release commit set desktop and the shared crates to 1.0.12 and closed the changelog's section. The release carries everything on `main` since 1.0.11, including the Store updater repair reviewed in [the updater review](reviews/2026-10-31-updater-review.md).

The [release run](https://github.com/urbudget/urbudget/actions/runs/43734890891) passed: updater regressions, the Windows and universal macOS builds (notarized), and the installed Windows smoke checks. App validation, Native Android, Native iOS and Sync protocol validation passed on the release commit. App validation on PR #33's own commit had failed once in `updater_transport` (a loopback connection reset on the runner); the same test passed in the release run and in App validation on the release commit.

Before publishing, the draft received release notes from the changelog's 1.0.12 summary. After the [website publication](https://github.com/urbudget/urbudget/actions/runs/43738144183):

- Windows and macOS download links redirect to the 1.0.12 installers, and Store links to the Store listing. The served Windows installer (8,388,596 bytes), macOS disk image (24,036,419 bytes) and macOS update package (24,700,757 bytes) match GitHub's SHA-256 digests.
- Windows x64 clients on 1.0.10 and 1.0.11, and macOS Apple silicon and Intel clients on 1.0.11, are offered 1.0.12 with the release's own update signatures and notes. 1.0.12 clients receive HTTP 204.

**Known gap:** the [two-version Store package-flight check](../desktop/README.md#verifying-an-updater-change) owed by the updater repair was not run; publishing went ahead by the owner's decision. Watch for reports of Store copies on 1.0.12 failing to install a later version; the external recovery is updating through Microsoft Store's Library. The standalone two-version upgrade check was also not run beyond the release run's updater tests.

The [Microsoft Store submission run](https://github.com/urbudget/urbudget/actions/runs/43738144292) committed submission `1152921505702410339` at 17:00 UTC, which entered certification with no errors. The [17:32 UTC status check](https://github.com/urbudget/urbudget/actions/runs/43741602802) confirms **Published**, this exact last-published submission, package `1.0.12.0` uploaded, full rollout and no certification reports. Version 1.0.12 is available in the [Microsoft Store](https://apps.microsoft.com/detail/9PMQMBZJG06R), where an installed 1.0.11 shows Update. Store copies reach 1.0.12 through 1.0.11's updater; 1.0.12's own Store updater is first exercised by the next release.

## Desktop 1.0.11

Published on 29 October 2026 from `a49aaf1fcf35f090adeaaaf1a6ff7ea1bbc26249`, tagged `desktop-v1.0.11`. [PR #8](https://github.com/urbudget/urbudget/pull/8) merged the reviewed release; [PR #9](https://github.com/urbudget/urbudget/pull/9) corrected inspection on elevated Windows runners, and [PR #10](https://github.com/urbudget/urbudget/pull/10) fixed the zero-height first-run titlebar found during screenshot review. The still-unpublished tag was retargeted to include that fix before the final build. Desktop is 1.0.11; Android and iOS remain 1.0.0.

The [final release run](https://github.com/urbudget/urbudget/actions/runs/40914078901) and [App validation](https://github.com/urbudget/urbudget/actions/runs/40913977262) passed on the published commit. The exact Windows installer passed all five installed-app smoke checks, including visible, unobstructed titlebar controls and native create/save/restart persistence. Screenshots were inspected. Apple accepted notarization and the macOS app was stapled. All six downloaded asset hashes match GitHub's SHA-256 digests; both updater packages verify against the existing app public key with signed version 1.0.11. The MSIX identity version is 1.0.11.0. Its executable differs from the NSIS payload only in Tauri's three-byte bundle marker; normalization produces the exact tested executable hash.

Shared Rust, [Android builds and lifecycle checks](https://github.com/urbudget/urbudget/actions/runs/40906203343), [iOS Simulator tests and unsigned device build](https://github.com/urbudget/urbudget/actions/runs/40906203041), and [sync protocol stress](https://github.com/urbudget/urbudget/actions/runs/40906202892) passed on `16ecc36`. That product code is unchanged in the final release; the subsequent product fix is the titlebar CSS declaration.

The [website publication](https://github.com/urbudget/urbudget/actions/runs/40916737361) succeeded. Public download verification confirms:

- Windows and macOS download links redirect to the 1.0.11 installers. Downloaded files match the manifest and GitHub SHA-256 digests, at 7,996,768 and 23,200,965 bytes respectively.
- Windows x64 and macOS Apple silicon/Intel clients on 1.0.10 are offered 1.0.11, with the verified package signatures and release notes. Current 1.0.11 clients receive HTTP 204.
- The release notes warn that 1.0.10 cannot open upgraded on-device storage.

The [Microsoft Store submission run](https://github.com/urbudget/urbudget/actions/runs/40916737174) succeeded and committed submission `1152921505702270583`. The [18:01 UTC status snapshot](https://github.com/urbudget/urbudget/actions/runs/40926758676) on 29 October confirms **Published**, with this exact last-published submission ID, package `1.0.11.0` uploaded, full rollout and no reported errors. Version 1.0.11 is available in the [Microsoft Store](https://apps.microsoft.com/detail/9PMQMBZJG06R). The release has reached both the website and Store; hourly monitoring is complete and its automation has been removed.

The [server deployment](https://github.com/urbudget/urbudget/actions/runs/40906203085) applied migration `0012_sync_v2.sql` successfully. Active Worker version `a7082905-e188-4d0c-b7db-8a4831de3f9a` has no `SYNC_V2_*` bindings or secrets: production activation remains disabled. Physical-device checks and staged rollout still gate mobile release and v2 activation. See [the blocker review](reviews/2026-10-29-sync-v2-release-blockers.md) for local stress evidence and remaining presentation work.

Client rollback policy: only ship a build that understands the new local library and SQLite fences. Reinstalling 1.0.10 over upgraded data cannot start the app and is not a supported rollback. Preserve the upgraded data and use a compatible repair build. The desktop 1.0.11 changelog states this limitation. Server rollback must likewise preserve v2 receipts/tombstones and use the publication pause described in [SYNC_V2.md](../web/SYNC_V2.md).

## Android bank SMS import (unreleased)

The Android source includes an opt-in Bank messages page: choose bank senders
(banks first, people's numbers apart) and how far back to collect (changeable later,
up to everything on the phone, SMS and the text-only MMS a phone moved from an iPhone
keeps, with a per-sender count to check coverage). With permission given once, opening
the page reads what's waiting, 200 texts per request, into one review that can be
stopped; codes, alerts and texts already in the budget are handled without a question,
and only new transactions and choices are left to review. Reading new texts in the
background as they arrive, with a notification, is opt-in and asks for
`POST_NOTIFICATIONS`. The assistant reads the facts and never picks
accounts; the phone matches cards to accounts by remembered choices or the digits
in account names, and one choice answers every message naming a card. Sending to
the assistant is asked once per provider and model and can be withdrawn. Model
sessions are temporary and do not create ordinary assistant chat history. A format
the assistant has confirmed often enough is read on the phone alone where the reading
needs nothing more (junk, and money from a payee the user has already named), a request
that proves too much is tried again in smaller ones, and a reading started from the page
keeps going under a foreground service when the app is left (`FOREGROUND_SERVICE_DATA_SYNC`,
which Play also asks to have declared). No SMS
is imported automatically; ticked rows across accounts commit in one undoable step.
New transactions remain uncleared. This is an unreleased source change, not a Play
submission or approval. Its `READ_SMS`/`RECEIVE_SMS` permissions require the
SMS-based money management declaration and Google Play approval before store
distribution; privacy/store disclosures must be updated for that release. See the
[Android guide](../android/README.md#bank-sms-import).

## Android fast edits (unreleased)

As of 5 November 2026 Android's edits, previews and totals run on the store's copy, on main and not yet released. iPhone followed on 11 November 2026 (unreleased, and not timed): its edits run in the store too, and its Simulator tests pass on Xcode 27.1. On the Fold, with the real budget, an edit saves in 47 to 58 ms against 450 to 710 ms before, and the changed row is on screen in 94 to 113 ms. Its exports matched before and after. See [the plan](plans/engine-edits.md#as-built) and [FOLLOW-UPS.md](FOLLOW-UPS.md#what-fast-edits-on-android-left).

## Desktop 1.0.10

The [installer build](https://github.com/urbudget/urbudget/actions/runs/40521784968) and
[app validation](https://github.com/urbudget/urbudget/actions/runs/40521770566) passed for
`c1c84aa` (PRs #3, #4 and #6, merged with merge commits), and publishing the release ran [Publish](https://github.com/urbudget/urbudget/actions/runs/40543438970)
and [Microsoft Store](https://github.com/urbudget/urbudget/actions/runs/40543438969). Before it, a review of the
release's branches kept the budget locked from its save until a Store update closes the window,
made updates wait for an import or an unsent message, and has Windows asked for a Store update's
permission only when someone's there. PR #7 (changing a
proposal on the phones) was merged after the tag, for the phones' next releases.

On urbudget.app after publishing:
- The download links redirect to the 1.0.10 Windows installer and macOS disk image. Both match their GitHub assets in size (7,558,429 and 21,974,095 bytes).
- Windows x64 and macOS (Apple silicon and Intel) clients on 1.0.9 are offered 1.0.10 with an update signature and the 1.0.10 notes. 1.0.10 clients get HTTP 204.

Not checked before publishing: installing a Store update from a packaged build with an unsaved
edit, and the exports' save panel on macOS (tried on Windows only).

## Desktop 1.0.9

The [installer build](https://github.com/urbudget/urbudget/actions/runs/40101250207) and
[app validation](https://github.com/urbudget/urbudget/actions/runs/40101238316) passed for
`081e064` (PR #5, merged with its commits), and publishing the release ran [Publish](https://github.com/urbudget/urbudget/actions/runs/40107546183)
and [Microsoft Store](https://github.com/urbudget/urbudget/actions/runs/40107546026). Before it, a review of everything
since 1.0.8 fixed what could put the wrong transactions in a budget; what it left is in
[FOLLOW-UPS.md](FOLLOW-UPS.md).

On urbudget.app after publishing:
- The download links redirect to the 1.0.9 Windows installer and macOS disk image. Both match their GitHub assets in size (7,426,398 and 21,760,921 bytes).
- Windows x64 and macOS (Apple silicon and Intel) clients on 1.0.8 are offered 1.0.9 with an update signature and the 1.0.9 notes. 1.0.9 clients get HTTP 204.

Not checked before publishing: the exports' save panel on macOS (tried on Windows only).

## Desktop 1.0.8

The [installer build](https://github.com/urbudget/urbudget/actions/runs/39684655221) and
[app validation](https://github.com/urbudget/urbudget/actions/runs/39684655298) passed for
`a2d7dcd`, and publishing the release ran [Publish](https://github.com/urbudget/urbudget/actions/runs/39686439128)
and [Microsoft Store](https://github.com/urbudget/urbudget/actions/runs/39686438937).

On urbudget.app after publishing:
- The download links redirect to the 1.0.8 Windows installer and macOS disk image. The installer's size matches the GitHub asset (6,797,945 bytes).
- Windows x64 and macOS (Apple silicon and Intel) clients on 1.0.7 are offered 1.0.8 with a valid update signature and the 1.0.8 notes. 1.0.8 clients get HTTP 204.

The Store package was attached to the Partner Center draft by hand. The workflow's `--noCommit` upload isn't processed until the submission is committed by the API (RELEASING.md).

## Earlier releases

Desktop 1.0.7 and earlier were released from the previous private repository, with tags `v1.0.7` and earlier. Their build, validation and publication runs and the local evidence under `reports/` aren't public:
- **1.0.7:** 617 UI tests and 406 Rust tests passed. Live installers matched their GitHub assets, and 1.0.6 clients were offered signed 1.0.7 updates.
- **1.0.6:** 361 Rust tests, 529 UI tests and 330 web/API tests passed. Windows, macOS, Android and iOS Simulator validation passed.

The older Android upload bundle built from `cd2efa9` is kept only as signing evidence. Build and test a new signed bundle from current `main` before any upload, and use a version code Play hasn't seen.

## Notes

The owner's private Play checklist covers the remaining account, product, review-access and real-purchase testing steps. The [mobile guide](MOBILE.md) covers the build procedure and platform limits.

These are separate actions:
- publishing a desktop release,
- uploading a mobile bundle,
- deploying the website,
- pushing source to `main`.

A source push alone doesn't update installed desktop apps.
