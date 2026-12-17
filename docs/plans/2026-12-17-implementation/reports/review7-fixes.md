# Review 7 fixes: the widget snapshot's second walk, and typed previews on the desktop

Requests 35 and 36. Fixes for findings A7-F1 and A7-F2 of
[reviews/area7-performance-privacy-regressions.md](../reviews/area7-performance-privacy-regressions.md). A7-F3 is on
`lead/search` and is not part of this branch. Only synthetic data was used. No phone, emulator or simulator was used.

## Branch and commits

- Branch `review7-fixes`, worktree `.claude/worktrees/agent-aaa2367494099edbb`.
- Base: the review's branch `worktree-agent-a7ecfb27dad862e49` at `1177043b` (it carries the 4 failing tests), then
  `lead/merge` at `2ee226f7` (`34aa61e3`).
- Commits, in order:
  - `d4bfd998` A7-F1: the widget snapshot works out the month once, shared with the bills' reservations.
  - `5ae67b7f` A7-F2: typed previews on the desktop wait for typing to pause.
  - `c7e110c0` Merge of `lead/merge` at `0685c77b` (the localization fixes, `25e9cbbe`). No conflict:
    `LoanPlanner.tsx`, `loanQuote.ts` and `LoanReshape.tsx` merged on their own.
  - This report, in the commit after them.
- Nothing was pushed.

## A7-F1 · The widget snapshot worked out the month twice (minor)

**Cause.** `widgets::snapshot_with` ran `engine::calculate_in` for the widget month. Then `owed` ran
`funding::reserve`, which ran `engine::calculate_history_in` through the agenda's last month. Both are
`calculate_range_at` over the same months.

**Fix.**

- `funding::History` (new) holds the history that reservations through a day read. `History::read(b, context, through)`
  works out the last month exactly as `reserve` did: `through`'s month, or the as-of month when that is later.
- `funding::reserve_with(b, context, occ, &history)` is `reserve` with that history handed in.
  - It checks that the history is the one for this context and `through`. If it isn't, it reads its own, so a wrong
    history can never give wrong figures. A debug assertion catches the misuse in tests.
  - `reserve(b, context, occ)` is now `reserve_with` with its own `History::read`.
  - `reservations` (the `fundingReservations` command) and every other caller are unchanged.
- `snapshot_with` reads the history once, through the agenda's last day. It takes the widget month's summary from it
  (`month_summary`), with later months' assignments held back (`engine::hold_back_future`), as `calculate_in` does.
  It hands the same history to `reserve_with`.
- Where the two can differ, and why it doesn't matter:
  - **Removable surplus.** The history works out Reduce Overfunding's removable surplus for its last month only. The
    widget month is never the last, because the agenda runs 35 days. No widget shows that figure.
  - **A budget that starts after the widget month.** Its first transaction or assignment is later, so the history has
    no widget month. `month_summary` then calls `calculate_in` as before.

**Proof that every result is the same.**

- New test `widgets::tests::one_walk_of_the_history_gives_the_same_snapshot_as_two_on_every_shared_fixture`.
  - **Budgets:** every budget in `shared/fixtures/` that parses and validates (11 files), plus the widget module's own
    two.
  - **Days per budget:** before its first month, its first, middle and last months, the month after, and the year's
    turn.
  - **Comparisons on each day:**
    - The whole snapshot, for each bill-nudge window (3, 7, 14), against the path before the fix. That path is kept
      as a test-only `Walk::Separate`: `calculate_in` plus `reserve` with its own history.
    - This month's summary against `calculate_in`, field by field, with only the removable surplus left out.
    - The reservations against `funding::reservations`.
  - **Coverage:** 532 snapshots and 532 days were compared. 48 of the days are on budgets with a linked loan goal. 69
    are days before a budget's history starts, which use the `calculate_in` fallback.
- **The test catches a difference.** A trial mutation took away `hold_back_future` in `month_summary`. The test then
  failed on `patch-cases[0].after` (`futureAssigned`, `futureShortfalls`).
- **Reply sizes.** The bench's widget replies are byte-for-byte the same size before and after the fix: 21,685,
  33,697 and 40,356 bytes.
- **Existing tests.** All 43 earlier widget tests and the funding tests pass, as does the full suite below.
- **Phones.** Android's unit tests, which read the snapshot's shape, ran too (see Tests).

### Measurements: base against candidate, before and after

**Method.** The review's method, with a third build:

- **Builds:**
  - base `6353eee2`;
  - before: this branch at `34aa61e3`, which is `lead/merge` `2ee226f7` plus the review's tests;
  - after: `d4bfd998`.
- **Bench and build:**
  - Each build is a `git archive` of `crates/` and `shared/` with its own `CARGO_TARGET_DIR`, built `--release`.
  - The three binaries were checked to differ (md5).
  - The bench is the review's own `area7_bench.rs`, unchanged, in `ops` mode. It is a scratch file and not committed.
