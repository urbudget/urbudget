# Review: Search UrBudget (app-wide search)

Review of [`2026-12-17-app-wide-search.md`](../plans/2026-12-17-app-wide-search.md), [`2026-12-17-search-review/`](../plans/2026-12-17-search-review/README.md) and the [Gemini review](2026-12-17-app-wide-search-review-gemini.md) · 17 December 2026 · Opus

Checked against `claude/release-2026-12-integration` at `54f68f2a`. Also checked against the release being implemented now: the [master plan](../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md), its briefs, `tracker.md` and `review-decisions.md`. Line numbers are `54f68f2a`'s, and paths are from the repository root. "Search plan line N" means a line of `2026-12-17-app-wide-search.md`, and "release §N" means a section of the master plan. Nothing was changed.

## Summary

**The design is sound on the hard parts, but it isn't ready to hand off.**
- It disagrees with the categories, accounts, loans and settings plan in ten places (section 2).
- Four of its statements about the code are false (section 3).
- It reaches about half of the app (section 4).

Ship it as the release after December, built on the December candidate. Three of its contracts should still be settled in December (section 1.1).

What holds:

- **The core rules are right.**
  - One typed query carries the exact match from search into the destination.
  - Totals come from the same Rust read as the destination, never from the top hits.
  - Focus is kept separate from bulk selection, and export scope is explicit.
  - Search stays offline and changes nothing.
- **The worked example checks out.** `engine::calculate` on [`search-sample.json`](../plans/2026-12-17-search-review/search-sample.json) gives Groceries 135.80 available. That's 200.00 − 20.00 − 54.20 + 10.00. December spending is 64.20 from `small:0`, `mixed:0` and `credit:0`. `Line::line_key()` produces exactly those keys (`crates/urbudget-core/src/spending.rs:167`).
- **Learn content exists as named.** All seven lessons the search plan names exist:
  - Three numbers on every category, `content.rs:179`
  - Adding what you spend, `:752`
  - Paying by card, `:427`
  - Paying more than is set aside, `:542`
  - Checking against your bank, `:704`
  - Several devices, `:835`
  - Bank texts, `:857`, Android only

  These are in `crates/urbudget-core/src/guide/content.rs`. The Reports tour is called "Tour of Reports" (`:938`).
- **The foundations exist.**
  - ⌘/Ctrl+K is unbound on all three clients.
  - Saved views are keyed by profile and budget on every client (`desktop/src/savedViews.ts:57`, `ios/UrBudget/Core/SavedViews.swift:3`, `android/app/src/main/java/app/urbudget/nativeapp/SavedViews.kt:18`).
  - Each client has masking helpers with exact twins: `money()`/`exactMoney`, `Money.format`/`exactMoney` and `Money.format`/`Money.exact`.
  - `loanSummary`, `occurrences::read` and `CalculationContext` are in place from brief 05's first wave.
- **Links resolve.** Every file the search plan links exists.

## 1. Fit with the release in progress

### 1.1 Say which release this is

The header says "one implementation and one coordinated release", but the search plan has none of what the December release requires of a feature:
- no brief
- no Request
- no tracker rows
- no check IDs
- no text inventory
- no Gemini step

It also touches files that already have a single integrator ([README](../plans/2026-12-17-implementation/README.md), shared-file ownership):

| Search needs to change | Integrator |
| --- | --- |
| App shells, `App.tsx`, `UrBudgetApp.swift`, `ui/App.kt`, guide sources | Lead |
| `Register.tsx`, `TransactionsScreen.kt`, `TransactionEditor.swift` | 03a |
| Report navigation, `TransactionsList.swift`, saved views | 08 |
| `commands.rs`, `runtime.rs`, Tauri registration, shared client models | 01 |
| Privacy helpers | 10 |

Wave 2 is running, and Gemini takes over all English at checkpoint 6. Adding search now would reopen most briefs.

**Change:**
- State that search ships in the release after December, built on the December candidate.
- Rewrite "Related release work" (search plan line 177) to match.
- Settle these three in December, because they decide whether search can stay consistent later:
  1. the register's free-text matching rules (2.9);
  2. the saved-view format and the meaning of `>` (2.6 and 2.7);
  3. one "needs a category" count (2.4).

### 1.2 Add a Request

`npm run requests -- list --view all --q search` and `--q find` return only Requests 28 and 3, which are unrelated. Add one with `--source us` when work starts, and name it in commits and PRs as `CLAUDE.md` requires.

