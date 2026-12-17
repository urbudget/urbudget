# Text inventory · 10 · Hide amounts sweep, desktop (F16, X07; Requests 35, 36)

The sweep added no new text. Every string it uses was already in the code, with the same meaning, and is already listed in [inventory/10.md](10.md). No catalog was edited.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 10 · Quick assign's review, the category delete and replace preview, the review of reconciled entries | Desktop `src/QuickAssign.tsx`, `src/CategoryReplacement.tsx`, `src/EditReview.tsx` `t("Show amounts")` | Reuse "Show amounts" (inventory/10.md, quick toggle row) | The eye on a review of money. It shows that review's figures until the review closes or the window is left. It is the label of an icon button with a pressed state. | None | Same as the sync conflict review's eye and the quick toggle. |
| 10 · Bank file line list, Fix button's tooltip | Desktop `src/import/LineTable.tsx` `t("Reason hidden while amounts are hidden")` | Reuse "Reason hidden while amounts are hidden" (inventory/10.md, bank file line reason row) | The Fix button's tooltip while amounts are hidden. Its tooltip is the line's problem, which can quote a figure. | None | Tooltip. |
