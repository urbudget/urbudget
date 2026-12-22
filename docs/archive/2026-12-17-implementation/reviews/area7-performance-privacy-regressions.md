# Review area 7: performance, privacy and regressions

This is an independent review of the December release candidate, `lead/merge` at `ebdc3d75`. It
is compared with the release it replaces, `6353eee2`, and checked against the approved plan
(`2026-12-17-urbudget-implementation-plan.md`). The reviewer did not write this code.

Every measurement here was run for this review, on this Mac, with synthetic budgets only. No
production service, real budget, phone, emulator or simulator was used. Each finding names the
rule it breaks. One finding is proved by failing tests committed beside this report
(`desktop/src/review_area7.test.tsx`). The others rest on measurements and file:line references,
because a timing test would be fragile.

## Findings

| ID | Severity | Platform | Summary |
|---|---|---|---|
| A7-F1 | minor | Shared engine: iOS and Android widgets | The widget snapshot works out the month's budget twice. It costs 1.7–1.9× the base's CPU on the same budgets and runs after every change. |
| A7-F2 | minor | Desktop | Four amount fields ask the engine for a whole-budget read at each keystroke. The phones wait for typing to pause. Proved by 4 failing tests. |
| A7-F3 | major for `lead/search`, not in this candidate | Shared engine on `lead/search` `096fbddf` | `lead/search`'s widget snapshot grows faster than the budget: about 2.4–3.7× per doubling. |

Two leads from `lead/search`'s `reports/engine.md` were checked:

- **The attention read takes 0.6–0.8 s on 50,611 transactions: confirmed.** It took 596–691 ms of
  CPU. The read exists only on `lead/search`, not in this candidate.
- **About 2 GB of resident memory during saves, from `native_apply_patch` replying with the whole
  budget: refuted for the apps.** No client calls `native_apply_patch`. The phones' edit path
  (`edit_budget`) used 750 → 752 MB over 8 edits.

No privacy finding: every sampled surface held up. No regression was found in older budgets
opening, in the default format, or in deleted or weakened tests.

### A7-F1 (minor): the widget snapshot works out the month twice

**Where:**

- `crates/urbudget-core/src/widgets.rs:409`: `snapshot_with` calls `engine::calculate_in(b, &month,
  &context)`.
- `widgets.rs:523`: it then calls `owed(…)`.
- `widgets.rs:921-923`: `owed` calls `occurrences::read` and then `funding::reserve`.
- `crates/urbudget-core/src/funding.rs:746-750`: `reserve` calls `engine::calculate_history_in(b,
  &last, context)`.
- `crates/urbudget-core/src/engine.rs:20-34`: both `calculate_in` and `calculate_history_in` are
  `calculate_range_at` over the same months.

So every widget write walks the budget's whole history twice. At base, `widgets.rs` called
`engine::calculate_at` once.

**Who runs it:**

- iOS: `WidgetSync.schedule` runs 1 s after the last change (`ios/UrBudget/Widgets/WidgetSync.swift:19-26`),
  on every `store.version` change (`ios/UrBudget/App/UrBudgetApp.swift:164`).
- Android: `widgets/WidgetRefresher.kt:75-112`.
- `query_budget` takes a working copy and releases the store lock first
  (`crates/urbudget-services/src/runtime.rs:1409-1415`). So an edit never waits for the widget.
  The cost is CPU and battery after each change.

**Evidence, base against candidate.** These are process CPU medians, in ms, on the same budgets.
The method is described under "Performance: base against candidate" below.

| Budget | Base CPU | Candidate CPU | × | Reply bytes | 1-minute loads (base / candidate) |
|---|---|---|---|---|---|
| rep (10,000 transactions) | 19.4 | 32.8 | 1.70 | 21,632 → 21,685 | 45.6–60.9 / 45.6–56.9 |
| long (30,000) | 63.7 | 123.7 | 1.94 | 33,644 → 33,697 | 28.7–108.2 / 28.1–38.1 |
| l11 (50,000, 24 schedules) | 124.1 | 228.3 | 1.84 | 39,482 → 40,356 | 20.8–224.9 / 32.5–121.7 |

