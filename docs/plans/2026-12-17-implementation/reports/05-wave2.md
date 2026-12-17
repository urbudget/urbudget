# 05 · Loan writes and posting · wave 2 report

## 1. Branch and commits

Branch `worktree-agent-ae884c0ba553ddbf1`, worktree `.claude/worktrees/agent-ae884c0ba553ddbf1`, based on the integration commit `1f7d5128`. Nothing was pushed or merged.

| Commit | Summary |
| --- | --- |
| `433817db` | Typed loan writes, planned charges and loan effects of account changes (Request 36; schedules for Requests 46 and 48) |
| *(final commit, see the lead message)* | This report, the text inventory and one doc-comment fix |

## 2. Delivered

Everything is shared Rust in `urbudget-core`. Clients get it through `commands::apply` and `commands::read`. No client screens changed (06 owns them).

**Twelve typed loan writes** (`crates/urbudget-core/src/loan_writes.rs`)
- Each is one method in `commands::changes_budget`, so it runs inside 01's edit boundary: revision check, undo, `subcategories::settle` and `domain::validate`.
- Each ends with `loan_records::validate_write(Some(before), after)`. A damaged plan or terms refuses the write with "The payoff plan for {name} is invalid."; a newer record version refuses every write.
- Every write is idempotent on retry: the same request again changes nothing, and a different request under a used ID is refused.
- Methods: `loanSavePlan`, `loanRecordPayment`, `loanAllocate`, `loanRematch`, `loanWaive`, `loanRestoreWaiver`, `loanRepairCharge`, `loanConfirmPayoff`, `loanPause`, `loanResume`, `loanPostResidual`, plus `loanReshapePayment`. The last one is the L07 gross↔split change, which the brief lists under L07 but not by name.

**Planned charge generation**
- When a saved payment first credits an installment of a planned loan, the missing components are added as their own rows under the contract IDs (`loan_charges::charge_id`), dated on the payment.
  - Interest is worked out on the balance owed just before that payment, at the rate on the due date.
  - When `monthlyEscrow` is set, fees and escrow are separate rows; otherwise the monthly fees are one `unclassified` row.
- A component is skipped when any of these is true:
  - it is already charged;
  - an adjustment covers it;
  - fees and escrow already conflict with an unclassified charge, or the other way round;
  - the loan has an unknown charge;
  - a legacy month charge covers the month;
  - the row ID already exists.
- Retries never duplicate. Only the payment that first credits a period generates for it, so a charge deleted without evidence is never brought back by a later payment. Instead it shows as a `missingCharge` repair until **Add estimate**, a statement or a waiver resolves it.
- The hooks are `loans::record_through` (Record payment) and `loans::apply_new_payments_through`. Through them generation covers `saveTransaction`, `applyLoanPayments`, schedule entry, assistant proposals and the desktop register. The legacy calendar-month rule stays for planless loans and for months before `effectiveMonth`.

**Linked schedules (Requests 46, 48)**
- `schedules::apply` asks `loan_writes::linked_occurrence` about each plan-linked occurrence, re-reading coverage with whatever this call has already entered:
  - an occurrence left whole posts the template;
  - a partly paid one posts only its residual, under `scheduled:{id}:{date}`, with `scheduledAmount`;
  - a fully paid one advances without posting;
  - when nothing is owed, the schedule pauses with `loanPauseReason: "payoff"`.
- The last residual is capped at what is owed plus the charge that posting brings.
- Enter now, Skip and reversal work as before.
- Changing or removing a plan's payment source moves its linked whole-transfer schedule to the new source, or pauses it with reason `review`.

**Account lifecycle (L10)**
- Closing an account pauses, with reason `closed`, the linked schedule of every plan whose loan or source it is. Reopening switches `closed` to `review`. Nothing resumes on its own.
- A manual, payoff or review pause is left alone. Ordinary schedules are unaffected, as before.
- `accountUpdatePreview`'s `Impact` gains `loans` (the shape is in section 3).

