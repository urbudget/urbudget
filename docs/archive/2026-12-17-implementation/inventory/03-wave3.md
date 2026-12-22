# 03 wave 3 · Text inventory

Subcategories, editors and reports, integration pass (Requests 35 and 51). Every row is **Add**. Nothing existing was reworded. The only removal is the desktop's unused rule-count copy in `bankNames.ts`, and that code had no translated text.

- **Desktop:** keys are the English itself.
- **iOS:** keys are the Swift source text (automatic extraction). No `.xcstrings` change is committed.
- **Android:** keys sit in the `<!-- Brief 03 wave 3 -->` block at the end of `android/app/src/main/res/values/strings.xml`.
- **Expected failures:** each new desktop key shows up in `src/i18n/catalog.test.ts`, and each Android key in `StringResourcesTest`, until Gemini translates it.
- **Engine:** no new message. The sync conflict path became a structured value (`{"type":"categoryPath","category","subcategory"}`) that each client draws with its own isolating path helper, so no Rust text changed.
- **Examples:** values are synthetic.

Reused, not new:
- "Spending" (desktop "Spending", iOS "Spending", Android `report_spending`)
- "Retry" and "Try again"
- "Archived" (Android `subcategory_archived`)
- "No subcategory" (iOS source and `reports_no_subcategory`)
- "Couldn't work out the subcategories." (desktop and Android `reports_subcategories_failed`)
- "Spending by category" (iOS source, Android `reports_spending_by_category`)

| Brief and surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| 03 wave 3 · Budget, a category's Activity popover (desktop) | `desktop/src/ActivityPopover.tsx` `ActivitySpending`: "Spending by subcategory" | Add | Accessible name of the group of rows that split this month's spending in the category by its subcategories. The rows sit under the Activity lines; the first is "Spending" with the total, then one per subcategory and "No subcategory". A row is chosen like a tab, and "View in register" opens the register on that choice. | None | Screen-reader label only. Short, like a heading. |
| 03 wave 3 · same | `desktop/src/ActivityPopover.tsx` `ActivitySpending`: "Activity also counts {amount} moved to or from investments, which Spending leaves out." | Add | Shown under the rows when the month's Activity is not the same as Spending. The difference is money moved between a budget account and an investment account, which Activity counts and Spending (as in Reports) does not. Example: "Activity also counts −20.00 moved to or from investments, which Spending leaves out." | `{amount}`: a signed money amount, already formatted and masked when amounts are hidden | One line of small print under the rows. "Activity" and "Spending" are the labels shown just above; keep them as those labels are translated. |
| 03 wave 3 · iPhone, a category's sheet on Budget | `ios/UrBudget/Screens/Budget/CategorySheet.swift` `ActivitySpendingSection`: "Spending by subcategory" | Add | Section heading over this month's spending in the category by subcategory. The first row is "Spending" with the total, then one row per subcategory (archived ones marked "Archived") and "No subcategory". Each row opens the register on those lines for the month. | None | List section header (shown in capitals by iOS in some styles). |
| 03 wave 3 · same | `ios/UrBudget/Screens/Budget/CategorySheet.swift` `ActivitySpendingSection`: "Activity also counts \(amount) moved to or from investments, which Spending leaves out." | Add | Section footer, shown only when Activity and Spending differ. Same meaning as the desktop row above. | `\(amount)`: a signed money amount, already formatted and masked when amounts are hidden | Footer text, may wrap to two lines. |
| 03 wave 3 · Android, a category's sheet on Budget | `strings.xml` `activity_spending_by_subcategory`: "Spending by subcategory" | Add | Heading over the card of this month's spending by subcategory. Same rows and taps as on the iPhone. | None | Small title above a card. |
| 03 wave 3 · same | `strings.xml` `activity_spending_excluded`: "Activity also counts %1$s moved to or from investments, which Spending leaves out." | Add | Small print under the card, shown only when Activity and Spending differ. Same meaning as above. | `%1$s`: a signed money amount, already formatted and masked when amounts are hidden | One or two lines of small print. |
