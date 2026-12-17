# Visual review fixes: one "Owed" per loan (A6-F8) and a shared loan category that adds up (A6-F74)

Requests 35 and 36. These are fixes for two findings in [reviews/area6-visual.md](../reviews/area6-visual.md):
- A6-F8 (major, all clients): one loan showed two "Owed" figures.
- A6-F74 (minor; desktop has the same rows): a shared loan category's rows didn't add up to its plan.

Other agents own the other A6 findings. Only synthetic data was used. No screen was captured, and no phone, emulator or existing simulator was used.

New text is listed in [inventory/visual-fixes-loans.md](../inventory/visual-fixes-loans.md).

## Branch and commits

- Branch `worktree-agent-a1daa477892ca2e75`, worktree `.claude/worktrees/agent-a1daa477892ca2e75`.
- Base: `lead/merge` at `4f3c894f`.
- Commits:
  - `28866f45` The fix: engine, the three clients, tests, the X14 fixture and the inventory.
  - This report, in the commit after it.
- Nothing was pushed.

## A6-F8 · One loan, two "Owed" figures

### The rule, and where it is written

**"Owed" is the engine quote's `owed`** (`loanSummary`, `loan_reads.rs`). That is the register's balance plus the interest and fees the engine estimates for installments that were paid but have no saved charge. While that estimate exists, the surface that shows Owed says so: "Includes $39.53 of estimated interest and fees."

The documents settle this; the owner does not need to choose:

- **Plan 9.3.** In the table, the "Owed today" column includes the credited period's charge: recording $150 takes $12,000 to $11,910, not $11,850. The same section says a payment's preview shows "the account, category, estimated charge, principal reduction and resulting balance".
- **Brief 06, step 2.** "Bind every number to a specific quote revision and local date." Owed is one of those numbers, so it comes from the quote, not from each client's register.
- **Settled A3-5** (tracker; `reviews/area3-loans.md`; `reports/06-wave2.md`). Confirm paid off uses the timeline's `owed()`, which includes unsaved estimates, not the saved balance. A loan is paid off only when `owed <= 0`.
- **Settled A3-9.** The last installment is capped "at what is owed (balance plus estimates)".
- **The engine's own definition.** `Timeline::owed()` is "saved rows plus estimates not yet saved". The quote's `owed` was already documented as "with estimates for credited periods that have no saved charge".

The register's balance is allowed to differ from Owed:
- Plan 9.5 step 1: "Keep the normal account working balance unchanged".
- Plan 9.6: "Avoid speculative ledger entries". The missing charge is a review (Use statement, Add estimate or Waived), not a ledger row.

So the register keeps its balance, and every Owed names the estimate it adds. The desktop already showed the quote's figure on every surface. What it lacked was the note and Pay's charge line.

**The alternative not taken**, for the record: Owed = the register's balance (8,043.92 on the review's loan) everywhere.
- It contradicts plan 9.3's "Owed today" and the settled A3-5.
- A loan whose last payment leaves only an unsaved estimate would show $0.00 owed, but would not be paid off.
- Pay's "Owed after" (the engine's preview) would still include the estimate, so it would still not follow from Owed unless the preview changed too.

### Cause

Some surfaces showed the register's balance and others the quote's `owed`:
- **iPhone and iPad:**
  - the loan list's rows and total (`LoanLine.owed = max(0, -balance)`);
  - the loan editor's total cost;
  - Pay's "Owed on the loan";
  - the category sheet's "Still owed", in the Pays section, which the review didn't cite but the iPad capture shows at $8,043.92.
- **Android:** Pay's "Owed on the loan".

No surface named the estimate. Pay listed where the payment goes and "Owed after", but not the interest the payment brings, so the figures didn't follow from one another.

### Fix

**Engine (`crates/urbudget-core/src/loan_reads.rs`):**
- `LoanRead.estimatedCharges` (new) is the part of `owed` that is estimated. So `owed = balance + estimatedCharges`. It is 0 for a loan without a plan.
- `PaymentPreview.charges` (new) is the interest and fees the previewed payment brings: the estimates for the installments it is the first to pay. `loan_writes::generate` saves exactly these with the payment.
- So "Owed after" = quote `owed` − `amount` + `charges`.
- The field documents state the rule.

**Every client:**
- Every Owed reads the quote's `owed`, with the register's balance only until the quote arrives. The Pay sheet now asks for the quote for every loan, not only a planned one.
- Under each Owed, the note "Includes {amount} of estimated interest and fees." appears when `estimatedCharges > 0`.
- Pay adds "Interest and fees added: {amount}" above "Owed after" when `charges > 0`.

Where each change is, by client:

