# Desktop search interface · report (Request 57)

> The screenshots this page names are no longer in Git (21 December 2026): they are local evidence in `reports/plans-evidence/2026-12-17-search-review/captures/desktop/`, listed with sizes and SHA-256 hashes in `reports/plans-evidence/manifest.json`.

**Branch and environment:**
- Branch `worktree-agent-acb276aa1d1a59b3a`, worktree `.claude/worktrees/agent-acb276aa1d1a59b3a`.
- Base is `lead/search`, last merged at `dbc1f901`.
- Host: Mac (Darwin 27, arm64), Node 24.14.1, Vitest 5.0.4 with jsdom.

**What wasn't used:**
- No Tauri build, because no Rust changed.
- No device or simulator.
- No network from the product. The engine side ran as the typed double.

**Status of the native side:** the engine's `search_*` Tauri commands aren't registered in this branch. The only match for `search_open` is in `crates/urbudget-core/src/search/contract.rs`. Until the engine agent registers them, a real desktop build shows "Search couldn't run just now." with Try again. Every check below therefore ran against `desktop/src/search/double.ts`, which follows contract 2 field for field.

## What was built

All of it is in `desktop/src/search/`, plus small hooks in the app (next section).

- **`contract.ts`**: contract 2 as TypeScript. It has the wire types, `CONTRACT_VERSION = 2`, the scopes, the error prefixes and `ClientAttentionState`.
- **`transport.ts`**: the `search_*` commands.
  - `search_open` and `search_refresh` go through the bridge's queue with the draft patch (`read` / `readAs`), so they're ordered with draft writes.
  - `search_query`, `search_sources`, `search_resolve`, `search_close` and `search_registry` are plain invokes.
  - `setSearchTransport` is for tests. The double loads only when `import.meta.env.DEV && VITE_SEARCH_DOUBLE === "1"`, so it never ships.
- **`session.ts`** (`SearchClient`): the four-part binding.
  - The four parts are session, request (strictly increasing for the module), `contextKey` and `languageEpoch`. `accepts(page)` refuses superseded, closed, older-request, other-context and other-language pages.
  - **Refresh:** a new budget object (edit, undo, import, sync, Try again that saves, rename) refreshes with `diff(prepared, budget)` against the prepared token.
  - **Errors:**
    - `SEARCH_NO_SESSION` reopens and retries once.
    - `SEARCH_STALE_CONTEXT` resends the context.
    - `SEARCH_STALE_REQUEST` is dropped.
    - Anything else is "unavailable".
  - Sources are sent only when they differ. Close happens on identity change and unmount.
- **`double.ts`**: the typed test double. It uses the synthetic sample (December Groceries 64.20 on `small:0`, `mixed:0`, `credit:0`) and Go to from the fixture registry, filtered by the handlers sent. It withholds memo excerpts while hidden, suggests a period, and throws the engine's error prefixes.
- **`routes.ts`**: a handler for every desktop key in `shared/fixtures/search-destinations.json` (132 keys). `EXCLUSIONS = {}`.
  - Actions open a reviewable form, picker or control and never run.
  - Learn previews open with `practice: false` and record nothing.
  - **Attention groups:**
    - The budget's own groups open exactly the shared read's members (see "Attention" below).
    - Client groups open by their handle.
- **`answers.tsx`**: wording from sentence IDs (`tn()` for counts), group and related labels, and the period's two endpoints. Amounts are masked with `MaskText` while hidden.
- **`SearchDialog.tsx`**:
  - **Structure:** a labelled combobox over a grouped `role=grid`. The active row is shown with `aria-activedescendant`, so the keyboard stays in the field. Up/Down move the row, and Enter is ignored during IME composition.
  - **Keys:** Escape closes and returns focus to the invoker. Tab cycles field → scope tabs → chips → the active row's Related → Close.
  - **Scopes and results:**
    - Scopes are All, Transactions, Budget, Go to and Learn.
    - The best match comes first, then three rows per group, each group expanding in place.
    - "See all matching transactions" and Related links sit underneath.
    - Suggestions apply only when chosen.
  - **States:** loading (`BusyLabel`), a slower source, no matches, no matches with part unsearched (never an all-clear), partial results, and unavailable with retry. A 300 ms poll runs while a source loads, and the focused row stays put as groups arrive.
  - **Privacy:**
    - Hide amounts masks before the first paint.
    - "Show amounts in this answer" resets on close, window blur and budget switch.
    - A blur cover shows while hidden.
    - A memo match while hidden says "Matched memo", with a warning that memos can hold personal text.
