# Android search captures (Request 57)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/android/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

Taken 17 December 2026 on my own headless emulator (`emulator-5570`, AVD `search_agent_fold`: Pixel 9 Pro Fold, Android 37, arm64), running the test copy `app.urbudget.search` (debug, `-PdebugSuffix=.search`) built from this branch. The data is the app's own sample budget (“Explore with sample money”), which is synthetic. For 01–17, search ran on the typed debug stand-in that follows engine contract 2 (`--ez searchDouble true`, debug builds only), taken before the engine was merged on this branch. The stand-in's results are not the engine's: its choices row is titled with the query (“balance”), and its answers use the phone's own sentence strings. 18–19 were taken later the same evening on the engine itself (lead/search `3705803c` merged, build at `6246ccd5`), with the same sample budget.

“Phone” is the folded outer display (1080 × 2424 px, about 443 dp wide); “fold” is the unfolded inner display (2076 × 2152 px). The shots were looked at for what they show (the items below), not reviewed by the visual reviewer: none of them is visually verified.

| File | What it shows |
| --- | --- |
| `01-phone-budget-compact-bar.png` | Compact Budget bar, one row: Views, the month and its arrows, ⋯, then Search UrBudget last. The assistant is in ⋯ and Help in Views. |
| `02-phone-transactions-bar.png` | Transactions bar: Help, the sliders button (“Search and filter transactions”, formerly a magnifier), the assistant, ⋯, then Search UrBudget last. |
| `03-phone-pushed-report-bar.png` | A pushed page (the Spending report): Back, title, the assistant, ⋯, Search UrBudget last. |
| `04-phone-more-sheet-header.png` | The More sheet's new header: “More” with Search UrBudget at the trailing edge. |
| `05-phone-search-zero-query.png` | Full-screen search opened from the More sheet's header, above the sheet: the field at the top, scopes All, Transactions, Budget, Go to, Learn, and the zero-query text. The keyboard had not come up yet in this frame. |
| `06-phone-search-choices.png` | “balance”: a best match offering a choice of account (nothing opens until one is chosen), then Go to rows. |
| `07-phone-search-answer.png` | “spent on groceries”: the interpretation with both period ends, the answer worded from its figures (“$479.75 spent across 2 transactions”), and a category, each with its own Related control. |
| `08-phone-search-related-open.png` | The same with the answer's Related open (the control reads “Hide related”); the links are Activity, Target and Definition. |
| `09-fold-welcome-bar.png` | Welcome: Budget library, then Search UrBudget. |
| `10-fold-budget-bar.png` | The unfolded Budget bar, wide enough for Help and the assistant: Search UrBudget last. |
| `11-fold-search-panel-results.png` | Unfolded: search as a bounded panel (640 dp at most) at the start side of the window, ending before the bar's assistant: best match, transactions (“See all matching transactions”), categories. Flat, the emulator reports no separating hinge, so the panel isn't cut at one here; with a vertical hinge the panel ends at the hinge's start (code path not captured). |
| `12-fold-search-panel-related-open.png` | The panel with a category's Related open. |
| `13-fold-search-panel-answer.png` | The panel with the answer and its period. |
| `14-fold-register-bar.png` | The unfolded register beside its hint pane: the list pane's bar keeps Search UrBudget last, the assistant in ⋯. |
| `15-rtl-ar-large-type-reports.png` | Arabic (per-app language) at font scale 1.3: Reports, with Search UrBudget at the top left. |
| `16-rtl-ar-large-type-budget-bar.png` | Arabic, large type: the compact Budget bar mirrored, Search UrBudget top left, one row. |
| `17-rtl-ar-large-type-search.png` | Arabic, large type: the search screen mirrored (Close at the top left, scopes from the right). The new search strings are still English until they're translated, so English sentences sit in right-to-left lines (the period line reads out of order); that goes once Arabic strings exist. |
| `18-fold-engine-answer-typed-on.png` | On the engine: “How much did I spend on groceries this month” typed in two parts, keyboard hidden: the period (12/01/2026 to 12/31/2026), the answer “$479.75 spent across 2 transactions” at the top, Groceries under Categories, then Learn. Before `6246ccd5` this sequence often showed only Learn, the answer scrolled out above it. |
| `19-fold-engine-balance.png` | On the engine: “balance”: Balance sheet as the best match, Go to rows (Net worth by account, Forecast balances), then Learn. No account choice here, unlike the stand-in's capture 06. |
