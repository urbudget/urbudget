# Review area 1: financial calculations, accounting invariants and cross-feature totals

Independent review of the release work from baseline `a58384ea` to integration commit `c742a0d7`,
against the approved plan (`2026-12-17-urbudget-implementation-plan.md`). The reviewer did not write
this code. Findings name the plan rule they break and are proved by tests committed beside this file.

## Scope covered

**Plan and records read:** `agent-rules.md`; plan sections 1–4, 8 (8.1–8.8), 9 (9.1–9.9) and 11
(11.1 A1–A36 with "Accounting invariant" and "Invariants", 11.2 L01–L12, 11.3 X01–X23);
`tracker.md`; `review-decisions.md`; `reports/07-wave2.md`.

**Core read in full:** `funding.rs`, `funding/tests.rs`, `occurrences.rs`, `quick_assign.rs`,
`category_replace.rs`, `spending.rs`, `spending/breakdown.rs`, `test_support/invariant.rs`.

**Core read in part or as the release diff:** `engine.rs` (diff and `calculate_range_at`),
`schedules.rs` (`UpcomingIndex`, `apply`, `schedule_future*`), `reports.rs`
(`forecast_for_accounts`), `ahead.rs` (whole `ahead()` and its tests), `loan_timeline.rs`
(lines 40–560: occurrences, installments, crediting), `loan_writes.rs` (`record_payment`,
`payment_transaction`, `post_residual`), `forecast_treatment.rs` (lines 1–260), `workflows.rs`
(Underfunded and Reduce Overfunding), `reimburse.rs` (`divide`, `detail`, preview key),
`widgets.rs` (`owed`), `fresh_start.rs` (diff), `ledger.rs` (diff), `loan_records.rs` test helpers,
`test_support.rs`.

**Clients (money computed or decided on the client):** desktop `effectiveTarget.ts`,
`BudgetInspector.tsx` (`LinkedFunding`), `reports/Forecast.tsx` (diff), `QuickAssign.tsx` (diff);
iOS `Core/CategoryStatus.swift` (snooze and overfunded rules); Android `CategoryStatus.kt` (same),
`ReportMath.kt` (diff: `forecastPlan`, `forecastLine`, `forecastView`, `parseForecast`,
`overTimeMonthCategories`).

## Method

1. Read the plan rules for this area, then the engine code that owns each figure, then each client
   place that decides money itself.
2. Followed one money path end to end (a linked loan payment: `loanRecordPayment` with an
   occurrence → `loan_timeline` → `funding::Loans::month` / `reserve` → engine row → Quick assign →
   `occurrences::read` → widgets → `schedules::apply` → Forecast and the everyday estimate) and
   compared the figure each stage gives for the same day.
3. Wrote probes on the plan's own fixtures (`loan_records::tests::{plan, planned, transfer}`,
   the car loan of 12,000 at 6%, 350 minimum, 450 accepted; and
   `shared/fixtures/forecast-due-now.json`), then turned each confirmed defect into a test that
   asserts the plan's figure.
4. Ran `cargo test --locked -p urbudget-core -p urbudget-services --no-fail-fast` from `crates/`
   on `c742a0d7` plus the review tests. Core unit tests: 944 passed, 5 failed, 2 ignored. The 5
   failures are the 4 review tests (they are meant to fail) and
   `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`,
   which fails until the translations are done. Core integration tests: all passed (1 ignored,
   `funding_performance`). Services: 333 unit tests and every integration test passed.

All amounts below are in display units (450 = 45000 hundredths).

## Findings

