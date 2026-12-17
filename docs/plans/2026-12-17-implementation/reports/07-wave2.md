# 07 · Funding, Quick assign and Forecast: wave 2

Scope: one funding and projection result for linked loan goals, and B02 (what is due now, counted
once) on Rust, desktop, iOS and Android. Requests: loans = 36, B02 = 43, F08 = 52, F11 = 53.

## 1. Branch and commits

- Branch `worktree-agent-aaec665abb8c19d71`, worktree
  `/Users/ahmedhoranieh/Documents/projects/urbudget/.claude/worktrees/agent-aaec665abb8c19d71`,
  based on the integration commit `1f7d5128`. Brief 05 wave 2 (`b7d12107`, which includes 01's
  sync merge) is merged in. Nothing was pushed or merged elsewhere.

| Commit | Summary |
| --- | --- |
| `37cfc015` | One funding result for linked loan goals (Requests 36, 52) |
| `fa4dd8a6` | Forecast counts what is due now once, and planned loan payments (Request 43, B02) |
| `1d32b2ac` | Quick assign keeps its remaining capacity; planned loans read without the whole ledger (Requests 36, 52) |
| `50d9b54e` | Desktop: the effective target for linked loan goals, Forecast due now, and the day in calculations (Requests 36, 43, 52, 53) |
| `620a6e58` | Merge of brief 05 wave 2 (`b7d12107`); X14 on a shared fixture; Quick assign's preview day checked in the workflow (Requests 36, 52) |
| `92f6f6c2` | Android: the effective target, Forecast due now, and the day in calculations (Requests 36, 43, 52) |
| `c8970957` | L05 as worded: 500 covers the minimums, 600 gives a 75 card payment its share before the extra (Requests 36, 52) |
| `dc632e6e` | iOS: the effective target, Forecast due now, and the day in calculations (Requests 36, 43, 52) |
| (tip) | This report and `inventory/07.md` |

Merge conflicts with 05 (`620a6e58`):
- Imports in `CategoryRow.tsx` and `TargetEditor.tsx`: kept both sides.
- `bridge.ts`: kept this brief's `CalculationOptions` and `calculationDay` together with 05/10's `asked` helper.
- `forms.tsx`: kept the linked-goal wrapper around 10's `PrivateAmountInput`.

`loan_reads.rs` merged cleanly. Nothing here used `loan_records::uses_new_records`.

## 2. Delivered

### Rust (`crates/urbudget-core`)

**Calculation context**
- `engine::calculate_in(b, month, &CalculationContext)` and `calculate_history_in`. `calculate_range_at` takes the day.
- `engine::calculation_day(b, as_of)` reads the ephemeral `calculationAsOfDate` only when it is valid and inside the as-of month. It is never saved.
- `calculate_at`/`calculate` keep their month-only behaviour. Ordinary categories' figures don't change with a day: `effectiveTarget` is emitted only for linked LOAN goals, and every earlier engine test still passes unchanged.
- The `calculate` read accepts `asOfDate` (or `today`/`context`) through `CalculationContext::from_params`.

**One effective target** (`funding.rs`, new)
- A category whose goal is `{"goal_type":"LOAN","loanAccountIds":[…]}` with a stored `target` of 0 gets its target from the plans of its loans.
- What it needs: arrears, plus earlier open scheduled extras, plus this month's required payment, scheduled extra and unscheduled extra, minus available. The unscheduled extra is dropped while the goal is snoozed.
- A later month first reserves its carry for earlier commitments (`heldForEarlier`, `heldUntil`).
- `removableSurplus` is clamped to what the assignment, not carry, makes removable. A 450 plan with 500 assigned leaves 50 removable, snoozed or not; 500 that is all carry leaves 0.
- The result is `CategorySummary.effectiveTarget`, the `EffectiveTarget` fields listed in section 3. `monthTarget`, `targetFundingRequired`/`Funded`, `needed`, `targetDue` and `targetProgress` are filled from it, so every existing reader sees the plan's figures.
- Two loans sharing a category reserve once, in due order. The last installment is capped at what is owed.

