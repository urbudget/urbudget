# 08 · Reports, saved views and read tools

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [4. Spending, register and export contracts](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#reporting) · [3.7 Scoped assistant and MCP reads](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-7) · [8.3 F07 saved transaction views](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-3) · [9.9 Integration across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-9) · [6. Client implementation checklists](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#clients)

**Primary checks** — `F07`, `A4`, `A7`, `A9`, `A21`, `A24`, `A25`, `A32`, `A33`, `A34`, `X11`, `X12`

## Implement exact detail and navigation

Own category, payee and day detail, register filters, saved views, report return, export, scoped assistant and MCP reads. Consume 02's membership, 03a's resolved line pairs and 05's loan quote. Keep PRs #112 and #113 in place.

1. Extract the shared spending visitor. Reconcile totals, contributions, distinct transaction counts and line identity with A4. Preserve signed refunds, archived history, plain buckets, empty intersections and one transaction in multiple rows. Keep default export formats intact.
2. Extend grouped and flat Spending, pinned periods, Activity and register matching. Preserve the exact line selector on both sides of a transfer. Keep temporary report origins independent of saved views. Restore an origin on Back by logical identity with fresh data and current privacy policy.
3. On desktop keep the existing mounted report, protected editor, Back handler, loading slot and focus behavior. On Android retain the existing origin saver and direct Holdings window. On iOS keep existing navigation and pluralized coverage. Add real loan row actions and preserve Balance Sheet cards and Holdings layout.
4. Implement F07 local view serialization, supported native predicates and relative date presets. Closed or hidden history remains accessible. Repair invalid references before widening a result. Verify custom dates, ambiguous old predicates, fresh starts and permanent deletion.
5. Bind scoped CSV, assistant and MCP to the same query, identifiers and consent boundaries. Implement the four approved label reads and update the existing `project_loan` path to 05's projection. No broad label dumps, extra tools or model-authored changes. Preserve the untrusted-input and memo constraints. Include privacy handling for responses, chart controls and exports.

## Boundaries

07 owns Forecast. 03a owns category editing and 03b owns payee settings. Integrate 06’s iOS loan actions in `TransactionsList.swift`. Own assistant reads and tool declarations. Send proposal checks to 01 and bank-text adapter edits to 04. 10 owns display policy. Hand filter and report-origin patches in the desktop and Android register editors to 03a and shell changes to the lead. Verify all three clients after integration.

## Completion evidence

Return the A4 query outputs, scoped CSV and signed line examples. Verify X11 and X12 on the current report stack, exact legacy export, keyboard and mouse Back while editing, iPad panes, restored Android state, saved relative dates and denied or malformed tool inputs.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
