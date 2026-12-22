# Release checks S01–S15, Android column · report (Request 57)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/android-checks/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

**Where and on what:**
- **Branch:** `worktree-agent-aa7effa3e2b4fbbcc`, started from `1ec0d2cd` (lead/merge: December plus Search).
  - lead/merge `874760d0` (the engine column, including its fixes `850ccf0a`) is merged in at `8d48a597`.
  - The fixes are the commits below; the final commit is the one that adds this report.
  - December without Search, for S05, is `ce4c9093`. It was built from a separate worktree, since removed.
- **Device:** every on-device result is from the headless emulator `emulator-5556`.
  - AVD `urbudget_phone`, `sdk_gphone64_arm64`, Android API 37, 1080 × 2424 at 420 dpi, Gboard.
  - The app was installed as its own copy, `app.urbudget.searchchecks` (`-PdebugSuffix=.searchchecks`), debug build, `arm64-v8a`, and uninstalled at the end.
  - No phone was used. Other sessions' packages on the emulator were left alone.
- **Load.** The Mac (14 cores) was shared with other sessions' simulators, emulators and builds.
  - Its one-minute load average ran from about 90 to 1,000, mostly 200–900.
  - The emulator killed the app many times for missing its startup deadline (`failed to complete startup`), and the launcher stopped answering once.
  - A UI dump sometimes took a minute, or returned no window at all.
  - **Every timing here is an emulator figure under that load. None of them says anything about a phone.**
