# 06 · The payoff experience · wave 2 report

Request 36 (the payoff experience). This is the follow-up the tracker calls "06 wave 2", after
`reports/06-wave3.md`. It covers the gaps that report left, the loan review's area 3 findings
A3-1, A3-2, A3-5, A3-6, A3-7 and A3-9, the cross-platform review's A5-04 to A5-08, and the
iPhone's "What if" heading. All data in tests and fixtures is synthetic.

## 1. Branch and commits

Branch `worktree-agent-a1863959a7a73701d`, worktree `.claude/worktrees/agent-a1863959a7a73701d`.
Merged in, as the coordinator asked: `818cac36`, `0732fa92` (review 3), `4eba61a7` (review 5) and
the lead tip `14a097da`. Nothing was pushed.

| Commit | Summary |
| --- | --- |
| `ca80f0cf` | Engine: answers for every loan repair and review (`loanRepairChoices`, `loanKeepCoverage`), a paid-off quote offers no payment, a missed installment is paid from today |
| `bd83fd99` | Desktop: waive, restore and answer every loan repair and review; a payment after the month's installment asks whether it pays the next one |
| `a7914c40` | Merge of `0732fa92`. Conflict in `loan_writes/tests.rs`: both the Brief 06 tests and `mod review_area3;` kept |
| `7f9bd275` | Engine: area 3 defects A3-1, A3-2, A3-5, A3-6, A3-7 and A3-9 |
| `7a38fe50` | Merge of `4eba61a7` |
| `c64117e7` | Desktop: loan sentences take their plural forms (A5-04); an installment's waiver is subtracted once |
| `a0a893e5` | Merge of `14a097da` |
| `88cd41d8` | Desktop: **Count as extra principal** keeps the name the help quotes |
| `490726a4` | Android: waivers, answers, estimate removal, L03, Forecast link, A5-04 plurals, A5-05 several cost lines, A5-08 the day's source, the statement sheet's test |
| `116af0bc` | iPhone and iPad: waivers, answers, estimate removal, L03, Forecast link, A5-06, A5-07, "What if"; the fixture replay counts 14 cases |
| `838d3b05` | Assistant guide: the next-installment answer is described, not quoted by its old name (section 5) |
| (this commit) | This report and `inventory/06.md` |

## 2. Coordinator items

### 2.1 Waivers (all three clients)

- **Missing charge.** The review keeps **Add estimate** and adds **Waive the {part} ({amount})**
  for each part, plus **Waive all** when there are several. The parts are interest, fees, escrow
  and other charges. Each answer comes from the engine as typed writes. One part is `loanWaive`,
  plus `loanRepairCharge` `addEstimate` for the parts left. Several writes go as one change with
  one Undo: desktop `actions.writes`, iPhone `store.committing([...])`, Android
  `BudgetViewModel.runCommands`.
- **Deleting an estimate.** When a planned loan's estimated charge is deleted from the register,
  the client asks first, in **Remove the estimate?**. This covers desktop's row delete, the
  iPhone's swipe, context menu and editor Delete, and Android's single-row selection Delete and
  editor Delete.
  - If the installment is paid and still needs the charge, the dialog says so. **Waive and
    remove** then sends `loanRepairCharge` `delete` with `waive` and a fresh `waiverId`.
  - Otherwise **Remove estimate** deletes it as it is.
  - A bulk delete of several rows isn't intercepted. The engine refuses one that would leave a
    paid installment short, and the missing-charge review then offers the waiver.
- **Restoring a waiver.** Saved waivers are listed under **Waived** in what needs a look, with
  **Restore** (`loanRestoreWaiver`). Each entry reads "Waived: {amount} of {part} for the
  installment due {date}."
- **Engine read.** `loanRepairChoices` (`loan_views`) returns each answer's writes. Params are
  `loanAccountId`, `asOfDate` and optionally `transactionId`. It returns `waivers`, `missing`,
  `overlaps`, `coverage`, `lateExtras` and `estimate`. A write that needs a new ID names the
  key in `needsId`, and the client fills it with `adj-<uuid>` once per answer.

### 2.2 Explicit allocation (L03 Jan 28)

Once the installment for a payment's month is paid, the first open installment is due in a later
month. Record payment then offers **The next installment, due {date}** or **Extra principal only**.
Without that choice the payment is extra principal.
- Before the month's installment is paid, the default is still **The next installment due**.
- The rule lives in `LoanQuote.entryMatch` (iOS, Android) and `LoanPayment.tsx` (desktop), and
  each client tests it.

