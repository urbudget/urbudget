# 10 · Amount privacy and accessible reveal

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [8.7 F16 · Hide amounts](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-7) · [10. Quality across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#quality) · [6. Client implementation checklists](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#clients)

**Primary checks** — `F16`, `X07`

## Implement the presentation policy

Own the device-local amount preference, rendering helpers, lifecycle protection and end-to-end privacy review. Start independently at baseline. Publish masked, revealed and accessible examples for each platform before feature views land.

1. Load the preference before the first frame. Add an app-level toggle named **Hide amounts in the app** and a deliberate per-field, response or review reveal. Remask on background, close or budget switch. Keep the active window and hidden report snapshots consistent without modifying the budget.
2. Provide policy-aware controls and formatters in React, SwiftUI and Compose. Remove hidden values from accessible text, live regions, chart hover state, copy actions, titles, keyboard focus and previews. Replace generated prose or withhold the whole block. Block an assistant Markdown stream before first render while hidden. Preserve the user's own notes and the documented free-text warning.
3. Review Rust-generated guide explanations, money movement history, reconciliation text, conflict summaries, bank and SMS notes, charts, assistant and account cards, exports and widgets with the responsible owners. Mask typed values before passing them into third-party components. Never attempt to filter arbitrary financial prose with a digit expression.
4. Protect recent-app previews and inactive windows with a neutral cover. Exercise Android app switching, screenshot and screen-sharing behavior, desktop multi-window transitions, iPad resumption and native modals. Keep widget-lock behavior independent. Warn before exporting true amounts and preserve exact file contents.
5. Run the last privacy audit after every surface, including widgets, is integrated and Gemini has finished the English and localization pass. Recheck any subsequent text change before signing off. Use distinctive synthetic amounts and localized variants to scan rendered and accessible output. Include stale callbacks, streaming chunks, hidden reports and loading placeholders. File correction patches with the owning surface and rerun after integration.

## Boundaries

Do not change ledger values, assistant permissions, calculations or stored messages. Other owners implement policy calls in their screens. This assignment provides the common components, tests and final independent inspection.

## Completion evidence

Return a platform matrix of visible text, accessibility, hover, background, reveal, editor exit, copy and export for X07, X11, X12 and the new review screens. Demonstrate that amounts in files remain accurate, widget behavior is unchanged and toggling visibility produces no sync.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
