# Accounts and account groups

Reviewed desktop, iOS, Android and the shared Rust engine at `1ca6915` on 17 December 2026.

**Recommendation** — Use **Cash, Credit, Tracking, Closed** for account navigation on all three platforms. Credit includes cards and lines of credit. Keep **Budget** as the combined scope in standard report filters. The desktop sidebar can make this change without modifying saved budgets, sync or accounting.

## What users see

All three full account editors offer the same 17 types. The [shared model](../../crates/urbudget-core/src/domain.rs#L46) stores three kinds, an archived flag and one account order. Each client constructs the sections it displays. The **Credit Card Payments** group on the Budget page contains categories linked by account ID. It serves a different purpose and should stay intact.

| Example in SAR | Desktop sidebar | iOS and Android Accounts |
| --- | --- | --- |
| Checking 1,000 and savings 500 | Part of Budget 1,100 | Cash 1,500 |
| Card −300 and line of credit −100 | Included in the same 1,100 | Credit −400 |
| Investment 700 plus a vehicle worth 800 with net worth turned off | Tracking 700 | Tracking 700 |
| Closed card −50 | Closed −50 | Closed −50 |

The section totals add up to **1,750** on either layout. With no transactions or assignments, the engine gives **1,500** ready to assign. The desktop Budget subtotal nets cash against debt and cannot tell the user how much cash they hold. Separating the sections makes that visible. A cash subtotal can still differ from ready to assign once money has been assigned.

Sources include the [desktop sidebar](../../desktop/src/Sidebar.tsx#L287), [iOS sections](../../ios/UrBudget/Screens/Accounts/AccountsView.swift#L48), [Android sections](../../android/app/src/main/java/app/urbudget/nativeapp/ui/AccountsReports.kt#L87) and engine calculations for [net worth](../../crates/urbudget-core/src/engine.rs#L156) and [money available to assign](../../crates/urbudget-core/src/engine.rs#L343).

## Findings

### High — A new liability can start with opposite balances

Enter `300` on the regular Add Account form for a new credit card. [iOS](../../ios/UrBudget/Core/AccountTypes.swift#L34) saves −300. [Desktop](../../desktop/src/forms.tsx#L277) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/AccountsReports.kt#L304) tell users to enter debt as negative and preserve the entered sign. Even [desktop setup](../../desktop/src/setup.ts#L274) treats that same input as −300. In the example above, +300 instead of −300 raises net worth by **600** and ready to assign by **300**.

Use an explicit choice between money owed and a positive balance when creating a liability. Default to money owed. Keep signed edits, imports and existing balances unchanged so an overpaid card can retain a real credit.

### High for affected budgets — Card payments can select off-budget cash

This requires an existing cash account with an explicit `onBudget: false` flag, a [state the editor preserves](../../desktop/src/accounts.test.tsx#L113). Ordinary tracking accounts are unaffected. To reproduce it, set that flag on checking in the example, leave savings on budget and assign 300 to the card payment category. [Desktop](../../desktop/src/CardPayment.tsx#L41), [iOS](../../ios/UrBudget/Screens/Planning/CardPaymentSheet.swift#L57) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/CardPayment.kt#L45) offer every open cash account. Desktop selected checking ahead of savings.

The [desktop transfer](../../desktop/src/CardPayment.tsx#L109) has no splits, so [validation](../../crates/urbudget-core/src/domain.rs#L286) rejected it. With the [iOS](../../ios/UrBudget/Screens/Planning/CardPaymentSheet.swift#L259) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/CardPayment.kt#L71) split, the engine recorded 300 of income and left 300 reserved. Using savings recorded zero income and consumed the reserve.

Require an open, on-budget cash source and an open, on-budget credit destination for this shortcut. Apply the same [budget membership rule](../../crates/urbudget-core/src/domain.rs#L508) to the Budget report group and forecast options. Today the filters can offer explicitly excluded accounts that the [forecast calculation](../../crates/urbudget-core/src/reports.rs#L462) skips.

### Medium — Desktop allows moves mobile cannot display

Start with checking, card, savings. [Move down](../../desktop/src/Sidebar.tsx#L305) on checking puts the card first on desktop. [iOS](../../ios/UrBudget/Screens/Accounts/AccountsView.swift#L324) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/AccountsReports.kt#L130) still show checking first. Both mobile apps choose the next account within its section. The order is saved, but the cross-section move has no visible effect on mobile.

Group open accounts by stored kind. Keep archived accounts together in Closed at the bottom. Preserve relative order within each section and restrict drag and menu moves to that section. Map the old [collapsed Budget preference](../../desktop/src/Sidebar.tsx#L262) to both Cash and Credit. Also replace the two consecutive [Budget accounts headings](../../desktop/src/accounts.ts#L5) in the type picker with distinct labels.

Keep navigation separate from [desktop](../../desktop/src/Reports.tsx#L247), [iOS](../../ios/UrBudget/Screens/Reports/ReportMath.swift#L876) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ReportMath.kt#L704) report filters. Desktop currently selects forecast groups by the literal name `Budget`. Reusing the split navigation groups there would drop both groups.

### Medium — A mobile rename leaves the payment category behind

Rename Visa to Travel. [Desktop](../../desktop/src/App.tsx#L1296) updates the linked payment category in the same edit. The [iOS](../../ios/UrBudget/Screens/Accounts/AccountsView.swift#L387) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/ui/AccountsReports.kt#L320) edit paths update the account alone. The Budget page can still show Visa. The ID link keeps payments attached to the right card.

Update the category found by `paymentAccountId` in the same save and undo operation. Test renaming while clearing a credit limit too.

### Low — iOS offers loan details for an imported tracking card

An [off-budget YNAB card](../../crates/urbudget-core/src/ynab.rs#L303) retains its source type while its stored kind is tracking. [iOS Accounts](../../ios/UrBudget/Screens/Accounts/AccountsView.swift#L46) treats every tracked liability as a loan. Its own [loan planner](../../ios/UrBudget/Screens/Planning/PlanningMath.swift#L141), [desktop](../../desktop/src/Planning.tsx#L46) and [Android](../../android/app/src/main/java/app/urbudget/nativeapp/AccountTypes.kt#L63) exclude card types unless loan details already exist. Use the existing iOS `LoanMath.hasLoan` rule in Accounts and the [register](../../ios/UrBudget/Screens/Transactions/TransactionsList.swift#L1523).

## Verification

- 107 desktop tests passed across nine suites, 57 Android JVM tests passed across three suites, and 675 shared core tests passed with two ignored.
- Five temporary checks reproduced the desktop grouping, movement, opening sign, payment selection and engine results above. The checks used synthetic data and were removed after review.
- iOS was reviewed from source and existing test assertions on Windows. The native screens and cross-device sync were not run. Mobile payment results used the exact split shape in the shared engine.

For regression coverage, use the example above on all three platforms. Verify section totals and order, closing and reopening the card, an excluded tracking account, the old collapsed preference, and both cash and credit remaining selectable in the forecast.
