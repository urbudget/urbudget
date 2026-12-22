# Text inventory · Visual re-takes, round 2, desktop (A6-F12; Requests 35, 36)

**No new, changed or removed strings.** No catalog was edited. The fixes are layout only (`desktop/src/budget.css`, `desktop/src/pages.css`, and the rule editor's column widths in `desktop/src/PayeesPage.tsx`).

One constraint changed for existing text: the budget row's status no longer cuts with "…". It wraps onto more lines and its row grows. The row below is for Gemini's context check. It updates the constraint in [inventory/visual-fixes-desktop.md](visual-fixes-desktop.md) (A6-F12 rows) and applies to every budget row status. No key's meaning changes and none needs a new translation.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Visual · Budget row status beside the Assigned column: what a target still needs and by when, overspending, "Needs a category" | `desktop/src/CategoryRow.tsx` `targetText` and the row's status, for example `{amount} more needed, past due since {date}`, `{amount} needed, past due since {date}`, `{amount} more needed by the {day}`, `{amount} overspent` | Reuse (existing keys, unchanged) | Unchanged | Unchanged | Was "one line in the budget row, cut with … when narrow". Now wraps in its column at 12 px, right-aligned with lines of even length. The column is about 112–200 px, or less beside a long category name in a narrow window. Its row grows only when the text needs more than one line. Short is still better: a long status makes its row taller than the others. |