**Reservations service**
- `funding::reservations(b, &ctx, through) -> Reservations`:
  - covers every outflow occurrence from the context's day through `through`, plus grouped arrears;
  - allocates each category's money once, in due order;
  - each item has a status (`funded`, `short` or `unknown`) and the evidence it rests on (`paid`, `available`, `carry`, `assignment`, `posting` or `none`).
- `Reservations::schedule(schedule_id, due_date)` finds a schedule's occurrence.
- `funding::loan_share(b, &ctx, loan)` fills `LoanRead.funded` and `LoanRead.remaining` in 05's `loan_reads.rs`.

**Quick assign**
- *Underfunded* (`workflows.rs`, `funding::underfunded_requests`): a linked loan is funded in stages.
  - Stage 0 is its deficit alone.
  - Minimums and scheduled payments then go by due date, among the other targets.
  - The voluntary extra comes last, after card payments, from the room that is left.
- *Reduce overfunding* takes only `removableSurplus` from a linked category.
- *Preview/apply fingerprint*:
  - `underfundedPreview` now reports `asOfDate` (today, when the as-of month is current).
  - `autoAssign` accepts `expectedAsOfDate`. `quick_assign::accept_day` refuses a different day with "The date changed. Refresh the preview before applying it." It then calculates with that day, and `restore_day` puts back what the budget had.
  - A preview made before midnight therefore can't be applied after it, even within one month.

**B02 Forecast** (`ahead.rs`, and the Forecast section of `reports.rs`)
- *What is due now*: unentered occurrences already due, including one due today.
  - They are grouped per schedule leg: one event on the first future day, carrying `dueDate` (the earliest) and `count`.
  - Today's point is the actual ledger balance. The final balance counts each item once.
- `dueNow` lists each group: kind, schedule or loan, payee, account, category, amount, `dueDate`, `latest`, `count`, and `date` (the day it is counted on).
  - Overdue income is listed but not counted until it is entered (`date` absent).
  - A forecast ending today lists what is due without counting it.
  - The engine scopes `dueNow` to the requested accounts, on either side of a transfer.
- *Planned loan payments* (`PlannedKind::Loan`): what each installment still needs after entered transfers and open linked-schedule cash, so 350 scheduled plus 100 planned counts 450 once.
  - `incomplete` is set when a plan couldn't be projected.
- *Everyday spending*: historical loan spending is taken out of the everyday estimate once.

### Desktop

- **`effectiveTarget.ts`** (new): `isLinked`, `hasTarget`, `targetAmount`, `snoozedIn` and `overfunded`.
  - A linked goal counts as snoozed only when no required amount is unmet.
  - It is overfunded only by `removableSurplus`.
- These helpers replace stored-target checks in `CategoryRow.tsx` (state and target text), `BudgetInspector.tsx` (`hasTargets`), and `BudgetPage.tsx` (the overfunded view, plus the menu label "Edit plan…", "Edit target…" or "Create target…").
- **`BudgetInspector.tsx`**: a new `LinkedFunding` block shows:
  - the plan or plans and their progress;
  - "Unpaid from earlier months", "Minimum payment", "Scheduled extra" and "Extra payment" (or "(snoozed)");
  - "{held} held for {date} · {free} free";
  - a past-due notice and the membership notice.

  The ordinary target figures show only when there is no effective target.
- **`TargetEditor.tsx`**: a linked category shows "Edit plan", with an explanation and "Open planner" or "Open planner for {account}", through `useLoanActions().plan`. It never edits a stored amount.
  - The F11 treatment parts are extracted and exported (`savedTreatment`, `useTreatmentRead`, `saveWithTreatment`, `TreatmentField`).
- **`forms.tsx` `CategoryForm`**: shows the F11 treatment field and saves the category and its treatment as one change.
  - A linked goal hides the amount and target fields and explains why.
  - `App.tsx` passes `budget` and `transform`.
