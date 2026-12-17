# Inventory · Visual-observation fixes

[Format](../gemini-localization.md#inventory) · [Tracker](../tracker.md) (V-ios-plural, V-ios-month, V-payoff-month)

Text added or changed by the fixes for the visual capture pass's observations. English only: the
iOS catalog entry below has no other language yet, and translators fill all 13 (Arabic needs all
six plural forms).

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Visual fixes · iPhone and iPad category delete, the list of what uses the category | `ios/UrBudget/Screens/Budget/CategorySheet.swift` `usageText`; catalog key `%lld loans` in `ios/UrBudget/Localizable.xcstrings` | Add the catalog entry with English plural variants: one "%lld loan", other "%lld loans" (the Swift source is unchanged) | How many loans have the category being deleted as their payment category, one item of "It has 5 transactions, 1 loan, its assigned money." Before this entry iOS showed "1 loans". | `%lld`: the number of loans, 1 or more. Plural family: English one/other; Arabic needs zero, one, two, few, many, other | Same meaning as desktop `{count} loan`/`{count} loans` (`CategoryReplacement.tsx`) and Android's usage list. Part of a comma-separated list built by `planningList`. |
