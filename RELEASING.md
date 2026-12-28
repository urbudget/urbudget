# Releasing

**For 1.2.0, read the [handoff](docs/plans/1.2.0-rollout/STATUS.md) before any release action.**
The [rollout plan](docs/plans/1.2.0-rollout/README.md) covers eligibility, measurements
and decisions. Production has already applied migrations through 0039 and runs the
[guarded Worker](docs/plans/1.2.0-rollout/operations.md). Keep the client tags separate
from the server revision. The compatibility release instructions below describe an earlier release.

One repository holds three apps, and each is released on its own: its own version, its own tag
and its own release workflow. The website and server (`web/`) have no tag: the **Deploy site**
workflow puts `main` live ([deploy.yml](.github/workflows/deploy.yml), see the
[website guide](web/README.md)). Deployment requires a separate manual action.
Merging the 1.2.0 server source requires no deployment, migration or release tag.

| App | Version is in | Tag | Workflow | Where it goes |
| --- | --- | --- | --- | --- |
| Desktop (Windows, macOS, Linux) | `desktop/` (package, lockfile, Tauri and Cargo files) and the shared crates | `desktop-v1.2.3` | [release.yml](.github/workflows/release.yml) makes a draft GitHub release with the installers | Publishing the draft puts them on urbudget.app ([publish.yml](.github/workflows/publish.yml)) and sends the Store package to the Microsoft Store ([store.yml](.github/workflows/store.yml)) |
| Android | `android/app/build.gradle.kts` | `android-v1.2.3` | [android-release.yml](.github/workflows/android-release.yml) builds the signed App Bundle and sends it to Play | Play's internal track (or the `PLAY_TRACK` variable's), then promote it in Play Console. The very first bundle is uploaded by hand from the run's artifacts |
| iOS | `ios/project.yml` and the Xcode project | `ios-v1.2.3` | [ios-release.yml](.github/workflows/ios-release.yml) uploads the build to App Store Connect | TestFlight, then submit it for review in App Store Connect |

## Apple builds on the release Mac

**Build iOS and macOS locally first for speed.** Check signing access before starting a hosted job. Use the GitHub signing workflow when a required tool or signing identity is unavailable locally. Keep the same source revision, financial integrity checks, simulator coverage and release verification in either case. Record the commit and version with the signed artifact.

### iOS

Use the Xcode and Swift versions in [ios-release.yml](.github/workflows/ios-release.yml). In Xcode → Settings → Apple Accounts, check that the UrBudget team is present and can sign for App Store distribution. App Store Connect in a browser has a separate session. Pick an unused build number after checking processed and in-flight builds. A GitHub run number can collide with a previous local upload.

Run the following from the release checkout after setting `BUILD_NUMBER`. It builds the app and widget locally and exports a distribution IPA without uploading it. The intermediate signatures preserve both App Group entitlements for automatic distribution signing.

```sh
set -eu
: "${BUILD_NUMBER:?Set a fresh iOS build number}"
out=$(mktemp -d)
archive="$out/UrBudget.xcarchive"
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -configuration Release \
  -destination 'generic/platform=iOS' -derivedDataPath "$out/build" -archivePath "$archive" \
  CODE_SIGNING_ALLOWED=NO CURRENT_PROJECT_VERSION="$BUILD_NUMBER" archive
app="$archive/Products/Applications/UrBudget.app"
sed 's/$(APP_GROUP)/group.app.urbudget/' ios/UrBudget/UrBudget.entitlements > "$out/groups.plist"
codesign --force --sign - --entitlements "$out/groups.plist" "$app/PlugIns/UrBudgetWidgets.appex"
codesign --force --sign - --entitlements "$out/groups.plist" "$app"
cp ios/ExportOptions.plist "$out/ExportOnly.plist"
plutil -replace destination -string export "$out/ExportOnly.plist"
xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist "$out/ExportOnly.plist" \
  -exportPath "$out/export" -allowProvisioningUpdates
```

Verify the exported app and widget have Apple Distribution signatures, the correct team, bundle IDs, build number and `group.app.urbudget`. Keep a single uploader. Pushing an `ios-v*` tag starts an upload workflow. If a remote upload was already scheduled, check its result before sending the same release locally.

For an authorized local upload, use the same archive and the checked-in upload options.

```sh
xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist ios/ExportOptions.plist \
  -exportPath "$out/upload" -allowProvisioningUpdates
```

Wait for processing in App Store Connect. Select the exact build, verify the release mode and localized notes, save, add it for review and submit the review request. Verify **Waiting for Review**, **In Review** or a later status before reporting submission.

### macOS

