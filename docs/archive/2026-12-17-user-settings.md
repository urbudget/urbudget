# Where UrBudget could give people more control

Historical investigation · 17 December 2026 · revision `1ca6915` · desktop, iOS, Android and the shared Rust engine

The [detailed follow-up review](../reviews/2026-12-17-user-settings-review.md) revises the
priorities below after testing imports, payee corrections, overdue bills and sync merges.

**Start with a funding limit for selected categories and a preferred account for new transactions.**
Both let people change a decision the app makes repeatedly. The first reuses a calculation the
engine already offers. The second saves a step for people who regularly switch accounts in All
transactions. The larger opportunity is to let people review variable bills before entry while
fixed bills still enter automatically.

These are proposals. The ranking weighs how often a choice comes up, what happens when the
app guesses wrong, and the work to support it across devices. The private request list was
unavailable, so the ranking does not measure customer demand.

## Three decisions tested in the engine

I used a new in-memory budget in SAR with one cash account and no transaction history. Each
row is an independent test. The dates below are in December 2026.

| What changed | What the engine did | Proposed control |
| --- | --- | --- |
| With 300 SAR available and one target of 500 SAR, I ran Underfunded with its limit on and off. | With the limit, it assigned 300 and left 0. Without it, it assigned 500 and left −200. Both previews matched the amounts applied. | **Limit to available money** in Quick assign |
| I scheduled a monthly electricity bill of 90 SAR for the 18th, then repeated the test with the schedule paused. | On the 17th the active bill appeared in Forecast and counted 90 toward upcoming needs. It entered on the 18th awaiting approval. Pausing removed it from both calculations and prevented entry. | **Review before entry** on each schedule |
| I renamed the group containing a plain monthly target of 500 SAR from “Savings” to “Future plans”. | Suggested everyday spending went from 0 to 500 a month. The target stayed at 500. | **How Forecast counts this target** in the category editor |

### 1. Let people limit how much Quick assign gives selected categories

The [desktop inspector](../../desktop/src/BudgetInspector.tsx) passes different limits for the
whole budget and a selection. [Quick assign](../../desktop/src/QuickAssign.tsx) also uses that
choice for previews. The [iOS](../../ios/UrBudget/Screens/Budget/CategorySheet.swift) and
[Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetSheets.kt) helpers
default to a limit for the general workflow. Their individual category history suggestions are
separate.

Offer **Limit to available money** in the Underfunded preview for a selection. Keep the
whole-budget limit. Preserve today's selection behavior until the user chooses a preference,
then remember it for that budget on that device. When money runs short, show **300 assigned,
200 still needed** beside the resulting Unassigned balance. Allow a one-time override.

Use the same choice for the option total, preview and confirmation. The [existing planner](../../crates/urbudget-core/src/workflows.rs)
prioritizes obligations and [protects future assignments](../../crates/urbudget-core/src/engine.rs).
Test the example above, a future month already funded, and a selection containing a card payment.
Leave historical averages and reset actions alone.

### 2. Keep a bill in the plan while it waits for review

The phone setting controls entry when opening the app. [Desktop](../../desktop/src/useBudget.ts)
checks on opening, focus and a one-minute timer. Its [display setting](../../desktop/src/SettingsPage.tsx)
only expands or collapses the upcoming list. [Approval today](../../crates/urbudget-core/src/schedules.rs)
happens after a transaction has entered the register.

Add **Review before entry** beside Repeat. Leave it off for existing schedules. When on, keep
the estimate in upcoming needs and Forecast until due. Show the due item with **Enter**, **Edit
this occurrence** and **Skip**. Editing this month's electricity bill from 90 to 112 should leave
next month's estimate at 90. Keep unpaid items visible after their due date and show how they
affect the forecast without counting them twice.