| ID | Severity | Area | File:line | Scenario | Rule broken | Evidence | Suggested owner |
|---|---|---|---|---|---|---|---|
| R1-01 | major | Linked loan funding (category row, Quick assign, Reduce Overfunding) | `crates/urbudget-core/src/funding.rs:376-377` and `:426` (`other = upcoming - linked_open`); `crates/urbudget-core/src/engine.rs:427-428` and `:458`; `upcoming` from `crates/urbudget-core/src/schedules.rs:38` (`UpcomingIndex`, full template per occurrence) | Linked 450 schedule due Jan 20, 450 assigned in January. On Jan 10 the person records a 150 **Part payment** against that occurrence (`loanRecordPayment` with `occurrence`). Seen on Jan 12 the occurrence holds 300 and the category holds 300. The row says **150 needed**, `otherScheduled` 150, Available marked short of a scheduled payment; **Quick assign Underfunded assigns 150 more** (450 → 600); with 500 assigned, Reduce Overfunding offers 0 instead of 50. Same with a 350 template (needed 150, other 150, Scheduled). Meanwhile `funding::reservations` (and so the widgets) say the occurrence is funded with no shortfall. | 9.7 (combine matched scheduled amounts with the remainder; unrelated commitments once); 9.8 "After a $150 part payment, only $300 remains"; X05 ($300 still due); X06 (widget, reservations and effective target agree); L01 | `funding/tests.rs` `review_area1::r1_01_a_part_paid_linked_occurrence_asks_for_nothing_more_than_its_residual`: expected `(otherScheduled, needed, Scheduled, assigned after Quick assign, removable with 500) = (0, 0, false, 45000, Some(5000))`, actual `(15000, 15000, true, 60000, Some(0))`. Cause: the engine's `upcoming` counts the schedule's whole template (450), while `linked_open` subtracts only the occurrence's uncovered part (300), so the 150 already paid reappears as an "other" commitment, and `engine.rs:458` / `:427` compare the full template with Available again. | Brief 07 (funding) |
| R1-02 | major | Forecast (cash projection) | `crates/urbudget-core/src/reports.rs:578-583` (future occurrences push the template's full `legs`) and `:596-600` (overdue ones `times(leg, n)`); `funding::loan_projection` (`funding.rs:758ff`) then adds only the plan remainder beyond `o.amount - o.covered` | Same part payment. `applySchedules` posts only the residual on Jan 20 (300, `schedules.rs:426-428` via `loan_writes::linked_occurrence`), but the Forecast from Jan 12 deducts the whole 450 template on Jan 20; with a 350 template it deducts 350 + a planned 100 = 450. The projected balance is 150 too low for every partly paid occurrence (also when the occurrence is overdue: the template is multiplied by the count). | 9.8 "Count the pending scheduled amount next … After a $150 part payment, only $300 remains"; X05 "no … extra projected outflow"; X13 "Post 200 or 300"; L01 | `review_area1::r1_02_the_forecast_takes_only_the_residual_of_a_part_paid_linked_occurrence`: "300 remains of January's 450 (the schedule will post 30000); the Forecast takes 45000 + 0" → left 45000, right 30000. | Brief 07 (Forecast) |
| R1-03 | major | Forecast everyday estimate | `crates/urbudget-core/src/ahead.rs:295` (`history_loans` sums every outflow in each loan category) with `funding::loan_categories_and_schedules` (`funding.rs:822ff`) | Auto holds the car loan transfer (450 a month) and ordinary fuel (50 a month); phone 50. History: 550 a month. The estimate removes all of Auto as "historical loan spending", so everyday spending is 50 instead of 100: the Forecast is 50 a month too optimistic. | 9.8 "Remove identified historical loan spending … once … Preserve unrelated purchases in shared categories" | `review_area1::r1_03_unrelated_spending_in_a_loan_category_stays_in_the_everyday_estimate`: `history_spending` 55000 as expected; `everyday` left 5000, right 10000 (`covered` 50000). The test's three months are written as in the existing `ahead::due_now::historical_loan_payments_leave_the_everyday_estimate_once`, plus the fuel line. Identifying loan spending by the transfer to the loan account (or its allocations) instead of by category would keep the fuel. | Brief 07 (Forecast) |
| R1-04 | major | Forecast: a plan not linked to its category's target | `crates/urbudget-core/src/funding.rs:237-243` (`planned_subset` takes every plan) → `loan_projection`; `crates/urbudget-core/src/ahead.rs:254-287` (dated NEED target becomes a bill); `ahead.rs:291` and `:295` (history removed as bill category and as loan category) | The plan's link is declined (`fundFromCategory: false`; 9.1 "A category used on a transfer can remain manually funded. Only **Link target** makes the plan drive it"), so Auto keeps its own monthly 350 NEED target due on the 20th. The Forecast plans both the target's 350 bill and the plan's 450 payment on each 20th (800 out for one 450 payment), and removes Auto's history twice, dropping everyday spending from 50 to 0. | 8.6 "No target may duplicate a scheduled or planned outflow"; 9.8 (history removed "once") | `review_area1::r1_04_an_unlinked_plan_and_its_categorys_own_target_are_one_outflow_in_the_forecast`: Auto outflow on 2027-01-20 left 80000, right 45000 (the `everyday` assertion after it is not reached; the probe run showed `covered` 90000 and `everyday` 0 for the same budget). Not tested: an undated monthly target on the same category, which `forecast_treatment::contribution` would count as everyday spending beside the planned payment. | Brief 07 (Forecast) |

No critical findings. All four come from one theme: the engine counts a planned loan's cash in
more than one place, and the places disagree with the loan timeline, which every other reader
(occurrences, reservations, widgets, `applySchedules`) follows.

**About the tests:** they sit in `crates/urbudget-core/src/funding/tests.rs`, module
`review_area1`, and fail on `c742a0d7` by design. They assert the plan's figures. Fix the product
code to make them pass; don't merge them into `main` before the fixes, or the Rust suite goes red.

## Checked and found correct

- **Linked goal queue** (`funding::Loans::month`): January money held for January when February is
  seen from January; missed January needs 600 in February with 200 carried (8.5/X14); two loans
  sharing a category reserve 400 once in due order (L12); last installment capped at what is owed.
  Existing tests cover these and pass.
- **Reservations** (`funding::reserve`): funded, short and unknown with evidence; the 8.5
  example; loan and schedule items in one due-date queue; widgets' bills read the same reservations
  (`widgets::owed`), so B07/X17 agree with the engine.
- **`occurrences::read`** splits a linked occurrence's residual from the plan remainder correctly
  (the part payment leaves 300 or 200 + 100). This is the reference R1-01 and R1-02 disagree with.
- **`schedules::apply` / `loanPostResidual`** post only the residual under the canonical ID, keep the
  template unchanged and advance once (X13 single-device paths).
- **Quick assign**: linked staging (deficit at stage 0, minimums and scheduled amounts at stage 1,
  extras after the card loop with capacity recomputed), the day check on preview and apply, and
  `quick_assign::accept_day/restore_day`; L05/L06 examples pass.
- **Reduce Overfunding**: one removable-surplus function for preview and apply; 50 removable on a
  450 plan with 500 assigned, also while snoozed.
- **Snooze and overfunded rules on clients**: desktop `effectiveTarget.ts`, iOS
  `CategoryStatus.swift:122,128` and Android `CategoryStatus.kt:137,143` use the engine's
  `snoozed && unmetRequired == 0` and `removableSurplus > 0` identically; desktop `LinkedFunding`
  shows engine fields only.
- **Forecast clients**: desktop, Android (`forecastPlan`, `forecastLine`) and iOS read events,
  planned events and due-now items from the engine and add them; no client recomputes a due-now
  or loan amount. Due now counted once on the first future day (B02) holds in the engine.
- **Reimbursement detail** (`reimburse::divide`/`detail`): integer largest remainder, stable
  first-appearance ties, no division by zero, surplus to plain, prior linked returns deducted per
  group and floored at zero; category totals equal the unlabeled run (3.4 step 1). `divide` is
  only called with non-negative amounts and weights.
- **Spending and breakdown** (`spending.rs`, `spending/breakdown.rs`): one classification for the
  report, details and breakdown; tracking-account transfers seen from the budget side; card payment
  categories and investment moves kept out; refunds kept as negative lines; zero lines dropped
  from the breakdown only; CSV `decimal` handles negatives under one unit (−0.05) and protects
  formula prefixes. The A4/A9/A24 fixtures pass per the tracker.
- **Accounting invariant harness** (`test_support/invariant.rs`): strips only definition and
  child metadata, labels with valid/archived/crossed/unknown/malformed choices, fingerprints
  summaries, history, reports, details (without the child), Forecast, occurrences, Quick assign and
  loan reads; reimbursements compare outcomes without line-level details, as the plan allows.
- **Category replacement** (`category_replace.rs`): assignments merged per month, splits moved
  with labels only under Keep as a subcategory, loan goal moved with the union of loan IDs and
  `target: 0`, preview figures (available, Ready to Assign, overspending, reserved) and
  `sameAsPlain` computed on the two outcomes; the merge's change to overspending and reserve is
  shown in the preview, which A27 allows.
- **Forecast treatment (F11)**: linked loan goals, dated bills and balance goals keep their paths
  (`forecast_treatment::shape` returns none for them); weekly targets averaged over 52/12.
- **Fresh Start**: keeps subcategory definitions, loan periods, unknown history keys and the
  format floor across two Fresh Starts.

## Not checked

- `loan-records.md` and the wave reports other than `07-wave2.md` (03b, 08, 09, QA tooling,
  07 wave 1).
- Loan interest and charge math (`loan_timeline` charges, `loan_charges`, `loans.rs`), bank and SMS
  matching (`bank_import.rs`), `loan_reads.rs` payoff figures, and `calendar.rs` beyond its use in
  the funding tests.
- Sync merges of money records (`sync_merge/funding.rs`; X13's known failure is already assigned
  to storage integration).
- iOS `BudgetModel.swift` / `ReportModels.swift` and Android `BudgetModel.kt` line by line, and
  client target editors' F11 preview deltas; no client test suites were run (desktop, Android,
  iOS).
- The generated-budget invariant run in `desktop/src-tauri/tests/performance.rs`.
- Currency with no minor unit (JPY): amounts are hundredths in every currency, so largest-remainder
  splits can produce fractions of a yen; whether clients round those for display was not checked.
- Nothing was driven on a device, simulator, emulator, the browser pane or the desktop app.
