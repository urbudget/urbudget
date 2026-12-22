# Phone screenshot fixes · Text inventory

The fixes from the review of the release's phone captures (report: [phone-screenshot-fixes](../reports/phone-screenshot-fixes.md)) change one English string and add none. Nothing was translated: the 13 non-English catalogs are as they were. Every value in the examples is synthetic.

| Surface | Source path and key | Action and draft English | Meaning and interaction | Substitutions and variants | Constraints |
| --- | --- | --- | --- | --- | --- |
| Android Bank messages review: a chip on a text's row | `android/app/src/main/res/values/strings.xml` `sms_label_none`: "No subcategory" → "Clear subcategory" | Change | A button chip beside the row's "Coffee & Cafés › Bakery" chip. Tapped, the text is added under its category alone (Coffee & Cafés), and the payee rule's subcategory isn't filled back in for this row. "No subcategory" beside a subcategory read as a contradiction, so it's worded as the action. | None | Small tappable chip, accent colour, one line, beside "From rule", "Change" and "Show message". Not translated yet in any language, so no translation goes stale. |

Strings whose values change but not their English:

- iPhone and iPad register: the custom date range in the filter line and the Dates chip ("12/01/2026 – 12/31/2026", "From %@", "Through %@") now takes dates in the budget's date format (`Money.date`) instead of "1 Dec 2026". The keys "From %@" and "Through %@" are unchanged.
