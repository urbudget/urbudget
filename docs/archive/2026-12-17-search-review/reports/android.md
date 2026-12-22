# Search UrBudget · Android report

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/android/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

Request 57 · Android phones, tablets and folds · branch `worktree-agent-a9473235f61c3e9c2` (lead/search `3705803c` merged in: the matcher and the search engine) · S05 base `de282f1f` · [Engine contract](../../../plans/2026-12-17-search-review/contract.md) · [Register contract](../../../plans/2026-12-17-search-review/register-contract.md) · [Inventory](../inventory/android.md) · [Captures](../captures/android/list.md)

## What I built

- **Search session client** (`search/SearchWire.kt`, `search/SearchSession.kt`). Engine contract 2: `search_open`, `search_query`, `search_refresh`, `search_sources`, `search_resolve`, `search_close`. Every page is bound to session, request, context key and language epoch; an earlier or other-context reply, `SEARCH_STALE_REQUEST:` and `SEARCH_STALE_CONTEXT:` are dropped, never shown. The context carries the privacy state and the handler list, never the query. `ClientAttention` sends the phone's own groups in Rust's `ClientAttentionState` shape (`bankMessages`, destination `bankMessages.pending`); the budget's attention groups and counts are the engine's, never counted again in Kotlin.
- **One session per window** (`ui/SearchViews.kt`, `SearchController`, `SearchHost`), hosted in `UrBudgetApp` above Welcome and the keyed `BudgetContent`. It closes on a budget or profile switch and on lock, refreshes after a revision change, resolves a result before opening it, and ends 60 s after leaving the app (a timer started on leave; resume within the minute refreshes before uncovering).
- **Launchers.** `SearchLauncher` (48 × 48 dp, “Search UrBudget”) is the last button of every browsing bar through `PhoneTopBar`: Budget, Transactions, Accounts, Reports, pushed pages, read-only sheets and Welcome. It is top left in RTL, and TalkBack follows the layout. The More sheet has a header with the magnifier at the trailing edge. On a compact Budget bar (under 480 dp) the assistant goes into ⋯ and Help into Views: Views, the month and its arrows, ⋯, Search, one row. The month keeps a full accessible label. The register's magnifier became the sliders button “Search and filter transactions”. Beside a split page only the browsing pane's bar has Search: Reports' detail, or the register's list when its detail is a hint. The split register's bar puts the assistant in ⋯ so the title keeps its room. Ctrl+K opens search from a hardware keyboard (`MainActivity.dispatchKeyEvent`). The Payees field offers “Search all of UrBudget”; Help and the glossary offer “Search Learn”.
- **Search screen.**
  - Full screen on a phone. On a large screen it is a bounded panel: at most 640 dp, at the window's start, ending at a vertical hinge's start when the device reports one. It is a dialog window, so it opens above any sheet or dialog.
  - The field is focused, and the keyboard comes up unless a hardware keyboard is present. Back hides the keyboard, then closes Related, then the open group, then search. Close ends both.
  - Scopes are All, Transactions, Budget, Go to and Learn. There is a zero-query view.
  - Results: best match first, then groups of three that open in place, and “See all matching transactions”. Related is its own control, labelled by its state (“Related” / “Hide related”), never the row's tap.
  - The interpretation shows both period ends. Suggestions apply nothing until chosen.
  - Loading, no matches, partial and unavailable are separate states; a partial source never reads as an all-clear.
  - Answers are worded on the phone from the sentence IDs and figures, with `<plurals>`; attention answers have one plural per kind.
  - Undo and Redo found by search only ask.
- **Routing** (`search/SearchRoutes.kt`, `BudgetContent.applySearch`). There is a handler for every Android key in `search-destinations.json`. Record routes take ids, never labels. Reports keep their period. Learn items open as previews that save no progress (`LearnScreen(preview)` skips `markLessonDone`). Settings anchors scroll to their row.
  - Back from a result restores the query, scope, open group and scroll. Close returns to the origin page.
  - Focus (`RegisterTarget` exact focus) only scrolls to, highlights and expands lines; it never selects or opens an editor.
  - Ids are authoritative over chips, and an empty id list is an empty view.
