# Inventory · Target changes from a later month, engine (Request 59)

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Contract](../../../plans/2026-12-17-implementation/target-changes.md) · [Report](../reports/target-changes-engine.md)

New English in the Rust engine for target changes from a later month: four errors of the
`setTargetChange` action and one stop of the target form's tour. Every row is an addition;
no existing key changed meaning or wording. Rust uses `t!` with the English as the key. No other
language was added or changed: the 13 translated catalogs in `crates/urbudget-core/src/i18n/` were
not edited, so these keys are among the expected failures of `i18n::tests::every_message…` until
translation. The errors use `t!`, the tour stop `tr` (Learn's text); both look the English up as
the key.

Terms: a "target" is a category's funding target. A "change" is a target that takes over from a
later month on ("From January 2027: 1,650.00 each month"); the months before it keep the target
they had. "This month" is the budget's current month (today's), not the month the editor shows.
"The month its target starts" is the first month of the category's own target (its start month,
Request 58).

The engine also reuses three existing messages for these actions, unchanged: "Category not
found.", "Choose a valid month." and "Enter a positive amount.", and, for a goal it can't read,
"Category “{name}” ({id}) has invalid target field {field}.".

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Request 59 · Rust errors | `crates/urbudget-core/src/target_changes.rs` `set` (the `setTargetChange` workflow action) `t!("A loan's plan sets this target, so it can't change from a later month.")` | Add | Saving a change from a later month on a category whose target is a linked loan goal: the loans' payoff plans say what it asks for, so there is no amount to change. The apps hide "Change from a later month…" there, so this shows only if a stale screen sends it. | None | Error line under the target editor's fields |
| Request 59 · Rust errors | `target_changes.rs` `set` `t!("This category has no target to change from a later month.")` | Add | Saving a change on a category with no target of its own (no amount and no kind), or on a credit card payment category, whose target is the card's debt. Seen when another device removed the target meanwhile. | None | Error line under the target editor's fields |
| Request 59 · Rust errors | `target_changes.rs` `set` `t!("A change can only start after this month.")` | Add | Adding a change whose From month is this month or earlier. A change already saved for a month can still be edited once that month has come; this is only for a new one. Example: on 18 December 2026, From December 2026 is refused and From January 2027 is fine. | None | Error line under the From month field. "This month" is today's month. |
| Request 59 · Rust errors | `target_changes.rs` `set` `t!("A change can only start after the month its target starts.")` | Add | Adding a change whose From month is not after the month the category's own target starts (a target set to start later, Request 58). Example: a target starting in March 2027 takes changes from April 2027. | None | Error line under the From month field |
| Request 59 · Learn, target form tour | `crates/urbudget-core/src/guide/content.rs` `forms`, the `target` form's stop `changes`: `tr("A change from a later month gives the target a new amount from that month on; earlier months keep the target they had. An older UrBudget shows the earlier target in those months.")` | Add | The target form's "?" tour, at the "Change from a later month…" control and the changes ahead under the fields. It says what a change does and that an app from before this feature (an older UrBudget, one not yet updated on another device) still shows the earlier target in the months a change covers. Every app shows it; an app without the control leaves the stop out. | None | A tour stop: two short sentences at most |
