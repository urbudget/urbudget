# UrBudget review of bugs and selected settings

Historical review · 17 December 2026 · revision `1ca6915` · Desktop, iOS, Android and the shared Rust engine

**Scope** — Eight reported findings and the seven selected features. The IDs follow the
original shortlist. B01 and B04 describe the same problem from two perspectives. Track one
fix and keep both regression checks. All proposed changes below remain open.

**Recommended first fixes** — Correct stale category suggestions, keep outstanding bills
visible in Forecast and stop preselecting weak bank matches. These can change the category,
projected balance or number of purchases a person sees. None requires a new preference.

## Bug register

Severity reflects potential user impact. The classification distinguishes reproduced
behavior from a product decision about how the app should behave.

| ID | Finding | Severity | Classification |
| --- | --- | --- | --- |
| B01 | A corrected payee can keep the previous payee's category | High | Reproduced in the desktop form |
| B02 | A bill awaiting entry disappears from Forecast on its due date | High | Reproduced in the engine, likely bug |
| B03 | An unrelated bank purchase can be preselected as a match | High | Reproduced matching weakness |
| B04 | The two desktop editors disagree after the same payee correction | Medium | Reproduced inconsistency linked to B01 |
| B05 | All transactions can start a purchase in a tracking account | Medium | Reproduced desktop default, platform inconsistency |
| B06 | Renaming a group can change suggested spending | Medium | Classification limitation addressed by F11 |
| B07 | Shortfall warnings can miss bills just across month-end | Medium | Funding limitation affecting F19 |
| B08 | A widget can display today in place of an overdue bill's due date | Medium | Reproduced in widget data, presentation issue |

### B01 · Stale category after a payee correction