- **`LoanHeader.tsx`**: a LOAN goal shows "Edit plan" instead of "Use this payment as target".
- **`reports/Forecast.tsx`** and **`reports.css`**:
  - a "Due now · Not entered yet" panel, whose rows say "Counted on {date}", "Not counted until it's entered" or "Not counted: the forecast ends today";
  - rows already due show "due {date}" or "{count} due since {date}";
  - loan rows are titled "… · planned loan payment";
  - an incomplete notice.
- **The day in calculations**:
  - `useCalculationMonth.ts` wakes at local midnight; a new `useCalculationDay()` gives the day.
  - `useBudget.ts` keys its months cache by day and sends `asOfDate`.
  - `bridge.ts` gives `CalculationOptions` an `asOfDate`.
  - Tauri `calculate_budget` takes `as_of_date`, and `calculation_context` inserts today's day for the current month.
  - `QuickAssign.tsx` keys previews by `asOfDate` and sends it as `expectedAsOfDate` on apply.

### iOS

- **`Core/CategoryStatus.swift`** gets `enum EffectiveTarget` (`of`, `linked`, `has`, `amount`, `snoozed`, `overfunded`, `loanIds`). `CategoryStatus` and `BudgetModel.overfunded` use it.
- **`CategorySheet.swift`**:
  - The target row shows `LinkedTargetRows`: the loan plan, its parts, what is held for an earlier date, and the notices.
  - "Edit plan" opens `LinkedTargetPage`, whose "Open planner" buttons go to each loan's planner.
  - `loanSection` shows "Edit plan" for a LOAN goal.
  - `quickAssignParams` sends `expectedAsOfDate`.
- **`UnassignedSheet.swift`**: a group's Underfunded preview keeps its day and applies with it.
- **`BudgetStore.swift`**: `query_budget` sends `asOfDate` from one `Dates.today` read.
- **Forecast** (`ReportModels.swift`, `ReportBodies.swift`):
  - parses `dueNow`, `incomplete`, event `dueDate`/`count`, and planned `kind`/`loanAccountId`/`dueDate`/`count`;
  - adds a "Due now · Not entered yet" section, due labels on rows, loan rows titled "… · planned loan payment", and the incomplete footer.

### Android

- **`CategoryStatus.kt`** gets `object EffectiveTargets`, used by `CategoryStatuses` and `BudgetModel.overfunded`.
- **`BudgetSheets.kt`**:
  - `LinkedTargetRows` and `LinkedTargetPage`, with "Edit plan" and "Open planner for …";
  - `quickAssignParams` reads the day once and sends `expectedAsOfDate`;
  - the Quick assign dialog remembers its params, so its preview and apply share one day.
- **`LoanHeader.kt`**: "Edit plan" for a LOAN goal.
- **`BudgetRepository.kt`** and **`BudgetScreen.kt`**: calculations send `asOfMonth` and `asOfDate` from one clock read.
- **`ReportMath.kt`** and **`ui/ReportViews.kt`**: the same B02 fields; a "Due now" card before Coming up; due labels in the warning colour; loan rows; the incomplete note.

### Shared fixtures

- `shared/fixtures/forecast-due-now.json` (B02): Rust writes it, and desktop, Android and iOS read it.
- `shared/fixtures/loan-funding-x14.json` (X14): written and checked by the Rust test (`UPDATE_FIXTURES=1` rewrites it); Android and iOS read it.

## 3. Contracts published

- **`calculate` read**: params `month`, plus optional `asOfMonth` and `asOfDate` (or `today`/`context`). `asOfDate` must lie in the as-of month.
  - Each `CategorySummary` may carry `effectiveTarget` (camelCase): `kind`, `amount`, `loanIds`, `active`, `snoozed`, `edit` (`plan`), `paid`, `arrears`, `required`, `scheduledExtra`, `unscheduledExtra`, `otherScheduled`, `heldForEarlier`, `heldUntil?`, `free`, `unmetRequired`, `unmetOptional`, `overdue`, `queue[]`, `loans[]`, `removableSurplus?`, `review?`, `incomplete?`.
- **`fundingReservations` read**: params `asOfDate`/`context` and `through`. Returns `Reservations {asOfDate, through, items[Reservation], arrears[ArrearsReservation], incomplete}`.
  - Each `Reservation` has `key`, `source`, `categoryId?`, `dueDate`, `projectionDate`, `remaining`, `reserved`, `status` (`funded`, `short` or `unknown`), `shortfall?`, `evidence` and `overdue`.
