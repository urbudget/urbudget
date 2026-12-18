# Inventory · Target changes from a later month, iPhone and iPad

[Format](../gemini-localization.md#inventory) · [Spec](../target-changes.md)

Text added by the target editor's changes from a later month (Request 59, the owner's decision of
18 December). English only: the 14 new entries in `ios/UrBudget/Localizable.xcstrings` have no
other language yet, and translators fill them in all 13 languages. Every one is in
`ios/UrBudget/Screens/Budget/CategorySheet.swift` (`TargetEditor`) unless the row says otherwise.
Reused keys are listed after the table.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Request 59 · a category's target page, under the fields | `TargetEditor.changesSection`; key `Change from a later month…` | Add "Change from a later month…" | A row with a calendar symbol that opens a page for a new change: the same target fields, prefilled with the month's target, and a From month. Saving makes the target different from that month on; earlier months keep theirs. Not offered on a loan's payoff plan or a card payment's target. | None | Row label in a form; the ellipsis says a page follows. Same words as the desktop's and Android's button. |
| Request 59 · the new change's page | `TargetEditor` `.navigationTitle`; key `Change from a later month` | Add "Change from a later month" | The navigation bar title of the page above. | None | Inline bar title between Back and Save on a phone: keep it short. Where the bar is narrow (an iPad's column) it takes two lines, then a size smaller. |
| Request 59 · a category's target page | `TargetEditor.changesSection`; key `Changes ahead` | Add "Changes ahead" | The heading over the list of the target's changes that start after the month shown, one row each ("From February 2027 · $1,650.00 · Set aside each month"). Shown only when there are any. | None | Form section header (small capitals in English). |
| Request 59 · the target page of a change, or one opened from Changes ahead | `TargetEditor`; key `Remove this change` | Add "Remove this change" | A red button at the bottom of a change's page. Removes only that change: the target before it carries on in its months, and the other changes stay. Undo in the message after. | None | Destructive button label. |
| Request 59 · removing the whole target, confirmation title | `TargetEditor`; key `Remove the target for %@?` | Add "Remove the target for %@?" | Asked before Remove target when the target has changes from later months (with none, the target goes at once, with Undo). The desktop's title. | `%@`: the category's name, as the person wrote it | Action sheet title (a popover on iPad). |
| Request 59 · removing the whole target, confirmation message | `TargetEditor`; key `Its %lld changes ahead are removed too. You can undo this.` | Add plural: one "Its %lld change ahead is removed too. You can undo this."; other "Its %lld changes ahead are removed too. You can undo this." | Under "Remove the target for Rent?": how many changes from later months are removed with the target. The desktop's sentence, with the iPhone's usual "You can undo this." | `%lld`: the number of changes, 1 or more | Plural family: all six Arabic forms needed. Western digits. |
| Request 59 · the new change's From month | `ios/UrBudget/Core/TargetChanges.swift` `TargetChanges.refusal`; key `A change can only start after this month.` | Add the same (the engine's error, target-changes-engine.md) | Under the From row in warning colour, and as the error if Save is tapped: the month picked is this month or earlier. "This month" is today's month. The engine refuses it in the same words, so the app says it first. | None | One short sentence under a form row. |
| Request 59 · the new change's From month | `TargetChanges.refusal`; key `A change can only start after the month its target starts.` | Add the same (the engine's error) | As above, when the category's own target starts later than this month (Request 58) and the month picked isn't after that start. | None | One short sentence under a form row. |
| Request 59 · the new change's From month | `ios/UrBudget/Core/TargetChanges.swift` `TargetChanges.refusal`; key `Choose a month after %@.` | Add "Choose a month after %@." | Under the From row in warning colour, and as the error if Save is tapped, when the page was opened on a later month than this one (March 2027, say) and the month picked isn't after it: a new change starts after the month it was opened on. | `%@`: a month and year ("December 2026") | One short sentence under a form row. |
| Request 59 · the new change's From month | `TargetChanges.refusal`; key `The target already changes from %@. Open that change under Changes ahead to edit it.` | Add the same | Under the From row and as Save's error: the month picked already has a change; that one is edited from its row under Changes ahead instead. | `%@`: a month and year ("July 2027") | Footnote under a form row; wraps. "Changes ahead" is the heading above. |
| Request 59 · the new change's page, Save with no amount | `TargetEditor.save`; key `Enter a target amount.` | Add "Enter a target amount." | Error shown in the form when Save is tapped with 0. | None | Form error line. |
| Request 59 · a change's page, Save with no amount | `TargetEditor.save`; key `Enter a target amount, or remove this change.` | Add the same | Error shown when a change is saved with 0: the change's page offers Remove this change instead. Matches the existing "Enter a target amount, or remove the target." | None | Form error line. |
| Request 59 · message after saving a change | `TargetEditor.save`; key `Set the %@ target from %@ to %@.` | Add "Set the %1$@ target from %2$@ to %3$@." | Shown at the bottom of the screen after a change is saved, with Undo: "Set the Rent target from January 2027 to $1,650.00." | `%1$@`: the category's name, as the person wrote it. `%2$@`: a month and year. `%3$@`: money (masked while amounts are hidden) | Toast; one line where it fits. |
| Request 59 · message after removing a change | `TargetEditor.removeChange`; key `Removed the %@ target change from %@.` | Add "Removed the %1$@ target change from %2$@." | Shown after a change is removed (from its page, or with a swipe on its row under Changes ahead), with Undo: "Removed the Rent target change from January 2027." | `%1$@`: the category's name. `%2$@`: a month and year | Toast. |

Reused with the same meaning, no catalog change:

- `From`: the new change's month row, which opens the month grid (as the loan planner's and Reports' From month).
- `From %@`: above the fields of a change's page ("From January 2027": the change applies from that month), and the title of each row under Changes ahead. The catalog's note says "Date filter: from a day"; here it's a month, with the same meaning.
- `Remove target`: the whole target's button, and the confirmation's button.
- `Remove`: a change's swipe action under Changes ahead.
- `Edit target`: the bar title of a change's page, as of the target's.
- `Set the %@ target to %@.`, `Removed the %@ target.`, `Enter a target amount, or remove the target.`, `Starts`: the category's own target, as before.

The help on what a change does is the engine's: the target form's tour has a stop, `changes`
(`crates/urbudget-core/src/guide/content.rs`, inventory/target-changes-engine.md), which the
iPhone and iPad tour shows at "Change from a later month…". The app adds no help line of its own.
