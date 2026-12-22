# Inventory · Subcategory rows in the budget, iPhone and iPad

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Spec](../../../plans/2026-12-17-implementation/subcategory-budget-rows.md)

Text added by subcategories showing as rows under their category in the budget (Request 35, the
owner's decision of 18 December). English only: the 6 new entries in
`ios/UrBudget/Localizable.xcstrings` have no other language yet, and translators fill all 13.
The wording is Android's (`inventory/subcategory-rows-android.md`), so both apps say the same.
Reused keys are listed after the table.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Request 35 · iPhone and iPad budget, the row at the end of an open category's subcategories; the Add subcategory sheet's title | `ios/UrBudget/Screens/Budget/SubcategoriesView.swift` `SubcategoryRows.lines`, `AddSubcategoryForm`; key `Add subcategory` | Add "Add subcategory" | A row under an open category, after its subcategories, with a plus: a tap opens a small sheet titled the same, with a name field and Add, which adds a subcategory to that category. | None | Row label, indented under the category; also the sheet's navigation bar title. Same meaning as the desktop's and Android's "+ Add subcategory". |
| Request 35 · iPhone and iPad budget, a category's long-press menu | `ios/UrBudget/Screens/Budget/BudgetView.swift` `categoryMenu`; key `Add subcategory…` | Add "Add subcategory…" | A menu item on every ordinary spending category (not card payments): opens the Add subcategory sheet. How a category gets its first subcategory from the budget. | None | Menu item beside "Move to group…"; the ellipsis says a sheet follows. |
| Request 35 · iPhone and iPad budget, the Add subcategory row, VoiceOver | `SubcategoriesView.swift` `SubcategoryRows.spoken`; key `Add a subcategory to %@` | Add "Add a subcategory to %@" | What VoiceOver reads for the "Add subcategory" row, so it says which category it adds to. Android's `subcategory_add_to`. | `%@`: the category's name, as the person wrote it | Spoken only. |
| Request 35 · iPhone and iPad budget, a subcategory row's figure | `SubcategoriesView.swift` `SubcategoryRows.figure`; key `Spent %@` | Add "Spent %@" | A subcategory row's figure (and No subcategory's), at the row's end where the category's figures sit, in a secondary style: what lines with that subcategory spent this month. Negative when refunds were more than purchases ("Spent -$15.00"). Not an Available amount: only the category is funded. Masked like every amount while amounts are hidden ("Spent •••"). None while the month is being read. Android's `subcategory_row_spent`. | `%@`: money | Very short: it shares a phone row with the subcategory's name, and goes under it at large text. |
| Request 35 · iPhone and iPad budget, a subcategory row, VoiceOver | `SubcategoryRows.spoken`; key `spent %@ in %@` | Add "spent %1$@ in %2$@" | Spoken only, after the row's name: "Produce, spent $95.00 in December 2026, subcategory of Groceries". Android's `subcategory_row_spent_in`. | `%1$@`: money, or "Amount hidden" while amounts are hidden. `%2$@`: the month and year ("December 2026") | Lower case in English because it follows the name in one spoken sentence. |
| Request 35 · iPhone and iPad budget, a subcategory row, VoiceOver | `SubcategoryRows.spoken`; key `subcategory of %@` | Add "subcategory of %@" | The end of what VoiceOver reads for a subcategory row: which category it belongs to. Android's `subcategory_of`. | `%@`: the category's name, the person's own text | Spoken only, after a comma; lower case. |

Reused with the same meaning, no catalog change:

- `No subcategory`: the row for a category's spending this month with no subcategory, under its subcategories.
- `Archived`: under the name of an archived subcategory's row, shown while it has spending this month; and in its spoken text.
- `Show subcategories of %@`, `Hide subcategories of %@`: the spoken names of a category's chevron, as the category picker's.
- `%lld subcategories`: the chevron's spoken value, as the category picker's.
- `Rename %@`, `Archive %@`, `Restore %@`: a subcategory row's long-press menu, the Subcategories settings' own button names ("Rename Produce"), as Android's menu.
- `Subcategory name`, `Add`, `Every subcategory spends from %@: its money, target and Available stay the category’s.`: the Add subcategory sheet's field, button and footer.
- `Rename subcategory`, `Name`, `Cancel`, `Save`: the rename alert, the settings' own.
- `Added %@ to %@.`, `Renamed to %@.`, `Archived %@.`, `Restored %@.`: the messages after each action, the settings' own.

Not translated on purpose: a closed category shows "· 2" after its name (a middle dot and a
number in Western digits, as the app writes counts), built in code with no words.