- **Rust API**:
  - `funding::reservations(&Budget, &CalculationContext, through)`
  - `Reservations::schedule(schedule_id, due_date)`
  - `funding::loan_share(&Budget, &CalculationContext, loan) -> Option<(funded, remaining)>`
  - `funding::removable(&CategorySummary)`
  - `funding::is_linked` / `funding::linked_loans(&Category)`
- **For brief 09**: call `funding::reservations(b, &CalculationContext::new(month, Some(today)), through)` and look up a bill with `Reservations::schedule(schedule_id, due_date)`, in place of the private `widgets.rs::funding`. A loan's occurrences are `items` whose `key.kind == "loan"`.
- **For brief 06**: `LoanRead.funded` and `LoanRead.remaining` are now filled. Loan screens can show per-occurrence status from `fundingReservations`. A category's "Edit plan" calls each client's existing planner action (`useLoanActions().plan`, `LocalLoanActions`, the iOS planner route).
- **`underfundedPreview`** now returns `asOfDate`. **`autoAssign`** accepts an optional `expectedAsOfDate`; callers without it behave as before.
- **Forecast read**:
  - `dueNow[{kind, scheduleId?, loanAccountId?, payee, accountId, categoryId?, amount, dueDate, latest, count, date?}]` and `incomplete`;
  - events gain `dueDate?` and `count`;
  - planned items gain `kind` (`bill`, `income` or `loan`), `loanAccountId?`, `dueDate?`, `sourceAccountId?` and `count?`.
- **Tauri**: `calculate_budget(…, as_of_date?)`.

## 4. Shared-file edits

Hunks are measured against 05's tip `b7d12107`.

| File (owner) | Hunk |
| --- | --- |
| `crates/urbudget-core/src/lib.rs` | `pub mod funding;` |
| `crates/urbudget-core/src/domain.rs` | `CategorySummary.effective_target: Option<funding::EffectiveTarget>` (skipped when none) |
| `crates/urbudget-core/src/workflows.rs` (03a) | Five hunks, 34 lines: <br>• `auto_assign_plan` (reduceOverfunding): a linked category keeps `assigned − removable`.<br>• `underfunded_plan`: linked loans' staged requests, the voluntary extras collected, `room` tracked through the card-payment pass, and the extras given last.<br>• `run`, autoAssign arm: `quick_assign::accept_day` after the `expectedAsOfMonth` handling, and `restore_day` before the reference restore. |
| `crates/urbudget-core/src/loan_reads.rs` (05) | `funded`/`remaining` from `funding::loan_share`. 05's test expectation is now `(Some(10000), Some(35000))` instead of `None`. |
| `crates/urbudget-core/src/commands.rs` (01) | The `calculate` arm uses `calculate_in` with the request's context. New `fundingReservations` read. The wave-2 `expectedAsOfDate` guard was moved out of `apply_workflow` and into the workflow. |
| `crates/urbudget-core/src/reports.rs` | Forecast section only: `DueNow`, `due_now`, `incomplete`, `ForecastEvent.due_date`/`count` |
| `crates/urbudget-core/src/engine.rs`, `ahead.rs`, `quick_assign.rs` (07) | As in section 2 |
| `desktop/src-tauri/src/lib.rs` (01) | `calculate_budget` takes `as_of_date`; `calculation_context` inserts today's day for the current month |
| `desktop/src/bridge.ts`, `types.ts` | `CalculationOptions.asOfDate`, `calculationDay`; `EffectiveTarget`, `FundingPart` types |
| `desktop/src/App.tsx` | `CategoryForm` gets `budget` and `transform` |
| `ios/UrBudget.xcodeproj/project.pbxproj`, `ios/project.yml` | The two shared fixtures as test-bundle resources (four pbxproj entries each, by hand; xcodegen not run) |
| `android/app/src/main/res/values/strings.xml` | Brief 07 block, after `assign_only_available` |

