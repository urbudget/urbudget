# A payoff plan that follows the loan

Design proposal · Third revision, 17 December 2026 · Checked against [remote main at `1ca6915`](https://github.com/urbudget/urbudget/commit/1ca6915da674c453a021245635b1a35a71aa4e68) · No product changes yet

## Recommendation

Keep the loan on its tracking account. Give it **one saved payoff plan** that people can open from Accounts or a budget category's Target editor. The ledger tells us what happened. The plan tells us what the user wants to happen. A linked category sets cash aside and an optional schedule enters the transfer in UrBudget.

Two questions should be answerable without opening the calculator.

- **When will I finish?** Show the estimated last payment and number of installments left. Show the desired date separately when the user has chosen one.
- **What do I need to do this month?** Distinguish the lender's minimum, voluntary extra, cash set aside and payments recorded. Give the user one next action.

**Ship the estimate first.** This needs no new saved fields. Start with one dedicated payment category per loan. Enable **Use this plan** only once compatible writers are available on desktop, Android and iOS and the target, scheduled payments, Forecast and widgets agree. Keep balance-only tracking available indefinitely.

### Decisions after review

| Decision | Reason |
| --- | --- |
| Upgrade one budget at a time | A user can undo a plan without downgrading the budget or locking other budgets out of older apps. |
| Keep one plan on the loan and derive the linked target | A second editable payment amount can disagree with the plan. A schema upgrade protects the new meaning on older devices. |
| Give each linked installment its own charge period | The posting date alone cannot distinguish a late January payment from February's regular installment. Loans without a saved plan retain calendar-month estimates. |
| Reserve cash for earlier unpaid installments | Looking only at next month's available balance can promise the same money twice. Existing `DEBT` targets continue to use assignments. |
| Calculate ordinary matches and save exceptions | A payment entered manually, imported or split gets the same treatment without tagging every historical transaction. |
| Protect minimums before optional extras | A limited Quick assign covers overdue amounts and bills first. An unscheduled extra can wait until card obligations are funded. |
| Start with a dedicated payment category | Users can see what they have set aside for one loan. Shared categories need an allocation rule and a combined target before they can give the same assurance. |

See the [user walkthrough](#the-proposed-experience), [storage and sync decisions](#what-gets-saved), [accounting rules](#how-the-shared-calculation-works) and [delivery order](#delivery-order).

## What works today and where it breaks

| Area | Behavior on main | Consequence |
| --- | --- | --- |
| Finding the answer | [Android Accounts](../../android/app/src/main/java/app/urbudget/nativeapp/ui/AccountsReports.kt#L72) groups loans under Tracking. Its [register](../../android/app/src/main/java/app/urbudget/nativeapp/ui/LoanHeader.kt#L111) shows a month, with the count in the [planner schedule](../../android/app/src/main/java/app/urbudget/nativeapp/ui/LoanPlanner.kt#L94). The [desktop sidebar](../../desktop/src/Sidebar.tsx#L289) also uses Tracking. Loans, Mortgages and Other debts are [Balance Sheet headings](../../desktop/src/reports/balanceSheet.ts#L23). [iOS](../../ios/UrBudget/Screens/Planning/LoanPlannerView.swift#L41) already lists loans with total owed and individual payoff months. | Users can miss the answer. All three use “Paid off” for a future estimate. |
| Choosing a goal | [Desktop](../../desktop/src/LoanPlanner.tsx#L120), [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/LoanPlanner.kt#L105) and [iOS](../../ios/UrBudget/Screens/Planning/LoanPlannerView.swift#L246) model extra money, a lump sum or a deadline. iOS can preview edited terms. | The scenario disappears. There is no commitment or ongoing comparison with the desired date. |
| Funding it | [Desktop](../../desktop/src/LoanHeader.tsx#L140), [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/LoanHeader.kt#L200) and [iOS](../../ios/UrBudget/Screens/Budget/CategorySheet.swift#L197) copy the regular payment into a `DEBT` target. The [editor](../../desktop/src/TargetFields.tsx#L83) only offers that type when already set. [Funding](../../crates/urbudget-core/src/targets.rs#L230) looks at assignments. | A copy can replace another goal, ignore rollover, cover only one loan in a shared category and keep asking for the full amount after payoff. |
| Timing | [Desktop](../../desktop/src/Planning.tsx#L100), [Android](../../android/app/src/main/java/app/urbudget/nativeapp/PlanningMath.kt#L48) and [iOS](../../ios/UrBudget/Screens/Planning/PlanningMath.swift#L207) advance after any qualifying payment. [The assistant](../../crates/urbudget-services/src/assistant/tools.rs#L1885) defaults to next month. The [working balance](../../crates/urbudget-core/src/engine.rs#L140) includes future entries. | A part payment can move the estimate a month. A future entry can reduce today's starting balance. |
| Forecast | [Dated events](../../crates/urbudget-core/src/reports.rs#L444) include future ledger entries and schedules. [Assumptions](../../crates/urbudget-core/src/ahead.rs#L189) skip categories with repeating schedules. Among structured goals only `NEED` is included. | A fully funded loan target can have no dated outflow. A scheduled minimum can hide a planned extra. |
| Payment handling | [Record payment](../../crates/urbudget-core/src/loans.rs#L192), [register inserts](../../crates/urbudget-core/src/workflows.rs#L1140), [schedules](../../crates/urbudget-core/src/schedules.rs#L425) and [assistant transactions](../../crates/urbudget-services/src/assistant/proposals.rs#L847) can add a combined monthly charge. [iOS repairs](../../ios/UrBudget/Screens/Planning/LoanPlannerView.swift#L831) use [applyLoanPayments](../../crates/urbudget-core/src/commands.rs#L165). Edits, [bank files](../../crates/urbudget-core/src/commands.rs#L172) and [SMS](../../crates/urbudget-core/src/commands.rs#L184) follow other paths. | Two installments paid in the same calendar month can lose a charge. Corrections can leave one behind. The calculator caps the last payment but manual entry can cross zero. |

### A concrete failure

In a fresh test budget, a $12,000 auto loan at 6% with a $350 monthly payment, no fees and a fully assigned $350 debt target due on the 20th showed **$0 needed**. With no schedule, January's forecast contained **zero payments**. Trying $450 in the planner left that target at $350. Recording $450 would leave the category $100 overspent.

The same loan illustrates why the date rule matters. Pay $150 on January 9. The first payment adds $60 interest, leaving $11,910 owed. Starting the $450 scenario again on February 1 gives a June 2029 finish. Paying the remaining $300 on January 20 preserves the May 2029 finish. The planner needs to track both the monthly charge and the unpaid portion of the installment.

## The proposed experience

### 1. Start in Accounts or Budget

| Entry point | What the user sees and can do |
| --- | --- |
| Android Accounts → Tracking, desktop sidebar → Tracking, iOS Accounts and More → Loan planner | Add **Est. May 2029 · 29 payments left** to configured debt rows. Offer **Set up payoff** where details are missing. Reuse existing sections and net worth settings. |
| Loan register | Under the balance show the estimate and **$100 to set aside by Jan 20**. One primary action changes from **Set up** to **Assign**, **Review scheduled payment** or **Record payment**. Expand for rate, required vs extra, amounts paid and available, interest, fees, escrow and links to the planner and category. |
| Budget → Add target → Loan payoff | Pick a tracking debt or create one. Open the same editor with the category preselected. A linked target offers **Edit plan**. A savings target for accumulating a lump sum remains a separate choice. |
| Payment category | Show monthly funding progress and a separate amount paid. Include the same payoff month and count on iOS as on the other clients. **Assign** moves budget money only. After payment show the next due date. |

**Estimate without saving.** Use saved terms for the register, target and assistant. An editor may supply a clearly labeled draft preview. Offer to review imported terms. For existing loans without a confirmed date, suggest a unique active monthly transfer's anchor, then an explicit due day on an unambiguous payment target, then the last regular payment day. Show an approximate month only. If evidence conflicts, request a date in the preview and avoid overdue claims. Never infer a binding link.

**Setup when saving is available.** Reuse the balance. Confirm the next installment, original due day, rate, required payment and any included fees or escrow. Ask whether the existing amount includes voluntary extra. Accept explicit 0%. An unknown rate or unknown payment leaves the account in balance-only mode. A count or end date can produce an estimated payment for the user to check against a statement. Label a term supplied by the lender separately from our projected count.

Offer a new ordinary payment category or an existing dedicated one, an optional on-budget cash source and the choice to link an existing monthly schedule. Offer creation of a new recurring payment in stage 3. A category used on a transfer can remain manually funded. Only **Link target** makes the plan drive it. A one-time category choice leaves an existing valid default alone. Today [desktop](../../desktop/src/App.tsx#L1435), [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/LoanHeader.kt#L292) and [iOS](../../ios/UrBudget/Screens/Planning/LoanPlannerView.swift#L1102) can fill a missing default. Make that a separate opt-in, never implicit consent to link.

### 2. Choose and commit a plan

Keep the current comparison chart and schedule. Label the estimate “If you follow this plan” and flag any payment due without enough cash set aside. Offer **Required payment**, **Pay more each month** and **Pay off by**. A choice of “24 payments” sets the deadline to the 24th due date, counting the next open installment as one. Store that fixed deadline so it does not slide forward every month. Keep one-off extras separate. Offer **Record extra payment** or **Schedule once** before counting one in the saved outlook.

For the example above with a first due date of January 20, 2027, the existing Rust projection produces these results.

| Choice | Monthly total | Payments left | Estimated last payment | Last amount | Remaining interest |
| --- | ---: | ---: | --- | ---: | ---: |
| Required | $350.00 | 38 | Feb 20, 2030 | $246.75 | $1,196.75 |
| Add $100 monthly | $450.00 | 29 | May 20, 2029 | $311.47 | $911.47 |
| Finish by Dec 20, 2028 | $531.85 | 24 | Dec 20, 2028 | $531.82 | $764.37 |

**Use this plan** shows exactly what changes. For the middle row, the category target goes from $350 to $450, $100 still needs funding, and the estimate improves by nine payments and $285.28 interest. If a $350 transfer exists, offer to keep it and plan $100 separately or update it to $450. Require a choice before replacing a target or changing a schedule. Saving alone leaves assigned cash, transactions and the lender's required amount untouched. Offer **Assign $100** as the next action.

For a deadline, save the date and the monthly amount the user accepted. A missed payment, extra, rate change or reconciliation updates the estimate. **Goal Dec 2028 · Estimated Feb 2029** offers the amount needed to catch up. If ahead, offer to keep the earlier finish or lower the extra. Keep the accepted total until the user confirms a change. If a new minimum exceeds it, flag the required shortfall, stop automatic changes and ask the user to review the plan.

Apply the required floor even to a preview. For December 20, 2035 the raw solver returns $144.07. Show **Your $350 payment already meets this goal** and keep the earlier finish. Only the final payment can fall below the minimum. If the base payment fails to cover charges, show why and let the user solve for a feasible amount.

### 3. Follow the money through the month

| January on the $450 plan | Paid | Still to pay | Available in category | Still to assign | Owed today |
| --- | ---: | ---: | ---: | ---: | ---: |
| Plan saved with $350 already assigned | $0 | $450 | $350 | $100 | $12,000 |
| Assign another $100 | $0 | $450 | $450 | $0 | $12,000 |
| Record $150 | $150 | $300 | $300 | $0 | $11,910 |
| Record the remaining $300 | $450 | $0 | $0 | $0 | $11,610 |

- After $150, show **$200 required + $100 extra left**. After $350, the required payment is complete. Missing the voluntary $100 should show its payoff impact without marking the lender payment overdue. Count installments, even when paid by several transfers.
- Record from the loan, the category, either register or an existing schedule. Preview the account, category, estimated charge, principal reduction and resulting balance. Allow a different category for just this payment. An ordinary expense in the same category consumes money without paying down the loan.
- When a matching transfer is already scheduled, offer **Enter now**, **Part payment** or **Additional payment**. Entering now consumes that occurrence. Applying $150 against a $350 scheduled minimum leaves $200 scheduled and the $100 planned extra. An additional principal-only payment leaves the regular installment due. A bank match clears the saved transfer once. If unclear whether two entries are the same, show both and ask.
- At the final installment, suggest the remaining amount including any charge still due. Show **Confirm final amount** for a statement difference. Pause further linked entries as soon as the recorded payoff brings the balance to zero, release the future target and offer **Move leftover money**. Preserve the account and history. Treat a positive balance as credit to review. Undo or a reversal restores the appropriate open state.

## What gets saved

One loan per tracking account. Keep complete terms in `budget.loans[]`. Add one optional `payoffPlan` object to the same record after the upgrade below. This keeps the required payment and the accepted plan together for conflict resolution. Avoid a second collection of monthly amounts and an independently maintained next-payment cursor.

```json
{
  "accountId": "car",
  "categoryId": "auto",
  "annualRateBasisPoints": 600,
  "monthlyPayment": 35000,
  "monthlyFees": 0,
  "rateHistory": [],
  "payoffPlan": {
    "version": 1,
    "effectiveMonth": "2027-01",
    "firstDueDate": "2027-01-20",
    "dueDay": 20,
    "mode": "monthly",
    "acceptedMonthly": 45000,
    "fundFromCategory": true,
    "sourceAccountId": "checking",
    "linkedScheduleId": "car-transfer"
  }
}
```

- **Money.** `monthlyPayment` is the lender's required total including fees or escrow. `acceptedMonthly` includes the voluntary extra. For `required`, set the accepted total to the confirmed minimum. For `monthly`, hold the agreed total. For `deadline`, also require `payoffBy`. Reject a new agreement below the current minimum. Retain amounts in hundredths and the engine's rounding throughout. [Whole-unit formatting](../../desktop/src/format.ts#L110) hides empty decimals only. Offer an explicit whole-unit suggestion rounded **up** and recheck the deadline if requested. Never round away a real fraction or inflate the last transfer.
- **Dates.** Keep a fixed first due date and original day, 1–31. Derive the next open due date. Clamp each month independently like [schedule recurrence](../../crates/urbudget-core/src/schedules.rs#L254). Restarting in February must still give March 31. Use `effectiveMonth` for the current agreement. Start the first new obligation with `firstDueDate`. Keep past ledger and assignment facts. Keep the confirmed opening state of the first installment, including earlier credits and waivers. Avoid invented historical targets or a full record of prior scenarios. When replanning, resolve or carry any open earlier minimum first. Keep the current installment's credited payments and original due date stable.
- **Links.** `categoryId` remains the payment default. With `fundFromCategory` it also identifies the funding category. That ordinary category stores `target: 0` and a `goal` with `goal_type: "LOAN"` and optional snooze metadata. Initially require a single funding loan per category. Derive membership from the loan ID and the amount from its plan. Reject a second link until shared allocation is supported. Require both sides to agree. Omit unused optional IDs. One linked recurring schedule per loan, and a schedule can serve only one plan. Check source, direction, amount, cadence, account and category before linking. Keep one-off extras separately identifiable.
- **Validation.** [Current validation](../../crates/urbudget-core/src/domain.rs#L178) can accept rows that later break [unrelated transaction saves](../../crates/urbudget-core/src/loans.rs#L290). Parse existing records independently, preserve damaged legacy data and show repair on the affected loan. Exclude it from automatic charges and block ambiguous loan actions. Never discard valid siblings. Reject newly introduced invalid rows or links at the command, patch, import, restore and merge boundaries. Check unique IDs, valid references, dates, modes, rate history, amount bounds, checked totals and summary numeric limits. Keep existing legacy budgets readable.
- **Payment exceptions.** Keep a confirmed allocation, principal-only choice or cost link on the relevant transaction or split, referencing the loan and original installment. For a waiver with no transaction, keep a dated exception on the loan outside `payoffPlan`. Retain resolved exceptions across plan changes, fresh start and sync. A deleted leg cannot keep crediting the installment.
- **Incomplete setup.** Store no placeholder terms. Today a missing or null `categoryId` cannot deserialize, while an empty string is a supported unpaired default. Unknown rate is distinct from zero. Keep the positive-payment constraint on legacy terms. Defer contracts with a zero minimum or changing deferral periods until there is an explicit model for when principal and interest become due. They can still be tracked.

### Compatibility and sync

**Upgrade the budget only when needed.** Use one per-budget upgrade path for loans and any other feature that needs a format change, including future subcategories. Coordinate version allocation centrally. Schema 3 and SQLite writer protocol 4 below are proposed numbers. If two features share a version, every writer for it must understand or safely preserve both. Do not require another feature to ship first.

| Boundary | Required behavior |
| --- | --- |
| Creation and open | Separate the [default schema](../../crates/urbudget-core/src/domain.rs#L33) of 2 from the [maximum readable schema](../../crates/urbudget-core/src/domain.rs#L179) of 3. Default storage remains 3, maximum supported storage becomes 4. Persist the file's actual budget schema in metadata on upgrade. Read schema 2 when the field is absent. Name the columns in the [metadata insert](../../crates/urbudget-core/src/store.rs#L525) so reopening an upgraded database still works. Replace the [compiled value on read](../../crates/urbudget-core/src/store.rs#L712) and [unconditional upgrade to the compiled storage version](../../crates/urbudget-core/src/store.rs#L539). Opening a current legacy file must not install a new column, change its version or upgrade its triggers. |
| New files and copies | Apply the legacy default to [setup](../../crates/urbudget-core/src/setup.rs#L105), [desktop creation](../../desktop/src/newBudget.ts#L40), [welcome](../../desktop/src/Welcome.tsx#L261), [demo](../../desktop/src/demo.ts#L5) and standalone [YNAB API](../../crates/urbudget-core/src/ynab.rs#L291) and [file](../../crates/urbudget-core/src/ynab_files.rs#L769) imports. A copy, restore or [fresh start](../../crates/urbudget-core/src/fresh_start.rs#L35) retaining upgraded records must keep the source's format requirements. |
| Compatibility release | Track read and write support separately. Preserve unknown fields when editing legacy records, especially [desktop terms](../../desktop/src/LoanDetails.tsx#L26) and their [replacement](../../desktop/src/App.tsx#L1294). For a newer format than the client can write, default to **Needs a newer UrBudget**. Offer a read-only view only if it passes the isolation checks below. |
| First adoption | Show which budget will change and explain which app releases can edit it. Advise updating other devices before proceeding. Do not claim to know their installed versions. After confirmation and backup, commit schema 3, SQLite `user_version = 4`, distinct `storage_v4_*` [writer triggers](../../crates/urbudget-core/src/sync_storage.rs#L657) checking protocol 4, and the plan changes in one transaction. Protect already-open connections too. A failed commit leaves the old file intact. |
| Undo and recovery | Upgrading is permanent for that budget. [Patch diffs include schema changes](../../crates/urbudget-core/src/patch.rs#L212). Build the [inverse](../../crates/urbudget-core/src/store.rs#L1208) against the pre-plan **content at the upgraded version**. Undo restores terms, goal and schedule together, leaving schema 3 and protocol 4 in place. Redo requires no migration. Rebase or invalidate stale undo and recovery patches that could downgrade the file. A pre-upgrade backup can be opened as a separate copy. |
| Other devices and imports | Run the same atomic format check wherever a full budget becomes durable, including [draft commits](../../crates/urbudget-core/src/store.rs#L906), [edits](../../crates/urbudget-core/src/store.rs#L1202), [save](../../crates/urbudget-core/src/store.rs#L1251), [sync v1](../../crates/urbudget-core/src/store.rs#L1369), [sync v2 and adoption](../../crates/urbudget-core/src/store.rs#L1444), restore, JSON import and recovery. A device with a compatible writer must upgrade its own storage before making the downloaded plan editable. Reject a downgrade or unsupported format before replacing data or advancing sync history. |

**Test the shipped versions.** [Local open](../../crates/urbudget-core/src/store.rs#L520), [cloud sync](../../crates/urbudget-services/src/cloud/sync.rs#L483) and [cloud v2](../../crates/urbudget-services/src/cloud/v2.rs#L583) already check versions. Verify desktop 1.0.20, Android 1.0.11 and iOS 1.0.10 on disposable copies. Confirm how each communicates the update requirement, refuses a newer writer format and preserves a queued offline edit. Release adoption only after compatible writers are available on all three platforms. Keep disabled clients useful for ordinary budgets.

### Viewing a budget on a device that cannot edit it

Only builds with a compatible reader can offer a snapshot. Leave shipped builds on their existing update-required path.

- **Local file.** Decide access before [normal open](../../crates/urbudget-core/src/store.rs#L503), which registers a writer and can [install tables and triggers](../../crates/urbudget-core/src/store.rs#L523). Follow [`existing_status`](../../crates/urbudget-core/src/store.rs#L633) for a SQLite read-only connection. Read the versions, revision and full budget in one read transaction, then close it. No writer registration, journal changes, migration or editable draft. If a consistent snapshot is unavailable, show the update message.
- **Synced budget.** Verify the downloaded snapshot and keep it in memory only, labeled with its revision and any pending local changes excluded from the view. Leave the local database, drafts, queued uploads and sync base untouched. Remember the update requirement per budget in the library across restarts so a stale local copy cannot become writable. If offline without a safe snapshot, require the update. A compatible writer must reconcile pending work before normal sync resumes.
- **All writes.** Enforce access per budget in the shared service and store before mutation and recheck at commit, including requests queued before an upgrade. Disable edits, Undo, proposals, imports and schedule processing. Check every eligible library entry in [v1](../../crates/urbudget-services/src/cloud/sync.rs#L649) and [v2](../../crates/urbudget-services/src/cloud/v2.rs#L3002) before opening for write, merging or uploading. Continue syncing unaffected budgets.
- **Without an editor open.** Cover [desktop schedule polling](../../desktop/src/useBudget.ts#L609), [Android startup and resume](../../android/app/src/main/java/app/urbudget/nativeapp/MainActivity.kt#L98), [iOS foreground work](../../ios/UrBudget/Core/BudgetStore.swift#L455) and [scheduled posting](../../crates/urbudget-core/src/store.rs#L1599). Guard [iOS transaction saves](../../ios/UrBudget/Core/BudgetStore.swift#L698) before [future scheduling](../../crates/urbudget-core/src/commands.rs#L125). Widget add and undo can run without a screen. Both [Android](../../android/app/src/main/java/app/urbudget/nativeapp/UsualPurchases.kt#L76) and [iOS](../../ios/UrBudget/Widgets/UsualPurchases.swift#L49) use app save paths. Reject stale widget actions there and never display a successful save.

### Merge one coherent decision

[Loans merge by account](../../crates/urbudget-core/src/sync_merge.rs#L1060) with [no coupled field group](../../crates/urbudget-core/src/sync_merge.rs#L141). Group the terms, payment, rate history, fees, category and plan. Follow the [existing treatment of related money changes](../../crates/urbudget-core/src/sync_merge.rs#L9) across collections.

1. Merge unrelated edits normally. For each affected loan, collect the base, local and remote plan, old and new category target fields, schedule linkage and affected exceptions. Include connected loans if a category is shared. Preserve independent category names, notes, unrelated ledger edits and assignments.
2. Automatically accept identical, one-sided or compatible changes that yield one valid agreement. Before final validation, check the minimum, target marker, schedule ownership and [referenced records](../../crates/urbudget-core/src/sync_merge.rs#L1179). Ask once when the result would be invalid or ambiguous, such as a $400 minimum against a $375 commitment, a competing target, two incompatible accepted plans or a deleted source still in use. Show both versions and retain the other for recovery. Prevent contradictory field choices, unexpected reactivation and a forced whole-budget choice.
3. Apply the same checks to YNAB refresh. [The merge starts with the remote budget](../../crates/urbudget-core/src/import_sync.rs#L423) and [copies local extras separately](../../crates/urbudget-core/src/import_sync.rs#L480). Retain the higher supported schema. If an imported `DEBT` target competes with a linked `LOAN` marker, keep the agreement intact until the user chooses to retain it or explicitly detach funding and accept the imported target. Never save half a link.

## How the shared calculation works

Expose one budget-aware summary and a side-effect-free scenario through [commands::read](../../crates/urbudget-core/src/commands.rs#L204) for Tauri, the shared mobile adapter and the assistant. Use [commands::apply](../../crates/urbudget-core/src/commands.rs#L113) for plan adoption, payment entry, matches, repairs and completion. Each content change is one revision-checked, undoable action. The budget format remains upgraded. Recheck the preview on a stale revision. Keep pure projection functions for arithmetic.

### 1. Build the installment timeline

1. Use the device's local as-of date. Read opening balance plus actual [expanded ledger legs](../../crates/urbudget-core/src/ledger.rs#L102) through that day, including uncleared entries. Keep future legs separate. Index once by loan and date with saved transaction and split identity. Keep the normal account working balance unchanged. In reports use the selected period's cutoff.
2. Identify an installment by loan and original due date. Start at the confirmed first installment. Replay confirmed cash-to-loan payments in posting order, breaking ties by stable transaction and leg ID. An explicit match or [scheduled occurrence ID](../../crates/urbudget-core/src/schedules.rs#L334) confines that allocation to its named installment. A voluntary extra expires at the end of its due month. For an explicit match to an earlier month, anything above that installment's outstanding minimum goes to principal. **By default**, apply unmarked money to outstanding minimums oldest first through the end of its posting month, then that month's planned extra, then principal. Flag any related unentered schedule for review before a catch-up transfer. A partial payment leaves the balance due. Count installments, including the smaller last one, regardless of transfer count.
3. Derive ordinary matches. Save exceptions on the transaction or stable split leg. After paying $450 on January 20, an unmarked $150 on January 25 is extra principal. To pay February on January 28, choose **Pay next installment**, **Enter now** on February's occurrence or confirm an early match. Store February's original `dueDate`. Offer **Extra principal** to leave a regular payment due. For a lender-confirmed $50 shortfall waiver, save a reversible record by loan, due date, amount and reason. Close only that obligation without changing cash, principal or amounts reported paid.
4. Project the remaining first installment separately, then use the regular [projection](../../crates/urbudget-core/src/loans.rs#L83) and [deadline solver](../../crates/urbudget-core/src/loans.rs#L136) with the same rounding, anchor and dated rates. Use this same timeline in the deadline search, including known future payments, any lump sum and already-posted charges. Count a known future payment once on its date. Keep solver limits, test feasibility and cap the final amount. Show an estimate only if the assumptions are supportable.

**Evidence and edits.** A category, amount or payee alone cannot prove a payment. Refunds, reimbursements and contributions affect cash only. Refinancing and transfers from tracking or credit affect the balance but need confirmation to count toward an installment. Preserve untouched installment matches, cost links and principal-only tags by stable leg ID, even after reordering. Strip exceptions on duplication.

- [Desktop](../../desktop/src/forms.tsx#L756) copies the original transaction and [retained splits](../../desktop/src/forms.tsx#L728). Converting to a transfer [clears splits](../../desktop/src/forms.tsx#L725) when [no category is needed](../../desktop/src/forms.tsx#L697). Where a category remains, check for [removed leg destinations](../../desktop/src/forms.tsx#L744).
- Android can start a split with [fresh lines](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L970). Returning multiple lines to one on [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L1106) or [iOS](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift#L755) can drop per-line metadata.
- Before the [core replaces the record](../../crates/urbudget-core/src/workflows.rs#L1132), compare the original and proposed legs. Revalidate date, amount, account and structure changes. If an exception would disappear or change meaning, preview the effect on payments and charges. Require an explicit reassignment or removal, or cancel without changes. Never transfer a tag by row position.

### 2. Account for interest once

**Which period is covered?** Legacy loans use calendar months. A saved plan switches to original due periods at `effectiveMonth`, even if the user funds it manually. Dropping just the category link keeps that rule. At adoption, removal or relinking, reconcile existing charges against the open periods. A February entry covering January counts only for January, including when returning to calendar-month posting. Preserve confirmed mappings and history. Review ambiguous matches before generating anything. Monthly estimates may differ from the lender's statement.

**How to recognize a charge.** Give new generated charges a distinct `loan-charge:` ID with a bounded, deterministic key. Keep `loanInterest: true` and add `loanCharge` with `dueDate`, interest, fees and escrow in hundredths. Components must sum to the debit. The transaction date remains the posting date. Check coverage by loan, original due date and component, including confirmed split costs, manual charges and waivers. Block overlapping coverage on retry, edit or sync.

Replace the [posting-month ID check](../../crates/urbudget-core/src/fresh_start.rs#L81) with one classifier that recognizes legacy IDs, YNAB source markers and the new metadata. A flag alone cannot determine a period. Use the same period lookup in the [history check](../../crates/urbudget-core/src/fresh_start.rs#L73). Use it for [charge detection](../../crates/urbudget-core/src/loans.rs#L238), [automatic posting](../../crates/urbudget-core/src/loans.rs#L338), [fresh start](../../crates/urbudget-core/src/fresh_start.rs#L112), [future scheduling](../../crates/urbudget-core/src/schedules.rs#L465), [YNAB repair](../../crates/urbudget-core/src/ynab.rs#L177) and the [iOS missing-interest check](../../ios/UrBudget/Screens/Planning/PlanningMath.swift#L224). Never schedule a charge as a payment. Preserve reconciled and imported history.

| Situation | Rule for loans with a saved plan |
| --- | --- |
| First regular payment or part payment | For all installments first paid by one transfer, use the same balance immediately before that transfer and any charges it generates. Use each due period's own rate and round separately. Posting order within the transfer must never change interest. Apply each missing component once. Even with zero paid, check [YNAB entries](../../crates/urbudget-core/src/ynab.rs#L205), source markers, existing generated charges, lender charges and [fresh-start history](../../crates/urbudget-core/src/fresh_start.rs#L73) first. Treat interest, fee and escrow coverage separately when known. |
| Pay early, late or catch up | Preview the allocation by due date, new charges, extra principal and the amount still scheduled before posting across periods. Confirm or change the match. Reduce the affected occurrence and recompute funding and Forecast together. Preserve amounts actually paid. |
| Extra principal, skipped month or unclear charge | An explicit principal-only extra alone posts no regular charge and does not close the installment. Keep a missed required period open. Show a missing-charge review with **Use statement**, **Add estimate** or **Waived**. Avoid speculative ledger entries. A preview cannot claim an exact finish while there is an unresolved gap. |
| Future entry | Decide whether to schedule **before** generating charges. Both Record payment and the register create a one-time schedule for an ordinary future payment. Post only on entry. Preserve legitimate imported, cleared and already-entered future records. Today [saveTransaction](../../crates/urbudget-core/src/commands.rs#L122) can run [schedule_future](../../crates/urbudget-core/src/schedules.rs#L449) after posting a charge that stays behind. |
| Corrections and payoff | Recheck both periods after edits, moves, deletion, bulk operations, reversals or rematches. Strip match and occurrence metadata from duplicates. Preview repairs to system entries and protect statement history. Let users confirm the final principal, interest, fees and escrow separately. Show a credit for overpayment. For zero from reconciliation alone, offer **Confirm paid off** and suspend automatic entry pending review. |

**Two $450 transfers on February 2 and 20.** Start with $12,000 owed at 6%, no prior charges and January's $350 minimum unpaid. January's $100 voluntary extra has expired. These are estimates using the plan's monthly rule.

| Allocation | February 2 | February 20 | Final amount owed |
| --- | --- | --- | ---: |
| Default, no matches | $350 covers January and $100 goes to February's minimum. Both periods start on the same $12,000 balance, so charge $60 each. | February still needs $250 required and $100 planned extra. The last $100 of the actual $450 is additional principal. No new charge. | **$11,220.00** |
| First transfer explicitly matched to January | $350 covers January and $100 goes to principal. Charge $60. February remains untouched. | Apply $350 required and $100 planned extra. Charge $58.05 on $11,610. | **$11,218.05** |

Under the default allocation, suggest only **$350** for February 20. Paying that amount instead leaves $11,320 owed. The two $450 transfers above hold cash constant to compare allocations. Today's calendar-month engine charges $60 once and leaves $11,160.

**A split that already includes interest.** For a $390 principal transfer plus a confirmed $60 interest expense, credit $450 to the installment, reduce principal by $390 and generate no additional interest. Link the sibling cost to the transfer leg on the parent transaction so loan history and reports can find it. If $450 was available in Auto and nothing in Interest, preview **Auto $60 left · Interest $60 overspent** and offer a separate $60 move. Ask before attributing an ambiguous split to a loan.

**Reconciling a statement.** [Reconciliation](../../crates/urbudget-core/src/domain.rs#L583) compares the cleared balance. On the $12,000 example a cleared $450 transfer and pending $60 charge show $11,550 cleared and $11,610 owed. Adjusting to a statement of $11,610 now would leave $11,670 owed. Show pending payments and charges first. Let the user clear only entries confirmed by the statement, then recompute the difference. Here the adjustment becomes zero.

Record why a linked schedule paused. Undo restores the whole change. A reversal reopens the outstanding balance and only resumes a schedule paused by payoff when safe. A previously manual pause stays paused. Never resume missed entries in bulk without review.

### 3. Fund the right amount in each month

**Return one effective target.** Resolve linked goals before the [amount checks](../../crates/urbudget-core/src/targets.rs#L208) and [status calculation](../../crates/urbudget-core/src/engine.rs#L392). Add an optional `CategorySummary.effectiveTarget` describing kind, effective amount, loan IDs, active and snoozed state, edit action and safely reducible assignment. A linked goal still exists with stored `target: 0` or no cost after payoff. Preserve ordinary targets, imported `DEBT` goals and card reserve behavior.

| Question | Shared result |
| --- | --- |
| What does this month cost? | `monthTarget` is the agreed installment capped at final payoff, even after payment. Use zero for later months. Show earlier arrears separately. Use this cost in expected-income comparisons and monthly summaries. |
| What has been covered? | `targetPeriod`, `targetFundingRequired`, `targetFundingFunded` and `targetProgress` describe this installment only. Count the satisfied portion plus cash reserved for it, capped at the cost. Show actual paid separately. A funded payment stays due until entered. |
| What is still needed? | `targetDue` is the earliest open due date. `upcoming` retains actual schedules. For `needed`, subtract payments, combine matched scheduled amounts with the unscheduled remainder and add unrelated commitments once. Include uncovered prior minimums in the current month. Deduct allocated cash once and floor at zero. If a future leg already reduced the month's available cash, remove its covered amount from the funding request. It remains unpaid today. |

**Two different views of February**

- **Looking ahead in January.** February shows $500 available. Explain **$450 held for Jan 20 · $50 free** next to **$400 needed**. Reserve earlier open commitments once across future months. Replace reservations with actual spending as payments post. Leave uncovered earlier requests in their own months until overdue.
- **On February 5 after missing January.** Only the $350 minimum carries as debt due. The unpaid voluntary January extra expires. Of $200 carried, all $200 goes to January. Show **$150 to cover January + $350 required in February + $100 extra = $600 needed**. February's cost stays $450 and its funding progress starts at zero. A cash deficit increases only the current request. Keep the [existing negative carry and Ready to Assign rules](../../crates/urbudget-core/src/engine.rs#L441).

**Quick assign.** In [limited Underfunded](../../crates/urbudget-core/src/workflows.rs#L205), use cumulative requests for each linked category. [Today an overspent category](../../crates/urbudget-core/src/workflows.rs#L259) requests the largest of its deficit, target gap and scheduled gap at stage 0. Keep this for ordinary categories. **For linked loans only**, stage 0 covers the deficit and the category stays eligible for later stages. Document this exception in the code so a voluntary extra cannot jump ahead of bills. Stage 1 covers arrears, required installments and actual scheduled transfers by date, including any scheduled extra. Keep stages 2–3 for regular end-of-month and future targets and 4–6 for card payments. Add a final pass for unscheduled voluntary extras **after** the [separate card loop](../../crates/urbudget-core/src/workflows.rs#L296). Recompute capacity and deduct earlier allocations. The February checkpoints are $150, $500 and $600, yielding increases of $150, $350 and $100 when affordable. An unrestricted selection requests the full gap. Emit one row per category in preview and history.

**Snooze and surplus.** Snooze suppresses the unscheduled target request for the selected month. Keep required-payment warnings visible. Still fund overdue minimums, scheduled payments and overspending. Keep the [existing simulation with snooze removed](../../crates/urbudget-core/src/workflows.rs#L132). Resolve linked loans before the [zero-target shortcut](../../crates/urbudget-core/src/workflows.rs#L126). Use one Rust function to calculate the removable portion of this month's assignment after protecting the full plan, prior reservations and schedules. Expose that result as `CategorySummary.effectiveTarget.removableSurplus`. Show the overfunded badge only when it is positive. Use the same function for Reduce Overfunding preview and execution, rechecking the revision before applying. Offer to move residual carry separately. Never move cash automatically at payoff.

**Category ownership.** First support a dedicated category only. Confirm any target replacement. On unlink, offer to stop funding or keep a fixed target. Later allow an explicitly combined goal that assigns each dollar once, minimums before extras in due order. With $350 and $200 due and $400 available, ask for $150.

### 4. Forecast the same cash flow

Resolve by installment, then by source and date. An existing future transfer takes precedence over its matched occurrence. Count the pending scheduled amount next and emit only the remainder as **Planned loan payment**. A $350 schedule plus a $100 plan remainder gives $450, never $350 or $800. After a $150 part payment, only $300 remains. Preserve independent schedules, flag conflicting amounts and require review before changing one.

- Bypass the [category-wide schedule exclusion](../../crates/urbudget-core/src/ahead.rs#L189) for this calculation. Extend planned events with kind, loan, due date and optional source. Include unsourced estimates only for the whole budget. In filtered forecasts include amounts attributable to selected sources. Keep ordinary target and multilingual savings-group rules intact.
- Retain the actual balance at today's cutoff. Show today's unpaid and overdue amounts as due now. If still outstanding, include them once at the first future projection point, labeled with the original due date. Never backdate cash or count a payment already in the opening balance. Test the [event cutoff](../../crates/urbudget-core/src/reports.rs#L559) and [daily change series](../../crates/urbudget-core/src/ahead.rs#L299) together.
- Remove identified historical loan spending from the [everyday estimate](../../crates/urbudget-core/src/ahead.rs#L242) once, including loans paid off during the history window. Exclude the corresponding schedules from the generic scheduled-spending subtraction. Preserve unrelated purchases in shared categories and user-entered daily assumptions. Never include future estimates in actual reports.

## Integration checklist

### Budget screens and summaries

A linked category stores zero in the old amount field. Use the effective target to decide whether a goal exists and how to edit it. Read the shared funding result for the amount, progress, shortfall, snooze and surplus. Replace **Use this payment as target** with **Edit plan** on linked rows.

| Surface | Checks |
| --- | --- |
| Desktop | Update [rows](../../desktop/src/CategoryRow.tsx#L23), [target menus](../../desktop/src/BudgetPage.tsx#L392), [overfunded status](../../desktop/src/BudgetPage.tsx#L244) and [inspector](../../desktop/src/BudgetInspector.tsx#L373). Keep scheduled warnings visible. Use the removable surplus to enable Reduce Overfunding. |
| Android and iOS | Check [Android status](../../android/app/src/main/java/app/urbudget/nativeapp/CategoryStatus.kt#L31) and [budget rows](../../android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetModel.kt#L123), [iOS status](../../ios/UrBudget/Core/CategoryStatus.swift#L25) and [budget rows](../../ios/UrBudget/Core/BudgetModel.swift#L206), plus both editors. The [iOS Unassigned sheet](../../ios/UrBudget/Screens/Budget/UnassignedSheet.swift#L75) already sees a goal object and sums `monthTarget`. Preserve that behavior. |
| Assistant and exports | Include effective targets and funding in [`get_setup`](../../crates/urbudget-services/src/assistant/tools.rs#L1791), [`get_month`](../../crates/urbudget-services/src/assistant/tools.rs#L1065) and [workbook](../../crates/urbudget-services/src/assistant/workbook.rs#L519). Keep [Plan.csv](../../crates/urbudget-core/src/ynab.rs#L884) unchanged. It has no target column. JSON backups preserve plan data and exceptions. |

Run a zero-stored-amount fixture through every surface, including paid-off and snoozed states. Add a targeted check against using the raw amount for status or editability. Allow raw reads for serialization, ordinary target edits and legacy conversion.

### Transactions, automation and reports

| Area | Required behavior |
| --- | --- |
| Schedules | Reuse one installment calculation for [upcoming](../../crates/urbudget-core/src/schedules.rs#L19), Forecast, entry and widgets. Preserve original due identity on early entry. Consume or reduce a confirmed match atomically. Cap the final occurrence, then pause it. Skip or pause changes the schedule only. Missing payments remain visible. Unsupported frequencies and ambiguous matches require review. |
| Bank, SimpleFIN and Android bank messages | [SimpleFIN](../../crates/urbudget-services/src/simplefin.rs#L911) and [SMS](../../crates/urbudget-core/src/sms_import.rs#L663) use bank import. Check existing transfer legs, both statement sides, import identities and upcoming occurrences before proposing a new transfer. Require confirmation for an expense-to-transfer conversion. A category alone is insufficient. Support either gross transfer plus loan-side charge, or [principal transfer plus explicit cost split](../../crates/urbudget-services/src/assistant/sms.rs#L262). In the latter case credit the confirmed gross installment, reduce principal once and suppress a second charge. Preserve reimbursement and bank-match metadata. |
| Widgets | [Bills](../../crates/urbudget-core/src/widgets.rs#L709) and [agenda](../../crates/urbudget-core/src/widgets.rs#L586) skip direct transfers. Add each obligation once to Coming up, Next bill, calendar and shortfall nudges. Make [Bill.schedule_id](../../crates/urbudget-core/src/widgets.rs#L226) optional. Include loan account ID and original due date for loan items. Use the loan name for a blank payee. Open unscheduled items in the loan without creating a schedule. Test old caches and new payloads in [WidgetKit](../../ios/UrBudget/Widgets/WidgetModel.swift#L201) and [Glance](../../android/app/src/main/java/app/urbudget/nativeapp/widgets/WidgetData.kt#L37). Feed funding to Goal, exclude linked envelopes from [daily estimates](../../crates/urbudget-core/src/widgets.rs#L377) and respect hidden amounts. |
| Assistant and help | Include the saved commitment, effective rate, charges, next due date, funding and progress in loan answers. Support deadline and lump-sum previews in `project_loan`. Keep [external tools read-only](../../crates/urbudget-services/src/assistant/mcp.rs#L13). Update the loan lesson, Explain this number, assistant help and weekly check-in. Only required amounts can be overdue. A dedicated `propose_loan_plan` write tool is outside this rollout. |
| Existing write paths | Apply shared commands and validation to generic patches and to proposals at both preview and apply. Check [transaction writes](../../crates/urbudget-services/src/assistant/proposals.rs#L847) and deletes for allocations and charge repairs, [account type, closure and opening balance](../../crates/urbudget-services/src/assistant/proposals.rs#L901) for invalid links or changed payoff, [category hide and delete](../../crates/urbudget-services/src/assistant/proposals.rs#L938) and [target edits](../../crates/urbudget-services/src/assistant/proposals.rs#L976) for funding loss, and [schedule changes](../../crates/urbudget-services/src/assistant/proposals.rs#L1004), [pause, delete, enter and skip](../../crates/urbudget-services/src/assistant/proposals.rs#L1041) for duplicate or missed payments. Require any unresolved choice in the app. |
| Reports | [Balance Sheet debt rows](../../desktop/src/reports/Wealth.tsx#L489) are grouped by [debt type](../../desktop/src/reports/balanceSheet.ts#L116) and have no register action. Net Worth chips toggle chart series. Add **Open register** through shared report navigation, preserving filters, period and return position. Separate today's plan from actual history. Count the cash payment once in Spending. Show principal reduction, interest, fees and escrow using linked charges or sibling splits. Label unknown components as combined. Exclude escrow from borrowing cost and preserve net worth settings. |
| YNAB and fresh starts | Confirm [suggested terms](../../crates/urbudget-core/src/loans.rs#L397), imported targets and any inferred category. Preserve imported history and flag differences on [YNAB refresh](../../crates/urbudget-core/src/import_sync.rs#L352). Before stripping source data, offer to save terms. Use [Rust fresh start](../../crates/urbudget-core/src/fresh_start.rs#L13) for [desktop](../../desktop/src/newBudget.ts#L38) and mobile. Carry links, open due dates, settled portions and charge components into fresh-start history. Key them by loan and due period. Include only removed entries. Retained pending and future legs must count once. |
| Closing, hiding, deleting or merging | Move [desktop sidebar](../../desktop/src/Sidebar.tsx#L309), mobile quick actions and assistant close/reopen through one undoable command. Closing a loan or payment source pauses affected automation. On reopen verify links and missed entries, preserving manual pauses. Before hiding a linked category, move or stop funding so it cannot disappear from [budget totals](../../desktop/src/BudgetInspector.tsx#L123) or Forecast. Update [core workflows](../../crates/urbudget-core/src/workflows.rs#L475) and [desktop edits](../../desktop/src/budgetEdits.ts#L114). Resolve target collisions explicitly. A replacement for past spending need not inherit the plan. Retain transactions, assignments and charge history on removal. |
| Release material | Localize labels, generated memos, plurals and accessible descriptions in all 14 languages. Keep identifiers independent of display text. Add a practice example. Compare regular cases with the [single-loan calculator](../../web/public/assets/payoff.js) and test strategy order, ties, rounding and freed payments against the [multi-loan calculator](../../web/public/assets/debts.js#L18). Qualify [parity claims](../../web/public/llms.txt#L65) where ledger context or assumptions differ. Update release and store copy when shipped. |

## Delivery order

| Stage | What becomes available |
| --- | --- |
| 1. Estimates | Ship estimated dates and counts, partial payment handling, the required floor, imported first-period checks and safe legacy editing. Extend the missing-interest check to all three platforms. Flag early, late or missing periods for review without posting anything automatically. |
| Shared upgrade work alongside stage 1 | Build per-budget version checks, write protection, backup, sync and recovery tests. Keep existing budgets in their current format. Ship stage 1 with an update prompt if isolated read-only viewing is unfinished. |
| 2a. Save and fund in testing | Implement a single loan with a dedicated linked category, manual and final payments, period charges, corrections, budget actions, fresh start, merge and write protections. Keep public adoption off. |
| 2b. Connect and release | Integrate Forecast, widgets and matching to existing schedules. Test early entry, final caps, duplicate prevention and ambiguous imports. Hold conflicting automatic entry for review. Enable **Use this plan** only after these checks pass and compatible writers are live on desktop, Android and iOS. |
| 3. Extend the connections | Add optional shared funding categories, linked schedule creation, richer bank and statement matching, guided repairs, report navigation and check-in actions. A schedule records entries in UrBudget. It never initiates a bank payment. |
| 4. Multiple loans | Expand the iOS list and add the same **Tracked loans** overview to Android and desktop. Show total owed, minimums, extras and shortfalls. Offer to redirect a freed payment. Compare highest-rate-first and smallest-balance-first with the same monthly budget. |

Keep credit cards, lines of credit, margin, receivables and reimbursements on their existing accounting paths. Use the budget currency and ledger precision of hundredths, including for interest. Three-place precision in KWD, BHD, OMR and JOD, separate foreign-currency accounting, new push reminders, a new onboarding flow and standalone subcategory targets are outside this proposal.

## Acceptance checks

- **One answer.** Repeat the January walkthrough from both entry points on desktop, Android and iOS. Restart and sync to a second device. Check plan, register, assistant, category and widgets agree on the same date. A funded, unpaid installment stays visible. After $150, $300 remains. After the other $300, 28 payments remain and the payoff is still May 20, 2029.
- **Calendar and charges.** Test January 31 → February 28 → March 31 after reopening, leap years, zero interest, changing rates, a non-amortizing minimum, an early principal extra, two due periods in one posting month, a statement charge before any payment, missed months and a smaller final payment. Confirm the date solver honors the last eligible date and the minimum. Verify whole and fractional money round-trips.
- **Payment identity.** Post the January 25 surplus and January 28 early-payment cases separately. Only the latter closes February. Replay both $450 transfers in the table above. Expect $11,220.00 by default and $11,218.05 with an explicit January match. After February 2 verify the next suggested amounts are $350 and $450 respectively. Reverse charge insertion order and require identical results within each case. Repeat over adoption, unlink, fresh start, sync and YNAB repair. Each charge must cover its original period once. Waive and restore a $50 shortfall without moving cash.
- **Statement and split.** Compare a gross transfer with a confirmed principal and interest split. Both leave $11,610 owed, $450 spent and $60 interest visible. Check both category balances. Confirm that clearing a statement charge eliminates the proposed adjustment. Changing the split must trigger review before a second charge can post.
- **Funding and Forecast.** Test the $400 future gap and $600 current gap above. Limit Quick assign to $500. With no competing needs it covers the outstanding minimums and leaves the $100 extra unfunded. With $600 available to assign and a $75 card obligation, the card gets $75 and the extra gets $25. Snooze must not free reserved cash. Cover negative available, refunds, a different payment category and a known future transfer. With $350 scheduled plus $100 planned, count $450 once. Filter by payer and another account. Verify a named unscheduled bill and no phantom bills or daily spending after payoff.
- **Quick assign priorities.** With a linked category at −$50, a separate $75 bill due before the loan and $125 to assign, cover the deficit and bill. Leave the loan minimum and extra for later. Verify ordinary overspent categories retain their existing priority. With $500 assigned and available against a $450 plan and no other commitments, the badge, preview and reduction agree on $50, including when snoozed. With $500 entirely from carry, the removable assignment is zero.
- **Editor round trip.** Edit a memo and reorder tagged splits. Check matches and costs survive. Split, unsplit and convert to a transfer on all clients. Cancel a proposed remap, confirm one, then undo. Verify no lost credits, orphaned costs or duplicate charges.
- **Read-only isolation.** With a newer budget and an editable one in the same library, test cold start, resume, timer, background sync, saved widget add and undo, and a queued iOS transaction save. The newer budget's file, revision, schedules, sync base and pending local edits stay unchanged. Verify no upload or false success, including after an offline restart. The editable budget still syncs. Test the update prompt when a snapshot cannot be opened.
- **Upgrade and recovery.** Open two legacy budgets, adopt in one and undo. Only that budget stays upgraded. Verify rollback on failed adoption, second-device download on both sync engines, restore, an already-open older writer, queued edits and conflicting offline plans. A YNAB refresh must retain the upgraded format and a valid link or ask for one decision. Confirm older apps can still edit the untouched budget.
- **Lifecycle.** Cover damaged legacy terms, import retries, reversed, deleted or duplicated payments, payoff by reconciliation, manual pauses, account close and reopen, category hide and merge, and mid-month fresh start. Reject a second loan on a dedicated category until stage 3, then test the combined $150 shortfall. Block release on data loss or duplicate charges.
- **Scale and accessibility.** Reuse the expanded ledger in [range calculation](../../crates/urbudget-core/src/engine.rs#L89). Bound projection work and return full schedules on demand. Invalidate caches with the [store save token](../../crates/urbudget-core/src/store.rs#L622), date and scenario. Benchmark 50,000 transactions with multiple loans, month navigation, Quick assign and register edits. Check screen readers, RTL money, plural forms and hidden balances.

### Baseline verification

Against `1ca6915`, 675 core library tests passed and two were ignored. One Android Rust adapter test and 70 desktop tests across `LoanHeader`, `Planning`, `targets`, `TargetStatus` and `TargetDeadlines` passed. Native phone screens were reviewed in source only.

Synthetic budgets reproduced the payoff table, late and partial payments, a stranded future charge, missing scheduled extras in Forecast, omitted transfers in widgets and unrelated saves failing on invalid loan rows. A second run confirmed four risks in the current code.

- An inverse patch for a simulated upgrade requests schema 2.
- A `LOAN` marker alone with stored target zero produces zero monthly cost and no progress.
- Moving a generated January charge to February 2 makes the interest classifier miss it.
- Saving a split with explicit interest or reconciling before clearing the statement charge can each leave $11,670 owed instead of $11,610.

These results describe today's code. The acceptance checks above are for the proposed implementation.
