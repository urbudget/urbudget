# 02 · Accounts and payment sources

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [7. Accounts and account groups](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#accounts) · [8.1 Entry and import corrections](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-1) · [9.1 Entry and setup](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-1)

**Primary checks** — `B05`, `C01`, `C02`, `C03`, `C04`, `C05`, `C06`, `X20`

## Implement account behavior

Own membership, section order, account setup, lifecycle and card shortcut semantics. Start with the shared 01 edit shape. Supply pure predicates and test vectors to entry, planning, reporting and widgets immediately.

1. Compute account type, stored kind, archive state, budget membership, net-worth eligibility, payment-source eligibility and loan capability separately. Persist recognized imported type before source removal. Provide a hook to 01 for Fresh Start. Cover an imported credit card stored as tracking. A liability-looking balance alone never proves a loan.
2. Build the four navigation sections without rewriting the flat saved order. Preserve collapse choices and move only within the correct slots. Share the first eligible Cash then Credit order with 03a. An explicit scoped register or valid draft wins.
3. Update Rust setup and all three creation flows to accept clear balance modes and preview the final signed ledger amount. Update `SetupWalkthrough.tsx`, `setup.rs` and the signed opening in `ui/AccountsReports.kt`. Keep signed edits and old payloads unchanged. Preserve zero, card credits, credit limit removal and the corresponding payment category name by ID.
4. Route open, close, reopen, type, archive and payment operations through the 01 edit boundary. Consult 05 on payment-source removal. Include loan, schedule and transfer impacts in one approval. Preserve the existing kind on ordinary edits and recheck eligibility after a tracking type change. Share destinations with the report and register owners.
5. Own sidebar, accounts, `SetupWalkthrough.tsx` and card payment components. Coordinate with 05 before integrating any payment-source removal. Supply call-site patches to 03a for the shared form, 08 for report membership and 06 for the loan entry point. Check both App shortcuts, Setup, Activity, Overview, Register and transfer direction. Preserve explicit off-budget imports and historical wealth access.

## Boundaries

No new account groups in storage. Preserve the Credit Card Payments group in Budget. Keep borrowing and card payment calculations separate. The planner opens only for documented eligible accounts or existing terms that need repair.

## Completion evidence

Return the C01–C06 matrix and X20 on all three clients. Include a screen capture of the sign preview, a filtered report for a non-tracking off-budget source, first-account choices with a card before cash, and proof of preserved membership and account type on Fresh Start.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