Check the Developer ID Application identity, notarization access, both Darwin Rust targets and the existing [updater key](desktop/README.md#the-updater-signing-key). The iOS distribution profile does not cover these. From `desktop/`, run `npm ci` and `npm run tauri -- build --target universal-apple-darwin` with the existing signing configuration. Verify both architectures, the code signature, notarization ticket and updater signature before publishing. Coordinate with the desktop workflow, which also builds macOS when a desktop tag is pushed. Verify the exact files in the combined draft before publishing it.

## Making a release

```sh
node scripts/versions.mjs                 # each app's version
node scripts/versions.mjs android 1.0.8   # set the version of the app you're releasing
git commit -am "Android 1.0.8"
git tag android-v1.0.8
git push origin main android-v1.0.8
```

The script writes the version into every file that app keeps it in and refuses a lower version.
Every release runs [Financial integrity](.github/workflows/financial-integrity.yml) on the
revision being released. The release jobs require the Rust workspace tests, desktop build and
desktop UI tests to pass. Android also runs its JVM tests and iOS runs its simulator tests
before upload. The tag must match the version in the source. Android and iOS also check that
the commit is on `main`. A release workflow can also run from the Actions tab on `main` with
the version already in the source.

For changes to financial behavior, add a regression that follows the affected user action
through the engine. Reopen saved data where persistence matters. The
[history tests](crates/urbudget-services/tests/random_history.rs) and
[sync upgrade tests](crates/urbudget-services/tests/random_synced.rs) exercise saved edits,
reopening and replay. When clients share a
confirmation format, exercise the same data on each client and in the engine, as in
[the Quick Assign fixture](shared/fixtures/assignment-confirmation.json).

- **Bump only the app you're releasing.** Releasing Android doesn't change desktop's version, and
  the other way around. Versions differ between apps from here on; the data format they share
  doesn't depend on them.
- **The shared crates follow desktop.** `crates/` is built into every app but released with
  none of them on its own; its version moves with desktop's (the script does both), and it's the
  version the engine reports to urbudget.app.
- **Linux** is built with every desktop release (an AppImage and a `.deb`). Publishing a draft that
  has them puts them on urbudget.app, where Linux copies update from them, and the download page
  starts offering Linux; delete the Linux files from the draft first to hold them back
  ([desktop/README.md › Releases](desktop/README.md#releases)).
- **Desktop:** write the release's notes from [CHANGELOG.md](desktop/CHANGELOG.md) into the draft
  before publishing; they show on the download page and in the app's update notice. Desktop
  releases up to 1.0.7 are tagged `v1.0.7` and so on; those tags stay as they are.
  Tag a commit whose App validation run on `main` passed. It runs the updater and save tests
  on Windows. For updater changes,
  complete the [two-version Store flight and standalone upgrade checks](desktop/README.md#verifying-an-updater-change)
  before publishing the draft: publication submits the Store package for certification as well as
  offering standalone updates. Record the tested package versions, artifact hashes, and results
  with the release evidence. [desktop/README.md › Releases](desktop/README.md#releases) covers signing.
- **Android:** the version code comes from the version, in the scheme the Tauri Android app used
  (1.2.3 is 1002003). To upload the same version again, run **Android release** from the Actions
  tab with a higher version code. Upload `mapping.txt` with the bundle so crash reports are readable.
- **iOS** uses the chosen local build number or the workflow run number. Check App Store Connect before switching upload methods.

The native apps in `android/` and `ios/` replaced the Tauri phone builds `desktop/` used to have,
with the same app IDs (`app.urbudget`). Neither Tauri phone app was published, and their
configuration was removed from `desktop/` on 21 October 2026.

## Compatibility release 1.1.1

Follow the [two-release scope and acceptance criteria](docs/plans/2026-12-26-compatibility-and-features.md).
The next patch includes the redesigned savings balance report. New savings plans,
term deposits, subcategories, richer loan records and sharing belong to the
following feature release. Live notifications are an independent server rollout.

See the [local qualification results](docs/reviews/2026-12-26-compatibility-release.md).
Keep 1.1.0 held. Replace those submissions with the tested 1.1.1 builds. Every
app must include the Rust `compatibility-release` feature. Verify the actual
packages create schema 2 budgets and exchange edits with a released app. The
standalone Rust example without this feature models a later feature release.
Review the [deployment boundary](web/SYNC_V2.md#deployment-boundary)
and the [mixed-version checks](web/SYNC_V2.md#mixed-app-versions) before rollout.

Keep `SYNC_EFFECTS_ENABLED`, `SYNC_SHARING_ENABLED`, `SYNC_SHARING_PERCENT`,
`SYNC_ADMISSIONS_ENABLED`, `SYNC_LIVE_ENABLED` and `SYNC_FAST_SAVES` at zero. No file conversion
or new sharing. An existing preview with richer unsent data needs separate
recovery. Updating all its other devices alone cannot open a closed server
policy. Preserve the installation, its journal and a verified backup.

1. **Server.** Rehearse with synthetic data and continuous writes. Keep sharing closed
   and explicitly set `SYNC_EFFECTS_ENABLED=0`. The **Deploy site** workflow combines
   migration and deployment. Keep it off for this staged switch.
   - Before applying migrations, install the [retention bridge](web/scripts/sync-retention-bridge.ts)
     on the released Worker. Drain every earlier request and scheduled cleanup job.
     Verify a replaced file survives both cleanup paths, then record the first
     protected D1 bookmark. Earlier bookmarks may already have lost files.
   - Apply the outstanding migrations through [0036](web/migrations/0036_sync_snapshot_reads.sql).
     Check the migration ledger, identities, recovery records and two-way sync on the bridge.
     Switch all handlers and cleanup jobs to the compatible Worker. Follow the
     [file recovery procedure](web/SYNC_V2.md#encrypted-file-recovery).
   - Verify both a released and an upgraded client can save and receive ordinary
     private edits. Overlap reads with saves and prepare two edits against the
     same version. Check the [contention behavior](web/SYNC_V2.md#concurrent-private-edits)
     and compare both ledgers after retries. Rehearse `budget` mode separately
     with an old client returning with unsent edits. Keep the compatible Worker
     once upgraded clients have outstanding snapshot receipts or any budget has moved.
2. **Send all three stores for review, held.** Reviewers use the live server, which is why it goes
   first. Check a new app and a released peer can each send and receive an ordinary purchase.
   - iOS: **Manually release this version**.
   - Android: turn on **Managed publishing** (Play Console → Publishing overview), then send it for
     Production.
   - Microsoft: make the submission by hand in Partner Center with the `.msix` from the GitHub
     draft, held until **Publish now**. Run `gh workflow disable store.yml`, or publishing the draft
     submits the package a second time.
3. **Release day, once all three are approved.** **Publish now** in Partner Center, publish the
   GitHub draft (the installers), **Release this version** in App Store Connect, **Publish changes**
   in Play Console. Keep the compatible desktop downloads available when mobile updates go out.
   Confirm the public Microsoft Store listing actually offers the new package
   before setting the Worker binding `MICROSOFT_STORE_VERSION` to the three-part
   public app version. Clear the binding to withdraw it. A missing value returns
   204. A failed check keeps the last good notice. The advisory cannot install
   anything. Older builds need the Store's own update path for this first step.
4. **Observe before a separate feature release.** Keep publication manual.
   Use Admin → Usage to track the last complete UTC week of voluntary Windows
   Store reports at 1.1.1 or later. Separately check the last 30 days of
   active sync installations and fully capable multi-device accounts.
   Capability is a protocol signal, not an exact app version. Dormant devices
   and copies without usage reporting can be missed. Suggested review thresholds
   are 95% on each installation measure, 90% of multi-device accounts and
   14 stable days with no unresolved data loss. No percentage changes the flags.
   Rehearse an offline device returning before considering a separately authorized
   per-budget upgrade. A budget that moves cannot revert to the older format.

**If something is wrong**

- Keep the journal-capable writer on each updated installation. A previous
  binary can refuse even a schema 2 file after a new local save. Ship a
  compatible corrective build and reconcile the existing journal. Never clear
  local storage, replace the database or remove its writer fence to downgrade.
- Set `SYNC_EFFECTS_ENABLED` to `0` to stop further format changes. Accounts that have
  moved keep syncing. Hold any unreleased apps in their stores.
- Every rollback build must honor retained files. Never run the original unguarded
  cleanup code against these buckets. Before upgraded writes, the released Worker
  with the retention bridge can temporarily defer deletes while the schema permits it.
  After upgraded writes, use a compatible fix that understands all receipts and formats.
- Once sharing has begun, keep a resource-aware server compatible with migrations through 0036.
  Close admissions and set the sponsoring percentage to zero. Pause ordinary shared writes
  if needed. Preserve access checks, withdrawals, pending receipts and key maintenance.
  Follow the [sharing controls](web/SYNC_V2.md#local-sharing-and-upgrades) and roll forward
  with a compatible fix. Never restore an earlier database to undo a deployment.

Schedule shared budgets and live updates separately. The Durable Object needed for live
updates has its own deployment and rollback boundary. Local history trials do not enable
file conversion or authorize a release.

**Following feature release**

Use the [first-use acceptance checks](docs/plans/2026-12-26-compatibility-and-features.md#before-enabling-new-features).
Do not ship the current non-compatibility writer unchanged. Verify ordinary
budget creation and clearing still work on a released peer, and that an old
budget can reach the new editors through a reviewed, optional upgrade.

Creating a term deposit account or saving a savings plan requires budget schema 5 and SQLite protocol 7.
Test the first edit with a copy of an older budget and verify the pre-upgrade backup.
Older apps must update before they can write that budget again, even after undo.
Opening an ordinary budget leaves its format unchanged. Protocol 6 remains reserved
for the retired history experiment. Keep those files out of the upgrade path.

## One-time setup for the phone apps

Android's release workflow has built a signed bundle; iOS's first ran for `ios-v1.0.0`. Watch the first upload to each store.

**Android** needs the upload key, in the repository's `google-play` environment (Settings →
Environments; GitHub makes it on the first run). It's the key made for Play App Signing
([mobile guide › Google Play](docs/MOBILE.md#google-play)), kept in `desktop/.signing` on
the computer that made it; the native app signs with it as the Tauri one did:

```sh
base64 -i upload.jks | gh secret set ANDROID_UPLOAD_KEYSTORE_BASE64 --env google-play
gh secret set ANDROID_UPLOAD_KEY_ALIAS --env google-play
gh secret set ANDROID_UPLOAD_STORE_PASSWORD --env google-play
gh secret set ANDROID_UPLOAD_KEY_PASSWORD --env google-play
```

To have the workflow upload to Play itself:

1. Upload the first bundle by hand (Play Console → Test and release → Internal testing → Create
   new release, with the bundle from an **Android release** run's artifacts) and roll it out to
   internal testers. Play's API can't upload to an app that has never had a release.
2. In Google Cloud, make a service account (no roles needed in Cloud) and a JSON key for it, and
   enable the Google Play Android Developer API in the same project. In Play Console → Users and
   permissions, invite the service account's email with **Release apps to testing tracks** for
   UrBudget (add **Release to production** only if tags should go to production).
3. Store the key: `gh secret set GOOGLE_PLAY_SERVICE_ACCOUNT_JSON --env google-play < key.json`,
   then delete the downloaded file.

Each `android-v*` tag then goes to the internal track. `PLAY_TRACK` (a repository variable) picks
another track, such as `alpha` for closed testing; `PLAY_RELEASE_STATUS=draft` leaves the release
as a draft to roll out from Play Console. Keep this key apart from the Worker's
`GOOGLE_PLAY_SERVICE_ACCOUNT`, which only checks purchases.

**iOS** needs the app in App Store Connect and an API key for uploading:

1. If the bundle ID `app.urbudget` isn't in [Identifiers](https://developer.apple.com/account/resources/identifiers/list)
   yet, add it (App IDs → App). Then make the app in App Store Connect (Apps → + → New App)
   with that bundle ID.
2. In App Store Connect → Users and Access → Integrations → App Store Connect API, make a team
   key with **Admin** access, so Xcode can make the distribution certificate and profile. Download
   its `.p8` file (it can be downloaded once) and note the key ID and the issuer ID.
3. Store them in the `app-store` environment:

```sh
gh secret set APP_STORE_CONNECT_KEY_ID --env app-store
gh secret set APP_STORE_CONNECT_ISSUER_ID --env app-store
gh secret set APP_STORE_CONNECT_KEY --env app-store < AuthKey_XXXXXXXXXX.p8
```

The first iOS version that sells Sync in the app goes to App Review with the subscription: set
it up as [web/README.md › App Store purchases](web/README.md#app-store-purchases) describes, then
add it on the version's page in App Store Connect before submitting.

## Verifying a desktop release

The desktop release workflow also installs the draft Windows installer on a fresh hosted runner.
Its bounded smoke test checks the bundled first-run screen, a local save, and persistence after
restart. The screenshots, hashes, and result are retained as the run's Windows smoke artifact.
Do not run that installer test in a personal Windows profile: release builds use the OS data directory.

Publishing the draft starts installer publication and Microsoft Store submission. A successful
Store submission run only confirms that Microsoft accepted the submission for processing. To
check certification, run **Microsoft Store status** with the exact submission ID from that run
and the four-part MSIX version (for example, `1.0.11.0`). It makes read-only requests and records
a sanitized status artifact. Availability is confirmed only when that exact submission is
Published, is the application's last published submission, contains the expected uploaded
package, and is fully rolled out. Pending certification is not release completion.

Current published versions are in [release status](docs/RELEASE-STATUS.md).
