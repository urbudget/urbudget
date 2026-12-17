# Release-level checks: December 2026 engineering candidate

Requests 35 and 36. These checks follow plan section 12, matched to `.github/workflows/`. They don't repeat the lead's unit suites, and nothing was timed for comparison.

## Host and rules

| Item | Value |
| --- | --- |
| Host | macOS 27.0.1 (26A434), Apple silicon arm64, 14 cores, shared with other agents |
| Toolchains | rustc/cargo 1.99.0, Node v24.14.1, Xcode 27.1 (27A9275), OpenJDK 21.0.13 (CI uses Temurin 17), Gradle 9.6.1, AGP 9.3.1, NDK 30.0.16248370 |
| Priority | Every command ran under `nice -n 15` |
| Data | Synthetic only. Sync used a local Worker on 127.0.0.1; nothing remote was used. |
| Caches | APFS clones (`cp -c -R`) of the main checkout's `crates/target`, `desktop/node_modules`, `desktop/src-tauri/target`, `android/app/build/rust-target` and `web/node_modules`. All are deleted (section 5). |
| Times | Wall clock on a loaded machine. They show cost only and are not comparable. |
| Load | The 1-minute load average at the start and end of each command. |

### Commits

I started at `24d385f9`. Steps 1–4 ran there.

When the lead moved `lead/merge` to `faa2781d` (the shopping run privacy fix), I fast-forwarded before step 5. Steps 5 and 6 ran at `faa2781d`.

- `24d385f9..faa2781d` changes only iOS and Android: the widget extension, WidgetSync and WidgetWork. `crates/`, `desktop/`, `web/` and `shared/` are unchanged. So steps 1–3 cover `faa2781d` too, and so does the current `sync_qa` in step 6.
- Step 4 (Android) ran before the move. It does not include `WidgetWork.kt`, `Widgets.kt`, `WidgetSettings.kt` or `ShoppingRunTest.kt` from `e373b7d6`. That commit changes no resources.
- The branch was then fast-forwarded to `ff41685d` to commit this report. `faa2781d..ff41685d` changes only files under `docs/`.

### Load rule

Two light commands (2c, 0 s, and 2d, 37 s) started at a 1-minute load of 166, which is above the 150 limit. After that, the runner waited automatically while the load was above 150 and refused to start under 8 GB free. No later step had to wait. Free disk never went below 18 GB.

## 1. Results at a glance

| Step | Commit | Exit | Result |
| --- | --- | --- | --- |
| 1 Rust workspace | `24d385f9` | 101 | 1488 passed, 1 failed (expected i18n), 4 ignored, with `--no-fail-fast`. The plain command stops after `urbudget-core --lib`. |
| 2a `npm run check` | `24d385f9` | 1 | Build OK. `test:ui`: 1423 passed, 13 failed (expected `catalog.test.ts`). `npm test` not reached. |
| 2b `npm test` (the rest of check) | `24d385f9` | 101 | 1058 passed, 1 failed (the same expected i18n test). The Tauri half is not reached; step 3 covers it. |
| 2c `npm run qa:data` | `24d385f9` | 0 | Plain QA budget written. |
| 2d `make-qa-budget.mjs --labeled` | `24d385f9` | 0 | Labeled budget at storage 4 / schema 3. |
| 2e `check-qa-budget.mjs` | `24d385f9` | 0 | 1 passed. |
| 3a Tauri tests | `24d385f9` | 0 | 12 passed, 0 failed, 3 ignored. |
| 3b Tauri release build | `24d385f9` | 0 | Built. |
| 4 Android lint + assemble | `24d385f9` | 1 | All four APK tasks built. `lintRelease` failed: 417 errors, all `MissingTranslation` (expected). |
| 4b Android lint at base | `6353eee2` | 0 | 0 errors, 852 warnings, 5 hints. |
| 5a iOS Release device build | `faa2781d` | 0 | BUILD SUCCEEDED, unsigned. CI run 50144064302 at `2ee226f7` also covers this. |
| 5b iOS tests, iPad simulator | `faa2781d` | 0 | 543 passed, 0 failed, 0 skipped. |
| 6 Sync harness | `faa2781d` (old builds at `6353eee2`) | 0, 0, 0 | Instances: 35 PASS. Legacy: 2 PASS. Checks with three older builds: 14 passed, 0 failed, 0 not run. |

