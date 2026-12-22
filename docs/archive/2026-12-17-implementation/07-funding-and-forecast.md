# 07 · Funding, Quick assign and Forecast

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [8.4 F08 Quick assign](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-4) · [8.5 B02, B07, B08 and F19 · One timeline for bills](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-5) · [8.6 B06 and F11 · How Forecast treats a target](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-6) · [9.7 Target funding and Quick assign](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-7) · [9.8 Forecast and tracked-loan overview](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-8) · [9.9 Integration across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-9)

**Primary checks** — `B02`, `B06`, `F08`, `F11`, `L05`, `L06`, `L11`, `X06`, `X15`

## Implement one funding and projection result

Own `engine.rs`, `targets.rs`, `ahead.rs` and Budget funding UI. Submit Forecast changes in `reports.rs` to 08 and Underfunded changes in `workflows.rs` to 03a. Receive 05's date and occurrence types. Supply immutable reservations to 06 and 09. Deliver the calculation API before those screens depend on a completed Forecast.

1. Thread 05’s `CalculationContext` through `calculate_at`, range calculation, Quick assign read and write, Forecast and client requests without changing ordinary monthly assignment behavior. Allocate existing money in due order once by parent and occurrence. Distinguish known, partial and unresolved funding. Account for pending postings already included in balances. Use the same service for shared loans and ordinary bills. A known future charge is never today's actual.
2. Implement one effective target and all Budget consumers. Distinguish target cost, current funding, unpaid required amounts, arrears, scheduled extra, unscheduled extra and a safely removable surplus. Replace direct stored-target checks in the category rows, `BudgetInspector.tsx`, `TargetEditor.tsx` and both native category editors. Calculate removable surplus only on demand for the requested month. Check the contribution of every shared member against confirmed membership before calculation.
3. Reuse `underfunded_plan` and assignment capacity. Handle deficit, required bills, regular priorities, cards and optional extras. Show one final row per category. Wire the selection-only limit to the desktop, iOS and Android paths in section 8.4. Keep whole-budget defaults. Check the preview and apply fingerprint across a day or month change.
4. Implement B02 with separate impact and original dates, due-now detail and explicit backlog handling. Include existing future transactions before uncovered schedule and plan amounts. Cover the desktop Forecast and both native report projections. Prove cash point zero, final balance and filtered transfer sides. Keep entered, matched and skipped cases distinct.
5. Implement shared F11 eligibility, the reason and effective delta for each override, its normal and dormant states and a visible reset. Route through 01 for storage and merge. Exclude dates, loans and schedules as specified. Cover zero through three months of actual history and the entered-total precedence. Keep weekly cadence math and B06 behavior in Automatic. Do not force a legacy budget upgrade for an estimate.

## Stored zero targets

Use the [Rust dispatch checklist](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-7) before `funding_with_available`, `target_due`, `reduceOverfunding` and Forecast can skip a stored zero. Verify `needed` and the indexed path. A 450 loan plan with 500 assigned and available must show exactly 50 removable, even while snoozed. Pure carry yields zero removable. Send 08 the Forecast calculation and 09 the funded, short and unknown results before dependent screens integrate.

## Boundaries

Coordinate separate `reports.rs` sections with 08. Own Forecast only. Give 09 the actual allocation result by occurrence, including funding evidence and unknown status. Widgets never repeat the reserve calculation.

## Completion evidence

Return a common fixture with original and projected dates, due amounts, actual balance and first future point. Include the 250 versus 100 cap, February gaps of 600 and 700, calendar rollover, history superseding a target and a masked report. Record before/after timings on the 50,000-row budget.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