- The l11 rounds show the same ratio at every load. Base CPU was 119.7–146.1 ms and candidate CPU
  207.9–232.2 ms.
- The cost grows with the budget's size and no faster. On the December budget below,
  `widgets::snapshot` took 160 → 283 → 427 → 871 ms of CPU at 13,111 / 25,611 / 50,611 / 100,611
  transactions.
- At 50,611 transactions with planned loans (load 22–34), the snapshot took 401 ms of CPU. That
  includes `calculate_in` 65 ms, `occurrences::read` 143 ms and `funding::reserve` 79 ms.

**Expected:** plan §10 *Performance*: "Index once per revision". The engine already shares one
walk between readers: `funding.rs:744-745` says of `reserve` that "one walk serves both".

**Suggested fix:** call `calculate_history_in` once, through the agenda's last month. Take the
widget month's summary from it (with `hold_back_future`, as `calculate_in` does). Pass that
history to a `reserve` variant, the same way `reserve` already accepts occurrences read earlier.

### A7-F2 (minor): desktop amount fields read the whole budget at each keystroke

**Where.** Each of these calls `usePageData` with the typed value in its scope, so each new value
starts a read at once:

- **Record payment:** `desktop/src/LoanPayment.tsx:104-110` (`loanPaymentPreview`).
- **Compare debts:** `desktop/src/LoanCompare.tsx:33-41` (`loanCompare`).
- **Payoff plan:** `desktop/src/LoanPlanForm.tsx:17-26` and `:86-100` (`loanPlanSetup` with the
  draft plan).
- **Target editor:** `desktop/src/TargetEditor.tsx:76-85` and `:256-260` (`forecastTreatment` with
  the draft target).
- **Not tested:** the same pattern looks to apply to `LoanReshape.tsx:66-71` and `:230-234`, which
  read on every typed line.

**What each read does in Rust:**

- `desktop/src-tauri/src/lib.rs:359-365` (`loan_read`) runs `Database::read`
  (`crates/urbudget-services/src/lib.rs:53-57`). That copies the draft under the store lock, then
  runs the read over every transaction.
- `loanPaymentPreview` copies the budget again (`crates/urbudget-core/src/loan_reads.rs:422`).
- `forecastTreatment` with a draft runs the Forecast twice and copies the budget once more
  (`crates/urbudget-core/src/forecast_treatment.rs:346`, `:359-361`).

**The bridge.** It runs one command at a time (`desktop/src/bridge.ts:101-123`):

- A queued read that is already obsolete never reaches Rust.
- A read in flight runs to its end and holds the queue. That includes any save and the budget
  page's calculation queued behind it.
- So between 2 and all 6 of the reads for "1234.56" reach the engine, depending on typing speed
  against read time. The final read always waits for the one in flight.

**Evidence: failing tests.** `desktop/src/review_area7.test.tsx` runs the real bridge, with Tauri's
`invoke` standing in for Rust. The stand-in answers a read in 100 ms; keys are 120 ms apart.
Typing "1234.56" sends **6** reads to the engine in each form. Expected: 1.

```
× A7-F2: Record payment reads its preview once typing pauses, not at each key       expected 6 to be 1
× A7-F2: Compare debts reads its comparison once typing pauses, not at each key     expected 6 to be 1
× A7-F2: the payoff plan form reads its setup once typing pauses, not at each key   expected 6 to be 1
× A7-F2: the target editor reads the Forecast treatment once typing pauses, not at each key   expected 6 to be 1
```

**Evidence: what each read costs.** The engine's CPU for each read at 50,611 transactions, on the
December budget, at 1-minute load 22–34:

| Read | CPU per read |
|---|---|
| `loanCompare` | 501 ms |
| `forecastTreatment` with a draft | 211 ms |
| `loanPlanSetup` | 104 ms |
| `loanPaymentPreview` | 68 ms |
| The draft copy every desktop read makes first | 8.4 ms |

