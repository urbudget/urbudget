# Release checks S01–S15, desktop column · report (Request 57)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/desktop-checks/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

**Where and on what:**
- Branch `worktree-agent-a16af6399c6739140`, started from `1ec0d2cd` (lead/merge: December plus Search). The fixes are the commits below; the final commit is the one that adds this report.
- Mac (Darwin 27, arm64), Node 24.14.1, Vitest with jsdom. Real window: a dev build of this branch (`cargo build`, devUrl on a QA Vite server, not port 1420), `LOCAL_BUDGET_DATA_DIR` in the scratchpad, `URBUDGET_API=http://127.0.0.1:9` so nothing could sync or reach a server.
- Data: synthetic only. `search-sample.json` (SAR, today 18 Dec 2026), the release seed (`release-seed.mjs json --lang en|ar --variant subrows`), the A4 subcategory fixture prepared at schema 3, a mixed-scripts copy of the sample, and the shared 50,000-transaction workload (`search_workload.rs`, 50,611 transactions, 52 keystrokes).
- The desktop auto-posts due schedules: the sample's electricity bill (17 Dec) was entered as `scheduled:electric:2026-12-17`, so Checking holds 6 transactions, not 5, in everything below.

**How the window was driven:** through the page, by the QA hook. Clicks are DOM clicks; typing sets the field through its value setter plus an `input` event; keys (⌘K, arrows, Tab, Escape, Enter, composition) are dispatched `KeyboardEvent`s and `CompositionEvent`s. No real key presses or pointer events reached the window. Calls to the engine were recorded by wrapping the app's own Tauri transport through `setSearchTransport` (the test seam): same commands, same replies, kept in memory only.

**What stopped the run:** the Mac's screen locked at about 14:40 and again at about 15:40 local time and stayed locked. While it is locked the WebView doesn't run and `screencapture` fails (`CGSSessionScreenIsLocked` = 1), so every real-window step after that is **blocked on the screen lock**, not failed. The machine was also very busy throughout (load average 400–990 from other sessions), so no timing here should be read as the app's.

## The D column

| Check | Status | Evidence, in one line |
| --- | --- | --- |
| S01 Shared matcher | Passed for the parts run; pagination, deletions and whole-receipt export unexecuted | In the window, 17 queries: each Transactions group total (best plus group) equalled See all's register count; split isolation (`apples` → only `mixed:0`); 72.40 bounds strict and inclusive; zero hits stated. 244 register and search tests pass. |
| S02 Transfers | **Failed** (engine) | Savings keeps "1 transaction · 2 receiving rows" (30 and 20 legs), but "Reserve", `account:Savings Reserve` and `account:Savings Vault` find nothing in global search. |
| S03 Saved views | Existing tests pass; window unexecuted | `savedViews.test.tsx`, `savedViewsSchema2.test.tsx`, `registerQuery.test.ts` pass (part of the 244). |
| S04 Attention | Sidebar part passed; the cross-surface comparison blocked (screen lock) | New `sidebarNeedsCategory.test.tsx`: the sidebar mark is the shared read's count per account and shows nothing until it answers. |
| S05 Register performance | **Blocked** (screen lock; no valid round finished) | The bench and both builds are ready; see S05 below for what was measured and why it isn't a result. |
| S06 Reach | Passed for the parts run; large-type RTL, Windows and Linux unexecuted | Window: first-run top row; ⌘K from Budget, Payees, Learn, All transactions, Settings and a scrolled page; collapsed rail magnifier; editor, selection and form guards with the draft kept. Found and fixed: field launcher without the shortcut in its tooltip; Reports reopening an old search's dialog. |
| S07 Same answer | **Failed, fixed, passed** in the window (`e1a614f5`) | Both paths show 64.20 on `small:0`, `mixed:0`, `credit:0` with 135.80 available; the answer now opens Groceries' transactions (64.20, 3) instead of all December spending (127.40). Term and lesson opened separately: unexecuted. |
| S08 Subcategories | Blocked (screen lock) | A4 budget prepared at schema 3 (Food 55, Groceries 40, Coffee 5, plain 10, available 445, card 45 expected); not asked yet. |
| S09 Bills and loans | Blocked (screen lock) | Release seed with bills on the 25th and 26th prepared for "due in the next 7 days" on the 18th; not asked yet. |
| S10 Ambiguity | Blocked (screen lock) | Not asked yet. |
| S11 Destinations | **Failed**: 26 of 33 missing anchors fixed (`aca6c16b`), 7 open | Handler matrix tests pass (132 keys). 33 places named by handlers had nothing on any page to focus; `anchors.test.ts` now fails on any new one. The window sweep of all 132 keys is blocked (screen lock). |
| S12 Navigation and freshness | Passed (window chain plus tests); sync, undo and rename in the window unexecuted | Window: report drill-down → search → search, lesson → Back → close → report's Back, filters, rows and month kept, nothing stored. Fixed: midnight (`827826f3`), a stale report open (`1fcc0ac6`). Tests: midnight, a budget switch with identical ids and an edit during a slow query. |
| S13 Language and access | English and Arabic passed in tests; window blocked (screen lock); 12 locales blocked on translation; screen readers unexecuted | Tests: two quick language switches during a slow query show only the last language's page; RTL arrows on the scope tabs; existing arrows-then-typing, IME Enter and Tab cycle tests pass. |
| S14 Privacy | Passed for the parts run; practice and update-required files blocked (screen lock) | Window: no budget write across every search session (revision 2, saved 11:18 UTC, unchanged); offline throughout; empty library offers only setup and guidance. Tests: Hide amounts switched on mid-search, typed bounds, Matched memo, cover and reveal reset on blur. |
| S15 Search performance | Blocked (screen lock) | Script for cold, warm, cancellation, refresh after an edit, a concurrent save and memory is ready; not run. |

