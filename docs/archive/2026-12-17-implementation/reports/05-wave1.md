# 05 · Scheduled bills and loan posting · wave 1 report

## 1. Branch and commits

Branch `worktree-agent-abb95a7bf829a70bf`, worktree `.claude/worktrees/agent-abb95a7bf829a70bf`, based on `claude/release-2026-12-integration` at `c133b5f9`. Nothing was pushed or merged.

| Commit | Summary |
| --- | --- |
| `ccc66ed9` | Calculation day, loan record contract and charge classifier (Request 36) |
| `9f4a12d9` | Future scheduling decided before loan charges; one charge classifier everywhere; installment timeline; Fresh Start `loanPeriods` (Request 36) |
| `e9b4d8bd` | Read-only occurrence list; `loanSummary`, `loanPlanPreview`, `loanPaymentPreview` reads (Requests 36, 43, 48, 49) |
| *(final commit, see the lead message)* | L04 gross-versus-split timeline test, text inventory and this report |

## 2. Delivered

Everything is shared Rust in `urbudget-core`. Desktop, iOS and Android get it through the existing command surface. No client screens changed (06 owns them).

**Works end to end, all platforms, through existing commands**
- **Future payments are scheduled before any charge posts.**
  - Paths fixed: `saveTransaction` (with or without `through`), `loanRecord` (new optional `through`), `applyLoanPayments` (new optional `through`), the desktop register (`upsert_transaction`, local day) and schedule entry.
  - A payment dated after today that `schedule_future` would move posts no loan charge. Its charge is added when it is entered.
  - Record payment for a later day now makes a one-time schedule straight away, as the register does.
  - Cleared, imported and already-entered future rows keep their old behavior.
- **Moved legacy charges count for the month their ID names.** `loan-interest:{accountId}:{YYYY-MM}` must match the row's own account prefix and a valid month. This applies to automatic interest, Record payment, Fresh Start history, future scheduling and YNAB repair. A row with only the `loanInterest` flag counts as a charge (so it is never scheduled as a payment) but covers no period.
- **One damaged loan no longer stops automatic interest for the others.** Each `loans[]` entry is read on its own. A damaged one is kept byte for byte, flagged for repair and skipped. A newer-version one is kept and blocks writing through `loan_records::writable`, once 01 wires it in.
- **Loans without a plan behave as before.** They keep their legacy IDs, metadata, memo and calendar-month rule, and the budget stays on schema 2. `loan_records::uses_new_records` stays false.

**Available to other briefs, not yet called by clients**
- **The record contract** (`loan_records.rs`):
  - typed shapes;
  - per-entry reading;
  - full validation with typed issue codes and severities;
  - `validate_write(before, after)` for 01's boundaries.
- **Charge IDs and classifier** (`loan_charges.rs`): all four contract vectors are verified.
- **Installment timeline** (`loan_timeline.rs`, section 9.5):
  - payment replay and allocation;
  - schedule pairing;
  - partial occurrences;
  - period charges;
  - projection, deadline solver with the minimum floor, and suggested payment.
- **Occurrence list** (`occurrences.rs`): bounded, read-only, with grouped arrears.
- **Three reads** through `commands::read`: `loanSummary`, `loanPlanPreview` and `loanPaymentPreview`.
- **Fresh Start history:**
  - `loanPeriods` added;
  - unknown keys, `bankImportIds` and `loanInterestMonths` carried through;
  - removed planned facts folded once;
  - legacy months recorded from the ID, not the posting date.

**Exact cents verified by tests**

