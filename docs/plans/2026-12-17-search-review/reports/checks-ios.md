# iPhone and iPad · release checks S01–S15

Search UrBudget (Request 57) · the I column of S01–S14 and the iOS side of S15 · [Plan](../../2026-12-17-app-wide-search.md#release-checks) · [Tracker](../tracker.md) · [Earlier iOS report](../../../archive/2026-12-17-search-review/reports/ios.md)

Branch `worktree-agent-a7f1a9e043110d397`, from the combined candidate `1ec0d2cd` (December and Search). Fixes 1–13 and their tests: `429d0642`; `lead/merge` at `874760d0` (the engine column) merged in `ef8377b1`; fixes 14–18 and this report: the commit that adds it.

**Devices.** Two simulators of my own, created for this run and deleted after it: iPhone 17 (`Search-checks-iPhone`) and iPad Pro 11-inch (M5) (`Search-checks-iPad`), iOS 27.0, Xcode 27.1 (27A9275). No physical device, and not the lead's simulator. The Mac was shared with other agents throughout: load averages 21–891 (most of the time above 300), so every timing below is from a busy machine, and S05's comparison alternates the two sides to share it.

**Fixtures.** `docs/plans/2026-12-17-search-review/search-sample.json` (the review's sample), `shared/fixtures/search-register.json` (64 register cases), `shared/fixtures/subcategories.json` (A4), `shared/fixtures/search-engine.json`, the seven measured Needs-a-category cases, the 50,611-transaction workload `crates/target/search-workload/workload.json` (sha256 `6b267b9c…`, 52 keystrokes), and for the app `release-seed.mjs json --variant subrows` in English and Arabic. Synthetic data only.

**Status words.** `passed` only on executed evidence; `failed`; `blocked` (on what); `unexecuted`.

## Summary

| Check | iPhone | iPad | Evidence, in one line |
| --- | --- | --- | --- |
| S01 Shared matcher | passed | passed | 64 shared register cases and the ten examples on the device's matcher; Show all pages through 126 matches (50 + 50 + 26) and See all opens what its count says, at the 72.40 bounds too (fixes 3, 4) |
| S02 Transfers | passed, bank matching unexecuted | passed, bank matching unexecuted | Search counts the receipt once; Savings shows the movement as its legs; Reserve shows the 30 leg alone and clearing it clears that leg only, running and cleared balances follow, a reconciled leg is untouched (fixes 1, 2) |
| S03 Saved views | passed | passed | no rewrite on read, schema 1 inclusive bounds, strict bounds, both account forms, fixed and rolling dates, repair, the downgrade round trip; a view with a later build's query fields is a newer version's and never runs (fix 14); a saved view's result opens the view (fix 15) |
| S04 Attention | passed, refresh-while-opening unexecuted | passed, same | the eight measured cases: the same ids and counts in the shared read, search's count, the register it opens and the widget snapshot (fix 5); no all-clear from a missing source |
| S05 Register performance | passed (model-level typing; UI input-to-render not measured) | unexecuted | three alternated pairs against `ce4c9093` on one simulator, build mode and workload: warm p95 78.6/134.6/198.2 ms against 213.3/352.9/479.2 ms; edits and a concurrent save included |
| S06 Reach | passed, except thumb reach (blocked) | passed, except thumb reach (blocked) | one tap from 13 browsing states, ⌘K, Welcome, results; the field focused each time; nothing opens over a tour or a sheet (fixes 9, 10, 12, 16); large-type Arabic captured, with one open failure: digits typed in the field don't show in Arabic |
| S07 Same answer | passed | passed | the typed question and the category's Spending this month give one answer: 64.20 on `small:0`, `mixed:0`, `credit:0`, 135.80 available, opened by this app; a term and its lesson open separately (`SearchLearnTests`) |
| S08 Subcategories | passed (this app's side) | passed (this app's side) | A4 prepared at schema 3 through this app's calls: Food 55, Groceries 40, Coffee 5, plain 10, available 445, reserve 45, and searching writes nothing; duplicate, archived and invalid references are the engine column's |
| S09 Bills and loans | passed (this app's side) | passed (this app's side) | on 17 December the window is the 17th to the 24th and today stays one day, worded by this app; the template and loan cases are the engine column's |
| S10 Ambiguity and evidence | passed (this app's side) | passed (this app's side) | duplicate child paths (Everyday › Fuel, Travel › Fuel) come as choices this app opens; "Maple last month" offers November as a chip; the rest is the engine column's |
| S11 Destinations | passed | passed | every iOS key has a handler (the regenerated registry with `requiredOn` too); exact focus on legs (fix 2); Settings' anchor; actions open forms, never run |
| S12 Navigation and freshness | passed (after fix 18), report drill-down unexecuted in the UI | passed (after fix 18), Budget drill-down unexecuted in the UI | a result goes above the page in use: a filtered register and a Budget drill-down stay under it for Back (fix 13), without hanging the app (fix 18); midnight and page context (fixes 6, 7); stale replies refused |
| S13 Language and access | passed for English, Arabic, mixed scripts and two quick switches (fix 17); 12 locales blocked; screen readers and Tab directions unexecuted | same, plus Japanese composition | Arabic RTL field and results, `بقالة`, `٧٢٫٤٠`, `７２．４０`; Japanese marked text searched and converted with a tapped Romaji keyboard (iPad) |
| S14 Privacy | passed, app-switcher snapshot blocked, offline and update-required unexecuted | same | hidden amounts in rows, typed bounds kept, practice, empty library (fix 11), short (under a minute) and expired (66 s) background |
| S15 Search performance | measured | unexecuted | 50,611 transactions: cold first result 806 ms, warm keystroke p95 31.7 ms, refresh after an edit p50 554 ms, stale request refused, footprint 241 MB with search and register open |

## Fixes

Each has a test in `ios/UrBudgetTests/SearchReleaseChecksTests.swift` (new; added to `project.pbxproj` by hand) unless named otherwise. No new English; see [inventory/ios-checks.md](../../../archive/2026-12-17-search-review/inventory/ios-checks.md).

| # | Check | Defect found | Fix | Test |
| --- | --- | --- | --- | --- |
| 1 | S02 | In Savings, the row "Reserve" narrows to (the 30 leg) took its cleared mark from the leg but toggling it bulk-set the transaction's status for this account, which sets **every** leg into Savings: clearing the 30 leg uncleared the 20 leg too. | `TransactionLine.legs` keeps the legs a narrowed row stands for; `toggleCleared` then changes only those legs' `transferStatus` (`TransactionsList.clearing`), never a reconciled one, merged into the stored receipt. | `testS02ClearingAReserveRowClearsOnlyItsLeg`: only the 30 leg changes, both ways; the 20 leg keeps cleared, its flag and memo; Savings' cleared balance goes 20 → 50, balance unchanged; reconciled leg untouched; through the repository |
| 2 | S02, S11 | Search's exact focus (`transactions.focus` with `lineKeys`) scrolled to and marked the receipt but never used its line keys: in Savings the focused movement showed 50 with both legs, not the matched leg. | `RegisterIndex.Filter.focus` from `target.focusLines`; the focused row is narrowed as a match on those lines is (the 30 leg alone in Savings; the matched line first on other accounts). No list is narrowed and nothing is selected. | `testS02FocusOnALegShowsThatLeg` (Savings and All accounts; every row still listed) |
| 3 | S01 | "Show all N" on a group asked for a 50-row page and never sent the engine's `nextCursor`: a group of more than 50 matches showed 50. | `SearchSession.more()` sends the cursor with the expanded group; the next page's rows are added under the shown ones (`appending`, by key); the sheet shows "Show more" while the page has a cursor. | `testS01ShowAllPagesThroughEveryMatch` (126 matches: 50 + 50 + 26, each once; new words start over) |
| 4 | S01 | "See all N matching transactions" and "Show all N" printed the group's `total`, which leaves out a receipt the engine lifted into Best match, while the register view (and the expanded group) list it: e.g. `<72.40` said "See all 3" and opened 4. | `SearchGroup.opens(best:)`: the total, plus the best match when it is a row of that group. | `testS01TheTransactionsGroupIsWhatSeeAllOpensHere` (16 queries incl. the bounds at 72.40, Arabic digits, zero hits, chips) |
| 5 | S04 | Search's Needs-a-category link opened the register on the chip with no end date: entries dated after today were listed under today's count (count 1, list 2). | The `transactions.needsCategory` opening is dated through the day, as Budget's notice opens it (`RegisterTarget.needsCategory(on:)`). | `testS04NeedsACategoryAgreesAcrossSearchRegisterAndWidget` (eight cases: shared read, widget snapshot, search count and the list it opens) |
| 6 | S12 | An open search kept yesterday's day after local midnight: the scene's refresh key has no day in it, so answers ("due in the next 7 days") stayed on the old day until something else changed. | `SearchHost` refreshes the open session on `NSCalendarDayChanged` and `significantTimeChange`. | `testS12MidnightRefreshesAnOpenSearch` |
| 7 | S12 | Every refresh (an edit, sync, undo, the day) replaced the session's page context with none, so rows on the account or category search was opened from dropped in rank mid-search. | `SearchSession.update` keeps the page it was opened on. | `testS12MidnightRefreshesAnOpenSearch` (context still Accounts/Savings after the refresh) |
| 8 | S15 | Words typed before the budget's index was built got a page saying the budget was loading and were never asked again: "Searching your budget…" stayed until the next keystroke (desktop polls every 300 ms; Android waits). | `SearchSession` asks again 300 ms after a page with a loading source, unless newer words, a refresh or Close came first. | `testS15WordsTypedBeforeTheIndexIsReadyGetTheirResults` (results arrive with no keystroke; asking stops when complete and on Close) |
| 9 | S06 | Welcome (no budget open) had no magnifier: plan section 3 asks for one action there too. | `SearchBarButton(page: "welcome")` on Welcome's bar (not on the "leave the sample" sheet). | UI run `welcome` below |
| 10 | S06 | Pages and Learn opened from search had no magnifier: the only way back to the results was Back. | `SearchBarButton` on a result's page (`SearchResultPage.place`) and on Learn. | UI `nav` and `nav2`, both devices: the magnifier on the Learn result brings back "available" |
| 11 | S14, S06 | On Welcome (no budget open), typing "add" showed "Your budget can't be searched right now… Try again": the budget's sources answer `unavailable` with no budget, and the sheet read that as a failure. | `SearchPageWire.unanswered(budgetOpen:)`: with no budget open only the app's and Learn's sources can be missing; the notices and "No matches so far" read it. | `testS14WelcomeHasNoBudgetThatCouldntBeSearched`; UI `welcome` (no notice after "add") |
| 12 | S06 | ⌘K opened search over a running tour (the tour's layer stops taps, not key commands). | `SearchHost.begin` starts nothing while a tour is asked for or running. | `testS06NothingOpensOverATour` |
| 13 | S12 | A result was pushed on the tab's root, replacing what was pushed above it: from a filtered Rewards Card register, Learn's Back said "Accounts" and after Back and Close the register and its filter were gone; the same from Budget's Uncategorized drill-down ("Dec 2026"). | Each page that can push a result holds a place on its tab's stack (`SearchStackAnchor`, `.searchResults()` on registers, More's pages and Reports' destinations); `SearchHost` pushes on the last one and drops a result with its page. | `testS12AResultGoesAboveThePageInUse`; UI `nav2`, `nav3` (iPhone), `nav2b` (iPad) |
| 14 | S03 | A view whose query a later build wrote (the shared fixture's v4: `mode` on the query, `weight` on a term), or with a chip of a kind this build doesn't know (`{"field":"mood","value":"happy"}`), was listed as having "a filter this version of UrBudget can't use". It was never run (iOS opens no view with a problem), but the plan asks for upgrade guidance, and for a desktop schema 1 view "Remove them and open" was on, which would have written the newer device's view without that chip. | `RegisterQuery.fromNewerBuild` (a key this build doesn't know on the query, its dates, a chip or a chip's subcategory, or a chip of a kind it doesn't have; register contract section 4 as amended in `ee3c4f1d`) makes `SavedViews.problems` say `newer`: the existing alert "A newer version of UrBudget saved this view. Update UrBudget on this device to open it.", repair off, Delete and Cancel. Search lists it as broken (its result opens that alert) and doesn't count it as one to repair. The view's bytes stay as stored. | `testS03AViewFromALaterBuildIsANewerVersionsAndNeverRuns` (the fixture's v4), `testS03WhatALaterBuildWrote` (each field alone and the `mood` chip; a desktop schema 1 view with that chip is newer, not repairable and kept byte for byte; a known chip or an unreadable value stays "can't use") |
| 15 | S03, S11 | A saved view's search result (`transactions.savedView`) opened the whole register on All accounts: the view's id was dropped. | `SearchResultPage.register` opens the named view on its own account with its filters, dates and order (`RegisterTarget.view`, as another register opens it); one with a problem now opens its Repair alert. | `testS03ASavedViewsResultOpensTheView` |
| 16 | S06 | ⌘K reaches past any sheet to the tabs' shortcut: inside the New transaction editor it opened search over the editor, and a result followed from there (Learn's "Available") was pushed on the tabs behind the editor, which stayed on screen with its draft. | `SearchHost.begin` starts nothing while anything else is presented over the tabs or Welcome (an editor, a form, a confirmation, the assistant's sheet on a narrow window): finish or cancel it first. | `testS06NothingOpensOverATour` (a sheet over the tabs); UI `editor-guard` |
| 17 | S13, S12 | Two quick language switches (Arabic, then back) sometimes left search on the older language: the session's engine calls run on a concurrent queue, so the two refreshes could reach the engine in either order. It then held Arabic's context while the session asked under English's, and the words got no page (`testS13ScriptsAndLanguageSwitches` "timed out back" in 3 of 10 runs, alone too). | `SearchSession.refresh` runs one at a time; a change while one runs is sent after it, as the environment is then. | `testS13TwoQuickLanguageSwitchesReachTheEngineInOrder` (engine work held and run last first: one refresh in flight, then the second; the newest context answers the next words); the switch test passed 8 of 8 repeated afterwards |
| 18 | S12 | Fix 13's places hung the app: opening a result from a register pushed on Accounts (Learn's "Available", Settings' "Hide amounts in the app") left the main thread busy without end, on iPad every time (5 of 5 runs) and on iPhone from Budget's Uncategorized drill-down (3 of 3 runs on the day, after passing earlier). The result's destination was declared on the register itself with a binding made of closures; the register is made again with each pass of its stack, so the destination was another one each time, and the stack updated for it again (`sample` of the app: the register's body and the stack's bar updated about 9 times a second, 100 % CPU). | The destination is declared on a view of its own behind the page (`SearchResultsPlace`), made of nothing that changes, with the pushed result as its own state: a page made again leaves it as it was. | UI `nav2b` (iPad) and `nav3` (iPhone) before and after, below. `testS12AResultPushedFromADrillDownLeavesTheStackAtRest` (a register pushed on a tab, Learn pushed from it, Back through the place's own state) passes after the fix, but it passed before it too: its stack has a bound path, and the loop showed only in the app's own stacks, so the hang itself is checked by the UI runs only |
| — | — | `SearchLearnTests.testLearnOnTheEngine` failed when run alone ("Initialize the native services first."): it relied on an earlier test starting them. | Starts them itself. | the class run alone |

## Checks

Unit runs are `xcodebuild test-without-building` on each simulator with the classes named; the 21 Search, register and saved-view classes ran on both devices (iPhone 144 tests, iPad 145, one opt-in S15 test skipped each time). Their one failure, on both, is `AmountPrivacyTests.testSearchAndWhatsSentKeepTheFigures`, which fails the same way on December's `ce4c9093` (for the lead, below). The same 21 classes on the final build (fixes 1–18): iPhone and iPad each 153 tests, 1 skipped, failing only AmountPrivacy's. Earlier on the day `RegisterMatcherTests.testLoadingReadyStaleAndOneIndexPerRevision` timed out once on iPhone with both simulators busy and passed alone; this column didn't change it or the register's matching.

UI runs use the capture driver with the seeded sample budget (`-seed`, English, or Arabic for S13), reading the accessibility tree (`dump`) and screenshots; plans and captures stayed in scratch. Each "ok" below is a scene whose every step found what it looked for. On the final build these scenes were run again and were ok: iPad `nav2b`, `settingsdrill` (Settings' "Hide amounts in the app" from Rewards Card's register: Back "Rewards Card", then after Back and Close Rewards Card with Back "Accounts"), `editor-guard`, `result-back`; iPhone `nav3`, `nav2`, `editor-guard`, `result-back` and `reach`'s Budget, Transactions and Accounts (one tap on the magnifier, the field focused).

### S01 Shared matcher

- **Status:** iPhone passed, iPad passed.
- **Fixture:** `shared/fixtures/search-register.json` (64 cases, the ten register examples among them); the review sample.
- **Evidence:** `RegisterMatcherTests`, `SearchRegisterTests` (the 64 cases on the device's matcher and register); `testS01TheTransactionsGroupIsWhatSeeAllOpensHere` (16 queries: words, chips, `>72.40`, `<72.40`, `>=72.40`, `<=72.40`, Arabic digits, zero hits; the count matches what opens); `testS01ShowAllPagesThroughEveryMatch` (126 matches as 50 + 50 + 26, each once); `testS01ADeletedReceiptLeavesSearchAndItsRegisterView`; `testS01ExportIsWholeReceipts`. Split isolation is in the shared cases.
- **Open failures:** none.

### S02 Transfers

- **Status:** passed on both, except bank matching: unexecuted (no bank file was imported in this column).
- **Evidence:** `testS02ClearingAReserveRowClearsOnlyItsLeg` (prints `s02 30.00 legs rows`: Savings' "Reserve" row is the 30 leg alone; clearing it changes only that leg, both ways; the 20 leg keeps its cleared mark, flag and memo; Savings' cleared balance goes 20 → 50 with the balance unchanged; a reconciled leg isn't touched); `testS02FocusOnALegShowsThatLeg` (search's exact focus shows the matched leg in Savings and the matched line first on All accounts, with every row still listed). Search counts the movement once (`SearchRegisterTests`).
- **Open failures:** none.

### S03 Saved views

- **Status:** passed on both.
- **Fixture:** `shared/fixtures/saved-views-v2.json` (v1–v4, schema 1, a newer schema).
- **Evidence:** `SavedViewsSchemaTests`, `SavedViewsFixtureTests`, `SavedViewsTests`: the contract's bytes written and read back unchanged, schema 1 read without rewriting and with inclusive bounds, strict `>`/`<` kept, both top-level account forms, a fixed December range stays fixed and rolling presets move on, repair asked for a deleted account or category but not a closed or hidden one, a newer schema listed and kept byte for byte, and an earlier build keeps a schema 2 view (`testAnEarlierBuildKeepsASchema2View`, the downgrade round trip). Then fixes 14 and 15: `testS03AViewFromALaterBuildIsANewerVersionsAndNeverRuns` (the fixture's v4), `testS03WhatALaterBuildWrote`, `testS03ASavedViewsResultOpensTheView`.
- **What iOS did with v4 before fix 14** (the lead's question): it was never sent to the matcher. `SavedViews.problems` found its query had more than the phone's fields and said `unreadable`, so choosing it opened the Repair alert ("It has a filter this version of UrBudget can't use") with repair off, and search listed it as broken. The register kept working and the view's bytes stayed. Only the wording was wrong: it now says a newer version saved it, using the alert and string the newer-schema path already had.
- **Open failures:** none.

### S04 Attention

- **Status:** passed on both; refreshing a local notice while opening it: unexecuted.
- **Evidence:** `testS04NeedsACategoryAgreesAcrossSearchRegisterAndWidget` (the seven measured cases and one dated tomorrow: the shared read, the widget snapshot, search's count and the register it opens have the same ids and counts); `NeedsCategorySetTests`; `SearchClientSourcesTests` (a source that didn't answer is never an all-clear). The guide's threshold is the engine's (`the_guide_waits_for_five_before_it_says_so`).
- **Open failures:** none.

### S05 Register performance

- **Status:** iPhone passed for register-only typing through the register's model (no p95 regression); UI input-to-render not measured. iPad unexecuted.
- **Method:** `RegisterTypingS05Tests` on the candidate and the same harness ([checks-ios-s05-base.swift](checks-ios-s05-base.swift)) on December `ce4c9093`, release Rust and `-O` Swift, one simulator, the 50,611-transaction workload (sha256 `6b267b9c…`), its 52 keystrokes three times, then 30 after an edit and the same during a concurrent save. The sides alternated (base, candidate) three times to share the machine's load; load averages are in the table.

| Pair | Load (1 min) base / candidate | Warm p50 / p95, base | Warm p50 / p95, candidate | After an edit p95 | During a save p95 | Refresh after an edit p50 | Save p50 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 21 / 51 | 125.2 / 213.3 ms | 18.3 / 78.6 ms | 127.4 → 40.8 ms | 213.2 → 104.6 ms | 1,038 → 1,101 ms | 232 → 310 ms |
| 2 | 80 / 356 | 287.2 / 352.9 ms | 30.9 / 134.6 ms | 272.2 → 85.4 ms | 471.7 → 168.3 ms | 2,366 → 3,112 ms | 717 → 363 ms |
| 3 | 422 / 549 | 296.1 / 479.2 ms | 55.6 / 198.2 ms | 327.7 → 124.6 ms | 499.0 → 291.2 ms | 3,397 → 3,536 ms | 1,010 → 1,084 ms |

- Warm typing is 2.4–6.4 times faster at p95 on every pair, with the candidate under equal or heavier load. Refreshing the register after an edit (a new prepared index) is about 6% slower on the quietest pair; it isn't typing, and it runs off the keystroke path.
- **Counts:** the two sides list different receipts on 14 of the 52 keystrokes. The engine column traced all 14 to December's filter and found the candidate right ([checks-engine.md](checks-engine.md), S05). They aren't all smaller: `a` finds 49,458 instead of 50,611, because December's row text held the amount with its currency (" SAR") and 1,153 receipts had an "a" nowhere else; `بقالة` finds 2,871 instead of 185, because December didn't fold Arabic vowel marks (`بَقَّالَة`); `M`, `Ma`, `Mar` find full-width payees; `5` to `5.25` find split lines' own amounts; `zephyr 04` finds receipts of exactly 4.00.
- **Open failures:** none.

### S06 Reach

- **Status:** passed on both for one action from each browsing state, ⌘K, Welcome, results, tours and editor guards, and the large-type RTL capture; thumb reach blocked (it needs people and a physical device, which this column doesn't use). Open failure: digits typed in the field don't show in Arabic (below).
- **Evidence, both devices:** UI `reach`, 13 scenes, each one tap or ⌘K ending with the field focused and the keyboard up: Budget, Transactions, Accounts, Reports, More's root, Learn, Settings, Scheduled, Payees, a scrolled register, a register with a local filter (the magnifier, keyboard up), ⌘K, and Close giving back the screen it was opened over. iPad: the magnifier is the outermost trailing item beside the tabs. Welcome: the magnifier beside "Budget library" focuses the field; the empty field shows New budget, Start here and Learn (fix 9). Results: the magnifier on a page or Learn opened from search brings back the same words (fix 10); Back from a result restores the words.
- **Tours and editors:** `testS06NothingOpensOverATour` (a tour asked for, a tour running, a sheet over the tabs: nothing starts; after, one action). UI `editor-guard`, both devices: in the New transaction editor with 0.42 typed on its keypad, ⌘K now starts nothing (no search field; the editor and its draft stay). Before fix 16 it opened search over the editor; Close gave the editor back with its draft, but a result followed from there (Learn's "Available", iPhone `guard-follow`) was pushed on the Budget tab behind the editor, which stayed on screen.
- **The assistant (open, design):** on a narrow window the assistant is a sheet with no magnifier of its own. ⌘K used to open search over it, and a result then landed behind it; after fix 16 ⌘K does nothing there. Plan section 3 lists the assistant among the places with one action, so it needs a launcher that closes or yields the sheet first. Not run in the UI (the assistant wasn't opened, to stay off the network); beside the app on a wide window it isn't a sheet and isn't affected.
- **Large-type RTL:** Arabic at Accessibility L, captured on both: the field leading on the right, Close on the left, results in Arabic. **Failure (open):** in Arabic, digits typed into search's field aren't drawn: "٣١٨٫٧٥" and "318.75" leave the field looking empty, at the default size and at Accessibility L, though its value holds them and results for 318.75 show; Arabic words show. English digits show. It isn't search's: the register's own search field, unchanged since December, does the same with "٣١٨٫٧٥" in Arabic (value set, field drawn empty). Captures `ar-digits`, `ar-latin-digits`, `ar-large-digits`, `ar-register-digits` (iPhone). Not fixed: whether it's the iOS 27.0 simulator or the app's fields needs a device and December's build.
- **Audit (not fixed, for the lead's triage):** XCUITest's accessibility audit of the results for "maple", the empty field and an answer. iPhone: the Clear search button's hit area is too small; contrast fails or nearly passes on the Learn chip, dates and secondary text; "text clipped" on the field's placeholder and on Weekly check-in, Add transaction, Scheduled and Learn in the empty field's list (none clipped at the default size in the captures); three elements without a description. iPad (empty field; the other two audits timed out under load): Dynamic Type partly unsupported on the scope chips, Close, the field and the empty field's rows, with the same clipped rows.

### S07 Same answer

- **Status:** passed on both.
- **Evidence:** `SearchEngineTests.testDecemberGroceriesBothPaths`: "How much did I spend on groceries in December 2026?" answers 64.20 on `small:0`, `mixed:0`, `credit:0`, opened by this app's register view of exactly those three; the Groceries row's Spending this month, run as its link, gives the same figures and transactions; "How much is left in groceries?" says 135.80. `SearchLearnTests` and UI `learn-result`: a term and its lesson open separately.

### S08 Subcategories

- **Status:** passed on both for this app's side.
- **Evidence:** `testS08A4OnTheEngine`: `shared/fixtures/subcategories.json`'s A4 prepared at schema 3 through this app's import; search gives Food 55, Groceries 40, Coffee 5, plain lines 10, Available 445 and the card's reserve 45; Coffee's row has its path and opens here; searching writes nothing (the revision and schema are unchanged).

### S09 Bills and loans

- **Status:** passed on both for this app's side.
- **Evidence:** `testS09TheWindowNeverWidens` and `SearchEngineTests.testBillsDueThisWeek`: on 17 December the seven days are the 17th to the 24th, every bill in them; "today" stays the 17th.

### S10 Ambiguity and evidence

- **Status:** passed on both for this app's side.
- **Evidence:** `SearchEngineTests.testChoicesAndThePeriodChip`: "fuel last month" gives choices Everyday › Fuel and Travel › Fuel; "Maple last month" offers November 2026 as a chip, which finds Maple Market Express.

### S11 Destinations

- **Status:** passed on both.
- **Evidence:** `SearchRoutesTests` against `shared/fixtures/search-destinations.json` as merged (with `requiredOn` on three destinations and four no longer on the desktop; the test reads the file with the app's `JSON.parse`, which keeps any field it doesn't name, and `SearchDestinationWire` decodes with Swift's default, which ignores unknown keys): every iOS destination has a handler or a listed exclusion, no handler for a key iOS doesn't have, actions open forms. `SearchEngineTests.testEveryDestinationTheEngineReturnsOpensHere` and `testEveryAnswerAndLinkHasThisAppsWords`. UI `goto-settings` ("hide amounts" → Best match "Hide amounts in the app, More › Settings & data", opening Settings at that row) and `learn-result`. Exact focus: fix 2.

### S12 Navigation and freshness

- **Status:** passed on the final build: iPhone from a filtered register, a pushed register and Budget's Uncategorized drill-down; iPad from a pushed register. Fix 13 alone hung the app (fix 18). A filtered report drill-down in the UI: unexecuted on both (the same `.searchResults()` place is on Reports' drill-down and covered by `testS12AResultGoesAboveThePageInUse`).
- **Evidence:** UI `nav2` (iPhone): Accounts › Rewards Card with "Greenleaf" in its field, search for "available", Learn's "Available": Learn's Back says "Rewards Card"; Back gives the results with "available"; "Overspent"; the magnifier; Close: Learn; Back: Rewards Card with "Greenleaf" still in the field and Back "Accounts". UI `nav3` (iPhone): Budget's Uncategorized drill-down, search, Learn (Back "Uncategorized"), Back, Close: Uncategorized with Back "Dec 2026". Before fix 13 the same runs showed Learn's Back as "Accounts" and "Dec 2026" and lost the register and its filter. UI `nav2b` (iPad, final build): Accounts › Rewards Card, search for "available", Learn's "Available": Learn with Back "Rewards Card"; Back gives the results; Close: Rewards Card with Back "Accounts". Before fix 18 the same run, and Settings' "Hide amounts in the app" opened from the same register (`pushes2`), left the app at 100 % CPU with the main thread busy (5 of 5 runs, two builds); `nav3` on iPhone did the same in 3 runs out of 3 after passing an hour and a half earlier on the same build, and passes on the final build. `testS12MidnightRefreshesAnOpenSearch` (fixes 6, 7), `testS12ASwitchToABudgetWithTheSameIdsDropsTheReplyInFlight`, `testS12RenameAndUndoRefreshInPlace`, `SearchSessionTests` (older and repeated request numbers refused), `SearchEngineTests.testFreshnessOnTheEngine`, and S15's stale request.

### S13 Language and access

- **Status:** passed on both for English, Arabic with the existing strings, mixed scripts and (iPad) Japanese composition; the other 12 locales: blocked on translation; screen readers and both Tab directions: unexecuted.
- **Evidence:** `testS13ScriptsAndLanguageSwitches` and `SearchEngineTests.testScriptsPrivacyAndAccess` (`بقالة`, `ألوان`, `٧٢٫٤٠`, `７２．４０`, Turkish İ and ı, ß, two quick language switches; the switches were flaky until fix 17), `testS13TwoQuickLanguageSwitchesReachTheEngineInOrder`. UI `ar-budget`: Arabic, the field leading on the right, "سوق الحي" finds its receipts. UI `ja-keys` (iPad, Japanese Romaji keyboard, keys tapped so the input method composes): "kouhi" stays marked as こうひ while the results follow it, the space bar converts it to 好評で, and nothing sticks. Search's new strings show in English in Arabic and Japanese until they're translated (expected).
- **Open failures:** the Arabic digits in S06.

### S14 Privacy

- **Status:** passed on both for hiding mid-query, typed bounds, practice, empty library, register handoff, and short and expired background returns; the app switcher's snapshot: blocked (XCUITest can't read it); offline and update-required files: unexecuted.
- **Evidence:** `testS14HidingMidQueryPracticeAndEmptyLibrary`; `testS14WelcomeHasNoBudgetThatCouldntBeSearched` (fix 11); `SearchSessionTests` (the minute in the background). UI `hidden`: rows say "Amount hidden" and the typed ">20 <80" stays readable; `short-background` (back within the minute: same words); `expired-background` (66 s: search closed). UI `welcome`: "add" with no budget shows no "can't be searched" notice after fix 11.

### S15 Search performance

- **Status:** iPhone measured; iPad unexecuted.
- **Evidence:** `testS15SearchOnTheWorkload` (opt-in, Debug build, load 280–640): 50,611 transactions; cold first app and budget result 806 ms; warm keystroke p50 19.1, p95 31.7, max 46.1 ms (104); during a save p50 2.9, p95 16.4, max 275 ms (535); refresh after an edit p50 554, p95 633 ms (5); a stale request refused; footprint 158 MB at start, 190 MB with a search session, 229 MB with the workload imported, 241 MB with search and the register open, 234 MB at the end. `testS15WordsTypedBeforeTheIndexIsReadyGetTheirResults` (fix 8). Cancellation and the absence of a per-keystroke ledger clone are the engine's (`a_newer_request_supersedes_a_running_one`).

## Outside iOS, for the lead

1. **`AmountPrivacyTests.testSearchAndWhatsSentKeepTheFigures` fails** on the candidate and the same way on December `ce4c9093` (the assistant's export with amounts hidden; `AmountPrivacyTests.swift:80`). Not Search's; not fixed here.
2. **Engine: a group's `total` leaves out a best match lifted from it**, while contract section 4 says the total counts every match. iOS adds it back (fix 4); desktop and Android should check their "Show all N" and "See all N", or the engine should count it.
3. **Engine: `transactions.needsCategory` has no `to`.** iOS dates it through the day (fix 5); desktop and Android should check that the list they open is what was counted.
4. **Engine and registry: with no budget open, Go to offers destinations that need one** (typing "add" on Welcome: Devices, New group, Add income, Add account). The registry could mark them and the engine leave them out under `NoBudget`. iOS's empty scopes Transactions and Budget are also still listed on Welcome.
5. **Desktop and Android: results over a drill-down.** iOS pushed a result in place of the page it was opened over (fix 13). Check that Back from a result reaches the drill-down or filtered register it was opened from.
6. **Desktop and Android: a saved view's result.** iOS opened the whole register (fix 15). Check that the named view opens with its own filters, and (the engine column's item 1) that a view with query fields this build doesn't know is listed as a newer version's and never sent.
7. **Desktop and Android: search over an editor.** On iOS ⌘K reached past any sheet (fix 16). Check that the shortcut can't open search over an editor with a draft.
8. **S05 counts.** As the engine column found, December's counts aren't the reference: `a` is smaller now (no " SAR"), `بقالة` larger (vowel marks fold).

## Blocked and unexecuted

- **Blocked:** thumb reach (people and a physical device); the 12 locales other than English and Arabic (translation; `ios/scripts/check-translations.mjs` is expected to fail until then); the app switcher's snapshot (not readable from XCUITest).
- **Unexecuted:** bank matching (S02); refreshing a local notice while opening it (S04); S05 and S15 on iPad, and S05's UI input-to-render; a filtered report drill-down in the UI, and Budget's drill-down on iPad, where the plan's tap on Uncategorized opened nothing (S12); the register's own jump (a transfer's other side) from a pushed register, which declares its destination on the register as fix 18's did, but with a state binding (S12); screen readers and both Tab directions (S13); offline and update-required files (S14).
- **Open failures:** Arabic digits not drawn in search's field or the register's (S06, S13; not search's own); the accessibility audit's findings (S06); no one-action launch from the assistant's sheet on a narrow window (S06, a design question).

## Follow-ups

After the engine's follow-ups and the Android column, on `lead/merge` at `79212495`, then merged with `91b9a35b` (the window follow-ups) before the last run. Branch `worktree-agent-a882aaf6a1900839a`. Two new simulators of mine, iPhone 17 and iPad Pro 11-inch (M5), iOS 27.0, deleted after; the machine loaded throughout (load averages up to about 700).

### The engine's Swift changes

The engine agent's edits (no `SearchGroupKind.listing` or `SearchGroup.opens(best:)`; "Show all" and "See all" on `group.total`; `.needsCategory` dated through `args.to`; three tests in `SearchReleaseChecksTests`) built at once and needed no change. First run, before anything of mine, on both simulators: `SearchReleaseChecksTests` 23 passed and 1 skipped (S15, opt-in), `SearchRoutesTests` 7, `SearchEngineTests` 7, `SearchLearnTests` 3. No failures.

### The Android column's items

| # | Item | iPhone and iPad | Result | Test |
| --- | --- | --- | --- | --- |
| 1 | Midnight | Already handled (fix 6): the open session refreshes on `NSCalendarDayChanged` and `significantTimeChange`, and asks with the new day. Writing the test found a related defect, fixed: see below. | Passed; one defect fixed | `testS12MidnightMovesTheDaysItCountsAndRefusesTheDayBeforesReply` |
| 2 | "Due within" | Not reproduced. The result opens Widgets with the Due within row on screen, on both. | Passed | `SearchAnchorTests.testDueWithinIsTheWidgetsSetting` (existing); UI on both |
| 3 | Typing after coming back | Not reproduced. Back from the Widgets result: the field holds "due within" with focus; typing "x" gives "due withinx", on both, before and after the changes here. The field is SwiftUI's, bound to a string: nothing in the app sets the cursor. | Passed | UI on both (no unit test: the cursor is UIKit's) |
| 4 | Escape | Escape was a hidden button's shortcut that closed search at once, whatever was open. It is now Back one step at a time, as Android's: Related links close first, then an expanded group, then search. Not while an input method composes in the field, and not while something (a menu, a form) is shown over search. | Fixed in code; the key itself not verified on a simulator (below) | `testS13EscapeFromAKeyboardIsBack` |
| 5 | Empty scope chips on Welcome | Reproduced on both: with no budget open, the chips were All, Transactions, Budget, Go to and Learn. Now All, Go to and Learn (`SearchSheet.scopes(budgetOpen:)`). | Fixed; checked in the UI on both | `testS06WelcomeOffersOnlyTheScopesThatCanHoldSomething` |

**Item 1, the test.** With the day injected: "What's due in the next 7 days?" counts the 17th to the 24th, and the 18th to the 25th after `dayChanged` on the 18th. The day changing twice refreshes once. "What's due today?" says the 18th. Back from the background on the 19th and Back from a result on the 20th each move to that day. The day before's reply, run after the new day's question, is never shown.

**Item 1, the defect found.** `SearchSession.resume` (Back from a result) and `uncover` (the app coming back within the minute) compared the scene's environment with the session's. The scene's carries no page; the session's has the one search was opened on. So the two never matched: every Back and every return refreshed the engine, and the page context went (rows on the account or category search was opened from lost their lift), which fix 7 had stopped for `update` only. Both now keep the page as `update` does. The test checks that Back with nothing changed refreshes nothing, and that the page stays Budget after Back and after the background.

**Item 4, what couldn't be checked.** On a simulator, the capture driver's Escape (`XCUIElement.typeKey`) never reaches the app. Logging in a diagnostic build showed no press, key command or key-press handler for it, focused or not. Letters, Tab, ⌘K and a test-only ⌘J command did reach it, and ⌘J ran from the sheet's controller as Escape's command now does. The earlier "Escape did nothing" on screen was therefore no evidence either way. Escape with a real keyboard (an iPad with one, or the Simulator app's hardware keyboard) is still to be checked.

**Item 5.** The engine with no budget lists nothing under the Transactions and Budget scopes ("", "maple", "groceries", "add"), so the two chips could only ever show an empty page.

### The privacy test

`AmountPrivacyTests.testSearchAndWhatsSentKeepTheFigures` (item 1 of "Outside iOS, for the lead"): the guess was right. Printed scalar by scalar:

- The export (`AssistantExport.conversationMarkdown`) writes `- Dining out:  240.00 $`, with U+0020 between number and symbol.
- `exactMoney(24_000, "USD")` is `240.00` U+00A0 `$`: the screen's no-break space.
- The figure is kept, and the mask (U+2022 ×3) is nowhere in the file.

`CurrencyText.plain` turns the no-break space into an ordinary one for the file, as intended, so the export was right and the test wasn't. The test now compares with `CurrencyText.plain(exactMoney(…))` and also checks that the mask is absent. It passes on both simulators. (Not changed: the line has two spaces after the colon when the row has no detail.)

### Tests, last run

On the branch's last build (after the merge with `91b9a35b` and Request 59's row fix), both simulators, `test-without-building`:

| Class | Tests | iPhone 17 | iPad Pro 11-inch (M5) |
| --- | --- | --- | --- |
| `SearchReleaseChecksTests` | 27 (S15 skipped, opt-in) | passed | passed |
| `SearchRoutesTests` | 7 | passed | passed |
| `SearchRegisterTests` | 5 | passed | passed |
| `SearchWordsTests` | 4 | passed | passed |
| `SearchEngineTests` | 7 | passed | passed |
| `SearchLearnTests` | 3 | passed | passed |
| `SearchSessionTests` | 10 | passed | passed |
| `SearchAnchorTests` | 4 | passed | passed |
| `SearchPanelTests` | 5 | passed | passed |
| `SearchClientSourcesTests` | 7 | passed | passed |
| `AmountPrivacyTests` | 8 | passed | passed |
| `TargetChangesTests`, `TargetChangesStoreTests`, `TargetChangesEngineTests`, `GuideTests` (for Request 59's title) | 7, 3, 3, 32 | passed | passed |

132 tests on each, 1 skipped, no failures. Before the merge, the same run on both had one failure, in the new Escape test's check under something shown over search: it dismissed without waiting for the presentation. The test now waits for both; nothing in the app changed.

### Commits

- `05dea31b`: Back keeps the page, Escape is Back, Welcome's scopes, the privacy test, and the three new tests.
- `07f2dc05`: the merge with `lead/merge` at `91b9a35b`.
- The Escape test's wait, and this section: the commit that adds it.
- Request 59's commits for the same branch are in [target-changes-ios.md](../../../archive/2026-12-17-implementation/reports/target-changes-ios.md#captures).

No new English strings, so `inventory/ios-followups.md` wasn't needed.

## Commands

Build (Debug, for tests and the app), from the worktree:

```
CARGO_INCREMENTAL=0 xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<sim> \
  -derivedDataPath <scratch>/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- build-for-testing
xcodebuild test-without-building -xctestrun <scratch>/dd/Build/Products/UrBudget_iphonesimulator27.1-arm64.xctestrun \
  -destination id=<sim> -only-testing:UrBudgetTests/<Class> …
```

S05 bench builds (both sides): `RUST_PROFILE=release … SWIFT_OPTIMIZATION_LEVEL=-O build-for-testing`, then
`TEST_RUNNER_URBUDGET_S05=1 TEST_RUNNER_URBUDGET_S05_OUT=<json> TEST_RUNNER_URBUDGET_SEARCH_WORKLOAD=<workload> xcodebuild test-without-building … -only-testing:UrBudgetTests/RegisterTypingS05Tests`. December's side is `ce4c9093` in a separate worktree with [checks-ios-s05-base.swift](checks-ios-s05-base.swift) appended to its `UrBudgetTests.swift` (and six `private`s removed so the test can see the register's types; nothing else changed).

UI: the capture driver (`scripts/screenshots/ios-driver`) copied to scratch with five check-only steps added there (`key` for ⌘K, `value` to log a field's value and keyboard focus, `audit` for XCUITest's accessibility audit, `background` and `activate`); not committed.
