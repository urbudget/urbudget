# 07 · Review fixes: R1-01 to R1-04 (review area 1) and A3-8 (review area 3)

Requests 36 and 51. The findings are in `reviews/area1-financial.md` (R1-01 to R1-04) and
`reviews/area3-loans.md` (A3-8, line 70). All five have one cause: a planned loan's cash was
counted in places that don't follow the loan timeline. Each fix is in the engine. Each reviewer
test asserts the plan's figure and passes unchanged. The only edit to the reviewer's test files:
`part_paid` and `with_history` in `funding/tests.rs` are now `pub(super)`, so the new tests can
use them.

## 1. Branch and commits

Branch `worktree-agent-a81488a3de8d0506b`, worktree
`/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-a81488a3de8d0506b`.
Started at `92ea8336`, then merged the reviewers' commits `08fb2dad` (area 1) and `0732fa92`
(area 3).

| Commit | What |
| --- | --- |
| `a7c0359b` | Merge of `08fb2dad` (review area 1: report and four failing tests) |
| `e55ce022` | R1-01 to R1-04 in Rust, and five new tests |
| `816c3b2d` | Merge of `0732fa92` (review area 3: report and ten failing tests) |
| `d57e4a56` | A3-8 in Rust, and one new test |
| `4291eef0` | The Forecast-treatment reason "loan" on desktop, iOS and Android; inventory rows |
| `22ee3fd3` | `loan_projection` kept for tests only (the Forecast reads `loan_forecast`), removing a dead-code warning |
| (this report) | `reports/07-review-fixes.md` |

## 2. Findings: cause, fix and tests

### R1-01: a part-paid linked occurrence asked for its paid part again

- **Cause.** `schedules::UpcomingIndex` counts each occurrence of the plan's own schedule at its
  whole template (450). `funding::Loans::month` took off only what the occurrence still leaves
  (300). So the 150 already paid came back as "other scheduled", and the engine's
  `upcoming − available` check (Scheduled indicator, `needed`) compared the whole template with
  Available.
- **Fix** (`funding.rs`, `engine.rs`):
  - `Loans` now also indexes Ready plans with a live schedule of their own, whether or not they
    are linked to a category (`own`, `linked`; `LinkedSchedule` describes the template).
  - The new `Loans::adjust_upcoming` takes each occurrence's covered part back off `upcoming` in
    the template's category, before the engine uses it. Whole one-line transfers only, because
    only those post the residual.
  - `posts(occurrence, whole)` states what posting enters: nothing once covered, the residual of
    a one-line transfer, otherwise the template. `loan_writes::linked_occurrence` does the same.
  - `linked_open` uses `posts` for the months' occurrences, so "other scheduled" is the unrelated
    commitments once.
- **Effect.** After the 150 part payment, the row, Quick assign (limited or not), Reduce
  Overfunding, the reservations, the widgets, the Forecast and posting all take 300. The same
  holds for an ordinary category whose plan link was declined.
- **Tests:**
  - `review_area1::r1_01_…` passes.
  - New: `review_area1_fixes::every_reader_of_a_part_paid_occurrence_takes_the_same_residual`. It
    covers the agreement test asked for, for the 450 and 350 templates: row, Quick assign
    limited and not, Reduce Overfunding, reservations, widget bill, Forecast and posting.
  - New: `an_unlinked_plans_own_schedule_counts_its_residual_in_an_ordinary_category`.

### R1-02: the Forecast deducted the whole template of a part-paid occurrence

- **Cause.** `reports::forecast_for_accounts` pushed the template's legs for every occurrence
  (`times(leg, n)` for overdue ones). `loan_projection` then added only the plan's remainder
  beyond the occurrence's residual.