- **Register on the shared matcher** (`search/RegisterReads.kt`, `TransactionsScreen.registerContent`).
  - Membership and matched lines come from `register_query` on a prepared handle. Rendering, sort and the account's side stay local (`RegisterIndex.select`). Handles go on a revision change (the old one stays until the new one answers), a budget switch, lock, and 60 s in the background. `REGISTER_NO_INDEX:` prepares again once. An engine without register reads leaves the register to its own matching.
  - The register's states are missing, loading, empty and stale. Stale withholds amounts, and bulk actions and export wait.
  - “Save view” refuses a list of transactions from search. A pill counts carried chips the register has no control for.
- **Saved views schema 2** (`SavedViews.kt`, `RegisterQueries.kt`).
  - The list stays version 1. Schema 1 is read in memory and never rewritten until saved, updated, renamed or repaired; that covers both the phone's and the desktop's schema 1, which keeps `predicates {text, terms}`.
  - Schema 2 is written as the contract's sorted, compact bytes, with no `dates` for all dates and unknown fields kept at every level.
  - A view read from the store and not changed is written back with its stored bytes, which covers the newer schemas.
  - A newer schema is listed with “A newer version of UrBudget saved this view. Update UrBudget to open it.” and no repair. Repair is offered only for understood problems.
- **Privacy.**
  - Amounts are hidden from the first frame, and reveals are per field until leaving. A memo match shows “Matched memo”.
  - Search covers itself on pause. The recents thumbnail is turned off while search is open or amounts are hidden: `setRecentsScreenshotEnabled(false)`, API 33 and later. Below API 33, search's own cover is drawn on pause. No `FLAG_SECURE`.
  - Query text and ids are never in saved instance state or `rememberSaveable`. The register's handoff blocks the saveable registry.