**No product defect was found.** Every failure is the expected missing-translation gate in each catalog. Section 4 lists cleanup findings that the translation pass or the lead should know about.

## 2. Steps in detail

### Step 1: Rust, the whole workspace

**Command:** `cargo test --locked --manifest-path crates/Cargo.toml`, in the worktree root.

- **Commit:** `24d385f9`
- **Exit:** 101
- **Duration:** 107 s (includes compiling the local crates over cloned dependencies)
- **Load:** 48.7 → 75.1

Cargo stops after the first failing test binary. The run covered the `urbudget-android` binaries and then `urbudget-core --lib`: 1058 passed, 1 failed, 3 ignored.

To cover the rest, I also ran `cargo test --locked --manifest-path crates/Cargo.toml --no-fail-fast`:

- **Commit:** `24d385f9`
- **Exit:** 101
- **Duration:** 49 s
- **Load:** 50.3 → 30.0
- **Result:** 30 test binaries (including 4 doc-test binaries), 1488 passed, 1 failed, 4 ignored.

| Crate | Passed | Failed | Ignored |
| --- | --- | --- | --- |
| urbudget-android (lib 12; cross_platform 2; edit_budget 35; edit_cost 0; investments 2; language 1) | 52 | 0 | 1 (`one_edit_at_two_budget_sizes`, timing) |
| urbudget-core lib | 1006 | 1 | 2 (`benchmark_split_expansion`, `benchmark_large_import`) |
| urbudget-core integration (bank_edit_atomicity 5, bank_files 6, bank_transfer_targets 8, faults 1, funding_performance 0, language 4, loan_write_paths 5, review_area2 1, review_area4 4, sms_analysis 30, sms_import 4) | 68 | 0 | 1 (`funding_and_forecast_timings_on_fifty_thousand_transactions`) |
| urbudget-ios lib (the FFI crate) | 4 | 0 | 0 |
| urbudget-services (lib 339; assistant_import_transfers 4, language 3, loan_write_paths 1, review_area2 2, subcategory_proposals 2, sync_v2_library 7) | 358 | 0 | 0 |
| Doc tests (4 crates) | 0 | 0 | 0 |

**Failure:** `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`. **Expected.**

- It panics at `crates/urbudget-core/src/i18n/tests.rs:298` with "Arabic: missing translations". The list has 242 messages from `explain.rs`, `journey.rs`, `payee_rules.rs`, `workflows.rs`, `calendar.rs`, `labels.rs`, `runtime.rs`, `sync.rs` and others.
- The test stops at the first language, so the other 12 aren't listed.
- I checked the rest of the test: with the missing-translation assertion disabled in a temporary edit (reverted), it passes. So no `MESSAGES` entry is unused and the SERVER counts match. Once translations land, this test should pass with no other change.

### Step 2: Desktop

#### 2a. `npm run check`

**Command:** `npm run check`, in `desktop/`. This is `npm run build && npm run test:ui && npm test`.

- **Commit:** `24d385f9`
- **Exit:** 1
- **Duration:** 100 s
- **Load:** 26.9 → 193.3 (vitest workers plus other agents)

What ran:

- **Build:** passed.
  - `check:versions`: desktop 1.0.20 (com.localbudget.desktop).
  - `tsc -b` is clean.
  - `vite build` succeeded in 8.1 s, with one chunk-size advisory (`index-*.js` is 4.40 MB, 1.33 MB gzip). That advisory is not a failure.
- **`test:ui` (vitest 5.0.4):**
  - Test files: 124 passed, 1 failed (125).
  - Tests: 1423 passed, 13 failed (1436), 0 skipped.
  - The run printed no stderr warnings.
- **`npm test`:** not reached, because `&&` stops after `test:ui`.