- **Fix:**
  - `funding::loan_forecast` (with `loan_projection` kept as its wrapper) returns, beside the
    planned payments, `posts`: what each linked occurrence enters, keyed by schedule and date.
  - The Forecast's schedule loop enters that amount (`entering`) and skips an occurrence that
    enters nothing.
  - An overdue run's Due now total is the sum of what each occurrence enters. When one is part
    paid it is not the template × n; an ordinary schedule keeps `times`, including its overflow
    error.
- **Tests:**
  - `review_area1::r1_02_…` passes.
  - New: `an_overdue_part_paid_occurrence_is_due_now_for_its_residual`. January alone gives Due
    now 300. With February also missed it gives 300 + 450 = 750, count 2, which matches
    `applySchedules`.

### R1-03: unrelated spending in a loan's category left the everyday estimate

- **Cause.** `ahead.rs` removed every outflow in a loan's category as loan history
  (`funding::loan_categories_and_schedules`).
- **Fix.**
  - `funding::planned_loans` replaces it, returning a `PlannedLoans` value:
    - `accounts`: every planned loan's account, paid off or not;
    - `schedules`: their own schedules;
    - `categories`: the categories of plans still owing, plus linked goals' categories.
  - `ahead::loan_payments` finds loan history by the payment, as Spending counts it:
    - a transfer to a planned loan, or a split's leg to it;
    - an interest or fee line split beside one (`loanCharge` with `source: "sibling"`);
    - same budget side and sign as `spending::Scope`; payment categories and investing are left
      out.
  - It totals these per history month and category. `history_loans` is their average.
  - A dated bill category's history is its spending less those payments, so nothing comes off
    twice.
- **Effect.** Fuel in Auto stays everyday spending.
- **Tests:**
  - `review_area1::r1_03_…` passes.
  - The existing `ahead::due_now::historical_loan_payments_leave_the_everyday_estimate_once` is
    unchanged and passes.

### R1-04: a declined link and the category's own target were two outflows

- **Which outflow stays.** The plan's planned payment is the one outflow.
  - Plan 8.6 says no target may duplicate a scheduled or planned outflow, so the target yields.
  - Plan 9.8 projects a plan whether or not it is linked.
  - Plan 9.1's "only Link target makes the plan drive it" is about funding. The category keeps
    its own target for funding and assigning. Only the Forecast leaves it out.
- **Fix** (`forecast_treatment.rs`, `ahead.rs`):
  - `forecast_treatment::Schedules` carries `planned: PlannedLoans`.
  - The new `Schedules::covers(category)` gives "schedule" (a repeating schedule) or "loan" (a
    planned loan still owing pays from the category).
  - A covered category's target becomes neither a bill nor everyday spending:
    - dated targets: the bill path in `ahead.rs`;
    - undated ones: `contribution`, now `suppressed: "loan"`.
  - `setForecastTreatment` refuses a new choice there with the existing message, as for a
    repeating schedule. Reset still works.
  - Once the loan is paid off, the target counts again.
- **Tests:**
  - `review_area1::r1_04_…` passes.
  - New: `an_undated_target_on_a_planned_loans_category_adds_nothing_while_the_loan_is_owed`.
    This is the reviewer's untested variant: suppressed "loan", contribution 0, choice refused,
    and the target counts again when the loan is paid off.
  - New: `a_paid_off_loans_payments_come_off_the_history_once_beside_its_categorys_bill`. The
    loan is paid off in the window, so the dated target is a bill again. The bill's history no
    longer holds the loan payments that come off as loan history: everyday 50, not 0.
- **Clients.** They map any reason other than "schedule" to the hidden-category text, so each
  now has its own line for "loan":
  - desktop `forecastTreatment.ts` (type union and `treatmentHelp`);
  - iOS `forecastTreatmentHelp` in `CategorySheet.swift`;
  - Android `forecastTreatmentHelp` and `forecast_treatment_dormant_loan` in the Brief 07 block.
  - Each has a test case, and the English is in `inventory/07.md`.
  - Released apps fall back to the hidden-category line. It is wrong in its reason but harmless.

