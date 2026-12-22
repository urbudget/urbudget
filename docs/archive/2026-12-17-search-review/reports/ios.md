# iPhone and iPad · report

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/ios/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

Search UrBudget (Request 57) · checks S01–S03, S05, S06, S11–S14 for iOS, and S07–S10 shown on iPhone and iPad · [Plan](../../../plans/2026-12-17-app-wide-search.md) · [Tracker](../../../plans/2026-12-17-search-review/tracker.md)

Branch `worktree-agent-ab6e699dda15af557`, head `f695eed4`. Base `340d8249`. `lead/search` merged at `b929f446` (`9e1cc3f4`), `dbc1f901` (`8feae2fe`), `4b3edada`, the matcher (`564417c5`), and `3705803c`, the engine (`4e0203d6`). Every `project.pbxproj` conflict was resolved by taking theirs and regenerating with XcodeGen. Nothing was pushed.

All numbers below are from simulators. Nothing was checked on a device, and no capture has been looked at by a visual reviewer.

**Second pass, in one paragraph.** The search sheet now always searches through the engine. The `-searchDouble` path is gone, and the stand-in is kept for tests only. The register filters through the engine's `register_query`. The lead's five items are done:

1. The inline filter bar.
2. This app's attention groups sent to the engine's read.
3. Search Learn in Help.
4. Settings and Scheduled scroll to what search opened.
5. The iPad panel stands over the pane.