## 5. Checks

| Check | Status | Evidence |
| --- | --- | --- |
| B02 | Passed (Rust, desktop, iOS, Android, all on the shared fixture) | Rust `ahead::due_now`: counted once on the first future day; each side of a due transfer in its own account; a forecast ending today; month and year rollover; historical loan payments out of the everyday estimate. Desktop `Forecast.test.tsx` (2 fixture tests); iOS `FundingFixtureTests`; Android `FundingFixturesTest`. All four check today's point equals the ledger, the first future point, the final balance and filtered transfer sides. Entered, skipped and matched occurrences come from 05's occurrence reader; only open ones are due. |
| L05 | Passed (Rust); client figures unit-tested | `c8970957`: a 500 limit covers 150 + 350 of minimums and leaves the 100 extra; with 600 and a 75 card target, the card gets 75 and the extra 25. Snooze keeps reserved cash (`a_450_plan…even_while_snoozed`); 350 scheduled + 100 planned counts 450 once (`the_forecast_counts_a_scheduled_350_and_a_planned_100_once`); the reservations tests. Payer and other-account filters: `each_side_of_a_due_transfer_belongs_to_its_own_account` (a loan paid from cash is planned only when cash is shown). After payoff a later month asks for nothing (`the_last_installment_is_capped_at_what_is_owed`). The Forecast after payoff, negative available and refunds aren't separate tests. |
| L06 | Passed (Rust, desktop, iOS, Android) | Stage 0 is the deficit alone and minimums go by due date before extras (`limited_underfunded_funds_minimums_before_regular_targets_and_extras_last`). The 450/500 case gives 50 removable, snoozed too; all-carry gives 0. Reduce overfunding takes 50. Ordinary overspent categories keep their stage-0 priority (existing workflow tests unchanged). The badge (`overfunded`) agrees on all three clients through their effective-target tests. |
| L11 | Measured; benchmark only | 50,000-transaction synthetic budget with three loans (`tests/funding_performance.rs`, ignored). Base and branch were run alternately six times each on a busy machine; the table is the best median per metric. Calculation and Forecast are unchanged within noise. The limited Quick assign preview is about 8% slower, because it now funds the fixture's linked loans, which the base ignored. Screen readers, RTL and hidden balances were not exercised on devices. |
| X06 | Partly passed (Rust) | Original due dates are kept (`dueDate`, `heldUntil`). Prior cash is protected once (`january_money_is_held…`, the reservations queue). Required before unscheduled extras (L06). Forecast and target agree on the X14 fixture. Widget agreement waits on 09; "each event opens the correct occurrence" is a GUI check for the lead. |
| X14 | Passed (Rust fixture; Android and iOS read it) | `x14_a_missed_january_needs_600_600_and_700_in_february_on_the_shared_fixture`. In February, after a missed January with 200 carried, the variants need:<br>• unscheduled: 600<br>• 350 scheduled: 600<br>• open 450 schedule: 700<br>• skipped 450: 600<br>In every variant arrears are 350, the parts add up to the need, the Forecast's loan cash counts once and `dueNow` has at most one group. These are 05's engine figures of 800 / 800 / 900 less the 200 carry. |
| X15 | Partly passed (Rust) | Today's cash equals the ledger. Tomorrow includes each open item once, including one due today. Automatic posting and bank-link confirmation are 05/03a paths and weren't driven here. |
| F08 loan repeat | Passed (Rust, desktop, iOS, Android) | Limited Underfunded with linked loans (L05/L06 above). The preview day is refused after midnight (`clients_ask_with_a_day…`, `quick_assign_applied_directly_checks_the_preview_day_and_keeps_no_day`). Desktop `QuickAssign.test.tsx` sends `expectedAsOfDate`. |
| F11 on the category dialog | Passed (desktop) | `forecastTreatment.test.tsx`: same choice as the target editor and one change; unchanged save as before; nothing asked for a new category or a linked goal |
| GUI on devices | Unexecuted | Not asked to drive simulators, the emulator or the desktop app |

L11 timings (ms, best median of six runs each):