| Client | Owed now from the quote | Note added | Pay's charge line |
| --- | --- | --- | --- |
| Desktop | already on every surface; Pay now asks for the quote for every loan | `loanQuote.ts` `owedIncludesText`, used in the loan header and the category's Pays card (`LoanHeader.tsx`), the planner (`LoanPlanner.tsx`) and Pay (`LoanPayment.tsx`) | `LoanPayment.tsx` |
| Android | Pay (`ui/LoanHeader.kt`); header, category card and planner use the same `LoanQuote.owed` | `LoanQuote.owedIncludes` in the header, category card, planner and Pay | `LoanQuote.chargesAdded` in Pay |
| iPhone and iPad | loan list rows and total (`LoanListQuote`), the editor's total cost (`quotedOwed`), Pay, the category sheet's Still owed (new `category.loans` page load) | `LoanQuote.owedIncludes` on the loan card (`TransactionsList.swift`), loan details, loan list rows, Pay and the category sheet | `LoanQuote.chargesAdded` in Pay |

The editor's balance-based `owed` stays only as the plan's key and button gating, so the quote's arrival doesn't recompute the plan. Every figure it shows uses `quotedOwed` or the quote.

### Before and after on the review's loan

The loan is the review seed's Auto Loan on 17 December 2026: 9,600.00 at 5.49%, 320.00 paid on the 5th from July to November. October has no saved interest, and November's lender row is 43.92.

I checked these figures with the new engine on the seed itself (`release-seed.mjs json --today 2026-12-17`) through a throwaway example, which has been deleted. The engine test `loan_reads::tests::a6_f8_…` rebuilds the same loan.

| Figure | Before | After |
| --- | --- | --- |
| Quote: balance / estimated / owed | 8,043.92 / — / 8,083.45 | 8,043.92 / 39.53 / 8,083.45 |
| iPhone and iPad loan list: Auto Loan row | $8,043.92 | $8,083.45, "Includes $39.53 of estimated interest and fees." |
| iPhone and iPad loan list: Owed on 3 loans | $24,643.92 | $24,683.45 |
| Pay "Owed on the loan", iPhone and Android | $8,043.92 | $8,083.45, with the note |
| Pay "Owed on the loan", desktop | $8,083.45 | $8,083.45, with the note |
| Pay lines for $320.00 today | "$320.00 for the installment due 12/05/2026", "Owed after: $7,800.43" | the same, with "Interest and fees added: $36.98" before Owed after (8,083.45 − 320.00 + 36.98 = 7,800.43) |
| Loan header and details Owed | $8,083.45 | $8,083.45, with the note |
| iPad category sheet "Still owed" | $8,043.92 | $8,083.45, with the note |
| Total cost (current plan) | $8,570.17 on iPhone; $8,609.70 on Android and desktop | $8,609.70 everywhere (8,083.45 + 526.25 interest) |
| Compare debts | $8,083.45 | unchanged |

## A6-F74 · Shared loan category breakdown doesn't add up

### Cause

There were two causes: one in the engine and one in each client.

1. **Engine (`funding.rs`).**
   - `EffectiveTarget.scheduledExtra` summed every open scheduled-extra item in the queue. That included an earlier month's still-open scheduled transfer.
   - So the month's parts didn't add up to the month's cost (`amount`).
   - In X14's openSchedule450 variant, February showed `scheduledExtra` 200.00 under a 450.00 plan: January's 100 plus February's 100.
   - It had no effect on the review's seed, where the 65.00 is December's own. It is what would have made any fixed client still disagree.
2. **Clients (desktop, Android, iPhone, iPad).**
   - Under the plan's amount, each listed "Unpaid from earlier months" (earlier months' arrears) first, then this month's open minimum and extras.
   - It never listed what was already paid.
   - Arrears are not part of the plan's amount, so the rows added up to the request (550.00), not the plan (400.00), and nothing said so.

The plan already settles the figures. Plan 9.7 says "monthTarget is the agreed installment capped at final payoff, even after payment… Show earlier arrears separately… Show actual paid separately." The worked example is "$150 to cover January + $350 required in February + $100 extra = $600 needed. February's cost stays $450."

### Fix

**Engine:**
- `EffectiveTarget.scheduledExtra` is now this month's scheduled extra only.
- The new `earlierScheduledExtra` holds earlier months' still-open scheduled transfers beyond their minimum.
- The field documents state the identity: `paid + required + scheduledExtra + unscheduledExtra = amount`. An earlier month's transfer can hold part of this month's installment; that part is shown in the existing "held for … · free" line.
- `arrears + earlierScheduledExtra` is asked for on top.
- Totals are unchanged: `needed`, `funded`, the queue and the X14 identity test all keep their values. X14's fixture gains the new field, and its openSchedule450 variant moves 100 from `scheduledExtra` to `earlierScheduledExtra`.

