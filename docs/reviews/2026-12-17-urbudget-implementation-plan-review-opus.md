# Review: UrBudget implementation plan

Review of [`2026-12-17-urbudget-implementation-plan.md`](../plans/2026-12-17-implementation/2026-12-17-urbudget-implementation-plan.md) · 17 December 2026 · Opus

Checked against `origin/main` at `a58384e` (PR #113). Line numbers are main's, and paths are from the repository root. The plan itself is unchanged.

## Summary

**Close, but not ready to hand off.** Four items in section 1 need fixing first. The rest can go into the next revision.

What holds:

- **Links.** All 168 code links in the plan resolve to the right code at `a58384e`.
- **Baseline claims.**
  - `a58384e` has the same file tree as `29e7c51`.
  - The Rust and shared fixture trees are unchanged since `1ca6915`.
  - Android is unchanged since `a24b0f5`.
- **Worked numbers.** Every one recomputed in the loan, account and settings sections adds up.
  - The payoff table: 38 payments ending 20 February 2030; 29 ending 20 May 2029; $531.85 a month for 24 payments; 9 payments and $285.28 saved.
  - The funding steps, C01, C04, F05, F08, B02 and F11.
- **Subcategories.** These sections are mostly unchanged from the version reviewed on 16 and 17 December. The new bank-text flow settles the earlier trade-off well: a rule's subcategory appears as a visible suggestion that can be changed before adding.
- **The per-budget upgrade** (schema 3, SQLite writer protocol 4) fits the sync code.
  - Sync v2 already refuses a newer schema with `UPDATE_REQUIRED` (`crates/urbudget-services/src/cloud/v2.rs:582-586`).
  - The plan's legacy-protocol finding is real. On protocol 1, choosing this computer's copy uploads without opening the cloud copy (`cloud/sync.rs:1139-1144`). Requiring the move to protocol 2 before publishing schema 3 is the right fix.

**Correction to an earlier Opus note.** Due scheduled transactions are entered automatically, and this is on by default:
- Desktop enters them every minute and on window focus (`desktop/src/useBudget.ts:585-622`).
- The phones have an `automaticSchedules` setting that defaults to on (`NativePreferences.kt:10-11`, `ios/UrBudget/Core/BudgetStore.swift:453`).

The plan's B02 setup ("with auto-posting disabled") is therefore correct. An earlier note on the settings review said otherwise and was wrong.

## 1. Fix before handing off

### 1.1 The loan metadata has no data contract

Once a budget upgrades, this data is permanent. Only `payoffPlan` has a JSON shape (9.4). These are described in prose only, with no key name, location or format:

- installment, principal-only and cost-link tags ("on the relevant transaction or split")
- waiver records ("outside `payoffPlan`")
- the confirmed opening credits of the first installment
- due-period history for Fresh Start, which today is `loanInterestMonths`, keyed by calendar month (`crates/urbudget-core/src/fresh_start.rs:75`)
- why a linked schedule paused
- the `loan-charge:` ID format. One charge per due date can collide, because 9.6 applies "each missing component once".

Section 2 says to "assign" a stable split ID, but names no field. `ledger.rs` has only `saved_id` and `parentId`.

Sync is where this breaks:
- The transaction money group (`sync_merge.rs:109-120`) covers only amount, account, splits, transfer account, transfer status and cleared status.
- A charge breakdown or tag on the transaction header would merge field by field, so it can end up beside the other device's amount.
- The loan record kind (`sync_merge.rs:141`) has no keyed list for waivers.

**Change:** add a loan data-contract table, and name the split-ID field shared with section 3. For each key give:
- its location: a split field inside the money group, or the loan record
- its type and ID format
- its merge rule and validation
- how Fresh Start carries it

### 1.2 Shared loan funding has no stored consent

Sections 9.4 and 9.7 derive funding membership from the loan records. Section 9.4 also asks for explicit confirmation before a second link, and 5.5 for "a valid explicit shared allocation". Nothing stores that consent.

Two offline devices that each link a different loan to the same category will merge into a share nobody confirmed. No patch, import or restore check can tell it from a confirmed one. The source loan plan avoided this by starting with a dedicated category per loan (`2026-12-16-loan-payoff-plans.md`, line 26).

**Change:** store the membership, or a confirmation fingerprint, on the category's `LOAN` goal inside the 5.5 merge domain, and require both sides to agree.

### 1.3 One release, three stores

The plan ships everything in one release with no later activation (line 5). Store review won't publish on the same day: App Store review, Play review and Microsoft Store certification each take their own time. The first person to save a subcategory, a payoff plan, F05 or F11 upgrades that budget. Their other devices can't sync it until those devices' builds are out, and the adoption prompt can't tell them whether an update exists yet.

**Change:** either:
- hold the first-adoption entry points until all three builds are live. Sync v2 already reads a server-controlled `activationEnabled` flag at bootstrap (`cloud/v2.rs:274`, `:616`), so there's a precedent. That is a small server change, which the plan currently rules out (line 386); or
- state the lockout and accept it.

The source loan plan staged its delivery for this reason (`2026-12-16-loan-payoff-plans.md`, from line 270).

### 1.4 B03's match rule is undefined and too strict

Today the engine offers any same-amount entry within ±10 days, whatever the payee (`crates/urbudget-core/src/bank_import.rs:686-690`). The plan preselects a match only when the date and "nonempty normalized merchant or an explicit unambiguous alias" also agree (8.1). Neither term is defined. The only aliases in `bank_import.rs` are bank-ID aliases, not merchant names.

The most common genuine match fails this rule. Due bills are entered automatically, carrying the schedule's date and payee, and the bank posts them one to three days later under different wording. They would never be preselected.

The rule also reaches every import, because Android's bank texts, SimpleFIN, IBKR and bank files all go through `prepareBankReview`, which calls `defaultBankChoice`:
- `ui/SmsAnalysisReview.kt:512`
- `ui/BankConnectionsScreen.kt:270`
- `ui/InvestmentsScreen.kt:550`
- `ui/BankImportDialog.kt:223`

Section 8.1 doesn't list IBKR.

**Change:**
- Define merchant agreement. For example: equal after `normalize_payee`, or a payee rule whose match covers the bank text and whose payee equals the candidate's.
- Allow a date tolerance, such as the bank date 0–N days after the entry.
- Treat a schedule-generated entry of the same amount as strong evidence.
- State the expected default for each tested day.
- In the example, say the Electricity entry is uncleared. At 11 days there is no candidate, so the default is Add.
- On desktop, reuse the review UI that already exists (`desktop/src/BankImport.tsx:136-140`, `:211`, `:250-253`): the review choice, its invalidation, the undecided count and the bulk setter.

## 2. Should fix

### 2.1 F05 and F11 shouldn't force the format upgrade

Section 5.2 (line 362) upgrades the budget when F05 is enabled or F11 is overridden. Section 1 (line 31) says read-only estimates never trigger an upgrade, yet F11 only changes Forecast's estimate (`ahead.rs:198-202`). The upgrade isn't needed for data safety either, because older apps keep both fields:
- Desktop's forms copy the saved record.
- iOS `upsertRecord` merges into the stored record.
- Android starts from the original object.
- Sync merges accounts and categories field by field.

On an account still on sync protocol 1, ticking F05 would also force the account-wide move to protocol 2 (5.3). And sections 8.2 and 8.6 never mention the upgrade prompt, so someone building from section 8 would skip it.

**Change:** drop F05 and F11 from the upgrade triggers (5.2, section 1 and X01), and say that older apps won't honour them. If they stay, route both toggles through the first-adoption prompt in 8.2 and 8.6.

### 2.2 Loans

- **The engine only works in months.** It checks `valid_month(as_of)` (`engine.rs:93`), the calculate read takes `asOfMonth` (`commands.rs:209`) and Quick assign reads `calculationAsOfMonth` (`workflows.rs:218`). Overdue status, arrears and expiring extras depend on the day, and the cache token is `id:revision:data_version` (`store.rs:622`). Add an as-of date to calculate, to the Quick assign preview and to every client's cache key.
- **Early payments.** Section 9.5.2 applies unmarked money only to installments due by the end of its posting month. An unmarked 30 January payment for a 1 February due date therefore becomes extra principal. February then shows overdue, and funding asks for the money again. Bank, SMS and SimpleFIN imports have no **Enter now** choice. Define a window of N days before the next due date in which a payment covering the remaining required amount applies to that installment, or goes up for review. The second Gemini review asked for this.
- **A schedule occurrence has no defined installment.** An occurrence is `scheduled:{id}:{due}` with `scheduledDate` (`schedules.rs:339-352`). When the schedule's day differs from the loan's due day, "its named installment" is undefined. Require the same day at link time, or define the mapping.
- **Imported payments and their charges.** `apply_new_payments` doesn't run for `bankApply` or `smsBatchApply` (`commands.rs:172-186`). This is by design: "imported history is never rewritten" (`loans.rs:289`). Say whether an imported or matched payment to a planned loan generates its period charge, and when that is suppressed because the lender's own charge was imported.
- **Fix today's loan bugs for every loan, with no upgrade.** Two bugs affect every loan, but the 9.6 table is headed "loans with a saved plan":
  - `saveTransaction` posts the interest charge, then `schedule_future` moves a future-dated payment into Scheduled. It leaves the charge behind, because it skips interest (`schedules.rs:465`).
  - The interest classifier misses a moved charge (`fresh_start.rs:81`).
- **`loan-charge:` IDs on loans without a plan** would upgrade every budget with a loan on its next payment, through 5.2's "generated component link" trigger. That contradicts "a legacy loan alone does not trigger it". Keep the legacy `loan-interest:{account}:{YYYY-MM}` IDs for loans without a plan. Define how legacy and YNAB month IDs (`ynab.rs:205`) map to due periods: month M covers the installment due in month M.
- **Escrow has no field.** `Terms` has only `monthlyFees`, which on mortgages is the escrow; YNAB maps `debt_escrow_amounts` to it (`loans.rs:440`). State that escrow equals `monthlyFees` on mortgages, or add a field with its merge rule.
- **Saved charges versus replayed allocation.** A backdated insert or deletion changes both, including one arriving by sync. "Block overlapping coverage on sync" can't be done inside a merge. Never rewrite saved charges silently. A change in which installments are covered raises a repair review. A sync that produces overlapping coverage keeps both charges and flags them.
- **Duplicate payoff-timing code.** Test L01 requires all of these to agree with the shared summary, so list them for replacement:
  - desktop `Planning.tsx:100` `nextPayment`
  - Android `PlanningMath.kt` `nextLoanPayment`
  - iOS `PlanningMath.swift`
  - the budget-free `loanProjection` and `loanPaymentByDate` reads on each platform
  - the assistant's `project_loan` (`crates/urbudget-services/src/assistant/tools.rs:1861`)

  The source plan's fix for showing "Paid off" on a future estimate (`desktop/src/LoanHeader.tsx:21`) was dropped.
- **Required mode and the deadline solver** need two answers: whether the accepted total follows a changed lender minimum, and what the solver returns when the current installment is partly paid.

### 2.3 Accounts

- **Fresh Start loses the account type.** It strips `source` (`fresh_start.rs:46`, desktop `newBudget.ts:28`), and YNAB API imports keep the account type only there (`ynab.rs:312`). Type inference (`desktop/src/accounts.ts:82-89` and the phone equivalents) then turns an off-budget card with a negative balance into other debt. That card becomes loan-eligible and moves to Other debts. Save the inferred `accountType` before stripping `source`, and rerun C06 after Fresh Start.
- **Opening balances.** The new-budget walkthrough calls `api.setupBudget`, then `setup::build`, whose contract is a plain owed amount that is always negated (`setup.rs:52-56`). C02's "+300 from setup" therefore needs a change there. Add `setup.rs` and `SetupWalkthrough.tsx` to item 1. Android's sign handling is in `ui/AccountsReports.kt:304`, not `AccountTypes.kt`.
- **Budget membership.** These places still test the account kind and ignore `onBudget: false`:
  - `desktop/src/reports/Overview.tsx:25`
  - `App.tsx:567` and `App.tsx:1111`
  - `SetupWalkthrough.tsx:1051`

  `ActivityPopover.tsx:11` uses a third rule. Require every membership test to match `Account::on_budget()` (`domain.rs:508`).
- **B05's account order** follows stored order, which differs from what the sidebar shows. The desktop import path and the Android widget already prefer cash. Use the first eligible Cash account, then Credit, in section order.
- **Account kind can't change** in any editor, so C04's "kind change" can't happen. Recheck loan eligibility when a tracking account's type changes instead.
- **C04 and C05 need expected outcomes:**
  - The phones keep a section's collapse state only while the app runs.
  - Give the order after a YNAB refresh (it reverts to YNAB's order) and after concurrent reorders (the moving side wins whole).
  - Give the result of a concurrent rename of the same account.

### 2.4 Settings

- **B01** also misses iOS's schedule editor, which has the same fill-only-if-empty rule (`Screens/Planning/ScheduleEditor.swift:306-307`).
- **B02** can't be reproduced in the desktop UI, which has no switch for automatic entry. Run it at engine level, or on a phone with the setting off. State that the rule matters only when entry is off, or before the app next runs.
- **B07 and F19** never say when next month's funding counts as known, or which figure applies to overdue items. Today the widget uses the category's Available (`widgets.rs:741-757`). Define "known".
- **B08:** add a separate original due date rather than changing `Bill.date`. Android's `nextBill` and `due` filter on `date >= today` (`widgets/WidgetData.kt:409`, `:412`), so funded overdue bills would otherwise drop out.
- **F11:** give expected values for budgets with one and two months of history, not only none and three.
- **F18:** iOS uses a repeating calendar trigger (`GuideJourney.swift:266-276`), so the system decides how skipped and repeated hours behave. Limit the iOS requirement to one pending request.
- **F19:** change the iOS copy "due this week" (`Widgets/WidgetSettingsView.swift:29`) once the interval is selectable.

### 2.5 App checklists

Section 6 has no account, settings or loan items for any platform. Add a bullet per platform for sections 7–9, naming the loan screens:
- desktop `LoanHeader.tsx`, `LoanPlanner.tsx`, `LoanPayment.tsx` and `TargetFields.tsx`
- Android `ui/LoanHeader.kt`, `ui/LoanPlanner.kt` and `ui/LoanDetails.kt`
- iOS `Screens/Planning/LoanPlannerView.swift`

Section 9.9 also misses code that reads a category's stored target directly. Those places would ignore a loan-driven target:
- desktop `BudgetInspector.tsx:220`, `TargetEditor.tsx:41` and `CategoryRow.tsx`
- Android `ui/BudgetSheets.kt`
- iOS `Screens/Budget/CategorySheet.swift`

## 3. Minor

- **L03** contradicts the default rule for unmarked payments. Say "with **Pay next installment**".
- **Tie-break order** differs from the web calculator, which uses APR, then balance, then entry order (`web/public/assets/debts.js:18-20`). Align them, or say how they differ.
- **Two examples omit their setup.** "February shows $500" assumes $500 assigned in January, and "$200 carried" assumes January's leftover.
- **9.6 is ambiguous** about "the balance immediately before that transfer and any charges it generates". The example implies before the charges, with no interest on interest. Say so.
- **Removable surplus:** compute it only for the requested month, not for every month of history.
- **Link nit:** the widget's daily figure is `widgets.rs:399`, not `:377`.
- **Balance Sheet rows** already carry their account. Restrict **Open register** to whole-account lines, because margin rows share an investment account.
- **Review items dropped without saying so:**
  - a payoff countdown on widget account rows
  - a debt-free subtitle on the Reports overview
  - an assistant multi-loan comparison
  - file references for **Explain this number** and the check-in

  Deferring them is fine, but say so.

## 4. Plan changes by section

| Plan section | Change |
| --- | --- |
| Header, 1 | Settle 1.3 (store timing). Make the line 31 rule match 5.2, or drop F05 and F11 as triggers (2.1). |
| 2 | Name the stable split-ID field. Add the as-of date to the shared edit and calculation contract (2.2). |
| 5.2 | Remove F05 and F11 from the trigger table, or route them through the adoption prompt. Limit `loan-charge:` IDs to loans with a saved plan. |
| 5.5 | Put shared-funding consent and the loan data contract inside the merge domain (1.1, 1.2). Define overlapping coverage on sync (2.2). |
| 6 | Add account, settings and loan items per platform, with the loan screens and duplicate timing code (2.2, 2.5). |
| 7 | Fresh Start account type, the setup sign contract, budget membership tests, B05 order, account kind, and C04/C05 outcomes (2.3). |
| 8.1 | Define B03's rule with date tolerance and schedule evidence, and add IBKR (1.4). Add the iOS schedule editor to B01. |
| 8.5 | Define "funding known". Keep the original due date separate from `Bill.date` (2.4). |
| 9.4–9.7 | Add the data-contract table, stored sharing consent, the early-payment window, the schedule-to-installment mapping, imported charges, escrow and the repair review (1.1, 1.2, 2.2). |
| 9.6 | Fix the stranded charge and the moved-charge classifier for every loan, with no upgrade (2.2). |
| 11 | Update L03, C04, C05, C06 and the B03 example. Add the early-payment and offline-sharing cases. |

## How this was checked

- **Read directly:** I read the plan's scope, build order, subcategory changes, upgrade and sync design (sections 1–5) and verification (section 12). I diffed the subcategory sections against the 17 December subcategories plan.
- **Parallel checks:** two passes covered loan payoff (sections 9, 11.2 and 5.5) and accounts and settings (sections 7, 8 and 11.3). They read code with `git show origin/main:…`. The loan numbers were recomputed with a Python copy of the `loans.rs` interest, projection and deadline logic.
- **Spot checks:** I confirmed about 40 of the claims above on main myself. That includes the protocol-1 upload path, the automatic-entry code on all three apps, the B03 candidate window, Fresh Start's `source` stripping, the setup sign contract and the membership tests.
- **Not run:** nothing was built or run, and no plan or code was changed.
