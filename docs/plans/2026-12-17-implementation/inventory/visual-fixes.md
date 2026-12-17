# Inventory · Visual-observation fixes

[Format](../gemini-localization.md#inventory) · [Tracker](../tracker.md) (V-ios-plural, V-ios-month, V-payoff-month)

Text added or changed by the fixes for the visual capture pass's observations. English only: the
iOS catalog entry below has no other language yet, and translators fill all 13 (Arabic needs all
six plural forms).

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Visual fixes · iPhone and iPad category delete, the list of what uses the category | `ios/UrBudget/Screens/Budget/CategorySheet.swift` `usageText`; catalog key `%lld loans` in `ios/UrBudget/Localizable.xcstrings` | Add the catalog entry with English plural variants: one "%lld loan", other "%lld loans" (the Swift source is unchanged) | How many loans have the category being deleted as their payment category, one item of "It has 5 transactions, 1 loan, its assigned money." Before this entry iOS showed "1 loans". | `%lld`: the number of loans, 1 or more. Plural family: English one/other; Arabic needs zero, one, two, few, many, other | Same meaning as desktop `{count} loan`/`{count} loans` (`CategoryReplacement.tsx`) and Android's usage list. Part of a comma-separated list built by `planningList`. |
| Visual fixes · iPhone and iPad category delete, figures heading | `CategorySheet.swift` `figures`; existing key `Before and after, %@` | Unchanged English; the month now carries its year | Heading of the before-and-after figures. The month is now the engine's `summaryMonth` (this month, or a later month the delete moves), not the rollover after it: "Before and after, December 2026" on 17 December, where it read "Before and after, January". | `%@`: month and year from `Dates.monthLabel` (was the month name alone, `Dates.monthName`) | As Android's `category_delete_figures` ("%1$s": month and year). |
| Visual fixes · desktop category delete, figures table | `desktop/src/CategoryReplacement.tsx`; existing key `Before and after, {month}` | Unchanged English; `{month}` is now a month name and year | Accessible name of the figures table, now of the engine's `summaryMonth`: "Before and after, December 2026" where it was "Before and after, 2027-01" on 17 December. | `{month}`: month and year from `monthName` (was `YYYY-MM`) | Table label, read by screen readers. |
| Visual fixes · Android category delete, figures heading | `android/…/ui/CategoryReplacement.kt`; existing `category_delete_figures` | Unchanged English and arguments | The month shown is now the engine's `summaryMonth`: "Before and after, December 2026" on 17 December, where it was "Before and after, January 2027". | `%1$s`: month and year | None new. |
