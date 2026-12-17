# iPhone and iPad · report

Search UrBudget (Request 57) · checks S01–S03, S05, S06, S11–S14 for iOS, and S07–S10 shown on iPhone and iPad · [Plan](../../2026-12-17-app-wide-search.md) · [Tracker](../tracker.md)

Branch `worktree-agent-ab6e699dda15af557`. Base `340d8249` (the brief's three start commits merged). `lead/search` merged at `b929f446` (`9e1cc3f4`) and `dbc1f901` (`8feae2fe`). The matcher's `shared/fixtures/saved-views-v2.json` (`81e2e038`) was taken file-only, unchanged. Nothing was pushed.

All numbers below are from simulators. Nothing here was checked on a device, and no capture has been looked at by a visual reviewer.

## What was built

### Search client (engine contract v2)

- **Contract mirror.** `SearchContract.swift` has Codable copies of every v2 shape: context, request, page, hits, answers, choices, related, chips, interpretation, sources and destinations. It also has the `SEARCH_*` error prefixes. Unknown enum values decode to `unknown`, and a missing list or map decodes as empty. `SearchService` is a protocol. `EngineSearchService` calls `NativeCore.service("search_open" | "search_query" | …)`.
- **Session** (`SearchSession`, `@MainActor @Observable`). It allows one request in flight, plus the latest pending text. Each reply is checked against the session, request number, `contextKey`, `languageEpoch` and a supersede counter before it is shown, so a stale reply is dropped.
  - A budget edit, undo, import or sync changes `store.revision`, and the session refreshes. It asks again only once a new `contextKey` has arrived.
  - These events close the session: another budget, another profile, a closed budget, or a lost sign-in.
  - Hiding amounts or changing the language drops the shown page and every per-field reveal.
  - `SEARCH_NO_SESSION` reopens the session. Other prefixes map to typed failures. A missing engine command maps to `unsupported`, which the sheet shows as "unavailable", never as "no matches".
- **Host** (`SearchHost`, one per scene, owned by `RootView`).
  - It presents the sheet from the topmost presenter. On iPhone the sheet is a large page sheet with the field pinned and Close visible. On iPad (regular width, at least 700 pt) it is a bounded popover panel, which becomes a page sheet in compact width.
  - It resolves a destination before opening it. If the destination is invalid, the results refresh in place and nothing opens. It dismisses the sheet before pushing.
  - Back returns to the sheet with its query, scope and results. Close goes back to the tab that search was opened from.
  - ⌘K opens search from every tab.
- **Sheet** (`SearchSheet`).
  - Header: the field, a clear button, Close (44 pt), scope chips (All, Transactions, Budget, Go to, Learn) and chips for choices already made.
  - With no query: shortcuts.
  - Results: an interpretation line ("Showing …" with both ends of the period), suggestions only when there is a choice, and source notices (a partial or unavailable source never reads as all-clear).
  - Then the best match (an answer, choices or a row), followed by groups of up to three. Each group has Show all, and Transactions has "See all matching transactions".
  - Loading, no matches and unavailable are three different states. Loading says nothing for a quick reply, and after a moment shows the shared `ProgressRow("Searching…")` (`whenSlow`), as `PageLoadingGuardTests` requires.
  - Related is a separate 44 pt control on each row, not part of the row's own tap.
- **Wording** (`SearchWords`).
  - Answers are worded from sentence IDs (spentAcross, availableIn, availableInParent, balanceOf, payeeChoice, refunds, billsDue, shortBills, noShortBills, linkedEntry, noLinkedEntry, loanPayoff, planlessLoan, loanOwed, holdingValue, attention). Plural variants are marked in the inventory.
  - An unknown sentence ID gets generic wording and never shows the engine's English.
  - While amounts are hidden, an amount answer is masked and has a per-answer reveal, and a memo hit reads "Matched memo".
  - Attention rows use the engine's groups, counts and destination keys. Nothing is counted in Swift.
- **Routing** (`SearchRoutes`, `SearchResultPage`). There is a handler for every iOS key in `shared/fixtures/search-destinations.json`: 130 keys, none missing and none extra. Each handler has a typed target: tab, budget opening, register opening, report, page with anchor, Learn opening, form or help.
  - Learn previews open `GuideLearnView(opening:)`. They scroll to the item and never record progress or start practice.
  - Forms open the transaction editor. Other forms show a review card with "Open …" (`SearchFormView`).
  - Capabilities offered: `assistant`, `cloudAccount`, `billing`, `bankSync`, `ibkr`, `widgets`.
- **Launchers.** There is one magnifier ("Search UrBudget", 44×44, id `searchUrBudget`), the outermost trailing item on Budget, Transactions, Accounts, Reports, a pushed report, the More root and every More page.
  - On iOS 27 it uses `.topBarPinnedTrailing`, so it stays in the bar when the other items overflow. Without that, the iPad's Budget bar beside the tab bar moved it into the overflow menu (found from the first capture 08, fixed, recaptured as 08 and 09). Before iOS 27 it is an ordinary trailing item.
  - The compact Budget bar has Views, the month with its arrows, ⋯ and Search. On iPhone, Assistant is in ⋯ and "Help with this page" is in Views. The iPad keeps Help and Assistant in the bar, and they overflow before Search.
  - On Transactions, the filter button is the sliders icon, labelled "Search and filter transactions", with a dot and an accessibility value ("N filters on") while filters are on.
  - Searching within the shown transactions is now always in that menu, so the bar has one magnifier. Before, iPhone's Transactions tab and iPad showed two identical magnifiers (capture 02, first version).
  - When the local search field has text, that menu also offers "Search all of UrBudget", which copies only that text.
- **Privacy.**
  - Hiding amounts applies before the first paint, because the page is dropped and asked again with `hideAmounts` in the context.
  - Reveals are per answer and are cleared on close, background, budget switch and hide.
  - `SearchCover` is drawn on `inactive`, whether or not amounts are hidden. In the background the session is kept for 60 s and then closed (a timer at 61 s and `expired(at:)`). On return within the minute, the session is checked and refreshed before the cover goes.
  - Query text and IDs are never written to defaults or scene storage (`testNothingIsWrittenToDefaults`).

### Register

- `RegisterTarget` gains:
  - `focus` and `focusLines`: scroll to the receipt and open it, expanding its lines. Focus never selects and never opens an editor or approval.
  - `scope: [String]?`: temporary, non-restorable and separate from the Assistant's `only`.
  - `transient`, `status` and `flag`.
- `RegisterIndex.Filter.scope`: `nil` means no restriction, `[]` is an empty view, and otherwise the IDs are the membership, with filters only narrowing within them.
- Save view is refused while a search scope is on. Export is disabled while the rows are still loading. The summary line reads "Search · N transactions".
- Search destinations map to the register like this:
  - `query`: scope plus transient.
  - `focus`.
  - `needsCategory`: the chip. With `transactionIds` from a count, those IDs; with `to`, a range ending on that day.
  - `unapproved`: status `approval`.
  - `flagged`: flag `__any`.
  - `payee`.
  - `categoryActivity`.
  - An account that no longer exists opens all accounts.
- `RegisterQuery.swift`:
  - `RegisterQuery`, `RegisterTerm` (tagged by field, unknown terms kept as found, a term with any extra field kept whole) and `RegisterDates`.
  - `RegisterPrepared`, `RegisterMatches` (LSB-first bitset, line keys `{id}:{ordinal}`) and an `EngineRegisterMatcher` for `register_prepare` / `register_query` / `register_release`.
  - `CanonicalJSON`: keys sorted by UTF-16 code unit, slashes not escaped, non-ASCII as is, and control characters as `JSON.stringify` writes them.

### Saved views (schema 2)

- The list stays `{"version":1,"views":[…]}`.
- New and edited views are written as schema 2, `{account, budget, id, name, order, query, schema}`, with keys sorted at every level.
- A view not edited since it was read is written back **byte for byte as stored**. That covers schema 1, newer schemas and unchanged schema 2. `RawJSON.elements` finds each view's text in the stored list.
- Schema 1 is read in memory as a query: inclusive `>=`/`<=` magnitudes, presets, fixed dates and order, with `"all"` read as no dates. The desktop's schema 1 (`predicates {text, terms}`) is read too.
- Saving, updating, renaming or repairing a view writes it as schema 2.
- Unknown fields are kept at every level: on the view, on `order` (for example `tie`), on the query and on terms.
- A key this build can't sort by opens newest first and is written back unchanged.
- A newer schema is listed with "A newer version of UrBudget saved this view. Update UrBudget on this device to open it." It cannot be repaired.
- Repair is offered only for schema 1 and 2 problems this build understands.

### Debug only

- `SampleSearchService` (`-searchDouble`, `#if DEBUG`) is a contract-shaped stand-in over the open budget. It produces payees with choices, transactions, categories, accounts, Go to results and one spending answer.
- `-searchOpen <text>`, `-searchScope <scope>`, `-searchRelated YES` and `-searchGo <key>` drive the captures. Release builds contain none of it.

## Interfaces depended on

| Interface | Where | State on this branch |
| --- | --- | --- |
| Engine contract v2: `search_open`, `search_query`, `search_refresh`, `search_sources`, `search_resolve`, `search_close`, `search_registry` | `contract.md`, `crates/urbudget-core/src/search/contract.rs` | **Types only. No Rust command is registered**, so on this branch `NativeCore.service` answers "Unknown native service command", which the app shows as "Search is unavailable". Client tests use typed doubles following the contract. |
| Destination registry | `shared/fixtures/search-destinations.json` | Read by `SearchRoutesTests` from the test bundle. |
| Register contract: `register_prepare`, `register_query`, `register_release`, query JSON, `RegisterMatches` | `register-contract.md` (matcher `a992b6b9`, `ad962d95`) | **Not in the engine here.** `EngineRegisterMatcher` is written to the contract and tested on contract-shaped replies only. The iOS register still filters with `RegisterIndex`. |
| Saved views schema 2 and its fixture | `register-contract.md` §4, `shared/fixtures/saved-views-v2.json` (`81e2e038`) | Tested against the fixture (`SavedViewsFixtureTests`, 3 tests). |
| Attention groups and Needs a category | `attention.rs` (`f58d360b`) | Used through search destinations only, with no Swift count. A count's destination opens its IDs, or a range ending on its day, as the matcher's `ad962d95` requires. |

## Files other agents own that this branch changes

| File | Owner | Change |
| --- | --- | --- |
| `ios/UrBudgetTests/RegisterTypingBenchTests.swift` | matcher | `$0.text` → `.map(\.string)` so the base compiles (`b6d9f7e6`). The matcher made the same fix (`16f453a3`). |
| `ios/UrBudget/Core/RegisterIndex.swift` | December / register | `Filter.scope` (5 lines). |
| `ios/UrBudget/Screens/Budget/BudgetView.swift` | December | `RegisterTarget` fields; Budget toolbar (Views, month, ⋯, Search; Help in Views on iPhone); `.searchResults(.budget)`. |
| `ios/UrBudget/Screens/Transactions/TransactionsList.swift` | December | Scope, focus scroll, status and flag from the target, "Search · N" summary, export while loading, Save view refused with a scope, sliders button label and indicator, local search always in the menu, "Search all of UrBudget", Search button. |
| `ios/UrBudget/Screens/Budget/GuideLearn.swift` | December / guide | `init(opening:)` scrolls to a term or lesson. |
| `ios/UrBudget/Screens/Reports/ReportsView.swift`, `Accounts/AccountsView.swift`, `More/MoreView.swift` | December | Search button; `.searchResults(tab)`; Reports opens a searched report with its range. |
| `ios/UrBudget/App/UrBudgetApp.swift` | December | `SearchHost` in `RootView`; refresh, close and cover on store, privacy and scene changes; ⌘K; following tab, budget and report routes; debug capture hook. |
| `ios/UrBudget/Core/SavedViews.swift`, `Screens/Transactions/SavedViewsMenu.swift` | December / saved views | Schema 2 (above). |
| `ios/UrBudgetTests/PageLoadingGuardTests.swift` | December | Two delays allowed, each with its reason, in the same form as `BudgetView.mark`: `GuideLearnView.body` and `TransactionsList.focus` each wait 150–200 ms so the list can lay out its rows before it scrolls to the item search opened. The search sheet's two spinners were replaced by the shared pieces, so no spinner was allowed. |
| `ios/UrBudgetTests/SavedViewsTests.swift` | December | One case used `schema = 2` as "a schema this build can't read". Schema 2 is now this build's own, so the case uses 3. Its intent is unchanged. |
| `ios/project.yml`, `ios/UrBudget.xcodeproj/project.pbxproj` | shared | Two fixtures in the test bundle; regenerated with xcodegen. |

## Checks

Environment: Xcode 27.1 (27A9275). Simulator `UrBudget-search-ios` (iPhone 17, iOS 27.0, 24A434), created for this work. The iPad captures used `UrBudget-search-ipad` (iPad Pro 11-inch M5, iOS 27.0). Both simulators are deleted at the end. Test command: `xcodebuild test -project ios/UrBudget.xcodeproj -scheme UrBudget -configuration Debug -destination id=<sim> -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- [-only-testing:…]`.

| Check | Input | Expected | Actual | Test | Status |
| --- | --- | --- | --- | --- | --- |
| S01 (iOS part) | sample, `RegisterIndex` with empty scope; scope `[small, mixed]` with Household, and with `refund` | empty view; scope is the membership; filters only narrow; words never widen | 0; `{small, mixed}`; `[mixed]`; 0 | `SearchRegisterTests.testEmptyScopeIsAnEmptyView`, `testScopeIsAuthoritative` | passed |
| S01 (matcher reply) | bitset for receipt 2 of 5 with lines `[0,1]` | `mixed`, `mixed:0`, `mixed:1`; bits past 8 land in the next byte | as expected | `testMatchesResolveToIdsAndLineKeys`, `testQueryRoundTrips` | passed (contract-shaped reply; no engine) |
| S01 (README's ten register cases through `register_query`) | README table | matcher semantics on iOS | not run: `register_query` isn't in this branch's engine | — | blocked |
| S02 | Savings account | one movement of 50 with both legs | `[legs]`, 5000 | `testSavingsShowsOneMovement` | passed for the existing iOS logic. Matched-leg highlight and "Reserve opens only the 30 leg" need `register_query` lines: **blocked** |
| S03 | contract example; schema 1 list; newer schema; unknown fields; the base build's decoder | the contract's bytes; schema 1 never rewritten; newer kept and not repairable; unknown fields kept; an earlier build keeps a schema 2 view | as expected | `SavedViewsSchemaTests` (6) | passed |
| S03 (shared fixture) | `saved-views-v2.json`: 4 `views`, `schema1` (reads, afterSave, renamed), `newer` | each exact byte string | equal | `SavedViewsFixtureTests` (3) | passed |
| S03 (regression) | existing saved views suite | unchanged behaviour | 15/15 | `SavedViewsTests` | passed |
| S05 | see below | no regression in warm input-to-render p95 | base 212.6 ms, candidate 212.6 ms (medians) | `RegisterTypingBenchTests` (matcher's, from `cf7d3f94`) | passed on the simulator, with caveats below |
| S06 | launch with `-sample -searchDouble`; captures 01–04, 09 | one magnifier, outermost trailing, on Budget (compact and iPad), Transactions, a pushed report, the More root | shown in captures 01, 02 (second version), 03, 04, 09 | captures | captured, **not visually verified** |
| S07–S10 shown | `groceries spending`, `it`, `grocer` + Related (double) | answer with its period and evidence; choices; Related opens in place | captures 05–08 | `SearchWordsTests` (3), captures | answer wording passed; the engine's real answers are **blocked** (no engine commands) |
| S11 | registry fixture | a handler for every iOS key, none extra, capabilities known, titles present, forms are actions | 130 / 0 / 0 | `SearchRoutesTests` (6, including `testNeedsCategoryCountOpensWhatWasCounted`) | passed |
| S12 | stale reply, edit, other budget, Back, Close | stale dropped; refresh with a new context key; another budget closes; Back keeps query, scope and results | as expected | `SearchSessionTests.testStaleRepliesAreDropped`, `testEditRefreshesWithANewContextKey`, `testAnotherBudgetCloses`, `testReturnKeepsTheSearch`, `testOpensAndAnswersTheLatestRequest`, `testNoSessionReopens`, `testFailuresByPrefix` | passed |
| S13 | unknown sentence ID; period; plural rows | never the engine's English; both endpoints shown | as expected | `SearchWordsTests.testUnknownSentenceIsNeverEnglishFromTheEngine`, `testPeriodShowsBothEndpoints` | passed (English only; the other 13 languages wait for Gemini) |
| S14 | hide amounts; cover and the background minute; defaults | page dropped, reveals cleared; cover on inactive; closed after 60 s; nothing written | as expected | `testHidingAmountsDropsThePageAndReveals`, `testCoverAndTheBackgroundMinute`, `testNothingIsWrittenToDefaults`, `testSpentAcrossMasksWhileHidden` | passed |

### S05: register typing, base and candidate interleaved

Bench test: `RegisterTypingBenchTests.testRegisterTypingOnTheSharedSearchWorkload` from `cf7d3f94`. The only change to it is the one-line compile fix above. It measures `RegisterIndex.matching`, the path this branch changed (`Filter.scope`). It does not measure `register_query`, which isn't in the engine here.

- **Workload:** `crates/target/search-workload/workload.json`, built by the repository's `search_workload` example: 50,611 transactions, 24,394,993 bytes, sha256 `6b267b9c…c0537e`. Each run uses 52 keystrokes over 7 phrases × 3 rounds, for 156 samples.
- **Builds:** both builds use `-O` (`SWIFT_OPTIMIZATION_LEVEL=-O`, `build-for-testing`, Debug configuration otherwise), on the same simulator (iPhone 17, iOS 27.0), run with `xcodebuild test-without-building -xctestrun`. Base is `b6d9f7e6` (`340d8249` plus the compile fix). Candidate is `3a294607`; the later commits touch neither `RegisterIndex` nor the register list.
- **Load:** the load average is the 1-minute figure before and after each run. The machine was heavily loaded throughout.

| Run | Build | p50 ms | p95 ms | max ms | first query ms | load before / after |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| base-1 | base | 124.0 | 216.6 | 222.5 | 350.7 | 58 / 304 |
| cand-1 | candidate | 123.9 | 214.5 | 219.7 | 356.4 | 285 / 202 |
| base-2 | base | 125.3 | 212.6 | 221.9 | 361.3 | 202 / 260 |
| cand-2 | candidate | 123.7 | 211.2 | 232.9 | 356.0 | 260 / 218 |
| base-3 | base | 121.1 | 208.0 | 227.8 | 360.6 | 218 / 137 |
| cand-3 | candidate | — | — | — | — | 137 / 74; the test runner was killed (signal TERM) before writing a result, then restarted with nothing to run. No numbers. |
| base-4 | base | 124.1 | 213.8 | 230.6 | 344.0 | 74 / 128 |
| cand-4 | candidate | 124.1 | 214.0 | 221.0 | 374.9 | 128 / 179 |
| cand-5 | candidate | 123.1 | 211.0 | 219.6 | 489.3 | 47 / 132 |
| base-5 | base | 121.9 | 209.1 | 215.3 | 342.8 | 132 / 198 |

- **Medians:** base (5 runs) p50 124.0 ms, p95 212.6 ms. Candidate (4 runs) p50 123.8 ms, p95 212.6 ms. Warm p95 shows no regression.
- **cand-3:** cand-5 replaced it, and base-5 was added to keep the alternation.
- **Slowest phrase:** Arabic `بقالة`, which sets each run's p95. The other six phrases sit at a p95 of 117–140 ms.
- **Caveat:** these are simulator numbers on a loaded Mac, so only the comparison means anything.

## Captures

Captures are in [`captures/ios/`](../captures/ios/). They come from Debug builds with `-sample` (the built-in sample budget) and `-searchDouble` (the debug stand-in for the engine), taken with `xcrun simctl io … screenshot`. They are **not visually verified**. The sheet's contents come from the double, not from the engine.

| File | Device | What it shows | How |
| --- | --- | --- | --- |
| `01-budget-compact-bar.png` | iPhone 17 | Compact Budget bar: Views, month with arrows, ⋯, Search outermost | `-tab budget` |
| `02-transactions-bar.png` | iPhone 17 | Transactions bar: sliders ("Search and filter transactions"), Assistant, ⋯, Search. One magnifier. | `-tab transactions` |
| `03-pushed-report.png` | iPhone 17 | Spending by category pushed from search, Search on its bar | `-searchGo report.spending.categories` |
| `04-more-root.png` | iPhone 17 | More root with Search in its toolbar | `-tab more` |
| `05-sheet-results-choices.png` | iPhone 17 | Best match with choices ("Which one?": three payees), then Payees and Transactions groups | `-searchOpen it` |
| `06-sheet-answer.png` | iPhone 17 | Interpretation with both endpoints, an answer ("$479.75 spent across 2 transactions"), "See these transactions", "How it adds up", Categories group | `-searchOpen "groceries spending"` |
| `07-related-open.png` | iPhone 17 | Related open on the best match (Activity, Spending this month) | `-searchOpen grocer -searchRelated YES` |
| `08-ipad-panel.png` | iPad Pro 11-inch | The bounded search panel over Budget | `-searchOpen "groceries spending"` |
| `09-ipad-budget-bar.png` | iPad Pro 11-inch | iPad Budget bar beside the tabs: overflow ⋯ and Search pinned | no arguments |
| `10-arabic-large-type.png` | iPhone 17 | Arabic, right to left, accessibility large type, sheet with the answer. Search's new strings show in English, as expected before Gemini translates them. The sample's names are English because the sample was created in English on this simulator. | `-searchOpen "groceries spending" -AppleLanguages (ar) -AppleLocale ar_SA`, plus `simctl ui … content_size accessibility-large` (then set back to `large`) |

These were not captured:

- The inline expandable Transactions bar. It isn't built (see below).
- The hidden-amounts sheet.
- An iPhone Duo.

## Test counts

Full iOS suite, run once after the last code change. The tree was this branch's head plus the uncommitted changes committed with this report.

- **Commands:** `xcodebuild build-for-testing … -derivedDataPath build/dd`, then `xcodebuild test-without-building -xctestrun build/dd/Build/Products/UrBudget_iphonesimulator27.1-arm64.xctestrun -destination id=C801ED23-4C50-4933-A995-265D9BA6C963`, on the iPhone 17 simulator (iOS 27.0).
- **Result:** **562 tests executed: 561 passed, 1 skipped, 0 failures.** The skipped test is `RegisterTypingBenchTests`, which skips without its environment variables; S05 above ran it with them.
- **This branch's tests:**
  - `SearchRoutesTests`: 6.
  - `SearchSessionTests`: 10.
  - `SearchWordsTests`: 3.
  - `SearchRegisterTests`: 5.
  - `SavedViewsSchemaTests`: 6.
  - `SavedViewsFixtureTests`: 3.

  That is 33 new tests, all passed. `SavedViewsTests` passed 15/15 and `PageLoadingGuardTests` 4/4.
- **First full run:** it had 2 failures, both mine, which `PageLoadingGuardTests` caught. The search sheet had two spinners of its own, and two delays (scrolling to a focused transaction or a Learn item) hadn't been allowed with a reason. Both were fixed as described above, and the rerun had 0 failures.
- **Base for comparison:** the tracker records iOS 525 at `0cb439e0` and 528 at the shared-reads agent's `97e5a747`.
- **Not run here:** none of the expected translation-coverage failures belongs to the iOS suite.

## What's left

- **Register on the shared matcher.** `register_prepare`, `register_query` and `register_release` aren't in this branch's engine, so the iOS register still filters with `RegisterIndex`. Still to do once they are:
  - The handle lifecycle: release on a revision change, budget switch, lock or background expiry.
  - The matched-leg highlight, and Reserve opening only the 30 leg.
  - The filter states missing, loading, empty and stale (stale amounts withheld, bulk actions and export suspended).
  - Export scope checked against the filtered state.
  - The README's ten cases on iOS.

  `EngineRegisterMatcher` and `RegisterMatches` are ready for this.
- **The engine's search commands** aren't registered on this branch. Every result the sheet shows here comes from the debug double. The real engine's pages, answers, choices and attention groups haven't been on iOS screens yet.
- **Inline expandable Transactions filter bar** (local field, dates, flags, saved views). Not built. The sliders menu holds these for now.
- **Client attention groups.** `sync.review`, `imports.review` and `savedViews.repair` aren't sent through `search_sources` yet. Their handlers exist.
- **Help.** Help doesn't offer "Search Learn" yet. "Search all of UrBudget" isn't offered from Budget's Find a category or from the glossary yet (it is offered from Transactions).
- **Scroll anchors on Settings and Schedules.** The `searchAnchor` environment is set, but those pages don't read it yet, so they open at the top.
- **iPad panel position.** It anchors to the window, not to the measured pane (`paneFrame` is never set).
- **Never run:** VoiceOver, an iPhone Duo, or a physical device.
- **Translations.** The 150 new English strings (8 with plural variants) are listed in `inventory/ios.md`. The `.xcstrings` files weren't changed.

## Defects found elsewhere

- `RegisterTypingBenchTests.swift` at `cf7d3f94` didn't compile (`$0.text` on `JSON`). Fixed here, and the matcher fixed it the same way in `16f453a3`.
- The engine's search commands and the matcher's register commands aren't registered in `crates/urbudget-services` on `lead/search` as of `dbc1f901`. Clients can't reach them yet.
- Before `81e2e038`, `shared/fixtures/saved-views-v2.json` didn't exist. It is now taken here file-only.
- In `05-sheet-results-choices.png`, the double repeats the best match's three payees in the Payees group. That comes from the debug double, not the client. The engine should leave the best match's rows out of its groups. Whether it does hasn't been checked, because there is no engine.