Give Electricity one previous transaction in Bills & utilities and Corner Market one in
Groceries. In the [desktop transaction form](../../desktop/src/forms.tsx#L880), select
Electricity, then Corner Market without touching the category. The form retains Bills &
utilities. The [iOS](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift#L563)
and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L1311)
editors also check whether the category is empty before suggesting one.

**Pass when** an untouched suggestion follows the corrected payee or clears if the new
payee has no suggestion. Preserve an explicit choice, including Unassigned, and protect
existing records, splits and widget-provided categories. Repeat after restoring a draft.

### B02 · A bill disappears before anyone records it

Leave a monthly 90 SAR bill due December 18 unentered. Keep automatic posting disabled
during the check. [Budget](../../crates/urbudget-core/src/schedules.rs#L53) still counts 90 SAR
on December 17, 18 and 19. [Forecast](../../crates/urbudget-core/src/reports.rs#L559) shows
one event through December 31 on the 17th and none on the 18th or 19th.

**Pass when** an unentered obligation remains identifiable by its original due date and
reduces projected cash once. With 300 SAR and no other activity, actual cash stays at 300
and projected cash at 210. Entering the bill moves actual cash to 210 without a second
deduction. Skipping it removes that occurrence. Test a month boundary, two missed dates,
a bank match and a schedule with a corresponding target.

### B03 · An unrelated purchase looks like a match

With 300 SAR opening cash, enter an uncleared electricity payment of 90 SAR on December 1.
Import a 90 SAR Corner Market purchase dated December 11 with a new bank ID. The
[engine](../../crates/urbudget-core/src/bank_import.rs#L682) offers Electricity as the sole
candidate. [Desktop](../../desktop/src/BankImport.tsx#L134) preselects it. The user still
confirms the import. [iOS](../../ios/UrBudget/Screens/Imports/BankReview.swift#L63) and
[Android](../../android/app/src/main/java/app/urbudget/nativeapp/EditorPreparation.kt#L60)
apply the same default to this case.

| User action | Recorded purchases | Account balance | Cleared balance |
| --- | ---: | ---: | ---: |
| Accept the proposed match | 1 | 210 SAR | 210 SAR |
| Add the separate purchase | 2 | 120 SAR | 210 SAR |

Both choices mark the bank ID as seen. Reimporting the file cannot expose the mistake.

**Pass when** this weak candidate stays available for review without being preselected.
Show both payees and dates. Test same-day purchases, the 10-day boundary, a known payee
alias, an exact bank-ID duplicate and an uncertain transfer. Preserve the engine's
[final validation](../../crates/urbudget-core/src/bank_import.rs#L1286).

### B04 · Desktop editors disagree

Repeat B01 using the [inline row](../../desktop/src/TransactionRow.tsx#L658). It changes
the suggestion to Groceries. The full form keeps Bills & utilities.

**Pass when** both editors suggest and save the same category for identical inputs.
Cover keyboard and pointer selection, including a case where the user manually picks
Bills & utilities before correcting the payee. That deliberate choice must survive.

### B05 · A purchase starts in a tracking account

Put an open tracking account first and a checking account second. Start an ordinary
purchase from All transactions. The [desktop row](../../desktop/src/TransactionRow.tsx#L189)
selects Tracking. The [full form](../../desktop/src/forms.tsx#L623) also falls back to the
first open account. [iOS](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift#L520)
and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L1013)
prefer a non-tracking account.

**Pass when** an unscoped purchase prefers an eligible open spending account. Respect a
specific register, draft or widget. Test closed accounts, a tracking-only budget and a
budget with no accounts.

### B06 · Renaming a group changes Forecast

In a new budget with one plain monthly target of 500 SAR, rename Savings to Future plans.
[Suggested everyday spending](../../crates/urbudget-core/src/ahead.rs#L194) moves from 0
to 500 SAR per month even though the target is unchanged.

**Pass when** Automatic explains the classification and F11 lets an explicit choice survive
renaming or moving the category. Existing automatic behavior remains the default.

### B07 · A nearby bill falls outside this month's warning calculation

On December 30, a bill due January 1 falls inside a seven-day window. The
[widget calculation](../../crates/urbudget-core/src/widgets.rs#L749) labels it
`later` and omits the shortfall warning. That label alone cannot establish whether January
has enough money.

**Pass when** the widget shows the upcoming bill and assesses it against January's funding
when available. If funding cannot be determined, say so. Test fully funded, partly funded
and unknown cases with F19. Never infer a January shortage from December's balance alone.

### B08 · Overdue dates move forward on widgets

Leave a December 18 bill unentered and refresh on December 19. The
[widget data](../../crates/urbudget-core/src/widgets.rs#L727) reports December 19.

**Pass when** the widget says “Overdue · Dec 18” and opens that occurrence. Keep the
original date separate from the date used to sort overdue bills. Verify multiple overdue
occurrences, midnight refresh and removal after entry or skip.

## Selected features

The defaults, storage choices and effort estimates below are recommendations. Small means
one existing workflow can support the change. Medium means several screens or services
need to agree. Large means the change touches many ways of viewing or editing a budget.

| ID | User control | Proposed default | Where it applies | Effort |
| --- | --- | --- | --- | --- |
| F05 | Confirm changes to reconciled entries | Off, retain existing warnings | Per account, saved with the budget | Large |
| F07 | Save and reuse transaction filters | No saved views | Per budget on this device | Medium |
| F08 | Limit selected Quick assign funding | Preserve existing selection behavior | Per budget on desktop | Small |
| F11 | Choose how Forecast treats a target | Automatic | Per category, saved with the budget | Medium |
| F16 | Hide financial amounts | Off | Per device | Large |
| F18 | Choose the weekly check-in day and time | Off unless enabled, Sunday at 18:00 local time | Per phone | Medium |
| F19 | Choose how early widgets flag short bills | 7 days, respect the existing on/off choice | Per phone | Medium to large |

### F05 · Confirm changes to reconciled entries

Add **Confirm changes to reconciled entries** to account settings. An [engine edit](../../crates/urbudget-core/src/workflows.rs#L1116)
changed a reconciled outflow from 90 to 112 SAR while keeping its status. The balance fell
from 210 to 188. [Bulk deletion](../../crates/urbudget-core/src/workflows.rs#L681) of the
original restored 300. Today's [form warning](../../desktop/src/forms.tsx#L1096) does not
give the person a before-and-after comparison.

- [ ] Show the affected account, original and proposed amount, date and reconciliation
  status before a balance-affecting edit, account change, status change or deletion.
- [ ] Check both sides of transfers, including split transfers. Summarize a bulk edit once
  with counts and balance changes per affected account.
- [ ] Cancel without writing. Recalculate if the record changes before confirmation.
  Skip prompts for memo, flag and ordinary category-only edits.
- [ ] Exercise manual edits, undo, import matches and assistant changes. Preserve stricter
  existing restrictions. Incoming sync must not stall on a local confirmation dialog.

### F07 · Save and reuse transaction filters

Add **Save view** to Transactions → Filters. Save a name, the account scope, supported
[search conditions](../../desktop/src/search.ts#L81), date rule and sort order. Allow
people to reopen, rename, update or delete a view. Keep temporary row selections and
report drill-down state out of the saved definition.

- [ ] “Unreconciled on my card this month” advances from December to January. A fixed
  December 1–31 range stays fixed. Preserve filters after restarting the app.
- [ ] Resolve accounts and categories by ID. Renaming keeps the view working. A missing
  reference prompts repair before displaying or exporting a wider result.
- [ ] Switching budgets never exposes another budget's views. Deleting a view leaves
  transactions intact. Verify the same cases with the supported filters on
  [iOS](../../ios/UrBudget/Screens/Transactions/TransactionsList.swift#L306) and
  [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L318).

### F08 · Limit selected Quick assign funding

Offer **Only use available money** in the desktop **Quick assign → Underfunded** preview
for selected categories. Show assigned, still needed and Unassigned after the change.
Allow a one-time choice and an explicit option to remember it. Keep the whole-budget cap.

- [ ] With 300 SAR available and a 500 SAR target, enabling the limit assigns 300, leaves
  200 still needed and keeps Unassigned at 0. Turning it off shows −200 before applying.
- [ ] Use the same choice for the [option total and preview](../../desktop/src/QuickAssign.tsx#L39)
  and the final action. Recalculate on a month or selection change. Test a payment category.
- [ ] Honor [future commitments](../../crates/urbudget-core/src/engine.rs#L52). With 300
  cash, 200 assigned in January and −150 in February, December shows 250 Unassigned but
  only 100 can be assigned safely. Explain why 150 remains.
- [ ] Keep the label specific to [Underfunded](../../crates/urbudget-core/src/workflows.rs#L98).
  Historical averages, Assigned last month and reset actions retain their behavior.

### F11 · Choose how Forecast treats a target

For eligible plain monthly targets, offer **Automatic**, **Everyday spending** and
**Money set aside** in the category editor. Explain the current choice and preview its
effect on the suggested monthly amount. Save the override with the category.

- [ ] Repeat B06. Explicit spending includes the target and explicit saving excludes it
  from the target contribution, regardless of the group name or interface language.
- [ ] Resetting to Automatic restores the existing inference. A category move or a
  concurrent group rename preserves the explicit choice on sync.
- [ ] Show when a typed total or three full months of history supersede the target.
  With 90 SAR spent in each of three full months and no other activity, both treatments
  produce a 90 SAR history-based estimate.
- [ ] Preserve actual spending, dated bills, scheduled amounts and forecasts scoped to
  a subset of accounts. Avoid double counting a target and its scheduled payment.

### F16 · Hide financial amounts

Add **Hide amounts** under Privacy & data with a readily accessible toggle for screen
sharing. Use a consistent mask for app-generated amounts. Keep widgets' existing privacy
settings independent. Explain that free text can contain amounts and exports retain real
values.

- [ ] Check balances, transaction rows, totals, reports, chart axes, tooltips, previews,
  assistant cards, notifications shown in the app and app-switcher snapshots.
- [ ] Check screen-reader labels, keyboard focus and right-to-left layouts. Mask accessible
  values too. Require a deliberate reveal before editing a hidden amount and mask it again
  when the editor closes.
- [ ] Warn before copying or exporting real values. Toggling visibility never changes
  stored amounts, the calculation or the export contents. Test launch and resume for a
  brief flash of visible amounts.
- [ ] Review display paths beyond the shared formatters on
  [desktop](../../desktop/src/format.ts#L101), [iOS](../../ios/UrBudget/Core/Money.swift#L133)
  and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/Money.kt#L117).

### F18 · Choose the weekly check-in day and time

Add day and local-time pickers beside the weekly check-in reminder. Show the next planned
reminder and whether notifications are permitted. Keep the assistant's weekly note independent.

- [ ] Changing Sunday evening to Friday morning replaces the existing
  [iOS notification](../../ios/UrBudget/Screens/Budget/GuideJourney.swift#L275) or
  [Android work item](../../android/app/src/main/java/app/urbudget/nativeapp/WeeklyReminder.kt#L50).
  Exactly one upcoming reminder remains.
- [ ] Test a time already passed today, a time-zone change, daylight-saving transitions,
  a restart and denied permission. Show unavailable delivery honestly.
- [ ] Disabling cancels pending work. Re-enabling respects the saved time. Tapping the
  reminder opens the check-in and does not create another reminder.

### F19 · Choose how early widgets flag short bills

Offer **3, 7 or 14 days** beside **Bills that are short** on
[iOS](../../ios/UrBudget/Widgets/WidgetSettingsView.swift#L29) and
[Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/WidgetSettings.kt#L90).
Keep this a widget preference. Apply the interval before the [engine limits warning results](../../crates/urbudget-core/src/widgets.rs#L881).

- [ ] At each interval, include a short bill due exactly that many days ahead and exclude
  one due a day later. Changing the choice refreshes the widget. Turning warnings off
  suppresses them at every interval.
- [ ] Repeat B07 and B08 across month-end. Preserve the real due date and identify unknown
  funding separately. A funded bill must not produce a shortage warning.
- [ ] Test two bills using the same category and nine short bills on one date. The current
  snapshot lists at most eight bills and three bill warnings. Show how many eligible
  warnings remain and provide a way to reach the full list.

## Review and verification

1. Fix B01 and B04 together, then verify B03 and B05 across entry paths.
2. Agree on the due-date and funding rules for B02, B07 and B08 before accepting F19.
   Test B06 and F11 together using the same category before and after a rename.
3. Verify F05, F07, F08, F16 and F18 independently. For every new setting, open an
   existing budget with no saved choice, change the setting, restart, switch budgets
   and check that the documented scope holds.

The [earlier investigation](2026-12-17-user-settings-review.md) used synthetic Rust examples,
desktop component tests and mobile source review at the revision above. It did not exercise
live sync, real bank connections or device interfaces. The unchecked items are proposed
acceptance tests. This document records findings and recommendations only.