### A3-8: a cross-month paired occurrence was asked for twice

- **Cause.** January 1 installments are paid by December 30 occurrences. December asked for the
  December 30 transfer as another schedule, and January asked again for the January 1 minimum
  it pays. That gave 1,050 for two 350 transfers.
  - On this branch, R1-01's first version had also widened `linked_open` to occurrences paired
    with later installments. That made January stop asking for the January 30 transfer, so the
    funded case read (0, 0).
- **Fix** (`funding.rs`, `Loans::month`):
  - `linked_open` again counts only occurrences of installments due by the month. An occurrence
    paired with a later installment stays with the month's other scheduled outflows, so the
    month whose cash it is asks for it.
  - In a later month (future months only), the part of that month's installment which an
    earlier pending occurrence pays goes to "held for earlier". The occurrence must be in the
    as-of month or later. The month holds it from what the earlier month leaves, rather than
    asking for it again.
  - The month's progress (`funded`) counts that holding.
- **Effect.** Seen on December 15: December 350, January 350, February 350. With December's
  350 assigned, January holds December's 350 for January 1 and asks 350 for January 30. The
  shared reservations list the same 350 in December and 350 in January, and no plan item.
- **Tests:**
  - `review_area3::a3_8_…` passes.
  - New: `a_cross_month_paired_occurrence_is_held_by_its_own_month`. It checks needed, required,
    other scheduled, held for earlier, held until and progress, plus the reservations.

## 3. Shared-file edits

| File (owner) | Hunk |
| --- | --- |
| `crates/urbudget-core/src/reports.rs` (08) | Forecast section only: `funding::loan_forecast` before the schedule loop; each occurrence enters `loan.posts` (new `entering` helper); the overdue tuple gains `whole`; Due now sums what the occurrences enter |
| `crates/urbudget-core/src/funding.rs`, `engine.rs`, `ahead.rs`, `forecast_treatment.rs` (07) | As in section 2 |
| `android/app/src/main/res/values/strings.xml` | One string in the Brief 07 block |

Not touched:
- `loan_views` and `loan_reads` (06);
- `sync_merge/` and the store (storage and sync integration);
- `workflows.rs` (03a). Quick assign and Reduce Overfunding read the row's corrected figures.

## 4. Tests run

| Suite | Command | Result |
| --- | --- | --- |
| Rust core, lib | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` from `crates/` | 967 passed, 10 failed, 2 ignored. The 10 failures are `i18n::tests::every_message…` (by design) and the nine review-3 tests owned elsewhere (section 5). Baseline at `a7c0359b`: 956 passed, 5 failed (the four R1 tests and i18n). Since then there are 16 more tests: the ten review-3 tests and the six new ones here. The four R1 tests and `a3_8` now pass. |
| Rust core, integration | same | bank_edit_atomicity 5, bank_files 6, bank_transfer_targets 8, faults 1, language 4, sms_analysis 30, sms_import 4: all passed; funding_performance 1 ignored (run below) |
| Rust services | same | lib 333, assistant_import_transfers 4, language 3, subcategory_proposals 2, sync_v2_library 7: all passed |
| QA invariant | part of the core lib run (`test_support::invariant`) | passed |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | clean |
| Desktop tests | `npx vitest run` | 1373 passed, 13 failed: `src/i18n/catalog.test.ts`, one per language (by design; the new key is one of the missing) |
| Android | `:app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 713 run, 712 passed, 1 failed: `StringResourcesTest.everyStringIsTranslated` (by design; `forecast_treatment_dormant_loan` is listed). `ForecastTreatmentTest` 3 passed |
| iOS | `xcodebuild … test` on my own simulator (iPhone 17, iOS 27.0, deleted afterwards) | 519 tests, 0 failures, including `FundingTests.testTheExplanationFollowsTheEngine` |
| QA performance, Tauri | `cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml --test performance -- --include-ignored --test-threads=1 --nocapture` | 3 passed (`generated_budgets_keep_the_accounting_invariant`, `labeled_budget_performance`, `synthetic_engine_and_report_performance` with its expected output hashes). `l11_fifty_thousand_transactions_with_loans` **failed once**, under a load average of about 720 from other sessions: Quick assign 3,026 ms over its 3,000 ms bound. Every operation was 10–18× QA's figures in that run, including the register edit (2,746 ms) and status tap, which this branch doesn't touch. Rerun with the base `92ea8336` built from the same tree, side by side at a load average of about 150: **both passed**, base and branch Quick assign 326 / 331 ms, worst loan read 106 / 112 ms, month navigation 62 / 60 ms, register edit 183 / 168 ms. |
| Funding timings, release | `cargo test --release -p urbudget-core --test funding_performance -- --ignored --nocapture`, base `92ea8336` and branch run at the same moment, 5 times | No difference beyond noise. Best of five, base / branch: calculate selected month 27.1 / 27.6 ms; next month 26.3 / 28.3; history 43.0 / 40.3; Forecast 6 months 100.2 / 102.3; Forecast 12 months 100.8 / 74.1; limited Quick assign preview 190.6 / 179.0. Each run's ratio swung between 0.64 and 1.97 with the machine's load, so these are a check for a gross regression, not a fine measurement. |

