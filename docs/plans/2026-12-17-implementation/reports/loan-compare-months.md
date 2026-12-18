# Report · Compare debts and the plan's payoff month (Requests 35, 36)

[Inventory](../inventory/loan-compare-fix.md)

## The defect

The release screenshots (synthetic seed `scripts/screenshots/release-seed.mjs`, variant `release`, 18 Dec 2026) gave different payoff months for the same debt in two places, on every app:

- Auto Loan: Compare said **Mar 2029**. Its plan, header, planner and plan form said **Feb 2029** (27 payments, the last $289.70, $526.25 interest).
- Personal Loan: Compare said **May 2029**. Its plan said **Jun 2029**, which is the opposite direction.
- iPhone: Compare's Time said "3 years 6 months", and the plan section's Time left said "2 years 3 months".

## Cause

`loanCompare` (`crates/urbudget-core/src/loan_views.rs`) ran every debt from one shared start: the 1st of next month, with one payment a month. The plan's payoff comes from the loan's timeline (`loan_timeline::Timeline::project`). That starts at the first open installment. An overdue installment is paid on the as-of day, and every later one falls on the plan's due day. So Compare dropped every installment due before next month.

- The Auto Loan's December 5 installment wasn't entered, so it was overdue. Compare skipped it, and the same 27 payments ended a month later.
- The Personal Loan missed November 28, and its December 28 installment was still to come. Compare skipped both. On their own, the skipped installments push it later, but the Auto Loan's payment rolled into it once the Auto Loan was paid off, and the rollover outweighed them. That is why the two debts moved in opposite directions.
- Each payment was also dated the 1st instead of the plan's due day.

All three apps show what this one engine read returns, so all three were wrong in the same way.

## Decision

The difference wasn't intended. Compare can keep a common start for the monthly amount, but a debt's installments must be counted the way its own plan counts them. Compare now:

- starts each debt where its own projection starts. For a planned loan, that is its first open installment (`Timeline::start`, now `pub`), with what that installment already received and whether its charge is already in what's owed. For a loan without a plan, that is the 1st of next month, as its own terms projection does.
- dates each installment like the projection does. An overdue one is paid on the as-of day, and the others fall on their due days. Interest uses the rate at the original due date.
- goes month by month from the as-of month. Until the 1st of next month, each debt is paid only its minimum for each installment due, overdue ones included. From the 1st of next month the monthly amount applies: minimums first, then the rest down the strategy's order, with the rollover. `start` is still the 1st of next month.
- dates each debt's payoff on its last payment's day. "All paid off" is the latest of those.
- counts Time (`months`) the way a plan counts payments left. That is the longest debt's months, from the first month with a payment through its last, with each extra overdue installment counted as one more month. A debt compared alone at its minimum gives its plan's payoff date, number of payments, interest and Time.

With this change, paying more can only make a debt finish sooner than its plan, never later. When a debt finishes before its plan at the minimums together, the reason is the rollover, so both phones now say so, as desktop already did.

The iPhone's two time spans measure different things. Compare's Time covers every debt until the last one is paid off, which is the Student Loan. The plan section's Time left covers the Auto Loan alone. They were never meant to agree. With the Auto Loan compared alone, Compare now says 27 months, the same as its plan.

## Changes

- Engine: `loan_views.rs` has a new `run`, plus `Debt` and `Due` structs and the `compare` setup. `loan_timeline.rs` makes `Timeline::start` public. The doc comments say what `start`, `extra` and `months` mean now.
- Shared fixture `shared/fixtures/loan-payoff.json`:
  - The planned car's payoff in the two-debt cases is now 2029-03-20, its plan's due day. It was 2029-03-01. The month, payments and interest are unchanged.
  - New case: "Compare: the missed installment counts as the plan counts it". It sits beside the "Missed period" cases and gives the same 38 payments and 2030-02-20 as that loan's schedule.
  - The iPhone's case count is now 15.
- English:
  - New footnote on all three apps: "…Until the 1st of next month, each debt gets only what's due, overdue payments included; the monthly amount starts then."
  - New line on both phones at the minimums: "…When a debt is paid off, its payment moves to the next; enter more to see what paying extra does."
  - Both are listed in the [inventory](../inventory/loan-compare-fix.md). No translations were added.