Every string this branch uses is in the English catalog. The S-checks I own were run against the real engine where they touch it; results are under [Checks](#checks). Running the app on the engine also turned up a wording gap: iOS still used the double's names for attention groups and lacked some of the engine's sentence ids. That is fixed and tested.

## Commits since the first pass (`0cebf5fa`)

| Commit | What |
| --- | --- |
| `3bff0154` | Item 1: the inline search-and-filter bar on Transactions |
| `564417c5` | Merge `lead/search` at `4b3edada` (the matcher) |
| `2a17cfd2` | The register on the shared matcher: legs, missing, loading and stale (S01, S02) |
| `4e0203d6` | Merge `lead/search` at `3705803c` (the engine) |
| `fdf17dd6` | Search on the engine in every build; `SearchEngineTests` |
| `9b4dcf3c` | Every iOS search string in the English catalog; counted attention words |
| `f6577865` | Item 2: this app's attention groups to the engine's read |
| `47c56558` | Item 3: Search Learn in Help |
| `8c6c6028` | Item 4: Settings and Scheduled scroll to what search opened |
| `061243e0` | Item 5: the iPad panel over the pane in use |
| `e6384ae7` | Words for every answer and link the engine gives |
| `f695eed4` | Captures 11–18 on the engine, and a capture-only register route |

## What was built

### Search client (engine contract v2)

- **Contract mirror.** `SearchContract.swift` has Codable copies of every v2 shape, plus the `SEARCH_*` error prefixes. Unknown enum values decode to `unknown`; a missing list or map decodes as empty.
- **Service.** `EngineSearchService` calls the shared service's `search_open`, `search_query`, `search_refresh`, `search_sources`, `search_resolve` and `search_close`. `SearchHost.makeService()` returns it in every build.
  - `SampleSearchService`, the contract-shaped stand-in, is kept for tests only. Its comment says nothing it gives is evidence for a check.
  - No launch argument selects it any more. The host no longer hands it the budget.
- **Session** (`SearchSession`, `@MainActor @Observable`).
  - One request is in flight at a time, plus the latest pending text. Each reply is checked against the session, request number, `contextKey` and `languageEpoch`, so a stale reply is dropped.
  - A budget edit, undo, import or sync changes `store.revision`, and the session refreshes. It asks again only once the new `contextKey` has arrived.
  - These close the session: another budget, another profile, a closed budget, or a lost sign-in.
  - Hiding amounts or changing the language drops the shown page and every reveal.
  - `SEARCH_NO_SESSION` reopens the session.
- **This app's sources** (item 2, `SearchClientSources.swift`). They go with `search_open`, and again through `search_sources` only when their revision changes. They hold:
  - **The budget's saved views:** id, name, account, and whether broken.
  - **A `ClientAttentionState`** of this app's own groups:
    - `savedViewRepair`: how many views this build can repair (a deleted account, category or subcategory).
    - `syncReview`: sent only when signed in. It counts this budget's entries waiting in the last sync report, and is `unavailable` before any report, so there is never an all-clear without evidence.
  - Rust computes the budget's groups; Swift counts nothing of the budget's.
  - The revision is of what was summarized, so the same summary isn't sent twice. A sync report, or a saved view's change, sends it again.
  - Opening a group checks its handle against the sources as they are now. A group that's gone or empty refreshes the results in place.
  - "Saved views to repair" opens the register on the first view that needs it, with its Repair alert (`RegisterTarget.repair`).
- **Host** (`SearchHost`, one per scene).
  - `open` is now `begin` (origin, words, scope) plus `present`. Presenting waits for a sheet on its way out (item 3).
  - On iPhone, search is a large page sheet.
  - On a wide window (regular width, at least 700 pt) it is a bounded panel centred on the tabs' own frame. Beside the assistant, that frame is the app's side (item 5).
    - The panel is at most 620 pt wide, with a 24 pt margin each side of the pane, and stays clear of the window's top and bottom.
    - An unmeasured pane, or one under 320 pt, gives way to the whole window.
    - The tabs report their frame through `onGeometryChange`. The host keeps it unobserved, so a resize redraws nothing.
  - A destination is resolved before it opens. When it's invalid, the results refresh in place.
  - Back returns to the sheet. Close returns to where search was opened. ⌘K opens search from every tab.
- **Sheet** (`SearchSheet`).
  - It shows the field, scope chips, the interpretation, suggestions, source notices, the best match and groups of three. Loading, no matches and unavailable are three different states.
  - With the Learn scope and no words, it shows Learn's starting points: Start here, Learn and the weekly check-in (item 3).
- **Wording** (`SearchWords`).
  - **Answers** are worded from every sentence id the engine sends: spentAcross, availableIn, availableInParent, howItAddsUp, balanceOf, payeeChoice, refunds, cardPayment, billsDue, shortBills, noShortBills, shortBillsUnknown, linkedEntry, noLinkedEntry, loanPayoff, planlessLoan, loanOwed, extraPayment, holdingValue, attention and nothingNeedsAttention. `SearchWords.sentences` lists them.
  - **An unknown id** shows the subject and period, never the engine's English.
  - **Attention groups** are worded by the engine's kinds (`attention::Kind`). Each count is its own sentence, so the words agree with the number: "1 needs a category", "2 overdue bills".
  - **Related links** use their role's words. A role without words of its own (an attention group, money moves, paying a card, a scheduled date) shows the title this app gives its destination. "Open" appears only when there is neither.
  - **While amounts are hidden**, amount answers are masked with a per-answer reveal.
- **Routing** (`SearchRoutes`, `SearchResultPage`).
  - Every iOS key in the engine's own `search_registry` has a handler or a listed exclusion, and no handler is for a key iOS doesn't have.
  - "Due within" is the widgets' setting on iPhone and iPad. It opens Widgets on that row (item 4).
- **Scroll to what search opened** (item 4).
  - `scrollsToSearchAnchor` centres the row once the page has laid out, then leaves the page alone.
  - **Settings:** theme, currency, number and date formats and hiding amounts have rows search can scroll to.
  - **Scheduled:**
    - A schedule's own destination scrolls to that schedule and marks it.
    - Missed payments go to the first due schedule, and bills to fund to the first coming up.
    - A schedule that's gone leaves the page at the top.
- **Help** (item 3). A page's Help starts with "Search Learn". Help closes, and search opens on Learn with no words carried over.
- **Launchers and privacy:** unchanged from the first pass. There is one magnifier, outermost trailing. The cover is drawn on `inactive`, and a session closes after 60 s in the background. Nothing is written to defaults.

### Register

- **Item 1: the inline bar.** The sliders button opens a bar under the page's own, through `TopBarSlot`. It holds this register's search field, then its filters as chips that say what's chosen (Dates, Status, Flag, Category, Views, More), and Clear. The bar's only magnifier stays Search UrBudget's.
- **On the shared matcher** (`RegisterMatching.swift`).
  - **Matching.** The register's filters go to `register_query` as a `Query`. The engine's matcher decides which receipts and lines match.
  - **What stays iOS's.** The register keeps its own rows, order and account side. Search's ids and the assistant's list only narrow.
  - **Indexes.** One index per budget revision is shared by every register on screen. The previous one stays until the next is ready. Opening another budget releases them all, and a dropped handle is prepared again once.
  - **Fallback.** With no reads in the engine, or a query the engine refuses, the register falls back to its own filter (`RegisterIndex.matching`).
  - **Matched legs.** A movement matched on some legs shows those legs alone: in Savings, "Reserve" is the 30 leg with its amount, memo, flag and clearing. A receipt matched on some lines names those lines in its chips.
  - **Loading:** no row matches, and after a moment "Finding matching transactions…" appears.
  - **Stale:** rows stay, while the selection total, bulk actions and export wait ("Counting matches…").
  - **Missing:** a focused receipt that's gone, or search's ids the budget no longer has, gets a notice with a plural count.
  - **Schedules:** the matched ones are listed above the rows.
- From the first pass: `RegisterTarget` focus, scope, transient, status and flag; `RegisterIndex.Filter.scope`; the register mapping of search destinations.

### Saved views (schema 2)

Unchanged from the first pass. Views are byte-for-byte as stored until edited, schema 1 is read without rewriting, newer schemas are kept, and unknown fields are kept. Repair can now also be asked for from search (item 2).

### Translations

- **Catalog.** Every string this branch's code uses has an entry in `Localizable.xcstrings`, in English only. That is 167 keys, added as one sorted block just before the last entry, in the file's own layout:
  - plain keys are empty;
  - keys with a default value or several arguments carry their English;
  - every count has plural forms, with substitutions where other arguments come too.

  `git diff` against the catalog before the block shows additions only. No other language was added, and nothing is marked `shouldTranslate: false`.
- **"%lld %@".** The attention answer's "%lld %@" (a count plus a separate kind word) couldn't take a plural: it read "1 overdue bills". It is replaced by one counted sentence per kind.
- **Inventory.** `inventory/ios.md` lists every new string, with plural variants marked.
- **Coverage check.** I ran `ios/scripts/check-catalog-coverage.mjs` from `07f682ed`, as a temporary copy that is not committed, against my own build at `e6384ae7`.
  - Strings of this branch missing from both catalogs: **none**.
  - It still reports 396 missing on this branch. All of them are keys that `07f682ed`'s catalogs add (395 in `Localizable` plus `CFBundleName` in `InfoPlist`).
  - With `07f682ed`'s catalogs and this branch's block together, the check passes: **3,394 strings, every one in its catalog.**

### Debug only

- **Capture arguments:** `-searchOpen <text>`, `-searchScope <scope>`, `-searchRelated YES` and `-searchGo <key>`.
- **New capture-only route:** `-open register:<account>` with `-registerSearch <words>`, which opens an account's register already searching.
- **Existing:** `-seed <file>` starts an empty library on a JSON backup.

Release builds contain none of these.

## Interfaces depended on

| Interface | Where | State on this branch |
| --- | --- | --- |
| Engine contract v2: `search_open/query/refresh/sources/resolve/close/registry` | `contract.md`, `crates/urbudget-services/src/search.rs` (`3705803c`) | **Used in every build.** `SearchEngineTests` (7), `SearchLearnTests.testLearnOnTheEngine` and `SearchClientSourcesTests.testTheEnginesAttentionReadMergesThem` call it. |
| Destination registry | `search_registry` and `shared/fixtures/search-destinations.json` | Both are checked against `SearchRoutes`. |
| Register reads: `register_prepare`, `register_query`, `register_release` | `register-contract.md`, `shared/fixtures/search-register.json` (`4b3edada`) | **Used by the register.** The fixture's 55 cases on the review sample are run through the engine (`RegisterMatcherTests`). |
| `ClientAttentionState` and the attention read | `crate::attention`, contract §1 `search_sources` | **Sent** (item 2). The engine's attention answer merges them (tested). |
| Saved views schema 2 and its fixture | `register-contract.md` §4, `saved-views-v2.json` | Tested against the fixture. |

## Files other agents own that this branch changes

First pass, unchanged: `RegisterTypingBenchTests.swift` (compile fix), `PageLoadingGuardTests.swift`, `SavedViewsTests.swift`, `SavedViews.swift`, `ReportsView.swift`. The table below is cumulative for the rest.

| File | Owner | Change |
| --- | --- | --- |
| `ios/UrBudget/Core/RegisterIndex.swift` | December | `Filter.scope` (first pass); `Filter.matched` with the old logic kept as `ownMatches` (the matcher move). |
| `ios/UrBudget/Screens/Transactions/TransactionsList.swift` | December | First pass as listed before. Plus: the inline bar (item 1); `TransactionLine.parts` and `narrowed` (legs); the match state (loading, stale, missing); asking for a repair once (item 2). `TransactionLine`, `DaySection`, `registerLines`, `RegisterBase` and `RegisterShown` are now internal, for the tests. |
| `ios/UrBudget/Platform.swift` | December | `TopBarSlot` is no longer private (item 1). |
| `ios/UrBudget/Screens/Budget/BudgetView.swift` | December | `RegisterTarget` fields; `repair` (item 2). |
| `ios/UrBudget/Screens/Transactions/SavedViewsMenu.swift` | December / saved views | Schema 2; `askToRepair` (item 2). |
| `ios/UrBudget/Screens/Budget/GuideLearn.swift` | December / guide | `init(opening:)`; Help's "Search Learn" (item 3). |
| `ios/UrBudget/Screens/Library/SettingsView.swift`, `Widgets/WidgetSettingsView.swift`, `Planning/SchedulesView.swift` | December | A `ScrollViewReader` and row ids; the marked schedule's background (item 4). |
| `ios/UrBudget/App/UrBudgetApp.swift` | December | `SearchHost` in `RootView`; the sources reader (item 2); `MainTabs` reports its frame (item 5); the double's budget hand-off removed. |
| `ios/UrBudget/Screens/Accounts/AccountsView.swift`, `More/MoreView.swift` | December | Search button (first pass); the capture-only `register:<account>` route and `LaunchRoute.registerSearch`, which is nil in release. |
| `ios/UrBudget/Localizable.xcstrings` | shared | 167 English keys as one block, additions only. |
| `ios/project.yml`, `ios/UrBudget.xcodeproj/project.pbxproj` | shared | Regenerated with XcodeGen after each new file. |

## Checks

Environment: Xcode 27.1 (27A9275). Simulator `UrBudget-search-ios2` (iPhone 17, iOS 27.0), created for this work. The iPad capture used `UrBudget-search-ipad2` (iPad Pro 11-inch M5, iOS 27.0). Both are deleted at the end.

Each run used `xcodebuild build-for-testing` into `build/dd`, then `test-without-building` with the xctestrun. "Engine" below means the real `search_*` and `register_*` commands through `urbudget_service`, on a budget imported into the test library. Nothing marked passed here ran only on the double. The double-based session tests are listed separately, as client logic.

| Check | On | Input | Expected | Actual | Test | Status |
| --- | --- | --- | --- | --- | --- | --- |
| S01 | engine | `search-register.json`: the review sample, 55 cases, all accounts and single accounts | count, receiving rows, receipts, matched lines and schedules as listed | all 55 equal | `RegisterMatcherTests.testTheSharedFixtureThroughTheEnginesRegisterReads` | **passed** |
| S01 (client) | — | the matcher decides; ids and the assistant's list only narrow; pending; missing | no row while pending; narrowing only; 2 missing | as expected | `testTheMatcherDecidesAndIdsOnlyNarrow`, `testTheRegistersFiltersAsTheMatchersQuery`, `testLoadingReadyStaleAndOneIndexPerRevision`, `testAnEngineWithoutTheMatcherLeavesTheRegistersOwnFilter` | passed (client logic, fake matcher) |
| S01 (rest) | — | pagination, whole-receipt export, deletions mid-typing | — | not run on iOS | — | **not run** |
| S02 | engine and client | "Reserve" in Savings; both legs; "apples" mixed | the 30 leg alone (3000, Reserve, red, uncleared, one chip); both legs 5000; mixed keeps the receipt with "+1" | as expected; capture 16 shows the row in the app | the fixture's S02 case (above); `testReserveInSavingsShowsTheThirtyLegAlone` | **passed** for the row. Opening the row still opens the whole receipt in the editor. Independent clearing, reconciliation, running balances and bank matching were **not run** on iOS. |
| S03 | — | schema 2, schema 1, newer, fixture, repair from search | as the first pass; repair opens the first view this build can repair | as expected | `SavedViewsSchemaTests` (6), `SavedViewsFixtureTests` (3), `SavedViewsTests` (15), `SearchClientSourcesTests.testRepairOpensTheFirstViewThatNeedsIt` | passed |
| S05 | — | register typing | no regression in warm p95 | the first pass measured `RegisterIndex.matching` (base and candidate 212.6 ms p95). Typing now goes through `register_query`, and **that path is not measured** on iOS. | — | **open** |
| S06 | app | bars, More root, a pushed report, Help | one magnifier, outermost; Search Learn in Help | captures 01–04 and 09 (first pass, layout only), 14 | captures | captured, **not visually verified** |
| S07 shown | engine | the typed question, and Groceries' Spending this month as its link, on the review sample | 64.20 on `small:0`, `mixed:0`, `credit:0`; the same figures both ways; 135.80 available; worded by this app; its register view is exactly those three ids | as expected; capture 11 | `SearchEngineTests.testDecemberGroceriesBothPaths` | **passed** |
| S08 shown | — | A4 subcategories | — | not run on iOS | — | **not run** |
| S09 shown | engine | "What's due in the next 7 days?" on the engine fixture, 17 December | `billsDue`, 17–24 December, worded | as expected | `testBillsDueThisWeek` | **passed** (period and wording; the bills listed are the engine's own test) |
| S10 shown | engine | "How much did I spend on fuel last month?"; "Maple last month", then its chip | choices Everyday › Fuel and Travel › Fuel; November offered; the chip finds `transaction:other` | as expected; capture 12 | `testChoicesAndThePeriodChip` | **passed**. In All, "Maple last month" shows the chip and "No matches" (see below). |
| S11 | engine | `search_registry` for iOS; 37 questions on two budgets; Settings and Scheduled anchors; Learn | every key handled or excluded, none extra; every returned destination handled; every answer and link worded; rows to scroll to | as expected; captures 13, 15 | `testEveryDestinationTheEngineReturnsOpensHere`, `testEveryAnswerAndLinkHasThisAppsWords`, `SearchAnchorTests` (4), `SearchLearnTests` (3), `SearchRoutesTests` (6) | **passed**. Previews never saving or starting practice is client logic from the first pass. |
| S12 | engine | "map" then "maple"; an edit made elsewhere; a deleted receipt at selection | only the latest page; a new context key; resolve says invalid | as expected | `testFreshnessOnTheEngine` | **passed**. Midnight, sync, rename and a budget switch with identical ids during a slow query were **not run** on the engine. The session's handling of stale replies, edits, another budget and Back passed as client logic (`SearchSessionTests`, 10). |
| S13 | engine | `بقالة`, `٧٢٫٤٠`, `ｍａｐｌｅ`, `cafe` | `transaction:small`, `transaction:mixed`, `payee:Maple Market`, `transaction:other` | as expected | `testScriptsPrivacyAndAccess` | **passed**. English only. The 13 other locales, Turkish, ß, VND, Japanese composition and screen readers were **not run**. |
| S13 (words) | — | counts 1 and 2 | "1 needs a category · 2 overdue bills · 3 need approval · 1 loan to review"; "spent across 1 transaction"; "1 filter on"; "1 of these transactions is no longer in the budget." | as expected | `SearchWordsTests.testCountsAgreeWithTheirNumbers` | passed |
| S14 | engine | hidden amounts; `updateRequired`; no budget; after searching | the memo matched with no excerpt; only Go to and Learn groups, no answer, budget source unavailable; the same with no budget; the saved revision unchanged | as expected | `testScriptsPrivacyAndAccess` | **passed** |
| S14 (newer cloud copy) | engine (Rust) | a budget whose cloud copy a newer UrBudget made | app and Learn only | covered by the engine's runtime test `search_is_independent_and_withholds_what_it_may_not_show` | — | not run on iOS. No service call sets the flag, and this app can't open such a budget (`open_local` refuses with `UPDATE_REQUIRED`). If the flag arrives while the budget is open, the engine returns `budget: unavailable` and the sheet says "Your budget can't be searched right now. Other results are shown." |
| S14 (client) | — | cover, the background minute, defaults, masking | as the first pass | as expected | `SearchSessionTests`, `SearchWordsTests` | passed (client logic) |

### What running on the engine found

- **Attention wording.** iOS still used the double's names for attention groups (`missed`, `bills`, `forecast`). The engine sends `overdueBills`, `fundingReview` and `incompleteForecast`. Those showed as "to review", and every link under the answer read "Open" (seen in the app).
  - Fixed in `e6384ae7`. Capture 17 shows the result, and `testEveryAnswerAndLinkHasThisAppsWords` now guards it.
- **Sentence ids and roles.** Five sentence ids (`howItAddsUp`, `cardPayment`, `extraPayment`, `shortBillsUnknown`, `nothingNeedsAttention`) and six related roles (`available`, `answer`, `shortBills`, `moves`, `payCard`, `occurrence`) had no iOS words. Fixed in the same commit.
  - None of them is in `contract.md`'s tables. See [Defects found elsewhere](#defects-found-elsewhere).
- **Budget identity.** The iOS budget id (the folder name of `budget.sqlite3`) equals the engine's `store.id()` for library budgets (`v2/budgets/{id}`). Private rows came back in every engine test.

## Captures

The captures and how each was taken are listed in [`captures/ios/list.md`](../captures/ios/list.md). None is **visually verified**.

- **01–10 (first pass):** the stand-in's layout only, not evidence for any check.
- **11–18 (on the engine):**
  - 11: S07's answer.
  - 12: Maple last month.
  - 13: the Learn scope.
  - 14: Help's Search Learn.
  - 15: Settings scrolled to hiding amounts.
  - 16: Savings showing only the Reserve leg.
  - 17: the attention answer.
  - 18: the iPad panel.

Not captured:

- the loading, stale and missing register states (they need a slow index or a deleted receipt mid-session);
- the panel beside the assistant (the assistant pane wasn't opened, to keep the product off the network; covered by `SearchPanelTests.testBesideTheAssistantItStandsOverTheApp`);
- an iPhone Duo;
- hidden amounts.

## Test counts

The full iOS suite was run after every item, on the iPhone 17 simulator.

| Tree | Executed | Skipped | Failures |
| --- | ---: | ---: | ---: |
| Item 1 (subset: filter bar, loading guard, saved views) | 29 | 0 | 0 |
| The register move (`2a17cfd2`) | 572 | 1 | 0 |
| On the engine (`fdf17dd6`) | 580 | 1 | 0 |
| Catalog and item 2 (`f6577865`; the first build had a Swift exclusivity error in `SearchClientSources`, fixed before committing) | 588 | 1 | 0 |
| Item 3 (`47c56558`; the first build failed on the removed `host.budget` in a test) | 591 | 1 | 0 |
| Item 4 (`8c6c6028`) | 595 | 1 | 0 |
| Item 5 (`061243e0`) | 600 | 1 | 0 |
| Engine wording and the capture route (`e6384ae7`, `f695eed4`) | **601** | 1 | **0** |

- **The skipped test** is `RegisterTypingBenchTests`, which runs only with its environment variables.
- **New tests in this pass:** 37, listed below. The other 2 of the rise from 562 came with the engine merge.

  | Test class | Tests |
  | --- | ---: |
  | `RegisterFilterBarTests` | 4 |
  | `RegisterMatcherTests` | 6 |
  | `SearchEngineTests` | 7 |
  | `SearchClientSourcesTests` | 7 |
  | `SearchLearnTests` | 3 |
  | `SearchAnchorTests` | 4 |
  | `SearchPanelTests` | 5 |
  | `SearchWordsTests` | +1 |
- **Expected failures:** none of the translation-coverage failures belongs to the iOS suite.

## What's left

- **S05 on the matcher path.** Register typing now goes through `register_query`, but the bench measures `RegisterIndex.matching`, which is now only the fallback. Measuring it needs:
  - the 50,000-transaction workload (`search_workload`, which isn't built here now);
  - a bench mode that times filter, query and rows;
  - interleaved base and candidate runs.
- **Opening a matched leg** still opens the whole receipt in the editor. Only the row shows the leg.
- **Not run on iOS:**
  - S08 (A4 subcategories) on the engine;
  - S01's pagination, export and deletions;
  - S02's clearing, reconciliation, running balances and bank matching;
  - S12's midnight, sync, rename and identical-id budget switch;
  - S13's other locales and input methods.
- **The unavailable notice** for a budget whose cloud copy a newer UrBudget made reads "can't be searched right now … Try again". Trying again won't help there, so it could name the update instead.
- **Scope chips.** A selected scope chip at the end of the row isn't scrolled fully into view (capture 13).
- **Never run:** VoiceOver, an iPhone Duo, a physical device.
- **The catalog check script** arrives with `07f682ed`. This branch doesn't carry it.

## Defects found elsewhere

- **"Maple last month" in All** (engine). The engine offers the November chip but returns no other rows, so the sheet says No matches until the chip is chosen (capture 12).
  - The engine's `s10_maple_last_month_offers_november` checks only the suggestion and the chip's result.
  - This was seen in the app. No test isolates the engine's reply in All.
- **`contract.md` is behind the engine.**
  - The sentence id table lacks `howItAddsUp`, `cardPayment`, `extraPayment`, `shortBillsUnknown` and `nothingNeedsAttention`.
  - The Related roles list lacks `available`, `answer`, `shortBills`, `moves`, `payCard`, `occurrence` and the attention kinds.
  - The client found these by reading `answers.rs` and `run.rs`.
- **Fixed earlier:** `RegisterTypingBenchTests.swift` at `cf7d3f94` didn't compile. It was fixed here and by the matcher (`16f453a3`).
- **Answered:** the first pass asked whether the engine repeats the best match's rows in its groups. On the engine it doesn't (captures 11 and 18).