## Fixes, each with its test

All in `desktop/`, on this branch. No new English: the one new piece of visible text, the launchers' tooltip, joins the existing "Search UrBudget" and the shortcut, as the collapsed magnifier already did. So `inventory/desktop-checks.md` has nothing to list and wasn't created.

1. **`e1a614f5` A spending answer opens Spending by category on its own category (S07, S11).** The engine sends `report.spending.categories` with the answer's `categoryId`; `routes.ts` dropped it, so "How much did I spend on groceries in December 2026?" (64.20) opened every group's December spending (127.40). The report now opens with that category's group open and its transactions listed for the answer's months, as choosing it there would. Test: `src/search/reportOpen.test.tsx` (3 tests; 2 fail without the fix). Window: `captures/desktop-checks/s07-answer-register.png` (before), `s07-fixed-answer-opens-groceries.png` (after).
2. **`827826f3` An open search moves on at midnight; launchers name the shortcut at every width (S12, S06).** App passed `today()` as of its last render and the host's context key left the day out, so a search left open past midnight answered as of the day before. App's day now comes from `useToday` (a timer and the window's return), the key includes it, and a reply for the old day is refused. The sidebar field and the top row now carry `title="Search UrBudget (⌘K)"` (Ctrl+K elsewhere), as the collapsed magnifier did. Tests: `src/search/checks.test.tsx` (the midnight test and the tooltip test fail without the fix; the same file also covers a budget switch with identical ids and an edit during a slow query). Window: the field launcher's tooltip read "Search UrBudget (⌘K)".
3. **`1fcc0ac6` What a result opened Reports on applies once (S06, S12).** App kept the last report a result opened and handed it to Reports on every mount. Going elsewhere and opening Reports from the sidebar later went back to that search's period and, after fix 1, reopened its category's transactions over the report (`s06-reports-reopened-dialog.png`; the shortcut then refused to open because a dialog was up). App now lets it go once Reports is out of sight with no trip or drill-down holding it. Test: a new case in `src/search/S12.test.tsx` (fails without the fix).
4. **`aca6c16b` Destinations bring their control into view (S11).** 33 anchors named by handlers matched nothing on any page, so the person landed with nothing focused or marked. 26 now resolve: New group, New category, a group (`data-group` was never set) and Hidden categories, a category's notes and subcategories, the Budget views, Payees' Import rules and bank names, Export transactions, Learn's Start here, a holding, an account's currency balances, Settings' Interactive Brokers, YNAB import (its only anchor was on the Backup tab), YNAB plan export, AI connectors, and Sync's account, plan, devices, budgets, move, recovery and delete. An anchor folded away in a closed `<details>` opens it first. Test: `src/search/anchors.test.ts` walks every desktop handler with the fixture's arguments, fails on an anchor no page sets, and checks every ANCHORS selector names markup the pages have. It fails without the fix.

Also added, no fix needed: `a118862c` (S13 language switches and RTL arrows in `checks.test.tsx`; S04 `sidebarNeedsCategory.test.tsx`).

## Per check

### S01 Shared matcher

- **Fixture:** `search-sample.json`; budget revision `b18f25504d3f072f09dc33c08:2:2`.
- **Window, global search against See all's register:**

| Query | Search | Register (See all) |
| --- | --- | --- |
| `category:Groceries soap` | No matches | n/a |
| `Market Maple` | group 3: mixed, small, other | 3 transactions, same ids |
| `Elm counter` | best payee; group 1: `mixed` with line `mixed:1` | 1 transaction |
| `Checking` | best account; group 6 | 6 transactions, same ids |
| `cafe`, `بقالة`, `72.40`, `٧٢٫٤٠`, `apples` | one best transaction each: other, small, mixed, mixed, mixed (`mixed:0` only) | n/a |
| `>72.40` / `>=72.40` / `≥72.40` | 0 / 1 / 1 (mixed) | n/a |
| `<72.40` / `<=72.40` | 5 / 6 | 5 / 6 |
| `xyz` | No matches | n/a |

- **Focus handoff for `apples`:** the Checking register opens with `reg-mixed` inspected, its split open, the apples line marked and the soap line not; nothing selected or checked, no editor (`captures/desktop-checks/s01-apples-focus.png`).
- **Tests:** `npx vitest run src/search src/search.test.tsx src/registerMatch.test.tsx src/registerQuery.test.ts src/Register.test.tsx src/savedViewsSchema2.test.tsx src/savedViews.test.tsx src/registerHandoff.test.ts src/BudgetPage.test.tsx src/sidebarNeedsCategory.test.tsx`: 13 files, 244 tests passed (before `aca6c16b`).
- **Unexecuted:** pagination, deletions and whole-receipt export, in the window.

### S02 Transfers

- **Passed:** the Savings register keeps the receipt's two incoming rows ("1 transaction · 2 receiving rows": `legs:part:1` Reserve 30 with a red flag, `legs:part:0` Vault 20 with a blue flag); `account:Savings` finds `transaction:legs`.
- **Failed (engine):** "Reserve" in global search says "No matches for “Reserve”"; `account:Savings Reserve` and `account:Savings Vault` say the same (`captures/desktop-checks/s02-savings-vault-no-match.png`). contract.md section 7 says receiving-leg memos don't match on All accounts, which conflicts with the plan's pass condition "Reserve opens only the 30 leg"; even scoped to Savings they aren't found.
- **Also engine:** the suggestions under those queries mangle the prefix: "Search for “accounts savings vault” instead", "Search for “account Saving vault” instead".
- **Unexecuted:** independent clearing, reconciliation, running balances and bank matching through search.

### S03 Saved views

Existing desktop tests pass (above). I didn't map each S03 part to a test or open old and new views in the window.

### S04 Attention

- **Passed:** `src/sidebarNeedsCategory.test.tsx` (new). The sidebar shows the shared Needs-a-category read's count per account (a client count would add a future-dated entry and a move between budget accounts) and no mark until the read answers.
- **Blocked (screen lock):** comparing counts and ids across search's attention answer, the sidebar, Budget's banner, the register filter and the check-in in the window. The earlier report's finding still stands for the lead: Budget's Underfunded tab label counts on the client (`categoryState(...).status`), not the shared read.

### S05 Register performance

- **Set up:** a separate worktree at `ce4c9093` (December without Search) and a frozen worktree at `1ec0d2cd`, each with its own dev build and QA Vite server, the same `budget-50k.json` imported into each one's own data folder, run one app at a time and alternating. The bench types the workload's 52 keystrokes into All transactions' search field: a calibration pass, two timed passes, and a pass where the second keystroke of each phrase follows a click on the first row's cleared mark (an edit that saves at once).
- **Why there's no number:** the first rounds measured too early. The baseline's register filters through `useDeferredValue`, so "the DOM went quiet" fired before the filtered rows arrived (one sample read 43 ms with the unfiltered count still showing). The bench was changed to wait for the count the calibration pass settles on, but the screen locked before a valid round finished on either build. One valid-looking observation from the unfixed bench, for orientation only: on the baseline, an edit landing with a keystroke took about 1.1 s of synchronous work on 50,000 transactions.
- **What's ready:** `dchk-a16a/s05.mjs` and `s05-start.js` in the session scratchpad (removed at the end of this session; the method is above).
- **Elsewhere:** the matcher report's jsdom comparison (base 26.1/87.8 ms against candidate 23.3/73.8 ms, p50/p95, no IPC, no save) remains the only number, and it isn't the window.

### S06 Reach

- **Window, first run, no budget:** one launcher, in the macOS title bar; clicking it focuses the field; the zero-query view offers only Get started (New budget, Budgets, Practice budget) and Learn (Learn, Start here); Escape returns focus to the launcher; ⌘K reopens with the field focused (`s06-first-run-open.png`).
- **Window, sample budget:** ⌘K opens with the field focused from Budget, Payees & rules, Learn, All transactions and Settings, and from Settings scrolled to 424 px (still 424 after Escape). The collapsed sidebar's magnifier is labelled "Search UrBudget", `aria-keyshortcuts="Meta+K"`, tooltip "Search UrBudget (⌘K)", opens focused, and focus returns to it.
- **Guards:** an inline Add transaction with a typed payee ("Save or cancel the edit first, then search.", draft kept), two selected rows ("Clear the selection first, then search."), the New account form (refused, same message). A tour: unexecuted in the window (covered by the existing dialog test).
- **Found:** ⌘K from Reports was refused with "Close the open dialog first, then search." because Reports had reopened an old search's Groceries dialog. Fixed in `1fcc0ac6`.
- **Unexecuted:** large-type RTL capture, Windows and Linux.

### S07 Same answer

- **Window, both paths:** "Groceries" gives the category with 135.80 available (`s07-groceries.png`); "How much did I spend on groceries in December 2026?" gives "64.20 spent across 3 transactions, 2026-12-01 to 2026-12-31" (`s07-question.png`); Related › Spending this month gives the same answer. The engine's answer: `spentAcross`, transactions small, mixed and credit, lines `small:0` −20.00, `mixed:0` −54.20, `credit:0` +10.00.
- **Failed, then fixed:** opening the answer showed all December spending (127.40, Everyday and Bills). After `e1a614f5`, the same Enter opens Reports › Spending › Category with Groceries' transactions: Spent 64.20, 3 transactions, the three lines above.
- **Unexecuted:** a term and its lesson opened separately.

### S08–S10

Blocked on the screen lock with their data prepared: the A4 budget at schema 3, the release seed with bills due on the 25th and 26th for "due in the next 7 days" on the 18th, and the queries for Plan, shared names, duplicated child paths, two cards and duplicate holdings.

### S11 Destinations

- **Passed (tests):** the handler matrix (132 desktop keys, no exclusions) and the existing route tests.
- **Failed, mostly fixed:** see fix 4. Still open, each listed in `anchors.test.ts` with its reason:
  - `accounts.reconciledConfirm`: the desktop has no setting for it.
  - `settings.flagNames`: Flag names opens only from a row's flag menu.
  - `investments.pending`: the desktop shows no pending investment activity.
  - `learn.milestones`: Learn has no First month section on the desktop.
  - `budget.moves`, `budget.snooze`, `budget.forecastTreatment` sent without a category: nothing to show (with one, their popover or editor opens).
- **Not yet seen in the window:** whether the highlight shows on anchors that wrap a row in `.search-anchor` (`display: contents` has no box to outline or scroll to). Focus still lands inside.
- **Blocked (screen lock):** the sweep of all 132 keys (`s11.mjs`: search each title, open it, record page, focus, highlight, saved state).

### S12 Navigation and freshness

- **Window chain:** Reports › Spending › Groceries' dialog › Open in register (header "Back to Groceries"), the register's own search set to "Maple", search from the sidebar launcher and closed, search again with ⌘K › Learn tab › "numbers" › the lesson (`lb:guide:open` with `practice: false`), the lesson closed, ⌘[ back to search ("numbers", Learn tab, same row active), Escape onto the drill-down with the same rows and "Maple" still typed, "Back to Groceries" onto the report in December 2026 with its dialog. No query text or "Maple" in localStorage, sessionStorage or history state.
- **Tests:** the existing `S12.test.tsx` and session tests pass. New in `checks.test.tsx`:
  - Past midnight an open search asks again as of the new day; the day-before reply never shows.
  - A budget switch with the same ids during a slow query closes the old session; its reply never shows; the next search asks the new budget.
  - An edit during a slow query refreshes with the edit's records from the saved token; only the later page shows.
- **Unexecuted in the window:** sync, undo and rename during a query.
- **Note:** `S12.test.tsx` › "goes from a result to its page…" fails at `1ec0d2cd` too when the machine is this loaded (three of three runs): its `waitFor` keeps the default one second. It passed in quieter runs. I didn't change it. My new case in that file waits up to 10 s per step and 60 s in all, because the whole window renders in jsdom.

### S13 Language and access

- **Passed (tests):** two language switches while a query is in flight leave only the last language's page and a newer language epoch; in Arabic the document is right to left and ArrowLeft moves to the next scope tab. Existing: arrows then typing, IME Enter kept, Tab and Shift+Tab cycle inside the dialog.
- **Blocked (screen lock):** the window run (`s13.js`: arrows then typing, the Tab cycle, composition with keyCode 229, `بقالة`, `ألوان`, `٧٢٫٤٠`, `７２．４０`, `strasse`/`STRAßE`, `izmir`/`İZMİR`, `isparta`/`ısparta`, `おにぎり` on a mixed-scripts copy of the sample).
- **Blocked on translation:** the other 12 locales (new strings untranslated by design).
- **Unexecuted:** screen readers, VND, long translations.

### S14 Privacy

- **Window:**
  - No budget write: the sample's `metadata` row stayed at revision 2, saved 11:18 UTC (its import), through every search in S01, S02, S06, S07 and S12, including a cancelled inline draft and a selection.
  - Offline: `URBUDGET_API` pointed at a closed port for the whole run, and every search answered.
  - Empty library: only setup and guidance (S06).
- **Tests (new):** Hide amounts switched on while a memo match is showing masks the amount and replaces the memo with "Matched memo"; typed bounds `>50 <100` stay as typed. Existing tests cover masking before first paint, one reveal reset on blur, and the cover.
- **Blocked (screen lock):** the same toggle, reveal and cover in the window (`s14.js`), a practice budget, and an update-required file. The desktop never opens an update-required budget (Manage budgets offers no Open for it), so search can't reach one; the check is that the library state stays setup-only.
- **Unexecuted:** logs. The app log was not searched for query text.

### S15 Search performance

Blocked (screen lock). `s15.js` would measure, on the 50,000-transaction budget with All transactions open: the cold first search (open plus query), warm replies while typing at 80 ms a key, ten states 5 ms apart (how many were superseded or refused), twelve warm repeats, refresh after an edit whose save is under way (patch size, time), and the app's resident memory.

## Defects outside the desktop, for the lead

1. **Engine (S02):** receiving-leg memos ("Reserve", "Vault") aren't found by global search, even with `account:Savings`. Either the plan's S02 condition or contract.md section 7 has to change.
2. **Engine (S02):** "Did you mean" mangles an `account:` query: "accounts savings vault", "account Saving vault".
3. **Registry (S11):** seven desktop destinations have no desktop control (listed under S11). Either give the desktop the control or take `desktop` out of their platforms in `shared/fixtures/search-destinations.json`.
4. **From the earlier desktop report, still open (S04):** Budget's Underfunded tab label counts on the client.

## Commands

- `cd desktop && npx tsc --noEmit -p tsconfig.json`: clean at every commit.
- `npx vitest run src/search --testTimeout=120000`: 6 files, 44 tests; 42 pass, and the two that fail are the `waitFor` timeouts described under S12 (the existing "goes from a result…", and my new case before its waits were sized for a busy machine; it passes alone since).
- `npx vitest run src/App.test.tsx src/BackToReport.test.tsx`: three tests time out at the default 5 s under this load and pass with `--testTimeout=180000`. They aren't touched by these changes beyond App's new effect.
- `npx vitest run src/search src/BudgetPage.test.tsx src/BudgetPage.subcategories.test.tsx src/CloudDevices.test.tsx src/CloudSignIn.test.tsx src/CloudRecovery.test.tsx src/CloudMove.test.tsx src/Investments.test.tsx src/SettingsBackup.test.tsx src/Guide.test.tsx src/PayeesPage.test.tsx src/Register.test.tsx --testTimeout=120000`: 17 files, 243 tests pass.
- Expected failures until translation: `src/i18n/catalog.test.ts` (not run here).

## Captures

`captures/desktop-checks/`: `s06-first-run-open.png`, `s07-groceries.png`, `s07-question.png`, `s07-answer-register.png` (the defect), `s07-fixed-answer-opens-groceries.png`, `s01-apples-focus.png`, `s02-savings-vault-no-match.png`, `s06-reports-reopened-dialog.png` (the defect fixed in `1fcc0ac6`). All synthetic, from the dev window.