- Desktop test `LoanPlan.test.tsx`: the mocked fixture figures for the planned car are now on the 20th.

## Before and after (seed at the minimums together, $655.00 a month, highest rate first)

The figures come from the engine's `loanCompare` on the seed (`seed_apply` with `--today 2026-12-18`) and from the new engine tests. Desktop, iPhone and Android all show this read, so the figures are the same on each.

| | Plan page | Compare before | Compare after |
| --- | --- | --- | --- |
| Auto Loan | Feb 2029 · 27 payments · $526.25 | Mar 2029 · $526.25 | **Feb 2029** (2029-02-05) · 27 · $526.25 |
| Personal Loan | Jun 2029 · 32 payments · $457.69 | May 2029 · $452.11 | **Mar 2029** (2029-03-28) · 29 · $454.40: sooner, because the Auto Loan's payment moves to it from February 2029 |
| Personal Loan alone at $150 | Jun 2029 · 32 | not measured | **Jun 2029** (2029-06-28) · 32 · $457.69 |
| Student Loan | Jun 2031 (plan pays $250) | Jun 2030 · $1,244.41 | Apr 2030 · $1,237.66 (minimum $185 plus the rollover) |
| All paid off · Time | n/a | June 2030 · 3 years 6 months | April 2030 · 3 years 5 months (41) |
| Interest · saved | n/a | $2,222.77 · $542.34 | $2,218.31 · $546.80 |

The desktop capture (`after/desktop/loan-compare.png`) shows the same before figures as the phones (Mar 2029, May 2029, June 2030, 3 years 6 months), so its after figures are these too. The Auto Loan alone at $320 gives 2029-02-05, 27 payments and 27 months, the same as its plan's Time left.

The new engine tests check the same figures on a fixture shaped like the seed. On the engine from before the fix, they fail with Compare's old answers: the Auto Loan alone at 2029-03-01 instead of 2029-02-05, and a part-paid planned car at 2030-03-01 with $1,188.37 of interest instead of 2030-02-20 with $1,136.75.

## Tests

The tests ran on 18 Dec 2026. The machine was heavily loaded by sibling agents, with a load average between 70 and 1,000.

- **Engine**, run with `cargo test -p urbudget-core loan_views`: 21 passed. That includes the three new tests:
  - `alone_at_its_minimum_a_debt_is_paid_off_when_its_plan_says`
  - `at_the_minimums_together_a_debt_is_never_paid_off_later_than_its_plan` (2 strategies × 5 amounts)
  - `a_part_paid_installment_counts_what_it_already_received`
  
  On the engine from before the fix, all three fail, and so does the shared fixture replay.
- **Whole engine**, run with `cargo test -p urbudget-core`: 1,092 passed and 2 failed. The two failures are the expected translation-pass tests:
  - `i18n::…every_message_in_the_code_is_translated…`
  - `search::intents::…every_locale_has_phrases_for_every_intent`
  
  No Rust message changed.
- **iPhone**: `UrBudgetTests/LoanPayoffTests` ran on a simulator created for this run (iPhone 17, iOS 27.0), deleted afterwards. 7 tests, 0 failures. That includes `testEveryPayoffCaseGivesItsExactCentsOnThePhone`, which replays all 15 fixture cases with exact cents, and `testTheComparisonOrdersTheDebtsAndChangesNothing`.
- **Android**: `app.urbudget.nativeapp.ui.LoanPayoffTest` gave 14 tests, 0 failures.
- **Desktop**: `vitest run` on `LoanPlan.test.tsx`, `review_area7.test.tsx`, `privacySweep.loans.test.tsx` and `typedPreviews.test.tsx`:
  - `LoanPlan`, `review_area7` and `privacySweep.loans` pass.
  - `typedPreviews` fails 1 or 2 of its 4 tests per run under this load, and which ones fail changes from run to run. The failures are a debounced read counted twice ("expected … length of 1 but got 2") and an element not found in time.
  - The base sources fail the same way: 1 of 2 runs failed "the payoff plan saved before typing pauses". The only desktop source change is one footnote string, which no test reads.
