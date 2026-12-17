# Review 2: Search UrBudget (revised app-wide search plan)

Second-pass review of [`2026-12-17-app-wide-search.md`](../plans/2026-12-17-app-wide-search.md) and [`2026-12-17-search-review/README.md`](../plans/2026-12-17-search-review/README.md) · 17 December 2026 · Gemini

Checked against `claude/release-2026-12-integration` at `2fe61bd9` (with Wave 2 and Wave 3 integration merges for `01`, `03a`, `03b`, `04`, `05`, `07`, `08`, `09` and QA tooling landed) and the earlier [Gemini](2026-12-17-app-wide-search-review-gemini.md) and [Opus](2026-12-17-app-wide-search-review-opus.md) reviews. Line numbers are `2fe61bd9`'s, and paths are from the repository root. The plan itself is unchanged.

## Summary

**Major improvement—most first-pass blockers are resolved, but five concrete bugs/contradictions and four specification gaps remain before hand-off.**

What holds from the revision:
- **Links and anchors.** Every file link and `#anchor` in `2026-12-17-app-wide-search.md` and `2026-12-17-search-review/README.md` resolves cleanly on `2fe61bd9`.
- **First-pass blockers resolved.** The revised plan fixes day-level vs. month-only spending scope, exact payee identity vs. discovery text, separating `search_query` from desktop `bridge.ts`'s save queue and mobile `Runtime::dispatch`'s command lock, incremental `Patch`-based index refreshes, language-generation gating, paused schedule indexing, `accounts::view` predicates (`loan_capable`, `card_destination`, `payment_source`, `purchase_account`), `effectiveTarget` and `removableSurplus`, plain-bucket treatment of broken subcategory references, unlinked loan payments via `loanSummary`, transaction-level reimbursement links, `CalculationContext` in `SearchContext`, strict `>`/`<` unification, `NO_DECIMALS` / Arabic / CJK / Turkish / German folding, `RootView`/`UrBudgetApp`/`App.tsx` hosting above Welcome, and strict Rust field allowlisting.
- **App-wide destination reach.** Section 2's new `Destination coverage` table now covers all 15 report views, all seven December controls (F05, F07, F08, F11, F16, F18, F19), Assistant and AI connectors, Budget library and Fresh start, investments/holdings, custom flag names, payee rules, notes, money moves and form tours.
- **Benchmark fixture already exists.** `desktop/src-tauri/tests/performance.rs:425` now includes `l11_fifty_thousand_transactions_with_loans` (50,000 rows, 500 subcategories, 24 schedules, 5 loans), directly supporting section 7's shared benchmark requirement.

## 1. Fix before handing off

### 1.1 `guide::journey::needs_category` is buggy—and miscounts `legs` in `search-sample.json`

Section 4 (line 192) says: *"Use the check-in's missing-category predicate for recorded transactions, including future-dated records, excluding templates."*