### 1.3 Translation goes through Gemini

Search plan line 213 says to update translations. In this repository, Gemini is the only editor of final English and of all 13 translations ([gemini-localization.md](../plans/2026-12-17-implementation/gemini-localization.md)).

The curated questions ("where did my money go", "how do I…") are patterns, not interface strings. A one-to-one string translation can't carry them.

**Change:** Write the curated questions as data: per-language keywords with slots for a subject and a period, plus tests. Hand them to Gemini as their own inventory.

## 2. Conflicts with the release plan

### 2.1 Broken subcategory references count as plain

- **Search plan line 121:** "Invalid child references must not become plain lines."
- **Release §3.2** says the opposite: for stale data, "Use **No subcategory** for the real parent's spending."
- **The code agrees with the release.** 03a's resolver says "A reference that doesn't resolve counts as plain" (`crates/urbudget-core/src/subcategories.rs:309`), and `Selector::matches` treats an unresolved child as plain (`:335`).

**Change:** Follow the release. Count such lines under No subcategory, and mark them "Subcategory unavailable" the way the editors do.

### 2.2 A loan payment doesn't need a link to count

- **Search plan line 122:** "Only a transaction linked to the original occurrence establishes that it was entered."
- **Release §9.5:** "By default, apply unmarked money to outstanding minimums oldest first". An ordinary transfer pays January's installment with no link.

As written, "Did I pay the car loan?" would answer no when the loan screen shows the installment paid.

**Change:**
- Answer loan questions from `loanSummary` (`crates/urbudget-core/src/loan_reads.rs:234`). It is keyed by loan and original due date and covers:
  - part payments;
  - the voluntary extra that expires at month end;
  - "Only required amounts can be overdue" (release §9.9).
- Keep the link rule for ordinary bills only.

### 2.3 Read the effective target, and respect unknown funding

- **Search plan line 119** reuses "the current budget summary for available, target and needed amounts".
- **Release §9.4:** a category funded by a payoff plan stores `target: 0` with a `LOAN` goal.
- **Release §9.9** adds "a targeted check against using the raw amount for status or editability".

Read the raw amount and search says the loan's payment category has no target. Release §8.5 also adds an unknown funding state ("Needs January's money"), and it "never produces a fabricated shortfall".

**Change:**
- Name `CategorySummary.effectiveTarget` and its `removableSurplus`.
- Count a bill as underfunded only when its funding status is known and short.

### 2.4 One count for "needs a category", shared with the check-in

The weekly check-in already computes this in Rust, and all three clients can call it:
- `guide::journey::needs_category` (`crates/urbudget-core/src/guide/journey.rs:180`)
- `checkin` (`:225`), exposed as `guideCheckin` (`crates/urbudget-core/src/commands.rs:309`)

Search plan line 123 defines its own count and leaves out future-dated items. `needs_category` has no date filter, so search and the check-in would show different numbers for the same budget. Release §1 adds that No subcategory "never increments **Needs a category**".

**Change:**
- Use one predicate for both, decided in December (1.1).
- Build "What needs attention?" from `checkin`.
- Add the review items the release creates:
  - loan payments needing review, and missing-charge and repair reviews (`LoanRead.reviews`)
  - incomplete forecasts after a work limit (release §8.5)
  - saved views needing repair
  - unresolved import rows
  - sync recovery notes

  Release §9.8 already adds check-in actions for an unmet required amount, a payment needing review and a freed payment.

### 2.5 "Next 7 days" means two things

- **Search plan line 100:** today through today plus six.
- **F19, the phone widgets' short-bill window,** includes today plus seven. `bill_warnings` uses `day + days` (`crates/urbudget-core/src/widgets.rs:909`), and `the_warning_window_takes_its_last_day_and_not_the_next` pins it.

A bill due on day 7 would warn on the widget but be missing from search.

**Change:** Use the widget's definition, or change both.

### 2.6 Settle what `>` means before saved views ship

- **Search plan line 99:** typed `>` and `<` are strict.
- **Desktop register:** reads `>` as `>=` and `<` as `<=` (`desktop/src/search.ts:126`), and `search.test.tsx:50` asserts it.

Search accepts the desktop prefixes, so `amount:>72.40` would mean two things. After See all, the register's chip would contradict the search that produced it.

The search plan keeps the old meaning so as not to "reinterpret existing inclusive desktop chips or saved views". But saved views (F07) exist only on this branch. They landed in `ea3fb4d9` and `eb554c8c` and are not on `main`, so nobody has a saved view to protect.

