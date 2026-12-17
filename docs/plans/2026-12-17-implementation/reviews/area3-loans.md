# Review, area 3: loan payment identity, charges, partial payments and funding

Independent review of the December 2026 release at integration commit `801a57e9`. The baseline is `a58384ea`. The reviewer did not write this code.

Branch `worktree-agent-a640cbbc5faf0e438`. Every finding that could be shown with a test has one, in `crates/urbudget-core/src/loan_writes/tests/review_area3.rs`. These tests are meant to fail until the defect is fixed, and the lead decides whether to merge them.

## Scope covered

**Plan documents read**
- Master plan, sections 8.5, 8.6 and 9.1–9.8.
- Checks L01–L12 (section 11.2) and X01–X23 (section 11.3).
- `loan-records.md`, `review-decisions.md` and `tracker.md`.
- Briefs 05, 06 and 07.
- Reports `05-wave1.md`, `05-wave2.md`, `06-wave3.md`, and `07-wave2.md` (first part only).

**Code read**, from the diff `a58384ea..801a57e9`. The merges in it that touch this area are 05 wave 1 `fba40d08`, 05 wave 2 `b7d12107`/`4d839591`, 07 wave 2 `bf4ea282`/`620a6e58`, 04 wave 2 `13468853`, imports integration `051f3a42`, 09 wave 2 `b22788d6` and 06 `ced7ade5`.

Read in full:
- `loan_timeline.rs`
- `loan_charges.rs`
- `loan_writes.rs`
- `funding.rs`
- `occurrences.rs`

Read in part:
- `loan_records.rs`: `inspect`, `check_transaction`, `validate_write`, `read_loans` and the test fixtures.
- `schedules.rs`: `apply` and `upcoming`.
- `loans.rs`: `apply_new_payments_through` and `record_through`.
- `engine.rs`: the linked-goal path.
- `commands.rs`: the method table.
- `workflows.rs`: `bulk` and `upsert_transaction_through`.
- `split_identity.rs`: `forget` and `check_loan_lines`.
- `bank_import.rs`: `statement_charges`, `schedule_links` and the end of `apply`.
- `loan_reads.rs`: `summary`, `payment_preview` and `fill`.
- `widgets.rs`: `owed`.
- `store.rs`: `run_schedules`.
- `fresh_start.rs`: the diff only.
- `assistant/proposals.rs`: the section that generates charges.

**Clients spot-checked**, for "Paid off" and client-side payoff math only:
- desktop `LoanHeader.tsx`;
- the desktop transaction editor (`TransactionRow.tsx`, `forms.tsx`);
- iOS `LoanPayoffViews.swift`;
- Android `LoanHeader.kt`.

## Method

1. I read the plan rules first, then each engine path that writes or reads payment evidence.
2. I followed every caller of charge generation (`generate_for_new`, `apply_new_payments*`), of `linked_occurrence`, and of `loan_records::validate_write`.
3. I wrote each suspected defect as a Rust test on synthetic data. The tests reuse the `loan_records::tests` car loan: 12,000.00 at 6%, a 350.00 minimum and a 450.00 plan due on the 20th.
4. I ran the whole `urbudget-core` library suite on my branch:

   ```
   CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 cargo test --locked -p urbudget-core --lib
   ```

   Result: 956 passed, 2 ignored, 11 failed. Ten of the failures are the review tests below; all ten fail as the findings describe. The eleventh is `i18n::tests::every_message…`, which fails by design.

   Every existing loan, funding, occurrence and import test passes on `801a57e9`.

## Findings