Typing a 7-character amount into Compare debts can cost up to about 3 s of CPU. The final
comparison can arrive up to about 0.5 s late.

**Expected:**

- Plan §10 *Performance*: "Do not rebuild the whole register on every keystroke, run a report per
  row …".
- The phones wait for a pause:
  - iOS waits 150 ms: `ios/UrBudget/Screens/Planning/LoanPayoffViews.swift:766`, `:916`, `:1129`,
    `:1279` and `LoanPlannerView.swift:1259`.
  - Android waits 150 ms: `android/app/src/main/java/app/urbudget/nativeapp/ui/LoanHeader.kt:298`
    and `ui/LoanPayoff.kt:492`, `:595`, `:720`, `:805`.
  - Both read the Forecast treatment when the keypad closes, "not at each key":
    `ios/UrBudget/Screens/Budget/CategorySheet.swift:834-835`, `ui/BudgetSheets.kt:516`.
- At base `6353eee2`, the desktop had none of these reads. The planner worked out the payoff from a
  few numbers (`api.projectLoan`). `LoanPayment.tsx` made no engine call.

**Suggested fix:** wait about 150 ms with no typing before these reads, as the phones do. This
could go in each caller, or be a `usePageData` option used by all of them.

### A7-F3 (major for `lead/search`; not in this candidate): widget snapshot grows faster than the budget

**Where:** `crates/urbudget-core/src/widgets.rs:529-531` on `lead/search` (`096fbddf`). For each
"needs a category" entry, the code looks for its transaction with
`b.transactions.iter().find(|t| t.id == n.transaction_id)`. That is a scan of every transaction for
each entry: work proportional to (transactions) × (entries).

**Evidence:**

- The synthetic budget has one entry per 16 transactions: 781 / 1,562 / 3,125 entries at 13,111 /
  25,611 / 50,611 transactions.
- `needs_category` itself is linear: 5.5 → 10.7 → 22.9 ms.
- `widgets::snapshot` CPU on `lead/search`, in two runs:

| Run | Transactions | CPU (ms) | Growth per doubling | 1-minute loads |
|---|---|---|---|---|
| 1 | 13,111 / 25,611 / 50,611 | 87 → 207 → 565 | ×2.4, ×2.7 | 30, 37, 57 |
| 2 | 25,611 / 50,611 / 100,611 | 186 → 696 → 1,897 | ×3.7, ×2.7 | 52, 38, 24 |

- Run 2's load fell as the budget grew, so the load can't explain the growth.
- On this candidate, the same budget took 283 → 427 → 871 ms (×1.5, ×2.0 per doubling).

The cause comes from reading the code. It was not profiled, but the curve matches it.

**Expected:** grows with the budget, as on this candidate. Plan §10: "Index once per revision."

**Suggested fix:** before `lead/search` merges, look up the payees through a map from id to payee
built once, or have `attention::needs_category` return each entry's payee. It already walks every
transaction.

### Leads

**The attention read (`lead/search` only).** The lead from `reports/engine.md:146` was 549–821 ms.
Measured on `lead/search` `096fbddf` with the December budget, 3 rounds each:

| Transactions | CPU | Wall | 1-minute load |
|---|---|---|---|
| 25,611 | 267–272 ms | — | 37–52 |
| 50,611 | 691 ms | 694 ms | 24–38 |
| 50,611 (second run) | 596 ms | — | 57 at the start |
| 100,611 | 1,437 ms | — | 16–24 |

So the lead is confirmed. The read combines:

- `calculate_in`;
- `occurrences::read`, which builds each planned loan's timeline;
- `funding::reserve` (history);
- `loan_timeline::for_loan` for each planned loan, twice more (`attention.rs:489`, `:537` on
  `lead/search`);
- `funding::loan_forecast`.

