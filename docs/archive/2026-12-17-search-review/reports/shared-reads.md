# Shared reads and attention · report

Search UrBudget (Request 57) · Checkpoint 1, first step · check S04 · [Plan](../../../plans/2026-12-17-app-wide-search.md) · [Tracker](../../../plans/2026-12-17-search-review/tracker.md)

Branch `worktree-agent-a5614b1cb0736cedf`. The contract section was published first, in its own commit (`8e0b9d18`), so the search engine agent could build on it. Base `1d27db5b`, then `2ba87f1d` (merged in `6a08688b`) and `b929f446` (merged in `944dd7b3`), as the lead asked.

## Contracts published

All of it is in `crates/urbudget-core/src/attention.rs` (new module, owned by shared reads). Wire names are camelCase.

### Needs a category

`attention::needs_category(b, as_of_date) -> NeedsCategory` and the read `needsCategory` (`commands::read`, so phones reach it through `query_budget`; desktop through the Tauri command `needs_category`).

- **Params:** `{asOfDate}` (or `today`, or `context` with a day). A month-only context is refused.
- **Rule:** `ledger::needs_category(b, t, s)` on every split of every saved transaction dated on or before the as-of day. Templates (in `schedules`) are never read. Each transaction counts once.
- **Reply:**

  ```json
  {
    "asOfDate": "2026-12-17",
    "count": 1,
    "amount": 2000,
    "byAccount": {"checking": 1},
    "transactions": [
      {"transactionId": "small", "date": "2026-12-17", "accountId": "checking",
       "budgetAccountIds": ["checking"], "amount": 2000,
       "lines": [{"ordinal": 0, "lineKey": "small:0", "accountId": "checking", "amount": 2000}]}
    ]
  }
  ```

  `transactions` is newest first (stable within a day). `lineKey` is `"{transactionId}:{ordinal}"`, the same form as `spending::Line::line_key`, valid within one revision only. `accountId` on a line is the **budget-side** account whose money it spends (for money that left the budget into a tracking account, the on-budget peer). `byAccount` counts a transaction once per budget account it spends. `amount` values are positive magnitudes.

### What needs attention

`attention::attention(b, context, options, client, budget_id) -> Attention` and the read `attention` (`commands::read`; Tauri `attention`).

