# Inventory · Upgrade without asking, new budgets at schema 3

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Plan 5.2](../../../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md#s5-2)

Text changed by the owner's decision of 19 December 2026 (Request 35): a budget's first edit that
needs budget schema 3 / storage protocol 4 commits without asking, after a verified backup, and a
budget the app makes from nothing starts at schema 3. The engine adds no text. It removes the one
message that asked for the upgrade. That message had no translation in any catalog, so no catalog
changes. The clients' upgrade prompt and its own strings (`01.md`, rows 49 to 58 and 90) are
removed by the client change, not here.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Request 35 · edit review, every client | `crates/urbudget-core/src/edit_review.rs` (`confirm_upgrade`), key = English | Remove “This change needs the newer budget format. Older UrBudget apps can't change this budget after it's upgraded. Confirm the upgrade to save it.” | Was returned after the `CONFIRM_UPGRADE: ` code when a save would adopt budget schema 3 without approval. The code and the message are gone: such a save now commits, after a verified backup. Supersedes `01.md` row 9. | None | No catalog had it (missing in all 13), so nothing to delete from a catalog. |
