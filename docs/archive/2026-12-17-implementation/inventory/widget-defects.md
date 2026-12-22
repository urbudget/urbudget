# Text inventory · Widget defects from Brief 09 (Requests 35, 36)

[Format](../../../plans/2026-12-17-implementation/gemini-localization.md#inventory) · [Report that found them](../reports/09-wave1.md#9-defects-found-elsewhere)

The all-clear line on Needs you (both phones) and Month (Android) now says only what the nudges switched on in Settings › Widgets looked at: overspending, the short bills of the warning window, both, or neither. Two new phrases cover the cases with one switch off; with both off, Needs you shows "All clear" alone and Android's Month shows "All clear". The window named is the one the nudges looked at: the setting, or the narrower of the setting and the file's own until the app writes the file again.

New English is in the `<!-- Brief 09 -->` block of `android/app/src/main/res/values/strings.xml` (after `widget_all_clear_window`) and in an English-only block before the last entry of `ios/UrBudget/Localizable.xcstrings`. Nothing is translated. Coming up's date filter on Android (the second defect) changes no text.

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 09 · Needs you, all clear, bill nudges off (iPhone) | `ios/UrBudget/Widgets/WidgetModel.swift` `WidgetContext.allClearDetail`, shown by `WidgetViews.swift` `NeedsYouView`; new key `Nothing overspent.` | Add "Nothing overspent." | Under "All clear" on the small Needs you widget when nothing needs the person, the "Overspending" nudges are on and "Bills that are short" is off, so no bill was checked. | None | Up to three lines at 12 pt in a small widget. Must not mention bills. |
| 09 · Needs you, all clear, overspending nudges off (iPhone) | Same; new key `Bills due in the next %lld days have what they need.` | Add, with English plural variants: one "Bills due in the next %lld day have what they need."; other "Bills due in the next %lld days have what they need." | The same place when "Bills that are short" is on and "Overspending" is off: no short bill is due within the window, and overspending wasn't checked. | %lld is the window looked at: 3, 7 or 14. Plural | Same. Must not mention overspending. Same wording as the second half of the existing "Nothing overspent, and bills due in the next %lld days have what they need." |
| 09 · Needs you and Month, all clear, bill nudges off (Android) | `android/.../widgets/WidgetUi.kt` `allClearLine`, shown by `Widgets.kt` `NeedsYouWidget` and `MonthWidget`; `widget_all_clear_overspent` | Add "Nothing overspent." | Needs you: under "All clear". Month: the line in place of the nudges. Same case as iPhone. | None | Needs you: up to three lines at 12 sp. Month: up to two lines at 12.5 sp. |
| 09 · Needs you and Month, all clear, overspending nudges off (Android) | Same; plurals `widget_all_clear_bills` | Add: one "Bills due in the next %1$s day have what they need."; other "Bills due in the next %1$s days have what they need." | Same case as iPhone. | %1$s is the window looked at: 3, 7 or 14 | Same. |
| 09 · Needs you, all clear, both on (both phones) | iOS existing key `Nothing overspent, and bills due in the next %lld days have what they need.`; Android plurals `widget_all_clear_window` | Reuse (unchanged) | Now shown only while both "Overspending" and "Bills that are short" are on (Android's Month too). Its number is now the window looked at, which is narrower than the setting until the app writes the file for a wider one. | Unchanged | Unchanged |
| 09 · Month, all clear, both off (Android) | `Widgets.kt` `MonthWidget`; `widget_all_clear` | Reuse "All clear" | Month's line in place of the nudges when neither overspending nor bills were checked. The same word Needs you shows as its heading. | None | One line. |

Unchanged: iPhone's Month says "All clear this month" (existing key), which names neither overspending, bills nor a window.

## Expected missing-translation failures

- Android `StringResourcesTest.everyStringIsTranslated`: `widget_all_clear_overspent` and plurals `widget_all_clear_bills`, in all 13 locales, beside the keys it already lists.
- Android lint `MissingTranslation`: the same two.
- iOS: `check-translations.mjs` lists `Nothing overspent.` and `Bills due in the next %lld days have what they need.` as missing in all 13 languages. `check-catalog-coverage.mjs` passes: both are in the catalog.