Sharing the timelines would roughly halve it. This is not a finding against this candidate.

**About 2 GB of resident memory during saves.** The lead is in `reports/engine.md:201-202`. The
test made 8 edits that each change one transaction's status, on l11, in a fresh process:

| Path | Build | Resident memory (start → peak) | Reply |
|---|---|---|---|
| `edit_budget` (the phones' path) | base | 886 → 970 MB | 27 KB |
| `edit_budget` | candidate | 750 → 752 MB | 36 KB |
| `native_apply_patch` | base | 775 → 1,215 MB | 19.4 MB |
| `native_apply_patch` | candidate | 783 → 1,169 MB | 19.4 MB |

The `native_apply_patch` rows overstate the growth: this test also read the saved budget before
each edit.

No client calls `native_apply_patch`:

- iOS edits go through `edit_budget` (`ios/UrBudget/Core/BudgetStore.swift:258`).
- Android edits go through `edit_budget` (`SqliteBudgetStorage.kt:76`). `native_apply_patch`
  appears only in the list of methods after which Android refreshes its widgets
  (`NativeServices.kt:121`) and in tests.
- The desktop saves with `apply_patch` and `commit`.

The 1.8–2.1 GB in the lead came from `lead/search`'s `examples/search_bench.rs:297-353`, which saves
through `native_apply_patch`. Refuted for the apps. The bench should save through `edit_budget`.

## Performance: base against candidate

**Method:**

- Base: a detached worktree at `6353eee2`. Candidate: this branch. Each had its own
  `CARGO_TARGET_DIR`, seeded by an APFS clone.
- A shared target directory gives the second tree's build the first tree's binary, so the base
  and candidate binaries were checked to differ.
- The scratch bench used only APIs present in both builds:
  - the services `Runtime`;
  - `query_budget` → `commands::read`;
  - `edit_budget`;
  - `sync_merge::merge`;
  - `Store::apply_patch` / `commit`.
- Budgets come from `fixture()` in `desktop/src-tauri/tests/performance.rs`:
  - rep: 10,000 transactions, 60 months, 60 categories;
  - long: 30,000 transactions, 120 months, 100 categories;
  - l11: 50,000 transactions, 60 months, 100 categories, 24 schedules.
- Each round was one process, with a warm-up and then 5 repetitions per operation. Base and
  candidate rounds alternated, 4 rounds per side.
- Process CPU was read with `clock_gettime(CLOCK_PROCESS_CPUTIME_ID)` and wall time with
  `Instant`. The 1-minute load was recorded at the start of each round.
- The Mac was shared with other agents' suites and builds, with a 1-minute load of 15–300. So CPU
  is the figure to compare, as the coordinator asked.
- The table gives the median of the 4 rounds' medians.

**Results.** CPU and wall times in ms:

| Budget | Operation | Base CPU | Candidate CPU | × | Base wall | Candidate wall |
|---|---|---|---|---|---|---|
| rep | open + light load | 85.9 | 82.0 | 0.95 | 90.5 | 83.0 |
| rep | budget calculation (day) | 14.8 | 14.8 | 1.00 | 14.8 | 14.8 |
| rep | reports (all) | 27.6 | 27.6 | 1.00 | 27.7 | 28.3 |
| rep | register (`ledger`) | 29.3 | 27.8 | 0.95 | 29.4 | 27.9 |
| rep | Forecast | 28.4 | 27.3 | 0.96 | 32.6 | 27.4 |
| rep | widget snapshot | 19.4 | 32.8 | **1.70** | 20.0 | 32.9 |
| rep | phone edit: status | 60.9 | 0.5 | 0.01 | 70.2 | 0.5 |
| rep | phone edit: line | 55.8 | 47.8 | 0.86 | 62.1 | 48.9 |
| rep | sync merge | 17.6 | 18.6 | 1.06 | 18.1 | 18.7 |
| long | open + light load | 246.3 | 263.2 | 1.07 | 250.3 | 282.5 |
| long | budget calculation (day) | 49.6 | 54.8 | 1.10 | 49.8 | 55.6 |
| long | reports (all) | 87.4 | 97.9 | 1.12 | 87.5 | 108.3 |
| long | register | 92.4 | 94.0 | 1.02 | 94.4 | 141.6 |
| long | Forecast | 97.3 | 108.2 | 1.11 | 98.2 | 136.0 |
| long | widget snapshot | 63.7 | 123.7 | **1.94** | 66.3 | 156.3 |
| long | phone edit: status | 219.4 | 0.7 | 0.00 | 243.7 | 0.8 |
| long | phone edit: line | 196.6 | 168.3 | 0.86 | 239.8 | 209.8 |
| long | sync merge | 61.6 | 64.0 | 1.04 | 65.0 | 151.8 |
| l11 | open + light load | 455.4 | 465.8 | 1.02 | 776.2 | 1132.4 |
| l11 | budget calculation (day) | 94.5 | 95.8 | 1.01 | 269.3 | 186.7 |
| l11 | reports (all) | 184.3 | 178.5 | 0.97 | 472.6 | 451.9 |
| l11 | register | 183.2 | 181.7 | 0.99 | 433.6 | 361.8 |
| l11 | Forecast | 187.3 | 193.4 | 1.03 | 465.5 | 362.8 |
| l11 | widget snapshot | 124.1 | 228.3 | **1.84** | 280.2 | 591.4 |
| l11 | phone edit: status | 331.6 | 1.0 | 0.00 | 931.6 | 1.1 |
| l11 | phone edit: line | 303.4 | 263.4 | 0.87 | 744.9 | 566.3 |
| l11 | sync merge | 107.6 | 112.9 | 1.05 | 219.0 | 269.9 |
| rep | desktop save (`apply_patch` + `commit`), memo | 11.9 | 12.1 | 1.02 | 16.1 | 16.2 |
| l11 | desktop save, memo | 87.5 | 97.8 | 1.12 | 118.9 | 150.9 |
| l11 | desktop save, amount | 84.9 | 98.6 | 1.16 | 115.1 | 144.3 |

**1-minute loads per round:**

| Budget | Base | Candidate |
|---|---|---|
| rep | 45.6–60.9 | 45.6–56.9 |
| long | 28.7–108.2 | 28.1–38.1 |
| l11 | 20.8–224.9 | 32.5–121.7 |
| Desktop saves | 47.2–60.2 | 49.0–55.9 |

**Reading:**

- The widget snapshot is the one clear regression (A7-F1).
- A phone status edit is 100–300× faster: December's status fast path.
- A phone line edit is 13–14% cheaper.
- Opening, the budget calculation, reports, the register, the Forecast and sync merge are within
  0.95–1.12×, with no consistent direction across sizes.
- A desktop save costs 12–16% more CPU at 50,000 transactions (about 11–14 ms). That is the price
  of brief 01's commit review, and it was left as an observation.
- The budget calculation's reply grew 35% (rep 16 → 22 KB, l11 26 → 36 KB), and phone edit replies
  by the same amount. That comes from the new per-category fields in `domain.rs`
  (`target_progress`, `target_period`, `available_indicator`, `effective_target`, `funded`,
  `total`). It is still small: a mobile edit never carries the budget.

**December's own paths: how they grow.** This used a December-only budget: l11's generator plus
500 receipts, 24 schedules, 5 planned loans and labels (`invariant::label`). Each figure is a CPU
median of 3, in ms:

| Operation | 13,111 | 25,611 | 50,611 | 100,611 | Growth per doubling |
|---|---|---|---|---|---|
| `calculate_in` (day) | 33 | 63 | 86 | 184 | 1.9, 1.4, 2.1 |
| `occurrences::read` | 61 | 115 | 185 | 360 | 1.9, 1.6, 1.9 |
| `funding::reserve` | 64 | 89 | 126 | 187 | 1.4, 1.4, 1.5 |
| `widgets::snapshot` | 160 | 283 | 427 | 871 | 1.8, 1.5, 2.0 |
| `guideCheckin` | 72 | 123 | 215 | 411 | 1.7, 1.8, 1.9 |
| Forecast | 66 | 111 | 208 | 356 | 1.7, 1.9, 1.7 |
| `loanSummary` (one loan) | 50 | 93 | 165 | 303 | 1.9, 1.8, 1.8 |
| `fundingReservations` | 117 | 216 | 345 | 435 | 1.9, 1.6, 1.3 |
| `loanCompare` | 264 | 467 | 919 | 1,121 | 1.8, 2.0, 1.2 |
| Phone edit: line (day) | 121 | 183 | 357 | 433 | 1.5, 2.0, 1.2 |
| Phone edit: status (day) | 1.0 | 1.7 | 1.5 | 1.1 | constant |

- The 1-minute loads per size were 51/47, 47/237, 237/89 and 89/137, at the start and end of each
  size.
- Nothing grows faster than about 2.1× per doubling. No December path in this candidate is worse
  than linear.
- Schedules (0.2 ms) and a status edit (about 1 ms) do not grow at all. This agrees with "A
  status-only edit must not trigger a full loan projection or label scan" (§10).

## Privacy: checked and found correct

**Nothing new leaves the device:**

- The December diff (`6353eee2..HEAD`) adds no network call, URL or header.
- Cloud v2 changes are the format floor and the update mark only.
- No dependency changed in any `Cargo.toml`, `package.json`, Gradle file or `project.yml`.
- No crash-reporting or analytics library is present in any of the three apps.

**Logs:**

- No new product logging.
- Android logs class names only, and its `traced` sections carry names only.
- iOS's `NSLog` is only in `DebugSyncQA`.
- The sync recovery note is generic text.

**Hide amounts stays on the device, out of the budget and sync:**

- Desktop: `localStorage` `lb:prefs` (`desktop/src/prefs.ts:36-58`). No engine call on toggle
  (`privacy.test.tsx`).
- iOS: `UserDefaults.standard` `hideAmounts` (`AmountPrivacy.swift`), not the App Group.
- Android: SharedPreferences `native-preferences`, with `allowBackup="false"` and
  `fullBackupContent="false"`.
- No `hideAmounts` key exists in `crates/` or `desktop/src-tauri/`.
- Each phone has a `togglingChangesNothingInTheBudget` test. Android's `AmountPrivacyTest` passed
  (7 tests).

**Clipboard:** new copies on all three clients are gated by `RealValues` / `realValues.ask`.

**Notifications:**

- The weekly check-in is generic on both phones.
- Android's shopping-run notification shows amounts, as it did at base.

**Widgets:**

- New text uses the widget's own money formatting, which honours its privacy setting.
- The `assign` deep link with an amount is unchanged from base and stays on the device.
- Android's `WidgetDataTest` (34) and `WidgetLinkKeyTest` (3) passed.

**Assistant and MCP:**

- The new label tools are scoped, and refuse without naming labels.
- `row()` without a scope has no subcategories.
- Memos follow `share_memos`.
- Credit limits in `get_setup` were already there at base.

**Masked surfaces sampled:**

- Desktop money-move descriptions (`MovesPopover`, `BudgetInspector` use `Masked`).
- `Guide.tsx`: its exact figures are lesson examples, not budget data.
- Android's conflict viewer: masked, with a reveal.
- Engine guide phrases use `{amount}` placeholders, filled in on the device.
- Saved views on all three platforms show no amounts.
- Android's `PrivacySweepTest` passed (11).
- The desktop privacy sweep tests passed in the full run.

## Regressions: checked and found correct

**Size of the change:** `git diff 6353eee2..HEAD --stat` gives 639 files (+105,532 / −6,927) in 373
commits. 26 of those commits come before the plan's own baseline, `a58384ea`.

**Deleted test lines.** The largest removals since `a58384ea` were read one by one. Each has a
reason in the plan:

- `Planning.test.tsx` (−152): the planner was redesigned in brief 06.
- `bankNames.test.ts` (−60), `payees.test.ts` (−59), `budgetEdits.test.ts` (−21),
  `PayeeIndexTest.kt` (−17), `PlanningMathTest`, `useLearnPayee` and moves: the logic moved into
  the engine, which has its own tests. For example, `category_replace/tests.rs:180-187` unpairs a
  loan category.
- `BankReviewDefaultsTest` and `BankImport`: B03 changed the defaults, as planned.
- `PageLoadingGuardTest`'s allowlist, `setup.test` (`balanceMode` added) and `TransactionRow`:
  small and additive.

**Skipped or ignored tests.** None was added except three new synthetic benchmarks, ignored by
design: `funding_performance`, the labelled-budget timings and L11 in `performance.rs`.

**Default format:**

- `format.rs:20-26`: `DEFAULT_BUDGET_SCHEMA = 2`, `DEFAULT_STORAGE_PROTOCOL = 3`, maximums 3 and 4.
- `Requirement::default()` is schema 2. Only a reason found by `required` / `required_by_patch`
  raises it.

**Older budgets open:**

- **A base QA budget.** Base `make-qa-budget.mjs` made it: 2,491 transactions, file
  `user_version` 2. The candidate opened it at `schemaVersion` 2. The budget calculation, reports,
  both loan summaries, the widget snapshot, `guideCheckin` and schedules all answered. After
  status, memo and assignment edits it was still `schemaVersion` 2, with file `user_version` 3.
- **A base-created phone library** (rep). The candidate opened it in 105 ms and saved an edit at
  storage version 3. The base build then reopened it (92 ms).
- So ordinary budgets stay at schema 2 / protocol 3.

**Unchanged from base:** schedules and payee rules.

## Test runs on this branch (`ebdc3d75` plus this review's test)

- **Rust:** `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` (with
  `CARGO_INCREMENTAL=0`), started at a 1-minute load of 9.
  - 1,432 passed, 1 failed, 3 ignored, across 21 test binaries.
  - The failure is the translation test, which fails by design.
  - The ignored three are the benchmarks.
  - Review 2's tests now pass.
- **Desktop:** `npx tsc --noEmit -p tsconfig.json` is clean.
  - The final `npx vitest run`, at a 1-minute load of 10–24, gave 17 failures in 1,440 tests: the
    13 expected in `catalog.test.ts` and this review's 4, as intended.
  - An earlier full run, at a 1-minute load near 300 and before this review's fourth test, also
    failed two others: `LoanHeader.test.tsx` ("answers the questions imports raise …") and
    `LoanPlurals.review.test.tsx`. Both passed in the run at low load, and `LoanHeader.test.tsx`
    passed 12 of 12 alone. They look timing-sensitive under heavy load. Not a finding.
- **Android:** `:app:testDebugUnitTest --tests` for `AmountPrivacyTest`, `PrivacySweepTest` and
  `widgets.*`. 55 run, 55 passed.

## Not checked, or checked only in part

- **iOS:** not built or tested. No simulator was used, because of the shared machine's load. iOS
  privacy was checked by reading the code.
- **Screen readers:** VoiceOver and TalkBack were not run, and no real device was used.
- **Windows** builds were not run.
- **The full Android unit suite** and instrumented tests were not run: only the privacy and widget
  classes above.
- **On phones**, all timings are this Mac's CPU, and phones are slower. The ratios and growth
  shapes carry over; the milliseconds do not.
- **A7-F2 on the running desktop app:** the cost on a real large budget is put together from engine
  timings and the bridge test. It was not timed end to end in the Tauri app.
- **`LoanReshape.tsx`'s** typed-line previews look like A7-F2 but have no test.
- **Clipboard, notifications, accessibility text, exports, and the assistant and MCP payloads**
  were checked by reading the code and a sample of surfaces, not exhaustively.