**The 13 failures are expected.** They are `src/i18n/catalog.test.ts > translated catalogs > <language> > translates every string the code uses and has nothing unused`, once for each of ar, es, de, fr, pt-BR, ja, ko, it, tr, pl, ru, zh-Hans and zh-Hant.

- All 13 fail at `desktop/src/i18n/catalog.test.ts:116` (`expect(missing).toEqual([])`).
- Each locale is missing the same 460 strings, so vitest reported one identical error for all 13. Examples are `src/ActivityPopover.tsx:163`, `src/App.tsx:523` and `src/ui/privacy.tsx:103–316`.
- That assertion hides the next one, at `:118` ("nothing unused"). Section 4 item 1 covers what it would report.

#### 2b. `npm test`

Because check stopped before it, I ran `npm test` on its own, in `desktop/`.

- **Commit:** `24d385f9`
- **Exit:** 101
- **Duration:** 61 s
- **Load:** 123.7 → 179.6

`scripts/cargo.mjs` runs `crates/` first and stops when it fails, so `src-tauri` is never tested here.

- The result matches step 1's plain command: 1058 passed, 1 failed (the same expected i18n test), 3 ignored.
- On CI, `app.yml`'s "Test the native budget engine and storage" step will fail the same way until translations land.

#### 2c. `npm run qa:data`

**Command:** `npm run qa:data`, in `desktop/`.

- **Commit:** `24d385f9`
- **Exit:** 0
- **Duration:** under 1 s
- **Load:** 166 at start (see "Load rule" above)

It wrote `<worktree>/migration-qa/budget.sqlite3` (deleted afterwards): 8 accounts, 38 categories, 2491 transactions and 1089 assignments, 5.36 MB of JSON.

#### 2d. Labeled QA budget

**Command:** `node scripts/qa/make-qa-budget.mjs --labeled <scratch>/qa-labeled`, in `desktop/`.

- **Commit:** `24d385f9`
- **Exit:** 0
- **Duration:** 37 s
- **Load:** 166 → 105.5

What it reported:

- Without approval the edit was refused (`refusedWithoutApproval: "CONFIRM_UPGRADE:"`).
- The upgrade went from schema 2 to 3 and storage 3 to 4. The reasons given were subcategories, loanPlans, loanPayments and reconciledProtection.
- The result:
  - storage 4 / schema 3 / budgetSchema 3, valid, `updateRequired: false`;
  - 2498 transactions (7 more than the plain budget);
  - 7 subcategories and 19 labeled lines;
  - payee defaults with a child: 3; payee rules with a child: 2; schedule lines with a child: 3;
  - 1 loan plan and 1 loan charge;
  - 1 reconciled protection and 1 Forecast treatment.
- Food & Drinks in October: plain 1000, sc-coffee 500, sc-groceries 4000.

#### 2e. Headless QA budget check

**Command:** `node --test scripts/qa/check-qa-budget.mjs`, in `desktop/`.

- **Commit:** `24d385f9`
- **Exit:** 0
- **Duration:** 5 s
- **Load:** 88.2 → 82.7
- **Result:** 1 test, 1 pass, 0 fail, 0 skipped.

I did not run `npm run qa`, as instructed.

### Step 3: Tauri

#### 3a. Tauri tests

**Command:** `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml`

- **Commit:** `24d385f9`
- **Exit:** 0
- **Duration:** 136 s
- **Load:** 78.0 → 47.7
- **Result:** 12 passed, 0 failed, 3 ignored.
  - lib: 5 passed.
  - main: 0 tests.
  - `performance`: 1 passed (`generated_budgets_keep_the_accounting_invariant`), 3 ignored. The ignored ones are the timing benchmarks, which belong to the performance reviewer.
  - `updater_transport`: 6 passed.
  - Doc tests: 0.

There is one compiler warning: dead code `StoreInstallStatus` at `desktop/src-tauri/src/updates.rs:6`. It is built only by the `#[cfg(windows)]` Store paths, so it is unused on macOS. It is unchanged since `6353eee2`. This is not a defect.

#### 3b. Tauri release build

**Command:** `cargo build --locked --manifest-path desktop/src-tauri/Cargo.toml --release`

