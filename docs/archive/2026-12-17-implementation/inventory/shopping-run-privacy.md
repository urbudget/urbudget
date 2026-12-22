# Text inventory · Shopping run privacy (Requests 35, 36)

**No new, changed or removed strings.** No catalog was edited: `ios/UrBudget/Localizable.xcstrings` and `android/app/src/main/res/values/strings.xml` are unchanged.

The shopping run now reuses existing words in new places. The rows below are for Gemini's context check only: each keeps its existing meaning, and none needs a new translation.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Shopping run · iPhone Live Activity, Lock Screen and StandBy headline, expanded Dynamic Island trailing side | iOS `Widgets/WidgetViews.swift` `ShoppingRunWords.standing`: "Overspent", "On track", "Fully spent", "Nothing assigned" | Reuse (existing widget keys, unchanged) | Shown in place of the amount left when Settings › Widgets › "Show colours without amounts" is on. Over-budget is red, the others green. The same words the widgets use for a category without figures. | None | One line, large bold type, shrinks to 60% before it truncates. The expanded Dynamic Island's trailing side is narrow. |
| Shopping run · iPhone Live Activity, Lock Screen and StandBy caption | iOS `Widgets/WidgetViews.swift` `ShoppingRunFigures`: "left of %@", "Ended" | Reuse (unchanged; the code moved from `UrBudgetWidgets.swift`) | Same as before. "left of %@" is now left out when the run has no figures. | `%@` is the assigned amount | One line. |
| Shopping run · Android notification text, and the public version the lock screen shows | Android `widgets/WidgetWork.kt` `shoppingRunContent`, via `categoryStatusWord` in `widgets/Widgets.kt`: `widget_status_overspent`, `widget_status_needs`, `widget_status_on_track`, `widget_status_empty` | Reuse (existing keys, unchanged) | The notification's text on the lock screen while the phone hides sensitive content, and its only text with "Show colours without amounts" on. The same words the Left to spend widget shows for that category without figures. | None | One line of notification text. |

## English to look at (lead)

- Settings › Widgets: "Hide amounts while locked" ("On the Lock Screen and in StandBy, until you unlock your device") and "Show colours without amounts" ("Widgets show how each category is doing, with no figures"). These two switches now also govern the shopping run (iPhone Live Activity; on Android only the second, plus the phone's own lock-screen setting). The descriptions name widgets only. Gemini's English pass decides whether to mention the shopping run. It's a wording change, so the owner's decision stands either way. iOS `Widgets/WidgetSettingsView.swift:53-54`; Android `ui/WidgetSettings.kt`.