**Change:** Decide the meaning of `>` once, for the register and search together, before F07's stored format ships.

### 2.7 Most searches can't be saved as views

F07 stores two different formats (release §8.3, `savedViews.ts`, `SavedViews.swift:78`, `SavedViews.kt:59`):
- desktop chip expressions;
- each phone's flat fields: search, status, flag, category, minimum, maximum.

Most search filters fit neither phone format: Payee is vs. contains, receipt vs. split amount, split payee, strict bounds, approval and inflow or outflow. Search plan line 165 then makes Save view unavailable or lossy for most searches.

**Change:**
- Either give F07 one shared stored query that search, the register and saved views all use, or list which filters can't be saved on each client.
- Resolve date phrases to F07's preset keys (`thisMonth`, `lastMonth`, and so on), not to fixed dates. A saved "Maple last month" should advance in January, not stay on November (release check X09).

### 2.8 Hide amounts: match like the register does

- **Search plan line 184** turns off amount matching while amounts are hidden.
- **All three registers** keep matching exact amounts while hidden: `Register.tsx:729` indexes `exactMoney(...)`, and both `RegisterIndex` files do the same. Release §8.7 asks for nothing more.

After See all, the register would show matches that search had hidden.

**Change:**
- Match what the person typed, and mask every figure shown.
- State brief 10's reveal rules:
  - a reveal covers one field or answer;
  - it remasks on close, backgrounding and a budget switch;
  - it "is never a global unlock".

### 2.9 Two matchers in one journey

Search gets a Rust matcher, but each register keeps its own text search. The [search review](../plans/2026-12-17-search-review/README.md) measured those disagreeing:
- "Market Maple" finds 0 on desktop and 3 on the phones;
- `cafe` finds "Café" only on iOS.

Desktop matches the typed text as one substring (`search.ts:84`). The phones match each word separately. Only iOS folds accents (`RegisterIndex.swift:80`).

Release §4.2 and §6 have 03a and 08 rewriting these indexes now. If they don't adopt search's rules, typing in the register after See all brings back the exact inconsistency the search review opens with.

**Change:** In December, give the register's own search the same normalization and every-word rule as search, ideally by calling the Rust matcher. Ship the shared test vectors with 03a/08.

### 2.10 Subcategories and accounts as results

**Subcategories.** Search plan line 121 covers closed accounts and hidden categories, but not these cases from release §3:
- archived subcategories: findable for history, labelled archived, never offered for a new entry;
- two subcategories with the same name from offline edits, shown with the release's suffixes in stable ID order;
- a category and a subcategory sharing a name, such as Coffee and Food & Drinks › Coffee;
- the No subcategory bucket;
- a subcategory filter chip with all, plain only or one child. F07 already stores this selector (`savedViews.ts:28`).

The sample budget is schema 2 with no subcategories. Add the release's A4 fixture.

**Accounts** (release §7):
- Label results Cash, Credit, Tracking or Closed, and use Close and Reopen for accounts, not archive.
- Offer loan screens only through the single loan-eligibility check (C06). An imported tracking card without terms is not a loan.
- A card and its payment category share a name and are renamed together (C05). Show them as one result with Related.
- Use on-budget membership (`Account::on_budget()`) for spending answers and the default account for "add expense" (B05).

## 3. Statements that are false

### 3.1 "Why was Maple put in Groceries?" can't be answered

No reason is saved with an entry:
- Release §8.1 keeps payee provenance in drafts only and discards it on a fresh form.
- `payee_choice` is a projection computed per revision, with no history (`crates/urbudget-core/src/payee_choice.rs:1`).
- The Android bank-text decision is applied, not stored.

Every answer would be "the reason was not recorded".

**Change:** Reframe the journey as "What would Maple get today, and why?" (saved default or recent history, from `payee_choice::Source`), shown beside the category actually saved. Persisting provenance would be new stored data under release §5.2.

### 3.2 There is no "supported read-only budget"

Search plan line 182 says one can offer inspection routes. In fact `Access` (`crates/urbudget-core/src/store.rs:400`) has a single read-only case, `update_required`.

**Change:** Remove the sentence, or define the state.

### 3.3 Reimbursements have no line links

Search plan line 124: "verify the original transaction and line links". In fact `reimburses` names the expense transaction only (`crates/urbudget-core/src/reimburse.rs:30`), so there is no line link to verify.

### 3.4 Ordinary bills are never flagged overdue