- **Commit:** `24d385f9`
- **Exit:** 0
- **Duration:** 210 s (a full release profile; the clone had no release artifacts)
- **Load:** 45.2 → 47.8
- **Result:** "Finished `release` profile [optimized]". It produced `target/release/urbudget`, a 45.6 MB Mach-O arm64 binary, with the same single warning as 3a.

This was a build check only: no bundle, no signing.

### Step 4: Android

#### 4. Lint and assemble

**Command**, in `android/`:

```sh
JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=$HOME/Library/Android/sdk NDK_HOME=$HOME/Library/Android/sdk/ndk/30.0.16248370 CARGO_INCREMENTAL=0 bash gradlew :app:lintDebug :app:lintRelease :app:assembleDebug :app:assembleRelease :app:assembleDebugAndroidTest --offline -PandroidAbis=arm64-v8a
```

- **Commit:** `24d385f9`. It does not include the shopping-run Android change (see "Commits").
- **Exit:** 1 (BUILD FAILED in 14m 57s; 130 tasks executed)
- **Duration:** 897 s, including the release Rust engine for aarch64-linux-android
- **Load:** 23.3 → 203.8

**What was built:** all four assemble tasks succeeded before `lintRelease` failed.

| Output | Size | Native libraries |
| --- | --- | --- |
| `apk/debug/app-debug.apk` | 60.2 MB | `lib/arm64-v8a` only (`liburbudget_android.so` 27.1 MB) |
| `apk/release/app-release-unsigned.apk` | 36.2 MB | `lib/arm64-v8a` only, R8 minified |
| `apk/androidTest/debug/app-debug-androidTest.apk` | 1.6 MB | n/a |

**ABIs.**

- Only **arm64-v8a** was built here.
- CI (`android-native.yml`, job `android`) uses the default `arm64-v8a,x86_64` (`android/app/build.gradle.kts:10`), with Rust targets `aarch64-linux-android` and `x86_64-linux-android`.
- CI's `sync-lifecycle` job builds x86_64 debug only (`-PandroidAbis=x86_64 -PrustDebug=true`).
- This Mac has no `x86_64-linux-android` Rust target installed.

**Signing.**

- The release build asked for no key. With none of the four `URBUDGET_ANDROID_*` variables set, `build.gradle.kts:46–55` creates no upload signing config, and `assembleRelease` writes an unsigned APK.
- CI's push builds work the same way.
- No keys were looked for or used.

**Lint.** `lintDebug` and `lintRelease` reported the same result: **417 errors, 869 warnings, 6 hints**. The debug and release SARIF files are byte-identical.

**Errors: all 417 are `MissingTranslation` (expected).**

- Each is a key in `android/app/src/main/res/values/strings.xml` that is missing in all 12 lint locales: ar, de, ru, ko, pt, ja, it, fr, pl, zh, es and tr. Lint counts `zh` once for Hans and Hant.
- The first is `strings.xml:3582` `guide_reminder_when`.
- None of the 417 keys exists at `6353eee2`. They are all new English awaiting translation, not dropped translations.
- `lintRelease` is what failed the build. `lintDebug` did not run as its own task, but its report task (`lintReportDebug`) did.
- CI runs `:app:lintDebug :app:lintRelease`, so the Android CI job will fail until translations land.

**Warnings against the base `6353eee2`.**

The project has no lint baseline file. So I ran the base's lint in a detached worktree (step 4b): **852 warnings, 5 hints, 0 errors**. The candidate has **869 warnings (+17), 6 hints (+1)**.