- **Data:** synthetic only.
  - `search-register.json` (the review's sample, SAR, 64 shared register cases).
  - `search-engine.json`.
  - `subcategories.json` case A4 at schema 3.
  - A VND mixed-scripts budget written in the test.
  - The release seed: `release-seed.mjs`'s seed with `--variant subrows`, in en and ar ("Family Budget", USD; the ar seed in SAR). Pushed by a copy of its Android path made for this package (`seed-android.mjs` refuses any package but its own).
  - The shared 50,000-transaction workload: `search_workload.rs`, 50,611 transactions, 52 keystrokes.
- **How the app was driven.**
  - App-level checks went through adb: `uiautomator dump` to read the screen; `input tap`, `input text`, `input keyevent` and `input keycombination` to act. These are real input events into the emulator, from a hardware-keyboard device (Ctrl+K, Tab, Escape) as well as touch.
  - Engine-level checks ran as instrumented tests in the app's process, against the engine on the device, through the app's own clients (`SearchSession`, `RegisterReads`, `SearchRoutes`).

## The A column

| Check | Status | Evidence, in one line |
| --- | --- | --- |
| S01 Shared matcher | **Passed**, after one fix; pagination, deletions and export unexecuted | Device: all 64 shared register cases through Android's `RegisterReads` path, drawn on their side. Search and the register agree on 7 scripted queries. The focused receipt's own filter now goes through the matcher (`13068650`). |
| S02 Transfers | **Passed** (search, register, handoff); clearing, reconciliation and balances unexecuted on screen | Device: `account:Savings` gives one row; `account:Savings Reserve` gives `legs:1` and opens the register on that leg alone; "Reserve" on Savings gives 1 line and 1 receiving row. |
| S03 Saved views | **Passed**, after one fix | A later build's fields, or chip kinds, make a newer view: never sent or rewritten (`640e70ba`). On the device, a newer view chosen from search opens the newer dialog with the bytes kept. 32 JVM and 2 device tests. |
| S04 Attention | **Partial.** Bank-message attention passed; the category-count comparison across surfaces unexecuted | Device: bank messages are the engine's attention group. On screen: Budget's "2 transactions need a category… $28.55" and search's Needs attention row. Counts weren't compared, so no all-clear is claimed. |
| S05 Register performance | **Blocked** (input-to-render, on host load); the match step measured | Emulator, 50,611 transactions, 52 keystrokes, three rounds. Match step medians, December 1,173 / 3,266 ms against candidate 226 / 1,027 ms (p50 / p95); the candidate was faster in every round. Both builds stalled typing into the real register under load 400–900. |
| S06 Reach | **Passed**, after one fix; Settings via More, tours and the walkthrough unexecuted | One tap opens search focused, with the keyboard up, from 10 page states, the More sheet, Learn and Welcome. Ctrl+K works from Budget. Arabic at 1.3× puts the magnifier top-left. Ctrl+K opened search over a form with a draft, and now waits for an editor, a selection or a tour (`53d7500f`). |
| S07 Same answer | **Passed** | Device: 64.20 on `small`, `mixed` and `credit` by both paths; 135.80 available; the term opens apart from its lesson. |
| S08 Subcategories | **Passed** | Device, A4 at schema 3: 55 / 40 / 5, available in the parent 445, card reserve 45. |
| S09 Bills and loans | **Passed** | Device: the window on 17 Dec is 17–24 Dec; the rent link; paused insurance; the planless loan; what's owed 1,500.00. |
| S10 Ambiguity and evidence | **Passed** | Device: two Fuel paths, with the pick keeping November; two VTI holdings; two cards. |
| S11 Destinations | **Passed**, after one fix; a holding row unexecuted (no holdings in the seed) | The handler matrix holds on the device and in JVM tests. On screen, settings, bill, report, loan, lesson preview and form all open and Back returns to search with the query. "Due within" opened Settings without the row, and now opens Widgets at its nudges (`c20d8532`). |
| S12 Navigation and freshness | **Passed**, after two fixes; sync blocked; edit, undo and rename on screen unexecuted | Midnight fix (`418d0950`). Device: same ids mid-query, two language switches, a phone save found on the next query. A report kept its tab and period across two searches. Typing after Back from a result went in front of the query, and now adds to it (`04a01ea0`). |
| S13 Language and access | **Passed** for en, ar and mixed scripts, after one fix; 12 locales blocked (Gemini); TalkBack blocked (people) | Device: بقالة, ٧٢٫٤٠, ７２．４０, Turkish, ß, Japanese, VND, ألوان. Arabic RTL at 1.3× on screen; Ctrl+K, arrows-then-typing and Tab both ways. Escape did nothing, and now acts as Back (`aeafcf70`). |
| S14 Privacy | **Passed**; typed bounds while hidden, speech and offline unexecuted | Practice, no budget, update-required, no writes, no query in the log. On screen: the excerpt becomes "Matched memo" when hidden; one-figure reveal then remask on return; a 5.6 s return keeps search and a 77.6 s one ends it; the recents picture is blank while search is open. |
| S15 Search performance (Android side) | **Measured** (emulator figures). No ledger clone per keystroke and no stale page: passed. The plan's proposed time targets: not judged on this emulator | 50,611 transactions with the register and search open: warm keystrokes 59 / 114 ms and 97 / 362 ms (p50 / p95) in two runs; no native growth per keystroke (max 2.5 MB); 0 stale pages; a save found on the next query; peak RSS 1.38–1.44 GB. |

## Fixes, each with its test

All the fixes are in `android/`, on this branch.

No new strings. The one message a fix shows was already there: "A newer version of UrBudget saved this view. Update UrBudget to open it." (`views_problem_newer`). So `inventory/android-checks.md` has nothing to list and wasn't created.

1. **`418d0950` An open search takes the new day at local midnight (S12).**
   - **The defect.** The session's `asOfDate` was set when it opened and then kept. A search left open past midnight, or on a phone asleep across it, kept answering as of the day before: "due in the next 7 days", "this month" and relative dates were a day behind.
   - **The fix.**
     - `SearchController` takes the day from a clock it is given.
     - `SearchHost` wakes at the next local midnight while search is shown and calls `dayChanged()`, which refreshes the session on the new day.
     - A query on a later day than the session's refreshes first.
     - A reply to a request made on the earlier day is refused as stale, as any reply to an earlier context is.
   - **Test:** `SearchControllerTest.midnightRefreshesTheDayAndRefusesTheDayBeforesReply` (JVM; fails without the fix).
2. **`13068650` Search's focused receipt narrows through the shared matcher (S01; lead item 1).**
   - **The defect.** I traced every caller of `RegisterIndex.matching`. One live path still filtered the register with the phone's own Kotlin filter: the register search opened on one receipt (`transactions.focus`). Once a search or a filter was chosen there, it listed `index.matching(filter)` with the search text. It could disagree with search and with every other register on money-back words, a named account's legs or the currency code.
   - **The fix.**
     - The choice moved into `registerPick`. Membership is now the matcher's whenever anything is chosen.
     - With nothing chosen, the focused receipt is still shown in the whole register.
     - A receipt that's gone is still the missing state.
   - **Test:** `RegisterPickTest` (JVM, three tests, with a stand-in matcher; the first fails without the fix).
   - **`RegisterIndex.matching` stays and isn't dead.** It lists the whole register on its account, in order. It applies a search only where the matcher can't be asked: an engine without register reads, which a release build never is, since the engine ships inside the app.
3. **`640e70ba` Saved views from a later build (S03; lead item 2 and its addition).**
   - **The defects.** Android read such a view as its own.
     - A later build's chip field (`weight`) was carried into the register's query. The engine refuses it (`REGISTER_BAD_QUERY`), so the register showed "Couldn't load".
     - A query-level field (`mode`) was dropped without a word.
     - A chip of a kind Android didn't know (`{"field":"mood"}`) was `UNREADABLE`. "Remove them and open" kept it, so the query failed there too, or rewrote the view without the newer device's filter.
   - **What counts as newer now.** `SavedViews.newer` also covers a schema 2 query, or a desktop schema 1 view's chips, that carries either of these:
     - a key this version doesn't know, at any level: the query, its dates, a chip, or a category's choice of lines;
     - a chip of a kind this version doesn't know.

     The key sets are the engine's own (`search::query`, `deny_unknown_fields`).
   - **How such a view behaves.**
     - It is listed with the existing newer line and offers no repair.
     - It is never sent, updated or renamed, and its bytes are kept. Delete stays available.
   - **Known kinds with unreadable values.** `RegisterQueries.readable` now judges only known kinds' values, including the matcher's fixed choices: status, approval, categorization, kind and scope. "Remove them and open" leaves such a chip out, as its label says.
   - **Choosing it from search.** Search's choice of a view that can't open as saved (newer, or with a problem) used to run it and land on "Couldn't load". It now opens the register's views list on the dialog that choosing it there shows: the plan's "Prompt to repair a broken view".
   - **Tests.**
     - JVM, `SavedViewsV2Test`, new: `queryFieldsALaterBuildAddedMakeItANewerView` (each level, and a chip kind), `openingAnywayLeavesOutAChipThisVersionCantRead`, `searchHandsAViewToAskAbout`.
     - JVM, updated to the contract's rule: `repairIsOnlyForProblemsItUnderstands` (an unknown kind was UNREADABLE) and `unknownFieldsAreKeptAtEveryLevel` (query-level unknowns were editable).
     - JVM, `SavedViewsFixtureTest.aViewFromALaterBuildKeepsItsUnknownFieldsWhenEdited`. The fixture's v4 view is now a newer one, and the test still checks that unknown fields outside the query survive an edit.
     - On the device: `SavedViewsAskingUiTest` (two tests).
4. **`53d7500f` Ctrl+K waits for an editor, a selection or a tour (S06).**
   - **The defect.** A hardware keyboard's Ctrl+K opened search over anything. On the emulator, with the add-transaction form open and a memo typed, Ctrl+K opened search over the form.
     - The plan (section 3): "Multi-select, an exclusive editor, the setup walkthrough, an active tour or a blocking confirmation: Finish or cancel the mode first, then one action. A draft must never be discarded by a shortcut."
     - The magnifier already followed this rule: it isn't on the form, and a selection's bar replaces the bar it sits in. Only the shortcut ignored it.
     - Choosing an editor result from there (a loan's details, say) replaces the open form (`openEditor`), so the draft would be lost.
   - **The fix.**
     - `SearchGuards`: the app holds it while an editor or a tour is open (`App.kt`) and while the register has a selection (`TransactionsScreen.kt`).
     - The transaction form beside a large screen's register isn't counted, because leaving it already asks first.
     - A Ctrl+K while one holds does nothing and isn't kept for later.
   - **Test:** `SearchUiTest.ctrlKWaitsForAnEditorOrSelectionToEnd` (device).
5. **`aeafcf70` Escape from a keyboard is Back in search (S13).**
   - **The defect.** With a hardware keyboard, Escape did nothing in the search window: pressed twice, the field kept its focus and its text. The window is a dialog, and a dialog stops treating Escape as Back once the app answers Back through `OnBackInvokedCallback` (`enableOnBackInvokedCallback="true"` in the manifest).
   - **The fix.** The window takes Escape itself, as Back without the on-screen keyboard's step: Related first, then a group, then close. The plan's keyboard rule: "Escape restores the invoker".
   - **Test:** `SearchUiTest.escapeFromAKeyboardIsBack` (device).
6. **`c20d8532` "Due within" opens the Widgets page at its nudges (S11).**
   - **The defect.** `settings.dueWithin` opened Settings at Preferences, which has no such row. On Android the row ("Due within", how far ahead a short-bill nudge warns) is on the Widgets page, under the bill nudge it belongs to.
   - **The fix.** The route is now `Page(Widgets, "nudges")`, and the Widgets page scrolls to its nudges when asked.
   - **Test:** `SearchRoutesTest.dueWithinOpensTheWidgetsPageAtItsNudges` (JVM). It ties the route's anchor to the page's.
7. **`04a01ea0` Typing after search comes back adds to the query (S12).**
   - **The defect.** Search that came back with its query (Back from a result) opened its field with the cursor at the start. The next letters went in front of the query: "due within" after a bill's Back became "due withinMetro Fiber".
   - **The fix.** The field keeps its own cursor and puts it at the end of any query it didn't type itself: one it came back with, opened on, or cleared.
   - **Test:** `SearchUiTest.typingAfterTheQueryComesBackAddsToIt` (device).
8. **Tests only.**
   - **`0366db3d`, `3fad1944`, `3589d12a`.** Device tests:
     - S07–S10 through the phone's session client;
     - S12: same ids opened mid-query, two quick language switches, a save found on the next query;
     - S13: scripts and digits, Turkish, German, Japanese and VND;
     - S14: access states, no writes, no query text in the log.
   - **`7b748ec5`.** The S02 device test.
   - **`bffa1897`. The opt-in harnesses:**
     - `RegisterTypingUiCheck` (S05, typing into the real register).
     - `SearchPerformanceDeviceCheck` (S15).

     Each runs only with `-e perf 1`.

## Per check

### S01 Shared matcher

- **Passed on the device.** `RegisterMatcherFixtureTest`: all 64 cases of `shared/fixtures/search-register.json` (the review's ten examples, split isolation, zero hits, 72.40 strict and inclusive, the Savings legs, money back, schedules) read through Android's own path (`register_prepare`, `register_query`, the reply's bitset and line ordinals in `RegisterReads`) give the matcher's receipts and lines, and the register draws exactly those receipts on its side (`RegisterIndex.select`).
- **Passed on the device:** search and the register agree. `scriptsAndDigitsTypedOnAPhoneFindTheSameReceiptsInSearchAndTheRegister`: for seven queries (بقالة, ٧٢٫٤٠, ７２．４０, 72.40, cafe, "Market Maple", apples), global search's Transactions scope and the register's own search list the same receipts.
- **JVM, passed:**
  - `RegisterReadsTest` (9, including the ten examples, the Reserve leg and the 72.40 bounds).
  - `RegisterIndexTest` (7).
  - `RegisterPickTest` (3, new).
- **Fixed:** the focused receipt's own filter (`13068650`, above).
- **Unexecuted on Android:** pagination of a long See all, a deletion while a page is open, and whole-receipt export. The phone has no register export.

### S02 Transfers

- **Passed on the device.** New test `SearchChecksDeviceTest.aTransferIsOneReceiptAndReserveOpensOnlyItsThirtyLeg` (`7b748ec5`):
  - `account:Savings` lists one `legs` row.
  - `account:Savings Reserve` gives `legs` with line `legs:1` only, matched on its memo. Its row opens the register on `legs` with `lineKeys` `[legs:1]`: the phone expands the movement and lights the 30 leg alone.
  - `account:Savings Vault` gives `legs:0`.
  - "Reserve" alone on All accounts finds nothing (contract section 7).
  - On the Savings register, "Reserve" is `legs` with line 1 and one receiving row; with no query it is both lines and two receiving rows.
- **How it ran.** It passed at the final build. Its first run failed on the test's own expectation: with nothing chosen, the register's reply names no lines for a receipt matched whole, and the register draws both legs. The test now reads it that way.
- This runs on the engine with `850ccf0a` (the engine column's two S02 fixes), merged in here.
- The register's side of the same cases (flags, uncleared, the 30 by amount, 50 as the side's total) is in the 64 shared cases above.
- **JVM:** `RegisterDisplayTest` (2): an incoming leg's sign, and a receiving account summing only its own legs.
- **Unexecuted on the phone's screens:** clearing one leg, reconciliation, running balances and bank matching. These are ledger behaviour, passed in the engine column's leg tests; the phone draws them.

### S03 Saved views

- **JVM, passed:** `SavedViewsTest` (14), `SavedViewsV2Test` (12), `SavedViewsFixtureTest` (6). They cover:
  - no rewrite on read, and fixed and advancing dates;
  - both top-level account forms and inclusive bounds;
  - the downgrade round trip on the shared fixture;
  - the newer-view rule above (`640e70ba`).
- **Device, passed:** `SavedViewsAskingUiTest` (2). A newer view, chosen from search or from the list, opens the repair dialog with the newer line, "Remove them and open" disabled, nothing applied, and the store unchanged.
- **Driven on the device** (seeded en, `saved-views.xml` written with a newer view "Rent weighted", carrying an unknown chip field, and a plain view "Maple runs"):
  - Search finds "Rent weighted".
  - Choosing it opens the views list on "Repair “Rent weighted”" with "• A newer version of UrBudget saved this view. Update UrBudget to open it.", "Remove them and open" not enabled, and Delete view and Cancel offered (`captures/android-checks/s03-newer-view-from-search.png`).
  - The register showed no error.
  - The prefs file was byte-for-byte unchanged.
- **The plain view chosen from search:**
  - It opens the register with its filter applied: the register's search field says "Maple".
  - The release seed has no Maple, so the list says "No matches… Clear filters".
  - No error, and the prefs were unchanged.
- **Observation, not a defect:** for a newer view the dialog keeps the repair dialog's title ("Repair …") and its line "Opening it without them would list more transactions than the view did.", which doesn't apply when nothing can be removed. This is the existing newer path the lead asked to reuse. A newer-only wording would need new strings.

### S04 Attention

- **Device, passed:** `SearchEngineDeviceTest.bankMessagesWaitingAreTheEnginesAttentionGroupAndOpenTheirPage`. The phone's own attention (bank messages waiting) is the engine's attention group, and it opens its page.
- **Driven (seeded en):**
  - Budget says "2 transactions need a category. $28.55 counts as overspending until they have one." and "Overspent category".
  - "what needs attention" in search shows a Needs attention row.
  - The Spending report says "$28.55 of spending still needs a category".
- **Unexecuted:** the category-count comparison across Search, the check-in, the first-month guide, the widgets and the register, and the guide's display threshold. The driver didn't open the row, and the other surfaces weren't counted, so I make no all-clear claim. The engine column ran the category-count probe on the shared read.

### S05 Register performance (emulator figures)

**Match step, measured.**
- **Setup:**
  - `RegisterTypingDeviceCheck` on the 50,611-transaction workload, 52 keystrokes, interleaved, three rounds each.
  - Each round is a warm-up pass and three timed passes.
  - Same emulator, same debug build mode with `largeHeap`, same data.
- **What is compared:**
  - December's way (`ce4c9093`): the register's own `RegisterIndex.matching`.
  - The candidate's way: the engine's `register_query` on a prepared index, then `RegisterIndex.select` for the side and order.
  - Drawing the lines is the same work either way and isn't timed.
- **Preparation:** index built in 13,436 ms; `register_prepare` in 1,023 ms.
- **Differences:** 16 of 52 keystrokes list a different count. That is expected: December's own filter matched words the shared matcher doesn't, such as the currency code. The engine column covers it.

Each round's p50 / p95 / max, in ms:

| Round | December (base) | Candidate | Load average during the round |
| --- | --- | --- | --- |
| 1 | 2,136.4 / 7,889.2 / 11,170.9 | 148.0 / 829.5 / 2,551.6 | 445–893 / 775–846 |
| 2 | 1,173.3 / 3,265.5 / 7,383.6 | 225.5 / 1,027.3 / 3,797.0 | 376–844 / 290–375 |
| 3 | 829.2 / 3,232.8 / 19,507.3 | 265.5 / 2,356.6 / 10,804.2 | 149–290 / 153–334 |
| **Median of rounds** | **1,173.3 / 3,265.5** | **225.5 / 1,027.3** | |

**What the figures show.**
- On this emulator, under this load, the candidate's match step is faster than December's in every round, at p50 and at p95.
- The host load moved between rounds by more than the difference between them in places, so the ratios mean little. The direction held in every round.

**Input to render, blocked on the host load.**
- `RegisterTypingUiCheck` types into the real register and waits for each keystroke's lines.
- On both builds the register took 150–180 s to open the workload, under load 400–900.
- Both stalled at the first keystroke "M": the field said "M" while the register still held its earlier filter, past the check's limit.
- **Not measured, so not claimed:** warm input-to-render p95, edits while typing, and a concurrent save.

### S06 Reach

**Passed: one tap on the magnifier opens search with the field focused and the keyboard up.**
- **Where:** the seeded en budget. Close returned to the same page and state, and the magnifier was the bar's last button.
- **Page states:**
  - Budget, and Budget scrolled.
  - Transactions with the register's own search "Maple" open and its keyboard up.
  - Transactions scrolled.
  - Accounts, and an account's register.
  - Reports, and a pushed report.
  - Learn.
- **The More sheet:** 61 px from the right edge. Elsewhere it was 67 px.
- **Welcome:** "dark mode" there opened Appearance.
- **A hardware keyboard:** Ctrl+K from Budget opened search focused.

**Arabic at 1.3× type: the magnifier is top-left.**
- The Budget bar has it at x 68–123 of 1080; the register's bar too.
- Search opens focused with its Close at the left and the field right-to-left (`captures/android-checks/s13-ar-large-type-budget.png`).
- Also on the device: `SearchUiTest.inArabicItIsAtTheTopLeft` and `theMagnifierIsTheBarsLastButtonAndA48dpTarget`.

**Failed, then fixed (`53d7500f`): editor and selection guards.**
- **Before the fix:**
  - With the add-transaction form open and "draft s06" typed in its memo, the form had no magnifier, but Ctrl+K opened search over it (`captures/android-checks/s06-ctrl-k-over-form-before.png`).
  - On closing search the draft was still there. Choosing an editor result from that search would have replaced the form.
- **After the fix:**
  - On the form, Ctrl+K leaves the form and its draft as they are: search not open, draft visible (`s06-ctrl-k-on-form-after.png`).
  - With one transaction selected ("1 selected"), the selection bar has no magnifier, Ctrl+K does nothing, and the selection stays (`s06-ctrl-k-in-selection-after.png`).
  - Test: `SearchUiTest.ctrlKWaitsForAnEditorOrSelectionToEnd`, passed on the device.

**Unexecuted:**
- Settings reached from the More sheet: the driver didn't find the row on screen.
- An active tour, and the setup walkthrough. The guard covers a tour (`Tour.active`); the walkthrough has no shared flag to read, so it isn't covered.

**Blocked, needs people:** thumb reach and TalkBack.

### S07–S10 The same answers

**Passed on the device:** `SearchChecksDeviceTest.theReviewsFiguresAsThePhoneReadsThem`, through the phone's session client on the engine.
- **S07:**
  - December Groceries spent 64.20 on `small`, `mixed` and `credit`, by the typed question and by the linked row.
  - Available 135.80 (assigned 200.00, activity −64.20).
  - "available" opens `term:available`, apart from its lesson.
- **S08:** A4 at schema 3, October 2026.
  - Food & Drinks 55, Groceries 40, Coffee 5.
  - Available in the parent 445, and the card reserve 45.
  - The Coffee row is a subcategory at Everyday › Food & Drinks › Coffee.
- **S09:**
  - On 17 December, the seven-day window is 17–24 December.
  - Rent is the linked entry `scheduled:rent:2026-12-01`.
  - Paused insurance is inactive.
  - The planless car loan has a balance of 15,000.00.
  - "What do I owe" shows required 1,500.00 with no arrears or extra.
- **S10:**
  - Fuel offers two paths (Everyday › Fuel, Travel › Fuel), and the picked one keeps November.
  - VTI offers two holdings, and two cards offer a choice.

**Also on the device:** `everyAnswerIsOneThePhoneWordsWithTheFiguresItReads`. Every answer kind the engine returns has Android wording for its figures.

### S11 Destinations

- **Device, passed:** `SearchEngineDeviceTest.everyDestinationTheEngineReturnsHasAnAndroidHandlerAndRoute`.
- **JVM, passed:** `SearchRoutesTest` (11, one new). Every Android key has a handler and a route, and the handler list is exactly Android's keys. It also reads the new `requiredOn` in `search-destinations.json` (lead item 3: no Kotlin decoder in the app reads that file, and nothing on Android changed).
- **Driven (seeded en).** Each result opened its page, and Back returned to search with the query in the field. Each row gives the search, what it opened, and how many Backs it took:

  | Search | Opened | Backs to search |
  | --- | --- | --- |
  | "dark mode" | Settings at Appearance | returned (not counted) |
  | "spending report" | Spending by category | returned (not counted) |
  | "Metro Fiber" (the payee) | its register | returned (not counted) |
  | "Metro Fiber" (the 12/22 bill) | the schedule at that date, Repeat Monthly | 2 |
  | "Auto Loan" | the loan's details form, focused on the rate | 3: the keyboard, the form, then search |
  | "Index Portfolio" | that account's register (the seed has no holdings, so a holding row was unexecuted) | 1 |
  | "what is a split transaction" | the lesson "Adding what you spend" as a preview, at 1 of 4 | 2 |
  | "add transaction" | an empty transaction form | 2 |

- **Nothing was saved:** the app's preferences were unchanged after all of these.
- **Failed, then fixed (`c20d8532`): "Due within".**
  - It opened Settings & data at Preferences, which has no such row (`captures/android-checks/s11-due-within-before.png`).
  - On Android the row ("Due within", how far ahead a short-bill nudge warns) is on the Widgets page, under the bill nudge it belongs to.
  - `settings.dueWithin` now opens the Widgets page scrolled to its nudges.
  - Test: `SearchRoutesTest.dueWithinOpensTheWidgetsPageAtItsNudges`, which also ties the route's anchor to the page's.
  - **After the fix**, on the emulator, "due within" opens Widgets with Nudges at the top and the "Due within · 7 days" row on screen. One Back returns to search with "due within" (`s11-due-within-after.png`).
- **Observation:** an editor destination (the loan's details, a schedule, a form) takes one Back more than a page to return to search. The first Back closes the editor and the next returns, because the Back that returns to search waits until no editor is open. That respects the editor guard; it isn't a defect.

### S12 Navigation and freshness

**Passed: freshness, on the device.**
- `aBudgetWithTheSameIdsOpenedMidQueryNeverShowsTheOther`.
- `twoQuickLanguageSwitchesRefuseEveryEarlierReply`.
- `aSaveOnThePhoneIsFoundOnTheNextQueryAfterTheRefresh`: a memo saved through the phone's edit path is found by the next query after the refresh.
- `SearchEngineDeviceTest.refreshLanguageAndCloseLeaveNothingStale`.

**Fixed (`418d0950`): crossing midnight.**
- `SearchControllerTest.midnightRefreshesTheDayAndRefusesTheDayBeforesReply` (JVM, 12 in the class pass).
- Not on the device, because the emulator's clock is shared with other sessions.

**Failed, then fixed (`04a01ea0`): typing after Back from a result.**
- **Before the fix:** search came back with its query, but the field's cursor was at the start. On the emulator, after Back from a bill, "due within" typed into the field that held "Metro Fiber" gave "due withinMetro Fiber" and no matches (`captures/android-checks/s12-typing-after-back-before.png`).
- **After the fix:** "Metro" was searched, a result opened, then Back. Search came back focused with "Metro", and "zz" typed with no tap gave "Metrozz" (`s12-typing-after-back-after.png`).
- **Test:** `SearchUiTest.typingAfterTheQueryComesBackAddsToIt`, passed on the device. I didn't run it against the code before the fix.

**Driven:**
- From the Spending report ("Where did my money go?", December 2026), search was opened twice.
- One result was opened (Greenleaf Grocers' receipt), and Back returned to search.
- The lesson search didn't finish typing (see the note on typing below).
- Back twice then closed search onto the same report: same tab, same period, same months.
- The driver didn't open a category under the report, so "filtered drill-down" is partly unexecuted.

**Unexecuted or blocked:**
- Edit and undo during a query on screen.
- Rename.
- Sync mid-query: blocked, as there is no sync server for this copy.

**A note on typing:** under this load `adb input text` sometimes delivered only part of a query before the driver acted ("Greenle" for "Greenleaf", "what is " for a longer question). Results and restored text matched what the field held. Those steps are counted only for what they show.

### S13 Language and access

**English and Arabic passed on the device.**
- `scriptsAndDigitsTypedOnAPhoneFindTheSameReceiptsInSearchAndTheRegister`.
- `turkishGermanArabicJapaneseAndVndOnAndroid`:
  - Turkish dotted capitals and German ß.
  - ألوان and Arabic words that begin like the article.
  - Japanese.
  - VND with dot grouping ("25.000" is 25,000 dong).
- `twoQuickLanguageSwitchesRefuseEveryEarlierReply`.

**Arabic, right-to-left, at 1.3× type on screen:**
- The seeded Arabic budget in SAR.
- The magnifier top-left on Budget and on the register, the field right-to-left, and Close at the left.
- Typing "506.25" lists the comprehensive insurance payee's three receipts (18/12, 15/11 and 15/10/2026, Checking, −506.25 SAR). They are laid out right to left, with dates in the Arabic app's day-first form (`captures/android-checks/s13-ar-large-type-results.png`).
- Back twice closed search onto the page.
- The font scale went back to 1.0 and the app's locale back to its own.

**Keyboard on the device:**
- Ctrl+K opens search focused.
- Arrows and then typing kept the text ("coffee" + "x" = "coffeex").
- Tab moves from the field to Clear and then through seven controls; Shift+Tab walks back to the field.
- The accessibility dump didn't name those seven controls, so which is which (scopes, the row, Related, Close) is unverified.

**Failed, then fixed (`aeafcf70`): Escape.**
- Before the fix, Escape twice did nothing: search stayed open, the field kept "coffee", and the keyboard stayed up. Back worked: once to hide the keyboard, then to close.
- After the fix, with the keyboard up, one Escape closed search and put the keyboard away.
- Test: `SearchUiTest.escapeFromAKeyboardIsBack`, passed on the device.

**Blocked on translation (Gemini):**
- The other 12 locales, and long translations. Android has 14 languages; en and ar ran.
- Search's own strings show in English inside the Arabic app until then. For example, "No matches for “1650”" in a right-to-left layout puts its closing quote first.

**Blocked, needs people:** TalkBack.

### S14 Privacy

**Device, passed:**
- `SearchChecksDeviceTest.practiceNoBudgetAndUpdateRequiredAccess`.
- `searchingWritesNothingAndLogsNoQueryText`: no budget write, and no query text in logcat.
- `SearchEngineDeviceTest.hiddenAmountsHideMemoExcerptsAndAnotherBudgetReadsNothing`.
- `SearchEngineUiTest.onTheEngineHiddenAmountsAreMaskedAndAMemoMatchSaysOnlyThatItMatched`.
- `SearchUiTest.hiddenAmountsAreMaskedFromTheFirstFrameAndOneRevealsAlone`.

**Driven (seeded en):**
- "milk" shows Greenleaf Grocers with its memo excerpt "Went in for milk and eggs" and −$142.00.
- **Background returns:**
  - A short trip away (5.6 s) came back to search with "milk" and its results.
  - An expired one (77.6 s, past the 60 s) came back to the page with search closed, and reopening it was empty.
- **Hiding amounts from inside search:**
  - "hide amounts" found the setting. It opened Settings at the switch, and Back returned to search with the query.
  - With amounts hidden, "milk" shows the receipt with "Matched memo" and no excerpt, and its amount masked (`captures/android-checks/s14-hidden-memo-match.png`).
  - One masked figure revealed alone ($96.00, the other two stayed masked).
  - After leaving and returning, every figure was masked again.
- **Recents, the stored picture after Home:**
  - With search closed it shows the page (`s14-recents-search-closed.png`).
  - With search open on "milk" it is blank (`s14-recents-search-open.png`).
- **Observation:** opening the overview straight from the app shows the app's live surface (search with its row and amount) until it is left. That is the launcher's live tile, not the stored picture.
- **Reset:** hiding amounts was turned off again afterwards.

**Unexecuted:**
- Typed bounds with amounts hidden: the driver's "groceries over 100" arrived as "groceries ".
- Speech.
- Offline: the phone's search has no network source to lose.

### S15 Search performance (emulator figures)

`SearchPerformanceDeviceCheck` (`-e perf 1`) on the 50,611-transaction workload, one budget with the register prepared and search open together. The candidate was built with `largeHeap` (576 MB), because the 192 MB default can't hold the workload's JSON in the test.

| Measure | Run 1 (load 89–211) | Run 2 (load 68–499) |
| --- | --- | --- |
| Create and open the budget | 27,573 ms | 244,608 ms |
| `register_prepare` | 538 ms | 2,359 ms |
| `search_open` | 33 ms | 171 ms |
| First result (6 rows) | 1,598 ms | 3,134 ms |
| Warm keystrokes, 156 (p50 / p95 / max) | 59.4 / 113.6 / 166.4 ms | 96.6 / 362.0 / 1,047.4 ms |
| Native growth per keystroke (p50 / max) | 0 / 1.7 MB | 0 / 2.5 MB |
| Superseded queries, 10 (p50 / p95); shown | 80.5 / 202.3 ms; 0 | 132.1 / 311.6 ms; 0 |
| `search_refresh` after a save, 12 (p50 / p95) | 87.5 / 159.9 ms | 116.2 / 395.5 ms |
| First result after a save (p50 / p95) | 2,040 / 4,331 ms | 2,537 / 7,690 ms |
| The saved memo found on the next query | harness bug, see below | yes, 62.4 ms |
| RSS: before → opened → register → search open → after saves → search closed | 355 → 721 → 801 → 929 → 942 → 791 MB | 303 → 711 → 857 → 876 → 886 → 756 MB |
| Peak RSS | 1,440 MB | 1,381 MB |
| Native heap with search open | 446 MB | 440 MB |

- **No per-keystroke ledger clone:** native allocation didn't grow across 156 keystrokes (p50 0 MB, max 2.5 MB). A clone of the workload would add hundreds of MB each time.
- **No stale page shown:** none of the superseded replies was drawn.
- **Run 1's "saved memo found: false" was the harness's mistake.** It looked only in the groups, and the saved receipt came back as the best match. Fixed in the harness; run 2 finds it. The same freshness is a device test (`aSaveOnThePhoneIsFoundOnTheNextQueryAfterTheRefresh`).
- **Load:** run 2's open took 245 s under load up to 499, after two attempts were killed at startup (`failed to complete startup`).
- **The plan's proposed targets are not judged here.** They are warm budget results under 200 ms at p95, and a first cold result within a second, measured from input to the drawn result.
  - These figures time the session's calls, not drawing.
  - Run 1's warm p95 (114 ms) is under the target; run 2's (362 ms) and both cold first results (1.6 s and 3.1 s) are over.
  - On a machine at load 90–500 that says nothing either way about a phone. The targets need a quiet machine or a real device.

## Open on Android

- **The setup walkthrough doesn't hold Ctrl+K.** It has no state that search can read. The magnifier isn't shown there, but if the walkthrough can sit over a browsing page with a hardware keyboard attached, it needs `GuardSearch` too. Unexecuted.
- **A newer view's dialog** reuses the repair dialog's title and its "would list more" line (S03). A newer-only wording would need new strings.
- **An editor destination takes one Back more than a page to return to search (S11).** This is by the editor guard. Noted, not a defect.

## Defects and follow-ups outside Android (for the lead)

1. **iOS, to check. None of this was verified here:**
   - Grep finds no midnight handling in iOS search. Android's fix is `418d0950`.
   - The newer-view rule from lead item 2, and its addition (an unknown chip kind): register-contract section 4.
   - Where iOS's `settings.dueWithin` lands.
   - Whether search's field puts the cursor at the end of a query it comes back with (Android's `04a01ea0`).
   - Whether Escape from a hardware keyboard is Back in search.
2. **register-contract.md, line 48,** says Android uses its own filter "without register reads or on search's focused receipt". Since `13068650`, the focused-receipt half no longer holds; only the no-reads half does. I didn't edit the contract.
3. **For the tracker:** S05's input-to-render, and S15, need a quiet machine or a real phone to mean anything. The emulator figures here show direction only.

## Blocked, and on what

| What | Blocked on |
| --- | --- |
| S13: the other 12 Android locales, long translations, and search's strings inside the Arabic app | Translation (Gemini). Expected failures until then: `StringResourcesTest.everyStringIsTranslated` and lint `MissingTranslation`. |
| S13 and S06: TalkBack, thumb reach | People |
| S05: input-to-render, edits while typing, a concurrent save | Host load. The register took 150–180 s to open the workload, and both builds stalled at the first keystroke. |
| S12: sync mid-query | No sync server for this copy |
| S12: crossing midnight on the device | The emulator's clock is shared with other sessions. The JVM test covers it. |
| S11: a holding row | The seed has no holdings |

## Commands

Environment: `JAVA_HOME=/opt/homebrew/opt/openjdk@21 ANDROID_HOME=$HOME/Library/Android/sdk NDK_HOME=$HOME/Library/Android/sdk/ndk/30.0.16248370 CARGO_INCREMENTAL=0`, with `--offline -PandroidAbis=arm64-v8a`.

**JVM tests:** `bash gradlew :app:testDebugUnitTest --tests '<class>'`.

All passed at the final commit:

| Class | Tests |
| --- | --- |
| `SearchRoutesTest` | 11 |
| `SearchControllerTest` | 12 |
| `SearchSessionTest` | 13 |
| `SavedViewsTest` | 14 |
| `SavedViewsV2Test` | 12 |
| `SavedViewsFixtureTest` | 6 |
| `RegisterPickTest` | 3 |
| `RegisterIndexTest` | 7 |
| `RegisterReadsTest` | 9 |
| `RegisterDisplayTest` | 2 |

Earlier in the run, the broader targeted set was 119 tests. Its one failure was the expected `StringResourcesTest.everyStringIsTranslated`.

**Device builds:** `bash gradlew assembleDebug assembleDebugAndroidTest -PdebugSuffix=.searchchecks`. Both APKs were installed on `emulator-5556`.

**Device tests:** `adb -s emulator-5556 shell am instrument -w -e class '<classes>' app.urbudget.searchchecks.test/androidx.test.runner.AndroidJUnitRunner`.
- The classes:
  - `RegisterMatcherFixtureTest`
  - `SearchEngineDeviceTest`
  - `SearchChecksDeviceTest`
  - `ui.SearchEngineUiTest`
  - `ui.SearchUiTest`
  - `ui.SavedViewsAskingUiTest`
- The runs:

  | Build | Result |
  | --- | --- |
  | Before the Ctrl+K, Escape and Due within fixes | OK, 25 tests |
  | With those three fixes | 28 run, 25 passed. The S02 test failed on its own expectation, corrected before its commit (see S02). Two UI tests lost their window under load ("No compose hierarchies found"): `theMagnifierIsTheBarsLastButtonAndA48dpTarget` and `onTheEngineHiddenAmountsAreMaskedAndAMemoMatchSaysOnlyThatItMatched`. Both passed at the final build. |
  | Final build: `SearchUiTest` (9), `SearchEngineUiTest` (3), the S02 test | 12 of 13 passed. `hiddenAmountsAreMaskedFromTheFirstFrameAndOneRevealsAlone` lost its window the same way, then passed on a rerun with `theMagnifierIsTheBarsLastButtonAndA48dpTarget` (OK, 2 tests). |
  | Final build: the other four classes | OK, 17 tests, on the second attempt. The first was killed at startup (`failed to complete startup`) before any test ran. |

**The opt-in harnesses.** Each runs only with `-e perf 1`:
- S05: `RegisterTypingDeviceCheck`, with `workload.json` pushed to the app's external files folder.
- S05: `RegisterTypingUiCheck`, which also takes `-e stall <seconds>`.
- S15: `SearchPerformanceDeviceCheck`.

**The seed.**
- `release-seed.mjs`'s Android path refuses any package but its own.
- A copy of it pushed the en and ar seeds into `app.urbudget.searchchecks`.
- Then it activated the seed's library row, as the app does on first open.

**Not run, as asked:** the `android-native.yml` workflow, and the full suites.

**Cleanup.**
- `app.urbudget.searchchecks` and its test package were uninstalled from the emulator.
- The font scale is back to 1.0. The app's locale went with the package.
- Nothing else on the emulator was touched.
- The December worktree and the build outputs were removed.

## Captures

All synthetic, from the emulator, in `captures/android-checks/`:

| Check | Files |
| --- | --- |
| S03 | `s03-newer-view-from-search.png` |
| S06 | `s06-ctrl-k-over-form-before.png`, `s06-ctrl-k-on-form-after.png`, `s06-ctrl-k-in-selection-after.png` |
| S11 | `s11-due-within-before.png`, `s11-due-within-after.png` |
| S12 | `s12-typing-after-back-before.png`, `s12-typing-after-back-after.png` |
| S13 | `s13-ar-large-type-budget.png`, `s13-ar-large-type-results.png` |
| S14 | `s14-hidden-memo-match.png`, `s14-recents-search-closed.png`, `s14-recents-search-open.png` |