Inspecting `guide::journey::needs_category` (`crates/urbudget-core/src/guide/journey.rs:180-194`, `:211-218`) against `ledger::needs_category` (`crates/urbudget-core/src/ledger.rs:59-76`) at `2fe61bd9` reveals three bugs in the check-in's predicate:
1. **False positive on internal split transfers (including `legs` in [`search-sample.json`](../plans/2026-12-17-search-review/search-sample.json#L40-L46)).** `journey.rs:186` checks only `t.transfer_account_id`, never `ledger::transfer(s)`. On `legs` (`accountId: "checking"`, `transferAccountId: None`, splits with `transferAccountId: "savings"`, `categoryId: null`, `amount < 0`), `journey::needs_category` classifies both legs as `Flow::Uncategorized` and counts a Checking → Savings split transfer as needing a category.
2. **False negative on tracking-to-budget transfers.** `journey.rs:186` requires `budgeted(&t.account_id)`, skipping tracking-side transactions whose peer split pulls money out of a budget account (`ledger::needs_category` and `desktop/src/uncategorized.ts:26-36` handle both sides).
3. **Narrower placeholder check.** `waiting_categories` (`journey.rs:211-218`) matches only `group == "Needs review" && name in ["Uncategorized", "Uncategorized Transactions"]`, missing `local-uncategorized` and placeholders moved out of `"Needs review"` (covered by `workflows::placeholder` at `crates/urbudget-core/src/workflows.rs:1059-1064`).

In addition, Budget, Sidebar and Widgets (`crates/urbudget-core/src/widgets.rs:802-806`, `desktop/src/uncategorized.ts:27`) all exclude `t.date > today`, whereas `journey::needs_category` includes future-dated entries.

**Change:**
- Do not standardize on `journey::needs_category`'s current implementation. Update `guide::journey::needs_category` to delegate to `ledger::needs_category` (`crates/urbudget-core/src/ledger.rs:59`).
- Decide one future-date cutoff across Check-in, Budget, Sidebar, Widgets and Search rather than maintaining two competing counts ("all recorded" vs. *"a separately labelled through-today view"* in line 192).

### 1.2 `guide::explain` and `guide::journey::checkin` still read `Local::now()` indirectly and miss `engine::calculate_in`

[`2026-12-17-search-review/README.md`](../plans/2026-12-17-search-review/README.md#L15) asserts: *"Refresh explanations and check-in from a shared date context. Neither current function reads the clock directly."*

At `2fe61bd9`:
- `guide::explain::explain` (`crates/urbudget-core/src/guide/explain.rs:50-51`) and `guide::journey::checkin` (`crates/urbudget-core/src/guide/journey.rs:225-227`) both call `engine::calculate(budget, month)`—not the new `engine::calculate_in(budget, month, &ctx)` added in Brief 07 wave 2 (`crates/urbudget-core/src/engine.rs:20-27`).
- `engine::calculate` calls `calculation_month(b)` → `current_month()` → `chrono::Local::now()` (`crates/urbudget-core/src/engine.rs:8-9`, `:95-105`), and supplies **no day** unless `calculationAsOfDate` is stuffed into `b.extra`. Both functions therefore miss day-aware loan funding and overdue rules unless upgraded to `engine::calculate_in`.
- Separately, `explain.rs`'s card-payment helper `paid()` (`crates/urbudget-core/src/guide/explain.rs:168-181`) inspects only `t.transfer_account_id`, missing split-transfer card payments.

**Change:**
- Thread `CalculationContext` into `guide::explain` and `guide::journey::checkin` via `engine::calculate_in`, fix `paid()` for split transfers, and correct `search-review/README.md:15`.

### 1.3 Wire `crates/urbudget-core/src/funding.rs` directly—and fix `occurrences.rs:217` upstream

Wave 2/3 landed [`crates/urbudget-core/src/funding.rs`](../../crates/urbudget-core/src/funding.rs) and updated `occurrences.rs` and `widgets.rs`, giving search ready-made primitives the plan does not yet cite:
- `funding::reservations` and `funding::reserve` (`crates/urbudget-core/src/funding.rs:614-621`, exposed as `fundingReservations` in `crates/urbudget-core/src/commands.rs:318`) already compute per-occurrence and grouped-arrears `Funded` / `Short` / `Unknown` status, shortfalls and funding evidence from one `occurrences::read` walk.
- `occurrences::Arrears` now carries `missed: Vec<Missed>` (`crates/urbudget-core/src/occurrences.rs:88-102`) with each individual missed occurrence's `due_date` and `remaining`.
- `EffectiveTarget.review` (`crates/urbudget-core/src/funding.rs:61-68`) adds `Review::Membership` (loan goal member set disagrees with plans) and `Review::Unavailable`.
- `widgets::bill_warnings` (`crates/urbudget-core/src/widgets.rs:1090-1093`) now checks `b.funding_status == "short" && b.date <= soon && b.short > b.optional`, excluding shortfalls that are purely optional loan extras.
- **Unfixed bug in `occurrences.rs:217`:** `Source::LoanSchedule` arrears still set `loan_account_id: None` even when `pairing` is `Some((l, inst))`. Line 191 says *"Preserve the loan account ID on paired schedule arrears when deriving the group"*—that should be fixed directly in `occurrences.rs:217` so `funding::reservations`, widgets and search all inherit it.

**Change:**
- Reference `funding::reserve` / `funding::reservations` in section 4 (lines 165, 189–191) and match `bill_warnings`'s `short > optional` rule for short-bill counts.
- Include `EffectiveTarget.review` (`Membership`, `Unavailable`) in `What needs attention?`.
- Fix `occurrences.rs:217` upstream instead of re-deriving `loan_account_id` in search, and use `Arrears.missed` to open individual missed dates when needed.

### 1.4 Four concrete UI mismatches in the new Section 3 ("Where to find Search")

Testing section 3's exact bar and control rules against `2fe61bd9`:

1. **Phone `Budget` top bar is already at width limit (Lines 114, 131).**
   - Android `BudgetScreen.kt:393-394`, `:409-425` already hides `?` below 400 dp (*"Four round buttons and the month with its arrows need a phone 400dp wide"*).
   - iOS `BudgetView.swift:340-350` already places `Views` + `?` leading, `monthSwitcher` centered, and `Assistant` + `⋯` trailing.
   - Adding a permanent, never-hidden trailing Search button produces three trailing icons on Budget unless `Assistant` moves into `⋯` on compact phones (matching what iOS already does on pushed registers at `TransactionsList.swift:1046` and `MoreView.swift:36`). Line 131's fallback *"At the narrowest widths, move secondary controls into a second row"* breaks the single floating glass bar. Specify moving `Assistant` into `⋯` on compact Budget instead of adding a second toolbar row.
2. **iOS `BudgetView` (`Find a category`) and Payees local searches are omitted (Line 132).**
   - Line 132 updates local search on Transactions and Learn, but overlooks `ios/UrBudget/Screens/Budget/BudgetView.swift:747`, `:889-891` (`MenuSearch` `"Find a category"` — a magnifier inside `Views` on iPhone and a full `.searchable` bar on iPad) and local payee search on `PayeesPage.tsx`, `PayeesView.swift` and `PayeeScreen.kt`. Specify their scoping and *"Search all of UrBudget"* handoff consistently.
3. **iOS `Filters and actions` is a native SwiftUI `Menu`, not a sheet (Line 132).**
   - Line 132 says *"On iOS adapt **Filters and actions** so a single tap exposes the local field, dates, flags and saved views."*
   - `ios/UrBudget/Screens/Transactions/TransactionsList.swift:1095-1154` renders `filterMenu` as a SwiftUI `Menu`, which cannot embed a live text field (`"Search these transactions"` inside the menu triggers `.searchable`). Decide explicitly whether iOS keeps the native `Menu` (two taps to local text) or replaces it with an expandable filter bar / sheet.
4. **Android `MoreDrawer` is a bottom sheet with no header (Line 128).**
   - Line 128 says *"Put the same icon beside Budget library on Welcome and in the More drawer header."*
   - `android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt:1170-1184` renders `MoreDrawer` as an `UrSheet` bottom sheet whose top row is the full-width clickable Budget Switcher card—there is no top bar or header, and putting a magnifier inside a bottom sheet breaks the fixed top-right spatial invariant (Search is already on the underlying tab's top bar). Drop the More-drawer placement or define a header explicitly.
   - On desktop, `desktop/src/App.tsx:671-730` also has `SetupWalkthrough` and `loading-screen` branches outside `empty-library-page`; clarify that `SetupWalkthrough` falls under the exclusive-editor exception while `empty-library-page` and `FirstRunWelcome` host the fixed top-row launcher below `<TitleBar />` on Windows/Linux and clear of macOS traffic lights.

### 1.5 Two privacy contradictions in Section 6 (Lines 254–255)

1. **Masking user-typed amount chips vs. *"Preserve entered text"* (Line 254).**
   - Line 254 keeps amount matching active while `Hide amounts` is on, says *"Mask generated chips, values and amount-bearing prose"*, and immediately says *"Preserve entered text."* If a user types `>100 <200` while amounts are hidden, masking the chips renders `Amount > •••` and `Amount < •••`, hiding what the person just typed and making multiple bounds indistinguishable when editing or removing them. Decide cleanly: either keep user-entered filter bounds visible (consistent with Brief 10's rule that text typed by the person stays visible while all ledger-derived amounts are masked) or accept indistinguishable masked chips explicitly.
   - Explicitly state that **when amounts are visible**, memo matches show an excerpt (not only `"Matched memo"`), matching `search-review/README.md:17` so implementers do not hide memo snippets permanently.
2. **Desktop `blur` cover when `Hide amounts` is off (Line 255).**
   - Line 255 says *"On desktop blur cover private content and retain the in-memory session only while the window remains open and authorized."*
   - In `desktop/src/privacy.ts:91-94`, `blur` only remasks when `hidden` is true (`if (hidden) remask()`). Covering the search modal on desktop `blur` while `Hide amounts` is **off** blanks search whenever a user Alt-Tabs to compare a receipt against a bank statement. Scope the desktop blur cover explicitly to **when `Hide amounts` is enabled** (and always remask temporary reveals on blur).

## 2. Remaining specification & integration gaps

### 2.1 Section 4 filter list omits newly required filters (Line 159)
Line 159 still reads verbatim from the first draft: *"Support text, payee, memo, account, category, amount, status, flag, approval, missing category and date range."* It misses **`subcategory`** (attached to the `category` chip, matching Wave-2 `desktop/src/search.ts:21-22`), **`split`**, **`inflow` / `outflow`**, and **`transfer`**, all of which are required by sections 2, 4 (lines 164, 188) and 5 (line 235).

### 2.2 F07 v1 → v2 migration and post-December release framing (Lines 235, 247)
- At `2fe61bd9`, December's F07 (`VIEW_SCHEMA = 1`) permits only `["=", ">=", "<="]` on desktop (`desktop/src/savedViews.ts:24`, `:207`) and flat scalar fields on mobile (`ios/UrBudget/Core/SavedViews.swift:78-84`, `android/app/src/main/java/app/urbudget/nativeapp/SavedViews.kt:59-71`). Specify the F07 **v1 → v2 read/upgrade contract** explicitly so views saved in December open cleanly in the Search release without triggering false Repair prompts, while new `>` / `<` predicates store strictly under v2.
- Line 247 ("Integration baseline") still links only briefs `03`, `08`, `07` and `10` (missing `01`, `02`, `03b`, `04`, `05`, `06` and `09`), and leaves release placement implicit. State explicitly that Search ships in the release **after** the December 2026 release candidate, with a dedicated Request ID opened before implementation begins.

### 2.3 Non-budget attention inputs need an explicit contract into `urbudget-core` (Line 192)
Line 192 includes *"broken saved views and locally available import, investment and sync review notices"* in `What needs attention?`. Because `urbudget-core` sees only `&Budget`—while sync conflicts live in `urbudget-services`, saved views live in client preference stores, and Android SMS pending reviews live in Android local storage—add a typed `ClientAttentionState` (or explicit fields on `SearchContext`) so `urbudget-core::search` can incorporate and rank them without layering violations.

### 2.4 Arabic `الـ` folding, `unicode-normalization` dependency, and minor destination polish
- **Arabic definite article (`الـ`) (Line 167):** Naive prefix stripping corrupts words that naturally start with `ال` (`ألوان`, `ألف`). Specify that `الـ`-stripped matching belongs in the weaker fallback/suggestion tier (matching line 167's *"cannot merge identities"*), never destructive normalization. Also note that adding a Unicode normalization crate updates `crates/Cargo.toml` and `Cargo.lock` (CI runs `cargo test --locked`).
- **Destination polish:**
  - Line 78 places *"account deletion guidance"* under *Imports and connections*; move it with Account & sync / App settings.
  - Line 76 opens the named register's Scheduled list on desktop; note that `desktop/src/SchedulesModal.tsx` needs a target `scheduleId` / focus parameter so opening a specific bill or arrears group lands on that schedule rather than the whole list.

## How this was checked

- **Read the full revised plan** (`docs/plans/2026-12-17-app-wide-search.md`, 293 lines), [`2026-12-17-search-review/README.md`](../plans/2026-12-17-search-review/README.md) (83 lines), [`2026-12-17-app-wide-search-review-opus.md`](2026-12-17-app-wide-search-review-opus.md) (355 lines) and `docs/plans/2026-12-17-implementation/tracker.md`.
- **Verified every file and `#anchor` link** in both search docs programmatically against `2fe61bd9`.
- **Inspected `2fe61bd9` code directly:**
  - Rust: `guide/journey.rs`, `guide/explain.rs`, `ledger.rs`, `workflows.rs`, `engine.rs`, `funding.rs`, `occurrences.rs`, `widgets.rs`, `commands.rs`, `desktop/src-tauri/tests/performance.rs`.
  - Desktop: `App.tsx`, `Welcome.tsx`, `search.ts`, `savedViews.ts`, `privacy.ts`, `uncategorized.ts`.
  - iOS: `BudgetView.swift`, `TransactionsList.swift`, `WelcomeView.swift`.
  - Android: `ui/App.kt`, `ui/BudgetScreen.kt`, `ui/TransactionsScreen.kt`.
- **Not run:** no code, plan or Request was modified, and no builds or tests were executed.

— Gemini