| ID | Base | Candidate | What changed |
| --- | --- | --- | --- |
| MissingQuantity | 700 | 704 | One new plural, `report_cash_covers`, has no `many` in es, fr, it and pt-BR. It is at `values-es/strings.xml:3309` and at the same place in each of those locale files. The other 175 plurals per locale already lack `many`. |
| UseKtx | 63 | 69 | `NativePreferences.kt` +5 and `SavedViews.kt:49` +1 (`SharedPreferences.edit` KTX). |
| UnusedResources | 3 | 10 | Six strings that the base used are now unreferenced: `account_exists` (`strings.xml:855`), `category_delete_confirm_required` (:665), `guide_reminder_detail` (:287), `loan_pay_by_needed` (:1297), `loan_planner_note` (:1324) and `widget_all_clear_detail` (:3330). One new string is never referenced: `inspect_details` (:3553, added in `0f808a3c`). |
| AutoboxingStateCreation (hint) | 4 | 5 | `ui/BudgetSheets.kt:517`: prefer `mutableLongStateOf`. |
| All other IDs | | | Unchanged (UnusedAttribute 57, ModifierParameter 5, ObsoleteSdkInt 5, and so on). |

**Kotlin compiler warnings.** The candidate has 13 unique warnings against the base's 12. Two are new:

- `ui/ReportsScreen.kt:353:29` "Condition is always 'true'". The `place != null` check is redundant, because `info` comes from `place`. This is harmless.
- `androidTest/.../BudgetViewModelFailureTest.kt:37:9`: an override `has(name: String)` with nullability that doesn't match its parent's.

#### 4b. Android lint at the base

**Command:** `bash gradlew :app:lintDebug :app:lintRelease --offline -PandroidAbis=arm64-v8a -x buildRustEngine --continue`, with the same environment, in `<scratch>/base-6353eee2/android` (`git worktree add --detach … 6353eee2`).

- **Commit:** `6353eee2`
- **Exit:** 0
- **Duration:** 191 s
- **Load:** 37.9 → 15.8
- **Result:** 0 errors, 852 warnings, 5 hints, the same for debug and release.

I skipped `buildRustEngine` because lint never reads the native library. The Gradle build files are identical at the base and the candidate.

### Step 5: iOS

These ran at `faa2781d`.

#### 5a. Release device build

**Command:**

```sh
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -configuration Release -destination 'generic/platform=iOS' -derivedDataPath <scratch>/ios-dd CODE_SIGNING_ALLOWED=NO build
```

- **Exit:** 0
- **Duration:** 272 s
- **Load:** 38.5 → 11.9
- **Result:** BUILD SUCCEEDED. It produced `Release-iphoneos/UrBudget.app` (87 MB) with `PlugIns/UrBudgetWidgets.appex`.

This ran before the lead's message arrived. CI run 50144064302 (`ios-native` on `lead/merge` at `2ee226f7`) covers it as well. Its product code is identical to `faa2781d`.

The build produced 10 unique Swift warnings and no errors:

- **Swift 6 isolation:** "main actor-isolated static property can not be referenced from a nonisolated context; this is an error in the Swift 6 language mode". It appears at:
  - `Widgets/UsualPurchases.swift:39:43` (the default argument `store: BudgetStore = .live` in `add(…)`). This line is new since the base (`ae1d2d70`).
  - `Widgets/UsualPurchases.swift:81:56` (the same default in `undo`; from the base);
  - `App/UrBudgetApp.swift:401:23`, `:401:45` and `:405:55` (from the base).
- **Unused results:** `UI/PageLoading.swift:238`, `:281` and `:283`: the results of `withTransaction` and `withAnimation` are unused (from the base).
- **Other:**
  - `Screens/Reports/ReportsView.swift:381:13`: `ReportOverviewModel?` is implicitly coerced to `Any` in the `Page` compute closure (from the base).
  - `Screens/Planning/LoanPlannerView.swift:80:32`: a trailing closure that could be read as the statement's body (new).

None of these fails the build in the project's current language mode.

#### 5b. Test suite on an iPad simulator

**Command:**

```sh
xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=26BE2006-582D-4AB8-BCED-781F29D6E83B" -derivedDataPath <scratch>/ios-dd -resultBundlePath <scratch>/ios-ipad.xcresult -IDEBuildingContinueBuildingAfterErrors=YES CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test
```

The flags match `ios-native.yml`.

- **Exit:** 0
- **Duration:** 175 s
- **Load:** 58.5 → 263.0
- **Result:** TEST SUCCEEDED. The xcresult reports 543 passed, 0 failed, 0 skipped and 0 expected failures. The scheme has one testable target, `UrBudgetTests`, with no UI tests.

