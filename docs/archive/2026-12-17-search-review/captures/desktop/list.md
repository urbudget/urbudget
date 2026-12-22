# Desktop search captures (Request 57)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/desktop/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

For the visual reviewer. These are **not visually verified**. Each one was taken in the Browser pane, not in the Tauri window, at a 1360×900 viewport and scaled to 800 px wide. The page was the development-only capture harness (`desktop/search-capture.html` and `desktop/src/search/capture.tsx`). It renders the real `Sidebar`, `SearchHost`, `SearchLauncher` and `SearchDialog` over the demo budget.

**What this means for the content:**
- Answers come from the typed double (`desktop/src/search/double.ts`), not the engine. Its sample is synthetic: Groceries spent 64.20 across 3, Maple Market payees.
- The sidebar's balances show 0.00 because the harness sends no summary.
- The harness's main area is empty.
- The theme is the system's (dark).
- Nothing was captured on Windows, Linux or the real macOS title bar.

| File | State | URL query |
| --- | --- | --- |
| `01-all-results-sidebar-expanded.jpg` | Sidebar expanded, with the launcher field and ⌘K. The dialog is in All for "maple": best match, Payees, Transactions (three rows with amounts), and "See all matching transactions". | `view=all` |
| `02-answer.jpg` | An answer: "spent on groceries" shows the interpretation's period (2026-12-01 to 2026-12-31), the sentence "64.20 SAR spent across 3 transactions" and Related. | `view=answer` |
| `03-choices-and-go-to.jpg` | A choices row ("balance"): the "Which account?" prompt with two accounts and their balances, then Go to with breadcrumbs. | `view=choices` |
| `04-related-open.jpg` | A category's Related links opened underneath it: Spending this month, How it adds up, Activity. | `view=related` |
| `05-sidebar-collapsed.jpg` | The collapsed 52 px rail with the centred magnifier (the dialog isn't open). | `view=collapsed` |
| `06-hidden-amounts-matched-memo.jpg` | Hide amounts on. A memo match shows "Matched memo" without the memo, and the amount is masked. | `view=memo&hidden=1` |
| `07-hidden-amounts-answer.jpg` | Hide amounts on. The answer's figure is masked, with the eye that reveals this answer only. | `view=answer&hidden=1` |
| `08-zero-query.jpg` | The zero-query view: Go to destinations, with no personal history. | `view=zero` |
| `09-arabic-rtl.jpg` | Arabic, right to left: the sidebar and dialog are mirrored. Search's own new strings are still English, because they aren't translated yet (by design until Gemini). | `view=all&lang=ar` |
| `10-zoom-130-answer.jpg` | The answer at 130% CSS zoom on the root, standing in for the webview's zoom. The desktop has no text-size setting of its own. | `view=answer&large=1` |
| `11-first-run-top-row.jpg` | First run, with no budget: the top row's launcher as Linux places it (the first app row). The page under it is a stand-in heading, not `FirstRunWelcome`. | `view=firstRun` |
| `12-empty-library-top-row.jpg` | The empty library's top row (the Linux placement), over a stand-in heading. | `view=library` |

**Not captured:**
- Windows (below the custom title bar) and macOS (inside the title bar).
- Arabic with large type together.
- A scrolled detail page.
- The blur cover.
- The loading and unavailable states.
- The real Tauri window.

To reproduce, start Vite from `desktop/` with `node node_modules/vite/bin/vite.js --port 1437 --strictPort`, then open `http://127.0.0.1:1437/search-capture.html?view=…` (add `&lang=ar`, `&hidden=1` or `&large=1` as needed). The `?lang` and `?hidden` options write `lb:prefs` in that browser's localStorage, and nothing else.
