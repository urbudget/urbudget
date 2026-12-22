# 05 · Scheduled bills and loan posting

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [8.5 B02, B07, B08 and F19 · One timeline for bills](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-5) · [9.4 Saved agreement](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-4) · [9.5 Timeline and projection](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-5) · [9.6 Interest, fees and corrections](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-6) · [9.9 Integration across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-9) · [5.5 Linked loan changes and imported budgets](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s5-5)

**Primary checks** — `L02`, `L03`, `L04`, `L07`, `L10`, `X08`, `X13`, `X14`, `X21`, `X22`

## Implement obligations and ledger facts

Own the [loan record contract](../../plans/2026-12-17-implementation/loan-records.md), amortization, schedule mapping, period credits, partial payments, charges, repairs, payoff and the shared read-only occurrence iterator. Publish the typed date and occurrence shapes immediately to 04, 06, 07 and 09. Use 01's edit envelope and 02's account classification.

1. Fix future-payment ordering and moved legacy charge recognition for every loan. Confirm a plain loan continues to generate legacy IDs and no format upgrade. Publish the single `CalculationContext` type with `viewMonth`, `asOfMonth` and `asOfDate`. 07 wires the calculation APIs and 01 owns cache and approval keys. Exercise tomorrow, month end, leap dates, local midnight and historical cutoff.
2. Implement the installment and independent schedule anchors. Return immutable items with original due date, occurrence identity, source and category, scheduled and unscheduled components, actual coverage, remaining portions and review state. Keep iteration bounded and report an incomplete result explicitly. Do not advance anything while reading.
3. Implement terms, adjustments and exceptions, oldest-first allocation, manual prepayment, seven-day cross-month review, partial entry and residual payments. Generate only missing cost components. Reconcile imported fees, escrow and gross versus principal splits with 04. Guard repeated submissions by leg and occurrence. Coordinate edits, reversals, late confirmation, closure and payoff with 01 and 02.
4. Build the side-effect-free plan, deadline, lump-sum and multiple-loan calculation shared with 06. Return the remaining current installment and regular monthly amount separately. Provide reads and preview keys to 08 and 07. Persist a coherent plan with optional target and schedule through one action. Revalidate exact funding members against the confirmed goal. Give 01 merge and Fresh Start validation hooks.
5. Test two offline writers posting overlapping occurrences, including a 150 partial against a 350 auto-post. Preserve legitimate different transfers and provide a single review of competing evidence. Keep the next schedule at its original amount. Use the verified charge ID test vectors.

## Record and integration checks

Own `ledger.rs` expansion. Accept 01's reconciled-leg diff and 03a’s split identity helpers. Give 02 the source-removal preview and 03a the [owner migration rules](../../plans/2026-12-17-implementation/loan-records.md#ownership). Supply the legacy charge classifier to 01 for both YNAB importers. Exercise [both X13 payment fixtures](../../plans/2026-12-17-implementation/loan-records.md#partials), including the canonical residual ID. X21 must cover deletion of a generated component, replacement or waiver and a later partial without duplicate generation.

## Boundaries

07 owns cash reservations and event projection. This owner supplies due facts and explicit allocation outcomes. A missed plan extra and an open scheduled transfer are different facts. Record money only in the app. Never initiate a payment outside the ledger.

## Completion evidence

Return exact cents for the two February allocation paths, January 31 recurrence, fee and escrow coverage, explicit pairing across month end and a stale as-of day. Show planless compatibility and identical due and charge facts after two Fresh Starts. Include reversal and partial-entry retry evidence.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