- **Params:** `{asOfDate | today | context, horizonDays?: 0..=366 (default 7), client?: ClientAttentionState, budgetId?: string}`.
- **Category groups** are of the as-of month (`CalculationContext::new(asOfMonth, asOfDate)`), not the viewed month. **Bill windows** run from the as-of day through `asOfDate + horizonDays` inclusive (the widgets' warning window: on 17 December with 7 days, the 24th is in and the 25th out).
- **Reply:**

  ```json
  {
    "asOfDate": "2026-12-17", "month": "2026-12", "through": "2026-12-24",
    "groups": [
      {"kind": "overspent", "availability": "complete", "count": 0, "destination": "budget.overspent", "members": []},
      {"kind": "needsCategory", "availability": "complete", "count": 1, "destination": "transactions.needsCategory",
       "members": [{"kind": "transaction", "transactionId": "small", "accountIds": ["checking"], "lineKeys": ["small:0"]}]}
    ],
    "complete": true,
    "allClear": false
  }
  ```

- **Groups never add up.** There is no total. `allClear` is true only when every group present is `complete` with `count: 0` and no client summary was rejected. A group whose source fails is `unavailable` with `count: null`, never empty.

| `kind` | Members | `count` | Destination key | Notes |
| --- | --- | --- | --- | --- |
| `overspent` | `category {categoryId, amount}` (amount overspent) | categories | `budget.overspent` | Visible, non-placeholder categories with Available below 0 in the as-of month |
| `underfunded` | `category {categoryId, amount, review?, incomplete?}` (amount needed) | categories with a need above 0 | `budget.underfunded` | `needed > 0` with Available at least 0. A linked loan goal with `effectiveTarget.review` or `incomplete` is listed with that mark and makes the group `partial` |
| `overdueBills` | `arrears {scheduleId?, loanAccountId?, categoryId?, count, earliest, latest, total, dueDates}` | schedules or loans with missed payments | `schedules.missed` | `occurrences::read` arrears, money out only, grouped by schedule (or loan). `partial` when the occurrence walk was incomplete |
| `needsCategory` | `transaction {transactionId, accountIds, lineKeys}` | transactions, each once | `transactions.needsCategory` | The `needsCategory` set above; `accountIds` are the budget-side accounts |
| `unapproved` | `transaction {transactionId, accountIds: [accountId], lineKeys: []}` | transactions | `transactions.unapproved` | `approved: false`, dated through the as-of day |
| `flagged` | `transaction {transactionId, accountIds, lineKeys}` | transactions | `transactions.flagged` | The sending side's `flag`, and each receiving leg's `transferSource.flag_color` (search plan 4.3). `lineKeys` name flagged receiving legs; none means the whole receipt |
| `loanRepairs` | `loan {loanAccountId, issue: record \| newerVersion \| timeline, repairs, reviews}` | loans | `loans.repairs` | Damaged or newer-version records, and planned loans whose timeline has repairs or reviews |
| `fundingReview` | `funding {key, dueDate, categoryId?, status: short \| unknown, shortfall?, arrears}` | bills | `bills.funding` | `funding::reserve` over the same occurrences: short beyond any optional extra, or unknown; money out only; a move between accounts only when it pays a loan. `arrears: true` marks a missed group (`key` names its earliest date). Unknown proves neither funding nor a shortfall |
| `incompleteForecast` | `forecast {reason, loanAccountId?}` | problems | `reports.forecast` | `occurrences` stop reasons, and each planned loan whose timeline can't be laid out |
| `syncReview`, `importReview`, `savedViewRepair`, `bankMessages` | none (the client keeps them) | the client's count | the client's key, or `sync.review`, `imports.review`, `savedViews.repair`, `bankMessages.pending` | Merged from `ClientAttentionState`; carry `handle` |

**Destination keys.** The names in the table are the ones the attention read emits. The engine agent registered them unchanged in search contract version 2 (`e4066515` on `worktree-agent-a8555946ba9ea83d5`): `budget.overspent`, `budget.underfunded`, `schedules.missed`, `loans.repairs`, `bills.funding`, `reports.forecast`, `sync.review`, `imports.review`, `savedViews.repair`, `bankMessages.pending` (Android only), with `transactions.needsCategory`, `transactions.unapproved` and `transactions.flagged` the register filters it already had. If the registry ever renames one, change the constant in `attention::destination` (one place) and this table.

**One type at integration.** `search::contract::ClientAttentionState` at `e4066515` reads and writes the same JSON as `attention::ClientAttentionState` (checked field by field: `profileId`, `budgetId`, `sourceRevision`, `asOf`, `groups`; each group `kind`, `availability`, optional `count` skipped when absent, `destination` defaulting to `""`, required `handle`; `deny_unknown_fields` on both levels; the same 13 kinds and 4 availabilities). The differences are names and rules: its `ClientAttentionGroup` and `AttentionKind` are this module's `ClientGroup` and `Kind`, and it has no `validate()`. The engine side should change: at integration `search::contract` re-exports this module's types (`pub use crate::attention::{Availability, ClientAttentionState, ClientGroup as ClientAttentionGroup, Kind as AttentionKind};`), as its adapter comment already plans, so the client-kinds-only, each-once, 16-group, 128-character and no-count-without-availability rules live in one `validate()` that both the attention read and `search_sources` call.

**`ClientAttentionState`** (request field `client`; `deny_unknown_fields`):

```json
{"profileId": "local", "budgetId": "b-123", "sourceRevision": "sync:42|views:1", "asOf": "2026-12-17T09:30:00Z",
 "groups": [{"kind": "bankMessages", "availability": "complete", "count": 3, "destination": "", "handle": "pending-sms"}]}
```

- Only the four client kinds, each at most once, at most 16 groups. `handle` and `destination` at most 128 characters. A count only with `complete` or `partial`.
- No raw messages, payees, amounts, conflict contents or saved predicates: the type has no field for them.
- `budgetId` in the request is the open budget's identity. A summary for another budget is left out and the reply says `clientMismatch: true` (and `allClear` is false). `unsupported` client groups are dropped. The reply echoes `clientRevision` so the client can discard a stale answer, and the client revalidates its `handle` before opening.

### Guide reads with an explicit context

- `guide::explain::explain(b, context, subject)`: explanations use the selected month (`context.viewMonth`) seen on the as-of day, through `engine::calculate_in`. The help agent's `explain_on(b, month, subject, today)` keeps its signature: with a day it calls `explain`, and without one it keeps month rules (`engine::calculate`), which its loan test relies on. `guideExplain` takes `month` and one of `today`, `asOfDate` or `context`. The Tauri `guide_explain` takes `month` and `asOfDate`. Without a day, both use the device's local day. All three apps already send `asOfDate` (help work).
- `guide::journey::checkin(b, today)`, `guide::journey::journey(b, today, ticks)` and `guide::tip(b, month, today, seen)` keep their signatures and build `CalculationContext::new(today's month or month, today)` for `engine::calculate_in`.
- `guide::journey::needs_category` is gone: the check-in, the toCategorize tip and every count use `attention::needs_category`.

## What was built

### Rust (shared)

- **Regressions first** (`b4e03ed0`, run at base `1d27db5b`, host Mac): `attention::tests::an_internal_split_transfer_needs_no_category_in_the_checkin` failed ("1 transaction needs a category." for the two-leg move). `…_is_not_waiting_for_a_category_in_the_first_month_guide` failed (the toCategorize tip on five copies of it). `a_split_card_payment_is_paid_to_the_card_in_how_it_adds_up` failed (no "Paid to Card" line). The guard `a_split_move_between_two_cards_is_not_a_payment` already passed at base. All four pass from `6a08688b` on.
- **Guide on an explicit context.** `guide.rs` (`tip`, `carried_overspending`), `guide/journey.rs` (`journey`, `first_month`, `checkin`) and `guide/explain.rs` call `engine::calculate_in` with `CalculationContext::new(month, today)`. Nothing in `guide/` reads the device clock through `engine::calculate`, except `explain_on` without a day, kept for the help agent. `journey::needs_category` is removed. `waiting_categories` uses `workflows::placeholder`, the rule Needs a category uses.
- **How it adds up.** `explain::paid` walks `ledger::transactions` (split legs expanded) with the engine's payment rule. It counts money into an on-budget card from an on-budget non-credit account, so split payments count and card-to-card moves don't.
- **One Needs-a-category read**: `attention::needs_category` (see Contracts). The check-in, the toCategorize tip, the widget snapshot (`widgets.rs`; `Sides::needs_category` removed), the assistant's next steps (services `assistant/mod.rs`, cached per budget stamp, month and day) and every client count use it.
- **What needs attention**: `attention::attention` (see Contracts). After `b929f446`, the incomplete-forecast group also names a planned loan whose timeline is incomplete, not only one that can't be built. When `funding::loan_forecast` stops short with no loan named, the group still lists a reason (`97e5a747`).
- **Shared fixture** `shared/fixtures/needs-category.json`: the engine's `needsCategory` answer for the seven measured cases and four more (a split with two lines needing one, a starting balance, a tracking-side split spending two accounts, newest first with a card). Rust checks the answer is still its own (`the_shared_fixture_is_the_engines_answer`). Regenerate with `URBUDGET_WRITE_FIXTURES=1`.

### Desktop

- Tauri commands `needs_category(patch, asOfDate)` and `attention(patch, asOfDate, params)`, registered in `invoke_handler`. `guide_explain` builds the context from `month` and `asOfDate` (or the local day).
- `bridge.ts`: `api.needsCategory`, `api.attention`. `needsCategory.ts`: wire types and `useNeedsCategory(budget)`. It reads again when transactions, accounts, categories or the day change, and is undefined until the first answer.
- Budget's notice (`BudgetPage.tsx`), the sidebar marks (`Sidebar.tsx`) and the check-in's Categorize return (`App.tsx`) read the set. `uncategorizedCounts` is gone, and its two counting tests moved to Rust (`it_counts_them_by_the_budget_account_they_spend`, `a_tracking_side_split_counts_once_for_every_account_it_spends_with_no_category`).
- The register's default filter from a count is `needsCategoryOn: day`: the Needs-a-category chip, dated through the day, entered only (`Filters.entered` hides upcoming entries). Searching the chip without a date still finds what's dated later or scheduled. The Budget month row's Uncategorized drill-down keeps `uncategorized: true` with the month's dates.
- The row label's rule (`uncategorizedTest`) now skips starting balances, as `ledger::needs_category` does.

### iPhone

- `Uncategorized.Counts(read:)` reads the engine's reply, and `Uncategorized.counts` is gone. `NeedsCategoryKeep.load(store)` reads `needsCategory` through `store.query` (Rust copy, `query_budget`) for the snapshot and day and keeps it. `BudgetModel.needsCategory` is optional: a list without the engine's answer shows no notice and never counts on its own. The instant paths (`BudgetView.model`, `AccountsModel.instant`) only build once the set is kept for the snapshot. Otherwise the page's load reads it.
- `AccountBadges(budget:needs:)` takes its marks from the set's `byAccount`. Approvals are still counted from the budget.
- `RegisterTarget.needsCategory(on:)` (the chip, through the day) is used by Budget's notice, the guide's Categorize (BudgetView, GuideJourney) and the widget link (`UrBudgetApp`). The month row keeps the plain chip.
- The row label's rule skips starting balances. The fixture is added to the test target in `project.yml`, and the project was regenerated with `xcodegen` (`project.pbxproj` committed).

### Android

- `Uncategorized.Counts.of(read)` reads the engine's reply, and `Uncategorized.counts` is gone. `BudgetViewModel.needsCategory(today)` reads `needsCategory` (`await`, the Rust copy) in the Budget page's load and the warm loads for the months either side. `BudgetModel.needsCategory` is nullable.
- `accountBadges(budget, needs)` takes the set's `byAccount`. Its private copy of the line rule is gone.
- `RegisterTarget.needsCategory(day)` (category `__none` through the day) is used by Budget's notice, the guide's Categorize and the widget link (`App.kt`).
- The row label's rule skips starting balances.

## Files changed that other agents own

| File | Owner | What changed |
| --- | --- | --- |
| `crates/urbudget-core/src/commands.rs` | loan write-boundary fixer | `needsCategory` and `attention` arms. The `guideExplain` arm builds a context (merge resolution kept the help agent's comment intent). |
| `crates/urbudget-core/src/guide/explain.rs` | help agent | `explain(b, context, subject)`. `explain_on` delegates to it with a day. The `paid` split-leg rule. The merge kept all loan explanations. |
| `crates/urbudget-core/src/guide/journey.rs`, `guide.rs` | help agent (content) | Context threading and the shared Needs-a-category count only. The loans step is untouched. |
| `crates/urbudget-core/src/widgets.rs` | widgets (not active) | `snapshot` reads `attention::needs_category`, and `Sides::needs_category` is removed. |
| `crates/urbudget-services/src/assistant/mod.rs` | assistant | Next steps count the shared set through the local day. |
| `desktop/src-tauri/src/lib.rs` | desktop | Two new commands. `guide_explain` takes a context. |
| `desktop/src/Register.tsx`, `RegisterToolbar.tsx` | search / register | `needsCategoryOn` filter and `Filters.entered`. |
| `desktop/src/App.tsx`, `BudgetPage.tsx`, `Sidebar.tsx`, `bridge.ts`, `uncategorized.ts` | desktop | Counts read the shared set. |
| `ios/UrBudget/Core/{Uncategorized,BudgetModel,AccountTypes}.swift`, `Screens/Budget/{BudgetView,GuideJourney}.swift`, `Screens/Accounts/AccountsView.swift`, `App/UrBudgetApp.swift`, `project.yml`, `UrBudget.xcodeproj` | iOS | As above. |
| `android/…/{Uncategorized,AccountTypes}.kt`, `ui/{BudgetModel,BudgetScreen,AccountsReports,App}.kt` | Android | As above. |

## Evidence per check

Environment for every run: host Mac (Apple M4 Pro, 48 GB, macOS 27.0.1), shared with other agents (load average around 550–600 during the runs). Synthetic data only. iOS ran on simulator `UrBudget-shared-reads` (iPhone 17, iOS 27.0, created for this work and deleted at the end). Android ran as JVM unit tests (no emulator or device). Final suites ran on `97e5a747`.

| Check | Input | Expected | Actual | Test | Command | Status |
| --- | --- | --- | --- | --- | --- | --- |
| Regression: split transfer in the check-in | `search-sample.json` with only `legs`, today 2026-12-17 | Categorize step done, "Everything has a category." | Was "1 transaction needs a category." at `1d27db5b`; now done | `attention::tests::an_internal_split_transfer_needs_no_category_in_the_checkin` | `cargo test -p urbudget-core --lib attention::` | Pass (failed at base) |
| Regression: split transfer in the first-month guide | Five copies of `legs`, earlier tips seen | Tip is not toCategorize | Was toCategorize ("5 transactions need a category…") at base; now not | `…an_internal_split_transfer_is_not_waiting_for_a_category_in_the_first_month_guide` | same | Pass (failed at base) |
| Regression: split card payment in How it adds up | Cash split: food −20.00, transfer to Card −30.00, October | "Paid to Card" −30.00, "Card purchases set aside" 0, lines sum to the total | Was no "Paid to" line at base; now −3000 and the lines sum | `…a_split_card_payment_is_paid_to_the_card_in_how_it_adds_up` | same | Pass (failed at base) |
| Guard: card-to-card split is not a payment | Split transfer Store card → Card −40.00 | No "Paid to" line | No "Paid to" line, at base and now | `…a_split_move_between_two_cards_is_not_a_payment` | same | Pass |
| S04 seven measured cases, Rust surfaces | README category count probe, 2026-12-17, template kept | 0, 0, 1, 1, 0, 1, 0 for the shared read, check-in, widget snapshot, attention group and `needsCategory` command | All agree, case by case | `…the_seven_measured_cases_count_the_same_everywhere` | same | Pass |
| S04 guide display threshold, separately | 5 then 4 uncategorized today, then a 5th dated tomorrow | toCategorize at 5, not at 4, not with the 5th tomorrow | As expected | `…the_guide_waits_for_five_before_it_says_so` | same | Pass |
| S04 IDs, lines, budget-side account | Tracking-account entry spending Checking; a 3-line split; missing subcategory; starting balance; two dates | `small` on savings spends `checking`; lines `small:0`/`small:2` once; subcategory and opening not counted; newest first; month-only refused | As expected | `…the_set_keeps_lines_and_the_budget_side_account` | same | Pass |
| A4 receipts | `shared/fixtures/subcategories.json` A4 at schema 3, `calculate_in` 2026-10-31 | Food activity −55.00, available 445.00, card reserve 45.00; needs a category 0 (shared read and widget); How it adds up totals 445.00 and 45.00 with lines summing | As expected | `…the_a4_receipts_need_no_category_and_their_explanations_match` | same | Pass |
| Shared fixture is the engine's answer | `shared/fixtures/needs-category.json`, 11 cases | Each `read` equals `commands::read(…, "needsCategory")` | Equal | `…the_shared_fixture_is_the_engines_answer` | same | Pass |
| Attention groups apart, never added | Search sample on 2026-12-17 | Separate groups with members; electricity due today short by 45.00 under funding, not overdue; `legs` flagged on Savings with both line keys; no total | As expected | `…the_sample_lists_each_group_apart_with_its_members` | same | Pass |
| Overdue grouped by schedule, inclusive window | Sample on the 20th; windows from the 9th and 10th | One arrears member for `electric` (17th); 10th + 7 days includes the 17th, 9th doesn't | As expected | `…overdue_bills_group_missed_payments_by_schedule_and_the_window_is_inclusive` | same | Pass |
| Missing evidence never makes an all-clear | Client groups unavailable, unsupported, another budget's; malformed summaries; unreadable schedules | No count without availability; mismatch flagged; invalid summaries refused; partial/unavailable bills; `allClear` false | As expected | `…client_groups_merge_typed_and_never_make_an_all_clear_from_partial_data`, `…a_source_that_fails_is_unavailable_not_empty` | same | Pass |
| Planned loan after the funding fixes | Car loan plan, nothing paid, seen 2027-02-05 | Missed January minimum is an overdue bill of the loan; Auto underfunded; no repairs; forecast complete; no all-clear | As expected | `…a_planned_loan_with_a_missed_minimum_shows_in_its_own_groups` | same | Pass |
| S04 desktop: line rule agrees with the set | The 11 fixture cases | Rows marked "Needs a category" are exactly `read`'s transactions and lines | Exact for all 11 | `uncategorized.test.ts › the engine's Needs-a-category set` (12 tests) | `npx vitest run` | Pass |
| S04 desktop: Budget notice | Engine answer count 2, amount 90.00 | "2 transactions need a category", the amount, Review opens `needsCategoryOn: today`; no notice before the answer | As expected | `BudgetPage.test.tsx › says how much spending needs a category, as the engine's one set counts it…`, `…says nothing needs a category until the engine has counted` | same | Pass |
| S04 desktop: register drill-down | Uncategorized today, one dated 2999, a schedule due today | Count's filter lists only today's; plain chip still finds later and scheduled | As expected | `Register.test.tsx › opens a Needs-a-category count on exactly what it counts…` | same | Pass |
| S04 desktop: sidebar marks | — | `byAccount` of the set | Wired (`Sidebar.tsx`); no dedicated test | — | — | Not covered by a test |
| S04 iPhone: seven cases through the engine | Seven cases built in Swift, `NativeCore.engine("needsCategory")` | 0, 0, 1, 1, 0, 1, 0; row label marks exactly the set; drill-down is the chip through the day; badge on Checking for the tracking case | As expected | `NeedsCategorySetTests.testTheSevenMeasuredCasesCountTheSameAsTheEngine` | `xcodebuild … test` | Pass |
| S04 iPhone: shared fixture | 11 fixture cases | Engine answer equals `read`; row label marks exactly its transactions and lines | As expected | `NeedsCategorySetTests.testTheRowLabelMarksExactlyTheEnginesSetInTheSharedCases`, `testAStartingBalanceNeverNeedsACategory` | same | Pass |
| iPhone: Budget list never counts itself | Model without an answer; with 7 | nil; 7 | As expected | `PageLoadingTests.testAMonthsListTakesTheCountItIsGiven` | same | Pass |
| S04 Android: shared fixture | 11 fixture cases | Counts read from `read`; row label marks exactly its transactions and lines; seven cases 0,0,1,1,0,1,0 | As expected | `UncategorizedTest.theRowLabelMarksExactlyTheEnginesSet`, `aCountOpensExactlyWhatItCounts` | `gradlew :app:testDebugUnitTest` | Pass |
| Android: badges from the set | Budget with nine transactions and the engine's set for it | Badges are the set's `byAccount`; row rule agrees with its IDs; none without an answer | As expected | `AccountTypesTest.badgesCountApprovalsAndSpendingThatNeedsACategory`, `badgesOfALightCopyAreThoseOfTheWholeOne` | same | Pass |
| S04 Search | — | Search's attention result uses these groups | Search isn't built on this branch (engine agent) | — | — | Not run |
| S04 refresh a local notice while opening it | — | — | Client attention UI is for the client agents | — | — | Not run |

**S04 status per client.** Rust (check-in, first-month guide, widget snapshot, `needsCategory`, attention): pass. Desktop: Budget, register and the line rule pass; sidebar wired but untested. iPhone: pass (engine-backed). Android: pass (fixture-backed; JVM tests have no engine, so the fixture carries the engine's answer). Search, and refreshing a notice while opening it, are still to run once the engine and client agents land them. S04 is not complete until then.

## Test counts

| Suite | Commit | Result | Wall time | Environment |
| --- | --- | --- | --- | --- |
| Rust core + services (`cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services`) | `97e5a747` | 1,432 passed, 3 failed, 3 ignored. Failures: `i18n::tests::every_message…` (expected; includes the new "Invalid attention summary."), and `loan_writes::tests::review_area3::a3_3_…` and `a3_4_…`, which arrived with `b929f446`. Those two are the loan write-boundary fixer's expected failures (07-review-fixes.md). | 3 min 16 s (cached deps) | host Mac |
| Rust core + services, before the `b929f446` merge | `87ddd264` | 1,402 passed, 1 failed (i18n, expected), 3 ignored | 1 min 23 s | host Mac |
| Desktop `tsc --noEmit` + `vitest run` | `97e5a747` | tsc clean; 1,397 passed, 13 failed (expected `catalog.test.ts` × 13), 118 files | 26 s | host Mac |
| Tauri `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | `97e5a747` | Clean apart from an existing warning: `StoreInstallStatus` is never constructed (`updates.rs`, from `0f2dd1f4`, not this work) | 14 s (the first check, at `f14dbc5e`, took 4 min 56 s) | host Mac |
| Android `:app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | `97e5a747` | 727 run, 1 failed (expected `StringResourcesTest.everyStringIsTranslated`) | 1 min 27 s | host Mac, JVM |
| Android, before the merge | `f14dbc5e` | 715 run, 1 failed (expected `StringResourcesTest`) | 6 min 15 s (with the Rust Android build) | host Mac, JVM |
| iOS `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination id=<own simulator> -derivedDataPath build/dd … test` | `97e5a747` | 528 passed, 0 failed (TEST SUCCEEDED) | 1 min 18 s (incremental build and run) | simulator iPhone 17, iOS 27.0, Xcode 27.1 |
| iOS, before the merge | `f14dbc5e` | 522 passed, 0 failed | 5 min 14 s (with build) | simulator iPhone 17, iOS 27.0 |

Desktop full vitest earlier (under heavier load) had App.test timeouts in different tests on each run (5 s limit). The final run had none.

## What's left, and defects found elsewhere

- **Plan 4.8, pairing a schedule's arrears with its loan** in `occurrences.rs`: not mine; left alone. Today a loan's linked schedule and its installments can each show a missed payment. The attention read lists the arrears groups the occurrence read gives (`schedules.missed`, keyed by `scheduleId` or the loan's `accountId`), so pairing there fixes it here too.
- **Client attention UI** (a "What needs attention?" view, sending `ClientAttentionState` with services' sync and import summaries, saved-view problems and Android's pending Bank messages count): for the client agents. The read, the Tauri command and the phone route (`query_budget` → `attention`) are ready.
- **`ClientAttentionState` at integration**: the engine agent's `search::contract` copy should re-export this module's type (see Contracts).
- **`guide/practice.rs` `tasks`** still calls `engine::calculate` (device month). It isn't in this brief. It reads the practice budget's own figures, so it is low risk, but it is the last guide read on the device clock.
- **The assistant's `find_transactions` uncategorized filter** (services `tools.rs`) is a search filter, not a count. It uses `ledger::needs_category` per line with no date bound, so it also finds future-dated entries, as the register's chip does.
- **`explain_on` without a day** keeps month rules (`engine::calculate`). It is used only by the help agent's month-rules test. Every app now sends a day.
- **Sidebar marks on the desktop** have no dedicated test. The hook they use is tested through Budget.

## Release notes draft

- **Needs a category** now consistently excludes future-dated entries and internal transfers in the sidebar, Budget, default register filter, weekly check-in, first-month guide and widgets. Counts may change. Future entries remain searchable.