- **Budgets and timing:**
  - Budgets: rep (10,000 transactions), long (30,000) and l11 (50,000, 24 schedules).
  - Each round is one process: a warm-up, then 5 repetitions per operation.
  - Process CPU comes from `CLOCK_PROCESS_CPUTIME_ID`.
- **Rounds:**
  - 4 rounds per build, with the order rotated each round: base/before/after, after/before/base, before/after/base,
    after/base/before.
  - The 1-minute load was read at the start of each process.
  - Each table figure is the median of the 4 rounds' medians.

**Widget snapshot (`query_budget` → `widgetSnapshot`), CPU in ms:**

| Budget | Base | Before (× base) | After (× base) | After ÷ before | 1-minute loads (base / before / after) |
|---|---|---|---|---|---|
| rep | 8.8 | 18.4 (2.10) | 11.4 (1.30) | 0.62 | 16.8–20.2 / 16.8–18.7 / 16.8–18.7 |
| long | 39.0 | 74.7 (1.92) | 45.6 (1.17) | 0.61 | 13.0–16.2 / 12.3–16.0 / 13.4–15.2 |
| l11 | 61.8 | 116.2 (1.88) | 72.3 (1.17) | 0.62 | 7.2–13.0 / 8.0–13.1 / 7.4–11.5 |

Each round's CPU median, in ms:

| Budget | Base | Before | After |
|---|---|---|---|
| rep | 8.7, 10.9, 8.8, 8.7 | 16.1, 20.2, 16.6, 21.4 | 12.7, 11.9, 10.7, 10.9 |
| long | 46.3, 38.3, 39.6, 38.0 | 76.7, 76.4, 66.6, 73.0 | 55.8, 42.1, 43.8, 47.3 |
| l11 | 61.7, 60.0, 65.8, 61.9 | 116.4, 116.0, 109.7, 116.4 | 72.8, 71.9, 71.5, 74.2 |

- **Before.** The review's 1.7–1.9× is reproduced: 1.88–2.10×. The milliseconds are about half the review's
  because the machine was quieter, at loads of 7–20 against its 20–225.
- **After.** The snapshot costs 0.61–0.62× what it did, and 1.17× the base on long and l11 (1.30× on rep, a 2.6 ms
  difference).
- **Wall time** follows CPU: l11 61.8 / 116.3 / 73.4 ms.
- **The other operations** in the same processes moved by no more than 0.86–1.14× between before and after, with no
  consistent direction: opening, the budget calculation, reports, the register, the Forecast, `guideCheckin`,
  schedules, edits and sync merge. None of them calls the changed code.

**What the remaining 17% is.** A scratch profile called the core functions directly on the after build: CPU medians
of 7, at a 1-minute load of 5.

| Budget | `calculate_in` | `calculate_history_in` through January | `occurrences::read` | `reserve` (own history) | `widgets::snapshot` |
|---|---|---|---|---|---|
| rep | 5.5 | 6.6 | 0.2 | 6.6 | 8.5 |
| long | 21.4 | 25.4 | 2.2 | 25.9 | 34.2 |
| l11 | 37.6 | 39.6 | 5.1 | 41.7 | 56.9 |

- The shared history costs 1–4 ms more than `calculate_in`. It runs one month further and keeps every month's
  summary.
- The snapshot's own work outside the history is about 12 ms on l11, as at base.
- What is left over base is the history's extra month, `occurrences::read` (the bills through five weeks, which
  base didn't have), and December's other widget fields. That is new work, not repeated work.
