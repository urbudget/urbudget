# 03a · Subcategories, split identity and entry

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [3.1–3.3 Storage and editors](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-1) · [3.6 Payee choice](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-6) · [8.1 Payee corrections](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-1) · [6. Client checklists](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#clients) · [Payment ownership](../../plans/2026-12-17-implementation/loan-records.md#ownership)

**Primary checks** — `B01`, `B04`, `A1`, `A2`, `A3`, `A8`, `A16`, `A20`, `A26`, `A36`

## Implement definitions and the saved line

Use 01’s validation envelope, 02’s account order and 05’s remap preview. Publish a pure definition resolver and selectable-pair type before integrating screens. Boundaries, new-ID generation and archival must agree on all platforms.

1. Implement the optional definition list, active and historical resolution, ID limits and lifecycle. Supply validation and Fresh Start helpers to 01. Never allocate a second envelope or change a parent summary when a label alone changes.
2. Start B01/B04 in the same change on inline and full desktop, phone transaction forms and iOS schedule editing. One indexed suggestion source must return no suggestion as an explicit result. Distinguish suggested, manual, preset, existing and split states through restored drafts. Clear stale auto-fills without opening a picker. Cover typing, picker selection, deleting a name, reversing direction, background restoration and Save & add another.
3. Preserve split IDs, bank ownership, repayment and loan facts when editing, moving and collapsing lines. Integrate 05's remap preview. Keep new or duplicated legs distinct. Preserve unknown fields. Handle direct category edits, category-only bulk, setup, templates and assistant proposals.
4. Own editor portions of `forms.tsx`, `TransactionRow.tsx`, `TransactionsScreen.kt`, `ScheduleEditor.swift` and `TransactionEditor.swift`. Keep one owner for loan evidence in either transfer shape. Require the explicit 05 remap preview before moving a header allocation to a split or collapsing a split cost.
5. Give 03b the validated parent/child resolver and pair type. Receive saved-default provenance and rule evidence back. Give 04 the review-only picker callback for `TransactionDialog.extraFields`. It must represent untouched, explicit parent-only and explicit active ID. Keep private analysis and the client draft separate.
6. Hand 08 the A4 fixture, resolved IDs and revision-scoped line selectors. Coordinate shared register controls with 08 and category panels with 07. Route proposal checks through 01. Keep rule-settings UI, conversion and reimbursement with [03b](03b-rules-and-reimbursements.md).

## Completion evidence

Return balances and reserves for A2 and A3. Show split identity after collapse, a restored iOS schedule draft, a manual selection surviving a payee edit and a rejected crossed pair. Exercise the picker with 04 and a conversion remap with 03b and 05.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
