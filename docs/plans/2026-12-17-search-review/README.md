# Search review and test cases

17 December 2026 · [Revised product plan](../2026-12-17-app-wide-search.md) · [Synthetic budget](../../../shared/fixtures/search-sample.json)

**The most important change is to carry the exact match from search into the destination.** Today, the same words can yield different receipts across devices. Even a correct receipt ID can point to the wrong split, select a row for bulk editing or include unrelated lines in a CSV. Apply these checks to keywords, filters, questions and related links as part of the [single release checklist](../2026-12-17-app-wide-search.md#7-one-implementation-and-release).

## Second review

[Gemini's second review](../../reviews/2026-12-17-app-wide-search-review-2-gemini.md) and [Opus's revised review](../../reviews/2026-12-17-app-wide-search-revised-review-opus.md) used integration commit `2fe61bd9`. I checked their findings there and reviewed the payoff screens and [loan reads](../../../crates/urbudget-core/src/loan_views.rs) added by `ced7ade5`. The [updated plan](../2026-12-17-app-wide-search.md) supersedes earlier decisions where the evidence changed.

| Issue | Decision and reason | Release checks |
| --- | --- | --- |
| Needs a category | Both reviewers found competing rules. Use the ledger predicate through today and share the exact transaction and line IDs. The original sample reproduced a false positive. | S04 |
| Transfer rows | Count one receipt in search and leave desktop receiving rows independent. Clearing, bank matching and reconciliation depend on each leg's own state. | S01, S02 |
| Saved views | Keep list version 1 and put the typed query on each schema 2 view. A downgrade test exposed silent field loss if the older Swift decoder can partially read the new object. | S03 |
| Phone placement | Keep the outermost magnifier for muscle memory, including Android when overflow is present. Add a header to the More sheet. On compact Budget, move Assistant into ⋯. Use an inline filter bar on iPhone. A search tab would change navigation and leave pushed pages without a consistent control. | S06, S12 |
| Bills and loans | Use linked or no linked entry for ordinary bills. Use the funding read for shortages, the timeline for saved installments and separate projections for estimates. A loan without a plan has no verified monthly requirement. | S07–S10 |
| Reach and labels | Add Overview, map income to transaction entry, match “getting started” to Start here and expose only visible holding fields. Both iOS and Android offer Only available money for eligible single categories. The December brief keeps the existing single-category limit without adding a grouping screen. | S10, S11 |
| Privacy and focus | Keep typed bounds readable. Suppress memo excerpts while hidden and explain the register's behaviour. Retain a covered mobile session for up to one minute. On desktop cover only when hiding is on. Keep typing focus in the field during arrow navigation. | S12–S14 |
| Delivery | Build on the December candidate. Check the shared register changes first and ship once with the interface. Compare register typing on each device before and after integration. Extend the existing 50,000-row engine workload for search. | S01–S05, S15 |

### Category count probe

I ran an isolated Rust example against `2fe61bd9` with the [sample budget](../../../shared/fixtures/search-sample.json) and 17 December 2026 as today. The three columns are the existing [guide count](../../../crates/urbudget-core/src/guide/journey.rs), distinct receipts with any [ledger match](../../../crates/urbudget-core/src/ledger.rs) through today, and [widget snapshot](../../../crates/urbudget-core/src/widgets.rs) count. The middle column is the proposed expected result.

| Case | Guide | Ledger through today | Widget |
| --- | ---: | ---: | ---: |
| Original sample | 1 | 0 | 0 |
| Only the two-leg Checking → Savings transaction | 1 | 0 | 0 |
| Outflow from Checking recorded as a positive transfer on a tracking account | 0 | 1 | 1 |
| Placeholder named Uncategorized in Everyday | 0 | 1 | 1 |
| Expense missing a category tomorrow | 1 | 0 | 0 |
| Expense missing a category today | 1 | 1 | 1 |
| Expense deliberately assigned to Unassigned | 0 | 0 | 0 |

To reproduce the last five rows, start each with only transaction `small`, dated today and without its category. For the transfer, change Savings to tracking and record +20 there from Checking with both sides cleared. For the placeholder, restore the category and rename it Uncategorized. For tomorrow, change the date to the 18th. For deliberate Unassigned, use `ledger::set_category(split, None)`. Leave the schedule template in all cases.

**A4 cross-check.** The [subcategory fixture](../../../shared/fixtures/subcategories.json) starts at schema 2. On a disposable copy I added the A4 receipts, applied `format::raise_to_floor` and verified schema 3. Validation and `calculate_in` for 31 October 2026 returned −55.00 activity, 445.00 available and 45.00 reserved for the card, matching the [expected amounts](../../../shared/fixtures/subcategories-expected.json). This is fixture preparation. Opening search must never upgrade a budget.

### Saved view probe

I exercised the [Swift view type, loader and writer](../../../ios/UrBudget/Core/SavedViews.swift) from `2fe61bd9` with an in-memory substitute for preferences. In a list of two synthetic views, I renamed the first using the old writer and inspected the second. Its proposed `query` held a strict amount operator.

| Stored shape | What the older iOS code did |
| --- | --- |
| List version 2 | Hid both views and refused writes. |
| List version 1, view schema 2 with both the old `predicates` and a new `query` | Decoded the view, then dropped the unknown `query` on write. |
| List version 1, view schema 2 with just the new `query` in place of `predicates` | Listed both entries and preserved the unreadable object's original fields on write. |

This checks the older Swift serialization path only. Test the new readers, real device storage, desktop and Android with the same downgrade scenario during implementation.

## Review decisions

The [Gemini review](../../reviews/2026-12-17-app-wide-search-review-gemini.md) and [Opus review](../../reviews/2026-12-17-app-wide-search-review-opus.md) evaluated an earlier draft. The [revised plan](../2026-12-17-app-wide-search.md) keeps all three clients in one delivery. The table records design decisions. The measurements below describe the existing app.

| Finding | Decision in the revised plan |
| --- | --- |
| Reachability and navigation | [Section 3](../2026-12-17-app-wide-search.md#3-where-to-find-search) fixes the launcher's location and tests for one action to start typing. Host it above the budget and Welcome screens. Give viewers their own entry when they cover it. Preserve Help, tours and local filters. |
| Gemini flagged month-only reports, queued reads, language races and schedule gaps | Keep day boundaries on the exact spending contributions. Separate query reads from saves, capture language per request and refresh affected records. Distinguish paused templates, active occurrences, grouped arrears and outstanding loan requirements. |
| Opus checked claims against the December contracts | Use the current suggestion alongside the category actually saved. Respect transaction-level reimbursement links and unmarked loan payments. Both guide reads can reach the device clock indirectly through `engine::calculate`. Pass the same date context into `calculate_in`. The second review corrected the original choice of category predicate. |
| Both identified different filter semantics and gaps in saved views | Use the same Rust matcher, one versioned local predicate format and a typed route registry. New strict bounds exclude equality on all clients. Preserve existing stored inclusive comparisons. Exact payee identity stays distinct from discovery text. |
| The reviews differed on hidden amounts and snippets | Keep amount matching consistent with the register. Mask generated values and use a generic memo match label in search previews. Leave the original personal text intact. Limit each reveal to one field or answer. |
| Release dependencies | Propose one search release following December. Use the integrated December contracts and test the localized phrase catalog with every client. |

## What the current clients actually do

The sample has five transactions, including a split purchase, a refund and a transfer with two legs into Savings. The register tests below use the unmodified matching code. They describe the existing local search. The last column sets the proposed behavior for new searches and the shared register matcher. Existing views use the shared rules for unquoted text while preserving inclusive bounds and explicit structured filters.

| Test | Desktop | iOS logic | Android logic | Expected in app-wide search |
| --- | --- | --- | --- | --- |
| Groceries filter plus `soap` | 1 receipt | 1 | 1 | **0**. Soap belongs to Household. |
| `Market Maple` | 0 | 3 | 3 | **3**. Require both words in any order. |
| `Elm counter` | 0 | 1 | 1 | **1**. Focus the Household split's own payee. |
| `Checking` as plain text | 0 | 5 | 5 | **5** transaction matches and a separate account result |
| `cafe` for Café | 0 | 1 | 0 | **1**. Rank the original spelling higher if present. |
| `بقالة` for a memo with Arabic vowel marks | 0 | 0 | 0 | **1**. Preserve the original memo for display. |
| `72.40` | 1 | 1 | 1 | **1** receipt, two contributing lines |
| `٧٢٫٤٠` | No amount parsed | 0 | 0 | **1** after digit and decimal normalization |
| `apples` | 1 | 1 | 1 | **1**. Highlight the grocery line only. |
| Open Savings for the two incoming legs | Two rows of 20 and 30 | One movement of 50 | One movement of 50 | **1** receipt with both legs accessible and 50 as the account total. Keep the two receiving rows on desktop. |

**A second transfer problem.** On both phones, searching Savings for `Reserve` missed the second incoming memo. Filtering Savings for blue and uncleared returned the transfer even though its blue leg was cleared and its red leg was uncleared. A side's net amount can be summed. Its statuses, flags and memos must stay attached to their own legs.

**Three existing shortcuts need special handling.**

- Desktop's initial payee filter for Maple Market also returned Maple Market Express. Choosing a specific payee should return just the two exact receipts. Its current amount parser converts `>72.40` to an inclusive lower bound. Keep stored inclusive filters inclusive. New `>` input should be strict everywhere.
- Desktop's `focus` selected the receipt. The user could immediately act on that selection. Add a distinct focus-only route. On iOS an empty `only` set returned all five receipts. Carry an explicit empty scope. On Android `openRegister` currently passes account, category, date range and text, so it also needs the new query.
- Exporting just receipt `mixed` through Rust's register exporter produced **two** data rows, including soap. A Spending visit filtered to Groceries returned only `mixed:0` from that receipt. Label whole-receipt export clearly and keep line export tied to a verified contribution set.

The relevant code is in the [desktop register](../../../desktop/src/Register.tsx), [desktop parser](../../../desktop/src/search.ts), [Swift register index](../../../ios/UrBudget/Core/RegisterIndex.swift), [Kotlin register index](../../../android/app/src/main/java/app/urbudget/nativeapp/RegisterIndex.kt), [Android account amounts](../../../android/app/src/main/java/app/urbudget/nativeapp/RegisterDisplay.kt), [Android navigation](../../../android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt), [register CSV](../../../crates/urbudget-core/src/ynab.rs) and [Spending visitor](../../../crates/urbudget-core/src/spending.rs).

## Checks against Rust

Use the sample as a frozen snapshot on **17 December 2026**, with December shown and before automatic schedule entry. Amounts in the JSON are integer hundredths. The following checks passed in a temporary Rust integration test. The 17–23 December probe used explicit dates. Test the widget-aligned preset separately through the 24th inclusive.

| Read | Verified result |
| --- | --- |
| Budget validation and calculation | Groceries has 200 assigned, −64.20 activity and 135.80 available. The guide's category explanation also totals 135.80. |
| December Spending with category `food` | Three saved transactions. The lines are `small:0` at +20.00, `mixed:0` at +54.20 and `credit:0` at −10.00, for net spending of 64.20. |
| Occurrences from 17 through 23 December | One open electricity payment of 45.00 due on the 17th, projected on the 18th. It is due today and is not overdue. The reads leave the budget unchanged. |
| Learn on 3 platforms × 14 languages | Desktop and iOS each have 29 lessons and 85 cards. Android has 30 and 87, including Bank texts. Each has 4 tracks, 27 glossary terms, 3 page tours, 3 form tours and 10 practice tasks. |

For all 42 [Learn catalogs](../../../crates/urbudget-core/src/guide/content.rs), the probe checked unique lesson and term IDs within each kind, nonempty lesson titles, links from terms to lessons, lesson links to tasks and tours, and the Android restriction on `texts`. Use a key that includes the kind. For example, `unassigned` names both a term and a lesson. These checks do not evaluate translation quality or a person's ability to find content.

## Research that changed the design

| Evidence | Decision for UrBudget |
| --- | --- |
| [Monzo's unified search](https://monzo.com/help/app-help/unified-search-changes-web) combines multiple entry points, transaction filters, payees and spelling tolerance. | Offer the same search from navigation and Help. Suggest a corrected name explicitly and keep the literal results available. |
| [Actual's command palette](https://actualbudget.org/docs/getting-started/tips-tricks/) reaches pages and accounts. Its [transaction filters](https://actualbudget.org/docs/transactions/filters/) support named filters and inclusive ranges. | Offer quick navigation alongside a route into the full register. Surface existing saved views by name and reuse their own date rules and repair flow. |
| [YNAB's search guide](https://support.ynab.com/en_us/searching-transactions-a-guide-r1gxyQryj) describes combining filters, identifying splits and finding inflows or outflows. It also documents punctuation and spacing pitfalls. | Add Split, Inflow and Outflow as tappable choices. Test names like `Market: West` and `Bus, Rail` as literals. No one needs to rename data to find it. |
| [Apple's search field guidance](https://developer.apple.com/design/human-interface-guidelines/search-fields) recommends starting broadly, then narrowing by scope and tokens. | Default to All. Make a recognized date, payee or amount a removable choice. Preserve the five existing tabs. |
| [Android's Compose search guidance](https://developer.android.com/develop/ui/compose/components/search-bar?hl=en) covers expanded results and TalkBack traversal. [Compose state lifetimes](https://developer.android.com/develop/ui/compose/state-lifespans) distinguish in-memory state from saved state. | Test the reading order of the field, filters, results and related links. Avoid saving private search terms in the state bundle. |
| W3C's [listbox guidance](https://www.w3.org/WAI/ARIA/apg/patterns/listbox/) explains why interactive controls inside options are inaccessible. Its [modal pattern](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) describes focus and dismissal. | Use a modal with a labelled combobox and a result grid. Keep focus in the field while navigating, with Related in a separate cell. Restore focus on close. |

## Performance observations and limits

These are local diagnostics of the **existing register**. They cannot predict the speed of the proposed feature. The same Mac ran an optimized Swift executable, Kotlin on JDK 21 and a desktop component test in Vitest with jsdom. Swift and Kotlin measured index construction and matching. Desktop measured initial register render and changes to the search input including React work. None measured device frame presentation. Compare each path only to a future run of that same path.

| Path | One initial run | Warm query p95 across the three cases |
| --- | ---: | ---: |
| Swift index | 293 ms | 73–88 ms |
| Kotlin index | 311 ms | 26–28 ms |
| Desktop component | 438 ms | 17–65 ms |

To reproduce the workload, cycle the sample's five transactions to 50,000 rows, assigning fresh IDs from `r0` to `r49999`. Parse the JSON before timing. Query `Market Maple`, `apples` and `xyz-no-hit` 23 times each, discard the first three and take the 19th sorted value of each remaining 20. On desktop change the input to `prepare` before timing each query. These repeated names and dates exercise broad matches, not realistic vocabulary diversity. Add unique names, long memos, mixed scripts and many splits for device benchmarks. Measure peak memory with the existing register open before keeping a second index resident.

**First review scope.** The original probes used isolated source snapshots from `4fb86624` and the subsequent saved-views and Spending integration at `1f7d5128`. Rust and desktop checks were repeated on the latter. The native index sources used by the probes were unchanged between them. The five existing desktop suites for search, Register, Learn, report return and saved views passed 98 tests. Temporary harnesses exercised the desktop register, Swift and Kotlin index code and Rust reads. Stand-ins for an unused Swift language bridge and Kotlin error resources would have stopped the probes if invoked. No app UI was driven on a phone, emulator or simulator. The proposed search, screen reader behavior, production memory use and end-to-end latency remain untested.
