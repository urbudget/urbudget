# Inventory · Visual fixes round 2, iPhone and iPad

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Earlier round](visual-fixes-ios.md) · [Review](../reviews/area6-visual.md)

Text added or changed by the second round of iPhone and iPad fixes from the December re-takes
(Requests 35, 36). No new key: `ios/UrBudget/Localizable.xcstrings` is unchanged, and every
string these fixes show is an existing entry, used with the meaning it already has.

Reused with the same meaning, no catalog change:

- `Filters and actions` (Transactions list, iPad "•••"): now also the menu item's title where a
  narrow bar folds the filter menu into its overflow, beside the filter symbol. It was already the
  button's spoken name.
- `Close account`, `Reopen account`, `Save`, `Cancel` (A6-F6): the close or reopen question, and
  the account form's question before a change, shown as a sheet on an iPad at accessibility text
  sizes, with the same button names as the dialog.
- `Move its history into` (A6-F5): the Delete category row, its value now under it at
  accessibility sizes.
- `Add as the scheduled transaction`, `due %@` (A6-F26): the bank review menu item and its
  subtitle, "Rent · due 5 Jan 2027"; the subtitle now shows in the menu as well.
- `30 days: %@`, `%@ in`, `%@ out` (A6-F53): the Scheduled band, its figures now under its title
  at accessibility sizes.
- `Upgrade %@?`, `Change reconciled entries?`, `Move to the new sync first`,
  `Upgrade this budget`, `Save the change`, `Move to the new sync…` (capture item 9): the edit
  review's question is the bar's title, on two lines if it needs them; its answer is a button
  across the foot of the sheet.

Now unused on iPhone and iPad, left in the catalog with its translations:

- `What to do`: the title of the bank review row's choice picker. The choices are now menu items
  of their own, so the subtitle under "Add as the scheduled transaction" shows.