| Case | Result |
| --- | --- |
| $12,000 at 6%, $350 minimum, first due 2027-01-20 | 38 payments to 2030-02-20, last $246.75, interest $1,196.75 |
| $450 accepted | 29 payments to 2029-05-20, last $311.47, interest $911.47 |
| Deadline 2028-12-20 | $531.85, 24 payments, last $531.82, interest $764.37 |
| Deadline 2035-12-20 | solver $144.07, floored to $350 |
| Two $450 February transfers, default | $11,220.00 owed; next suggestion $350 |
| Two $450 February transfers, explicit January match | $11,218.05 owed; February charge $58.05; next suggestion $450 |
| Planless engine, same transfers | one $60 charge under `loan-interest:car:2027-02`, $11,160.00 owed |
| Gross $450 versus confirmed $390 + $60 split | both $11,610 owed; the split has no second interest |
| Fixture A (X13) | occurrence covered 150 and remaining 200, separate 100 extra. After Jan 31: extra expired, 200 still scheduled. The residual under `scheduled:car-transfer:2027-01-18` settles it |
| Fixture B (X13) | one 300 occurrence (200 required + 100 scheduled extra). After Jan 31 the lender arrears are 200. A late 300 residual puts its last 100 to principal with a `lateScheduledExtra` review |
| Dec 30 schedule → Jan 1 due | paired by index; the Dec 31 unmarked payment goes to principal; no overdue label on the due date |
| Unmarked payment 7 days (Jan 25) or 2 days (Jan 30) before Feb 1 | `nextInstallment` review |
| Unmarked payment 8 days before (Jan 24) | principal, no review |
| Due day 31 | Jan 31, Feb 28, Mar 31, Apr 30 |
| Leap year | 2028-02-29 |
| Zero interest | 35 payments, last $100.00 |
| Two Fresh Starts | identical installment coverage, saved charges and amount owed |

**Decisions recorded**
- **The local day is the default "today"** for `apply_new_payments`, `record` and `upsert_transaction`. The desktop sends no `through`, so the decision there uses the local day; mobile and tests pass it explicitly.
- **`loanRecord` for a later day returns a budget with no ledger row** for that payment, only a one-time schedule. This matches the register. Clients that show a toast with the date are unaffected.
- **In wave 1 a loan with a saved plan gets no legacy charge for months from its `effectiveMonth`.** Planned charge generation is wave 2. No command can save a plan yet, so no existing budget is affected.
- **Legacy loan validation:**
  - Terms damage counts as `repair` severity: tolerated when it was already there.
  - New-format damage counts as `invalid`: refused when newly written.
  - A newer record version counts as `unsupported`: refuses any write.
  - A missing or payment-type category does not flag legacy terms. Today's posting ignores the category.
- **Estimates are not saved facts.** A planned period credited by a removed payment, with no saved charge, loses its estimate after a Fresh Start. Wave 2 saves charges with the payment, so this only affects wave-1 test data.
- **The 7-day check also covers payments shortly before the plan's first due date** (within 7 days), so a Dec 31 payment against Jan 1 is asked about, never applied.

## 3. Contracts published

**Modules** (all in `crates/urbudget-core/src/`)
- **`calendar.rs`**
  - `CalculationContext { viewMonth, asOfMonth, asOfDate }`, serde camelCase, with `deny_unknown_fields`, `new`, `month_only`, `local_today`, `validate`, `today`, `tomorrow`, `key`, `from_params`.
  - `ensure_current(ctx, device_today)`.
  - Helpers: `local_today`, `parse_date`, `month_of`, `is_leap_year`, `days_in_month`, `month_end`, `next_day`, `clamp_day`, `monthly_date`, `months_between`, `days_between`, `projection_date`.
  - The module docs say how 07 threads it through `calculate_at` and how 01 keys caches and approvals with `key()`.
