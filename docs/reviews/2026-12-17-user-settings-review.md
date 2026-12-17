# Which decisions should UrBudget let people change?

Historical product and engineering review · 17 December 2026 · revision `1ca6915`

This follows the [first review of 12 settings](../archive/2026-12-17-user-settings.md).
It revisits those choices, adds six, and separates current behavior from proposed changes.
The examples use synthetic budgets. The ranking reflects consequences, frequency of use
and implementation scope. The private request list was unavailable, so demand remains unmeasured.

## Recommendation

**Fix inconsistent payee suggestions first. Then let people require a decision on bank matches,
choose an everyday account and cap Quick assign for selected categories.** These address
concrete ways a person can record a different transaction or assignment than intended. All
four can start without changing the format of a synced budget.

The biggest change from the first review is the priority of import review. Two unrelated
expenses can look like one match. Once someone accepts the proposed match, importing the
file again skips that row as a duplicate. A second pass through the same file will not
reveal the mistake.

| Order | What to deliver | Reason to put it here |
| --- | --- | --- |
| Fix first | Keep an automatic category in step with a corrected payee. Make the source of the suggestion visible. | The two desktop editors produced different results for the same input. A preference cannot resolve inconsistent behavior. |
| First release | Require an explicit bank match, choose a preferred entry account, and cap selected Underfunded assignments on desktop. | Each has a reproducible example below. The current calculation and review screens can support the choices. |
| Next | Category autofill policy, cleared status by account, reminder timing and reusable register views. | These remove repeated steps. Handle draft restoration, permissions and stale selections first. |
| Design before committing | Review a bill before entry, protect reconciled history, sync custom category lists and override forecast classification. | These touch multiple ways of changing the budget or affect what another device will do. |
| Validate with users | Keyboard behavior, report periods, startup destinations, warning thresholds, first weekday and hiding amounts. | Test whether people can find a control in context and predict what it changes. |

### Revised effort estimates

These estimates include the applicable clients, translations, accessibility and regression
tests. They assume the narrower first versions described below. A small change uses an
existing choice or calculation on one surface. A medium change coordinates several editors,
screens or device services. A large change crosses calculation, storage or sync boundaries,
or needs a coverage audit across the app.

| Effort | Settings | What changes the estimate |
| --- | --- | --- |
| Small | Selected Underfunded limit on desktop, fixed Tab order on desktop, default trend period on desktop | The existing planner, keyboard route and period picker provide most of the behavior. A limit on every funding method would be a separate engine project. |
| Medium | Require a match decision, preferred account, category suggestions, cleared status by account | Each needs a consistent rule across entry points. Include the bank review used by connections, the inline and full editors, and restored drafts. |
| Medium | Reminder timing, saved register views, local category lists, startup destinations, first weekday on phones, forecast warning threshold | These depend on durable local choices, valid references and navigation or scheduling. Shipping a Reports shortcut alone is small. |
| Medium | Forecast target treatment | Use an optional category field and the existing target calculation. A choice that also excludes historical transactions would change the meaning of the report. |
| Large | Bill review before entry, warnings across month-end, reconciled change confirmation, app-wide amount hiding | These were underestimated in the first pass. The hard cases are mixed clients, funding across months, edits outside the form and amounts outside the main lists. |

If only one change fits, start with the payee correction. If only one **new setting** fits,
start with manual match selection. Its effect can be tested on a single import before
adding remembered choices or changing anyone's defaults.

## Findings that change the design

### 1. An import can suggest a different purchase as the match

**High impact · additional setting 1 of 6 · all apps**

Start with 300 SAR in Cash. Enter an uncleared 90 SAR electricity bill on December 1.
Import one 90 SAR outflow to Corner Market dated December 11 with a new bank ID.

