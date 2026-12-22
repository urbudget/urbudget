# 09 · Widgets and weekly reminders

[Assignment board](../../plans/2026-12-17-implementation/README.md) · [Shared build rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#build) · [Acceptance matrix](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#acceptance) · [Commands](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#verification)

**Read for this assignment** — [3.6 Explicit payee choices and import rules](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s3-6) · [8.5 B02, B07, B08 and F19 · One timeline for bills](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-5) · [8.8 F18 · Weekly check-in](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s8-8) · [9.9 Integration across clients](../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s9-9)

**Primary checks** — `B07`, `B08`, `F18`, `F19`, `A22`, `X09`, `X17`

## Implement phone snapshots and reminder scheduling

Own `widgets.rs`, the widget read adapter, WidgetKit, Glance and weekly reminders. Start F18 and cached payload tests immediately. Consume 03a's pair resolver and 03b's configured shortcut choice, 05's occurrences and 07's funding decisions.

1. Add the optional window and backward-compatible fields in section 8.5. Update the full, background and refresh queries. Replace fixed week wording with the chosen warning window. Keep timeline reload separate from generation and require a fresh snapshot after a setting changes. Identify the present budget, day and preference version. Never display a late result from another budget.
2. Preserve original dates and known funding. Compute eligible warnings before per-schedule, Coming up and warning cutoffs. Distinguish remaining bills from remaining warnings. Keep counts accurate with a disabled switch, 14-day horizon and a fresh month. Add navigation for remaining items and exact loan and schedule occurrences. Reserve no money locally.
3. Add planned obligations and linked transfers once to Coming up, agenda, calendar, shortfalls and relevant Goal surfaces. Preserve the existing widget privacy setting. Support old snapshots whose clamped dates cannot prove lateness. Verify the usual shortcut displays and rechecks an explicit pair. Stale choices can only fall back to the intended parent.
4. In iOS check-in and Android `Guide.kt` and `WeeklyReminder.kt`, persist the chosen ISO day and local time. Map calendar indices, replace stale work, honor existing enable bits, exercise permission and clock changes, and keep at most one pending request. Allow iOS to resolve skipped or repeated hours for its repeating calendar trigger. Recheck before delivery and honor cancellation. Keep the independent weekly assistant note unchanged.

## Boundaries

Complete F18 and old/new payload fixtures independently of the funding engine. Finish all widget screens before the Gemini pass and 10's final audit. The reminder must work without any loan or label. Short-bill window controls are per phone. Preserve accessibility on depleted or unknown cash, long translations and masked widgets. Never upgrade a budget from a background refresh.

## Completion evidence

Return old/new snapshot decoding tests, nudge counts before and after all three limits, Dec 30 to Jan 1 funding, 3/7/14 day boundaries, an archived shortcut and independent widget privacy. Demonstrate a timezone change while the app is closed, a DST transition, a disabled reminder and a single notification after restart.

Run the relevant section 12 checks. Report changed files, fixture results, remaining dependencies, unrun checks and defects. Implement accessibility and masking now. Supply draft English and the [text inventory for Gemini](../../plans/2026-12-17-implementation/gemini-localization.md#inventory). Gemini owns final English and all translations after integration. Leave translated catalogs to that pass.
