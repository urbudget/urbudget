# iOS captures

Search UrBudget (Request 57), iPhone and iPad. These come from Debug builds of `worktree-agent-ab6e699dda15af557` with `-sample` (the built-in sample budget) and `-searchDouble` (a debug stand-in for the engine's search commands, which aren't on this branch yet), taken with `xcrun simctl io … screenshot` on simulators made for this work. The iPhone is an iPhone 17 and the iPad an iPad Pro 11-inch (M5), both on iOS 27.0. They are **not visually verified**. See [the iOS report](../../reports/ios.md).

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