- **`SearchHost.tsx`**:
  - **Coverage:** one host per branch (first run, empty library, app), never around loading or the setup walkthrough.
  - **Shortcut:** ⌘K / Ctrl+K opens search, and again inside search goes back to the field. It seeds from a focused local search field.
  - **Guards:** an editor, a review or confirmation, a tour, a multi-select or another dialog each lead to a toast, and nothing is discarded.
  - **Launchers:** a sidebar field showing the accelerator, a centred magnifier in the 52 px rail, and a top row where there's no sidebar (Windows below the custom title bar, macOS inside it, Linux as the first row).
  - **Opening a result:** it resolves before opening, then reads the shared attention group for the budget's groups, then routes through anchors that focus and highlight the target.
  - **Trips:** Back reopens search exactly as it was. Closing during a trip restores the origin. Going elsewhere ends the trip and closes the session.
  - **Local fields:** "Search all of UrBudget" (`SearchEverywhere`).
- **`requests.ts`**: `requestSearch` (Help's "Search Learn"), the in-memory schedule focus, and `focusAnchor`.
- **`search.css`**: the styles.
- **`capture.tsx`** and `desktop/search-capture.html`: the capture harness, development only. Vite builds only `index.html`.

**Interfaces depended on:**
- Contract 2 (`e4066515`), meaning `contract.rs`, `registry.rs` and the fixture.
- The matcher's register handoff, `openRegisterHandoff` (`a992b6b9`, `register-contract.md` section 1). It is used for `transactions.focus` and `transactions.query`, with exact `transactionIds` (and `[]` as an empty view).
- The shared-reads `api.attention` and `Attention` types (`desktop/src/needsCategory.ts`, `f58d360b`).
- `savedViews.ts` `loadViews` / `problemsOf` / `stateOf`, `ui/back.ts` `useBack`, `ui/privacy` (`useReveal`, `RevealButton`, `MaskText`) and `patch.ts` `diff`.

### Attention: the shared read's groups, not a client count

This follows the lead's note at `dbc1f901`. Opening `budget.overspent`, `budget.underfunded`, `schedules.missed`, `loans.repairs`, `bills.funding` or `reports.forecast` reads `api.attention(budget, today, {budgetId})`. It then opens the group whose `destination` is that key:

- **Overspent and Underfunded:** Budget shows exactly the group's categories in that view (`BudgetAction {kind: "view", categoryIds, month}`). This holds until another view is chosen.
- **Loans to review:** the picker offers only the listed loans, and a single loan opens at once.
- **Missed payments:** opens the destination's schedule, else the group's first schedule or loan.
- **Bills to fund:** shows the bills' categories under Underfunded. If any bill has no category, it opens the forecast.
- **A group that's gone, empty or unreadable:** asked again in place ("That result changed, so search looked again."). Nothing opens.
- **A destination for another month than the read's:** opens that month's own view, without members.
- **The client's own groups** (`importReview` handle `import`, `savedViewRepair` handle `saved-views`, with its count from `problemsOf`) are the only ones the desktop sends to `search_sources`. Sync review isn't sent (see "Left").

## Files changed that other agents own

Each edit is kept to the minimum.

| File | Change |
| --- | --- |
| `desktop/src/App.tsx` | The three branches are wrapped in `SearchHost`. `GuideHost` is added in the empty library. `searchNav` (every page, form and picker the routes open), `searchGuard`, `searchTopRow`, origin, restore and location. `searchTrip` keeps Reports mounted during a trip from it, and the `fromReport` reset waits for the trip. `reportOpen` is a new `Reports` prop. Client attention groups. `readAttention`. `data-search-anchor` on Undo and Redo. The merge kept `openLesson` with the lead's `useNeedsCategory`. |
| `desktop/src/Sidebar.tsx` | `SearchLauncher` (a field when expanded, a magnifier when collapsed). |
| `desktop/src/Guide.tsx` | `BudgetAction` widened: `select` / `activity` / `moves` with a category, and `view` (overspent or underfunded, with optional `categoryIds` and `month`). PageHelp gets "Search Learn". |
| `desktop/src/BudgetPage.tsx` | `guideAction` handles `view` (including an attention group's exact categories, cleared when a view tab is chosen) and `select` / `activity` / `moves`. |
| `desktop/src/SchedulesModal.tsx` | `takeScheduleFocus` scrolls to and highlights `[data-schedule]`. Rows get `data-schedule` and `data-due`. |
| `desktop/src/Reports.tsx` | `open?: {key, place, view?, from?, to?, month?}` goes to a report and period. `customPeriod` is imported. |
| `desktop/src/SettingsPage.tsx` | The Ctrl+K row in Keyboard shortcuts. `data-search-anchor` on the settings search reaches (hide amounts, budget format, updates, language, feedback, backup retention, theme, reset layout, full backup, YNAB, backups). |
| `desktop/src/PayeesPage.tsx`, `desktop/src/GuideLearn.tsx` | `data-local-search` and "Search all of UrBudget" under their search fields. Terms get `data-search-anchor`. |
| `desktop/src/bridge.ts` | `readAs`: a queued read whose patch goes under another argument name (`draftPatch` for `search_refresh`). |
| `desktop/src/BudgetPage.test.tsx` | One test for the attention members view. |
| `ios/UrBudget.xcodeproj/project.pbxproj` | Merge only: regenerated with XcodeGen from the merged `project.yml`, keeping both sides' resources and the matcher's register typing benchmark. No iOS source was changed. |

**Not edited:** `Register.tsx`, the register filter types and the matcher's other files. The Tauri commands weren't touched either.

## Per-check evidence

**How every row ran:**
- Command: `npx vitest run <file>` from `desktop/`.
- Environment: host Mac, jsdom, with the double standing in for the engine.
- "Pass" means the named test ran and passed at `d335b4f4` (with the docs added after).

**Shorthands used in the Test column:**
- `routes ›`, `session ›` and `dialog ›` are the `describe` blocks in `src/search/search.test.tsx`.
- `S12 ›` is `src/search/S12.test.tsx`.

| Check | Input | Expected | Actual | Test | Status |
| --- | --- | --- | --- | --- | --- |
| S06 desktop · launchers and shortcut | Launcher click; Ctrl+K; Ctrl+K again with focus on a scope tab | Opens focused; Escape returns focus to the launcher; the second Ctrl+K goes back to the field | As expected | `dialog › opens from the launcher and the shortcut; the shortcut again inside search goes back to the field` | Pass |
| S06 desktop · guards | Inline editor, selection, tour, confirmation, then Ctrl+K | Doesn't open, says why, draft kept | As expected | `dialog › doesn't open over an editor, a selection, a tour or a confirmation, and says why`; `S12 › doesn't open over an inline edit, and keeps its draft` | Pass |
| S06 desktop · collapsed sidebar, top rows, large-type RTL | — | Captured for review | 12 captures, `captures/desktop/list.md` | — | Captured, **not visually verified**. Windows and macOS title bars and a real window weren't captured. |
| S07 and S10 desktop · showing answers and choices | "spent on groceries"; "balance" | Sentence "64.20 SAR spent across 3 transactions", the period's two endpoints, Related; a choices prompt with accounts | As expected (double) | `dialog › shows the answer's sentence and its period's two endpoints; Related opens links underneath`; `dialog › asks which account when an action needs one, then opens its form` | Pass against the double. The engine's own answers aren't run (no Tauri commands). |
| S11 desktop · handler matrix | Every desktop key in the fixture (132) | A handler or a stated exclusion; each opens with its required args and never changes the budget | 132 handlers, 0 exclusions | `routes › has a handler or a stated exclusion for every desktop destination in the shared fixture`; `routes › opens every desktop destination with its required arguments, never changing the budget` | Pass |
| S11 desktop · register handoff | Answer with ids; `[]` | The register's own entry point with exactly those ids; an empty view for `[]` | As expected | `routes › hands transactions to the register's own entry point…` | Pass |
| S11 desktop · forms and Learn previews | An action without an account; a lesson | Asks which account; Learn opens with `practice: false` | As expected | `routes › asks for an account when an account's action names none, and opens Learn without practice` | Pass |
| S11 desktop · no budget | Budget keys without a budget | Only the library, Learn and help open | As expected | `routes › opens only the library, Learn and help without a budget` | Pass |
| S11 desktop · attention | Each budget group with synthetic members | Exactly the members; only the listed loans; a gone group is asked again | As expected | `routes › opens the budget's attention groups exactly as the shared read lists them…`; `dialog › reads the shared attention group as it opens one…`; `BudgetPage.test.tsx › shows exactly an attention group's categories when search opens one…` | Pass |
| S11 desktop · changed result | A result whose record was deleted | Resolve fails, asked again in place, nothing opens | As expected | `dialog › checks a result before it opens: a changed one is asked again in place` | Pass |
| S11 desktop · exact focus for settings, schedule and date, report, loan, holding, Learn items | — | Focused and highlighted target | Anchors implemented (`focusAnchor`) | No test per anchor | **Not run**. Only the S12 lesson trip exercises a Learn route end to end. |
| S12 desktop · return path | A filtered report drill-down, search twice, a lesson, Back, close | Search as it was; then the drill-down, the report's Back and state; nothing stored | As expected | `S12 › S12: from a filtered report drill-down, searches twice, visits a lesson and comes back` | Pass (whole App in jsdom, report stand-in) |
| S12 desktop · trip end | Result → Back → close; result → elsewhere | Restores; going elsewhere ends the trip and closes the session | As expected | `S12 › goes from a result to its page, and Back returns to search; going elsewhere ends the trip and the session`; `dialog › comes back from a result as it was with Back…` | Pass |
| S12 desktop · freshness | A late older reply; a language switch and back; a lost session; an edit | Only the latest page; refuse the earlier language; reopen once; refresh with the patch | As expected | `session ›` (all four) | Pass |
| S12 desktop · midnight, sync, budget switch with identical ids during a slow query | — | Stale replies refused | Covered in code (context key and identity close), no test | — | **Not run** |
| S13 desktop · keyboard | Arrows then typing; IME Enter; Tab and Shift+Tab | The field keeps focus; typing goes on; composition kept; the cycle stays inside | As expected | `dialog › moves the active row with the arrows…`; `dialog › cycles Tab and Shift+Tab through the field, the scope, the chips, Related and Close, inside the dialog` | Pass |
| S13 desktop · 14 locales, mixed scripts, screen readers | — | — | New strings untranslated by design; Arabic RTL captured | — | **Not run** (translations pending; no screen reader run) |
| S14 desktop · Hide amounts | Hide on before opening; reveal; window blur | Masked before the first paint; reveal for one answer, reset on blur; cover while away | As expected | `dialog › masks amounts before the first paint while Hide amounts is on…` | Pass |
| S14 desktop · memo | A memo match while hidden | "Matched memo", no memo text | As expected | `dialog › says Matched memo for a memo match while amounts are hidden, without the memo` | Pass |
| S14 desktop · empty library | No budget | Only setup and guidance in the zero-query view | As expected | `dialog › offers destinations and a suggestion before anything is typed, and only setup and guidance without a budget` | Pass |
| S14 desktop · nothing stored | The whole S12 path | No query text or ids in localStorage, sessionStorage or history state | As expected | `S12 › S12: …` (the last assertions) | Pass |
| S14 desktop · offline, update required, mid-query toggle, logs | — | — | — | — | **Not run** |

## Test counts

Run from `desktop/` at `d335b4f4`, before the docs commit:

| Command | Result |
| --- | --- |
| `npx tsc --noEmit -p tsconfig.json` | Clean |
| `npx vitest run src/search` | 3 files, 30 tests, all passed. This includes the matcher's own `src/search*` test file. |
| `npx vitest run` (full desktop) | 122 files (1 failed, 120 passed, 1 skipped). Tests: 1441 in all, 13 failed, 1427 passed, 1 skipped. |

**The 13 failures** are exactly `src/i18n/catalog.test.ts › translated catalogs › <language> › translates every string the code uses and has nothing unused` × 13, expected until Gemini translates. The search strings are in `inventory/desktop.md`.

**Baseline** before this work: 15 failed and 1372 passed. That was the 13 catalog failures plus two `App.test.tsx` load-timing timeouts that pass alone; neither timeout happened in the final run.

Rust, Android and iOS weren't run here. This branch changes no Rust and no phone source; the merge brought theirs unchanged.

## What's left

- **Engine wiring:** the `search_*` Tauri commands (engine agent). After that, run S07 and S10 with the real engine on a disposable budget, and a Tauri build.
- **Schedules:** they open through the register toolbar's `.schedules-button` plus an in-memory focus, because `Register.tsx` isn't mine. A register prop to open Schedules at an occurrence would be cleaner (matcher).
- **Anchors with no element yet**, so these open the page only:
  - budget: `newGroup`, `newCategory`, `subcategories`, `categoryNote`, `hiddenGroup`, `attention`;
  - register: `flagNames`, `export.register`, `holding`, `currencies`, `pending`;
  - accounts: `accounts.reconciledConfirm` and the account and sync anchors in CloudSettings.
- **Forms:** `transactions.add` doesn't prefill account, category or payee. `addIncome` and `transfer` open the plain form.
- **Reports:** a trip from one report to another can't restore the first report's place and period.
- **Local field text** survives only while its page stays mounted.
- **Sync review** isn't sent as a client attention group; only imports and saved views are.
- **Missed payments** with several members opens the first one's schedule. The Schedules list has no missed-only filter.
- **Shortcut:** ⌘K accepts Ctrl or Meta on every OS, as the app's other shortcuts do.
- **Session lifetime:** the session stays open after a plain close. It closes on a trip elsewhere, an identity change and unmount.
- **Checks not run:** per-anchor focus tests, midnight and budget-switch freshness tests, offline and update-required, and screen readers.
- **Captures still missing:** Windows and macOS title-bar captures and captures in the real window.

## Defects and findings elsewhere

- **Budget's view tabs count on the client.**
  - Overspent is `available < 0`, which matches the shared read.
  - Underfunded is `categoryState(...).status === "underfunded"`. The shared read's underfunded group is `needed > 0`, or a goal under review or incomplete.
  - So the tab's count and list can differ from the attention group. Search now opens the group's members, but the tab label still shows the client's count. This is for the shared-reads owner or the lead under S04.
- **The attention read is today's only.** `api.attention` takes an `asOfDate`, so a destination for another month can't get that month's members.
- **No engine `search_*` commands in the branch.** See above.
