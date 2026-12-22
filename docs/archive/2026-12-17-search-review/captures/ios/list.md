# iOS captures

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/ios/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

Search UrBudget (Request 57), iPhone and iPad, taken with `xcrun simctl io … screenshot` on simulators made for this work: an iPhone 17 and an iPad Pro 11-inch (M5), both on iOS 27.0. None is **visually verified**. See [the iOS report](../../reports/ios.md).

- **01–10 (first pass):** Debug builds with `-sample` (the built-in sample budget) and `-searchDouble`, a debug stand-in for the engine's search that this branch no longer has. They show layout only. Their results are the stand-in's, not evidence for any check.
- **11–18 (on the engine):** a Debug build at `e6384ae7` plus the capture-only launch route below. The app searches through the engine's `search_*` commands, and the register filters through `register_query`. A fresh install is seeded with `-seed seed.json` (a JSON backup in the app's Documents that an empty library starts on). 11–15, 17 and 18 use the review's [`search-sample.json`](../../../../../shared/fixtures/search-sample.json); 16 uses the `budget` of [`shared/fixtures/search-register.json`](../../../../../shared/fixtures/search-register.json). Amounts are in SAR, the sample's currency.

| File | Device | What it shows | How |
| --- | --- | --- | --- |
| `01-budget-compact-bar.png` | iPhone 17 | Compact Budget bar: Views, month with arrows, ⋯, Search outermost | `-tab budget` |
| `02-transactions-bar.png` | iPhone 17 | Transactions bar: sliders ("Search and filter transactions"), Assistant, ⋯, Search. One magnifier. | `-tab transactions` |
| `03-pushed-report.png` | iPhone 17 | Spending by category pushed from search, Search on its bar | `-searchGo report.spending.categories` |
| `04-more-root.png` | iPhone 17 | More root with Search in its toolbar | `-tab more` |
| `05-sheet-results-choices.png` | iPhone 17 | Best match with choices ("Which one?": three payees), then Payees and Transactions groups | `-searchOpen it` |
| `06-sheet-answer.png` | iPhone 17 | Interpretation with both endpoints, an answer ("$479.75 spent across 2 transactions"), "See these transactions", "How it adds up", Categories group | `-searchOpen "groceries spending"` |
| `07-related-open.png` | iPhone 17 | Related open on the best match (Activity, Spending this month) | `-searchOpen grocer -searchRelated YES` |
| `08-ipad-panel.png` | iPad Pro 11-inch | The bounded search panel over Budget | `-searchOpen "groceries spending"` |
| `09-ipad-budget-bar.png` | iPad Pro 11-inch | iPad Budget bar beside the tabs: overflow ⋯ and Search pinned | no arguments |
| `10-arabic-large-type.png` | iPhone 17 | Arabic, right to left, accessibility large type, sheet with the answer. Search's new strings show in English, as expected before Gemini translates them. The sample's names are English because the sample was created in English on this simulator. | `-searchOpen "groceries spending" -AppleLanguages (ar) -AppleLocale ar_SA`, plus `simctl ui … content_size accessibility-large` (then set back to `large`) |
| `11-engine-december-groceries.png` | iPhone 17 | S07 on the engine: "How much did I spend on groceries in December 2026?" gives "64.20 SAR spent across 3 transactions", 1–31 Dec 2026, with See these transactions and the Register and Available links. Groceries 135.80 SAR available under Categories. | `-searchOpen "How much did I spend on groceries in December 2026?"` |
| `12-engine-maple-last-month.png` | iPhone 17 | S10 on the engine: "Maple last month" offers "Only 1 Nov 2026 – 30 Nov 2026". In All the engine returns no other rows, so the sheet says No matches (see the report). | `-searchOpen "Maple last month"` |
| `13-engine-learn-scope.png` | iPhone 17 | The Learn scope on the engine: "split" gives the Split transaction term, then lessons and tours. The selected Learn chip sits partly off the edge. | `-searchOpen split -searchScope learn` |
| `14-help-search-learn.png` | iPhone 17 | Help with this page: Search Learn first, above the page's tour and lessons | `-searchGo help.contextual` |
| `15-settings-scrolled-hide-amounts.png` | iPhone 17 | Settings opened from search, scrolled to "Hide amounts in the app" | `-searchGo settings.hideAmounts` |
| `16-savings-reserve-leg.png` | iPhone 17 | S02 through `register_query`: Savings searching "Reserve" shows the movement as its 30 leg alone (+30.00 SAR, red flag, uncleared, memo Reserve). The account still shows 50.00 working, 20.00 cleared and 30.00 uncleared. | `-tab accounts -open register:savings -registerSearch Reserve` (capture-only routes, Debug builds) |
| `17-engine-attention.png` | iPhone 17 | "What needs attention?" on the engine: "1 overspent · 2 need approval · 1 flagged", What needs attention, then a link per group by its page's title (Overspent categories, Needs approval, Flagged) | `-searchOpen "What needs attention?"` |
| `18-ipad-panel-engine.png` | iPad Pro 11-inch | The bounded panel centred over the pane, engine results for "groceries" (Groceries 135.80 SAR, Learn, Transactions) | `-searchOpen groceries` |