- The [engine](../../crates/urbudget-core/src/bank_import.rs#L682) returned the electricity
  bill as the only candidate on days 0, 3 and 10 apart. On day 11 it returned no candidate.
- In a desktop component test, [Import review](../../desktop/src/BankImport.tsx#L134) displayed
  **Match: 2026-12-01 · Electricity**. The user still has to confirm the import.
  [iOS](../../ios/UrBudget/Screens/Imports/BankReview.swift#L63) and
  [Android](../../android/app/src/main/java/app/urbudget/nativeapp/EditorPreparation.kt#L60)
  have the same initial choice for this case.
- Applying each choice to a fresh copy of the budget produced the following results.

| Choice | Register after import | Balance | Cleared balance | Next import of the same bank ID |
| --- | --- | ---: | ---: | --- |
| Accept match | Electricity cleared, one row | 210 SAR | 210 SAR | Duplicate |
| Add separately | Electricity uncleared, Corner Market cleared, two rows | 120 SAR | 210 SAR | Duplicate |

The cleared balance alone cannot distinguish these cases. A different payee can also be
legitimate bank wording, so a blanket rejection would lose useful matches.

**Proposed control** — In the import review, offer **Choose each match myself** and
**Remember for this account on this device**. Keep today's defaults until selected. In
manual mode, show a candidate beside the imported payee, both dates and the amount. Start
undecided and require a choice before applying. Continue to skip known duplicates. Keep
possible duplicates, previously matched entries and uncertain transfers subject to review.
Show how many rows are still undecided.

**Acceptance check** — Repeat the case with a file and a connected bank. A manual choice
must survive sorting and reopening the review while the same preview is valid. If the
candidate changes, ask again. A bulk action must identify exactly which matches it accepts.
Keep the engine's [final amount, account and date checks](../../crates/urbudget-core/src/bank_import.rs#L1286).
A shorter matching window alone would still suggest the wrong purchase on the same day.

### 2. Correcting a payee can keep the previous payee's category

**High impact · existing recommendation on category autofill · all apps**

With one historical purchase for each payee, I selected Electricity and then corrected it
to Corner Market without touching the category. Both desktop components received the same
history and the same sequence of selections.

| Entry path | After Electricity | After Corner Market | Evidence |
| --- | --- | --- | --- |
| [Desktop inline row](../../desktop/src/TransactionRow.tsx#L658) | Bills & utilities | Groceries | Component test |
| [Desktop full form](../../desktop/src/forms.tsx#L880) | Bills & utilities | Bills & utilities | Component test |
| [iOS editor](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift#L563) and [Android editor](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L1311) | Fills an empty category | A nonempty category prevents another suggestion | Source review |

**Fix before adding a preference.** Track whether the category came from a suggestion,
an explicit choice or an existing record. Replace an untouched suggestion when the payee
changes. Clear it when the new payee has no suggestion. Keep an explicitly selected category,
an intentional Unassigned choice, splits and widget-provided categories. Preserve that
distinction if the draft is restored.

Then offer **Category suggestions** with **Saved defaults and recent history** (current),
**Saved defaults only** and **Off**. Scope this to the entry form. Show a short explanation
when an explicit payee rule will still apply on save.

**Why the wording matters.** In a separate [save test](../../crates/urbudget-core/src/workflows.rs#L1055),
a rule renamed Electricity to Power and filled a blank category with Home. For the same
outflow it preserved a deliberately chosen Unassigned or Food. “Always ask” would promise
more than disabling suggestions can deliver. Test a changed payee, a manual override,
an empty category, a split and a matching rule in each editor.

### 3. Account defaults need an order of precedence

**Frequent use · preferred account and additional setting 2 of 6 · all apps**

A desktop All transactions row with an open tracking account listed first selected that
account in a component test. The [full form](../../desktop/src/forms.tsx#L623) also falls
back to the first open account. [iOS](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift#L520)
and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L1013)
prefer a non-tracking account when no source is specified.

Put **Preferred account** under **New transactions**. Keep **Automatic** as the default.
Offer a named account and **Last used**. Store the choice by budget on the device.

1. Preserve an existing transaction, resumed draft or explicit source account from a register,
   widget or specialized payment form.
2. For an ordinary new entry with no source, use the chosen open account or the last
   successfully saved manual entry. A canceled draft, import or automatic bill must not
   update Last used.
3. If the account disappeared or closed, use Automatic and show which account was picked.
   Keep the account when using Save & add another in the same entry session.

Add **Start cleared** on individual accounts with **Use app setting**, **Yes** and **No**.
The existing [device default](../../desktop/src/prefs.ts#L10) fits someone using one account.
Someone recording cash and card purchases may want cash cleared immediately and the card
uncleared. Recalculate the default when switching accounts until the person explicitly
changes it. Keep future entries uncleared by default and preserve the other side of a transfer.

**Acceptance check** — Pin a card, enter a cash purchase from the Cash register, then open
All transactions. It should use the card. In Last used mode it should use Cash. Repeat
after canceling the cash purchase, switching budgets, archiving the card and opening a widget.

### 4. Underfunded has a limit. Other Quick assign actions do not share it.

**High impact · refine the desktop selection control**

The [desktop inspector](../../desktop/src/BudgetInspector.tsx#L445) sends an uncapped
selection. The whole-budget path requests a cap. The [Rust planner](../../crates/urbudget-core/src/workflows.rs#L98)
uses that flag for Underfunded. Each run below started with 300 SAR Unassigned.

| Action | Limit requested | Assigned now | Unassigned after |
| --- | --- | ---: | ---: |
| Underfunded, 500 SAR target | Yes | 300 | 0 |
| Underfunded, same target | No or omitted | 500 | −200 |
| Assigned last month, 500 SAR previously assigned | Yes | 500 | −200 |

In a second case, 300 SAR cash with 200 assigned in January and −150 in February left
250 showing in December. The [capacity calculation](../../crates/urbudget-core/src/engine.rs#L52)
allowed 100, protecting January's existing assignments. The preview should explain why
150 remains, even with an unmet target.

**Proposed control** — In the selected Underfunded preview, offer **Only use available
money**. Show the amount assigned, what remains unfunded and any future commitments limiting
it. Keep the whole-budget cap. Leave the existing selection default in place until someone
chooses to remember a preference. Recompute the displayed option total, detailed preview
and final action together when the choice changes.

The general [iOS](../../ios/UrBudget/Screens/Budget/CategorySheet.swift#L7) and
[Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/BudgetSheets.kt#L828)
helpers already default to a limit. The [assistant proposal](../../crates/urbudget-services/src/assistant/proposals.rs#L718)
omits the flag and [can warn about a shortfall](../../crates/urbudget-services/src/assistant/proposals.rs#L1765).
Keep the first release specific to the desktop selection. A future budget-wide rule would
also need to cover proposal previews, revisions and confirmation.

**Acceptance check** — Repeat both examples with upcoming payments and a card payment.
Switch the limit twice, then switch months while the preview is open. Apply only the last
valid preview. Retain a visible warning for uncapped historical assignments.

### 5. A scheduled bill has different meanings in Budget, Forecast and widgets

**High impact · review before entry and widget warning lead time**

I left a monthly 90 SAR bill due on December 18 unentered and read each surface through
the end of December. This simulates an opening with automatic entry disabled.

| As of | Budget upcoming | Forecast events through Dec 31 | Widget bill date | Widget status |
| --- | ---: | ---: | --- | --- |
| Dec 17 | 90 SAR | 1 | Dec 18 | Short |
| Dec 18 | 90 SAR | 0 | Dec 18 | Short |
| Dec 19 | 90 SAR | 0 | Dec 19 | Short |

[Budget](../../crates/urbudget-core/src/schedules.rs#L53) considers the scheduled month.
[Forecast](../../crates/urbudget-core/src/reports.rs#L537) emits schedule events strictly
after today. The [widget](../../crates/urbudget-core/src/widgets.rs#L719) rolls the displayed
date forward to today. Posting automatically on the 19th recorded the bill on the 18th
and lowered the account from 300 to 210 while approval was still pending. Manually entering
the next occurrence on the 19th used the 19th and retained the original scheduled date.

**Give the person a choice per schedule.** Keep automatic behavior by default. A bill
marked **Review before entry** should stay visible as an estimate until entered or skipped.
Show the original due date and an overdue label. Include the pending amount once in the
projected balance and keep the actual account balance unchanged until entry. Explicitly show
which month bears an overdue estimate when crossing month-end. Offer **Enter**, **Change
this occurrence** and **Skip**. Changing 90 to 112 this month must leave next month's
estimate at 90.

Three implementation details change the effort estimate.

- **Missed dates.** For one monthly bill overdue since October 18 and another due December
  12, a December 19 run entered four transactions. Restricting the run to the first schedule
  entered three. Selecting its next occurrence entered one, dated December 19, and left
  November 18 next. Use the [single-occurrence action](../../crates/urbudget-core/src/schedules.rs#L358)
  with an explicit entry date. Show a count before any catch-up action.
- **Every automatic path.** Cover [desktop open, focus and timer](../../desktop/src/useBudget.ts#L587),
  [saving a due desktop schedule](../../desktop/src/Register.tsx#L188), the
  [mobile service](../../crates/urbudget-services/src/runtime.rs#L1401) and both mobile
  schedule editors. Desktop's save path can process other due schedules too. Keep the phone's
  automatic-entry switch effective and keep pending reviews out of bulk entry unless explicitly
  included. When a matching bank entry exists, let the person link it instead of creating a second row.
- **Mixed versions.** I simulated a new field on a schedule using today's engine. One copy
  set the hypothetical review flag while another posted the occurrence. The [merge](../../crates/urbudget-core/src/sync_merge.rs#L1053)
  retained the flag, the posted transaction and the next month's date with **zero conflicts**.
  In contrast, skipping vs automatic entry removed the untouched occurrence, and skipping
  vs an edited entry produced a conflict. Require compatible posting behavior on participating
  devices before advertising a cross-device guarantee. This was an in-memory merge test.

**Widget warning interval.** The [engine](../../crates/urbudget-core/src/widgets.rs#L13)
uses a seven-day warning threshold and lists up to eight bills. From December 17 an unfunded
bill on the 24th triggered a warning. One on the 25th did not. From December 30 a January 1
bill was marked **later**, with no shortfall warning. Nine same-day short bills produced
eight listed bills and three bill warnings.

Offer **3, 7 or 14 days** only after deciding how to handle next month. For a first version,
show next-month bills as **Upcoming** with their dates, and assess shortages only when that
month's funding is known. Expose an overflow count leading to the full list. Extending the
interval requires changing the [engine's warning selection](../../crates/urbudget-core/src/widgets.rs#L881).
Changing a widget label or filtering its three results cannot restore omitted bills.

### 6. Forecast classification matters most in a new budget

**Targeted improvement · category editor**

One plain 500 SAR monthly target, no other targets and 90 SAR of recorded spending in
each full prior month gave these suggested monthly amounts on December 17.

| Group name | No history | One month | Two months | Three months |
| --- | ---: | ---: | ---: | ---: |
| Living | 500.00 | 363.33 | 226.66 | 90.00 |
| Savings | 0.00 | 90.00 | 90.00 | 90.00 |

The [forecast calculation](../../crates/urbudget-core/src/ahead.rs#L194) uses the group
name for plain targets. In this example, excluding the only target leaves history as the
sole estimate as soon as it exists. A monthly spending goal with no due day produced 500
in either group with no history. After three full months, history controlled both estimates.

Offer **Automatic**, **Everyday spending** and **Money set aside** only on eligible plain
targets. Show why Automatic chose its treatment and the monthly difference if changed.
When history or a typed total overrides the target, say so. Keep scheduled expenses, dated
bills and account-only forecasts independent. Test switching language, renaming a group,
moving a category and resetting the override. A synthetic field on a category survived a
concurrent group rename in the merge test.

### 7. Reconciliation needs a clear boundary

**High impact for reconciled accounts · higher effort than a dialog**

The [desktop form](../../desktop/src/forms.tsx#L1096), [iOS](../../ios/UrBudget/Screens/Transactions/TransactionEditor.swift#L271)
and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L1162)
warn about reconciled history. In a direct [engine edit](../../crates/urbudget-core/src/workflows.rs#L1116),
changing a reconciled outflow from 90 to 112 left its status reconciled and moved the
balance from 210 to 188. [Bulk deletion](../../crates/urbudget-core/src/workflows.rs#L681)
of the original row restored 300. These are engine outcomes. A given screen may prompt first.

Offer **Confirm changes to reconciled entries** per account. Before applying, compare the
original and proposed amounts, dates, accounts and reconciled status on each affected side,
including split transfers. Summarize bulk changes once. Exempt memo, flag and ordinary
category-only changes. Keep existing restrictions on assistant edits. Reject stale confirmation
after a concurrent edit. Do not block an incoming sync merge with a local modal.

Test both sides of a transfer, a mixed bulk deletion, undo, an assistant proposal and an
import match. If only manual edits are covered initially, label the scope explicitly.

## Everyday settings and the cases that decide whether they work

These five proposals complete the original twelve. The first release of reusable views
should work locally. Syncing them can follow once a merge policy is defined.

| Control | Recommended behavior | Acceptance check |
| --- | --- | --- |
| **Weekly reminder** on phones | Keep opt-in and Sunday 18:00 by default. Offer day and local time here and in the check-in. Replace the pending [Android work item](../../android/app/src/main/java/app/urbudget/nativeapp/WeeklyReminder.kt#L50) or [iOS notification](../../ios/UrBudget/Screens/Budget/GuideJourney.swift#L260). Leave the assistant's separate weekly note unchanged. | Change Sunday to Friday, travel to another time zone, deny permission, disable and re-enable. Only one reminder should remain. Show if the system blocks delivery. |
| **Saved register views** | Save a name, account, sort order, supported filters and fixed or relative dates. Desktop [search](../../desktop/src/search.ts#L81) supports richer combinations than the [iOS](../../ios/UrBudget/Screens/Transactions/TransactionsList.swift#L306) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/TransactionsScreen.kt#L318) forms. Keep local initially. | “Unreconciled this month” advances on January 1. December 1–31 stays fixed. Never save selected row IDs or a temporary report drill-down. Missing references should prompt repair before showing or exporting results. |
| **Custom budget views** | Let a category belong to Essentials and Before payday without moving it. Keep Unassigned global. A view subtotal and a separate **Fund these categories** action must name their scope. Today [desktop builds the full set from all non-hidden categories](../../desktop/src/BudgetPage.tsx#L318). | A view containing two of ten categories must not fund all ten. Cover hidden, merged and deleted categories. Restore original membership on undo. |
| **Open on** | Preserve the current app default. Allow a local override per budget for Reports, an account or a saved view. Honor a [widget or shortcut](../../android/app/src/main/java/app/urbudget/nativeapp/ui/App.kt#L435) before the preference and preserve restored drafts. | Cold launch, switch budgets, then launch from a notification. A missing destination returns to Budget with a short explanation. Never carry one budget's filter into another. |
| **Hide amounts** | Offer a prominent toggle per device, initially off. Define coverage across lists, charts, tooltips, previews, assistant cards and app-switcher snapshots. Keep [widget privacy](../../ios/UrBudget/Widgets/WidgetSettingsView.swift#L50) separate. Explain when exports or copying include real values. | Test keyboard focus, screen readers, charts, dialogs, quick entry and backgrounding. Treat this as visual discretion. Avoid promising that arbitrary free text or an exported document is redacted. |

### Four further options beyond import review and cleared status

| Additional setting | Useful first version | What to preserve |
| --- | --- | --- |
| 3. **Tab through every field** on desktop | Let keyboard users choose a fixed order instead of the [payee-dependent route](../../desktop/src/TransactionRow.tsx#L277). Explain when Tab accepts a suggested amount. | Retain smart entry as the default. In fixed order, tabbing through an empty field should not commit a suggested amount. Test Tab, Shift+Tab, an open picker and right-to-left layout. |
| 4. **Default report period** | Offer 3, 6 or 12 trailing months for trend reports. Desktop's [current default](../../desktop/src/reports/period.ts#L120) is one month or twelve depending on the report. | Leave single-month views intact. Preserve [account and category exclusions](../../desktop/src/reports/filters.ts) and show the applied range on exports. |
| 5. **Week starts on** on phones | Bring the [desktop preference](../../desktop/src/ui/DateInput.tsx#L30) to report calendars and widgets. Default to the system. | Test the same dates on [iOS](../../ios/UrBudget/Screens/Reports/ReportsView.swift#L943) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/ReportsScreen.kt#L690). Do not shift target due dates or reminder times. |
| 6. **Forecast balance warning** | Allow a threshold for one account or the whole budget. Show the first date below it and the projected low point. The [desktop forecast](../../desktop/src/reports/Forecast.tsx#L292) already computes daily balances and highlights a negative low. | Start off. Changing filters must not reuse another account's threshold. Label estimates and keep the warning independent of spendable amounts and assignments. |

## Where settings should live

- **On this device** — Keyboard order, display privacy, calendar layout, reminder timing
  and widget lead time. Keep these out of budget history and sync. The existing stores
  are [desktop preferences](../../desktop/src/prefs.ts), [iOS app storage](../../ios/UrBudget/Screens/Library/SettingsView.swift)
  and [Android preferences](../../android/app/src/main/java/app/urbudget/nativeapp/NativePreferences.kt).
- **For this budget on this device** — Account defaults, autofill, match review, selected
  funding behavior, local views, startup and report choices. Use the library budget identity
  plus account or category IDs where applicable. Initialize only after the budget identity is
  known. Verify references on open, restore, copy and switch. Offer **Reset for this budget**.
- **Saved with the budget** — Schedule review, target classification and an account's
  reconciliation policy. Use optional fields on the relevant records. Confirm that editing
  from each client preserves the other fields. Keep current behavior when fields are absent.

**Two storage experiments changed the recommendation.** I used hypothetical fields to test
the current engine. Two copies independently adding different views to a new top-level list
produced a single conflict over the whole list. A [fresh start](../../crates/urbudget-core/src/fresh_start.rs#L36)
dropped that list but retained example account and category fields. For shared views, add a
stable ID per view, [merge by ID](../../crates/urbudget-core/src/sync_merge.rs#L1030), decide
whether to copy memberships into a fresh start, and test each against deletion and restore.
Until then, label them as local.

## Validation and limits

| Evidence | Result |
| --- | --- |
| Shared Rust library unit suite | 675 passed, 2 ignored |
| Desktop Vitest suite | 1,195 passed across 102 files |
| Android debug JVM unit suite | 614 passed across 60 suites. Used the offline Gradle cache and skipped rebuilding native binaries. |
| Additional desktop component checks with synthetic data | Four passed. They characterized import preselection, both editor paths and the first-account fallback. |
| Direct Rust examples | Tested Quick assign, forecast, schedules, widgets, reconciliation, payee rules, imports, in-memory merges and fresh starts. The inputs and outcomes are recorded above. |

The four component checks and engine examples were temporary experiments. The existing
suites cover current behavior. They do not validate the proposals. iOS findings came from
source review. No device UI, live sync, real bank connection or user study was involved.

Before committing to the first release, ask a few people to distinguish the two 90 SAR
purchases, correct a payee after its suggested category appears, and fund a 500 SAR target
with only 300 SAR available. Record which choices they notice, whether they can predict the
resulting balances, and whether the next entry opens with the account they expected.