| ID | Severity | Area | File:line | Scenario | Rule | Evidence | Suggested owner |
|---|---|---|---|---|---|---|---|
| A3-3 | critical | payment identity, write boundary | `workflows.rs:1100` (`upsert_transaction_through` checks only `check_loan_lines`); `commands.rs:133-245` (no `loan_records::validate_write` outside the typed loan writes); `split_identity.rs:109-114` (amount edits pass by design) | A payment matched to January is saved with a header allocation of 45000. The person corrects its amount to 300 in the register; the desktop editor keeps `extra` (`TransactionRow.tsx:441-458`, `forms.tsx:958-959`). The save is accepted. The allocation still says 45000 on a 30000 transfer, `inspect` reports `AllocationSum`, and the timeline credits 45000, so January reads **Covered** with 150 actually unpaid. Funding stops asking for it and no past-due warning appears. | `loan-records.md` "Ownership": "Reject … any disagreement with the saved cents", and "Apply this validation in the shared Rust writer". `loan_records.rs:9-12` says brief 01 calls `validate_write` "at the command, patch, import, restore and merge boundaries", but only merge calls it (`validate_merge`). | `a3_3_editing_a_matched_payments_amount_keeps_its_allocation_equal_to_the_cash` fails: "saved with issues [AllocationSum]; January credited 45000 from 30000 of cash, status Covered" | 01 storage integration (the boundary call) with 05 (re-derive or refuse allocations on amount and date edits) |
| A3-1 | major | partial payments, schedules | `loan_writes.rs:1338-1379` (`linked_occurrence` ignores reviews and explicit installment credit; open is `occ.amount - occ.covered`); `schedules.rs:423-440` | **Unanswered:** an unmarked 350 on January 30 against a February 1 installment raises `NextInstallment` and counts as principal. On February 1 the app's automatic entry (`store::run_schedules`) posts the linked February occurrence for another 350: 700 toward one installment. **Answered:** the same happens after **Pay next installment** (`loanRematch` to February 1). February reads as paid, no review of any kind is raised (an explicit allocation never raises `OpenOccurrence`), and the occurrence still posts in full. | Plan 9.5: "Pending review must not suppress a real payment or enable a second automatic posting"; "Flag any related unentered schedule for review before a catch-up transfer". Check X22. | `a3_1_…` fails: "entered automatically for Some(-35000) while the review was pending: 70000 paid toward one 35000 installment". `a3_1b_…` fails: "February paid by the answered payment, then entered again for Some(-35000); reviews before entry []" | 05 (`linked_occurrence` and `schedules::apply`) |
| A3-2 | major | partial payments, late extras | `schedules.rs:423` (`date = due` for unselected runs); `loan_writes.rs:1364` (`Full` with no lateness check) | The app isn't opened between January 17 and February 5. Automatic entry then posts January's 450 linked occurrence in full, backdated to January 18. Its 100 scheduled extra is credited as January's (`credited_extra` 10000) and no `LateScheduledExtra` review is raised. The same occurrence entered by `loanPostResidual` on February 1 is reviewed, so the outcome depends on which path entered it. | Plan 9.7: "Mark that occurrence for review before automatic late entry of the additional principal… Keep 450 / Pay required 350 / Skip". `loan-records.md` "Partials": "The explicit 10000 remains scheduled pending review". X13: "Late scheduled extras require review". X14: "Review a late extra before posting". | `a3_2_…` fails: "entered automatically for Some(-45000) dated Some("2027-01-18") with no review; January credited 45000 (extra 10000 of it)" | 05; the one-tap `lateScheduledExtra` fix in 06 wave 2 depends on this review existing |
| A3-4 | major | payment identity, duplicates | `workflows.rs:709-748` (`duplicate` strips line links via `split_identity::forget` but keeps header `loanAllocations`, `loanCharge`, `loanInterest` and `scheduledDate`) | **Duplicate** on January's matched payment (the usual way to repeat last month's payment) keeps `loanAllocations` with `dueDate` 2027-01-20. Moved to February 20, the copy still pays January: January's excess goes to principal and February stays **Open**, though it was paid. A duplicated generated estimate row would also keep its `generated` charge under a `copy-` ID, which `inspect` reports as `ChargeId` and the charge index reads as an overlap. | Plan 9.6 "Corrections and payoff": "Strip match and occurrence metadata from duplicates." | `a3_4_…` fails: "the copy keeps the match Some([... "dueDate": "2027-01-20", "kind": "installment" ...]); moved to February 20 it leaves February credited 0 (Open)" | 05 with 03a (the `bulk` duplicate) |
| A3-9 | major | timeline, due list | `loan_timeline.rs:381` (`required = monthly_payment - waived`, never capped at payoff); `loan_timeline.rs:543` (`overdue`); `occurrences.rs:266-300` (installment arrears not capped at `owed`). `funding.rs:777` and the `Loans::month` cap do it right. | A 400 loan is paid off by its linked schedule: 350 in January, then the 52.26 residual in February. Owed is 0, but the February installment keeps a 350 minimum with 297.74 "remaining". After February 20 it reads `overdue`, and `occurrences::read`, which feeds widgets' bills and reservations, lists a missed **LoanPlan** bill of 297.74. Forecast and funding cap at owed and show nothing, so widgets and Forecast disagree. | Plan 9.5: "Count installments, including the smaller last one". Plan 9.7: "A paid minimum alone never produces a past-due lender warning". | `a3_9_…` fails: "paid off, yet February (5226 credited) is overdue: true, required remaining 29774; missed bills [(LoanPlan, 29774)]" | 05 (cap the last installment in the timeline); 09 picks it up through `occurrences`. This is worse than the 06 wave 2 quote item (`suggestedPayment`/`firstOpen` on a paid-off quote), which has the same root cause. |
| A3-8 | minor | funding | `funding.rs:376` (`linked_open` counts only occurrences scheduled in the month of an installment due by then); `funding.rs:426` | January 1 installments are paired with December 30 occurrences (X22's arrangement). Seen on December 15 with nothing assigned: December asks 350 for the December 30 transfer (as another schedule), and January asks 700, which is the January 1 minimum that same transfer pays plus the January 30 transfer. That is 1,050 for two 350 transfers. Once December holds its 350, January's carry offsets it and January correctly asks 350. | Plan 9.7/8.5: a scheduled payment is reserved and projected once. X22: "Only the explicitly paired December occurrence credits January". | `a3_8_…` fails: "December needs 35000, January needs 70000 (required 35000, other scheduled 35000)"; the funded case in the same test passes (0, 35000) | 07 |
| A3-5 | minor | payoff | `loan_writes.rs:1187` (`t.balance > 0` and not `t.owed() > 0`) | January's 2.00 interest estimate on a final payment is deleted in the register, so a `missingCharge` repair is open, and owed is 200 while the saved balance is 0. `loanConfirmPayoff` succeeds and pauses the linked schedule for payoff. The summary (`owed <= 0` gives `paidOff`) and `linked_occurrence` (`t.owed()`) both still say 200 is owed. Clients only offer the button on `paidOff`, so only a stale or direct request reaches it. | Plan 9.6: "For zero from reconciliation alone, offer Confirm paid off"; the engine's own reading of "paid off" | `a3_5_…` fails: "confirmed paid off with 200 still owed by the engine's own reading" | 05 |
| A3-6 | minor | charges, retries | `loan_writes.rs:1143-1145` (`Delete`: the row is gone on retry, so `position(...).ok_or_else(invalid)`); the same applies to `UseStatement` with `replaces` (`loan_writes.rs:1122-1126`) | A delete-with-waiver retried with the same `adj-` ID is refused with "Invalid loan payoff details." instead of changing nothing. The edit path's revision check usually stops a stale retry earlier, so the impact is an error message after a write that succeeded. | `loan_writes.rs:13-15` and `reports/05-wave2.md` line 19: "Every write is idempotent on retry: the same request again changes nothing"; `loan-records.md` Adjustment: "reused on retry" | `a3_6_…` fails: "the retry was Some("Invalid loan payoff details.")" | 05 |
| A3-7 | minor | charges | `loan_writes.rs:1101-1106` (`generated(row, loan, due)` refuses a generated row only for the asked due date) | `useStatement` for February accepts January's generated estimate row as "the statement". The row keeps January's contract ID (`loan-charge:e2155…`) but now holds a February statement charge. January gets `MissingCharge`, February gets `ChargeOverlap`, and **Add estimate** for January can never add the row back, because its contract ID is taken. No client offers a generated row here today; a stale or wrong request is enough. | `loan-records.md` "Charges": "A correction to an estimate uses the original key"; a statement replaces only "the superseded estimate" of its own period | `a3_7_…` fails: January's estimate "became … "dueDate": "2027-02-20" … "source": "statement""; repairs `[MissingCharge 2027-01-20, ChargeOverlap 2027-02-20]`; Add estimate then gives 0 rows for January | 05 |

Counts: 1 critical, 4 major, 4 minor. Ten failing tests: A3-1 has two (`a3_1`, `a3_1b`), and the other eight findings have one each.

### Notes on the findings

- **A3-1 and A3-2 share one gap.** Automatic entry (`schedules::apply` through `linked_occurrence`) consults only occurrence coverage and the amount owed. It never consults:
  - pending `NextInstallment` or `OpenOccurrence` reviews;
  - explicit installment credit that names no occurrence;
  - whether the occurrence's month has ended.

  A fix probably wants one "hold for review" outcome from `linked_occurrence` that `schedules::apply` respects for unselected runs. A selected **Enter now** is the person's own choice.
- **A3-3 goes beyond amount edits.** Any path that writes loan evidence without `validate_write` can save it unchecked. That includes `saveTransaction` of a new row with client-supplied `loanAllocations`, `applyPatch`, restore and the import apply paths. The typed loan writes and category replacement are the only callers today.

## Checked and found consistent

- **Charge identity.** `charge_id` matches the four contract vectors in `loan-records.md`. The legacy `loan-interest:` and YNAB-marker classification works per month, and split `loanCharge` lines are classified per line. A lender row on a planned account from `effectiveMonth` reads as an unknown charge and blocks generation until it is resolved.
- **Generation only for newly credited periods.** `generate_for_new` charges only installments whose first credit is in the given IDs. It is safe on retry (an existing contract ID is skipped) and dated on the payment. Every caller passes only new IDs: `saveTransaction` (when `is_new` is engine-computed), `loanRecord`, `loanRecordPayment`, `loanPostResidual`, `applySchedules`, bank/SMS/SimpleFIN import (`loan_payments_added` uses saved-before IDs), the assistant's proposals and Fresh Start. The only client caller of `applyLoanPayments` (iOS `addInterest`) is limited to months without a plan. A backdated new payment doesn't double-charge.
- **Timeline replay order**, oldest first:
  1. through the end of the posting month;
  2. then the extra of the posting month's installment;
  3. then principal.
  The seven-day `NextInstallment` window works at 7 days and not at 8. An explicit match to an earlier month sends the excess to principal. A late explicit allocation with an occurrence raises `LateScheduledExtra`. Pairing by zero-based index from each anchor works across a month boundary (December 30 → January 1). Exact allocation retries count once.
- **Charge base.** Charges are estimated at first credit on the balance just before that payment, less the period's own saved charges.
- **Typed writes end in `finish()`.** That runs `domain::validate` and `loan_records::validate_write` against the starting budget. `loanRecordPayment` retries (the same ID and content) change nothing, and a different request under the same ID is refused.
- **Partials and residuals.** A residual posts under the canonical `scheduled:{id}:{date}` ID, with `scheduledAmount` capped at what is owed. Payoff pauses the schedule with reason `payoff`. Skip leaves the minimum open.
- **Funding:**
  - the queue caps at owed;
  - protected parts come first, then due date and loan;
  - a shared 400 against 350 + 200 leaves a 150 gap;
  - removable surplus excludes carry;
  - X14's 600/600/700 holds;
  - the Forecast (`loan_projection`) counts a schedule plus the plan's remainder once, capped at owed.
- **Bank-file statements.** `statement_charges` only proposes a statement for a period covered by nothing but the plan's own estimates, within seven days of exactly one due date. The import's `useStatement` replaces exactly the reviewed estimates, and a changed reading is refused.
- **Clients.** All three platforms show "Paid off" only for the engine's `unavailable == paidOff`. None computes payoff or interest itself in the paths checked.

## Not checked

- Sync merge of loan evidence, including X13's coverage race in `sync_merge/funding.rs`, plus the store and review dialogs. Another agent is working on these now.
- The 06 wave 2 work in progress: waivers and **Pay next installment** at entry through `loanAllocate`, the one-tap repairs, plan-form state, and the known quote defects (a paid-off `suggestedPayment`/`firstOpen`; a missed period's estimate projected from the past due date).
- Reshape Split/Collapse beyond reading the code. The existing tests cover the round trip; I did not try malformed duplicates (L07/X08).
- Fresh Start `fold_removed` beyond the diff and its existing test.
- Whether iOS and Android editors also keep `extra` on an amount edit (A3-3). Only the desktop editor was read.
- Any client, simulator, emulator or desktop-app run, per the brief. No platform UI behaviour was observed.
- Translation coverage tests: they fail by design and were ignored.
