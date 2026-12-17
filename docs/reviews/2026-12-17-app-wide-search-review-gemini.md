# Review: Search UrBudget (app-wide search)

Review of [`2026-12-17-app-wide-search.md`](../plans/2026-12-17-app-wide-search.md) and [`2026-12-17-search-review/README.md`](../plans/2026-12-17-search-review/README.md) · 17 December 2026 · Gemini

Checked against `claude/release-2026-12-integration` at `54f68f2a` and the active December 2026 release plan in [`docs/plans/2026-12-17-implementation/`](../plans/2026-12-17-implementation/README.md) (master plan, `tracker.md`, `review-decisions.md`, `ui-references.md`, and briefs `01`–`10`). Line numbers are `54f68f2a`'s, and paths are from the repository root. The search plan itself is unchanged.

## Summary

**Strong foundation on accounting accuracy, split/transfer isolation and local privacy, but not ready to implement as written.** Several architecture contracts contradict the current codebase (`reports::Filter`, `bridge.ts`, global `i18n`, `occurrences::read`, and no-budget mounting), key parts of the active December 17 release (accounts, subcategories, loans, and six of the seven new settings) are not aligned yet, and large parts of the application are still unreachable from search.

What holds:

- **Links.** All 46 repository links in `2026-12-17-app-wide-search.md` resolve to existing files on `54f68f2a`.
- **Worked example.** In [`search-sample.json`](../plans/2026-12-17-search-review/search-sample.json), Groceries has 200.00 assigned, −20.00 (`small:0`), −54.20 (`mixed:0`) and +10.00 (`credit:0`) for 64.20 net spending and 135.80 available. Keeping `soap` isolated on Household (`mixed:1`) and keeping receiving-side flags/memos isolated on `legs` are the right invariants.
- **Core product discipline.** One shared Rust query/ranking engine across desktop, iOS and Android, offline-only execution with zero network/sync/assistant side effects, distinct focus vs. bulk selection in the register, explicit CSV export scope, and ARIA-compliant sibling controls (never putting interactive buttons inside listbox options) are all sound.
- **iPad multi-scene awareness.** Specifying a scene-local coordinator rather than storing search state on `AppActions.shared` (`ios/UrBudget/App/AppActions.swift:16`) avoids cross-scene clobbering.

## 1. Fix before handing off

These are concrete bugs or architectural contradictions against `54f68f2a` that will break the plan's **Consistency rule** or latency targets if left unresolved.

### 1.1 `reports::Filter` is month-only (`YYYY-MM`), breaking sub-month spending consistency

`reports::Filter` accepts only whole months (`from`/`to` must be 7-byte `YYYY-MM`; `crates/urbudget-core/src/reports.rs:9-16`, `:126-139`), and `spending::visit` filters by `&date[..7]` (`crates/urbudget-core/src/spending.rs:22-23`, `:189`).

At the same time, the plan supports day-level date filters (`03/04`, custom day ranges) and states in sections 2 and 5 that one `ResolvedQuery` drives both spending answers and opening Spending / Net worth with the same period. A sub-month spending query will either fail validation or silently widen to full months when opened in Reports.

**Change:**
- Define the exact contract for sub-month date spans: either add optional inclusive `YYYY-MM-DD` bounds to `spending::visit` and route sub-month results to the Register (marking Reports as unavailable for sub-month ranges), or restrict structured Spending answers to month-aligned periods.

### 1.2 Payee identity disagrees across search, `workflows::normalize_payee` and `reports::details`

Three different payee equality rules exist between the codebase and the plan:
- `reports::details` matches `dimension == "payee"` using exact raw string equality (`line.payee() == key`, `crates/urbudget-core/src/reports.rs:118`).
- `workflows::normalize_payee` strips punctuation and lowercases without folding diacritics (`crates/urbudget-core/src/workflows.rs:815-826`).
- The search plan (section 4) folds case, spacing and diacritics while claiming *"Selecting a named payee uses its exact identity under the app's payee rules."*

