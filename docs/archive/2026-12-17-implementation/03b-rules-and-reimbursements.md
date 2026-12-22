# 03b · Payee rules, refunds, reimbursements and conversion

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [3.4 Reimbursement](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-4) · [3.5 Replacement](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-5) · [3.6 Rules and imports](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-6) · [5.1 Merge](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s5-1) · [6. Client checklists](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#clients)

**Primary checks** — `A5`, `A6`, `A10`, `A13`, `A14`, `A23`, `A27`, `A28`, `A30`, `X04`

## Implement the operations that use a resolved pair

Use 01's guard, [03a's resolver](03-transaction-entry.md), 05's linked-loan impact and 07's target contract. Begin with isolated reimbursement and rule fixtures. Coordinate `workflows.rs` changes with 03a and the merge policy with 01.

1. Implement payee default, rename and rule-save commands with pair-safe merging. Separate explicit selection, learned parent, suggestion and deliberate clear. Replace direct edits in payee settings on all clients. Use the same Rust reapply logic for counts, affected records and final apply.
2. Give 03a the saved-default result and provenance. Give 04 the winning pair, normalized merchant evidence and eligible refund detail from the agreed original purchase set. Give 09 the explicit shortcut pair. A refund, unresolved rule child or saved match can never invent a category or link.
3. Own `reimburse.rs` and the reimbursement editors. Implement largest remainder, stable line order, per-category fallback, deposit identity, re-preview after a coded stale result and undo. Never send a structured preview through the rejected write. Preserve existing split metadata.
4. Own replacement and conversion through a shared Rust action, including setup and deletion paths. Preview source and target assignments, reserves, archived definitions, defaults, templates, settings and loan links. Coordinate with 02 for setup and 07 for the Budget screens. Require separate consent for an added shared funding member. Apply once through 01.
5. Compare ordinary replacement with identical replacement plus a child. Preserve eligible history, valid defaults, references and exported totals. Include the 08 saved-view repair path. Never infer installment evidence from reclassification.

## Completion evidence

Return the A13 counts across four paths, both sides of reimbursement rounding, 98/99/100-line deposit cases and a rejected stale confirmation on mobile and Tauri. Prove A27 and X04 before/after totals, conversion rollback and one-step undo. Verify that 04 and 09 consume the same configured pair without importing a learned child.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