**Simulator.**

- I created `rc-a65f-iPad-release-checks`, an iPad Pro 11-inch (M5) on **iOS 27.0 (24A434)**, and deleted it afterwards.
- The newest runtime, iOS 27.1 (24A94425), supports only one device type, "iPhone Duo". `simctl create` refuses iPad types on it ("Incompatible device"), so 27.0 is the newest runtime with an iPad.
- No existing simulator or device was used or touched.

### Step 6: Sync harness

Every run used the local Worker from `web/scripts/sync-v2-local.mjs` on 127.0.0.1. The default ports 8789 and 8790 were free, and nothing was left listening afterwards. All accounts were synthetic `@example.test` addresses.

**Current build:** `cargo build --locked --manifest-path crates/Cargo.toml -p urbudget-services --example sync_qa`

- **Commit:** `faa2781d`
- **Exit:** 0
- **Result:** "Finished … in 0.31s". The binary was already current from step 1's test build, and the `crates` tree is identical at both commits.
- **sha256:** `a0836fab…7adf`

**Older builds.**

- `desktop-v1.0.20`, `ios-v1.0.10` and `android-v1.0.11` all resolve to `6353eee2` (crates tree `a9dd7e94`).
- I built once, in the detached worktree `<scratch>/base-6353eee2` with its own target directory:
  - **Command:** the same `cargo build`
  - **Exit:** 0
  - **Duration:** 18 s
  - **Load:** 87.2 → 63.2
- I copied that binary (APFS clone) to three distinct paths: `sync_qa-desktop-v1.0.20`, `sync_qa-ios-v1.0.10` and `sync_qa-android-v1.0.11`. All three have sha256 `35de804d…592b`.
- That hash differs from qa-tooling.md's `31155e8d…`. A debug build embeds its absolute paths, so the same tree built in another folder gives different bytes.

#### 6a. Instances, 300 rounds

**Command:** `node scripts/sync-v2-instances.mjs --rounds 300`, in `web/`.

- **Exit:** 0
- **Duration:** 130 s
- **Load:** 54.3 → 13.4
- **Result:** 35 PASS, 0 FAIL. This includes "900 deterministic independent device edits converge without loss" (29.4 s).

#### 6b. Instances, legacy

**Command:** `node scripts/sync-v2-instances.mjs --legacy`, in `web/`.

- **Exit:** 0
- **Duration:** 22 s
- **Result:** 2 PASS:
  - "native legacy ciphertext and ancestry migrate without duplicate identities";
  - "an account still on protocol 1 can reset its passphrase while activation is on".

#### 6c. Checks with the three older builds

**Command:** `node scripts/sync-v2-checks.mjs --old <scratch>/old/sync_qa-desktop-v1.0.20 --old <scratch>/old/sync_qa-ios-v1.0.10 --old <scratch>/old/sync_qa-android-v1.0.11`, in `web/`.

- **Exit:** 0
- **Duration:** 39 s
- **Load:** 23.0 → 17.3
- **Result:** `SUMMARY 14 passed, 0 failed, 0 not run`.

There were no `NOT RUN <id>` lines, because every check that needs an older build had one. The table gives every check's line. The "not run" items are the harness's own sub-lines.