If search merges `"Maple Market"` and `"MAPLE-MARKET"` under `normalize_payee`, then opening **Spending by payee** or answering *"How much at Maple Market?"* via `reports::details` returns a different count and total than the payee's transaction list.

**Change:**
- Pick one canonical payee identity rule shared across search's `Payee is` filter, the register handoff, and payee spending answers/drill-downs—and align `reports::details` (or document exact-string payee keys in search with case/punctuation variants shown explicitly).

### 1.3 Desktop `bridge.ts` puts every `read` on the save queue

Section 5 says *"On desktop use the ordered `bridge.ts` and `snapshot_draft(patch)`"* and *"Keep typing off the save queue."* In `desktop/src/bridge.ts:97-120`, `read()`, `change()`, `reset()`, and `save()` all share a single serialized promise chain (`tail`). Running search queries through `bridge.ts`'s `read()` serializes keystrokes behind saves, draft patches and slow report calculations.

On mobile, `Runtime::dispatch` (`crates/urbudget-services/src/runtime.rs:1291-1305`) holds `self.commands.lock()` unless a method is explicitly listed in `independent`.

**Change:**
- Separate **snapshot publication** (only when the budget revision or draft generation changes) from **query execution** (`search_query(session, req)`).
- Run desktop `search_query` directly via Tauri outside `bridge.ts`'s serialized `tail`, reading only from the immutable worker-side search index.
- Add all `search_*` methods to `independent` in `crates/urbudget-services/src/runtime.rs:1297`.

### 1.4 Process-wide Rust `i18n` creates a race on language switch and parallel queries

`crates/urbudget-core/src/i18n/mod.rs:4-32` keeps a single process-wide `AtomicU8` language. Both `guide::content::learn` and `guide::explain::explain` read this global rather than taking a `Language` parameter. Switching language while search is open (section 7) or running worker queries concurrently can produce mixed-language hits or rebuild catalogs against the wrong language.

**Change:**
- Pass `i18n::Language` explicitly into search's catalog, phrase matching and explanation paths (or stamp and verify the language generation on every response and add parameterized `learn_for` / `explain_for` helpers).

### 1.5 `occurrences::read` omits paused schedules, splits arrears, and drops `loan_account_id` on `LoanSchedule` arrears

Section 4 relies on `occurrences::read` (`crates/urbudget-core/src/occurrences.rs`) for bills and overdue items. Checking the implementation on `54f68f2a`:
1. **Paused schedules are skipped** (`occurrences.rs:160`: `schedules.iter().filter(|s| !s.paused)`). Searching by name for a paused bill (including a loan schedule paused on payoff via `loanPauseReason`) will miss it.
2. **Overdue occurrences go into `out.arrears`, not `out.items`** (`occurrences.rs:201-218`), grouped per schedule with `count`, `earliest`, `latest` and `total` rather than individual occurrence rows.
3. **Bug in `occurrences.rs:206`:** `Source::LoanSchedule` arrears currently set `loan_account_id: None` even when `pairing` is `Some((l, inst))`, whereas `Source::LoanPlan` arrears set `loan_account_id: Some(loan.clone())` (`occurrences.rs:272`). Looking up overdue items for a loan by `loan_account_id` will miss overdue linked schedules.
4. **Live optional extras sit in `out.items` with `due_date < as_of`** (`occurrences.rs:285-290`). Counting any `item` with `due_date < as_of` as overdue would violate Dec 17 section 9.9 (*"Only required amounts can be overdue"*).

**Change:**
- Index `schedules::read(b)` directly alongside `occurrences::read` so paused schedules remain searchable and clearly badged as **Paused**.
- Fix `occurrences.rs:206` to populate `loan_account_id: pairing.map(|(l, _)| l.clone())`.
- Count overdue bills from `out.arrears` (never from `out.items` carrying a live optional loan extra), and specify how selecting a grouped arrears entry opens its underlying schedule/loan occurrences.

### 1.6 Full-index invalidation on every edit will fail the 200 ms target on 50,000-row budgets