Save the choice with the schedule. Enforce it in automatic posting and when saving a due
schedule on [desktop](../../desktop/src/Register.tsx), [iOS](../../ios/UrBudget/Screens/Planning/ScheduleEditor.swift)
and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/MoreScreen.kt). Keep
the phone's automatic-entry switch effective for all other schedules. Test opening two synced
devices, an older client that ignores the field, a matching bank import, and several missed dates.
Resolve compatibility before promising review across devices. [Actual Budget's schedules](https://actualbudget.org/docs/schedules/)
offer a similar choice.

### 3. Let people explain a target to Forecast

For a plain monthly target, offer **Automatic**, **Everyday spending** or **Money set aside**.
In Automatic, show the reason, such as “Excluded because the group is named Savings.”
Store an explicit choice on the category so a rename or move keeps the user's intent. Show
the change in suggested monthly spending before saving.

Limit the choice to the [target contribution](../../crates/urbudget-core/src/ahead.rs). The
suggestion shifts to history over three full months. Once history entirely determines the
estimate, explain why this choice has no effect. Keep dated bills, scheduled amounts, actual
spending, account-only forecasts and [manually entered amounts](../../desktop/src/reports/Forecast.tsx)
intact. Test a rename in two languages and a return to Automatic.

## Nine more controls worth considering

| Priority | Where | Choice and reason | Where to remember it |
| --- | --- | --- | --- |
| First | Transactions → New transactions | **Preferred account** offers Automatic, Last used or a specific account. The [desktop form](../../desktop/src/forms.tsx) and [inline row](../../desktop/src/TransactionRow.tsx) can fall back to the first account. [iOS](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt) prefer a non-tracking account. Honor an explicit account or widget first. Fall back to Automatic if the choice is archived. | Per budget on this device |
| First | Transactions → New transactions | **Fill category from** offers saved payee defaults plus recent history, saved defaults only, or ask every time. A supermarket can sell both food and clothing. Keep [payee rules](../../desktop/src/PayeesPage.tsx) separate and preserve manual choices. | Per budget on this device |
| First | Weekly check-in | **Reminder day and time** makes Friday morning possible. Keep the current opt-in and Sunday at 18:00 until changed. Reschedule one local reminder on [iOS](../../ios/UrBudget/Screens/Budget/GuideJourney.swift) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/WeeklyReminder.kt). The assistant's weekly note has its own schedule. | Per phone |
| Next | Transactions → Filters | **Save this view** reopens “Unreconciled on my card this month” in one step. Save [filter conditions](../../desktop/src/RegisterToolbar.tsx) and sort order, recalculate relative dates, and flag deleted accounts. Offer Rename, Update and Delete. [Actual Budget documents a similar workflow](https://actualbudget.org/docs/transactions/filters/). | Per budget on this device initially |
| Next | Budget → Views | **My category lists** adds “Before payday” or “Essentials” across groups alongside the [existing status views](../../desktop/src/BudgetPage.tsx). Show the list subtotal and keep whole-budget Unassigned visible. [YNAB's focused views](https://www.ynab.com/whats-new/introducing-focused-views) illustrate this use. | With the budget, by category ID |
| Next | General → Open on | Add **Reports**, a specific account or a saved register view to the [two startup choices](../../desktop/src/prefs.ts). Open Budget if a destination disappears. A notification or widget should still open its intended screen. | Per budget on this device |
| Next | Widgets → Bills that are short | **Warn me this far ahead** offers 3, 7 or 14 days. The [widget engine](../../crates/urbudget-core/src/widgets.rs) already looks ahead 14 days and uses 7 for warnings. Keep 7 as the default. | Per phone |
| Later | Privacy & data | **Hide amounts** gives people a quick toggle while sharing a screen. Cover balances, chart labels, tooltips and previews. Explain that files still contain amounts before export. Keep [widget privacy](../../ios/UrBudget/Widgets/WidgetSettingsView.swift) independent. | Per device, off initially |
| Later | Account → Reconciliation | **Confirm changes to reconciled entries** adds a before-and-after confirmation to the [form's warning](../../desktop/src/forms.tsx). Include deletions, bulk changes and the other side of transfers. Let memo and flag edits stay quick. | With the account, opt-in |

## How to keep Settings manageable

Keep recurring defaults together under **New transactions**. Put a control affecting one
schedule, target or view next to that item. Label choices **This device** or **Saved with
this budget** and offer a way back to Automatic. A saved view should never silently widen
its results if an account or category disappears.

## What to check with users first

- Give someone 300 SAR and a target of 500. Ask them to fund as much as possible and predict
  the Unassigned balance before confirming. Check whether they can find the limit in the preview.
- Ask someone to use a card for everyday purchases and record one cash purchase from the
  Cash register. The next purchase from All transactions should still use the card if they
  chose it explicitly. Repeat with Last used and check whether they expected Cash.
- Ask someone to automate rent and review electricity. Check that they can explain when
  each bill changes the account balance and whether changing one bill affects the next.

## Verification

The three examples above exercised the Rust engine directly with synthetic data. Existing
tests passed for 25 focused Rust cases and 136 desktop cases across Quick assign, schedules,
the register, search, payees, Forecast and budget loading. Mobile findings came from source
review. The proposed controls have not been built or tested with users.