Which write each path uses:

| Path | Write |
| --- | --- |
| Record payment (entry) | `loanRecordPayment` with `match`: the next installment's due date, `"principal"`, or none (the next installment due) |
| A payment that may be for the next installment, after entry | `loanRematch` with `match` = the due date (**Count it toward the installment due {date}**) or `"principal"` (**Count as extra principal**) |
| Late scheduled extra | `loanAllocate`: **Keep {amount} as extra principal** or **Count it toward the installment due {date}** |
| Missing charge | `loanRepairCharge` `addEstimate`; `loanWaive` (+ `addEstimate` for the other parts) |
| Waived charge | `loanRestoreWaiver` |
| Unneeded estimate | `loanRepairCharge` `delete` |
| Estimate deleted from the register | `loanRepairCharge` `delete`, with `waive` and `waiverId` when the installment needs it |
| Charge overlap | `loanRepairCharge` `delete` of the estimate (**Remove estimate**), or the statement sheet's `useStatement` (**Move to its installment…**) |
| Competing coverage | `loanKeepCoverage` (**This is the transfer**) |
| Open occurrence | `loanPostResidual` (**Enter the transfer**) or `applySchedules` with `skip` (**Skip it: a payment stood in for it**) |
| A lender's charge with no month | `loanRepairCharge` `useStatement` (**Split into a statement…**) |

### 2.3 Repairs with no fix

- **`chargeOverlap`.** Each charge is listed with its source:
  - "Estimated {part} of {amount} on {date}" or "Lender's {part} of {amount} on {date}";
  - an estimate gets **Remove estimate**;
  - a lender's charge filed under another month gets **Move to its installment…**, which opens
    the statement sheet.
- **`competingCoverage`.** The client asks "Which payment is the {amount} transfer due {date}?" and
  lists each payment with **This is the transfer**.
  - The engine piece added is `loanKeepCoverage`, in `loan_writes`, with Rust tests.
  - The chosen payment keeps the occurrence. Each other payment keeps exactly the installments and
    principal it credits now, saved without the occurrence (plan 9.6). Both payments stay;
    nothing is deleted.
  - It refuses a payment that isn't one of the competing ones. A retry once the conflict is gone
    changes nothing.
- **`lateScheduledExtra`.** Its two answers are listed in the table above.
- `crates/urbudget-core/src/sync_merge/` was not touched.

### 2.4 Forecast

A planned loan payment in Forecast's Coming up now opens that loan's payoff plan on the phones:
- **iPhone.** The row is a button that opens `LoanEditor(opening: planOf)`, with the hint "Opens the
  loan's payoff plan".
- **Android.** Tapping the row opens the plan through `LoanActions.setup`. TalkBack reads "Open the
  payoff plan". The other rows still pin their day.

There is no visible button named **Open plan** on the phones: the row is the control.

### 2.5 Interrupted edits (the lead's decision, recorded here)

The decision: no client keeps a half-typed form across an app restart. The plan form's typed
values survive backgrounding, rotation and fold/unfold, and a save interrupted midway is safe to
retry.

- **iPhone.** The plan form seeds its `@State` once (`guard !ready`), so a scene going to the
  background, rotating or changing size keeps what was typed. Nothing needed changing.
- **Android.** The manifest's `configChanges` includes
  `orientation|screenSize|smallestScreenSize|screenLayout|uiMode`. Rotation and fold/unfold
  therefore don't remake the activity, and the sheet's `remember` state survives them, as it does
  backgrounding.
  - The activity can still be remade while the process lives (a text-size change). Then every
    open Android form is closed, the plan form included. Only the bank import, with its holder,
    comes back.
  - This matches the decision, so no saved-state holder was added.
- **Desktop.** The plan form keeps its React state while the window is hidden or resized.
- **Retry.** Every loan write is idempotent on retry: 05's IDs, the payment's stable `id`, the
  plan's `loan-<uuid>` schedule ID made once per sheet, and the `adj-` IDs made once per answer.
  A3-6 below closes the one write that wasn't. 01's review still catches a stale revision.

### 2.6 Android statement sheet test

`LoanStatementSheet` builds its write through `LoanQuote.statementParams`, which is tested in
`LoanPayoffTest.theStatementSheetSendsTheLendersPartsAndTheEstimatesTheyReplace`.

### 2.7 Engine defects (tracker 06-quote-paid-off, 06-quote-missed)