`occurrences::read` sets `overdue` only for loan installments (`crates/urbudget-core/src/occurrences.rs:197`). Ordinary missed occurrences are grouped into `arrears` by schedule.

**Change:** Take "overdue bills" from `arrears`, and specify what selecting a grouped entry opens.

### 3.5 Locations and labels

- **Store methods.** `working_copy` and `snapshot_draft` are methods on `Store` in `crates/urbudget-core/src/store.rs` (`:914`, `:928`). They are not runtime or bridge calls. `query_budget` is private to the runtime.
- **Desktop shortcuts.** `/` and ⌘F work only while the register grid has focus (`desktop/src/Register.tsx:1215`, `:1554`). ⌘B toggles the sidebar (`desktop/src/Sidebar.tsx:62`).
- **New strings.** "Filter glossary" doesn't exist; all three clients say "Search the glossary". "Search these transactions" exists only on iOS; desktop says "Search transactions". Both are new copy for the inventory.
- **Android register target.** `RegisterTarget` (`android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetScreen.kt:118`) has neither `only` nor `view`. It needs the query scope added.
- **The benchmark.** `desktop/src-tauri/tests/performance.rs` times the engine and reports, not register or search, and its fixture has 29 payees. Release §10 already asks for a 50,000-transaction register-search comparison, so share that fixture.

## 4. How far it reaches

The search plan covers purchases, categories, bills, Learn and a handful of settings. Checked against every page and setting on the three clients, as listed below.

| Area | What the plan never makes findable |
| --- | --- |
| Forecast | The report, the merged Forecast choice on targets (F11) and December's tracked-loan comparison (release §9.8) |
| Reports | 13 of about 15 views. It names Spending by category and Net worth over time only. |
| Budget actions | Quick assign with Only use available money (F08), Move money, Reduce overfunding, snooze, hide/show, new category or group |
| December features | Subcategory management, Set up payoff, Edit plan, Record payment, Record extra payment, the reconciled-entry switch (F05) |
| Settings | Hide amounts as a setting (F16); the check-in reminder (F18, phones, inside Learn); widget settings with Due within (F19, phones); theme, currency and formats, flag names, feedback |
| Assistant and imports | The assistant and its settings, "Use your budget in other AI apps" (desktop), Bank sync and Bank connections, Interactive Brokers, YNAB import |
| Data | Register, report and Plan CSV exports; full backup and restore; the budget library (switch, fresh start, practice, trash); devices and recovery code; delete account |

Destinations the plan names that are missing or different on a client:
- **Scheduled.** Desktop has no Scheduled page, only each register's Scheduled list (`desktop/src/SchedulesModal.tsx`).
- **Loan planner.** It was retired on desktop: `loans` now redirects to the first loan's register (`desktop/src/App.tsx:470`). On iOS it's a page More doesn't list. Target each loan's details and the tracked-loans overview from release §9.8.
- **Backup history.** Desktop has none (`desktop/src/bridge.ts:272`). On the phones it's in the budget library, not Settings.
- **Transfer.** Desktop has no transfer form. You pick a "Transfer: {account}" payee.
- **Settings sections.** Only desktop has section IDs to link to. The phones' settings are single scrolling lists. Android's assistant settings open only as a dialog inside the assistant.

The clients name some features differently, so search needs aliases:
- Move funds… / Move money
- Bank sync / Bank connections
- Import a bank file / Import bank file
- Start over from… / Make a fresh start

## 5. Improvements

- **Loan questions.** Release §9 names two questions every loan should answer: "When will I finish?" and "What do I need to do this month?" Make them curated questions answered by `loanSummary`, labelled as estimates. Show "Paid off" only after a confirmed payoff.
- **Folding gaps.** Line 102 covers case, spacing, Arabic vowel marks and Arabic-Indic digits. The supported languages also need:
  - Turkish dotted and dotless i (`ı`/`I`, `i`/`İ`);
  - German `ß` and `ss`;
  - Arabic alef forms, `ة`/`ه`, `ى`/`ي` and tatweel;
  - full-width digits and letters from Japanese and Chinese keyboards (`７２．４０`).

  No Unicode normalization crate is in the workspace yet, so this adds a dependency.
- **The index.** Every edit invalidates it, and the mobile path copies the whole budget first. Update it from each edit's patch, or keep it only while search is open. The Gemini review proposes the same split (its 1.6).
- **The day.** Put brief 05's `CalculationContext` in `SearchContext` instead of a separate local date, and refresh across local midnight (release §9.5).
- **Unsupported questions.** Offer "Ask the assistant" as an explicit handoff that fills in the question without sending it. Search still never calls the assistant on its own. The Gemini review suggests this too.