Section 5 invalidates the index on every edit/undo/import/sync and clones `Budget` via `snapshot_draft` (`crates/urbudget-core/src/store.rs:928`) or `working_copy` (`crates/urbudget-services/src/runtime.rs:1279`). Existing client index builds on 50,000 rows already take ~300 ms on a Mac ([search-review/README.md](../plans/2026-12-17-search-review/README.md#L64-L66))—meaning 600–1,200 ms on mid-range phones before adding Unicode diacritic folding. Rebuilding the whole transaction index after toggling `Cleared` or assigning money to a category makes the section 1 open → edit → return flow stall on every return.

**Change:**
- Split the in-memory index into two layers: (a) a **record text/filter index** updated incrementally from `Patch` (`crates/urbudget-core/src/patch.rs`) only when touched records change, and (b) a **monthly summary and due-date layer** invalidated on assignments, schedules, loans, month changes or local midnight.
- Intern repeated strings (account/category/subcategory/payee names) and document an explicit eviction policy (on close, budget switch, lock or memory pressure).

### 1.7 No-budget search contradicts the client mounting points

Section 6 (line 181) requires search to work when no budget is open (*"offer only reachable setup, help and navigation results"*). However, section 5 mounts search inside `MainTabs` on iOS (`ios/UrBudget/App/UrBudgetApp.swift:110-114`, which is not rendered when `store.budget == nil`—`WelcomeView` is shown instead) and inside `BudgetContent` on Android (`android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt:89`).

**Change:**
- Mount the search host at `RootView` (iOS), top-level `UrBudgetApp` (Android) and top-level `App.tsx` (desktop) so Welcome/empty-library search actually works.

## 2. Consistency gaps with the December 2026 implementation plan

Section 5 ("Related release work", line 177) currently lists only briefs `03`, `08` and `10`. Search intersects **all eleven assignments (`01`–`10` + Gemini localization)**.

### 2.1 Subcategories (`03a`, `03b`, `08`)
- **Archived subcategories and duplicate names:** Section 4 (line 121) marks closed accounts and hidden categories as historical, but omits **archived subcategories** (`archived: true` in `crates/urbudget-core/src/subcategories.rs:44-52`) and duplicate sibling names from concurrent offline sync (`Index::ordinal()`, `subcategories.rs:199-205`).
- **Missing subcategory filter chip:** Section 4 (line 94) lists filter chips but omits `subcategory` (including `none` / plain-only vs. exact `id`), even though F07 saved views already carry `SubcategorySelector` (`desktop/src/savedViews.ts:28-30`).
- **No child balance/target warning:** Section 2 (line 52) should explicitly enforce the master plan rule ([`2026-12-17-urbudget-implementation-plan.md`](../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#L66)): a subcategory hit shows spending and parent-qualified **Available in {Parent}**, never an independent balance, target or underfunded badge.
- **Categorization provenance gap (Journey #4):** *"Why was Maple put in Groceries?"* is a headline journey, yet `03a`/`03b` only keep payee suggestion provenance (`B01`/`B04`) in **unsaved editor drafts** (`editorCheckpoint.ts`, `EditorCheckpoint.kt`, `EditorCarry`). Saved transactions do not store which payee rule or default categorized them—only `reimburses`, `scheduled:` IDs, and `importedPayee`. For almost all saved transactions, search will always answer "reason not recorded". Either reframe the journey around what is actually persisted today (current rule/default vs. saved category + reimbursement/schedule links) or explicitly specify persisted provenance (which interacts with schema 3).

### 2.2 Accounts and eligibility (`02`)
The plan never references `crates/urbudget-core/src/accounts.rs`. Search must consume `accounts::view` (`accounts.rs:144-221`) for:
- **Loan eligibility (`C06`):** Gate loan planner results and loan disambiguation on `accounts::loan_capable` (`accounts.rs:127-129`). Imported tracking credit cards, lines of credit and negative tracking balances without saved terms are **not** loans.
- **Card payment eligibility (`C03`):** Gate *"Why is my card payment short?"* and pay-card actions on `accounts::card_destination` and `accounts::payment_source` (`accounts.rs:111-118`).
- **Default purchase account (`B05`):** Launching `add expense` from search must use `accounts::purchase_account` (visible Cash then Credit order, excluding closed and explicit `onBudget: false` accounts). `reconcile` must exclude `archived` accounts (`desktop/src/Sidebar.tsx:353`).
- **Sections and Net Worth (`C01`):** Reflect the four sections (`Cash`, `Credit`, `Tracking`, `Closed`) and clearly indicate when an account is `onBudget: false` or `in_net_worth: false`.

### 2.3 Loans and effective targets (`05`, `06`, `07`)
- **Stored-zero `LOAN` targets (`07`, §9.7):** Linked loan categories store `target: 0` with `goal_type: "LOAN"`. Search must read `CategorySummary.effectiveTarget`—never raw `category.target > 0`—for target lookups, underfunded counts and overfunded detection (`removableSurplus > 0`, including when snoozed).
- **Loan reviews and repairs (`05`, `06`):** `LoanRead.reviews` and `LoanState` (`crates/urbudget-core/src/loan_reads.rs:72-98`) surface damaged legacy terms, missing/duplicate charges, 7-day cross-month payment reviews, overdue scheduled extra reviews, and minimum > accepted monthly conflicts. Add these to `What needs attention?` and loan hits.
- **Tracked loans overview / multi-loan comparison (`06`, §9.8):** Section 2 (line 58) only opens a single account's loan planner; add the multi-loan overview and Avalanche/Snowball comparison destination.
- **Direct loan Q&A:** `loan_reads::summary` already returns `balance`, `owed`, `estimate.payoff_date`, `estimate.payments_left`, `first_open`, `suggested_payment`, `funded` and `remaining`. Supporting *"When will my mortgage be paid off?"* and *"How much do I owe on…?"* reuses existing Rust reads with no new math.
- **`CalculationContext` threading:** `guide::explain::explain` (`crates/urbudget-core/src/guide/explain.rs:50-51`) and `guide::journey::checkin` (`crates/urbudget-core/src/guide/journey.rs:225-227`) still call `engine::calculate` using `Local::now()` instead of `CalculationContext`. Thread `CalculationContext` through both so search's frozen-day tests and midnight rollovers agree across summaries, explanations, occurrences and loans.

### 2.4 Settings, storage access and F16 privacy (`01`, `07`, `09`, `10`)
- **Missing six of the seven Dec 17 controls:** Only F07 (saved views) appears in section 2. Add searchable destinations (respecting platform availability) for:
  - **F05** (`Confirm changes to reconciled entries` — per-account inside Edit Account, not global Settings)
  - **F08** (`Only use available money` — Quick assign / Underfunded)
  - **F11** (`Forecast treatment` — per-category inside Target Editor, not global Settings)
  - **F16** (`Hide amounts in the app` — Privacy & data, plus an explicit toggle/route)
  - **F18** (`Weekly check-in` weekday/time — phone-only, omit on desktop)
  - **F19** (`Short-bill warning window` 3/7/14 days — phone-only in Widget settings, omit on desktop)
- **F16 reveal semantics (`10`):** Brief 10 (`desktop/src/privacy.ts:14-16`, `ios/UrBudget/Core/AmountPrivacy.swift:21-24`) requires reveals to be strictly **local to one field/card, never a global unlock**. Clarify section 6 (line 184) so revealing an amount chip or answer card never globally unmasks all rows in the result list. Also distinguish desktop `window.blur` (which must immediately remask temporary reveals per `privacy.ts:91-94`, without wiping the open query while Alt-Tabbing to a bank statement) from mobile backgrounding (which clears query, results and reveals).
- **Memo preview under F16:** Section 6 (line 181) says a memo match *"can simply say **Matched memo**."* Make hiding the raw memo snippet **mandatory when `Hide amounts` is on** (since free-text memos can contain typed amounts), while showing a highlighted snippet when amounts are visible so users searching `"school shoes"` or `"apples"` can distinguish results.
- **Store access & Schema 3 (`01`):** `store.rs::Access` (`crates/urbudget-core/src/store.rs:403-415`) and `library_api.rs` (`crates/urbudget-services/src/library_api.rs:69-81`) distinguish normal open from `update_required` read-only snapshots (local and synced §5.4). Explicitly require search to check `Access.update_required` and `library.update_required(id)` without opening a writable `Store`, and state as an invariant that search never triggers a schema 2 → 3 adoption (any Action launched from search goes through Brief 01's edit review).

## 3. App-wide coverage audit

Checking every screen, report, setting and data model across desktop, iOS and Android shows that search is deep on transactions and Learn, but **not yet truly app-wide**:

| App area | Plan coverage | Missing destinations, entities or answers in the codebase |
| --- | --- | --- |
| **Reports (6 reports, 15 views)** | Partial | `desktop/src/Reports.tsx:87-191` defines **Spending** (Category, Payee, Over time, Calendar), **Income** (Vs. spending, Sources, In and out), **Net worth** (Over time, By account), **Balance sheet**, **Investments** (Performance, Allocation, Income and costs) and **Forecast** (Balances, Cash age). Only Spending and Net worth are named; built-in questions from `Reports.tsx` (*"Am I spending less than I earn?"*, *"What do I own and owe?"*, *"What's coming up?"*, *"cash age"*) are missing. |
| **Assistant & AI connectors (MCP)** | **Missing** | No destinations for Assistant, Assistant Settings (provider, keys, ChatGPT sign-in, models, assistant notes, memo sharing), or MCP / AI connectors. Also no opt-in **"Ask Assistant"** handoff (prefilled, never auto-sent, matching `AssistantAsk` in `App.kt:122`) for unsupported complex questions when configured. |
| **Budget library & switching** | **Missing** | No destinations/actions for **Budget library**, **Switch budget** (matching other library budget names from `list_budgets` without indexing their contents), **New budget**, **Fresh start**, or **Trash / Restore**. |
| **Investments & holdings** | Partial | `crates/urbudget-core/src/investments.rs:59-241` also holds full security names, `kind`/`sub_kind` (`ETF`, `BOND`, `CRYPTO`), `isin`, `figi`, `exchange`, `CashHolding` foreign currency balances, SimpleFIN/file/manual `Snapshot` positions, **IBKR / Investments setup**, and **pending broker movements** (`investments::pending`). |
| **Payee rules (`payeeRules[]`)** | Partial | Links to the Payees & rules page, but doesn't index rule `match` patterns (e.g. searching `"CORNER CAFE"` or `"AMZN"` to jump straight to the matching rule). |
| **Custom flag names (`flagNames`)** | **Missing** | All three clients support naming flags (e.g. Blue = `"Tax deductible"`), and `desktop/src/search.ts:153-157` already searches them. Neither custom flag names nor the **Flag names** settings editor are mentioned. |
| **Notes & money moves** | **Missing** | `Category.note`, `Account.note`, and `Budget.extra.moneyMoves` (*"Where did I move money from Groceries?"*) are not indexed. |
| **Budgeting, Unassigned & months** | Partial | Missing direct answers for **Unassigned / Ready to Assign**, jumping to a **specific budget month** (`March 2026`, `next month`), and core actions: **Move money**, **Quick assign (Underfunded)**, **Pay credit card**, **Add income**, **Add account**, **Add category**, **Add schedule**, **Undo / Redo**, **Toggle Hide amounts**, **Back up now**. |
| **Imports, bank sync & sync conflicts** | Partial | Missing **Bank connections (SimpleFIN)**, **Import from YNAB** (API & files), **Sync conflicts** (and stale bank sync / pending SMS & IBKR movement counts in `What needs attention?`), **Sync recovery code**, **Move to new sync (protocol 2)**, and **Subscription / Billing**. |
| **Settings inventory** | Thin | Missing Theme, Currency & Number/Date formats, Flag names, Widgets settings (mobile), Weekly reminder (mobile), F05/F08/F11/F16/F18/F19, CSV exports (Register, Plan, Report, YNAB), Full JSON backup/restore, Keyboard shortcuts (desktop—add `⌘K`/`Ctrl+K` to `desktop/src/SettingsPage.tsx:203-268`), Reset layout, Auto update, Privacy & your data, Send feedback. |
| **Learn catalog** | Nearly complete | Missing **Form tours** (`forms` in `crates/urbudget-core/src/guide/content.rs:17`: transaction, account, target), **First-month milestones** (`guide::journey::journey`), **Getting started** guide, and the new **Subcategories** and **Loan payoff** lessons shipping in Dec 17 (`2026-12-17-urbudget-implementation-plan.md:954`). |

## 4. Additional technical risks and improvements

### 4.1 14-language natural-language questions need an explicit architecture
Deterministic offline parsing of free-form questions (*"How much on groceries last month?"*, *"Did I pay rent?"*) across all 14 languages is much harder than English prefix matching:
- Arabic definite article `الـ` (`بقالة` vs. `البقالة`) and clitic prepositions (`بـ`/`لـ`).
- Grammatical case inflections in Russian, Polish and German (`продукты` vs. `на продуктах`), and Turkish agglutinative suffixes (`Market` → `Market'te`).
- Unspaced CJK (`先月の食費はいくら`), where *"Match every free-text word"* (section 4, line 97) has no whitespace word boundaries.
- UrBudget's localization workflow (`docs/LOCALIZATION.md`, `gemini-localization.md`) translates static UI strings, not grammar patterns.

**Change:**
- Anchor the core UX on **entity matching + structured chips + `Related` links** (which work deterministically in all 14 languages), backed by a small, explicitly versioned phrase/synonym catalog in `crates/urbudget-core/src/i18n/` with CI parity tests across all 14 languages.
- Document CJK substring extraction and Arabic `ال` / tashkeel / separator handling explicitly, and offer an optional non-sending **"Ask Assistant"** handoff when a phrasing is unsupported and the assistant is configured.

### 4.2 Whole-unit currencies (`NO_DECIMALS`) and Arabic separators
Per `docs/LOCALIZATION.md:44-48`, 16 currencies (`VND`, `JPY`, `KRW`, etc.) omit decimals on whole amounts (`25.000 ₫`) while storing integer hundredths (`2500000`). Parsing `25.000` in a dot-grouped VND budget as `25.00` would be a bug.

**Change:**
- Explicitly bind amount parsing to the budget's `currency` (`NO_DECIMALS`) and `numberFormat` (`decimal`, `group`), support `٬` (U+066C) and `−` (U+2212) alongside `٫`, and add a `NO_DECIMALS` currency and European comma-decimal (`1.250,00`) case to section 7.

### 4.3 Register dual-engine split, F07 parity and incoming split transfers
- **Two matchers in one screen:** Handing a Rust `ResolvedQuery` to **See all** while normal register filtering stays in TS (`desktop/src/search.ts`), Swift (`RegisterIndex.swift`) and Kotlin (`RegisterIndex.kt`) creates two matchers with different semantics inside the same screen. Specify how inline edits inside a **See all** view refresh asynchronously without flashing empty or jumping scroll position.
- **Mobile F07 Saved Views cannot represent most search queries:** `ios/UrBudget/Core/SavedViews.swift:78-84` and `android/app/src/main/java/app/urbudget/nativeapp/SavedViews.kt:59-71` store only flat scalar fields (`search`, `status`, `flag`, `category`, `minimum`, `maximum`)—no `split`, `inflow`/`outflow`, strict `>`/`<`, `Split amount` vs. `Receipt amount`, or `Payee is` vs. `Payee contains`. Either extend F07's schema or explicitly specify how mobile Save View explains unrepresentable search filters.
- **Incoming split-transfer rendering:** On desktop (`desktop/src/Register.tsx:125-130`), two incoming legs to Savings (`legs` in `search-sample.json`) currently render as two separate rows (`${t.id}:part:${i}`), whereas phones collapse them into one row. Achieving *"1 receipt with both legs accessible"* requires updating the register row model as well as search.

### 4.4 Help (`?`) entry point must preserve contextual page help and tours
Section 3 (line 80) proposes *"Help should open the same search with Learn selected."* Today Help opens contextual page guidance and the **current page's interactive tour**. Make sure the zero-query state of Search-in-Learn surfaces the active page's tour and contextual cards first so discoverability does not regress.

### 4.5 Explicit field allowlist inside Rust's `snapshot_draft`
Because `Store::snapshot_draft` retains `HIDDEN_FIELDS` (`t.extra["source"]`, raw YNAB blobs; `crates/urbudget-core/src/store.rs:58-87`), the Rust indexer must strictly **allowlist** indexed fields and never walk arbitrary `extra` JSON. Explicitly include `importedPayee` (visible in `types.ts:121`, useful when searching a raw bank descriptor renamed by a payee rule) and exclude `source`, `sourceExport`, `bankImportIds` and credentials. Ensure search error strings never echo raw query text into logs or toasts.

### 4.6 Typed `DestinationKey` registry with automated platform parity
Define one shared Rust `DestinationKey` enum covering every report view, Settings section/anchor, per-account/per-category setting route, Assistant/MCP, imports/bank connections, Budget library, Tracked loans, Form tours and quick actions—with an explicit platform-capability table (`bankTexts` Android-only; `widgets`/`weeklyReminder` mobile-only; `keyboardShortcuts`/`autoUpdate`/`resetLayout` desktop-only) enforced by unit tests on all three clients.

## How this was checked

- **Read the full target plan** (`docs/plans/2026-12-17-app-wide-search.md`, 219 lines), [`2026-12-17-search-review/README.md`](../plans/2026-12-17-search-review/README.md) (70 lines) and [`search-sample.json`](../plans/2026-12-17-search-review/search-sample.json).
- **Read the active December 17 release set** in `docs/plans/2026-12-17-implementation/`: `README.md`, `tracker.md`, `review-decisions.md`, `ui-references.md`, all eleven briefs (`01`–`10`), and `2026-12-17-urbudget-implementation-plan.md` (sections 1–11).
- **Verified all 46 links** in `2026-12-17-app-wide-search.md` against the working tree at `54f68f2a`.
- **Inspected `54f68f2a` code across Rust and all three clients:**
  - Rust core & services: `accounts.rs`, `subcategories.rs`, `spending.rs`, `reports.rs`, `occurrences.rs`, `loan_reads.rs`, `loan_records.rs`, `loan_timeline.rs`, `loan_charges.rs`, `payee_choice.rs`, `reimburse.rs`, `reconciled.rs`, `forecast_treatment.rs`, `format.rs`, `calendar.rs`, `engine.rs`, `domain.rs`, `ledger.rs`, `workflows.rs`, `investments.rs`, `widgets.rs`, `store.rs`, `guide/content.rs`, `guide/explain.rs`, `guide/journey.rs`, `i18n/mod.rs`, `runtime.rs`, `library_api.rs`.
  - Desktop: `App.tsx`, `Sidebar.tsx`, `SettingsPage.tsx`, `Reports.tsx`, `Register.tsx`, `search.ts`, `savedViews.ts`, `bridge.ts`, `privacy.ts`, `types.ts`, `uncategorized.ts`, `ui/DatePickers.tsx`.
  - iOS: `UrBudgetApp.swift`, `AppActions.swift`, `MoreView.swift`, `SettingsView.swift`, `SavedViews.swift`, `AmountPrivacy.swift`.
  - Android: `ui/App.kt`, `ui/MoreScreen.kt`, `SavedViews.kt`.
  - Localization: `docs/LOCALIZATION.md`.

— Gemini