- **Paid-off quote.** A paid-off loan's quote has `firstOpen` and `suggestedPayment` null
  (`loan_reads` `fill()`). The fixture case "Payoff with a balance credit, confirmed" checks it.
  - The client guards on `unavailable == "paidOff"` are removed: desktop `LoanHeader.tsx`, iPhone
    `LoanPlannerView`/`TransactionsList`, Android `LoanHeader.kt` (both places).
- **Missed period.** A missed installment's estimate projects from today
  (`loan_timeline::project`): an overdue row is dated the as-of day.
  - The new fixture case "Missed period: the estimate pays the missed installment from today"
    checks it on the engine, desktop and iPhone. Its first row is February 5, then February 20.
  - Choice made: the overdue payment is dated today, not tomorrow. Tomorrow would be a one-line
    change in `project()`.

## 3. Loan review, area 3

Each finding has a test in `crates/urbudget-core/src/loan_writes/tests/review_area3.rs` (the
review's own, unchanged), and all of them pass.

| Finding | Cause | Fix | Tests |
| --- | --- | --- | --- |
| A3-1 | Automatic schedule entry posted a linked occurrence for an installment that a payment had already counted toward, or that a pending NextInstallment question named. The result was 700 toward 350. | `linked_occurrence` (in `loan_writes.rs`) returns a new `Linked::Hold` while a NextInstallment review for that due date, or an OpenOccurrence for that schedule and date, is pending. `schedules::apply` stops there. Automatic entry also posts no more than the installment still holds: its minimum less the waiver and credited required, plus any unpaid planned extra. The person's own **Enter** is never held. | `a3_1_…`, `a3_1b_…`, and mine: `a_held_occurrence_posts_once_its_question_is_answered_as_extra_principal` |
| A3-2 | After a gap, automatic entry posted a late occurrence carrying scheduled extra on its scheduled date, so no review was raised. A typed late entry (`loanPostResidual`) does raise one. | When the installment's month has ended and the occurrence carries more than the minimum, it's posted on the day it's entered. The timeline then raises the same LateScheduledExtra review, which `loanRepairChoices` answers. Plan 9.7's "Pay required 350" stays `loanPostResidual` portion Required, which no client offers as a button. | `a3_2_…`, and mine: `a_late_automatic_catch_up_is_answered_like_a_typed_late_entry` |
| A3-5 | `loanConfirmPayoff` checked the saved balance, not what's owed with unsaved estimates. | It refuses while the timeline's `owed()` is above zero. | `a3_5_…` |
| A3-6 | A retried delete-with-waiver found its row gone and was refused. | A delete whose row is absent is a retry when the ID is this loan's charge ID for that due date, and (with `waive`) the waiver with that ID is saved for that part. It then changes nothing. `useStatement`'s `replaces` also accepts estimates already gone. | `a3_6_…` |
| A3-7 | `useStatement` accepted a generated estimate of another period as the statement. | It refuses any generated charge as the statement row. `replaces` must be this loan's generated estimates for that due date. | `a3_7_…` |
| A3-9 | After payoff with a smaller last payment, the last installment kept the full minimum. It was overdue, and showed as a 297.74 missed bill in widgets and reservations. | The timeline caps each installment's required and live planned extra, in due order, at what is owed (balance plus estimates). The automatic-entry cap in A3-1 uses the plan's uncapped minimum, so `a_residual_is_bounded_by_what_is_owed…` keeps its 5,226. | `a3_9_…` |

A3-3, A3-4 and A3-8 belong to other agents (`workflows.rs`, `commands.rs`, `store.rs`,
`bank_import.rs`, `funding.rs`), and their review tests still fail here. The tracker's X13 note
("stays failed on A3-2") should be rechecked against this fix.

## 4. Cross-platform review, area 5

- **A5-04 plurals.**
  - **Desktop.** `tn` is used for three sentences: "Paid off {month}: {count} payment(s)…", "Its
    {count} cost line(s)…", and "{count} estimated charge(s)…". `LoanPlurals.review.test.tsx`
    passes, and `LoanPlan.test.tsx:123` is corrected.
  - **Android.** The three strings are now `<plurals>` (`payoff_preview`,
    `payoff_reshape_collapse`, `payoff_reshape_removed`), used through `Words.count`, and tested
    in `countedLoanSentencesTakeTheirPluralForms`.
  - **iPhone.** No catalog entries are committed, as instructed. The Swift keeps an Int count
    (`%lld`), so the plural variations, English included, must be added to
    `Localizable.xcstrings` in the translation pass. The keys and their one/other forms are in
    `inventory/06.md`.
- **A5-05.** Android's **Review payment lines** takes several cost lines, with **Add a line** and
  **Remove line**, each with its own type, amount and category. It's tested in
  `reviewPaymentLinesTakesInterestAndFees` (interest plus fees, a line that doesn't read, a zero).
- **A5-06.** The iPhone's payment preview lists the engine's review warnings under where the
  payment goes, as desktop and Android do.
- **A5-07.** The iPhone category sheet shows **Edit plan** for a plan saved without funding: the
  goal is LOAN or the loan has a plan.
- **A5-08.** Android's loan screens take the day from `SavedViews.days`, the register's source.
  - `LoanDay.flow` and `rememberLoanDay()` collect it with `repeatOnLifecycle(RESUMED)`, so the
    day is read again on resume and at midnight.
  - Every remembered `LocalDate.now()` in `LoanPayoff.kt`, `LoanPlanner.kt` and `LoanHeader.kt`
    now uses it.
  - Tested in `theLoanScreensDayMovesAtMidnight`. `PageLoadingGuardTest` passes.
- **"What if".** The iPhone planner's section heading is now "What if", as on desktop and Android.
  It was "Payoff planner".

## 5. For the help (`reports/help-wave3.md`, `assistant/guide.md`)

Button names that changed, and new ones the help can quote:

- **Renamed.** **Keep for next installment** is now **Count it toward the installment due {date}**
  on every client. `crates/urbudget-services/src/assistant/guide.md` quotes the old name in the
  desktop, Android and iOS lines of `payoff-plan` (lines 266–268).
- **Unchanged.** **Count as extra principal**, **Add estimate**, **Remove estimate**, **Split into
  a statement…**, **Enter the transfer** and **Review payment lines…**.
- **iPhone planner.** Its section is now **What if**, not **Payoff planner**. The guide's iOS lines
  (`loans` and `payoff-plan`) say "The **Payoff planner** tries…", and help-wave3's note that the
  iPhone has no "What if" heading is now out of date.
- **New buttons:**
  - **Waive the {part} ({amount})** and **Waive all** on a missing charge;
  - **Restore** under **Waived**;
  - **This is the transfer** for competing coverage;
  - **Keep {amount} as extra principal** for a late scheduled extra;
  - **Move to its installment…** on a lender's charge in an overlap;
  - **Waive and remove** in **Remove the estimate?**;
  - **The next installment, due {date}** in Record payment's **Counts toward**.
- **Phones' Forecast.** On the phones, a planned loan payment in Forecast opens its plan when
  tapped. The desktop's **Open plan** button has no phone counterpart.

## 6. Help examples, from `shared/fixtures/loan-payoff.json`

All cases are as of December 17, 2026 unless said, and every figure is the engine's. The amounts
are in dollars; the screens format them in the budget's currency.

- **Minimum.** Car loan: $12,000.00 owed at 6% with a $350.00 minimum, first due January 20, 2027.
  - The plan reads "Your plan: $350.00 a month, due on the 20th from Jan 20, 2027."
  - Its preview: "Paid off February 2030: 38 payments, the last $246.75, with $1,196.75 of
    interest."
  - The first installment: "Next: $350.00 due Jan 20, 2027." It is $60.00 of interest and $290.00
    of principal.
- **Extra.** What if $450.00 a month: "Paid off May 2029: 29 payments, the last $311.47, with
  $911.47 of interest." That is 9 payments sooner and $285.28 less interest than the plan.
  - A one-off $1,000.00 with the first payment makes that payment $1,350.00 and leaves 35
    payments instead of 38.
- **Deadline.** Pay it off by December 20, 2028: "That takes $531.85 a month." That is $181.85
  more than the $350.00 minimum.
  - That is 24 payments, the last $531.82, with $764.37 of interest.
  - A date the minimum already meets (December 20, 2035) keeps $350.00 and 38 payments.
- **Missed period.** On February 5, 2027, with nothing paid for January: "Late: $350.00 was due Jan
  20, 2027." The suggested payment is $350.00.
  - The estimate pays the missed installment that day (Feb 5, 2027), then Feb 20, 2027. It is
    still 38 payments, paid off February 2030.
  - With $350.00 paid on February 3, the next installment is due Feb 20, 2027. $11,710.00 is
    owed: $12,000.00 plus January's $60.00 interest, less the payment.
- **Shared funding.** Saving a Bike loan plan funded from its category is the case here: $3,000.00
  at 5%, $150.00 minimum, first due January 5, 2027.
  - The form names Auto, which funds Car loan, and says it would fund Bike loan and Car loan.
  - The save is refused until that set is confirmed. After it, Auto's loans are Bike loan and Car
    loan.
- **Comparison.** Compare debts with $600.00 a month for Car loan and Bike loan. The minimums are
  $500.00, so $100.00 is extra.
  - **Highest rate first:** Car loan is paid off March 2029 after 27 payments ($894.49 interest),
    and Bike loan September 2028 after 21 ($138.95). Together that is 27 months and $1,033.44 of
    interest. Minimums only would take 38 months and $1,335.70.
  - Family loan ($500.00) is left out because it has no loan details.
  - **Smallest balance first:** Bike loan is paid off January 2028 after 13 payments ($84.14), and
    the total is $1,045.31 of interest over 27 months.
  - With $400.00 a month: "The minimums together are $500.00 a month. Enter at least that."
- **Payoff with credit.** $12,500.00 paid on December 10, 2026 against $12,000.00 owed: "$500.00
  more was paid than owed: a credit on this loan."
  - **Confirm paid off** ends the plan and stops its transfer.
  - The quote is paid off, with no next installment and no suggested payment.

## 7. Checks

These are the final runs at `838d3b05`, on synthetic data.

| Suite | Command | Result |
| --- | --- | --- |
| Rust | `cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,405 passed, 4 failed, 3 ignored. Core: 990 passed, 4 failed. Services: 353 passed, rerun after the guide change. |
| Desktop | `npx tsc --noEmit -p tsconfig.json` | clean |
| Desktop | `npx vitest run` | 1,393 tests: 1,380 passed, 13 failed (`src/i18n/catalog.test.ts`, one per language, expected) |
| Tauri | `cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml` | clean; one existing warning (`StoreInstallStatus` never constructed), not from this work |
| Android | `gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a --continue` | 721 run, 1 failed (`StringResourcesTest.everyStringIsTranslated`, expected). `LoanPayoffTest` 12/12 and `PageLoadingGuardTest` pass |
| iOS | `build-for-testing`, then `test-without-building -only-testing:UrBudgetTests` | 522 tests, 0 failures. `LoanRepairChoicesTests` adds 3, and the fixture replay checks all 14 cases |

The Rust failures:
- `i18n::tests::every_message_in_the_code_is_translated…` is expected. This work adds no Rust
  message.
- `review_area3::a3_3_…`, `a3_4_…` and `a3_8_…` belong to other agents (section 3).

The first full Rust run also failed
`assistant::guide::tests::every_quoted_label_is_in_that_apps_own_text`, because the guide quoted
**Keep for next installment**. `838d3b05` rewords those three lines, and the test passes.

Keys added to the expected translation failures:
- **Desktop:** the 31 keys in `inventory/06.md`'s wave 2 table. Three of them are the new "one"
  forms of plural sentences.
- **Android:**
  - the 33 new names in the Brief 06 block, from `payoff_part_interest` to `payoff_remove_line`
    (including `payoff_remove_the_estimate`, `payoff_next_installment_on` and
    `payoff_open_plan`);
  - the three `<plurals>` `payoff_preview`, `payoff_reshape_collapse` and
    `payoff_reshape_removed`, which were `<string>`s.
  - The four changed texts (`payoff_review_next_installment`, `payoff_review_late_extra`,
    `payoff_keep_next`, `payoff_kept_next`) keep their names. They are therefore not flagged, but
    need translating again; the late-extra and keep-next texts now take a date (`%1$s`).
- **iPhone:** no test fails. Its keys are listed for the catalog pass.

## 8. What remains

- **Lead's visual checks.** These cover every new control, on all three clients:
  - waivers and Restore;
  - the overlap, coverage and late-extra answers;
  - **Remove the estimate?**;
  - L03's choice;
  - the phones' Forecast row;
  - Android's several cost lines;
  - the iPhone's "What if" heading and its payment preview warnings.
- **iPhone plural variations.** They are needed in `Localizable.xcstrings`, English included, in
  the translation pass (section 4).
- **Translation** of the keys in `inventory/06.md` (Gemini). Until then the expected translation
  failures include them (section 7).
- **Help.** The help lines in section 5 need updating; that's the help agent's to do.
- **Other agents' findings.** A3-3, A3-4 and A3-8 belong to other agents.
- **Bulk delete.** A bulk delete that includes a needed estimate is refused by the engine, not
  explained by a dialog; the missing-charge review follows.