## 6. Against the Gemini review

**Confirmed at `54f68f2a`:**
- 1.1: `reports::Filter` accepts whole months only (`crates/urbudget-core/src/reports.rs:126`).
- 1.2: `details` matches a payee by exact string (`:118`).
- 1.3: desktop `read()` shares the save queue (`desktop/src/bridge.ts:97`).
- 1.4: the Rust language is one process-wide `AtomicU8` (`crates/urbudget-core/src/i18n/mod.rs:31`).
- 1.5: `occurrences::read` skips paused schedules (`:160`), and `LoanSchedule` arrears set `loan_account_id: None` (`:206`).
- 1.7: iOS shows `WelcomeView` instead of `MainTabs` when no budget is open (`ios/UrBudget/App/UrBudgetApp.swift:110`).

Its account, effective-target, loan-review and settings points in section 2 agree with 2.3, 2.4 and 2.10 above.

**Corrections:**
- **Gemini 2.3** says `explain` and `checkin` read `Local::now()`. They don't: `explain` takes a month (`crates/urbudget-core/src/guide/explain.rs:50`) and `checkin` takes `today` (`journey.rs:225`). The real gap is that neither takes a `CalculationContext`.
- **Gemini 2.4 would hide memo snippets while amounts are hidden.** That goes beyond release §8.7, which preserves the person's free text and only warns that it may contain amounts. Registers show memos while hidden. Keep search the same as the register.

**Not covered there:**
- release membership, the Request and the Gemini inventory (1.1–1.3);
- plain treatment of broken subcategory references (2.1);
- unlinked loan payments (2.2);
- the check-in's own count (2.4);
- the 7-day window (2.5);
- F07 being unshipped, which frees the `>` decision (2.6);
- register amount matching while hidden (2.8);
- the four false statements (3.1–3.4);
- the dead desktop routes (section 4);
- Turkish, German, Arabic letter and full-width folding (section 5).

## 7. Search plan changes by section

| Search plan section | Change |
| --- | --- |
| Header, 5 "Related release work" | Name the release after December; settle the three December contracts (1.1). Add the Request (1.2). |
| 2 Journeys | Reframe Categorization (3.1). Loans from `loanSummary`, with the two loan questions (2.2, 5). Add the missing areas and fix the dead routes (4). |
| 3 Interaction | Correct the shortcut facts and label names (3.5). Add aliases (4). |
| 4 Matching | One meaning for `>` (2.6). The widget's 7-day window (2.5). Folding for Turkish, German, Arabic letters and full width (5). Curated phrases as data for Gemini (1.3). |
| 4 Keep the numbers trustworthy | Plain for broken child references (2.1). `effectiveTarget` and unknown funding (2.3). Arrears for overdue (3.4). Transaction-level reimbursement links (3.3). One needs-a-category predicate (2.4). Account and subcategory cases (2.10). |
| 5 Implementation | `Store` locations (3.5). Patch-based index updates and `CalculationContext` (5). The register's matcher shared with 03a/08 (2.9). The saved-view format (2.7). |
| 6 Privacy | Match amounts like the register; brief 10's reveal scope (2.8). Drop the read-only sentence (3.2). |
| 7 Acceptance | Add the A4 fixture, a schema-3 sample, a day-7 bill, a paused and an overdue schedule, an unlinked loan payment, a Turkish name and a full-width amount. Share release §10's 50,000-transaction fixture (3.5). |

## How this was checked

- **Read directly:**
  - the search plan, the search review and its sample;
  - the Gemini review;
  - master plan sections 1–5 and 7–12;
  - briefs 03a, 05, 08 and 10, the README, the tracker and `review-decisions.md`.
- **Parallel checks:**
  - One pass checked every code reference and behavioral claim in the search plan.
  - Another inventoried every page, setting and action on the three clients and compared it with the search plan's journeys.
- **Confirmed myself:**
  - the subcategory resolver's plain rule;
  - the widget window and its test;
  - `needs_category` and `guideCheckin`;
  - `payee_choice`'s lack of saved provenance;
  - the register's exact-amount index;
  - the desktop `loans` redirect and backup bridge;
  - where the F07 commits sit;
  - the Gemini claims listed in section 6;
  - the Requests search, which is read-only.
- **Not run:** nothing was built or run, no Request was added, and no plan or code was changed.