- **On the engine** (since the merge of `3705803c`). Search asks the shared service's `search_*` commands; the stand-in is kept for unit tests and debug previews only. Running Android's client against the engine found these, all fixed on the Android side (`cc7a3f37`, `6246ccd5`):
  - The engine knows a budget by its library id, the phone's state by its database path. Search's context and the bank-messages attention summary now send the library id (`library_snapshot`'s `activeId`, read off the main thread as a session opens). Before, every budget read as unavailable and the phone's attention group was dropped as another budget's.
  - Five sentence IDs weren't worded: `howItAddsUp`, `cardPayment` (and its short variant), `shortBillsUnknown`, `extraPayment` (with and without a regular payment), `nothingNeedsAttention`. `loanOwed` now reads the totals, `billsDue` its total's count, `refunds` its count, and a payee's choice names its categories (figure subjects carry ids, never names). `AnswerRoles` lists the figure roles each sentence reads; the device test checks every answer the engine gives against it.
  - Related roles `moves` and `payCard` had no title. A choice's tap now follows its `answer` link (the question asked about the one chosen).
  - While the budget's index builds, the budget source is `loading`: the screen says so and asks again every 250 ms, for about 30 s at most.
  - Typing on into a question, a half-typed last word (“this mo”) can leave only Learn; the finished question puts its answer and groups above Learn, and the keyed list held on to Learn's row, so the answer sat out of sight above it. A page for another question now starts at the top (`requestScrollToItem(0)` before the list measures it). Seen on the emulator; the new UI test failed without the fix and passes with it.
- **Debug only:** `src/debug/.../SearchDouble.kt` is a typed stand-in of contract 2 over the open budget (`--ez searchDouble true`), for previews and captures 01–17. It never ships: it is in the debug source set and installed by reflection.

## Interfaces I depend on

| Interface | Where | State on this branch |
| --- | --- | --- |
| Engine search contract 2 (`search_*`, `SearchPage`, `ClientAttentionState`, sentence IDs) | `contract.md`, `crates/urbudget-core/src/search/contract.rs`, `crates/urbudget-services/src/search.rs` | Merged (`21d7db69`, lead/search `3705803c`). The app runs on it; `SearchEngineDeviceTest` (5) and `SearchEngineUiTest` (3) run Android's client against it on the device. Unit tests keep typed doubles. |
| Register reads (`register_prepare`, `register_query`, `register_release`) | `register-contract.md` section 3; `shared/fixtures/search-register.json` | Merged (`12775f66`, lead/search `4b3edada`). The register uses them; `RegisterMatcherFixtureTest` runs every fixture case through `RegisterReads` on the device, and the S05 check times them. |
| Register query (section 2) and saved views schema 2 (section 4) | `register-contract.md`, `shared/fixtures/saved-views-v2.json` | Merged; Android passes the fixture (6 tests). |
| Destination registry | `shared/fixtures/search-destinations.json` | On the unit-test classpath; the route test reads it. |
| Needs-a-category read and attention | `reports/shared-reads.md` | `RegisterTarget.needsCategory(day)` dates a count's list through its day; search's attention routes carry the engine's `transactionIds` (ids win). The plain “Needs a category” place sends the chip alone, on any date, as the desktop's chip does (matcher `ad962d95`). |

## Files other agents own that I changed

- `ios/UrBudget.xcodeproj/project.pbxproj`: merge resolutions only. `7fd9de63` took `dbc1f901`'s copy plus the `RegisterTypingBenchTests.swift` lines. `0d3c9a39` took the matcher's copy, which has the same files with the matcher's IDs. `e8d54df0` (lead/search at `99e7f70f`) and `12775f66` (at `4b3edada`) took lead's copy; both sides list the same 314 build files. `21d7db69` (at `3705803c`) merged without conflicts.
- `android/.../ui/App.kt`: the search host, `applySearch` for every route, the return path, the providers for saved views and attention, the compact bar's assistant in ⋯, and Welcome's launcher. Since the engine: `engineBudgetId()` (the library id) for search's context and the attention summary.
- `android/.../ui/BudgetScreen.kt`: `BudgetRequest` month and page, the requests search opens, and the compact bar (`LocalCompactBar`, Help in Views under 480 dp).
- `android/.../ui/Design.kt`: `PhoneTopBar` appends the launcher.
- `android/.../ui/Adaptive.kt`: `ListDetail(searchInList)`, so that only the browsing pane has Search.
- `android/.../ui/Components.kt`: the month's accessible label.
- `android/.../ui/LearnViews.kt`: previews and “Search Learn”.
- `android/.../ui/MoreScreen.kt`: the Settings anchors.
- `android/.../ui/PayeeScreen.kt`: “Search all of UrBudget”.
- `android/.../ui/ReportsScreen.kt`: `ReportRequest`.
- `android/.../ui/TransactionsScreen.kt`: the matcher path, states, the sliders button and the handoff.
- `android/.../ui/SavedViewsSheet.kt`: rename passes names.
- `android/.../RegisterIndex.kt`: `select`, `entry` and `sorted`.
- `android/.../MainActivity.kt`: recents, Ctrl+K and the debug double.
- `android/.../res/values/strings.xml`: the block “Search UrBudget (Request 57)”.
- `android/.../test/.../SavedViewsTest.kt`: assertions read the schema 2 shape. The intent is unchanged; the schema 1 problem checks build their view with the base decoder.
- `android/.../test/.../ui/PageLoadingGuardTest.kt`: allowlist entries with reasons for search's waits, including `SearchViews.kt: delay(BUILD_WAIT_MS)` (asking again while the index builds).

## Checks (Android)

Environment for everything below: Apple M4 Pro, 14 cores, shared with other agents. Host JVM 21 (`/opt/homebrew/opt/openjdk@21`). Emulator `emulator-5570` is my own AVD `search_agent_fold` (Pixel 9 Pro Fold, Android 37, arm64), with the test copy `app.urbudget.search`.

| Check | Input | Expected | Actual | Tests | Command | Status |
| --- | --- | --- | --- | --- | --- | --- |
| S01 matcher | The shared fixture `search-register.json` (55 cases: words in any order, split payees, Arabic and Arabic-Indic digits, amount bounds and chips, payee and quoted text, dates, kinds, schedules); the review's ten examples; zero ids; deletions | The register's count, receiving rows, members and matched lines are the matcher's, on every account the case names; `>` and `<` strict, `>=` and `<=` inclusive; ids win; `[]` is an empty view | On the device's real matcher: every case as the fixture says; `RegisterIndex.select` keeps exactly the matcher's members on the account's side | `RegisterMatcherFixtureTest` (device, real matcher); `RegisterReadsTest` (9), `SearchRoutesTest.idsAreTheWholeMembershipAndAnEmptyListIsAnEmptyView`, `focusIsInspectionOnlyWithItsLines` (unit, doubles) | `am instrument -w -r -e class app.urbudget.nativeapp.RegisterMatcherFixtureTest app.urbudget.search.test/androidx.test.runner.AndroidJUnitRunner` | **Passed on the real matcher** (17 Dec 21:18, again 21:35 and 21:42). Pagination and whole-receipt export aren't tested separately. |
| S02 transfers | Fixture cases on Savings (Reserve, Vault, blue cleared/uncleared, the side's total, a leg's own amount) and Checking · Vault | Reserve opens only the 30 leg; per-leg clearing; the sending side keeps the receipt's memo | As the fixture says, on the real matcher: matched legs are the lines the register expands and highlights | `RegisterMatcherFixtureTest` (device); `RegisterReadsTest.reserveOnSavingsMatchesOnlyThe30Leg` (unit); existing `RegisterDisplayTest` for running balances | as S01 | **Passed on the real matcher.** Reconciliation, bank matching and running balances: no code change; their existing tests run in the full suite. The drawn highlight isn't under a test. |
| S03 saved views | `saved-views-v2.json` (4 byte cases, schema 1 list, rename, schema 3); phone schema 1 from the base decoder | Contract bytes; schema 1 read in memory, bytes unchanged on save; rename writes schema 2; newer kept as found; downgrade survives | As expected | `SavedViewsFixtureTest` (6), `SavedViewsV2Test` (9), `SavedViewsTest` (14) | as above | Passed |
| S04 attention (Android's part) | Two bank messages waiting, sent as the phone's attention summary | The engine shows them in its attention answer with the phone's count; the group opens the bank messages page by `bankMessages.pending`; valid when chosen | As expected | `SearchEngineDeviceTest.bankMessagesWaitingAreTheEnginesAttentionGroupAndOpenTheirPage` | as S07–S10 | **Passed on the engine.** The budget's own groups and counts are the engine's (S04 is its check). |
| S05 register typing | Search workload (50,611 transactions, sha256 `6b267b9c…`), 52 keystrokes | Candidate p95 no worse than base | Medians: base p50 856.5, p95 2698.5 ms; candidate p50 87.2, p95 356.6 ms (3 rounds each, interleaved) | `RegisterTypingDeviceCheck` (on the device, opt-in) | See “S05” below | Passed on emulator-5570 under host load 138–739; 16 of 52 keystrokes count differently (not itemized) |
| S06 reach | Every bar; RTL; More sheet; compact Budget; Welcome; fold | Magnifier last, 48 dp, top left in RTL; one compact row | As expected on the emulator; captures 01–17 | `SearchUiTest.theMagnifierIsTheBarsLastButtonAndA48dpTarget`, `inArabicItIsAtTheTopLeft`, `itOpensAndCloseEndsTheSession` | `am instrument -w -r -e class app.urbudget.nativeapp.ui.SearchUiTest app.urbudget.search.test/androidx.test.runner.AndroidJUnitRunner` | Passed (6 of 6, rerun at `e86b5ff4` after the Mac restart, and with the engine's build at `6246ccd5`). Captures 01–17 are on the stand-in, 18–19 on the engine. Ctrl+K, thumb reach, editor guards and tours are not tested. |
| S07–S10 answers on Android | 17 questions on the engine's fixture budget: spent, left, how it adds up, balance, payee today, refund, card payment, bills due and short, did I pay, loan payoff, owed, extra payment, holding value, attention, last month | Every answer the engine gives is worded on the phone from its sentence ID with the figures that sentence reads; a choice asks about the one chosen (its `answer` link); nothing applied until chosen | As expected on the engine: every best match has an answer or choices, every sentence ID is in `AnswerRoles` with its roles present, every choice has an answer link. On screen: “3 transactions” and 64.20 for groceries in December 2026 | `SearchEngineDeviceTest.everyAnswerIsOneThePhoneWordsWithTheFiguresItReads`, `SearchEngineUiTest.onTheEngineAnAnswerIsWordedHereFromItsSentence`; `SearchSessionTest.aPageReadsAnswersFiguresAndStates` (unit) | `am instrument -w -r -e class app.urbudget.nativeapp.SearchEngineDeviceTest,app.urbudget.nativeapp.ui.SearchEngineUiTest app.urbudget.search.test/androidx.test.runner.AndroidJUnitRunner` | **Passed on the engine** (display and wording). The figures themselves are the engine's (S07–S10 are its checks); only the spent answer's figures are compared with the screen. Plural forms other than English aren't exercised. |
| S11 destinations | Every Android key in the registry, with required and all args; every destination the engine returns for 20 queries on its fixture budget | A handler and a route for each; the engine's Android keys are exactly the phone's handlers; previews save nothing | As expected: the engine's Android keys equal `SearchRoutes.HANDLERS`; every returned destination has a handler and opens something | `SearchEngineDeviceTest.everyDestinationTheEngineReturnsHasAnAndroidHandlerAndRoute` (device); `SearchRoutesTest` (9, unit; `attentionGroupsOpenByTheirKeys` checks a Needs-a-category count opens its ids and a range ending on its day) | as S07–S10 | **Passed on the engine** (route level). A preview never advancing progress is in code (`LearnScreen(preview)`), not under a test. |
| S12 navigation and freshness | Stale context, debounce, revision, budget switch, return path, Back order; on the engine: a refresh to another month, a late reply, close | Stale replies dropped; budget switch ends; Back restores query, scope, group and scroll; a new question shows its answer at the top | As expected | `SearchEngineDeviceTest.refreshLanguageAndCloseLeaveNothingStale`, `SearchEngineUiTest.aFinishedQuestionShowsItsAnswerAtTheTopAfterAHalfTypedOne` (device, engine); `SearchControllerTest` (11), `SearchSessionTest` (13) (unit); `SearchUiTest.backCollapsesRelatedBeforeItCloses` (device, stand-in) | as S07–S10 | **Passed on the engine** for refresh, late replies, close and the list's top; Back order and the return path passed on the stand-in only. Crossing midnight and sync during a slow query aren't covered. |
| S13 language and access | Language epoch; RTL; plurals; TalkBack order; large type | Replies from another language dropped; mirrored layout | On the engine, a language change starts a new epoch and the page carries it; RTL and large type captured on the stand-in | `SearchEngineDeviceTest.refreshLanguageAndCloseLeaveNothingStale` (engine); `SearchSessionTest.aLanguageChangeRefusesRepliesEvenAfterSwitchingBack` (unit); `SearchUiTest.inArabicItIsAtTheTopLeft`, `theRelatedControlSaysWhetherItsOpenAndIsNotTheRowsOwnTap` (stand-in) | as S07–S10 | Partly: the epoch passed on the engine; layout only on the stand-in. New strings are English only until Gemini translates (`StringResourcesTest` fails by design); 14 locales and the S13 input set aren't exercised. |
| S14 privacy | Hidden amounts, reveals, cover, short and expired returns, context; on the engine: “apples” (a memo match) hidden and shown, another budget's identity | Masked from the first frame; a memo match says only that it matched; one field revealed; covered on leave; refresh before uncovering; expiry ends; another budget reads nothing | As expected: with amounts hidden the engine sends no memo excerpt and the screen shows “Matched memo” and no 72.40 until its own reveal, masked again on leaving; another budget's id gets `unavailable` and no transactions | `SearchEngineDeviceTest.hiddenAmountsHideMemoExcerptsAndAnotherBudgetReadsNothing`, `SearchEngineUiTest.onTheEngineHiddenAmountsAreMaskedAndAMemoMatchSaysOnlyThatItMatched` (device, engine); `SearchControllerTest` cover and expiry tests, `SearchSessionTest.theContextCarriesPrivacyAndHandlersAndNeverTheQuery` (unit); `SearchUiTest.hiddenAmountsAreMaskedFromTheFirstFrameAndOneRevealsAlone` (stand-in) | as S07–S10 | **Passed on the engine** for masking, memo and another budget; cover and expiry on unit tests only. Recents: the platform setting on API 33 and later, not inspected in a recents capture. Offline, practice and update-required files aren't covered. |

Unit test command: `cd android && JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=~/Library/Android/sdk NDK_HOME=~/Library/Android/sdk/ndk/30.0.16248370 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a -PdebugSuffix=.search`.

## S05

Register typing on the device, base against candidate in one run, interleaved: base, candidate, base, candidate, base, candidate.
- **Base**: the register's own matching at `de282f1f` (`RegisterIndex.matching`).
- **Candidate**: this branch's path: `register_query` on a prepared handle through `RegisterReads`, then `RegisterIndex.select` for the account's side and the order.
- **Round**: one warm-up pass, then three timed passes of all 52 keystrokes (156 samples). Drawing is the same work on both sides and isn't timed.

| | Rounds p50 (ms) | Rounds p95 (ms) | Median p50 | Median p95 |
| --- | --- | --- | --- | --- |
| Base | 1074.5, 856.5, 788.6 | 4400.0, 2698.5, 1451.1 | **856.5** | **2698.5** |
| Candidate | 87.2, 99.2, 81.9 | 465.0, 356.6, 316.3 | **87.2** | **356.6** |

- **Setup**: building the phone's index took 1957 ms; `register_prepare` took 495 ms.
- **Keystrokes that differ**: 16 of 52 give a different receipt count between base and candidate. This is expected where the matcher's rules differ from the old register's on purpose: words in any order, memos, split payees and amount bounds (contract section 2). The run counts these keystrokes but doesn't list them, so I haven't checked them one by one. Membership on the sample budget is checked case by case in `RegisterMatcherFixtureTest`.
- **Workload**: the shared search workload (`crates/target/search-workload/workload.json`), 50,611 transactions, 24,394,993 bytes, sha256 `6b267b9c…537e`.
- **Environment**:
  - My AVD `search_agent_fold` (`sdk_gphone64_arm64`, API 37, arm64-v8a, headless) on the shared Mac.
  - The host's one-minute load, sampled every 5 s beside the run (164 samples), was between 138 and 739, with a median of 550. By round it was:
    - base: 138–588, 542–739 and 380–588;
    - candidate: 549–552, 585–599 and 380–383.
  - The matcher's own host baseline (p50 41 ms, p95 79 ms) was taken at load 65–190, so these figures aren't comparable to it. Only the interleaved base-to-candidate comparison holds.
- **Result**: in this run the candidate is about 10× faster at p50 and about 7.6× at p95. Every round's candidate p95 is below every base round's p50. S05 passes on the device for this workload, under this load.
- **Command**:
  1. `adb -s emulator-5570 push crates/target/search-workload/workload.json /sdcard/Android/data/app.urbudget.search/files/workload.json`
  2. `adb -s emulator-5570 shell am instrument -w -r -e perf 1 -e class app.urbudget.nativeapp.RegisterTypingDeviceCheck app.urbudget.search.test/androidx.test.runner.AndroidJUnitRunner`
  3. The result is `register-typing.json` in the app's external files folder.
- **Run time**: 17 Dec 2026, 20:42–20:57, at `d9c8c550`.
- **Earlier attempts**, which produced no numbers:
  - killed at process start by an ANR under host load of about 580;
  - out of memory while re-serializing the budget in the 192 MB heap (fixed in `6ef2119f`);
  - `/proc/loadavg` isn't readable by apps (fixed in `d9c8c550`).

## Test counts

| Run | Where | Result |
| --- | --- | --- |
| Base `de282f1f`, `:app:testDebugUnitTest` | host JVM | 727 tests, 1 failed (`StringResourcesTest.everyStringIsTranslated`, expected), 1 skipped |
| This branch at `e86b5ff4`, `:app:testDebugUnitTest --continue` (17 Dec, 20:15, host load about 700–900) | host JVM | 785 tests, 1 failed (`StringResourcesTest.everyStringIsTranslated`), 1 skipped |
| This branch after merging lead/search, `d9c8c550` (Rust engine rebuilt), same command (17 Dec, 20:36–20:42) | host JVM | 785 tests, 1 failed (`StringResourcesTest.everyStringIsTranslated`, expected until Gemini translates), 1 skipped (`RegisterTypingBenchTest.registerTypingOnTheSharedSearchWorkload`, opt-in) |
| New or changed by me among them | host JVM | `SearchRoutesTest` 9, `SearchSessionTest` 13, `RegisterReadsTest` 9, `SearchControllerTest` 11, `SavedViewsV2Test` 9, `SavedViewsFixtureTest` 6, `SavedViewsTest` 14 (changed), `PageLoadingGuardTest` (allowlist): all passed |
| `SearchUiTest` (Compose, on the device) | emulator-5570 | OK, 6 tests (17 Dec 20:22–20:24, host load 628 → 286 one-minute); command in S06 above |
| After merging the engine (`21d7db69`) with the fixes, `:app:testDebugUnitTest --continue` (17 Dec 21:42, at `6246ccd5`) | host JVM | 786 tests, 1 failed (`StringResourcesTest.everyStringIsTranslated`, expected), 1 skipped (`RegisterTypingBenchTest`, opt-in) |
| `RegisterMatcherFixtureTest`, `SearchEngineDeviceTest`, `SearchEngineUiTest`, `SearchUiTest` on the device, real engine and matcher (17 Dec 21:41–21:42, at `6246ccd5`, host load about 19–31) | emulator-5570 | OK, 15 tests (1 + 5 + 3 + 6) |
| Before that, the same set at 21:16 | emulator-5570 | 14 run, 1 failed: `RegisterMatcherFixtureTest` read absent `lines` as no lines, where the contract means the whole side; the test was corrected to the contract (21:18: passed), the register's code was already right |
| `SearchEngineUiTest.aFinishedQuestionShowsItsAnswerAtTheTopAfterAHalfTypedOne` against the app without the fix (21:33) | emulator-5570 | Failed as expected (“Best match is not displayed”); with the fix it passes |

`assembleDebugAndroidTest` builds only with `EngineEditLifecycleTest.kt` moved aside (see “Defects found elsewhere”). No test was weakened; `SavedViewsTest`'s changes read the schema 2 shape the contract now writes.

## What's left

- On the engine, still only on the stand-in: Back order and the return path, the bar placement and RTL layout, the search cover and the 60 s expiry. They don't depend on the engine's replies, but they haven't run with it.
- Registry titles: the phone words a handful of destination titles itself; the rest show the registry's English titles until the engine's localized titles arrive.
- Close returns to the origin page and Back from a result restores search. The origin's own scroll and focus come back only where that page keeps its list state; this hasn't been checked page by page.
- The register's drawing of matched lines (highlight and expansion) isn't under a test; `RegisterMatcherFixtureTest` covers the lines the matcher returns and `RegisterIndex.select`'s members.
- Not covered: Ctrl+K, thumb reach, editor guards and tours (S06); crossing midnight and sync mid-query (S12); 14 locales (S13); offline, practice and update-required files (S14); a hinge-cut panel capture (half-open posture).
- Translations: every new string is English only, listed in the inventory.

## Defects found elsewhere

- `android/app/src/androidTest/.../EngineEditLifecycleTest.kt` (lines 143–144) doesn't compile since the shared reads (`f14dbc5e`): `Uncategorized(...).counts(...)` is gone and `accountBadges` takes `Uncategorized.Counts?`. It stops `assembleDebugAndroidTest`; I moved it aside for my builds and put it back unchanged.
- `shared/fixtures/saved-views-v2.json` was missing until the matcher's `81e2e038`; it's there now and Android passes it.
- For the engine's owner, not a defect I can confirm: while a question is being typed, a half-typed last word (“…groceries thi”, “…this mo”) leaves no budget rows at all, only Learn, though “groc” still matches Groceries as a prefix. The finished question answers. Android now shows the finished answer at the top whatever came before.
- For the engine's owner: “balance” on the sample budget gives the Balance sheet report as the best match and no accounts (capture 19); the stand-in offered a choice of account there. I haven't checked what the plan expects.
