# Inventory · Subcategory rows on the Android budget

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Spec](../../../plans/2026-12-17-implementation/subcategory-budget-rows.md)

Request 35, the owner's decision of 18 December 2026: subcategories show as rows under their category on the budget, on phones, tablets and folds. This file lists the text the Android rows add.

Every string is draft English, in `android/app/src/main/res/values/strings.xml` only. No other language's file was edited. The new keys join the expected failures of `StringResourcesTest.everyStringIsTranslated` and lint's `MissingTranslation`.

Reused with the same meaning, so not listed below:
- `subcategory_show` ("Show subcategories of %1$s") and `subcategory_hide` ("Hide subcategories of %1$s"): the chevron before a category's name, as on the category list's button.
- `subcategory_count` (plurals, "%1$s subcategory"): the chevron's spoken state.
- `subcategory_none` ("No subcategory"): the row for the category's spending with no subcategory.
- `subcategory_archived` ("Archived"): under an archived subcategory's name, when it spent this month.
- `subcategory_rename`, `subcategory_archive`, `subcategory_restore` ("Rename %1$s", "Archive %1$s", "Restore %1$s"): a subcategory row's long-press menu.
- `subcategory_new` ("New subcategory"), `subcategory_name` ("Subcategory name"), `common_add` ("Add") and `subcategories_explain`: the sheet that adds one from the budget.
- `subcategory_added`, `subcategory_renamed`, `subcategory_archived_done`, `subcategory_restored_done`: the messages after each action, as in Settings.
- `common_open_named` ("Open %1$s") and `common_actions_for` ("Actions for %1$s"): spoken for a row's tap and long press.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Request 35 · budget, subcategory rows (Android) | `strings.xml` `subcategory_add`. Used in `ui/SubcategoryBudgetRows.kt` and `ui/BudgetScreen.kt` `CategoryLine` | Add "Add subcategory" | Two places. The last row under an open category's subcategories, after a "+" icon. And the only item of a category row's long-press menu, which is how a category gets its first subcategory. Either opens a small sheet with a name field and Add. | none | A button label: short. Same "subcategory" term as Settings' Subcategories. |
| Request 35 · budget, subcategory rows (Android) | `strings.xml` `subcategory_add_to`. Used in `ui/SubcategoryBudgetRows.kt` `AddSubcategoryLine` | Add "Add a subcategory to %1$s" | Spoken only (TalkBack), for the "Add subcategory" row, so it says which category it adds to. | `%1$s`: the category's name, as the person wrote it | Not shown on screen. |
| Request 35 · budget, subcategory rows (Android) | `strings.xml` `subcategory_row_spent`. Used in `SubcategoryRows.figure` | Add "Spent %1$s" | A subcategory row's figure, at the row's end where its category's figures sit, in a secondary style: what lines with that subcategory spent this month. Negative when refunds were more than purchases ("Spent -$20.00"). Not an Available amount: only the category is funded. Masked like every amount when amounts are hidden ("Spent •••"). | `%1$s`: money | Very short: it shares a phone row with the subcategory's name, and goes under it at large text. |
| Request 35 · budget, subcategory rows (Android) | `strings.xml` `subcategory_row_spent_in`. Used in `SubcategoryRows.spoken` | Add "spent %1$s in %2$s" | Spoken only, after the row's name: "Produce, spent $95.00 in December 2026, subcategory of Groceries". | `%1$s`: money, or "Amount hidden" while amounts are hidden. `%2$s`: the month and year, as the budget names it ("December 2026") | Lower case in English because it follows the name in one spoken sentence. |
| Request 35 · budget, subcategory rows (Android) | `strings.xml` `subcategory_of`. Used in `SubcategoryRows.spoken` | Add "subcategory of %1$s" | Spoken only, last for a subcategory row, saying whose subcategory it is. | `%1$s`: the category's name | Lower case in English, as `subcategory_row_spent_in`. |