**Clients** (desktop `BudgetInspector.tsx` `LinkedFunding`; Android `ui/BudgetSheets.kt` and `EffectiveTargets.planParts`/`earlier`; iOS `CategorySheet.swift` and `EffectiveTarget.planParts`/`earlier`). The rows are now:
1. Loan plan (the amount).
2. Under it, the plan's parts: Paid this month (new, when more than 0), Minimum payment, Scheduled extra, Extra payment.
3. Then "Unpaid from earlier months" (arrears plus earlier scheduled extra), in the warning colour, with "On top of this month's plan" under it.

### Before and after on the review's category

The category is the seed's Student & Personal Loans on 17 December. Student Loan has a 250.00 plan on a 185.00 minimum. Personal Loan has a 150.00 minimum, and November's is unpaid. The category holds 320.00.

The engine on the seed gives: amount 400.00, paid 0, required 335.00, scheduledExtra 65.00, arrears 150.00, earlierScheduledExtra 0, needed 230.00 and funded 170.00. These are unchanged, and they are the figures in the review's captures.

| | Before | After |
| --- | --- | --- |
| Rows under "Loan plan $400.00" | Unpaid from earlier months $150.00, Minimum payment $335.00, Scheduled extra $65.00 (adds to $550.00) | Minimum payment $335.00, Scheduled extra $65.00 (adds to $400.00) |
| After them | — | Unpaid from earlier months $150.00, "On top of this month's plan" |
| X14 openSchedule450, February | plan 450.00; Minimum 350.00, Scheduled extra 200.00, Unpaid earlier 350.00 | plan 450.00; Minimum 350.00, Scheduled extra 100.00; Unpaid from earlier months 450.00 (350.00 + January's 100.00) on top |

## Tests

| Where | Test | What it checks |
| --- | --- | --- |
| Rust | `loan_reads::tests::a6_f8_owed_is_the_balance_with_its_estimate_and_pays_owed_after_follows_from_it` (with `review_auto_loan()`) | The review's loan gives balance 804,392, estimated 3,953 and owed 808,345, and its missing-charge repair. Pay of 320.00 gives charges 3,698 and owed after 780,043 = owed − amount + charges. Saving the payment gives the preview's figure. A principal-only payment brings no charge. |
| Rust | `funding::tests::a6_f74_a_shared_categorys_parts_add_up_to_its_plan_and_earlier_months_come_on_top` | The seed's shared category gives 400 = 335 + 65, 150 on top, needed 230 and funded 170. After paying 100, paid + parts still equals 400. |
| Rust | `funding::tests::a6_f74_an_earlier_months_open_schedule_is_not_part_of_this_months_plan` | February's parts add up to 450, and January's 350 + 100 come on top. **It fails before the fix:** with the old sum, `(45000, 55000)` is not `(45000, 45000)`. I ran it against the old calculation. |
| Rust | `an_open_450_schedule…` and the X14 identity | Updated to the split; the totals are unchanged. |
| Desktop | `LoanHeader.test.tsx` "shows the engine's Owed on the header, the category card and Pay…" | Each surface shows 8,083.45 SAR with the note. Pay shows "Interest and fees added: 36.98 SAR" and "Owed after: 7,800.43 SAR". A second test checks there is no note without an estimate. |
| Desktop | `LoanPlan.test.tsx` "works out the total cost from the engine's Owed…" | The planner shows Owed 8,083.45 with the note, and Total cost 8,609.70. |
| Desktop | `effectiveTarget.test.tsx` "lists the plan's parts under it…" | Row order and values, and the part-paid case. |
| Desktop | privacy sweeps | They now carry `estimatedCharges`, `charges` and `earlierScheduledExtra`, so the new figures are masked. |
| Android | `LoanPayoffTest.owedIsTheQuotesWithTheEstimateItIncludesNamed` | `LoanQuote.owed`, `owedIncludes` and `chargesAdded` on the engine's figures for the review's loan. |
| Android | `FundingFixturesTest.aLinkedGoalsPlanPartsAddUpToItAndEarlierMonthsComeOnTop`, and the X14 test | `planParts` adds up to `amount` on every X14 variant, and `earlier`. |
| iPhone | `LoanPayoffTests.testOwedIsTheQuotesWithTheEstimateItIncludesNamed` | Builds the review's loan and runs it through the phone's engine (NativeCore). The quote, `LoanQuote.owed`/`owedIncludes`, `LoanListQuote`, and Pay's preview and `chargesAdded` all match. |
| iPhone | `FundingFixtureTests.testALinkedGoalsPlanPartsAddUpToItAndEarlierMonthsComeOnTop`, and the X14 test | The same checks as Android. |

### Suite runs

| Suite | Command | Result |
| --- | --- | --- |
| Rust | `cd crates && CARGO_INCREMENTAL=0 cargo test --locked --no-fail-fast -p urbudget-core -p urbudget-services` | 1,436 passed, 1 failed, 3 ignored (21 test binaries). The failure is the expected `i18n::tests::every_message_in_the_code_is_translated_in_all_languages_and_every_entry_is_used`. The A6 tests were run again after a later doc-comment edit: 3 passed. |
| Desktop | `cd desktop && npx tsc --noEmit -p tsconfig.json && npx vitest run --testTimeout=60000` | tsc clean. 1,425 passed, 26 failed, out of 1,451 tests in 127 files. All 26 failures are in `src/i18n/catalog.test.ts`, as expected. |
| Android | `bash gradlew :app:testDebugUnitTest --offline -PandroidAbis=arm64-v8a` (JDK 21, NDK 30) | 751 tests, 1 failed: the expected `StringResourcesTest.everyStringIsTranslated`. Its missing list now also has `loan_owed_includes`, `payoff_charges_added`, `target_loan_paid` and `target_loan_unpaid_earlier_detail`. |
| iOS | `xcodebuild -project ios/UrBudget.xcodeproj -scheme UrBudget -destination 'platform=iOS Simulator,id=<new>' -derivedDataPath build/dd test` | 545 tests, 0 failures. `** TEST SUCCEEDED **`. Run on a simulator created for this run (iPhone 17, iOS 27.0) and deleted after it. |

## Captures to re-take

The scene names are from `visual/captures.md` on `worktree-agent-aacca473d2c791a5f`. Every scene is on the release seed, 17 December.

| Platform | Scenes and conditions | What changes |
| --- | --- | --- |
| Desktop | `loan-header` (light, dark, wide) | The note under the figures. |
| Desktop | `loan-matched-amount-refused` (light) | The same header note (the Auto Loan's October estimate is still there). |
| Desktop | `loan-category-section` (light) | The note under Pays Auto Loan's Still owed. |
| Desktop | `loan-payment-planned` (light) | The note under Owed on the loan, and "Interest and fees added: $36.98" before Owed after. |
| Desktop | `loan-planner-planned` (light) | The note under the planner's figures. |
| Desktop | `shared-loan-category` (light) | The new row order, and "On top of this month's plan". |
| iPhone | `loan-list-planner` (light) | Auto Loan $8,083.45 with the note; the total becomes $24,683.45. |
| iPhone | `loan-header` (light) | The note on the loan card. |
| iPhone | `loan-details-planner` (light, amounts hidden) | The note. |
| iPhone | `loan-plan-section` (light) | Total cost $8,609.70. |
| iPhone | `loan-payment-planned` (light) | Owed on the loan $8,083.45, with the note. |
| iPhone | `loan-payment-lines` (light) | "Interest and fees added: $36.98". |
| iPhone | `loan-category-section` (light) | Still owed $8,083.45 with the note, in the Pays section, if it is in view. |
| iPhone | `shared-loan-category` (light) | The new rows. |
| iPad | `loan-list-planner`, `loan-header`, `loan-details-planner`, `loan-category-section` (light) | As on iPhone. Still owed was $8,043.92 in the iPad capture. |
| Android | `loan-header` (light) | The note. |
| Android | `loan-category-section` (light) | The note under Still owed. |
| Android | `loan-payment-planned` (light) | Owed on the loan $8,083.45 with the note, and the charges line. |
| Android | `loan-planner-planned` (light, amounts hidden) | The note. |
| Android | `loan-planner-plan` (light) | Check it: the same planner. |
| Android | `shared-loan-category` (light) | The new rows. |

These scenes should look the same, and are worth a glance:
- **Reference seed, which has no plan and so no estimate:** `loan-register-header`, `loan-payment`, `loan-planner` and `category-sheet-loan(-section)`.
- **Loans with no estimate:** `loan-student-register`, and `linked-target` (Car Payment has no arrears or payment this month).
- **Figures unchanged:** `loan-compare` (already the engine's figure) and `budget-overview` (needed is unchanged at $230.00).

## Notes

- The iOS catalog has an English-only block of four entries, with comments, just before its last entry (`%lld loans`). It is 12 added lines and nothing else changed. Xcode and `xcstringstool` were not used.
- `shared/fixtures/loan-funding-x14.json` was regenerated with `UPDATE_FIXTURES=1`: 5 lines (the new field on each variant, and the 100 moved in openSchedule450).
- Build outputs, the seeded caches and the simulator were deleted at the end.
