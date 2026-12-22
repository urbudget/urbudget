# 06 · Loan planning and repayment screens

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [9.1 Entry and setup](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-1) · [9.2 Choose and commit a plan](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-2) · [9.3 Follow the money through the month](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-3) · [9.4 Saved agreement](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-4) · [9.7 Target funding and Quick assign](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-7) · [9.8 Forecast and tracked-loan overview](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-8) · [9.9 Integration across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-9)

**Primary checks** — `L01`, `L12`

## Implement the payoff experience

Own the loan and comparison screens on desktop, iOS and Android. Start view models against 02's eligibility, 05's day-aware quote and 07's effective target examples. Keep one save route for all entry points. Required-mode commitments follow confirmed minimum changes. Preserve chosen totals and review incompatible increases in other modes.

1. Open the same plan from Accounts, the loan register, Budget, category settings and relevant report links. Cover disabled setup, unknown rate, damaged terms, a tracked balance with no plan and repair. Preserve ordinary card, credit-line and receivable flows.
2. Replace independent timing and payment assumptions in `Planning.tsx`, `LoanPlanner.tsx`, `LoanHeader.tsx`, `LoanDetails.tsx`, `LoanPayment.tsx`, `TargetFields.tsx`, `PlanningMath.swift`, `LoanPlannerView.swift`, `PlanningMath.kt` and `ui/LoanPlanner.kt`, `ui/LoanDetails.kt` and `ui/LoanHeader.kt`. Keep Paid off for confirmed current payoff. Bind every number to a specific quote revision and local date. Keep a balance-only what-if separate from the saved plan.
3. Present minimum, accepted monthly amount, deadline, extra and lump-sum options. Show the smaller final payment, unknown costs and any pending repairs. Show target funding, cash source and optional schedule as explicit, independent decisions. Preview the first schedule date against the due date. Review existing goal replacement, scheduled extras and each proposed shared category member by name.
4. Route saving, payment, waiver, correction, paid-off confirmation, link, pause and unlink through 05. Show gross payment, principal and costs together. A selected category for one payment does not relink a plan. Explain upcoming, paid, assigned, unmet and late amounts separately. Keep interrupted edits recoverable.
5. Compare multiple debts with a fixed limit, minimums first, stable tie breaks and an explicit redirection decision. No scenario writes on navigation. Supply help examples and verified release language.

## iOS entry points

Trace the register's [editor and payment presentations](../../../ios/UrBudget/Screens/Transactions/TransactionsList.swift#L509) and [loanPayment](../../../ios/UrBudget/Screens/Transactions/TransactionsList.swift#L926) through `LoanEditor` and `LoanPaymentSheet`. Hand the register patch to 08. Hand the [Budget loanSection](../../../ios/UrBudget/Screens/Budget/CategorySheet.swift#L187) patch to 07. Verify L01 for each route with the same date, account and preview revision. After a membership conflict only offer sharing as a fresh edit on the merged revision.

## Boundaries

01 handles simultaneous conflicting agreements, 02 owns account navigation, 05 owns amortization, 07 owns displayed funding outcomes and 08 owns report drill-downs. Add focused views and callbacks instead of creating parallel versions of those calculations.

## Completion evidence

Return screenshots and underlying quotes for a minimum, extra, deadline, missed period, shared funding, two-debt comparison and payoff with a balance credit. Exercise one save across all three clients, undo from the other entry point on the same device and verify the corresponding synced state. Check RTL and small-screen layouts.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
