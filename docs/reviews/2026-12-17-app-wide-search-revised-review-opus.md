# Review: Search UrBudget, revised plan

Review of the revised [`2026-12-17-app-wide-search.md`](../plans/2026-12-17-app-wide-search.md) and the decisions in [`2026-12-17-search-review/`](../plans/2026-12-17-search-review/README.md#review-decisions) · 17 December 2026 · Opus

This follows the [first Opus review](2026-12-17-app-wide-search-review-opus.md) of the earlier draft. Checked against `claude/release-2026-12-integration` at `2fe61bd9`. Since the first review (`54f68f2a`) these have merged:
- 01 wave 2b, 03a wave 2, 03b, 04 waves 2 and 3, 07 wave 2, 08 wave 2 and 09 wave 2;
- the QA tooling, imports and subcategory-editor integrations.

Line numbers are `2fe61bd9`'s, and paths are from the repository root. "Plan line N" means a line of the revised search plan, and "release §N" means a section of the [master plan](../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md). Nothing was changed.

## Summary

**The revision answers every finding of the first review except one: which release search belongs to. It is close to a handoff, with three things still in the way.**

1. **No paperwork yet.** It still has no Request, brief or tracker rows, and it doesn't say that it follows the December release (section 2).
2. **It reaches into the registers.** The revision makes four changes as side effects of search:
   - one Rust matcher behind all three registers;
   - a new saved-view format;
   - grouped transfer rows on desktop;
   - ID sets from the check-in.

   Each lands in files the December integrators own. Each also changes what people see who never open search (section 3).
3. **Some statements about the code are wrong or half true.** Examples: what `loanSummary` returns, a "possible match" for bills, a money-moves projection, a desktop cover on blur, and a single "needs a category" predicate (section 4).

Reach is now wide. Nearly every destination exists on the clients, with four exceptions and some names that differ (section 5).

**Recommendation.** Keep one coordinated release, but build it in two gated stages:
1. the shared matcher, the saved-view format and the check-in ID sets, adopted by today's registers and checked against the search review's ten test vectors;
2. the search interface on top.

Write the plan up as a brief in the release's format.

What holds:

- **The December contracts are respected.** The plan now follows the release on every point where the first review found it disagreeing:
  - plain spending for unresolved children;
  - `loanSummary` for unmarked loan payments;
  - effective targets and unknown funding;
  - arrears for missed bills;
  - the widget's 7-day window;
  - transaction-level reimbursement links;
  - today's suggestion shown beside the category actually saved.
- **The query contract is right.** `SearchContext` → `ResolvedQuery` → `SearchHit` → `SearchDestination` has a `DestinationKey` registry and a build-time check of every client's handlers. That is the right way to keep three clients agreeing.
- **The engine supports the day-range approach.**
  - `spending::visit` filters by month (`crates/urbudget-core/src/spending.rs:189`), but each line carries its transaction's day, so day bounds can be applied to contributions without widening the range.
  - Spending by payee keys on the split's own payee with the exact stored string (`crates/urbudget-core/src/reports.rs:253`, `ledger.rs:78`). Detail matches it with `line.payee() == key` (`reports.rs:128`), as plan line 163 says.
- **Formats and amounts are as the plan says.** Number and date formats are stored per budget, and every currency is stored in hundredths. So "the budget's separators" and the VND example are right.
- **Names in the plan exist under those names.**
  - `accounts::view` with Cash, Credit, Tracking and Closed sections;
  - `card_destination`, `payment_source`, `purchase_account` and `loan_capable`;
  - subcategory ordinals, shown as "Coffee (2)" (`crates/urbudget-core/src/subcategories.rs:225`);
  - `Store::snapshot_draft(patch)` and `Store::working_copy(expected)`;
  - `openPage`, `openRegister` and `openLearn` on Android.
- **The A4 acceptance figures match release §11.1**, and `shared/fixtures/subcategories.json` exists.
- **Report names match all three clients exactly**, including Cash age and In and out.
- **Links resolve.** Every link and anchor in the plan resolves.

## 1. What the revision fixed

| First review | Revised plan | Status |
| --- | --- | --- |
| 1.1 Which release, three December contracts | Review decisions: "No calendar slot … is assumed" | Open (section 2) |
| 1.2 Add a Request | Not mentioned | Open (section 2) |
| 1.3 Curated phrases as data for Gemini | Lines 167, 264 | Fixed. Gemini isn't named as the catalog's translator (section 2). |
| 2.1 Broken child references count as plain | Line 188 | Fixed |
| 2.2 Loan payments without a link | Line 191 | Fixed in intent; see 4.1 |
| 2.3 Effective target, unknown funding | Line 189 | Fixed; see 4.8 |
| 2.4 One "needs a category" count | Line 192 | Fixed in intent; see 4.4 |
| 2.5 Seven-day window | Lines 165, 273 | Fixed |
| 2.6 What `>` means | Line 164: strict for new input, stored comparisons keep their meaning | Decided; see 3.3 |
| 2.7 Saved-view format | Line 235: one versioned predicate format | Decided; see 3.1 and 3.4 |
| 2.8 Hide amounts: match like the register | Line 254 | Fixed, with one new difference (3.5) |
| 2.9 Two matchers in one journey | Line 226: one Rust matcher everywhere | Decided; see 3.1 |
| 2.10 Subcategory and account results | Lines 188–189, 272 | Fixed |
| 3.1 "Why was Maple put in Groceries?" | Lines 56, 193 | Fixed |
| 3.2 Read-only budgets | Line 251 | Fixed |
| 3.3 Reimbursement links | Line 193 | Fixed |
| 3.4 Overdue bills | Line 190 | Fixed |
| 3.5 Locations and labels | Lines 110, 132, 222, 243, 283 | Fixed, except the benchmark fixture (4.7) |
| 4 Reach, dead routes, aliases | Lines 68–81, 201, 245 | Fixed; remaining gaps in section 5 |
| 5 Loan questions, folding, index updates, `CalculationContext`, assistant handoff | Lines 60, 167, 203, 224, 185, 211, 253 | Fixed. The assistant link doesn't carry the question, which is the safer choice. |
| The Gemini review corrections | Review decisions | Acknowledged |

## 2. Still open: which release, and the paperwork

The review decisions say "No calendar slot or separate platform rollout is assumed", and plan line 247 says the December dependencies "do not set a calendar date". In practice the plan can only follow December:
- It builds on December's contracts and asks to "verify their presence on the candidate".
- It changes files that December's integrators own (section 3).
- The release is in wave 3, and independent reviews have started (`tracker.md`).

Saying so costs nothing and settles who owns those files.

The timing has also made compatibility necessary. F07 has passed on the integration branch (`tracker.md:217`) with view schema 1 on all three clients:
- `desktop/src/savedViews.ts:25`;
- `ios/UrBudget/Core/SavedViews.swift:18`;
- `android/app/src/main/java/app/urbudget/nativeapp/SavedViews.kt:31`.

December will ship stored views. Plan line 235's rule, to read older views with their original meaning, is therefore required, and it is right.

**Change:**
- Say that search builds on the December candidate. Extend the integration baseline (plan line 247) beyond 03, 07, 08 and 10 to the briefs search also reads from:
  - 01: `Access`, patches and the F05 switch;
  - 02: `accounts::view`;
  - 03b: payee choices and reimbursements;
  - 05: occurrences, loan reads and `CalculationContext`;
  - 06: payoff screens and the tracked-loan overview;
  - 09: widget and check-in counts.
- Add a Request. `npm run requests -- list --view all --q search` still returns only Request 28, which is unrelated. Add one with `--source us` when work starts.
- Write a brief in the release's format: owner, files, check IDs, text inventory and a Gemini step. Section 7's case table is nearly a list of check IDs already, so give each row an ID the tracker can record.
- Name Gemini in plan line 287. Gemini writes the 13 translations of the interface strings and of the intent catalog (line 167). Engineering supplies the English, the slots and the tests.

## 3. Scope the revision added

### 3.1 The shared register matcher is its own project

Plan line 226 has global search, "ordinary register filters, saved views and **See all**" use one Rust `ResolvedQuery`. Line 164 makes typed `>` strict "in search and all registers", and line 235 adds a new saved-view format.

That replaces each register's own search:
- desktop `search.ts`, with six prefixes and five aliases (`desktop/src/search.ts:153`, `:160`), and the register index in `Register.tsx`;
- the phones' `RegisterIndex` files, which have At least and At most fields and literal words.

In December these files belong to 03a and 08, and 08's child search was merged into `Register.tsx` on 17 December (`tracker.md`, integration log).

It changes what people see who never open search:
- **Text matching changes on every client.** The search review's own table shows "Market Maple" going from 0 to 3 on desktop and `cafe` starting to find Café on Android.
- **`>` changes meaning on desktop** (3.3).
- **Every keystroke in a phone register becomes a Rust call** returning a result handle. Today's Swift and Kotlin indexes answer in 26–88 ms at the 95th percentile over 50,000 rows (search review, performance table). The plan sets targets for search but none for typing in the register.

**Change:**
- Make this the first stage, with its own gate: the matcher, the F07 schema-2 format and adoption by all three registers. Verify it with the search review's ten test vectors and release §10's register-search comparison before building the search interface on top.
- Give register typing its own target: no slower than today's 95th percentile on each client.

### 3.2 Grouping transfer legs is a register change

Plan line 232 renders "one receipt per visible account, with individually inspectable legs". Today the desktop register shows each incoming leg as its own row (`desktop/src/Register.tsx:132`).

Each receiving leg has its own status and its own memo and flag (`transferStatus` and `transferSource`, `desktop/src/types.ts:81`, `:82`). Release §8.5 matches a bank row to one ledger leg, and the clear box and reconciliation totals work per row. Grouping changes all of that for everyone, not only after **See all**.

Also, only the receiving side has per-leg fields. On the sending side each leg has its own memo, but status is the whole receipt's (`status: t.status`, `crates/urbudget-core/src/ledger.rs:166`). Line 187's "Keep each transfer leg's memo, flag and status together" holds for the receiving side only.

**Change:**
- Decide transfer display as a register change, with the owners of 03a and reconciliation.
- Until then, **See all** on desktop can focus the matched leg's own row, which already exists. The phones can add an expandable leg list under their one movement.
- Say which side has per-leg fields.

### 3.3 Strict `>` changes desktop only

Today desktop reads `>` as `>=` (`desktop/src/search.ts:144`). The test asserts it (`desktop/src/search.test.tsx:50`), and the chip already says "Amount ≥ 50.00" (`:56`). The phones have no typed operators, only inclusive At least and At most fields. So "all registers" means desktop.

Compatibility is simpler than the plan suggests. Stored desktop views keep the normalized operator, `>=`, so they keep their meaning without special handling.

**Change:** Say that the change is desktop only. Add a line to the release notes, since a desktop user typing `>100` will get a different list.

### 3.4 Bump the view schema, not the list version

All three stores refuse a list with a newer `version`:
- desktop shows none of its views (`desktop/src/savedViews.ts:80`) and refuses to write (`:85`);
- iOS and Android do the same (`SavedViews.swift:143`, `SavedViews.kt:123`).

A single view with an unknown `schema` is still listed, marked as needing repair (`savedViews.ts:224`, `SavedViews.kt:206`).

**Change:** Store the new predicate format as view schema 2 inside version-1 lists. A device that goes back to an older build then still lists its views as needing repair, and doesn't lose sight of all of them.

### 3.5 Hidden memos: search and the register differ

Plan line 254 replaces a memo excerpt with **Matched memo** while amounts are hidden. Two problems:
- The register shows memos while hidden. Release §8.7 preserves the person's free text and warns that it may contain amounts. After **See all**, the memo search withheld appears in the register.
- Payee and category names are also personal text, and search still shows them.

**Change:** Either match the register and add release §8.7's warning, or keep the rule and apply it to split memos and transfer-leg memos as well. In both cases, say that **See all** shows the memo.

### 3.6 Clearing on every trip to the background

Plan line 255 clears the query and results whenever a phone app goes to the background. Someone who checks their bank's app partway through a search comes back to an empty field, although line 150 promises Back restores the search. Desktop keeps the session while the window is open.

Clearing does protect app-switcher snapshots. Brief 10's neutral cover appears only while amounts are hidden (`ios/UrBudget/UI/AmountPrivacyViews.swift:229`, `android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt:65`), so without hiding a snapshot would show the query and results.

**Change:**
- Hide the search surface instead of discarding it. While search is open, show the same cover on deactivation whether or not amounts are hidden.
- Keep the session in memory. Clear it after a short time in the background, on a budget switch or on lock. Never save it to disk.

### 3.7 Placement

**Android.**
- Plan line 243 puts the search icon after the overflow button. In Material's top app bar the overflow menu is the last action, and TalkBack would read it before Search. The shared ⋯ button is at `android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt:1136`.
- More is a bottom sheet with a budget card as its header (`MoreDrawer`, `App.kt:1170`), not a page. Line 128 handles that, but line 114's "on a More page" doesn't apply to Android.

**iOS.**
- Budget's top bar already holds a view menu at the leading edge, the month switcher in the middle, and the Assistant and ⋯ trailing. The More root has no toolbar.
- The crowded-header rule moves Assistant into ⋯ on Budget. That is a visible change to the most-used screen, so add it to the `ui-references.md` capture set.
- Multiple scenes are off (`ios/project.yml:88`), so "one search session per scene or window" means one.

**Desktop.**
- `App()` returns early for the setup walkthrough and the empty library (`desktop/src/App.tsx:701`). It renders `Welcome` inside the shell (`:1130`).
- Hosting one dialog "above the Welcome and budget branches" therefore means restructuring `App.tsx`, which the Lead owns in December.
- The empty-library title bar exists only with a custom title bar (`desktop/src/WindowControls.tsx:11`). The "fixed top row" is new on every desktop platform.

**Change:**
- On Android, put Search immediately before ⋯, or explain why it goes after.
- Record the Budget header change and the `App.tsx` restructure as work, not as a placement detail.

## 4. Statements that are wrong or half true

### 4.1 `loanSummary` doesn't list periods by due date

Plan line 191: "Use loanSummary by loan and original due date".
- `loan_reads::summary` takes a loan account ID and a context (`crates/urbudget-core/src/loan_reads.rs:239`). It returns the first open installment (`first_open`, `:86`) with reviews and repairs, not every period.
- Oldest-first allocation of unmarked payments belongs to the loan timeline, "A planned loan's installments" (`crates/urbudget-core/src/loan_timeline.rs:1`). It applies only to loans with a saved plan.

**Change:**
- Name the read that lists installments (the timeline), or add one.
- Say what "What do I owe this month?" answers for a tracked loan with no plan.

### 4.2 There is no loan ID on arrears to preserve

Plan line 191: "Preserve the loan account ID on paired schedule arrears". Arrears for a loan-paired schedule set `loan_account_id: None` (`crates/urbudget-core/src/occurrences.rs:217`), although the pairing is known at that point.

**Change:** Say "set", and list it as a change to brief 05's `occurrences.rs`.

### 4.3 Nothing finds an "unlinked possible match" for a bill

Plan line 190 distinguishes "a linked entry, an unlinked possible match and a bank-cleared transaction".
- An ordinary occurrence counts as posted only when a transaction with ID `scheduled:{id}:{date}` exists (`occurrences.rs:207`).
- The nearest rule is imports' `schedule_links` (`crates/urbudget-core/src/bank_import.rs:1508`). It offers an imported row as a schedule's occurrence: same amount, within three days and exactly one fit, and only by the person's choice. It never matches a transaction already recorded.
- Release §8.5 says "Never infer consumption from an equal amount."

**Change:**
- Either reuse `schedule_links`'s rule for recorded transactions, labelled "Possibly this bill · not linked", or drop the third state.
- Answer "Did I pay rent?" as linked or not linked.

### 4.4 There are four "needs a category" predicates, not one

Plan line 192 uses "the check-in's missing-category predicate", and line 276 requires attention counts to "match opened lists and check-in". These are different code:

| Where | Predicate | Scope |
| --- | --- | --- |
| Check-in | `guide::journey::needs_category` (`crates/urbudget-core/src/guide/journey.rs:180`) | Counts transactions, all dates. Treats "Needs review › Uncategorized" as waiting (`:211`). |
| Reports, assistant | `ledger::needs_category` (`crates/urbudget-core/src/ledger.rs:59`) | Per split; skips starting balances and money taken from Unassigned on purpose. Used by `reports.rs:538` and `crates/urbudget-services/src/assistant/tools.rs:864`. |
| Desktop register | `uncategorizedTest` (`desktop/src/Register.tsx:681`) | The client's copy of the ledger rule |
| Widgets | `needs_category(b, today)` (`crates/urbudget-core/src/widgets.rs:802`) | Through today only |

The list a count opens is the register's. My first review named only the check-in's predicate; that was incomplete.

Also, `Checkin` returns steps with at most one account or category each (`journey.rs:149`, `:157`), and `needs_category` returns a count. Line 192's "shared ID sets" are new.

**Change:**
- Choose one engine predicate. The ledger's is the natural one, since registers, reports and the assistant already follow it.
- Have the check-in use it, and the widget too with its through-today bound, as the labelled view line 192 already describes.
- Return ID sets.
- This touches F18's check-in and 09's widgets, so it belongs in the first stage (3.1).

### 4.5 Money movement history has no projection

Plan line 252: "Read money movement history through its specific projection." `moneyMoves` is a raw array in `Budget.extra` (`crates/urbudget-core/src/workflows.rs:60`). No Rust read projects it; each client parses it itself (`desktop/src/moves.ts:54`, `ios/UrBudget/Core/BudgetModel.swift:168`, `android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetModel.kt:92`).

**Change:** Add the Rust projection as part of the search work.

### 4.6 Desktop has no cover on blur

Plan line 255: "On desktop blur cover private content."
- Desktop only remasks reveals when the window loses focus (`desktop/src/privacy.ts:91`, `:94`).
- Brief 10 asks for a neutral cover on inactive windows, but none exists on desktop yet.

**Change:** Depend on brief 10's cover, or specify one for search.

### 4.7 There is no shared 50,000-row register fixture

Plan line 283 says to "share the release's 50,000-transaction register fixture". There isn't one:
- `desktop/src-tauri/tests/performance.rs` now has labelled 10,000- and 30,000-row timings and a 50,000-transaction test (`:426`) covering month navigation, Quick assign, a loan read, a status tap and a register edit;
- `crates/urbudget-core/tests/funding_performance.rs:94` builds 50,000 transactions for funding.

Neither is a register-search or search fixture.

**Change:** Build one with varied names, long memos, mixed scripts and many splits, using the search review's recipe. Add it to the QA tooling.

### 4.8 Smaller corrections

- **Effective target.** `CategorySummary.effective_target` is optional and set only for linked loan goals (`crates/urbudget-core/src/engine.rs:459`). `removable_surplus` lives on `EffectiveTarget` (`crates/urbudget-core/src/funding.rs:155`). "Use the effective target" therefore needs "otherwise the stored target".
- **Library status.** `library_api.rs` records `update_required` while opening a budget. The read is `budgets::Listing.update_required` (`crates/urbudget-core/src/budgets.rs:45`), through `list_budgets`.
- **Extra fields.** `importedPayee`, `source` and `bankImportIds` are keys in the flattened `extra` maps (`desktop/src/types.ts:124`). Line 252's allowlist works only if search reads them by key, which fits its own rule against walking arbitrary `extra` JSON. Say so.

## 5. How far it reaches

**The coverage table (lines 68–81) is now wide.** Every report view exists on all three clients under the names the plan uses:
- Spending: Category, Payee, Over time, Calendar;
- Income: Vs. spending, Sources, In and out;
- Net worth: Over time, By account;
- Balance sheet;
- Investments: Performance, Allocation, Income and costs;
- Forecast: Balances, Cash age.

The plan doesn't list **Overview**.

**Named in the plan, but on no client:**
- **Add income** (line 76). The nearest thing is "Expected income", a figure in the budget inspector.
- **Getting started** (line 81). Every client calls it "Start here".
- **Holdings by exchange or identifier** (line 77). The engine has `isin` and `exchange` (`crates/urbudget-core/src/investments.rs:88`, `:92`), but no client shows them. A result found by a field no screen shows can't explain its match.
- **A standalone extra loan payment** (line 76). Today it is "Extra each month" in the payoff planner. Brief 06, running now, adds payment actions, so check this on the candidate.

Line 245 makes a missing handler fail the build. Each of these needs a decision: build it, rename it, or exclude it.

**Present on some clients only:**

| Client | Missing |
| --- | --- |
| Android | Bank names (merchant descriptors); the Only use available money switch (release §8.4 asks for no new Android surface); Plan export; YNAB-format export |
| Desktop | Backup history (the plan handles this). Hidden categories are a folded group, with no show/hide control. |

**Aliases still needed:**
- Interactive Brokers: desktop calls the page "Investments".
- Billing: desktop says "Plan" and "Manage account"; iOS says "Manage subscription".
  - "Plan" also names payoff plans, Edit plan and the phones' Plan export.
  - Add it to the competing-names case in section 7.
- Budget library: desktop uses a "Budgets" dialog and "Switch budget".
- Account migration: "Move to the new sync".
- Ready to Assign: "Unassigned" everywhere.
- Import a bank file / Import bank file.

## 6. Improvements

- **Build in two stages.** Do 3.1 first: the matcher, the view format and the ID sets, adopted by today's registers. The search interface comes second. Release both together as the plan wants.
- **Language without a generation counter.** Plan line 225 rejects work when a "language generation" changes. The language is a bare `AtomicU8` with no generation (`crates/urbudget-core/src/i18n/mod.rs:145`), but `tr_in` takes an explicit language (`:200`). If search passes the captured language through `tr_in` everywhere, results can't mix languages and no counter is needed.
- **Keep typing in the field on desktop.** Line 257's "grouped lists of buttons" moves focus out of the input, so the next letter typed goes nowhere.
  - Keep DOM focus in the input and move an active descendant with the arrows (the combobox pattern).
  - Use a grid whose rows hold the result and **Related** as cells.
  - This still keeps interactive controls out of listbox options.
- **An iOS search tab.** iOS 18's `Tab(role: .search)` puts a system search button at the trailing end of the tab bar, apart from the five tabs and within thumb reach. That answers line 130's one-handed concern.
  - It needs a fallback for the iOS 17 deployment target (`ios/project.yml:7`).
  - It changes how Back returns from a result.
  - Worth a prototype beside the top-bar design, not a requirement.
- **Order the publication.** `store.yml` runs when the desktop release is published (`.github/workflows/store.yml:20`). The GitHub download is public at that moment, while Microsoft certification took about two and a half days for 1.0.19. Say which channel goes first, and use manual release on iOS and Play's managed publishing so the phones wait for the decision.

## 7. Search plan changes by section

| Search plan section | Change |
| --- | --- |
| Header, review decisions | Say search builds on the December candidate; add the Request and a brief (2). |
| 2 Destination coverage | Add income, Getting started, holdings identifiers, extra payment (5). Add Overview and the aliases (5). |
| 3 Where to find Search | Android: Search before ⋯ (3.7). Record the iOS Budget header and desktop `App.tsx` work (3.7). |
| 4 Matching | Strict `>` is desktop only, with a release note (3.3). |
| 4 Keep the numbers trustworthy | Loan periods from the timeline (4.1). "Set" the loan ID on arrears (4.2). Possible match from `schedule_links` or none (4.3). One ledger predicate with ID sets (4.4). Per-leg fields on the receiving side only (3.2). Effective target fallback (4.8). |
| 5 Implementation | The matcher as stage one with its own gate and register latency target (3.1). Schema 2 inside version-1 lists (3.4). Transfer grouping as a register decision (3.2). A Rust money-moves projection (4.5). `tr_in` instead of a generation (6). Extend the integration baseline (2). |
| 6 Privacy | Matched memo consistent with the register (3.5). Cover search on deactivation and keep the session, rather than clearing on background (3.6). Brief 10's desktop cover (4.6). Library status location; read `extra` keys by name (4.8). |
| 6 Keyboard | Focus stays in the input (6). |
| 7 Acceptance | Check IDs for the tracker (2). A 50,000-row search fixture (4.7). "Plan" in competing names (5). Publication order (6). |

## How this was checked

- **Read directly:**
  - the revised plan, the search review's decisions and sample, and my first review;
  - master plan §8.3–8.8, §9.8, §10 and §11.1, `tracker.md`, brief 10 and `docs/LOCALIZATION.md`.
- **Parallel checks:**
  - One pass tested 28 engine and code claims in plan sections 4–7.
  - Another inventoried every destination in the coverage table and the placement facts in section 3 on all three clients.
- **Confirmed myself at `2fe61bd9`:**
  - the four needs-a-category predicates;
  - the loan summary and timeline;
  - arrears without a loan ID;
  - `schedule_links`;
  - the desktop focus path, which still selects rows (`desktop/src/Register.tsx:1185`);
  - the saved-view version and schema handling;
  - the desktop blur handler;
  - `moneyMoves`;
  - the performance tests;
  - the iOS deployment target and scene setting;
  - the Android `MoreDrawer` and ⋯ button;
  - every link and anchor in the plan.
- **Read-only Requests search:** run again, still with no search Request.
- **Not run:** nothing was built or run, no Request was added, and no plan or code was changed.