| Metric | Base `1f7d5128` | Branch |
| --- | --- | --- |
| Calculate selected month | 18.23 | 18.51 |
| Calculate next month | 18.86 | 18.58 |
| Calculate history | 22.27 | 21.86 |
| Forecast 6 months | 46.04 | 43.64 |
| Forecast 12 months | 43.84 | 43.92 |
| Quick assign limited preview | 105.35 | 113.37 |

Run with: `cargo test --release -p urbudget-core --test funding_performance -- --ignored --nocapture`. For the base, the harness was copied into a `git archive` of `1f7d5128`.

## 6. Tests run

All runs are on the tip unless noted.

| Area | Command | Result |
| --- | --- | --- |
| Rust | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` (from `crates/`) | Core lib: 876 passed, 1 failed, 2 ignored. Services: 321 passed. Every other binary passed. The failure is the i18n completeness test, which fails on the base too. It adds no new catalog key from this wave: `quick_assign.rs` reuses 05's "The date changed. Refresh the preview before applying it." |
| Desktop types | `npx tsc --noEmit -p tsconfig.json` | Passed |
| Desktop | `npx vitest run` | 1,305 passed, 13 failed of 1,318. All 13 are `src/i18n/catalog.test.ts` "translates every string the code uses", one per language. |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | Passed, with the pre-existing `StoreInstallStatus` warning |
| Android | `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` | 670 passed, 1 failed of 671. The failure is `StringResourcesTest.everyStringIsTranslated`, which lists the wave-1 and wave-2 Brief 07 keys among others' keys. `FundingFixturesTest` (3), `CategoryStatusTest` (7) and `ReportMathTest` (38) passed. Run before `c8970957` and `dc632e6e`, which touch no Android code. |
| iOS | `xcodebuild … -destination "id=<UrBudget-07, iPhone 17, iOS 27.0>" -derivedDataPath build/dd CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- test` | 474 passed, 0 failed, including `FundingFixtureTests` (3) and `FundingTests` (5). No warnings in the changed files. |
| Timings | See L11 | — |

Spec updates: one existing `QuickAssign.test.tsx` expectation gains `asOfDate: today()` (the preview now carries its day). In 05's `loan_reads` test, `funded`/`remaining` changed from `None` to the filled values.

Expected missing translations, by key:
- **Rust**: none new.
- **Desktop**:
  - "Edit plan", "Edit plan…", "Loan plan"/"Loan plans" (plural)
  - "Unpaid from earlier months", "Minimum payment", "Scheduled extra", "Extra payment", "Extra payment (snoozed)"
  - "{held} held for {date} · {free} free", "A minimum payment is past due."
  - "The loans funded from this category don't match its target. Open the planner to review them."
  - "This category's target comes from its loan payment plan. Change the plan to change what it asks for."
  - "Open planner for {account}"
  - "Due now", "Not entered yet", "due {date}", "{count} due since {date}" (plural), "Counted on {date}"
  - "Not counted until it's entered", "Not counted: the forecast ends today", "planned loan payment"
  - "A planned loan couldn't be projected, so its payments are missing here."
- **Android**:
  - `target_edit_plan`, `target_loan_plan`, `target_loan_plan_detail`, `target_open_planner_for`
  - `target_loan_unpaid_earlier`, `target_loan_minimum`, `target_loan_scheduled_extra`, `target_loan_extra`, `target_loan_extra_snoozed`
  - `target_loan_held`, `target_loan_past_due`, `target_loan_membership`
  - `forecast_due_now`, `forecast_due_now_detail`, `forecast_due_on`, `forecast_due_since` (plurals)
  - `forecast_counted_on`, `forecast_not_counted_income`, `forecast_not_counted_today`
  - `report_planned_loan_suffix`, `forecast_loan_incomplete`
- **iOS**: the suite reports none. The same English as the desktop rows is in Swift source; "Loan plan" is singular on iOS and Android. `Localizable.xcstrings` is untouched.

## 7. UI references

Rows of `ui-references.md` used. No new tokens: colours and spacing come from `styles.css` (`--warning`, `--border`), `Theme.swift` (`urWarning`) and `Theme.kt` (`ur.warning`, `ur.muted`).

| Surface | Reference | Reused | New, and why |
| --- | --- | --- | --- |
| Category settings (row 6): desktop inspector, target editor, category dialog, rows | `BudgetInspector.tsx` target figures, `TargetEditor.tsx`, `TargetFields.tsx`, `forms.tsx:CategoryForm`, `CategoryRow.tsx`; capture `desktop/category-target-editor.png` | The inspector's figure rows and `.help` lines, the editor's heading and buttons, `TreatmentField` from wave 1 | `LinkedFunding` and `LinkedTarget`: the plan's parts in the same figure-row style. Nothing in the existing editor can say "this target comes from a plan". |
| Category settings (row 6): iOS | `CategorySheet.swift` `loanSection`, `TargetEditor`; capture `ios/category-target-editor.png` | `ValueRow`, sections and footers, `.urWarning` | `LinkedTargetRows` and `LinkedTargetPage`, built from those parts |
| Category settings (row 6): Android | `BudgetSheets.kt` `CategorySheet`, `TargetEditor`; capture `android/category-target-editor.png` | `ListCard`/`ListRow`, muted `bodySmall` notes, `TextButton` | `LinkedTargetRows` and `LinkedTargetPage`, built from those parts |
| Forecast (row 15) | `reports/Forecast.tsx`, `ReportBodies.swift:ReportForecastBody`, `ui/ReportViews.kt:forecastBody`; captures `*/report-forecast.png` | The Coming up rows (title, detail, amount, balance), `Panel`/`Section`/card headers, `ReportSectionHeader` | A Due now panel or section before Coming up, in the Coming up row style plus a warning-coloured due line. `.due-now-list` in `reports.css` uses `var(--border)` and logical properties. |
| Quick assign (row 16) | `QuickAssign.tsx`, `UnassignedSheet.swift`, `BudgetSheets.kt:QuickAssignDialog` | No visual change; preview and apply carry the day | None |
| Loan surfaces (row 17) | `LoanHeader.tsx`, `ui/LoanHeader.kt`, `CategorySheet.swift:loanSection`; captures `*/loan-register-header.png`, `android/category-sheet-loan.png` | The existing "use as target" row and link, replaced by "Edit plan" for a LOAN goal | None |

## 8. Outstanding work and dependencies

- **01, `store.rs` edit path.** Totals recomputed after an edit are month-only. Amounts match a day context, but day flags such as `effectiveTarget.overdue` can differ until the next `calculate`. Pass the request's day into the post-edit calculation.
- **09, widgets.** Replace the private `widgets.rs::funding` with `funding::reservations` + `Reservations::schedule` (section 3). Until then, widget and Budget funding can disagree for linked loans (X06's widget leg).
- **06, loan screens.** They can use `LoanRead.funded`/`remaining` and `fundingReservations`. The "Edit plan" entry points call the existing planner actions.
- **03a.** Review and integrate the `workflows.rs` hunks listed in section 4.
- **Lead's visual checks** (`ui-references` rows 6, 15 and 17):
  - the linked category sheet and inspector on all three platforms;
  - Due now on the Forecast;
  - X06's "each event opens the correct occurrence";
  - screen readers, RTL money and hidden balances on the new rows.
- **Translations**: the keys in section 6.
- **Assistant (08)** may read `effectiveTarget` where it explains a category's target. Not done here, since it is outside this brief.

## 9. Defects found

- **B02 itself.** Before this wave the Forecast dropped every unentered schedule occurrence due today or earlier (`if due > today` in `reports::forecast_for_accounts`). The projection stayed too high by whatever was overdue. Fixed (Request 43).
- **Midnight between preview and apply.** Wave 1's fingerprint compared only the month. Now that calculations carry the day, a preview from before midnight could otherwise apply after a minimum fell due. Fixed with `expectedAsOfDate` (Request 52).
- **Linked loan goals.** Every client read the stored `target` of 0. A linked category showed no target and was never underfunded. Fixed with the effective target (Requests 36, 52).
- No defects outside this brief's scope were found.
