# 04 · Bank files, SimpleFIN and Android messages

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [3.6 Explicit payee choices and import rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-6) · [8.1 Entry and import corrections](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-1) · [8.5 B02, B07, B08 and F19 · One timeline for bills](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-5) · [9.5 Timeline and projection](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-5) · [9.9 Integration across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-9)

**Primary checks** — `B03`, `A17`, `A18`, `A31`, `X05`, `X16`

## Implement review and apply

Own full and compact import review, bank files, SimpleFIN, IBKR, Android SMS and refund offers. Start with the 01 shape and B03 fixtures. Integrate 03a’s SMS picker and agree on merchant evidence with 03b and on partial payments with 05 before binding a schedule.

1. Keep candidate search and near-currency handling intact. Add the explicit suggestion, candidate ID and reason on each row. Reuse the candidate pool. Implement the 0–3 day corroborated policy in section 8.1. Test equal amount with an unrelated store, a supported rename, a known posted schedule, two possible matches and competing rows. Never equate a transaction-ID alias with a merchant.
2. Preserve existing duplicate and transfer checks. Use the desktop review control already present. Trace Android’s file, `BankConnectionsScreen.kt`, `InvestmentsScreen.kt` and `SmsAnalysisReview.kt` callers. Revalidate the saved leg and the user's explicit choice against the current revision. Require Add, Match or Skip for unresolved cases. Update desktop defaults, `BankReview.swift`, `EditorPreparation.kt` and `smsDecision` plus native, SimpleFIN, IBKR and assistant adapters. Keep unsupported suggestions reviewable. Verify that no native path expands pooled arrays.
3. Add the reviewed SMS wrapper, decision object and separate local overrides. Show the actual label choice before submit, allow parent only, and keep strict analysis and learning parent-only. Restore the correct choice after regrouping, sorting and partial submit. Preserve a valid batch when a child goes stale. Mark its fallback in the local result. A missing parent remains an error.
4. Apply 03b's explicit rule and refund evidence with 03a's validated resolver to additions. Preserve existing pairs on matches. Define refund evidence from the authoritative purchase set. Match existing transactions and confirm unentered schedule links separately. Ask 05 for coverage and cost reconciliation on the entire batch before writing. Trigger the seven-day cross-month installment review only after confirming payment evidence. A bank candidate’s three-day default does not allocate an installment. Apply the F05 diff even to a chosen transfer conversion.
5. Test statement charges before and after transfers, a later bank row for an SMS payment, imports from both sides of a transfer and a second import with the same identity. Never generate a new estimate for a component already covered by a bank entry.

## Review handoff

Use [the shared picker](03-transaction-entry.md) and [rule evidence](03b-rules-and-reimbursements.md). Pass the saved transaction ID, optional `legId` and revision to the owner of the remap preview. A legacy `splitIndex` is valid only at its originating revision. Refresh on change. Read prior wording from `importedPayee` or the receiving side’s `transferImportedPayee` where present. Test review restoration and a reordered split after preview.

## Boundaries

Own `assistant/sms.rs`. Keep its existing payees-only `payee_history` schema and enforce it at dispatch when 08 expands the general tool. Reject extra arguments. Do not expose labels to SMS analysis or store a learned child. 05 owns charge generation and the schedule cursor. 03b owns rule settings. Continue supporting legitimate manual picks even when the suggested decision is Review.

## Completion evidence

Return the default and final action for each row at offsets 0, 1, 3, 4, 10 and 11 days through full and compact clients. Prove the 210/120 balance example, no second debit on retry and one interest charge in X05. Include the updated single-candidate assertions on both phones.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