| Check | Result | Protocol | Devices | Not run (as printed) |
| --- | --- | --- | --- | --- |
| X01 | PASS (2.4 s) | 2 | desktop, phone: current | — |
| A27 | PASS (1.1 s) | 2 | current | Keep as a subcategory (opt-in conversion) is brief 03b's and not in this build. |
| X23 | PASS (3 s) | 2 | desktop current; older = `sync_qa-android-v1.0.11` | — |
| A11 | PASS (2.2 s) | 2 | desktop, phone, tablet: current | Simultaneous loan repayments: see X13's race. |
| A35 | PASS (1.2 s) | 2 | current | Whole-version fallback with competing labels (discarded merge, no false note): the existing "whole-budget fallback" scenario covers the fallback without labels. |
| A29 | PASS (1.7 s) | 2 | current | — |
| X03 | PASS (1.4 s) | 2 | desktop, phone, tablet: current | A conflicting goal, schedule or parent: X19 (goal membership) and A29 (parent and child pairs). |
| **X13** | **PASS (2.7 s)** | 2 | current | 350 and 450 schedules with a 350 minimum, late scheduled extras, skip, reversal, undo, rematch and Fresh Start of partials: engine cases in `shared/fixtures/loan-writes.json` (brief 05). |
| X19 | PASS (3.4 s) | 2 | current | Cancel in the review UI and the follow-up "share X and Y" edit with its own confirmation and Undo: client screens (brief 06). |
| X21 | PASS (1.4 s) | 2 | current | Moving a legacy charge, two components on one date, a statement imported in both orders, and a deleted estimate with a later partial: engine cases in `loan-writes.json` (brief 05) and bank import paths (brief 04). |
| X18 | PASS (1.1 s) | 2 | current | — |
| A19 | PASS (3.5 s) | 2 | phone1, phone2, desktop current; older = `sync_qa-desktop-v1.0.20` | Clearing an incompatible child when a rule moves to another parent: the service stored the whole-budget save as sent; plan line 167 puts the clear in each app's rule save, so it needs the apps' rule forms. |
| A15 | PASS (4 s) | 2 | updated current; older = `sync_qa-ios-v1.0.10`, then current; older-stays = `sync_qa-desktop-v1.0.20` | Repairing orphaned historical fields on a supported device: no repair action exists in this build. |
| X02 | PASS (2.7 s) | 2 and 1 | updated current; older = `sync_qa-android-v1.0.11`, then current; legacy desktop and phone current | Old "Keep local" after migration, joining later, an old open SQLite connection and a pending upload receipt: with an older build they need the devices. |

The X13 race failed in qa-tooling.md's run. It now passes: "a full offline posting raced against the part payment keeps both payments and one charge after sync; syncing again changes nothing".

I didn't run `web` `npm run check` or `scripts/sync-v2-protocol.mjs`. CI's `sync-v2.yml` runs them, and they weren't on my list.

## 3. Not run, and why

- **Windows.**
  - `sync-v2.yml` runs the harness on `windows-latest`, and `app.yml` builds and tests the desktop app on Windows. Nothing here ran on Windows.
  - That includes the Windows-only Store update paths, such as `StoreInstallStatus`.
- **Linux.**
  - `app.yml`'s Ubuntu job: WebKitGTK build, `npm test`, `tauri build --debug --no-bundle`.
  - The real-keyring test (`--features keyring -- --ignored keyring`).
- **Android, other ABIs and the JDK.**
  - Only arm64-v8a was built. x86_64 (CI's default second ABI and the sync-lifecycle emulator's ABI) was not built, and its Rust target isn't installed here.
  - The `preview` variant (`workflow_dispatch` only) was not built.
  - The build used JDK 21; CI uses 17.
- **Android at the newest commit.** Step 4 ran at `24d385f9`, before the shopping-run Android change in `e373b7d6`.
  - That change touches `WidgetWork.kt`, `Widgets.kt` and `WidgetSettings.kt` and adds `ShoppingRunTest.kt`.
  - Its lint and R8 release build are not verified here. Its unit test is in the lead's `:app:testDebugUnitTest`.
  - I can rerun step 4 at the current head if wanted, which takes about 15 minutes.
- **Device UI.**
  - Android instrumented tests: only the test APK was built.
  - CI's Android sync-lifecycle emulator run.
  - Any physical iPhone or Android device.
  - The desktop app through `npm run qa` (another agent is driving it).
  - Widgets on a home screen.
  - The cross-device walkthrough in plan section 12.
- **iOS.**
  - The iPad suite ran on iOS 27.0, not 27.1, which has no iPad device types.
  - iPhone simulator tests, catalog coverage and `check-translations.mjs` are the lead's and CI's.
- **Performance.** The ignored timing tests in steps 1 and 3 belong to the separate reviewer.
- **Older apps' screens.** The sync checks exercise older `sync_qa` runtimes, not the released apps' UI. See the "Not run" column above.