No client fixture encoded a wrong figure, so none was changed. The shared fixtures
`loan-funding-x14.json` and `forecast-due-now.json` are unchanged, and every test that reads them
passes in Rust, desktop, Android and iOS.

## 5. Left, and expected failures owned elsewhere

**Expected failures on this branch, owned elsewhere** (`loan_writes/tests/review_area3.rs`, from
`0732fa92`):
- 06: `a3_1_…`, `a3_1b_…`, `a3_2_…`, `a3_5_…`, `a3_6_…`, `a3_7_…`, `a3_9_…`.
- The new agent: `a3_3_…`, `a3_4_…`.

The translation coverage tests also fail by design: Rust `i18n::tests::every_message…`, desktop
`catalog.test.ts` × 13 and Android `StringResourcesTest`.

**Left, not fixed here:**

- **Payoff cap on a plan's own schedule** (with A3-9, 05). `loan_writes::linked_occurrence` caps
  what it posts at what is owed. Three readers don't:
  - the Forecast's `posts`;
  - the engine's `upcoming`;
  - the reservations.

  So a last occurrence larger than the balance is projected and reserved at its residual. Capping
  it needs the owed balance as of each future occurrence, which is what A3-9 asks of the
  timeline.
- **Templates that aren't one-line transfers** (several splits, or no transfer). Posting enters
  the whole template once anything is open, and `posts` says the same. `adjust_upcoming` leaves
  them alone, because their category share isn't one figure.
- **A template whose category isn't the plan's category.**
  - `adjust_upcoming` corrects `upcoming` in the template's category.
  - `linked_open` and the held-for-earlier rule apply only when the two match. Otherwise the plan
    asks in its own category and the template stays a commitment of the other category, as
    before.
- **An occurrence more than a month before its installment.** The months in between don't hold
  the earlier month's carry for it, the same as for any pending schedule from an earlier month.
- **Paid off, by saved rows.**
  - `planned_loans` treats a loan as still owing from all saved rows, future-dated ones included.
    A future-dated payoff therefore frees the category's target from today on.
  - Loan history counts payments to every planned loan, paid off or not (plan 9.8).
- **Payments not entered as transfers.** A loan payment entered as a plain expense, with no
  transfer to the loan account and no allocation, isn't recognised as loan history. It stays
  everyday spending. Plan 9.8 removes only identified loan spending.
- **Released clients** show the hidden-category line for the new reason "loan" until they update.
- **Tracker.** The tracker is the lead's, and this branch doesn't edit it.