- **`loan_records.rs`**
  - Shapes: `PayoffPlan`, `PlanMode`, `Allocation`, `AllocationKind`, `Charge`, `ChargeSource`, `ChargeComponent`, `Adjustment`, `AdjustmentKind`, `AdjustmentComponent`, `Period`, `PeriodOccurrence`, `PauseReason`, `LoanRecord`. Unknown keys stay in `extra`.
  - Wire keys: `keys::*`.
  - Readers: `parse_versioned`, `parse_list`, `Parsed`, `read_loans`, `loan_for`, `LoanEntry`, `LoanState` (ready, repair, unsupported), `header_allocations`, `split_allocations`, `header_charge`, `split_charge`, `leg_id`, `pause_reason`, `on_plan_calendar`.
  - Checks: `inspect` returns `Issue { code, severity, location, part, loanAccountId }`. Also `issues_for`, `writable`, `validate_write(before: Option<&Budget>, after)` and `uses_new_records` (01's schema-3 floor).
- **`loan_charges.rs`**
  - IDs: `charge_id(loan, due, component)` (`loan-charge:` + SHA-256 of `[1,loan,due,component]`), `legacy_id`, `legacy_month`.
  - Classification: `ynab_interest`, `classify` returns `ChargeFact { period: month | due | unknown, evidence: metadata | legacyId | ynabMarker | flagOnly, … }`, and `is_charge`.
  - `ChargeIndex`: `month_covered`, `component_charged`, `due_charged`, `legacy_month_charged`, `unknown`. It reads the ledger and Fresh Start history.
- **`loan_timeline.rs`**
  - `for_loan(b, loan, as_of)` and `build(b, record, plan, as_of)` return `Timeline`, with `installments`, `applied`, `reviews`, `balance`, `estimated_charges` and `incomplete`.
  - Timeline methods: `first_open`, `extra_live`, `owed`, `project(regular, lump)`, `estimate(lump)` and `suggested_payment`.
  - Supporting types: `Installment`, `Occurrence`, `Status`, `Review`, `Unavailable`, `Estimate`, `REVIEW_DAYS`, `paired_schedule_date` and `fold_removed`.
- **`occurrences.rs`**
  - `read(b, &CalculationContext, through)` returns `Occurrences { items, arrears, incomplete, reasons }`.
  - Item fields: key (`schedule` or `loan`, with due date), source (`schedule`, `loanSchedule`, `loanPlan`), category, signed amount, covered, remaining, scheduled, planned, required, status, overdue, linked, projection date.
  - Limits: `MAX_PER_SCHEDULE` 10,000 and `MAX_OCCURRENCES` 1,000,000.
- **`loan_reads.rs`**
  - `summary`, `plan_preview`, `payment_preview` return `LoanRead`.
  - `LoanRead` fields:
    - `basis`, `state`, `balance`, `owed`;
    - `estimate` or `unavailable`;
    - `firstOpen`, `suggestedPayment`;
    - `funded` and `remaining` (null for 07 to fill);
    - `current`, `projected`, `reviews`, `ids`, `payment`, `incomplete`, `previewKey`.
  - `preview_key` is `lp1:` + SHA-256 of the method, parameters, as-of day, loan record, the loan's rows, its linked schedule, its account and its Fresh Start history.

**Commands**
- `read` gains `loanSummary`, `loanPlanPreview` and `loanPaymentPreview`. Parameters:
  - `accountId`;
  - `asOfDate`, or a `context` object;
  - `scenario: {acceptedMonthly?, payoffBy?, lump?, firstDueDate?}`;
  - the plan record as `plan`;
  - `amount`, `date`, `from?`, `id?` and `match?` (a due date or `"principal"`).
- `apply`:
  - `loanRecord` and `applyLoanPayments` accept an optional `through`;
  - `saveTransaction` passes its `through` to the loan posting decision.

**Functions**
- `loans`:
  - `record_through`, `apply_new_payments_through`, `posts_legacy_interest`, `check_terms`;
  - `First`, `project_installments`, `payment_by_date_from`;
  - `interest` and `rate_at` are now `pub(crate)`.
- `schedules`: `becomes_schedule`, `schedule_future_one`.
- `workflows`: `upsert_transaction_through`.

**Error text.** No machine-code prefixes. There are six new English messages (see the inventory). Validation failures come back as the `t!` messages in `loan_records::message`.

## 4. Shared-file edits

- **`commands.rs` (01)**, four hunks:
  - the `saveTransaction` arm passes `through` to `upsert_transaction_through`;
  - the `loanRecord` and `applyLoanPayments` arms call `*_through` with an optional `through`;
  - three one-line read arms call `loan_reads`;
  - the methods test lists the three reads.
- **`fresh_start.rs` (01)**, three hunks:
  - `History` gains `loan_periods` (`loanPeriods`, skipped when empty) and a flattened `extra`;
  - `interest_was_charged` and `is_interest` delegate to `loan_charges`;
  - `prepare` records legacy months from the classifier and calls `loan_timeline::fold_removed`. It writes history when any field, unknown keys included, is non-empty.
- **`ynab.rs` (01)**, one hunk: `add_loan_interest` builds its charged-month set from `loan_charges::classify`.
- **`workflows.rs` (03a)**, two hunks: `upsert_transaction` wraps the new `upsert_transaction_through(budget, t, through)`, which passes `through` (or the local day) to `apply_new_payments_through`.
- **`lib.rs`**: one line each for `calendar`, `loan_charges`, `loan_reads`, `loan_records`, `loan_timeline` and `occurrences`.
- **Owned files changed:** `loans.rs` and `schedules.rs`. `schedule_future` now uses one shared `movable` predicate with the classifier.

## 5. Checks

The client, sync and write parts of every check are not in wave 1, so no check is complete. Each is `unexecuted` overall, with the parts that ran listed.

| Check | Status | Evidence |
| --- | --- | --- |
| L02 | unexecuted (partly run, passed) | **Passed:** `loan_timeline::tests::month_end_due_days_keep_their_day_and_zero_interest_amortizes_evenly` (Jan 31 → Feb 28 → Mar 31 → Apr 30, leap day, zero interest); `the_12000_table…` (smaller last payment, solver meets the last eligible date, minimum floor); `two_450_february_transfers…` (missed month, two due periods in one posting month); `calendar::tests::*`; existing dated-rate and non-amortizing tests in `loans.rs`. **Not run:** a statement charge before any payment, an early principal extra through the UI, whole and fractional money round-trips. |
| L03 | unexecuted (partly run, passed) | **Passed:** `two_450_february_transfers_by_default_and_with_an_explicit_january_match` ($11,220.00 / $11,218.05, suggestions $350 / $450); `loan_reads::tests::a_payment_preview_shows_both_february_allocations`. **Not run:** Jan 25 versus Jan 28 **Pay next installment**, reversed charge order, adoption, unlink, sync and YNAB repeats, and waive and restore. These need wave-2 writes and charge generation. |
| L04 | unexecuted (partly run, passed) | **Passed:** `a_gross_transfer_and_a_confirmed_principal_and_interest_split_leave_the_same_amount_owed` ($11,610 both ways, no second interest); `loan_records` split ownership and sum tests. **Not run:** category balances, statement clearing, split change review, backdated sync. |
| L07 | unexecuted (core validation passed) | **Passed:** `loan_records::tests::a_split_transfer_owns_its_allocation…` (reorder keeps links, header plus leg rejected, 450 = 390 + 60 linked, dangling, self and reused costs rejected); `a_whole_transfer_owns…` (both transfer sides). **Not run:** client editors, remap preview, undo (03a, 06). |
| L10 | unexecuted (damaged-terms part passed) | **Passed:** `loan_records::tests::one_damaged_legacy_loan…`; `loans::tests::one_damaged_loan_leaves_the_others_posting_interest`; `loan_timeline::tests::a_damaged_or_newer_plan_gives_a_reason…`. **Not run:** import retries, reversals, payoff, pause, close and reopen, category merge, shared links. |
| X08 | unexecuted | Only the split reorder validation in L07 ran. The rest belongs to 01 and 03a. |
| X13 | unexecuted (fixtures A and B passed as reads) | **Passed:** `partial_fixture_a…`, `partial_fixture_b…` (including the Jan 31 crossing and the canonical residual ID); `occurrences::tests::a_linked_partial_splits_scheduled_and_planned_cash…`. **Not run:** retry, import match, residual posting write, offline race. |
| X14 | unexecuted | Not exercised. The timeline supports the inputs, but the expected 600 / 600 / 700 totals were not tested. |
| X21 | unexecuted (planless part passed) | **Passed:** `loans::tests::a_future_payment_becomes_a_schedule_before_any_charge_is_posted`; `a_moved_legacy_charge_covers_the_month_its_id_names`; `loan_charges::tests::component_ids_match_the_contract_vectors`; `loan_timeline::tests::two_fresh_starts_keep_identical_due_and_charge_facts` (unknown keys, `bankImportIds`, `loanInterestMonths` and `loanPeriods` across two Fresh Starts); `todays_calendar_month_rule_still_applies_without_a_plan` (schema 2, legacy ID). **Not run:** adopt a plan, two components on one date, statement import in both orders, estimate deletion with a later partial. |
| X22 | unexecuted (core cases passed) | **Passed:** `a_december_30_occurrence_pays_a_january_1_installment_only_when_paired`; `an_unmarked_payment_seven_days_early_is_asked_about_and_eight_days_is_principal` (also Jan 18 for Jan 20); `loan_reads::tests::a_summary_is_read_only_and_keys_change_with_the_day…` (key changes across midnight, `ensure_current` refuses). **Not run:** applying the review to bank-file, SimpleFIN, IBKR and SMS imports (04), and client refresh on day rollover (06). |

## 6. Tests run

All Rust runs used `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`.

| Command (from `crates/` unless noted) | Result |
| --- | --- |
| `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | Core lib 712 passed, 1 failed, 2 ignored (baseline 675 + 38 new). Core integration 52 passed. Services lib 314 passed. Services integration 14 passed. |
| `cargo test --locked --no-fail-fast -p urbudget-android -p urbudget-ios` | 56 passed, 1 ignored. |
| `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` (from the worktree root) | Builds. Its one warning, `StoreInstallStatus` never constructed in `desktop/src-tauri/src/updates.rs`, was already there and is unrelated. |

The one failure is expected: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`. It lists exactly these six keys:
- "This budget has loan records from a newer version of UrBudget. Update the app before changing it."
- "The loans funded from {name} don't match the loans its target lists."
- "The transaction on {date} has invalid loan payment details."
- "The payoff plan for {name} is invalid."
- "Invalid loan payoff details."
- "The date changed. Refresh the preview before applying it."

No previously passing test fails.

## 7. UI references

None: wave 1 changed no screens. The text inventory is `docs/plans/2026-12-17-implementation/inventory/05.md`.

## 8. Outstanding work and dependencies

**Wave-2 writes, all to go through 01's edit envelope and `loan_records::validate_write`**

Each typed action is one revision-checked, undoable change:
1. `loanSavePlan`: terms, `payoffPlan`, the `LOAN` goal's exact sorted `loanAccountIds` and an optional linked schedule (`linkedScheduleId` + `firstScheduleDate`), in one action. Revalidate goal membership against the confirmed category.
2. `loanRecordPayment`: an allocated payment with a stable leg ID, with optional `match` (due date or `principalOnly`). It generates only the missing charge components (`charge_id`, `loanCharge`, `loanInterest: true`) for each newly credited period, on the balance before the transfer.
3. `loanAllocate` / `loanRematch`: add or change allocations on an existing transaction or leg, including the `nextInstallment` review answer (apply or principal).
4. `loanWaive` / `loanRestoreWaiver`: a `periodAdjustments` waiver (and opening credit) by loan, due date, component, amount and reason.
5. `loanRepairCharge`: assign a period to an unknown or overlapping charge, recognize a statement cost, correct or delete an estimate with a replacement or waiver.
6. `loanConfirmPayoff`, `loanPause` / `loanResume` with `loanPauseReason`.
7. `loanPostResidual`: enter the residual of a partial occurrence under `scheduled:{id}:{date}` with `scheduledAmount`, advancing `nextDate` once. `schedules::apply` must re-read coverage first and post only the residual.

**Other wave-2 work**
- **Planned charge generation**, including retries without duplicates and "a deletion without evidence suppresses regeneration until repaired".
- **Import coverage with 04:** statement fees, escrow, gross versus principal and the seven-day review for file, SimpleFIN, IBKR and SMS batches. The classifier is ready for both YNAB importers.
- **Merge units with 01:** call `loan_records::validate_write` at the command, patch, import, restore and merge boundaries, and use `uses_new_records` for the schema-3 floor. The deterministic repair list needs `inspect` plus timeline reviews at load and merge.
- **Funding with 07:** fill `funded` and `remaining` in `LoanRead`, and consume `occurrences::read` in Forecast and Quick assign. 07 also threads `CalculationContext` through `calculate_at`.
- **Widgets (09):** consume `occurrences::read` for bills.
- **Client screens (06):** plan editor, payment entry, reviews, repairs. Also the English for the typed `Unavailable` / `Review` / `Status` codes.
- **iOS `PlanningMath.swift` `paymentsWithoutInterest` (06):** it still counts any `loanInterest`-flagged row posted this month as this month's charge. It should use the core classifier: ID month, YNAB marker or metadata, never a flag alone.
- **Assistant `project_loan` (08):** `crates/urbudget-services/src/assistant/tools.rs` `project_loan` still projects from saved terms with `loans::project`. Route it through `loan_reads::summary` (and `plan_preview` for what-ifs) so it uses the same timeline. It was left unchanged here to keep the change contained.
- **X14 fixtures and the L02/L03 write cases** wait for the writes above.

## 9. Defects found

- **Fixed here:** `saveTransaction` and Record payment could post a legacy charge for a future payment that `schedule_future` then moved, leaving the charge behind (plan 9.6). The desktop register had the same problem through its 60-second `run_schedules` timer.
- **Fixed here:** `fresh_start::is_interest` and `prepare` keyed legacy charges on the posting month, so a moved charge counted for the wrong month and was recorded under it in `loanInterestMonths`.
- **Fixed here:** `fresh_start::History` dropped unknown keys on a second Fresh Start.
- **Fixed here:** one undeserializable or invalid `loans[]` entry made `apply_new_payments` fail for every loan, blocking every save of a new transaction.
- **Not fixed, iOS (06):** `paymentsWithoutInterest` uses the posting month plus the bare flag (see 8).