## 4. Findings for the lead

No defect blocks the release apart from the expected translation gate. That gate fails in four places until translations land:

- Rust `i18n` (242 messages in Arabic);
- desktop catalogs (460 strings × 13 locales);
- Android lint (417 keys × 12 locales; this fails CI);
- the desktop `npm test` and CI gate that depend on these.

These findings should be handled in the translation pass or as cleanup:

1. **The desktop catalogs have 3 stale entries in every locale.**
   - The missing-translation assertion hides them today. With it disabled (a temporary test copy, deleted afterwards), `catalog.test.ts:118` ("nothing unused") fails in all 13 locales on:
     - `"Budget accounts"` (`desktop/src/i18n/ar.ts:1283`);
     - `"Only a sandbox: nothing here changes your budget or the loan's details. …"` (`ar.ts:1652`);
     - `"To pay it off by {month}, pay {amount} a month: {more} more than now, tried below as the extra."` (`ar.ts:1742`).
   - The code used all three at `6353eee2`. The first two were removed. The third was reworded, at `desktop/src/LoanPlanner.tsx:270`.
   - **Likely cause:** English changes that left the old catalog keys behind. Unless the translation pass removes them, the test will still fail after translation.
   - The Rust i18n test has no unused entries (checked the same way).
2. **Android: 7 new unused strings.**
   - Six strings lost their last reference since the base: `account_exists`, `category_delete_confirm_required`, `guide_reminder_detail`, `loan_pay_by_needed`, `loan_planner_note` and `widget_all_clear_detail` (lines in step 4).
   - `inspect_details` (`strings.xml:3553`, added in `0f808a3c`) is never referenced, but it is among the 417 keys queued for translation.
   - **Likely cause:** UI rewording or removal that left the resources behind. Lint reports these as warnings only.
3. **Android: the new plural `report_cash_covers` has no `many` form** in es, fr, it and pt-BR (`values-es/strings.xml:3309` and the matching lines). This follows the existing pattern: 175 other plurals per locale already lack it. It is a warning only, but the translation pass could add `many` for all of them.
4. **iOS: Swift 6 isolation warnings in new widget code.**
   - `ios/UrBudget/Widgets/UsualPurchases.swift:39` (new in `ae1d2d70`) and `:81` use the main-actor `BudgetStore.live` as a default argument in a nonisolated `static func`.
   - This becomes an error in Swift 6 language mode. It is not a problem in the current mode.
5. **Minor compiler notes.** These are not defects:
   - `android/.../ui/ReportsScreen.kt:353` has a redundant `place != null`.
   - `BudgetViewModelFailureTest.kt:37` has an override whose nullability doesn't match its parent's.
   - `ios/.../LoanPlannerView.swift:80` has a trailing closure that could be read as the statement's body.
6. **Gate ordering.** `npm run check` chains its steps with `&&`, and `scripts/cargo.mjs` stops at its first failure. So while the expected i18n failures exist, the desktop `npm test` never reaches `src-tauri`, and check never reaches `npm test`. I ran each part separately (2b, 3a) so that nothing went untested.

## 5. Clean-up

All of these were deleted:

- the clones in this worktree: `crates/target`, `desktop/node_modules`, `desktop/src-tauri/target`, `android/app/build` (with its `rust-target` clone) and `web/node_modules`;
- the build outputs in this worktree: `android/.gradle`, `desktop/dist`, `desktop/src-tauri/gen`, `desktop/tsconfig.tsbuildinfo`, `migration-qa/` and `web/.wrangler/`;
- the scratch base worktree `base-6353eee2` (removed with `git worktree remove`) and its target directory;
- the scratch Xcode DerivedData and xcresult, the older `sync_qa` copies and the labeled QA folder;
- the simulator `rc-a65f-iPad-release-checks`.

Nothing was pushed, `main` was not touched, and `gradlew --stop` was never run.

The per-step logs (commands, commit, timestamps, load and exit) are kept in `/private/tmp/claude-501/s/413010836062/scratchpad/rc-a65f/logs/`, which the system may clear.