- The second walk (`reserve`'s history: 26–42 ms on long and l11) is gone.
- Retaining only the months from the as-of month onward would save about 2 ms more on l11. That changes
  `calculate_range_at`, so it was not done.

## A7-F2 · Desktop amount fields read the whole budget at each keystroke (minor)

**Cause.** Each field passed its typed value into a `usePageData` scope. Every new value started a read at once.

**Fix.** The pause lives in `usePageData` (`desktop/src/ui/page.tsx`), the one place pages load from. It is not a
timer in each caller.

- **`typed` option.** `PageOptions.typed` is the text typed into the fields the scope comes from.
  - Once that text or the scope changes, the read waits until both have stayed the same for `TYPING_PAUSE_MS` (150 ms,
    as on iOS and Android).
  - Each key starts the pause over, including a key that leaves the scope as it was: "1234" to "1234." parses to the
    same amount.
  - What was typed meanwhile is never read.
- **What reads at once, as before:** the scope a page opens with, a reload, a new snapshot of the budget, and a read of
  the same scope already on its way (it is joined, not asked again).
- **Latest wins, unchanged.** A scope change still aborts the read on its way (`flight.leave()`), and its result is
  never shown under the new scope. The bridge still drops queued reads that are obsolete.
- **No helper to reuse.** The desktop had no debounce helper. `useSteady` and `useLasted` hold back a busy state,
  `forms.tsx`'s field saves after 800 ms, and `YnabImport` has its own timer.

**Fields, and what each does on save:**

| Field | Read | Typed text passed | Save or submit |
|---|---|---|---|
| Record payment (`LoanPayment.tsx`) | `loanPaymentPreview` | the amount | Saves `evaluateAmount(amount)`: the final text. The preview is only shown. |
| Compare debts (`LoanCompare.tsx`) | `loanCompare` | the monthly amount | Read-only. |
| Payoff plan (`LoanPlanForm.tsx`) | `loanPlanSetup` with the draft, and `loanSchedule` with the draft | the monthly amount | Saves the draft from the final text. Its funding sets come from the setup read for that draft. If that read hasn't happened yet (typed and saved within the pause), `useSetup().now()` reads it then. The sets sent are the typed draft's, and one not yet confirmed stops the save with "Review the categories this plan changes first." Before this, a save while that read was on its way sent no funding sets at all. |
| Target editor (`TargetEditor.tsx`), and the category dialog (`forms.tsx`) | `forecastTreatment` with the draft | the amount | Saves the typed amount. `saveWithTreatment` reads the treatment for the target as saved. |
| Payoff planner's what-if (`LoanPlanner.tsx`) | `loanSchedule` with the scenario | the extra and one-off amounts | Read-only. "Use as my plan" shows only once the scenario typed has been read. |
| Review payment lines (`LoanReshape.tsx`) | `loanReshapeSetup` with the cost lines | every line's amount | Save is disabled until the preview of the lines as typed is in, then sends those lines. |

- **`LoanReshape.tsx`.** The review thought its typed previews looked the same. `LoanReshape`'s are the same: each
  key in a charge amount read. It is fixed and tested.
- **`LoanStatement`, in the same file.** It is not the same. It reads only when the parts add up to the charge.
  Typing in one field can reach that total once at most, since only one value of a field matches. It is left as it
  was.
- **Edits in files other work touches.** In `LoanPlanner.tsx` and `loanQuote.ts` the edits are only the typed text
  passed through `useLoanSchedule`: one call, the signature and its doc line, and the option.

**Tests.**

- `review_area7.test.tsx`: all 4 pass, unchanged. Each now reaches the engine once.
- New in `ui/page.test.tsx` (3):
  - A typed scope is read once typing pauses, and only the last one typed, "123" to "123." included. Typing back to a
    scope already read reads nothing.
  - A new snapshot or a reload reads at once.
  - A read on its way is joined by a key that leaves its scope alone, and is stopped and never shown once another
    amount is typed.
- New `typedPreviews.test.tsx` (4). It uses the real bridge with Tauri's `invoke` standing in, as the review's tests
  do:
  - Review payment lines: typing "1234.56" reaches the engine once, and Save sends 1,234.56.
  - Review payment lines: Save waits while a newly typed charge's preview is pending.
  - Compare debts: the 500 comparison, still running when 600 is typed, is never shown. The 600 one is.
  - The payoff plan typed and saved at once: saved with 500 a month and the category's funding set read for that
    draft.
- Trial mutations: without `typed` in `LoanReshape`, or without the save's read in `LoanPlanForm`, the matching new
  test fails.

**The review tests' assumptions.** None was wrong, so none was edited. One observation: the phones' pauses are keyed
on the read's parameters (iOS `.task(id:)`, Android `rememberPage`). A key that doesn't change the amount ("1234" to
"1234.") doesn't restart their wait. At the tests' 120 ms between keys, a phone would read "1234" once along the way.
The desktop restarts on every key, as the review's tests expect.

## Tests

The final runs are on `c7e110c0`, after the merge of `lead/merge`.

- **Rust:** `cd crates && CARGO_INCREMENTAL=0 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services`.
  - 1,433 passed, 1 failed, 3 ignored, across 21 test binaries.
  - The failure is the translation test, `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`,
    as expected. The 3 ignored are the benchmarks.
  - Before the merge (`5ae67b7f`) the counts were the same. That is the review's 1,432 plus the new test.
- **Desktop:** `npx tsc --noEmit -p tsconfig.json` is clean.
  - `npx vitest run --testTimeout=60000`: 1,447 tests, 1,421 passed, 26 failed, all in `catalog.test.ts`. That is 13
    "translates every string the code uses" and 13 "has plural forms exactly where the code counts", the expected 26
    after the localization merge.
  - `review_area7.test.tsx`'s 4 and the 7 new tests pass.
  - Before the merge, the same run gave 1,434 passed and 13 failed (the catalog's 13).
- **Android:** `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a`, which rebuilt the Rust engine
  for arm64-v8a with these changes.
  - 749 tests, 748 passed, 1 failed, 0 skipped. 41 of them are in the widgets package.
  - The failure is `StringResourcesTest.everyStringIsTranslated`, as expected.

## Not done, or done only in part

- **iOS** was not built or tested. Its widget reads the same snapshot, which the fixture test shows is unchanged.
- **The desktop app** was not run by hand. Typing was checked through the bridge with Tauri's `invoke` standing in,
  as the review did.
- **All timings are this Mac's CPU.** The ratios carry over to the phones; the milliseconds do not.