**Edit review**
- `edit_review::sections` adds `sections.loans` (`loan_writes::section`) to every edit preview that touches loan records. It is also part of `previewKey`, so `enforce` refuses an approval when the loan effects have changed since the preview.

**Repairs**
- `Timeline.repairs` (`loan_timeline::Repair`) has four kinds: `missingCharge`, `chargeOverlap`, `unneededCharge` and `competingCoverage`. `loanSummary` and the other reads return them as `repairs`.
- `loanPaymentPreview` leaves out the `missingCharge` for the periods its own payment will charge.

**One format floor**
- `loan_records::uses_new_records` is removed. `format::required` is the only source of truth.
- A `legId` alone raises no floor. A plan, allocation, charge or pause does.
- No loan key was missing from `format.rs`: `payoffPlan`, `periodAdjustments`, `loanAllocations`, `loanCharge`, `loanPeriods` and `loanPauseReason` are all there. The test is in `loan_writes::tests::gross_and_split_payments…`.

**Exact cents verified by tests.** Base: $12,000 at 6%, $350 minimum, $450 accepted, first due 2027-01-20, synthetic data.

| Case | Result |
| --- | --- |
| L03 two $450 transfers Feb 2 and 20, default | $11,220.00 owed; Jan and Feb interest $60.00 each, both dated Feb 2 |
| L03 the same, first one matched to January | $11,218.05 owed; allocations $350 installment + $100 principal; Feb interest $58.05 dated Feb 20 |
| L03 suggestion after Feb 2 | $350 default, $450 explicit |
| L03 waive a $50 shortfall | $11,760.00 owed, cash unchanged, January closed as waived; a retry is a no-op; a different amount under the same ID is refused |
| L03 waive then restore | $50 open again; restoring twice is a no-op |
| L04 gross $450 | $11,610.00 owed; one $60.00 interest row under `loan-charge:e215511a…d882b` |
| L04 split $390 + $60 interest | $11,610.00 owed, cash $450 both ways, no second interest |
| L07 gross → split → gross | $11,610.00 throughout; the split replaces the estimate; the collapse keeps the $60 as a statement row under a new ID; `bankImportIds` and the consumed occurrence stay |
| L02 fees $25 with $15 escrow | interest $60.00, fees $10.00, escrow $15.00 as three rows; $11,635.00 owed |
| L02 fees $25 without escrow | one $25.00 `unclassified` row |
| L02 early $100 principal-only | $11,550.00 owed, no charge |
| L02/X21 statement $60.10 before or after the estimate | $11,610.10 owed either way; the estimate is replaced in the same change |
| X21 estimate deleted, then a later partial | not regenerated; `missingCharge` repair; $11,650.00 owed, $60 estimated |
| X21 Add estimate | added once; $11,710.00 owed |
| X21 delete with waiver | $11,650.00 owed, no repair |
| X21 two components on one date, fee waived | interest $60.00 and escrow $15.00 only |
| X13 A $150 part, then schedule entry | residual −$200 under `scheduled:car-transfer:2027-01-18`; template stays −$350; $11,710.00 owed |
| X13 B residual $300 / required $200 | $11,610.00 / $11,710.00 owed; no review for the required-only posting |
| X13 race: offline full $350 after a $150 part | $11,560.00 owed; both kept; one `competingCoverage` repair |
| X13 400 owed | January enters $350, February the last $52.26 (incl. $0.26 interest), March pauses for payoff |
| X14 missed January, as of Feb 1 | arrears $350 in all three; due through Feb: unscheduled $800, $350 schedule $800, $450 schedule $900 (minus the $200 carry: 600/600/700, 07's figure) |
| X22 7 days before | `nextInstallment` review for Jan 25 → Feb 1 |
| X22 8 days before | principal, no review, $11,360.00 owed |
| X22 Pay next installment, twice | $11,418.55 owed; one Feb charge $58.55 dated Jan 25 |
| X22 Keep as principal | $11,360.00 owed, no charge |
| X08 reorder lines and relabel a split | allocations, links and amount owed unchanged |

**Decisions recorded**
- **The IDs passed to generation must be new.** `generate_for_new(b, ids)` treats each given ID as a payment added by this change. Today's callers pass only new IDs:
  - `saveTransaction` when `is_new`;
  - imports and assistant proposals for the rows they add;
  - schedule entry for the rows it posts.

  An `applyLoanPayments` retried with an already saved ID, after its estimate was deleted, would bring the estimate back. The fixture's X21 case therefore has no such step. Any caller that might repeat an ID has to filter it out first.
- **Planless loans keep their old behavior.** `loanRecordPayment` without a plan goes through `loans::record_through`, with the legacy ID and calendar month. It refuses `match`, `costs` and `occurrence` with "Missing plan".
- **A future-dated `loanRecordPayment`** becomes a one-time schedule only when it is unmatched and has no costs. A matched or itemized payment is entered on its day ("Invalid payment date").
- **`loanRecordPayment` with an `occurrence` links its schedule only.** The occurrence must be on the plan's linked schedule and still open. The match is forced to that occurrence's installment.
- **`loanRepairCharge` `delete`** on a credited period needs `waive: true` and an `adj-…` `waiverId`, or a statement through `useStatement`. Otherwise it is refused ("Choose a replacement or waive this charge before removing it."). An unneeded estimate, one whose installment has no credit, deletes freely.
- **`loanSavePlan` funding must be confirmed.** Every category whose funded loan set changes must appear in `funding` with exactly the new set. A stale or missing confirmation is refused with the wave-1 message. Removing the last loan removes the `LOAN` goal. Adding one sets `goal_type: LOAN`, sorted `loanAccountIds` and `target: 0`.
- **`loanResume` needs a date after missed occurrences.** When the schedule's next date is already past, it asks for `nextDate`, which must be on or after the as-of day and on the schedule's monthly calendar.
- **`loanConfirmPayoff`** needs a zero balance as of the day. It pauses the linked schedule with reason `payoff` and keeps the plan as history.

## 3. Contracts published

**Wire changes to existing types (fixed here)**
- `loan_timeline::Review`, `loan_timeline::Repair` and `occurrences::Key` now carry `rename_all_fields = "camelCase"`. Struct-variant fields were serialized in snake_case (`due_date`) before. No client read them yet.

**Methods** (`commands::apply`, params in camelCase, unknown keys refused except where `#[serde(flatten)]` is used)

| Method | Params |
| --- | --- |
| `loanSavePlan` | `accountId`, `terms?: {categoryId, annualRateBasisPoints, monthlyPayment, monthlyFees, rateHistory?}`, `plan?: PayoffPlan \| null` (null removes), `funding?: [{categoryId, loanAccountIds}]`, `schedule?: {id, firstDate, amount?}` (creates a monthly whole transfer `"{id}:template"` from the plan's source and links it) |
| `loanRecordPayment` | `id`, `loanAccountId`, `fromAccountId?` (defaults to the plan's source), `amount` (>0), `date`, `asOfDate`, `categoryId?`, `match?` (`"derived"`, `"principal"` or a due date), `costs?: [{component, amount, categoryId?, legId?}]` (makes a split), `legId?`, `occurrence?: {scheduleId, scheduledDate}`, `payee?`, `memo?` |
| `loanAllocate` | `transactionId`, `loanAccountId`, `legId?`, `allocations: [Allocation]` (replaces that loan's allocations on the owner) |
| `loanRematch` | `transactionId`, `loanAccountId`, `legId?`, `match` (the `nextInstallment` answer: a due date or `"principal"`) |
| `loanWaive` | `loanAccountId`, `id` (`adj-…`), `kind?` (`waiver` default, `openingCredit`), `dueDate`, `component` (`installment`, `interest`, `fees`, `escrow`, `unclassified`), `amount`, `reason?` |
| `loanRestoreWaiver` | `loanAccountId`, `id` |
| `loanRepairCharge` | `loanAccountId`, `dueDate`, `action`: `addEstimate` \| `useStatement {transactionId, interest?, fees?, escrow?, unclassified?, replaces?}` \| `correct {transactionId, amount}` \| `delete {transactionId, waive?, waiverId?}` |
| `loanConfirmPayoff` | `loanAccountId`, `asOfDate` |
| `loanPause` | `scheduleId`, `reason` (`manual`, `payoff`, `closed`, `review`) |
| `loanResume` | `scheduleId`, `asOfDate`, `nextDate?` |
| `loanPostResidual` | `scheduleId`, `scheduledDate` (must be the schedule's next date), `date`, `asOfDate`, `portion?` (`residual` default, `required`) |
| `loanReshapePayment` | `transactionId`, `loanAccountId`, `shape`: `split {costs, legId?, replaces?}` \| `collapse {chargeId}` |

**`Repair`** (`LoanRead.repairs`, omitted when empty)
```json
{"kind": "missingCharge", "dueDate": "2027-01-20", "estimate": 6000}
{"kind": "chargeOverlap", "dueDate": "2027-01-20", "component": "interest", "transactionIds": ["loan-charge:…", "stmt-jan"]}
{"kind": "unneededCharge", "dueDate": "2027-01-20", "transactionId": "loan-charge:…"}
{"kind": "competingCoverage", "scheduleId": "car-transfer", "scheduledDate": "2027-01-18", "transactionIds": ["partial-car-transfer", "scheduled:car-transfer:2027-01-18"]}
```

**`accountUpdatePreview` `Impact.loans`** (omitted when empty; only when the edit closes or reopens the account)
```json
"loans": [{"loanAccountId": "car", "role": "source", "scheduleId": "car-transfer", "schedule": "pause", "needsSource": true}]
```
- `role` is `loan` or `source`.
- `schedule` is `none`, `pause` (closing) or `review` (reopening a `closed` pause).
- `scheduleId` is omitted without a linked schedule.
- `needsSource` is true when the plan's source is closed after the edit.

**Edit preview `sections.loans`** (in `previewKey`; omitted when the edit touches no loan record)
```json
{"version": 1,
 "plans":        [{"loanAccountId", "before": PayoffPlan|null, "after": PayoffPlan|null}],
 "funding":      [{"categoryId", "before": [loanIds]|null, "after": [loanIds]|null}],
 "schedules":    [{"scheduleId", "before": S|null, "after": S|null}],
 "transactions": [{"transactionId", "before": T|null, "after": T|null}],
 "adjustments":  [{"loanAccountId", "added": [Adjustment], "removed": [Adjustment]}],
 "owed":         [{"loanAccountId", "before": cents, "after": cents}]}
```
- `S` is `{paused, loanPauseReason, nextDate, accountId, amount}`.
- `T` is `{date, amount, evidence: [{owner: "header" | legId, loanAllocations | loanCharge}]}`.
- `owed` is what the saved rows leave owed.
- Only changed entries are listed.

**Functions** (`loan_writes`)
- `METHODS`.
- Generation: `generate_for_new`, `generate`, `charge_row`, `derived_leg`.
- Schedules: `linked_schedules`, `linked_occurrence`, with `Portion` and `Linked`.
- Accounts: `account_effects` and `apply_account_effects`, with `LoanEffect`, `Role` and `ScheduleEffect`.
- Review: `section` and `repairs`.
- One function per method.
- Elsewhere: `loans::just_before` is now `pub(crate)`.

**Fixture** `shared/fixtures/loan-writes.json`
- 25 cases. Each starts from a shared budget and lists engine method steps (`fails: true` for refusals) and expected cents.
- The `about` key explains how to replay it.
- Brief 06 and the clients can replay the same steps.

**Unchanged signatures:** `loan_records::validate_write` and `inspect`.

## 4. Shared-file edits

- **`commands.rs` (01):**
  - 12 names added to `changes_budget`;
  - 12 one-line `apply` arms calling `loan_writes::*`;
  - the methods test chains `loan_writes::METHODS`.
- **`accounts.rs` (02):**
  - `Impact.loans`, filled in `update_impact`;
  - `update` records `was_closed` and calls `loan_writes::apply_account_effects` before validation;
  - the doc comment on `Impact.schedules` is updated.
- **`edit_review.rs` (01):**
  - new `sections(before, patch)`;
  - `envelope` fills `Review.sections` and keys it;
  - `enforce` checks the same key.
- **`lib.rs`:** `pub mod loan_writes;`.
- **Owned files:**
  - `loans.rs`: the two generation hooks, and `just_before` made `pub(crate)`.
  - `schedules.rs`: linked occurrences in `apply`.
  - `loan_timeline.rs`:
    - `Repair`;
    - `Timeline.repairs`;
    - `Installment.first_credit` and `charge_base` (not serialized);
    - contributor tracking;
    - camelCase fields.
  - `loan_reads.rs`: `repairs`.
  - `loan_records.rs`: `uses_new_records` removed.
  - `occurrences.rs`: camelCase fields.
  - `loan_timeline/tests.rs`: the format assertion goes through `format::required`.

## 5. Checks

Every check also has client, sync or import parts that are not in this brief, so none is complete. Each is `unexecuted` overall, with the engine parts that ran.

| Check | Status | Evidence |
| --- | --- | --- |
| L02 | unexecuted (engine part passed) | **Passed:** fixture cases "L02 fees and escrow", "fees of unknown composition", "early principal-only extra", "statement charge before any payment"; wave-1 month-end and table tests. **Not run:** whole and fractional money round-trips in clients, UI entry. |
| L03 | unexecuted (engine part passed) | **Passed:** fixture cases L03 default, explicit, both suggestions, waive, waive and restore; `reordering_the_saved_rows_changes_nothing_and_a_retry_adds_nothing`; `a_payment_matched_to_a_covered_installment_or_off_the_calendar_is_refused`. **Not run:** adoption and unlink in clients, sync and YNAB repeats (01, 04). |
| L04 | unexecuted (engine part passed) | **Passed:** fixture L04 gross and split; `gross_and_split_payments_both_leave_11610_owed…` (cash $450 both ways). **Not run:** category balances on screen, statement clearing, backdated sync. |
| L07 | unexecuted (engine part passed) | **Passed:** fixture "L07 gross to split and back"; `reshaping_moves_the_allocation_and_keeps_the_bank_evidence…`; header plus leg refused in `gross_and_split…`. **Not run:** client editors, undo through the clients (03a, 06). |
| L10 | unexecuted (engine part passed) | **Passed:** `closing_the_source_pauses_the_linked_schedule…`, `resuming_after_missed_occurrences…`, `confirm_paid_off_needs_a_zero_balance…`, `a_damaged_loan_takes_no_typed_write…`, `a_loan_plan_joins_a_shared_category_only_with_the_confirmed_set…`, `a_plan_saved_with_a_new_schedule_links_it…`, `a_new_payment_source_moves_the_linked_transfer…`, `a_residual_is_bounded…` (payoff pause), `enter_now_posts_the_residual…` (reversal → `unneededCharge`). **Not run:** category merge (01), import retries through 04's importers, clients. |
| X08 | unexecuted (engine part passed) | **Passed:** reorder and relabel in `gross_and_split…`. **Not run:** 01 and 03a parts. |
| X13 | unexecuted (engine part passed) | **Passed:** fixture X13 A, B residual, B required, race; `a_part_payment_against_a_posted_or_unlinked_occurrence_is_refused`; `enter_now_posts_the_residual_and_a_skip_leaves_the_minimum_open`. **Not run:** import match (04), sync of the offline race (01). |
| X14 | unexecuted (engine part passed) | **Passed:** `a_missed_january_gives_the_same_arrears_and_800_800_900_due_through_february` (arrears 350 ×3; 800/800/900 before 07's 200 carry; a late 450 residual's last 100 is principal with `lateScheduledExtra`). **Not run:** 07's funded and remaining totals (600/600/700). |
| X21 | unexecuted (engine part passed) | **Passed:** fixture X21 cases (deletion without evidence, Add estimate, delete with waiver, statement both orders); `two_components_on_one_date_use_their_own_ids_and_a_waiver_stops_one`; `a_correction_keeps_the_estimates_key…` (overlap repair); `fresh_start_history_counts_as_a_charge…`; `an_import_of_the_same_payments…`. **Not run:** adoption in clients, 04's statement imports. |
| X22 | unexecuted (engine part passed) | **Passed:** fixture X22 seven days, eight days, Pay next installment twice, Keep as principal. **Not run:** 04's import paths, client refresh at midnight (06). |

## 6. Tests run

All Rust runs used `CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4`.

| Command (from `crates/` unless noted) | Result |
| --- | --- |
| `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | Core lib 828 passed, 1 failed, 2 ignored (22 new in `loan_writes::tests`). Core integration 52 passed. Services lib 317 passed. Services integration 14 passed. |
| `cargo test --locked --no-fail-fast -p urbudget-android -p urbudget-ios` | 56 passed, 1 ignored. |
| `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` (from the worktree root) | Builds. Its one warning, `StoreInstallStatus` never constructed in `desktop/src-tauri/src/updates.rs`, was already there and is unrelated. |

The one failure is expected: `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`.
- It already failed on the base.
- My three new keys are in it (inventory `05.md`).
- So are the wave-1 keys reused in `loan_writes.rs`: "Invalid loan payoff details.", "The payoff plan for {name} is invalid." and "The loans funded from {name} don't match the loans its target lists."

No previously passing test fails. Desktop, iOS and Android client suites were not run: no client file changed.

## 7. UI references

None: no screens changed. The text inventory is `docs/plans/2026-12-17-implementation/inventory/05.md`.

## 8. Outstanding work and dependencies

- **06, client screens:** call the twelve methods and show:
  - `sections.loans` in the edit review;
  - `repairs` with their actions;
  - `Impact.loans` in the account close/reopen sheet;
  - the `nextInstallment` answer through `loanRematch`.

  06 also owns the English for the typed codes (`Repair` kinds, `Role`, `ScheduleEffect`).
- **01, merge units:** keep calling `validate_write` at the import, restore and merge boundaries. The `competingCoverage` and `chargeOverlap` repairs are what a merged offline race shows. They are already computed at read time.
- **04, imports:**
  - pass only newly added IDs to `applyLoanPayments` (see the generation decision);
  - statement imports should call `loanRepairCharge useStatement` with `replaces`.
- **07, funding:** `funded` and `remaining` of `LoanRead` stay null. X14's 600/600/700 is 07's subtraction of the 200 carry from the engine's 800/800/900.
- **08, assistant:** `project_loan` still uses saved terms (wave-1 note stands).
- **Generation idempotence across a repeated ID** (see section 2): a stronger guard needs a saved "estimate removed" marker in the contract, which `loan-records.md` does not have. I left it as a caller rule.

## 9. Defects found

- **Fixed here:** the struct-variant fields of `Review`, `Repair` and `occurrences::Key` serialized in snake_case (`due_date`, `transaction_id`, `schedule_id`). An enum-level `rename_all` renames only the variants. They now use camelCase, which matches the rest of the wire.
- **Fixed here:** a linked schedule's last occurrence would have posted only the balance without the charge that posting brings, leaving $0.26 owed. The cap now includes that period's interest and fees.
- **Fixed here:** a stale doc reference to `loan_writes::generate_charges` in `loan_timeline.rs`.
- **Not fixed:** generation trusts its caller that the IDs are new (section 2, decisions).
